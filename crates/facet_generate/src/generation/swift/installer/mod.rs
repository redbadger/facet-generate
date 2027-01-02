//! Project scaffolding — writes a ready-to-build Swift package to disk.
//!
//! The [`Installer`] is the final stage of the Swift generation pipeline.
//! While [`SwiftCodeGenerator`] produces the *contents* of a single source file,
//! the installer is responsible for the surrounding project structure:
//!
//! 1. **Runtime files** — copies the Serde runtime `.swift` sources from
//!    `runtime/swift/` into the output directory. These provide the
//!    `Serializer`, `Deserializer`, `BincodeSerializer`, etc. that the
//!    generated `serialize`/`deserialize` methods call into.
//!
//! 2. **Per-module source files** — splits the registry by namespace (via
//!    [`module::split`]) and calls [`SwiftCodeGenerator`] once per namespace,
//!    writing each to its own `.swift` file under
//!    `Sources/<Module>/<Module>.swift`. Swift has no `namespace` keyword —
//!    the crate's namespace concept maps directly to **SPM targets**, which
//!    serve as Swift's module-level namespacing. Cross-module type references
//!    use `Module.Type` syntax (e.g. `Foo.Tree`).
//!
//! 3. **Files of items** — writes each plugin item that goes
//!    [in its own file](crate::generation::plugin::Item::in_own_file) into the
//!    directory of the module, next to the generated source file.
//!
//! 4. **`Package.swift`** — generates an SPM manifest with library products,
//!    targets (one per namespace plus `Serde` runtime), deployment
//!    [`platforms`](Installer::platforms), and dependencies (external URL or
//!    path packages, plus any the plugins declare).

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write as _,
    path::{Path, PathBuf},
    sync::Arc,
};

use heck::ToUpperCamelCase as _;

use indoc::formatdoc;

use crate::{
    Registry,
    generation::{
        CodeGeneratorConfig, ExternalPackage, ExternalPackages, GenerationError, PackageLocation,
        SERDE_NAMESPACE,
        bincode::BincodePlugin,
        checked_plan::CheckedPlan,
        collision::{self, Origin, TypeName},
        install, invalid,
        module::{self, Module},
        plugin::{self, EmitterPlugin},
        plugin_items::ItemFile,
        swift::{
            Swift,
            conformance::Conformance,
            emitter::base_imports,
            foundation_types::FOUNDATION_TYPES,
            generator::{ModulePlan, SwiftCodeGenerator, module_file},
            naming, string_literal,
        },
    },
    reflection::format::QualifiedTypeName,
};

/// The language name the collision errors begin with.
const LANGUAGE: &str = "Swift";

/// Writes a complete Swift package — runtime sources, per-module generated
/// code, and a `Package.swift` manifest — to the configured output directory.
///
/// # Sharing the runtime between packages
///
/// With a plugin that writes the runtime (`BincodePlugin` or `JsonPlugin`),
/// a generated package declares a `Serde` target for the runtime that its
/// code imports. So two such packages each declare one. An app that depends
/// on both does not resolve, because `SwiftPM` refuses two targets with the
/// same name in one graph.
///
/// Instead, generate the runtime on its own, as a package named `Serde` from
/// an empty registry, and give each package an external package for the
/// `serde` namespace that points at it. The installer then writes no runtime
/// and no `Serde` target of its own, and each module's target depends on the
/// `Serde` product of that package:
///
/// ```
/// use facet::Facet;
/// use facet_generate::{
///     Registry,
///     generation::{ExternalPackage, PackageLocation, bincode::BincodePlugin, swift},
///     reflect,
/// };
///
/// #[derive(Facet)]
/// struct Order {
///     id: u32,
/// }
///
/// #[derive(Facet)]
/// struct Invoice {
///     total: u64,
/// }
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// # let tmp = tempfile::tempdir()?;
/// # let root = tmp.path();
/// // The runtime alone, at `Serde/`.
/// swift::Installer::new("Serde", root.join("Serde"))
///     .plugin(BincodePlugin)
///     .generate(&Registry::new())?;
///
/// // Each package names it as the `serde` namespace's package.
/// let serde = ExternalPackage {
///     for_namespace: "serde".to_string(),
///     location: PackageLocation::Path("../Serde".to_string()),
///     module_name: None,
///     version: None,
/// };
/// swift::Installer::new("Orders", root.join("Orders"))
///     .plugin(BincodePlugin)
///     .external_packages(std::slice::from_ref(&serde))
///     .generate(&reflect!(Order)?)?;
/// swift::Installer::new("Invoices", root.join("Invoices"))
///     .plugin(BincodePlugin)
///     .external_packages(&[serde])
///     .generate(&reflect!(Invoice)?)?;
///
/// let manifest = std::fs::read_to_string(root.join("Orders/Package.swift"))?;
/// assert!(manifest.contains(r#"path: "../Serde""#));
/// assert!(!root.join("Orders/Sources/Serde").exists());
/// # Ok(())
/// # }
/// ```
pub struct Installer {
    package_name: String,
    install_dir: PathBuf,
    targets: BTreeMap<String, BTreeSet<String>>,
    /// The targets of the modules the installer generated, so the manifest
    /// declares the package's own target only when the root module was one of
    /// them.
    modules: BTreeSet<String>,
    /// Plugin-provided dependency edges, keyed by target name.
    ///
    /// Kept apart from [`targets`](Self::targets) because these are raw
    /// `Target.Dependency` expressions (e.g.
    /// `.product(name: "Shared", package: "Shared")`): they must be written
    /// verbatim rather than quoted, and they must not be mistaken for local
    /// targets when deciding which targets are top-level.
    plugin_target_dependencies: BTreeMap<String, BTreeSet<String>>,
    /// The type names behind each edge of [`targets`](Self::targets), keyed by
    /// target and then by the target it depends on, for naming the types when
    /// the edges form a cycle.
    target_references: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    external_packages: ExternalPackages,
    platforms: Vec<String>,
    plugins: Vec<Arc<dyn EmitterPlugin<Swift>>>,
    /// Whether [`generate`](Self::generate) writes `Package.swift`.
    package_manifest: bool,
    /// Which types conform to `Hashable` and `Equatable`, decided once over
    /// the whole registry by [`generate`](Self::generate) and handed to every
    /// module's generator, so that a module holding a type from another one
    /// agrees with it on its conformance.
    conformance: Option<Arc<Conformance>>,
}

