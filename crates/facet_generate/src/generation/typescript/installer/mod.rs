//! Project scaffolding — writes a ready-to-build TypeScript project to disk.
//!
//! The [`Installer`] is the final stage of the TypeScript generation pipeline.
//! While [`TypeScriptCodeGenerator`] produces the *contents* of a single source file,
//! the installer is responsible for the surrounding project structure:
//!
//! 1. **Runtime files** — copies the serde and/or bincode runtime `.ts`
//!    sources into the output directory, adapting file names and import paths
//!    using extensionless imports (`index.ts` entry points, `.ts` stripped
//!    from import paths).
//!
//! 2. **Per-module source files** — splits the registry by namespace (via
//!    [`module::split`]) and calls [`TypeScriptCodeGenerator`] once per namespace,
//!    writing each to its own `.ts` file. TypeScript has no `namespace`
//!    keyword here — the crate's namespace concept maps to **ES modules**
//!    (separate `.ts` files), and cross-module type references use
//!    `import * as Namespace` wildcard imports with `Namespace.Type` syntax.
//!
//! 3. **`package.json`** — generates an NPM manifest with dependencies
//!    (external packages as `file:` paths or versioned registry references,
//!    plus any pairs the plugins declare) and devDependencies (`typescript`).
//!
//! A module is a single file here, so there is nothing to put beside it:
//! [`companion_files`](crate::generation::plugin::EmitterPlugin::companion_files)
//! is ignored, and a TypeScript plugin emits extra declarations through
//! [`after_type`](crate::generation::plugin::EmitterPlugin::after_type) instead.

use std::{
    collections::BTreeMap,
    fs::{File, create_dir_all},
    io::Write as _,
    path::{Path, PathBuf},
    sync::Arc,
};

use heck::ToUpperCamelCase as _;
use serde_json::{Value, json};

use std::collections::BTreeSet;

use crate::{
    Registry,
    generation::{
        CodeGeneratorConfig, Error, ExternalPackage, ExternalPackages, PackageLocation,
        SERDE_NAMESPACE, SourceInstaller,
        bincode::BincodePlugin,
        collision::{self, Origin, TypeName},
        json::JsonPlugin,
        module::{self, Module},
        plugin::EmitterPlugin,
        typescript::{TypeScript, TypeScriptCodeGenerator, emitter, generator::ModulePlan, naming},
    },
    reflection::format::Namespace,
};

/// Installer for generated source files in TypeScript.
///
/// # Examples
///
/// ```rust
/// use facet_generate::generation::typescript;
///
/// let output_dir = std::path::PathBuf::from("output");
/// let installer = typescript::Installer::new("my-package", &output_dir);
/// ```
pub struct Installer {
    package_name: String,
    install_dir: PathBuf,
    external_packages: ExternalPackages,
    plugins: Vec<Arc<dyn EmitterPlugin<TypeScript>>>,
    /// Whether [`generate`](Self::generate) writes `package.json`.
    package_manifest: bool,
    /// The version range of the `typescript` dev dependency in `package.json`.
    typescript_version: String,
}

/// The default version range of the `typescript` dev dependency.
const DEFAULT_TYPESCRIPT_VERSION: &str = "^5.8.3";

