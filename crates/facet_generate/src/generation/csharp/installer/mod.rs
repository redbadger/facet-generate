//! Project scaffolding for generated C# code.
//!
//! The [`Installer`] writes a complete, ready-to-build C# project:
//!
//! 1. **Runtime files** — installs `Unit.cs` and `StructuralEquality.cs`
//!    (core), then conditionally
//!    `ISerializer.cs`/`IDeserializer.cs`/error types (serde),
//!    `JsonSerde.cs` + `JsonHelpers.cs` (JSON), or
//!    `BincodeSerializer.cs`/`BincodeDeserializer.cs`/`IBincodeSerializable.cs`/
//!    `IBincodeDeserializable.cs` (Bincode). All placed under `Facet/Runtime/`
//!    subdirectories.
//!    An external `serde` package supplies the whole runtime, including
//!    `Unit.cs` and `StructuralEquality.cs`, so none of these files are
//!    installed when one is configured.
//!
//! 2. **Per-module source files** — splits the registry by namespace and writes
//!    each to `<dotted-path>/<LeafName>.cs`. C# uses file-scoped `namespace`
//!    declarations — each namespace becomes a directory matching the dotted
//!    module path, and cross-namespace references use fully qualified dotted
//!    names (e.g. `Company.Models.Shared.Child`).
//!
//! 3. **`.csproj` manifest** — generates an `MSBuild` project file targeting
//!    `net10.0` with `CommunityToolkit.Mvvm` as a base package reference,
//!    plus `NuGet` `PackageReference` (URL) or `ProjectReference` (path) for
//!    external packages and `PackageReference` entries from plugins.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    io::Write as _,
    path::{Path, PathBuf},
    sync::Arc,
};

use heck::ToUpperCamelCase as _;
use indoc::writedoc;

use crate::{
    Registry,
    generation::{
        CodeGeneratorConfig, ExternalPackage, ExternalPackages, GenerationError, PackageLocation,
        SERDE_NAMESPACE,
        checked_plan::CheckedPlan,
        collision::{self, Fix, Origin, TypeName},
        csharp::{
            CSharp, CSharpCodeGenerator, CSharpConfig,
            generator::{ModulePlan, module_file},
            naming,
        },
        install, invalid,
        module::{self, Module},
        naming::mentions,
        plugin::{self, EmitterPlugin, RuntimeFile},
        plugin_items::{self, DeclaredName, ItemFile, PluginItem},
        registry_references,
    },
    reflection::format::{Namespace, QualifiedTypeName},
};
/// The language name the collision errors begin with.
const LANGUAGE: &str = "C#";

/// A module that the installer generates, with its plan. The checks that do not
/// need the items of the plugins read it.
struct Planned<'m> {
    /// The module's registry.
    registry: &'m Registry,
    /// The config that the module's generator borrows, as
    /// [`Installer::module_config`] returns it.
    config: CodeGeneratorConfig,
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