/// A module that the installer generates, with its plan. The checks that do not
/// need the items of the plugins read it.
struct Planned<'m> {
    /// The module's config as [`module::split`] gives it.
    split: &'m CodeGeneratorConfig,
    /// The module's registry.
    registry: &'m Registry,
    /// The module's plan.
    plan: ModulePlan<'m>,
}

/// A module that passed every check, which the installer can write.
struct Ready<'m> {
    /// The module's plan, with the items of the plugins.
    plan: CheckedPlan<ModulePlan<'m>>,
    /// The files of the items that go in their own file.
    item_files: Vec<ItemFile>,
}

impl Installer {
    /// Create a new installer for the given package name and output directory.
    ///
    /// Use the builder methods [`plugin`](Self::plugin) and
    /// [`external_packages`](Self::external_packages) to configure, then call
    /// [`generate`](Self::generate) to produce the output.
    #[must_use]
    pub fn new(package_name: &str, install_dir: impl AsRef<Path>) -> Self {
        Self {
            package_name: package_name.to_string(),
            install_dir: install_dir.as_ref().to_path_buf(),
            targets: BTreeMap::new(),
            modules: BTreeSet::new(),
            plugin_target_dependencies: BTreeMap::new(),
            target_references: BTreeMap::new(),
            external_packages: ExternalPackages::new(),
            platforms: vec![],
            plugins: vec![],
            package_manifest: true,
            conformance: None,
        }
    }