/// A module that [`Installer::generate`] generates, with its plan.
struct Planned<'m> {
    /// The module's config as [`module::split`] gives it.
    split: &'m CodeGeneratorConfig,
    /// The module's registry.
    registry: &'m Registry,
    /// The config that the module's generator borrows, as
    /// [`Installer::module_config`] returns it.
    config: CodeGeneratorConfig,
    /// The module's plan.
    plan: ModulePlan<'m>,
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
            plugins: vec![],
            package_manifest: true,
            typescript_version: DEFAULT_TYPESCRIPT_VERSION.to_string(),
        }
    }

    /// Add a plugin to be used during code generation.
    ///
    /// When multiple plugins are added, they are invoked in the order they were registered.
    #[must_use]
    pub fn plugin<P: EmitterPlugin<TypeScript> + 'static>(mut self, plugin: P) -> Self {
        self.plugins.push(std::sync::Arc::new(plugin));
        self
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
    /// `package.json`.
    ///
    /// The default is `true`. If the project around the generated sources
    /// has its own manifest, pass `false`. The installer then writes the
    /// runtime and the sources only.
    /// [`make_manifest`](Self::make_manifest) still returns the manifest text.
    ///
    /// The installer does not delete files. With `false`, it does not delete
    /// a `package.json` that an earlier run wrote. The caller must delete it.
    #[must_use]
    pub fn package_manifest(mut self, package_manifest: bool) -> Self {
        self.package_manifest = package_manifest;
        self
    }

    /// Set the version range of the `typescript` dev dependency in
    /// `package.json`.
    ///
    /// The default is `^5.8.3`. The installer writes `version` as it is, so
    /// give an npm version range, for example `^7.0.2`. Set the version that
    /// the project around the generated package uses. Then a TypeScript
    /// upgrade needs no new release of this crate.
    ///
    /// Do not give an empty version. If `version` is empty or has only
    /// whitespace, [`generate`](Self::generate) fails before it writes
    /// anything. `generate` does this check also when
    /// [`package_manifest`](Self::package_manifest) is `false`.
    ///
    /// **Rust**
    /// ```rust
    /// use facet_generate::generation::typescript;
    ///
    /// let installer = typescript::Installer::new("my-package", "output")
    ///     .typescript_version("^7.0.2");
    /// let manifest = installer.make_manifest("my-package");
    ///
    /// assert_eq!(manifest["devDependencies"]["typescript"], "^7.0.2");
    /// ```
    #[must_use]
    pub fn typescript_version(mut self, version: impl Into<String>) -> Self {
        self.typescript_version = version.into();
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
    /// Returns an error if any file operation or code generation step fails,
    /// and fails before writing anything when two modules would share a file,
    /// or when a module would import another under a name that it also
    /// declares or imports. Such output would not type-check, or would lose a
    /// module; the error names the namespace and what it collides with. It
    /// also fails before writing anything when a generated module has a name
    /// that the generated code cannot use, such as a type named like an import
    /// of the generated code. It also fails before writing anything when the
    /// [`typescript_version`](Self::typescript_version) is empty or has only
    /// whitespace.
    pub fn generate(self, registry: &Registry) -> Result<(), Error> {
        self.check_typescript_version()?;
        let modules = module::split(&self.package_name, registry);
        self.check_files(&modules)?;

        // Plan each module that the installer generates. A plan asks each
        // plugin for its referenced types, one time for each module. The
        // names that a module imports are checked as soon as it is planned.
        let mut planned = Vec::new();
        for (m, module_registry) in &modules {
            if self.is_external(m.config()) {
                continue;
            }
            let config = self.module_config(m.config());
            let plan = self.generator(&config).plan(module_registry)?;
            let p = Planned {
                split: m.config(),
                registry: module_registry,
                config,
                plan,
            };
            self.check_namespaces(&p)?;
            planned.push(p);
        }

        // The checks of each module, before anything is written.
        for p in &planned {
            TypeScriptCodeGenerator::validate(&p.plan)?;
        }

        // Build a lang tag to get the active plugins, then use them to install
        // runtime files (replacing the old encoding-based install_serde/bincode calls).
        let mut config = CodeGeneratorConfig::new(self.package_name.clone());
        config.update_from(registry);
        let lang = {
            let mut base = TypeScript::new(&config, registry);
            for p in &self.plugins {
                base = base.with_plugin(p.clone());
            }
            base
        };

        if !self.external_packages.contains_key(SERDE_NAMESPACE) {
            let mut written: BTreeSet<String> = BTreeSet::new();
            for plugin in lang.plugins() {
                for file in plugin.runtime_files() {
                    if written.insert(file.relative_path.clone()) {
                        let dest = self.install_dir.join(&file.relative_path);
                        if let Some(parent) = dest.parent() {
                            std::fs::create_dir_all(parent)?;
                        }
                        std::fs::write(&dest, &file.contents)?;
                    }
                }
            }
        }

        // Write each module from its plan.
        for p in &planned {
            self.write_module(p.split.module_name(), &p.config, &p.plan)?;
        }

        // Write the package manifest
        if self.package_manifest {
            let package_name = self.package_name.clone();
            self.install_manifest(&package_name)?;
        }

        Ok(())
    }

    /// Fails when the [`typescript_version`](Self::typescript_version) is
    /// empty or has only whitespace.
    fn check_typescript_version(&self) -> Result<(), Error> {
        if self.typescript_version.trim().is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "TypeScript: the version of the `typescript` dev dependency is empty or has \
                 only whitespace. Give `typescript_version` an npm version range, for example \"^5.8.3\"",
            )
            .into());
        }
        Ok(())
    }

    /// Fails when two modules are written to the same file, or to the file of
    /// the runtime, or when the root package is named like an external
    /// namespace.
    ///
    /// A module is the file `<namespace>.ts` (`<package>.ts` for the root
    /// module). So this fails when:
    ///
    /// - two modules' files differ only in case (`kv.ts` and `Kv.ts`, or
    ///   `app.ts` beside the root package's `App.ts`), which are the same file
    ///   on a case-insensitive file system, so one module would be lost.
    ///   These are rejected whatever the file system, so that the output does
    ///   not depend on where it is generated.
    /// - a module is written to `serde.ts`, which the bincode code's
    ///   `./serde` imports would find instead of the runtime installed in
    ///   `serde/`.
    ///
    /// Namespaces provided by external packages are not generated, so they
    /// are not checked for files.
    ///
    /// It also fails when the root package is named exactly like a namespace
    /// that an external package provides, as that namespace's types would be
    /// merged into the root module (see [`module::split`]).
    fn check_files(&self, modules: &BTreeMap<Module, Registry>) -> Result<(), Error> {
        const LANGUAGE: &str = "TypeScript";
        collision::check_root_package(LANGUAGE, &self.package_name, &self.external_packages)?;

        collision::check_files(
            LANGUAGE,
            modules
                .keys()
                .map(|m| m.config().module_name())
                .filter(|name| !self.external_packages.contains_key(*name))
                .map(|name| {
                    (
                        Origin::of_module(name, &self.package_name),
                        format!("{name}.ts"),
                    )
                }),
        )?;

        self.check_serde_file(modules)
    }

    /// Fails when the module of `planned` imports a namespace under a name
    /// that it cannot use.
    ///
    /// Another module imports a module as
    /// `import * as <Namespace> from "./<namespace>"`, with the namespace in
    /// `UpperCamelCase`. So this fails when:
    ///
    /// - a module imports two namespaces under the same name (`my_ns` and
    ///   `MyNs`), or imports one under the name of a type it declares
    ///   (TS2440), as a ROOT type named like a namespace would be.
    /// - a module imports a namespace under a name that its header already
    ///   binds: one its plugins import (`serializer` as `Serializer`, TS2300),
    ///   an alias it exports (`uuid` as `Uuid`, beside a `Uuid` field,
    ///   TS2395), or a value its plugins' helpers declare (TS2440).
    /// - a module imports a namespace under the name of a global that the
    ///   plugins' code for it constructs (`map` as `Map`, beside a map
    ///   field), which the namespace would shadow (TS2351).
    ///
    /// Namespaces provided by external packages are not generated, so only
    /// the names they are imported under are checked.
    ///
    /// [`check_files`](Self::check_files) runs before this check.
    fn check_namespaces(&self, planned: &Planned) -> Result<(), Error> {
        const LANGUAGE: &str = "TypeScript";
        let Planned {
            split: config,
            registry,
            plan,
            ..
        } = planned;
        let module_config = plan.config();

        let file = format!("{}.ts", config.module_name());
        let scope = emitter::module_scope(module_config, &self.plugins, &file)?;
        let mut bindings = BTreeMap::<String, &str>::new();
        for name in &module_config.referenced_namespaces {
            let binding = name.to_upper_camel_case();
            let origin = Origin::of_module(name, &self.package_name);
            let subject = format!(
                "{origin} is imported as `{binding}` in `{}.ts`",
                config.module_name()
            );
            if let Some(existing) = bindings.insert(binding.clone(), name) {
                let existing = Origin::of_module(existing, &self.package_name);
                let fix = if matches!(origin, Origin::RootPackage(_)) {
                    origin.choose_namespace()
                } else {
                    existing.choose_namespace()
                };
                return Err(collision::error(LANGUAGE, subject, existing, fix).into());
            }
            if let Some(declared) = registry
                .keys()
                .find(|t| t.name.to_upper_camel_case() == binding)
            {
                return Err(collision::error(
                    LANGUAGE,
                    subject,
                    TypeName(declared),
                    origin.rename_type(),
                )
                .into());
            }
            if let Some((_, clause)) = scope.iter().find(|(name, _)| *name == binding) {
                return Err(
                    collision::error(LANGUAGE, subject, clause, origin.choose_namespace()).into(),
                );
            }
            if let Some((global, _)) =
                naming::CONSTRUCTED_GLOBALS
                    .iter()
                    .find(|(global, constructs)| {
                        *global == binding
                            && !self.plugins.is_empty()
                            && registry.values().any(constructs)
                    })
            {
                return Err(collision::error(
                    LANGUAGE,
                    subject,
                    format_args!(
                        "the global `{global}`, which `{}.ts` constructs, so \
                         `new {global}(...)` would find the namespace instead",
                        config.module_name()
                    ),
                    origin.choose_namespace(),
                )
                .into());
            }
        }

        Ok(())
    }

    /// Fails when a module is written to `serde.ts` beside the runtime (see
    /// [`check_files`](Self::check_files)).
    fn check_serde_file(&self, modules: &BTreeMap<Module, Registry>) -> Result<(), Error> {
        const LANGUAGE: &str = "TypeScript";
        // `./serde` resolves to `serde.ts` before `serde/index.ts`; the JSON
        // plugin's `./serde/json` is found either way.
        let installs_serde = !self.external_packages.contains_key(SERDE_NAMESPACE)
            && self.plugins.iter().any(|plugin| {
                plugin
                    .runtime_files()
                    .iter()
                    .any(|file| file.relative_path == "serde/index.ts")
            });
        if installs_serde
            && let Some(name) = modules
                .keys()
                .map(|m| m.config().module_name())
                .filter(|name| !self.external_packages.contains_key(*name))
                .find(|name| name.eq_ignore_ascii_case(SERDE_NAMESPACE))
        {
            let origin = Origin::of_module(name, &self.package_name);
            return Err(collision::error(
                LANGUAGE,
                format_args!("{origin} is written to `{name}.ts`"),
                "the runtime module `./serde`, which the generated code imports `Serializer` \
                 and `Deserializer` from",
                origin.choose_namespace(),
            )
            .into());
        }
        Ok(())
    }

    /// The config a module is generated with: `config`, as split from the
    /// registry, with the installer's external packages, and with the root
    /// package as its parent when it is a namespaced module, which imports the
    /// ROOT types it references from the root package's module. Its name stays
    /// the namespace's, which is also its file name, so this sets the parent
    /// without `with_parent`.
    fn module_config(&self, config: &CodeGeneratorConfig) -> CodeGeneratorConfig {
        let mut updated_config = config.clone();
        updated_config.external_packages = self.external_packages.clone();
        if config.module_name() != self.package_name {
            updated_config.parent = Some(self.package_name.clone());
        }
        updated_config
    }

    /// A generator for the module config `config`, with this installer's
    /// plugins.
    fn generator<'a>(&self, config: &'a CodeGeneratorConfig) -> TypeScriptCodeGenerator<'a> {
        TypeScriptCodeGenerator::new(config).with_plugins(self.plugins.clone())
    }

    /// Writes the source file `<module_name>.ts` from `plan`. `config` is the
    /// config that the module's generator borrows, as
    /// [`module_config`](Self::module_config) returns it. The caller must
    /// validate `plan` first.
    fn write_module(
        &self,
        module_name: &str,
        config: &CodeGeneratorConfig,
        plan: &ModulePlan,
    ) -> Result<(), Error> {
        create_dir_all(&self.install_dir)?;
        let file_name = self.install_dir.join(format!("{module_name}.ts"));
        let mut file = File::create(file_name)?;

        self.generator(config).write_module(&mut file, plan)?;

        Ok(())
    }

    /// Installs the serde TypeScript runtime sources into the output directory.
    ///
    /// Delegates to the bincode and JSON plugins'
    /// [`runtime_files`](crate::generation::plugin::EmitterPlugin::runtime_files),
    /// writing only the `serde/` files: the shared `Serializer` /
    /// `Deserializer` interfaces and the JSON runtime, `serde/json.ts`.  Most
    /// callers should prefer [`generate`](Self::generate).
    ///
    /// # Errors
    ///
    /// Returns an error if any file I/O fails.
    // Hidden: only the tests call this, and its shape differs by language.
    #[doc(hidden)]
    pub fn install_serde_runtime(&mut self) -> Result<(), Error> {
        let config = CodeGeneratorConfig::new(self.package_name.clone());
        let lang = TypeScript::new(&config, &BTreeMap::default())
            .with_plugin(std::sync::Arc::new(BincodePlugin))
            .with_plugin(std::sync::Arc::new(JsonPlugin));
        for plugin in lang.plugins() {
            for file in plugin
                .runtime_files()
                .into_iter()
                .filter(|f| f.relative_path.starts_with("serde/"))
            {
                let dest = self.install_dir.join(&file.relative_path);
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&dest, &file.contents)?;
            }
        }
        Ok(())
    }

    /// Installs the bincode TypeScript runtime sources into the output directory.
    ///
    /// Delegates to the bincode plugin's `runtime_files`, writing only the
    /// `bincode/` files.  Most callers should prefer [`generate`](Self::generate).
    ///
    /// # Errors
    ///
    /// Returns an error if any file I/O fails.
    // Hidden: only the tests call this, and its shape differs by language.
    #[doc(hidden)]
    pub fn install_bincode_runtime(&self) -> Result<(), Error> {
        let config = CodeGeneratorConfig::new(self.package_name.clone());
        let lang = TypeScript::new(&config, &BTreeMap::default())
            .with_plugin(std::sync::Arc::new(BincodePlugin));
        for plugin in lang.plugins() {
            for file in plugin
                .runtime_files()
                .into_iter()
                .filter(|f| f.relative_path.starts_with("bincode/"))
            {
                let dest = self.install_dir.join(&file.relative_path);
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&dest, &file.contents)?;
            }
        }
        Ok(())
    }

    /// Produce the contents of a `package.json` manifest.
    ///
    /// Dependencies are derived from external packages: `Path` locations
    /// become `file:` references, `Url` locations use the extracted package
    /// name with an optional version string. Plugins contribute further
    /// dependencies through
    /// [`manifest_dependencies`](crate::generation::plugin::EmitterPlugin::manifest_dependencies),
    /// each entry a `package.json` pair such as `"shared": "file:../pkg"`.
    /// `typescript` is always added as a devDependency, with the range that
    /// [`typescript_version`](Self::typescript_version) sets.
    #[must_use]
    pub fn make_manifest(&self, package_name: &str) -> Value {
        let mut manifest = json!({
            "name": package_name,
            "version": "0.1.0"
        });

        let mut dependencies = BTreeMap::new();

        for external_package in self.external_packages.values() {
            let version = match &external_package.location {
                PackageLocation::Path(path) => format!("file:{path}"),
                PackageLocation::Url(_) => external_package
                    .version
                    .clone()
                    .unwrap_or_else(|| "*".to_string()),
            };
            dependencies.insert(super::package_name(external_package), version);
        }

        // Plugin dependencies are `package.json` pairs — parse each as a
        // one-entry object and merge it in. An entry that is not a
        // `"name": "version"` pair is ignored.
        for entry in self.plugins.iter().flat_map(|p| p.manifest_dependencies()) {
            let Ok(Value::Object(pairs)) = serde_json::from_str::<Value>(&format!("{{{entry}}}"))
            else {
                continue;
            };
            for (name, version) in pairs {
                if let Value::String(version) = version {
                    dependencies.insert(name, version);
                }
            }
        }

        if !dependencies.is_empty() {
            manifest["dependencies"] = json!(dependencies);
        }

        // Always add devDependencies
        manifest["devDependencies"] = json!({
            "typescript": self.typescript_version
        });

        manifest
    }

    /// Returns `true` if an external package supplies the module split from
    /// the registry as `config`, so that the installer does not generate it.
    fn is_external(&self, config: &CodeGeneratorConfig) -> bool {
        // Decide from the module's namespace, not its name, as the Kotlin and
        // C# installers do: the root module's name is the package name, which
        // can be spelled like an external namespace.
        match &config.namespace {
            Namespace::Root => false,
            Namespace::Named(namespace) => self.external_packages.contains_key(namespace),
        }
    }
}

impl SourceInstaller for Installer {
    /// Generate a single `.ts` source file for one namespace.
    ///
    /// The file is written as `<namespace>.ts` directly in the install
    /// directory. Namespaces that correspond to external packages are skipped
    /// — their types are imported rather than generated.
    fn install_module(
        &mut self,
        config: &CodeGeneratorConfig,
        registry: &Registry,
    ) -> Result<(), Error> {
        if self.is_external(config) {
            return Ok(());
        }
        let updated_config = self.module_config(config);
        let plan = self.generator(&updated_config).plan(registry)?;
        TypeScriptCodeGenerator::validate(&plan)?;
        self.write_module(config.module_name(), &updated_config, &plan)
    }

    /// Write `package.json` to the output directory.
    fn install_manifest(&self, package_name: &str) -> std::result::Result<(), Error> {
        let manifest = self.make_manifest(package_name);
        let manifest = serde_json::to_string_pretty(&manifest)?;

        let manifest_path = self.install_dir.join("package.json");
        let mut file = File::create(manifest_path)?;
        file.write_all(manifest.as_bytes())?;

        Ok(())
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "collision_tests.rs"]
mod collision_tests;