/// Installer for generated source files in C#.
pub struct Installer {
    package_name: String,
    install_dir: PathBuf,
    external_packages: ExternalPackages,
    csharp_config: CSharpConfig,
    plugins: Vec<Arc<dyn EmitterPlugin<CSharp>>>,
    /// Whether [`generate`](Self::generate) writes `<package_name>.csproj`.
    package_manifest: bool,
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
            external_packages: ExternalPackages::new(),
            csharp_config: CSharpConfig::default(),
            plugins: vec![],
            package_manifest: true,
        }
    }

    /// Add a plugin to be used during code generation.
    ///
    /// If the plugin has a [`module_of`](EmitterPlugin::module_of) type, it
    /// writes only into the module of that type. To add a plugin that depends on
    /// a condition, use [`maybe_plugin`](Self::maybe_plugin).
    #[must_use]
    pub fn plugin<P: crate::generation::plugin::EmitterPlugin<CSharp> + 'static>(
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
    /// use facet_generate::generation::{bincode::BincodePlugin, csharp};
    ///
    /// let serialize = true;
    /// let installer = csharp::Installer::new("Example", "output")
    ///     .maybe_plugin(serialize.then_some(BincodePlugin));
    /// # let _ = installer;
    /// ```
    #[must_use]
    pub fn maybe_plugin<P: EmitterPlugin<CSharp> + 'static>(self, plugin: Option<P>) -> Self {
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
    /// `<package_name>.csproj`.
    ///
    /// The default is `true`. If the project around the generated sources
    /// has its own manifest, pass `false`. The installer then writes the
    /// runtime and the sources only.
    /// [`make_manifest`](Self::make_manifest) still returns the manifest text.
    ///
    /// The installer does not delete files. With `false`, it does not delete
    /// a `.csproj` file that an earlier run wrote. The caller must delete it.
    #[must_use]
    pub const fn package_manifest(mut self, package_manifest: bool) -> Self {
        self.package_manifest = package_manifest;
        self
    }

    /// Set the full CLR namespace supplied by an external package.
    ///
    /// `namespace` is the Rust namespace from `#[facet(fg::namespace = "...")]`.
    /// It must also have an [`external_packages`](Self::external_packages)
    /// entry. `clr_namespace` names the namespace of the external types
    /// exactly, with its root, for example `Company.Contracts.Geometry`.
    /// The generated code keeps its casing and escapes C# keywords.
    /// Each segment must be a plain CLR identifier. The installer rejects
    /// source Unicode escapes, formatting characters, comments and whitespace.
    ///
    /// Call this method once for each mapping. A later call for the same
    /// `namespace` replaces the earlier mapping. If a custom plugin qualifies
    /// types that it reflects itself, give it a
    /// [`CSharpConfig`] with the same mappings.
    ///
    /// This method does not change the `NuGet` package ID in
    /// [`ExternalPackage::module_name`], the project reference or the runtime
    /// namespaces. Without a mapping, references use the root namespace of
    /// the installer.
    #[must_use]
    pub fn external_namespace(mut self, namespace: &str, clr_namespace: &str) -> Self {
        self.csharp_config
            .external_namespaces
            .insert(namespace.to_string(), clr_namespace.to_string());
        self
    }

    /// Generate all code for the given registry.
    ///
    /// This method:
    /// 1. Splits the registry by namespace and checks each module that it
    ///    generates
    /// 2. Installs the core runtime and the runtimes of the active plugins,
    ///    unless an external `serde` package is configured, which supplies
    ///    the whole runtime
    /// 3. Installs each module
    /// 4. Writes the package manifest, unless
    ///    [`package_manifest`](Self::package_manifest) is `false`
    ///
    /// The installer does not generate a namespace that an external package
    /// provides. The checks of each module skip that namespace.
    ///
    /// # Errors
    ///
    /// Returns an error if any file operation or code generation step fails,
    /// and fails before writing anything when a namespace collides with a
    /// type, a builtin or another namespace's source file, or when a name in
    /// scope hides the first segment of a qualified type reference, or a
    /// mapped external CLR type conflicts with a generated declaration. Such
    /// output would not build, or would lose a module; the error names the
    /// namespace or package and what it collides with. It also fails before
    /// writing anything when a plugin declares a reference to a type that is
    /// not in the registry. It also fails before writing anything when a
    /// generated module has a name that the generated code cannot use, such
    /// as a field renamed to start with a digit. It also fails before writing
    /// anything when a generated module holds an `Option<Option<T>>`, which
    /// C# cannot declare. It also fails when two fields of a generated module
    /// would get the same property name. With the JSON plugin, it also fails
    /// before writing anything when a type holds a tuple of more than twelve
    /// elements, for which the JSON runtime has no converter. A format that a
    /// plugin declares gets the same two checks.
    ///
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
    pub fn generate(self, registry: &Registry) -> Result<(), GenerationError> {
        let modules = module::split(&self.package_name, registry);
        let modules = self.prepare(&modules)?;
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
    /// use facet_generate::{generation::csharp, reflect};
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
    /// let installer = csharp::Installer::new("Example", &output);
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
        self.prepare(&modules)?;
        Ok(())
    }

    /// Builds the plan of each module that the installer generates, and runs
    /// every check. `modules` are the modules split from the registry.
    ///
    /// This function does not write to the file system.
    fn prepare<'m>(
        &self,
        modules: &'m BTreeMap<Module, Registry>,
    ) -> Result<Vec<Ready<'m>>, GenerationError> {
        self.check_external_namespaces()?;
        plugin::check_modules_of_plugins(
            LANGUAGE,
            &self.plugins,
            modules,
            &self.external_packages,
        )?;
        let generated =
            install::nested_modules(modules, &self.package_name, &self.external_packages);

        // Plan each module that the installer generates. A plan checks the
        // external namespace mappings and asks each plugin for its
        // references, one time for each module.
        let mut planned = Vec::new();
        for (config, module_registry) in generated {
            let plan = self.generator(&config).plan(module_registry)?;
            planned.push(Planned {
                registry: module_registry,
                config,
                plan,
            });
        }
        self.check_namespaces(modules, &planned)?;
        // This check also reads the items, so it runs again below.
        let modules_without_items: Vec<_> =
            planned.iter().map(|p| (&p.plan, &[] as &[_])).collect();
        self.check_mapped_type_names(modules, &modules_without_items)?;
        self.check_references(&planned)?;

        // The checks of each module, and then the items of the plugins. Every
        // check above, which does not need the items, comes before this line.
        let checked = CheckedPlan::of_modules(planned.into_iter().map(|p| p.plan))?;

        // The checks of the installer that read the items.
        let modules_with_items: Vec<_> = checked.iter().map(|p| (&**p, &**p.items())).collect();
        self.check_mapped_type_names(modules, &modules_with_items)?;

        // An item can have a file that the module cannot have, so render the
        // files before anything is written.
        checked
            .into_iter()
            .map(|plan| {
                let item_files = CSharpCodeGenerator::render_item_files(&plan)?;
                Ok(Ready { plan, item_files })
            })
            .collect()
    }

    /// Writes the runtime files, each module of `modules` and the package
    /// manifest. This function runs no check. The caller must call
    /// [`prepare`](Self::prepare) first, and give its result as `modules`.
    fn write(&self, modules: &[Ready]) -> Result<(), GenerationError> {
        // An external serde package supplies the whole runtime, Unit.cs and
        // StructuralEquality.cs included. Otherwise both are required even
        // with no plugins: Format::Unit maps to the C# Unit struct, and a
        // variant record compares a bytes or collection field with
        // StructuralEquality.
        if !self.external_packages.contains_key(SERDE_NAMESPACE) {
            self.install_core_runtime()?;

            // Plugins share the core and serde files, so each is written once.
            install::write_runtime_files(
                &self.install_dir,
                self.plugins.iter().flat_map(|p| p.runtime_files()),
            )?;
        }

        // Write each module from its plan.
        for Ready { plan, item_files } in modules {
            self.write_module(plan, item_files)?;
        }

        if self.package_manifest {
            let package_name = self.package_name.clone();
            self.install_manifest(&package_name)?;
        }

        Ok(())
    }

    /// Fails when a namespace's module cannot be generated as it is named.
    ///
    /// A namespace becomes the C# namespace `<RootPackage>.<Namespace>`, in
    /// `UpperCamelCase`, written to `<root/package>/<namespace>/<Namespace>.cs`,
    /// and it is a member of the root package's namespace, which every
    /// generated module is nested in. So this fails when:
    ///
    /// - a namespace becomes the name of a ROOT type (`kv` beside `Kv`), which
    ///   the root package's namespace cannot hold both of (CS0101).
    /// - a namespace becomes the name of a builtin that the generated code
    ///   writes unqualified (`unit` for `Unit`), when the registry has a
    ///   format that writes it, or a plugin declares one: every module would
    ///   find the namespace instead.
    /// - two modules' source files differ only in case (namespaces `kv` and
    ///   `Kv`), which are the same file on a case-insensitive file system, so
    ///   one module would be lost. These are rejected whatever the file
    ///   system, so that the output does not depend on where it is generated.
    ///
    /// `planned` holds each module that the installer generates. Namespaces
    /// provided by external packages are not generated, so they are not
    /// checked.
    ///
    /// It also fails when the root package is named exactly like a namespace
    /// that an external package provides, as that namespace's types would be
    /// merged into the root module (see [`module::split`]).
    ///
    /// [`prepare`](Self::prepare) runs this check after it plans every
    /// module. [`check_references`](Self::check_references) runs after this
    /// check.
    fn check_namespaces(
        &self,
        modules: &BTreeMap<Module, Registry>,
        planned: &[Planned],
    ) -> Result<(), GenerationError> {
        collision::check_root_package(LANGUAGE, &self.package_name, &self.external_packages)?;
        let root_types = install::root_types(planned.iter().map(|p| (&p.config, p.registry)));
        let namespaces = namespaces(planned.iter().map(|p| &p.config));

        for (namespace, csharp_namespace, name) in &namespaces {
            let subject = format!("namespace \"{namespace}\" becomes `{csharp_namespace}`");
            if let Some(declared) = root_types
                .iter()
                .find(|t| &t.name.to_upper_camel_case() == name)
            {
                return Err(collision::error(
                    LANGUAGE,
                    subject,
                    TypeName(declared),
                    Origin::Namespace(namespace).rename_type(),
                )
                .into());
            }
            if let Some((builtin, _)) = naming::QUALIFIED_FORMATS.iter().find(|(bare, uses)| {
                bare == name
                    && (modules
                        .values()
                        .flat_map(Registry::values)
                        .any(|container| mentions(container, *uses))
                        || planned
                            .iter()
                            .flat_map(|p| p.plan.config().declared_formats())
                            .any(|d| mentions(&d.format, *uses)))
            }) {
                return Err(collision::error(
                    LANGUAGE,
                    subject,
                    format_args!(
                        "the builtin `{builtin}`, which the generated code writes unqualified, \
                         so every module in `{}` would find the namespace instead",
                        naming::namespace_name(&self.package_name)
                    ),
                    Fix::ChooseNamespace,
                )
                .into());
            }
        }

        collision::check_files(
            LANGUAGE,
            planned.iter().map(|p| {
                (
                    Origin::of_namespace(p.config.namespace(), &self.package_name),
                    Self::source_path(&p.config),
                )
            }),
        )?;

        Ok(())
    }

    /// Fails when a module writes a qualified type reference whose first
    /// segment is the name of a type or namespace in scope there. That is a
    /// type the module declares, a ROOT type, or a namespace (a ROOT type
    /// `Example` in package `Example`, or namespace `app` in package `App`). C#
    /// would look the rest of the reference up in it.
    ///
    /// `planned` holds each module that the installer generates.
    /// [`check_namespaces`](Self::check_namespaces) runs before this check.
    fn check_references(&self, planned: &[Planned]) -> Result<(), GenerationError> {
        let root_types = install::root_types(planned.iter().map(|p| (&p.config, p.registry)));
        let namespaces = namespaces(planned.iter().map(|p| &p.config));
        for p in planned {
            self.check_qualified_references(&p.config, p.registry, &root_types, &namespaces)?;
        }

        Ok(())
    }

    /// An alias qualifier bypasses lexical shadowing, but cannot distinguish
    /// a generated declaration from an imported type with the same CLR name.
    /// Check exact names and type/namespace prefixes before writing anything.
    ///
    /// `generated` holds the plan of each module that the installer generates,
    /// with the items of the module. [`prepare`](Self::prepare) runs this check
    /// two times: without items before the plugins make them, and then with them.
    fn check_mapped_type_names(
        &self,
        modules: &BTreeMap<Module, Registry>,
        generated: &[(&ModulePlan, &[PluginItem])],
    ) -> Result<(), GenerationError> {
        if self.csharp_config.external_namespaces.is_empty() {
            return Ok(());
        }
        let declarations = self.generated_clr_types(generated)?;
        let namespaces: BTreeSet<_> = declarations
            .keys()
            .filter_map(|name| name.rsplit_once('.').map(|(namespace, _)| namespace))
            .flat_map(namespace_prefixes)
            .map(str::to_string)
            .collect();

        for (module, registry) in modules {
            let Namespace::Named(namespace) = module.config().namespace() else {
                continue;
            };
            let Some(mapped) = self.csharp_config.external_namespaces.get(namespace) else {
                continue;
            };
            // Verbatim identifiers (@Name) and ordinary identifiers (Name)
            // have the same CLR identity. Preserve casing when comparing.
            let mapped = clr_identity(mapped);
            for external in registry.keys() {
                let path = format!("{mapped}.{}", external.name.to_upper_camel_case());
                if let Some((local_path, local)) = namespace_prefixes(&path)
                    .find_map(|prefix| declarations.get(prefix).map(|local| (prefix, local)))
                {
                    let message = format!(
                        "C#: external {} maps to `{path}`, which conflicts with generated {local} (`{local_path}`). \
                         Rename the generated type or choose a different external CLR namespace",
                        TypeName(external),
                    );
                    return Err(invalid(message).into());
                }
                if namespaces.contains(&path) {
                    return Err(invalid(format!(
                        "C#: external {} maps to `{path}`, which is a generated namespace. \
                         Choose a different external CLR namespace",
                        TypeName(external),
                    ))
                    .into());
                }
            }
        }
        Ok(())
    }

    /// Inventory installed runtime types, reflected types and module helpers
    /// using the config of each plan, which the module is written with. The
    /// inventory also has the items of `generated`.
    fn generated_clr_types(
        &self,
        generated: &[(&ModulePlan, &[PluginItem])],
    ) -> Result<BTreeMap<String, String>, GenerationError> {
        let mut declarations = BTreeMap::new();
        if !self.external_packages.contains_key(SERDE_NAMESPACE) {
            declarations.insert(
                naming::CORE_UNIT.to_string(),
                format!("runtime declaration `{}`", naming::CORE_UNIT),
            );
            for name in self
                .plugins
                .iter()
                .flat_map(|plugin| plugin.runtime_declarations())
            {
                if !naming::plain_clr_type_name(&name) {
                    return Err(invalid(format!(
                        "C#: runtime declaration {name:?} requires a plain CLR type name"
                    ))
                    .into());
                }
                declarations.insert(clr_identity(&name), format!("runtime declaration `{name}`"));
            }
        }
        for (plan, items) in generated {
            let namespace = naming::namespace_name(plan.config().module_name());
            for name in plan.registry().keys() {
                declarations.insert(
                    format!("{namespace}.{}", name.name.to_upper_camel_case()),
                    TypeName(name).to_string(),
                );
            }
            let declared = plugin_items::declared_names(plan.plugins(), plan.config(), items);
            for DeclaredName { name, .. } in declared {
                if !naming::plain_type_identifier(&name) {
                    return Err(invalid(format!(
                        "C#: module declaration {name:?} requires a plain CLR type identifier"
                    ))
                    .into());
                }
                declarations
                    .entry(clr_identity(&format!("{namespace}.{name}")))
                    .or_insert_with(|| format!("plugin declaration `{name}` in `{namespace}`"));
            }
        }
        Ok(declarations)
    }

    /// Fails when `registry`'s module writes a qualified type reference whose
    /// first segment is the name of a type or namespace in scope there: a
    /// type the module declares, a ROOT type (`root_types`), or a namespace
    /// (`namespaces`, each with the C# namespace it becomes and its last
    /// segment). C# resolves the first segment through ordinary lookup, so it
    /// would look the rest of the reference up in that type or namespace.
    fn check_qualified_references(
        &self,
        config: &CodeGeneratorConfig,
        registry: &Registry,
        root_types: &[&QualifiedTypeName],
        namespaces: &[(&str, String, String)],
    ) -> Result<(), GenerationError> {
        for reference in registry_references(registry) {
            let qualified = self.csharp_config.requalify(config, &reference);
            let Namespace::Named(path) = &qualified.namespace else {
                continue;
            };
            // Explicit external names bypass lexical shadowing. Full CLR
            // name conflicts were checked by check_mapped_type_names.
            if path.starts_with("global::") {
                continue;
            }
            let path = naming::namespace_name(path);
            let first = path.split('.').next().unwrap_or(&path);
            let subject = format!(
                "`{}` refers to {} as `{path}.{}`, whose first segment is `{first}`",
                naming::namespace_name(config.module_name()),
                TypeName(&reference),
                qualified.name.to_upper_camel_case(),
            );
            if let Some(hiding) = registry
                .keys()
                .chain(root_types.iter().copied())
                .find(|t| t.name.to_upper_camel_case() == first)
            {
                return Err(collision::error(
                    LANGUAGE,
                    subject,
                    TypeName(hiding),
                    Fix::RenameTypeOrPackage,
                )
                .into());
            }
            if let Some((namespace, csharp_namespace, _)) =
                namespaces.iter().find(|(_, _, name)| name == first)
            {
                return Err(collision::error(
                    LANGUAGE,
                    subject,
                    format_args!("namespace \"{namespace}\", which becomes `{csharp_namespace}`"),
                    Fix::ChooseNamespaceOrPackage,
                )
                .into());
            }
        }

        Ok(())
    }

    /// Rejects mappings that are not valid before the installer writes files.
    ///
    /// The generator checks the mappings again in the plan of each module.
    /// This check runs first, so its error comes before the errors of the
    /// other checks.
    fn check_external_namespaces(&self) -> Result<(), GenerationError> {
        for namespace in self.csharp_config.external_namespaces.keys() {
            if !self.external_packages.contains_key(namespace) {
                return Err(invalid(format!(
                    "C#: external namespace mapping for \"{namespace}\" requires an external \
                     package entry"
                ))
                .into());
            }
        }
        self.csharp_config.check_spelling()?;
        Ok(())
    }

    /// Where [`install_module`](Self::install_module) writes the
    /// module for `config`, relative to the install directory, with `/` as
    /// the separator: the module name's directory, and a file named after its
    /// last segment.
    fn source_path(config: &CodeGeneratorConfig) -> String {
        let directory = config.module_name().replace('.', "/");
        format!("{directory}/{}", module_file(config))
    }

    /// The config a module is generated with: `config`, with the installer's
    /// external packages.
    fn module_config(&self, config: CodeGeneratorConfig) -> CodeGeneratorConfig {
        config.with_external_packages(self.external_packages.clone())
    }

    /// A generator for the module config `config`, with this installer's C#
    /// settings and plugins.
    fn generator<'a>(&self, config: &'a CodeGeneratorConfig) -> CSharpCodeGenerator<'a> {
        CSharpCodeGenerator::new(config)
            .with_csharp_config(self.csharp_config.clone())
            .with_plugins(self.plugins.clone())
    }

    /// Writes the source file of the module of `plan`, and the files of its
    /// items, into the module's namespace directory.
    fn write_module(
        &self,
        plan: &CheckedPlan<ModulePlan>,
        item_files: &[ItemFile],
    ) -> Result<(), GenerationError> {
        let config = plan.config();
        let module_path = config.module_name().replace('.', "/");
        let module_dir = self.install_dir.join(module_path);
        std::fs::create_dir_all(&module_dir)?;

        let source_path = module_dir.join(module_file(config));

        let generator = self.generator(config);
        install::write_file(&source_path, |w| generator.write_module(w, plan))?;

        // The files of the items are written into the namespace directory of the
        // module, beside the file of the module.
        for file in item_files {
            std::fs::write(module_dir.join(&file.file_name), &file.contents)?;
        }

        Ok(())
    }

    /// Produce the contents of a `.csproj` project file.
    ///
    /// The manifest includes a base `CommunityToolkit.Mvvm` `NuGet` reference,
    /// plus any external `NuGet` `PackageReference` (URL) or `ProjectReference`
    /// (path) entries configured via [`external_packages`](Self::external_packages),
    /// and any plugin dependencies returned by
    /// [`manifest_dependencies`](crate::generation::plugin::EmitterPlugin::manifest_dependencies).
    /// Each line of a plugin dependency is indented. Duplicate
    /// `PackageReference` entries are written once, in the order first seen.
    ///
    /// A URL package's `PackageReference` is named by its
    /// [`module_name`](ExternalPackage::module_name) when it has one, and
    /// otherwise by the package ID read from its URL (`Acme.Contracts` from
    /// `https://www.nuget.org/packages/Acme.Contracts/2.4.1`), or by its
    /// namespace when the URL names none. Its version is its
    /// [`version`](ExternalPackage::version), or the version in its URL, or
    /// `1.0.0`.
    ///
    /// The manifest escapes each value that the caller gives (the root
    /// namespace, and the path, package ID and version of an external
    /// package) first for `MSBuild` and then for XML. The `MSBuild` escape
    /// changes `%`, `$`, `@`, `'`, `;`, `?` and `*` to `%xx`, because `MSBuild`
    /// expands `$(…)` and `@(…)`, splits an item at `;` and reads `?` and `*`
    /// as wildcards. The XML escape changes `&`, `<`, `>` and `"`.
    #[must_use]
    pub fn make_manifest(&self, package_name: &str) -> String {
        let mut package_references = vec![
            "    <PackageReference Include=\"CommunityToolkit.Mvvm\" Version=\"8.4.2\" />"
                .to_string(),
        ];
        let mut project_references = Vec::new();

        for external_package in self.external_packages.values() {
            match &external_package.location {
                PackageLocation::Path(path) => {
                    project_references.push(format!(
                        "    <ProjectReference Include=\"{}\" />",
                        msbuild_text(path)
                    ));
                }
                PackageLocation::Url(url) => {
                    let from_url = NuGetUrl::parse(url);
                    let package_name = external_package
                        .module_name
                        .as_deref()
                        .or(from_url.id)
                        .unwrap_or(&external_package.for_namespace);

                    let version = external_package
                        .version
                        .as_deref()
                        .or(from_url.version)
                        .unwrap_or("1.0.0");

                    package_references.push(format!(
                        "    <PackageReference Include=\"{}\" Version=\"{}\" />",
                        msbuild_text(package_name),
                        msbuild_text(version)
                    ));
                }
            }
        }

        package_references.extend(
            self.plugins
                .iter()
                .flat_map(|plugin| plugin.manifest_dependencies())
                .map(|dependency| install::indent_lines("    ", &dependency)),
        );

        // NuGet warns about a package that is referenced twice (NU1504).
        let mut seen = BTreeSet::new();
        package_references.retain(|line| seen.insert(line.clone()));

        let package_refs = package_references.join("\n");
        let root_namespace = msbuild_text(package_name);
        let mut manifest = String::new();
        writedoc!(
            &mut manifest,
            r#"
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFramework>net10.0</TargetFramework>
                <ImplicitUsings>enable</ImplicitUsings>
                <Nullable>enable</Nullable>
                <RootNamespace>{root_namespace}</RootNamespace>
              </PropertyGroup>

              <ItemGroup>
            {package_refs}
              </ItemGroup>
            "#
        )
        .expect("writing to String cannot fail");

        if !project_references.is_empty() {
            let project_refs = project_references.join("\n");
            writedoc!(
                &mut manifest,
                r"

                  <ItemGroup>
                {project_refs}
                  </ItemGroup>
                "
            )
            .expect("writing to String cannot fail");
        }

        writedoc!(
            &mut manifest,
            r"
            </Project>
            "
        )
        .expect("writing to String cannot fail");

        manifest
    }

    fn install_core_runtime(&self) -> std::result::Result<(), GenerationError> {
        self.install_runtime_file(
            "Facet/Runtime/Serde/Unit.cs",
            include_str!("../../../../runtime/csharp/core/Unit.cs"),
        )?;
        self.install_runtime_file(
            "Facet/Runtime/Serde/StructuralEquality.cs",
            include_str!("../../../../runtime/csharp/core/StructuralEquality.cs"),
        )?;
        Ok(())
    }

    fn install_runtime_file(
        &self,
        relative_path: &str,
        content: &str,
    ) -> std::result::Result<(), GenerationError> {
        let full_path = self.install_dir.join(relative_path);
        if let Some(parent) = full_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut file = std::fs::File::create(full_path)?;
        file.write_all(content.as_bytes())?;
        Ok(())
    }

    /// Returns `true` if an external package supplies the module split from
    /// the registry as `config`, so that the installer does not generate it.
    fn is_external(&self, config: &CodeGeneratorConfig) -> bool {
        install::is_external(&self.external_packages, config)
    }
}