    /// Add a plugin to be used during code generation.
    ///
    /// If the plugin has a [`module_of`](EmitterPlugin::module_of) type, it
    /// writes only into the module of that type. To add a plugin that depends on
    /// a condition, use [`maybe_plugin`](Self::maybe_plugin).
    #[must_use]
    pub fn plugin<P: crate::generation::plugin::EmitterPlugin<Swift> + 'static>(
        mut self,
        plugin: P,
    ) -> Self {
        self.plugins.push(std::sync::Arc::new(plugin));
        self
    }

    /// Add `plugin` if there is one.
    ///
    /// With `None`, the installer does not change. Use it for a plugin that
    /// depends on a condition, and keep one chain of calls:
    ///
    /// **Rust**
    /// ```
    /// use facet_generate::generation::{bincode::BincodePlugin, swift};
    ///
    /// let serialize = true;
    /// let installer = swift::Installer::new("Example", "output")
    ///     .maybe_plugin(serialize.then_some(BincodePlugin));
    /// # let _ = installer;
    /// ```
    #[must_use]
    pub fn maybe_plugin<P: EmitterPlugin<Swift> + 'static>(self, plugin: Option<P>) -> Self {
        match plugin {
            Some(plugin) => self.plugin(plugin),
            None => self,
        }
    }

    /// Set external packages to reference.
    #[must_use]
    pub fn external_packages(mut self, packages: &[ExternalPackage]) -> Self {
        self.external_packages = packages
            .iter()
            .map(|d| (d.for_namespace.clone(), d.clone()))
            .collect();
        self
    }

    /// Set whether [`generate`](Self::generate) writes the package manifest,
    /// `Package.swift`.
    ///
    /// The default is `true`. If the project around the generated sources
    /// has its own manifest, pass `false`. The installer then writes the
    /// runtime and the sources only.
    /// [`make_manifest`](Self::make_manifest) still returns the manifest text.
    ///
    /// The installer does not delete files. With `false`, it does not delete
    /// a `Package.swift` that an earlier run wrote. The caller must delete it.
    ///
    /// With `false`, [`generate`](Self::generate) also accepts an external
    /// package at a [`PackageLocation::Url`] with no
    /// [`version`](ExternalPackage::version). Only the manifest uses the
    /// version.
    ///
    /// With `false`, the generated code still needs Swift 6.0 or later. Your own
    /// manifest selects the language mode.
    #[must_use]
    pub const fn package_manifest(mut self, package_manifest: bool) -> Self {
        self.package_manifest = package_manifest;
        self
    }

    /// Set the deployment targets declared by the generated `Package.swift`.
    ///
    /// Each entry is a raw SPM platform expression, e.g. `".iOS(.v16)"`; they
    /// are rendered, in order, as `platforms: [.iOS(.v16), .macOS(.v13)],`.
    /// With no entries the manifest has no `platforms:` line, which leaves SPM
    /// on its own defaults.
    ///
    /// A package with an `i128` or `u128` field needs at least `.macOS(.v15)`,
    /// `.iOS(.v18)`, `.watchOS(.v11)`, `.tvOS(.v18)` or `.visionOS(.v2)`, for each
    /// system on which it runs.
    #[must_use]
    pub fn platforms(mut self, platforms: &[String]) -> Self {
        self.platforms = platforms.to_vec();
        self
    }

    /// Generate all code for the given registry.
    ///
    /// This method:
    /// 1. Installs the appropriate runtimes based on the configured encoding
    /// 2. Splits the registry by namespace and installs each module
    /// 3. Writes the package manifest, unless
    ///    [`package_manifest`](Self::package_manifest) is `false`
    ///
    /// # Errors
    ///
    /// Returns an error if any file operation or code generation step fails.
    /// Also fails before writing anything when a plugin belongs to the module of
    /// a type (see [`module_of`](EmitterPlugin::module_of)) that is not in the
    /// registry, or that an external package supplies.
    ///
    /// Each plugin makes its items, with
    /// [`type_items`](EmitterPlugin::type_items) and
    /// [`module_items`](EmitterPlugin::module_items), only after every check of the
    /// registry, for every module. This method also fails before
    /// writing anything when a plugin cannot make its items, when an item has the
    /// same name as a type or another declaration, or when an item
    /// goes in a file that the module cannot have.
    ///
    /// A failed check is [`GenerationError::Invalid`], and its message says why. A failed file
    /// operation is [`GenerationError::Io`].
    ///
    /// Fails before writing anything when two modules would become the same
    /// target, or when a module would refer to another by a name that one of
    /// the types in scope there also has. Such output would not build, or
    /// would lose a module; the error names the namespace and what it
    /// collides with.
    ///
    /// Also fails before writing anything when the targets would depend on
    /// each other in a cycle, which `SwiftPM` rejects (the error names the
    /// types along it), and when an external package at a
    /// [`PackageLocation::Url`] has no [`version`](ExternalPackage::version),
    /// which the manifest needs to give `SwiftPM` a requirement. This last
    /// check applies only when [`package_manifest`](Self::package_manifest)
    /// is `true`.
    ///
    /// Also fails before writing anything when a generated module has a name
    /// that the generated code cannot use, such as a field renamed to start
    /// with a digit, or a map key or set element that is not `Hashable`.
    ///
    /// Also fails before writing anything when a plugin declares a reference to
    /// a type that is not in the registry.
    ///
    /// Two packages generated with `BincodePlugin` or `JsonPlugin` cannot both
    /// be in one app, because each declares a `Serde` target. See [sharing
    /// the runtime between packages](Self#sharing-the-runtime-between-packages).
    pub fn generate(mut self, registry: &Registry) -> Result<(), GenerationError> {
        let modules = module::split(&self.package_name, registry);
        let modules = self.prepare(registry, &modules)?;
        self.write(&modules)
    }

    /// Runs every check that [`generate`](Self::generate) runs before it writes,
    /// and does not write anything.
    ///
    /// Call it before you delete the output of an earlier run. Then you still have
    /// that output if a check fails. You do not have to call it only to generate,
    /// because `generate` runs the same checks.
    ///
    /// **Rust**
    /// ```
    /// use facet::Facet;
    /// use facet_generate::{generation::swift, reflect};
    ///
    /// #[derive(Facet)]
    /// struct Point {
    ///     x: u32,
    /// }
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// # let tmp = tempfile::tempdir()?;
    /// # let output = tmp.path().join("output");
    /// # std::fs::create_dir(&output)?;
    /// let registry = reflect!(Point)?;
    /// let installer = swift::Installer::new("Example", &output);
    ///
    /// installer.check(&registry)?;
    /// std::fs::remove_dir_all(&output)?;
    /// installer.generate(&registry)?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns the error that [`generate`](Self::generate) returns before it
    /// writes. `generate` can also fail later, with an error that this method
    /// does not find:
    ///
    /// - a file operation that fails
    /// - an error that a plugin returns from `module_helpers` or `type_body`.
    ///   This method does not call those hooks. It does call `type_items` and
    ///   `module_items`, so it finds an error from the items
    pub fn check(&self, registry: &Registry) -> Result<(), GenerationError> {
        let modules = module::split(&self.package_name, registry);
        self.copy().prepare(registry, &modules)?;
        Ok(())
    }

    /// A copy of this installer. [`check`](Self::check) gives it to
    /// [`prepare`](Self::prepare), which records data in the installer.
    fn copy(&self) -> Self {
        Self {
            package_name: self.package_name.clone(),
            install_dir: self.install_dir.clone(),
            targets: self.targets.clone(),
            modules: self.modules.clone(),
            plugin_target_dependencies: self.plugin_target_dependencies.clone(),
            target_references: self.target_references.clone(),
            external_packages: self.external_packages.clone(),
            platforms: self.platforms.clone(),
            plugins: self.plugins.clone(),
            package_manifest: self.package_manifest,
            conformance: self.conformance.clone(),
        }
    }

    /// Builds the plan of each module that the installer generates, and runs
    /// every check. `registry` is the whole registry, and `modules` are the
    /// modules split from it.
    ///
    /// This function does not write to the file system. It records the
    /// conformance and the dependencies of each target in the installer,
    /// because [`check_acyclic`](Self::check_acyclic) reads them.
    fn prepare<'m>(
        &mut self,
        registry: &Registry,
        modules: &'m BTreeMap<Module, Registry>,
    ) -> Result<Vec<Ready<'m>>, GenerationError> {
        plugin::check_modules_of_plugins(
            LANGUAGE,
            &self.plugins,
            modules,
            &self.external_packages,
        )?;
        self.check_targets(modules)?;

        // Decide conformance over the whole registry, because a module's types
        // can hold types from other modules.
        self.conformance = Some(Arc::new(Conformance::of(registry, &self.external_packages)));

        // Plan each module that the installer generates. A plan asks each
        // plugin for its references, one time for each module.
        let mut planned = Vec::new();
        for (m, module_registry) in modules {
            if self.is_external(m.config()) {
                continue;
            }
            let config = self.module_config(m.config());
            let plan = self.generator(&config).plan(module_registry)?;
            planned.push(Planned {
                split: m.config(),
                registry: module_registry,
                plan,
            });
        }

        self.check_namespaces(modules, &planned)?;
        // Only the manifest uses an external package's version.
        if self.package_manifest {
            self.check_external_packages()?;
        }

        // Record every target's dependencies before writing anything, so that
        // a cycle between them fails with the output directory untouched.
        for p in &planned {
            let module_name = p.split.module_name().to_upper_camel_case();
            self.record_dependencies(&module_name, p.split, &p.plan);
        }
        self.check_acyclic()?;

        // The checks of each module, and then the items of the plugins. Every
        // check above, which does not need the items, comes before this line.
        let checked = CheckedPlan::of_modules(planned.into_iter().map(|p| p.plan))?;

        // An item can have a file that the module cannot have, so render the
        // files before anything is written.
        checked
            .into_iter()
            .map(|plan| {
                let item_files = SwiftCodeGenerator::render_item_files(&plan)?;
                Ok(Ready { plan, item_files })
            })
            .collect()
    }

    /// Writes the runtime files, each module of `modules` and the package
    /// manifest. This function runs no check. The caller must call
    /// [`prepare`](Self::prepare) first, and give its result as `modules`.
    fn write(&mut self, modules: &[Ready]) -> Result<(), GenerationError> {
        if !self.external_packages.contains_key(SERDE_NAMESPACE) {
            let written = install::write_runtime_files(
                &self.install_dir,
                self.plugins.iter().flat_map(|p| p.runtime_files()),
            )?;
            self.record_serde_target(&written);
        }

        // Write each module from its plan.
        for Ready { plan, item_files } in modules {
            let module_name = plan.config().module_name().to_upper_camel_case();
            self.modules.insert(module_name.clone());
            self.write_module(&module_name, plan, item_files)?;
        }

        // Write the package manifest
        if self.package_manifest {
            let package_name = self.package_name.clone();
            self.write_manifest(&package_name)?;
        }

        Ok(())
    }

    /// Writes `Package.swift`, as [`make_manifest`](Self::make_manifest)
    /// renders it for `package_name`, to the output directory root. This
    /// function runs no check.
    fn write_manifest(&self, package_name: &str) -> Result<(), GenerationError> {
        let manifest = self.make_manifest(package_name);

        let manifest_path = self.install_dir.join("Package.swift");
        let mut file = std::fs::File::create(manifest_path)?;
        file.write_all(manifest.as_bytes())?;

        Ok(())
    }

    /// Fails when two modules become the same target, or when the root
    /// package is named like an external namespace.
    ///
    /// A module is an SPM target named after its namespace in
    /// `UpperCamelCase`. Two namespaces that differ only in case or in word
    /// separators (`kv` and `Kv`), or a namespace and the root package (`app`
    /// in package `App`), become the same target. Both would be written to
    /// `Sources/<Target>/`, and one would be lost. Targets that differ only in
    /// case are rejected too, whatever the file system, as they would share a
    /// directory on a case-insensitive one.
    ///
    /// Namespaces provided by external packages are not generated, so they
    /// are not checked for targets.
    ///
    /// It also fails when the root package is named exactly like a namespace
    /// that an external package provides, as that namespace's types would be
    /// merged into the root module (see [`module::split`]).
    fn check_targets(&self, modules: &BTreeMap<Module, Registry>) -> Result<(), GenerationError> {
        collision::check_root_package(LANGUAGE, &self.package_name, &self.external_packages)?;

        collision::check_files(
            LANGUAGE,
            modules
                .keys()
                .filter(|m| !self.is_external(m.config()))
                .map(|m| m.config().module_name())
                .map(|name| {
                    let target = name.to_upper_camel_case();
                    (
                        Origin::of_module(name, &self.package_name),
                        format!("Sources/{target}/{target}.swift"),
                    )
                }),
        )?;

        Ok(())
    }

    /// Fails when a module's name cannot be used as it is. `modules` are the
    /// modules split from the registry, and `planned` holds the plan of each
    /// module that the installer generates.
    ///
    /// A module's types are referred to from other modules as `Module.Type`.
    /// So this fails when:
    ///
    /// - a module refers to another by a name that a type in scope there also
    ///   has: one it declares, or one declared by any module it imports. Swift
    ///   finds the type before the module, so `Kv.Get` would look for `Get`
    ///   inside the type `Kv`. This covers a ROOT type named like a namespace,
    ///   a type named like its own namespace's module, and a type named like
    ///   the root package's module, which namespaced modules qualify ROOT
    ///   types with. A type of the `Swift` or `_Concurrency` module
    ///   (`string` for `String`, `error` for `Error`) is always in scope, so
    ///   it hides the module the same way. So does a type of the `Serde`
    ///   runtime (`serializer`) in a module that imports it, and a type that
    ///   `Foundation` brings into scope (`data` for `Data`) in a module that
    ///   imports `Foundation` itself.
    /// - a module is named like one the package imports: `Swift`, the
    ///   `Serde` runtime, `Foundation` when any module imports it, or one of
    ///   the SDK modules `Foundation` loads (`system` for `System`) when that
    ///   module imports `Foundation`, directly, through the runtime or through
    ///   another module, as it would then depend on itself.
    ///
    /// [`check_targets`](Self::check_targets) runs before this check.
    fn check_namespaces(
        &self,
        modules: &BTreeMap<Module, Registry>,
        planned: &[Planned],
    ) -> Result<(), GenerationError> {
        self.check_module_names(planned)?;

        let types: BTreeMap<&str, Vec<&QualifiedTypeName>> = modules
            .iter()
            .map(|(m, registry)| (m.config().module_name(), registry.keys().collect()))
            .collect();
        let runtime_types = naming::runtime_types(
            &self
                .plugins
                .iter()
                .flat_map(|p| p.runtime_files())
                .collect::<Vec<_>>(),
        );
        for Planned {
            split: config,
            registry,
            plan,
            ..
        } in planned
        {
            let module_config = plan.config();
            // What the module imports itself: a module's names are not in
            // scope in the modules that import it.
            let imports: Vec<String> = base_imports(module_config)
                .into_iter()
                .chain(plan.plugins().iter().flat_map(|p| p.imports(module_config)))
                .collect();
            // Every module this one imports, by the name it qualifies their
            // types with.
            let imported: Vec<&str> = module_config
                .external_definitions()
                .keys()
                .map(String::as_str)
                .collect();
            let in_scope = || {
                registry.keys().chain(
                    imported
                        .iter()
                        .flat_map(|name| types.get(name).into_iter().flatten().copied()),
                )
            };
            for &name in &imported {
                let qualifier = name.to_upper_camel_case();
                let origin = Origin::of_module(name, &self.package_name);
                let subject = format!(
                    "{origin} becomes the module `{qualifier}`, which qualifies its types in \
                     module `{}`",
                    config.module_name().to_upper_camel_case()
                );
                if let Some(hiding) = in_scope().find(|t| t.name == qualifier) {
                    return Err(collision::error(
                        LANGUAGE,
                        subject,
                        TypeName(hiding),
                        origin.rename_type(),
                    )
                    .into());
                }
                if let Some(collider) = builtin_type(&qualifier, &imports, &runtime_types) {
                    return Err(collision::error(
                        LANGUAGE,
                        subject,
                        collider,
                        origin.choose_namespace(),
                    )
                    .into());
                }
            }
        }

        Ok(())
    }

    /// Fails when a module is named like one the package imports (see
    /// [`check_namespaces`](Self::check_namespaces)). `planned` holds the
    /// plan of each module that the installer generates.
    fn check_module_names(&self, planned: &[Planned]) -> Result<(), GenerationError> {
        let imports_serde = planned.iter().any(|p| {
            p.plan
                .plugins()
                .iter()
                .any(|plugin| plugin.imports(p.plan.config()).iter().any(|i| i == "Serde"))
        });
        let imports_foundation = Self::modules_importing_foundation(planned);
        for p in planned {
            let name = p.split.module_name();
            let target = name.to_upper_camel_case();
            // Every module finds a target named `Foundation` in its place, but
            // another SDK module's name only breaks a module that imports
            // `Foundation`, which then imports it back.
            let sdk_module_breaks = if target == "Foundation" {
                !imports_foundation.is_empty()
            } else {
                imports_foundation.contains(name)
            };
            let collider = if target == "Swift" {
                Some("the standard library's module `Swift`".to_string())
            } else if target == "Serde" && imports_serde {
                Some("the runtime module `Serde`, which the generated code imports".to_string())
            } else if sdk_module_breaks {
                naming::FOUNDATION_MODULES
                    .binary_search_by_key(&target.as_str(), |(module, _)| module)
                    .ok()
                    .map(|i| {
                        format!(
                            "the SDK module `{target}`, {}, so the target would depend on itself",
                            naming::FOUNDATION_MODULES[i].1
                        )
                    })
            } else {
                None
            };
            if let Some(collider) = collider {
                let origin = Origin::of_module(name, &self.package_name);
                return Err(collision::error(
                    LANGUAGE,
                    format_args!("{origin} becomes the module `{target}`"),
                    collider,
                    origin.choose_namespace(),
                )
                .into());
            }
        }

        Ok(())
    }

    /// The generated modules that import `Foundation`, directly, through the
    /// Serde runtime, or through a module they import.
    fn modules_importing_foundation<'a>(planned: &[Planned<'a>]) -> BTreeSet<&'a str> {
        let mut importing: BTreeSet<&str> = planned
            .iter()
            .filter(|p| {
                let config = p.plan.config();
                base_imports(config)
                    .into_iter()
                    .chain(
                        p.plan
                            .plugins()
                            .iter()
                            .flat_map(|plugin| plugin.imports(config)),
                    )
                    .any(|i| i == "Foundation" || i == "Serde")
            })
            .map(|p| p.split.module_name())
            .collect();
        loop {
            let before = importing.len();
            for p in planned {
                if p.plan
                    .config()
                    .external_definitions()
                    .keys()
                    .any(|name| importing.contains(name.as_str()))
                {
                    importing.insert(p.split.module_name());
                }
            }
            if importing.len() == before {
                return importing;
            }
        }
    }

    /// The config a module is generated with: `config`, as split from the
    /// registry, with the installer's external packages, and with the root
    /// package as its parent when it is a namespaced module, which qualifies
    /// the ROOT types it references with the root package.
    fn module_config(&self, config: &CodeGeneratorConfig) -> CodeGeneratorConfig {
        install::flat_module_config(config, &self.package_name, &self.external_packages)
    }

    /// The generator for a module whose config is `config`, with the
    /// installer's plugins and, once decided, its conformance.
    fn generator<'a>(&self, config: &'a CodeGeneratorConfig) -> SwiftCodeGenerator<'a> {
        let mut generator = SwiftCodeGenerator::new(config).with_plugins(self.plugins.clone());
        if let Some(conformance) = &self.conformance {
            generator = generator.with_conformance(conformance.clone());
        }
        generator
    }

    /// Writes the source file and the files of the items of the target
    /// `module_name` from `plan`.
    fn write_module(
        &self,
        module_name: &str,
        plan: &CheckedPlan<ModulePlan>,
        item_files: &[ItemFile],
    ) -> Result<(), GenerationError> {
        let config = plan.config();
        let generator = self.generator(config);

        let dir_path = self.install_dir.join("Sources").join(module_name);
        std::fs::create_dir_all(&dir_path)?;
        let source_path = dir_path.join(module_file(config));

        install::write_file(&source_path, |w| generator.write_module(w, plan))?;

        // The files of the items are written beside the file of the module,
        // whether or not the serde runtime is external.
        for file in item_files {
            std::fs::write(dir_path.join(&file.file_name), &file.contents)?;
        }

        Ok(())
    }

    /// Records the dependencies of the target `module_name`, split from the
    /// registry as `config` and generated from `plan`: the targets
    /// whose types it references, the `Serde` runtime when a plugin imports
    /// it, and the edges the plugins add.
    fn record_dependencies(
        &mut self,
        module_name: &str,
        config: &CodeGeneratorConfig,
        plan: &ModulePlan,
    ) {
        let module_config = plan.config();
        let targets = self.targets.entry(module_name.to_string()).or_default();
        let references = self
            .target_references
            .entry(module_name.to_string())
            .or_default();
        for (target, types) in module_config.external_definitions() {
            targets.insert(target.to_upper_camel_case());
            references
                .entry(target.to_upper_camel_case())
                .or_default()
                .extend(types.iter().cloned());
        }

        // Depend on the Serde target only when a plugin imports it. A plugin
        // that imports no `Serde` writes no `Serde` target either (#231).
        if plan
            .plugins()
            .iter()
            .any(|p| p.imports(module_config).iter().any(|i| i == "Serde"))
        {
            targets.insert("Serde".to_string());
        }

        // Plugin-provided target edges (e.g. `.product(name: "Shared", …)`)
        // belong to this module's target, not to the runtime targets.
        let plugin_target_dependencies: Vec<String> = plan
            .plugins()
            .iter()
            .flat_map(|p| p.target_dependencies(config))
            .collect();
        if !plugin_target_dependencies.is_empty() {
            self.plugin_target_dependencies
                .entry(module_name.to_string())
                .or_default()
                .extend(plugin_target_dependencies);
        }
    }

    /// Fails when an external package at a URL has no
    /// [`version`](ExternalPackage::version). `SwiftPM` needs a requirement
    /// for a package it fetches, and the manifest gives it as
    /// `from: "<version>"`.
    fn check_external_packages(&self) -> Result<(), GenerationError> {
        for package in self.external_packages.values() {
            if let PackageLocation::Url(url) = &package.location
                && package.version.is_none()
            {
                return Err(invalid(format!(
                    "Swift: the external package for namespace `{}` at `{url}` has no \
                     version, and SwiftPM needs one to fetch it. Set its `version`, which \
                     the manifest writes as `from: \"<version>\"`, or give its location \
                     as a `PackageLocation::Path`",
                    package.for_namespace
                ))
                .into());
            }
        }
        Ok(())
    }

    /// Installs the Serde Swift runtime sources into the output directory and
    /// registers `Serde` as a local SPM target.
    ///
    /// Delegates to `BincodePlugin::runtime_files` which embeds the
    /// `Sources/Serde/` sources via `include_dir!`.  Most callers should
    /// prefer [`generate`](Self::generate).
    ///
    /// # Errors
    ///
    /// Returns an error if any file I/O fails.
    // Hidden: only the tests call this, and its shape differs by language.
    #[doc(hidden)]
    pub fn install_serde_runtime(&mut self) -> Result<(), GenerationError> {
        let written = install::write_runtime_files(
            &self.install_dir,
            EmitterPlugin::<Swift>::runtime_files(&BincodePlugin),
        )?;
        self.record_serde_target(&written);
        Ok(())
    }

    /// Records the `Serde` SPM target if one of the `written` runtime files
    /// is in `Sources/Serde/`.
    fn record_serde_target(&mut self, written: &[String]) {
        if written
            .iter()
            .any(|path| path.starts_with("Sources/Serde/"))
        {
            self.targets.entry("Serde".to_string()).or_default();
        }
    }

    /// Produce the contents of a `Package.swift` file.
    ///
    /// Builds the SPM manifest with targets (one per namespace plus any
    /// runtime targets), inter-target dependency edges, external package
    /// dependencies, and a library product with the target of each module.
    ///
    /// The manifest has only the targets that the installer recorded.
    /// [`install_module`](Self::install_module) records the target
    /// of a module and its dependencies. The installer records the `Serde`
    /// target when it writes the runtime. Call this function after those
    /// calls.
    ///
    /// The manifest declares tools version 6.0. So the package needs Swift 6.0
    /// (Xcode 16) or later, and its targets build in the Swift 6 language mode. The
    /// mode of a package that depends on it does not change.
    ///
    /// Each value that the caller gives (the package name, and the path, URL
    /// and version of an external package) is in a Swift string literal that
    /// escapes `"`, `\` and control characters. Because it escapes `\`, Swift
    /// does not read a `\(…)` as an interpolation. The platforms and the
    /// plugin dependencies are Swift expressions, which the manifest writes as
    /// they are.
    #[must_use]
    pub fn make_manifest(&self, package_name: &str) -> String {
        let all_targets = self.all_targets_with_package(package_name);
        let external_package_names = self.external_package_names();
        let library_targets_str =
            self.library_targets_str(package_name, &all_targets, &external_package_names);
        let targets = self.render_targets(&all_targets, &external_package_names);
        let dependencies_section = self.dependencies_section();
        let platforms_section = self.platforms_section();

        formatdoc! {r"
            // swift-tools-version: 6.0
            import PackageDescription

            let package = Package(
                name: {package},{platforms}
                products: [
                    .library(
                        name: {package},
                        targets: [{library_targets}]
                    )
                ],{dependencies}
                targets: [{targets}]
            )
            ",
            package = string_literal(&self.package_name),
            platforms = platforms_section,
            library_targets = library_targets_str,
            dependencies = dependencies_section,
            targets = format!("\n{}\n    ", targets.join("\n"))
        }
    }

    /// All targets keyed by name, plus a synthetic package-level target
    /// aggregating every namespace target (used to compute the library
    /// product's target list).
    ///
    /// The aggregate leaves out the package target itself and every target
    /// that depends on it (a namespaced module that references a ROOT type),
    /// which would otherwise make a cycle.
    ///
    /// When the installer generated modules but not the root one (every type
    /// is in a named namespace), there is no package target: it would have no
    /// sources, which `SwiftPM` rejects, and the library product lists only
    /// the namespace targets.
    fn all_targets_with_package(&self, package_name: &str) -> BTreeMap<String, BTreeSet<String>> {
        let mut all_targets = self.targets.clone();
        let package_target = package_name.to_upper_camel_case();

        if !self.modules.is_empty() && !self.modules.contains(&package_target) {
            return all_targets;
        }

        let mut package_targets = BTreeSet::new();
        for targets in all_targets.values() {
            for target in targets {
                let target = target.to_upper_camel_case();
                if target != package_target
                    && !self.depends_on(&target, &package_target, &mut BTreeSet::new())
                {
                    package_targets.insert(target);
                }
            }
        }
        all_targets.insert(package_target, package_targets);

        all_targets
    }

    /// Whether `target` depends on `dependency`, directly or through other
    /// targets.
    fn depends_on(&self, target: &str, dependency: &str, visited: &mut BTreeSet<String>) -> bool {
        if !visited.insert(target.to_string()) {
            return false;
        }
        self.targets.get(target).is_some_and(|dependencies| {
            dependencies
                .iter()
                .any(|d| d == dependency || self.depends_on(d, dependency, visited))
        })
    }

    /// Fails when the targets' dependencies form a cycle, which `SwiftPM`
    /// rejects: typically a namespaced module referencing a ROOT type while
    /// the root module references that namespace.
    fn check_acyclic(&self) -> Result<(), GenerationError> {
        let Some(cycle) = self.find_cycle() else {
            return Ok(());
        };

        let edges = cycle
            .windows(2)
            .map(|edge| {
                let types = self
                    .target_references
                    .get(&edge[0])
                    .and_then(|references| references.get(&edge[1]))
                    .map(|types| {
                        types
                            .iter()
                            .map(|t| format!("`{t}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                format!("`{}` references {types} in `{}`", edge[0], edge[1])
            })
            .collect::<Vec<_>>()
            .join("; ");

        Err(invalid(format!(
            "Swift targets cannot depend on each other in a cycle, and these would: \
             {edges}. Move the types that one of these targets references into a \
             namespace of their own (`#[facet(fg::namespace = \"…\")]`), which the \
             targets can both depend on"
        ))
        .into())
    }

    /// The first cycle in the targets' dependencies, as the targets along it,
    /// starting and ending with the same one.
    fn find_cycle(&self) -> Option<Vec<String>> {
        fn visit(
            targets: &BTreeMap<String, BTreeSet<String>>,
            target: &str,
            path: &mut Vec<String>,
            done: &mut BTreeSet<String>,
        ) -> Option<Vec<String>> {
            if let Some(start) = path.iter().position(|t| t == target) {
                let mut cycle = path[start..].to_vec();
                cycle.push(target.to_string());
                return Some(cycle);
            }
            if done.contains(target) {
                return None;
            }
            path.push(target.to_string());
            for dependency in targets.get(target).into_iter().flatten() {
                if let Some(cycle) = visit(targets, dependency, path, done) {
                    return Some(cycle);
                }
            }
            path.pop();
            done.insert(target.to_string());
            None
        }

        let mut done = BTreeSet::new();
        self.targets
            .keys()
            .find_map(|target| visit(&self.targets, target, &mut Vec::new(), &mut done))
    }

    /// Names of external dependencies to exclude from target creation.
    fn external_package_names(&self) -> BTreeSet<String> {
        self.external_packages
            .values()
            .map(|d| d.for_namespace.to_upper_camel_case())
            .collect()
    }

    /// The quoted, comma-joined list of targets in the library product.
    ///
    /// The product has each local target that comes from the registry: the
    /// package target and the target of each module, which a consumer can
    /// then import. It also has each target that no other target depends on.
    /// So a runtime target, such as `Serde`, is in the product only when it
    /// is the only target. The product never has an external package. If the
    /// list is empty, the product has the package target.
    fn library_targets_str(
        &self,
        package_name: &str,
        all_targets: &BTreeMap<String, BTreeSet<String>>,
        external_package_names: &BTreeSet<String>,
    ) -> String {
        let mut all_dependencies = BTreeSet::new();
        for dependencies in all_targets.values() {
            for dep in dependencies {
                all_dependencies.insert(dep.clone());
            }
        }

        let library_targets: Vec<String> = all_targets
            .keys()
            .filter(|name| {
                !external_package_names.contains(*name)
                    && (self.modules.contains(*name) || !all_dependencies.contains(*name))
            })
            .cloned()
            .collect();

        let library_targets = if library_targets.is_empty() {
            vec![package_name.to_string()]
        } else {
            library_targets
        };

        library_targets
            .iter()
            .map(|t| string_literal(t))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Render each local target's `.target(name:dependencies:)` declaration.
    fn render_targets(
        &self,
        all_targets: &BTreeMap<String, BTreeSet<String>>,
        external_package_names: &BTreeSet<String>,
    ) -> Vec<String> {
        all_targets
            .iter()
            .filter(|(name, _)| !external_package_names.contains(*name))
            .map(|(name, dependencies)| {
                // Local targets are quoted; plugin-provided edges are already
                // `Target.Dependency` expressions and go in verbatim.
                let dependencies = dependencies
                    .iter()
                    .map(|dep| format!(r#""{dep}""#))
                    .chain(
                        self.plugin_target_dependencies
                            .get(name)
                            .into_iter()
                            .flatten()
                            .cloned(),
                    )
                    .collect::<Vec<String>>()
                    .join(", ");

                let base_target = formatdoc! {r#"
                    .target(
                        name: "{name}",
                        dependencies: [{dependencies}]
                    ),"#};

                install::indent_lines("        ", &base_target)
            })
            .collect()
    }

    /// Package-level `dependencies:` section: the external packages, plus
    /// every `.package(...)` entry the plugins ask for (they arrive
    /// unindented).
    fn dependencies_section(&self) -> String {
        let dependencies: Vec<String> = self
            .external_packages
            .values()
            .cloned()
            .map(|d| ExternalPackage::to_swift(d, 2))
            .chain(
                plugin::manifest_dependencies(&self.plugins)
                    .iter()
                    .map(|d| install::indent_lines("        ", d)),
            )
            .collect();

        if dependencies.is_empty() {
            String::new()
        } else {
            format!(
                "\n    dependencies: [\n{}\n    ],",
                dependencies.join(",\n")
            )
        }
    }

    /// Package-level `platforms:` section, omitted entirely when empty so
    /// SPM falls back to its own defaults.
    fn platforms_section(&self) -> String {
        if self.platforms.is_empty() {
            String::new()
        } else {
            format!("\n    platforms: [{}],", self.platforms.join(", "))
        }
    }

    /// Returns `true` if an external package supplies the module split from
    /// the registry as `config`, so that the installer does not generate it.
    fn is_external(&self, config: &CodeGeneratorConfig) -> bool {
        install::is_external(&self.external_packages, config)
    }
}

/// The clause naming the type that hides a module qualified as `qualifier`
/// in a module that imports `imports`, if a builtin one does: a type of the
/// standard library, of the `Serde` runtime (whose types are `runtime_types`),
/// or one that `Foundation` brings into scope.
fn builtin_type(
    qualifier: &str,
    imports: &[String],
    runtime_types: &BTreeSet<String>,
) -> Option<String> {
    if naming::STDLIB_TYPES.binary_search(&qualifier).is_ok() {
        Some(format!(
            "the standard-library type `{qualifier}`, which Swift finds instead of the module"
        ))
    } else if imports.iter().any(|i| i == "Serde") && runtime_types.contains(qualifier) {
        Some(format!(
            "the runtime type `Serde.{qualifier}`, which Swift finds instead of the module"
        ))
    } else if imports.iter().any(|i| i == "Foundation") {
        FOUNDATION_TYPES
            .binary_search_by_key(&qualifier, |(name, _)| name)
            .ok()
            .map(|i| match FOUNDATION_TYPES[i].1 {
                "Foundation" => format!(
                    "the Foundation type `{qualifier}`, which Swift finds instead of the module"
                ),
                module => format!(
                    "the {module} type `{qualifier}`, which `Foundation` imports and Swift finds \
                     instead of the module"
                ),
            })
    } else {
        None
    }
}

impl Installer {
    /// Generate a single `.swift` source file for one namespace.
    ///
    /// Writes to `Sources/<Module>/<Module>.swift`. Skips namespaces that
    /// correspond to external packages. Tracks inter-target dependencies
    /// (external definitions, Serde runtime) for the manifest.
    ///
    /// This method checks only the one module that it writes. It does not run
    /// the checks that [`generate`](Installer::generate) runs before it writes
    /// anything. Examples are the checks that compare one module with
    /// another, the checks of the installer's settings and the check for a
    /// cycle between Swift targets. So this method can write a module, and a
    /// later call can then fail. To check all of the registry before anything
    /// is written, use `generate`.
    ///
    /// # Errors
    ///
    /// Fails when the module can't be generated, with
    /// [`GenerationError::Invalid`], or when a file operation fails, with
    /// [`GenerationError::Io`].
    pub fn install_module(
        &mut self,
        config: &CodeGeneratorConfig,
        registry: &Registry,
    ) -> std::result::Result<(), GenerationError> {
        if self.is_external(config) {
            return Ok(());
        }

        let module_name = config.module_name().to_upper_camel_case();
        self.modules.insert(module_name.clone());

        // A namespaced module qualifies the ROOT types it references with the
        // root package, whose target it then depends on.
        let updated_config = self.module_config(config);

        // The references the registry and the plugins make decide both the
        // module's imports and its target's dependencies, so the generator
        // plans the module one time and the installer reads the edges from
        // the plan.
        let generator = self.generator(&updated_config);
        let plan = generator.plan(registry)?;

        self.record_dependencies(&module_name, config, &plan);

        let plan = CheckedPlan::of_module(plan)?;
        let item_files = SwiftCodeGenerator::render_item_files(&plan)?;
        self.write_module(&module_name, &plan, &item_files)
    }

    /// Write `Package.swift` to the output directory root.
    ///
    /// # Errors
    ///
    /// Fails, without writing the manifest, when the targets' dependencies
    /// form a cycle, or when an external package at a URL has no version.
    /// [`generate`](Installer::generate) checks both before writing anything.
    pub fn install_manifest(&self, package_name: &str) -> std::result::Result<(), GenerationError> {
        self.check_external_packages()?;
        self.check_acyclic()?;
        self.write_manifest(package_name)
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "collision_tests.rs"]
mod collision_tests;