impl Installer {
    /// Generate a single `.cs` source file for one namespace.
    ///
    /// The directory path is derived from the dotted module name (dots become
    /// path separators). External packages are skipped — they are expected to
    /// be provided by `NuGet` or project references. It checks the module
    /// before it creates the file.
    ///
    /// This method checks only the one module that it writes. It does not run
    /// the checks that [`generate`](Installer::generate) runs before it writes
    /// anything. Examples are the checks that compare one module with
    /// another and the checks of the installer's settings. So this
    /// method can write a module, and a later call can then fail. To check all
    /// of the registry before anything is written, use `generate`.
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
        let updated_config = self.module_config(config.clone());
        let generator = self.generator(&updated_config);
        let plan = CheckedPlan::of_module(generator.plan(registry)?)?;
        let item_files = CSharpCodeGenerator::render_item_files(&plan)?;
        self.write_module(&plan, &item_files)
    }

    /// Write the `.csproj` manifest to the output directory.
    ///
    /// # Errors
    ///
    /// Fails when the file can't be written.
    pub fn install_manifest(&self, package_name: &str) -> std::result::Result<(), GenerationError> {
        let manifest = self.make_manifest(package_name);

        let manifest_path = self.install_dir.join(format!("{package_name}.csproj"));
        let mut file = std::fs::File::create(manifest_path)?;
        file.write_all(manifest.as_bytes())?;

        Ok(())
    }
}

/// The `NuGet` package ID and version that a package URL names, as far as
/// they can be read from it.
#[derive(Debug, PartialEq, Eq)]
struct NuGetUrl<'a> {
    id: Option<&'a str>,
    version: Option<&'a str>,
}

impl<'a> NuGetUrl<'a> {
    /// Reads the package ID and version from `url`, ignoring its query,
    /// fragment and any trailing slash:
    ///
    /// - a `.nupkg` file name, `<id>.<version>.nupkg`, gives both;
    /// - otherwise a `packages/<id>[/<version>]` path, as on the `nuget.org`
    ///   gallery, or `package/<id>[/<version>]`, as in the v2 API's
    ///   `api/v2/package/<id>/<version>`, gives the segment after it and the
    ///   version after that, if there is one;
    /// - otherwise the last path segment is the ID, unless it is a version,
    ///   when it is the version and the segment before it is the ID.
    fn parse(url: &'a str) -> Self {
        let url = url.split(['?', '#']).next().unwrap_or(url);
        // Only the path: the scheme and host are never the package.
        let path = url.split_once("://").map_or(url, |(_, rest)| {
            rest.split_once('/').map_or("", |(_, path)| path)
        });
        let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

        if let Some(file) = segments.last()
            && let Some(stem) = strip_suffix_ignore_case(file, ".nupkg")
        {
            // The ID ends where a version begins: at the first dot whose rest
            // is a version.
            let split = stem
                .match_indices('.')
                .map(|(i, _)| i)
                .find(|&i| i > 0 && is_version(&stem[i + 1..]));
            return match split {
                Some(i) => Self {
                    id: Some(&stem[..i]),
                    version: Some(&stem[i + 1..]),
                },
                None => Self {
                    id: Some(stem).filter(|s| !s.is_empty()),
                    version: None,
                },
            };
        }

        let version_at = |i: usize| segments.get(i).copied().filter(|s| is_version(s));
        if let Some(i) = segments
            .iter()
            .rposition(|s| s.eq_ignore_ascii_case("packages") || s.eq_ignore_ascii_case("package"))
            && let Some(id) = segments.get(i + 1)
        {
            return Self {
                id: Some(id),
                version: version_at(i + 2),
            };
        }

        match segments.as_slice() {
            [.., id, version] if is_version(version) && !is_version(id) => Self {
                id: Some(id),
                version: Some(version),
            },
            [.., version] if is_version(version) => Self {
                id: None,
                version: Some(version),
            },
            [.., id] => Self {
                id: Some(id),
                version: None,
            },
            [] => Self {
                id: None,
                version: None,
            },
        }
    }
}

/// `s` without `suffix`, compared ignoring ASCII case.
fn strip_suffix_ignore_case<'a>(s: &'a str, suffix: &str) -> Option<&'a str> {
    let at = s.len().checked_sub(suffix.len())?;
    (s.is_char_boundary(at) && s[at..].eq_ignore_ascii_case(suffix)).then(|| &s[..at])
}

/// `value` as text in a `.csproj`: in an attribute or in the text of an
/// element.
///
/// Two escapes are necessary. First the `MSBuild` escape changes `%`, `$`,
/// `@`, `'`, `;`, `?` and `*` to `%xx` (the hex code of the character).
/// The function reads each character one time, so it does not escape the
/// `%` of an escape again. `MSBuild` reads the text
/// of a property and the attributes of an item after it parses the XML: it
/// expands `$(…)`, `@(…)` and `%(…)`, splits an item at `;`, and reads `?`
/// and `*` as wildcards. Then the XML escape changes `&`, `<`, `>` and `"`
/// to entities, so that the file is XML that is correct. Letters, digits,
/// `.`, `-`, `/` and `+` do not change.
pub(crate) fn msbuild_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '%' | '$' | '@' | '\'' | ';' | '?' | '*' => {
                write!(out, "%{:02X}", u32::from(c)).expect("writing to String cannot fail");
            }
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

/// Whether `s` is a `NuGet` package version: one to four dot-separated
/// numbers (`2.4.1`), then optionally a `-` pre-release label and a `+`
/// build metadata label, each of dot-separated alphanumerics and hyphens.
fn is_version(s: &str) -> bool {
    let (rest, metadata) = s.split_once('+').map_or((s, None), |(r, m)| (r, Some(m)));
    let (core, label) = rest
        .split_once('-')
        .map_or((rest, None), |(c, l)| (c, Some(l)));
    let numbers = core.split('.').collect::<Vec<_>>();
    let is_label = |label: &str| {
        label.split('.').all(|part| {
            !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
    };
    (1..=4).contains(&numbers.len())
        && numbers
            .iter()
            .all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        && label.is_none_or(is_label)
        && metadata.is_none_or(is_label)
}

/// Each namespace among the module configs `configs`, with the C# namespace
/// it becomes and its last segment.
fn namespaces<'c>(
    configs: impl Iterator<Item = &'c CodeGeneratorConfig>,
) -> Vec<(&'c str, String, String)> {
    configs
        .filter_map(|config| match config.namespace() {
            Namespace::Root => None,
            Namespace::Named(namespace) => Some((
                namespace.as_str(),
                naming::namespace_name(config.module_name()),
                namespace.to_upper_camel_case(),
            )),
        })
        .collect()
}

/// A CLR path and each of its namespace/type prefixes, at segment boundaries.
fn namespace_prefixes(path: &str) -> impl Iterator<Item = &str> {
    std::iter::once(path).chain(path.match_indices('.').map(|(index, _)| &path[..index]))
}

/// Verbatim-identifier markers are source syntax, not part of a CLR name.
fn clr_identity(path: &str) -> String {
    path.split('.')
        .map(|part| part.strip_prefix('@').unwrap_or(part))
        .collect::<Vec<_>>()
        .join(".")
}

/// The core and serde C# runtime sources, which each codec plugin installs
/// before its own runtime sources.
pub(crate) fn serde_runtime_files() -> Vec<RuntimeFile> {
    vec![
        RuntimeFile {
            relative_path: "Facet/Runtime/Serde/Unit.cs".to_string(),
            contents: include_bytes!("../../../../runtime/csharp/core/Unit.cs").to_vec(),
        },
        RuntimeFile {
            relative_path: "Facet/Runtime/Serde/ISerializer.cs".to_string(),
            contents: include_bytes!("../../../../runtime/csharp/serde/ISerializer.cs").to_vec(),
        },
        RuntimeFile {
            relative_path: "Facet/Runtime/Serde/IDeserializer.cs".to_string(),
            contents: include_bytes!("../../../../runtime/csharp/serde/IDeserializer.cs").to_vec(),
        },
        RuntimeFile {
            relative_path: "Facet/Runtime/Serde/DeserializationError.cs".to_string(),
            contents: include_bytes!("../../../../runtime/csharp/serde/DeserializationError.cs")
                .to_vec(),
        },
        RuntimeFile {
            relative_path: "Facet/Runtime/Serde/SerializationError.cs".to_string(),
            contents: include_bytes!("../../../../runtime/csharp/serde/SerializationError.cs")
                .to_vec(),
        },
    ]
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "collision_tests.rs"]
mod collision_tests;

#[cfg(test)]
mod external_namespace_tests;
