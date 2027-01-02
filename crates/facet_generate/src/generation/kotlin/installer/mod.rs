//! Project scaffolding — writes a Kotlin project to disk.
//!
//! The sources are written at the project root, not in `src/main/kotlin`, so
//! the project does not build with `gradle build` until they are moved (#241).
//!
//! The [`Installer`] is the final stage of the Kotlin generation pipeline.
//! While [`KotlinCodeGenerator`] produces the *contents* of a single source file,
//! the installer is responsible for the surrounding project structure:
//!
//! 1. **Runtime files** — copies the serde and/or bincode runtime `.kt`
//!    sources from `runtime/kotlin/` into the output directory. These provide
//!    the `Serializer`, `Deserializer`, `BincodeSerializer`, etc. that the
//!    generated `serialize`/`deserialize` methods call into.
//!
//! 2. **Per-namespace source files** — splits the registry by namespace
//!    (via [`module::split`]) and calls [`KotlinCodeGenerator`] once per namespace,
//!    writing each to its own `.kt` file under the appropriate package
//!    directory (e.g. `com/example/types/Types.kt`).
//!
//! 3. **`build.gradle.kts`** — generates a Gradle build script with the
//!    correct plugins, dependencies (`kotlinx-serialization-json` for JSON
//!    encoding, or external package references), and JAR manifest metadata.

use std::{
    collections::BTreeMap,
    io::Write as _,
    path::{Path, PathBuf},
    sync::Arc,
};

use indoc::{formatdoc, indoc};

use crate::{
    Registry,
    generation::{
        CodeGeneratorConfig, ExternalPackage, ExternalPackages, GenerationError, PackageLocation,
        SERDE_NAMESPACE,
        bincode::BincodePlugin,
        checked_plan::CheckedPlan,
        collision::{self, Fix, Origin, TypeName},
        config::package_url_path,
        install, invalid,
        kotlin::{
            Kotlin, KotlinCodeGenerator,
            generator::{ModulePlan, module_file},
            string_literal,
        },
        module::{self, Module},
        plugin::{self, EmitterPlugin},
        plugin_items::ItemFile,
        registry_references,
    },
    reflection::format::Namespace,
};

/// The language name the collision errors begin with.
const LANGUAGE: &str = "Kotlin";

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

/// Writes a complete Kotlin project (source files, runtime, build script)
/// into an output directory.
///
/// Configured via builder methods, then consumed by [`generate`](Self::generate).
pub struct Installer {
    package_name: String,
    install_dir: PathBuf,
    external_packages: ExternalPackages,
    plugins: Vec<Arc<dyn EmitterPlugin<Kotlin>>>,
    /// Whether [`generate`](Self::generate) writes `build.gradle.kts`.
    package_manifest: bool,
    /// The version of the package in `build.gradle.kts`.
    version: String,
}

/// The default version of the package in `build.gradle.kts`.
const DEFAULT_VERSION: &str = "1.0.0";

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
            version: DEFAULT_VERSION.to_string(),
        }
    }

    /// Add a plugin to be used during code generation.
    ///
    /// Multiple plugins can be added and they are invoked in the order they
    /// were registered.
    ///
    /// If the plugin has a [`module_of`](EmitterPlugin::module_of) type, it
    /// writes only into the module of that type. To add a plugin that depends on
    /// a condition, use [`maybe_plugin`](Self::maybe_plugin).
    #[must_use]
    pub fn plugin<P: EmitterPlugin<Kotlin> + 'static>(mut self, plugin: P) -> Self {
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
    /// use facet_generate::generation::{bincode::BincodePlugin, kotlin};
    ///
    /// let serialize = true;
    /// let installer = kotlin::Installer::new("Example", "output")
    ///     .maybe_plugin(serialize.then_some(BincodePlugin));
    /// # let _ = installer;
    /// ```
    #[must_use]
    pub fn maybe_plugin<P: EmitterPlugin<Kotlin> + 'static>(self, plugin: Option<P>) -> Self {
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
    /// `build.gradle.kts`.
    ///
    /// The default is `true`. If the project around the generated sources
    /// has its own manifest, pass `false`. The installer then writes the
    /// runtime and the sources only.
    /// [`make_manifest`](Self::make_manifest) still returns the manifest text.
    ///
    /// The installer does not delete files. With `false`, it does not delete
    /// a `build.gradle.kts` that an earlier run wrote. The caller must delete it.
    #[must_use]
    pub const fn package_manifest(mut self, package_manifest: bool) -> Self {
        self.package_manifest = package_manifest;
        self
    }

    /// Set the version of the package in `build.gradle.kts`.
    ///
    /// The default is `1.0.0`. The installer writes `version` in two places:
    /// the project `version`, and the `Implementation-Version` attribute of
    /// the JAR manifest. Each is a Kotlin string literal that escapes `"`,
    /// `\`, `$` and control characters.
    ///
    /// Do not give an empty version. If `version` is empty or has only
    /// whitespace, [`generate`](Self::generate) fails before it writes
    /// anything. `generate` does this check also when
    /// [`package_manifest`](Self::package_manifest) is `false`.
    ///
    /// **Rust**
    /// ```rust
    /// use facet_generate::generation::kotlin;
    ///
    /// let installer = kotlin::Installer::new("com.example", "output").version("2.1.0");
    /// let manifest = installer.make_manifest("com.example");
    ///
    /// assert!(manifest.contains(r#"version = "2.1.0""#));
    /// assert!(manifest.contains(r#"attributes["Implementation-Version"] = "2.1.0""#));
    /// ```
    #[must_use]
    pub fn version(mut self, version: impl Into<String>) -> Self {
        self.version = version.into();
        self
    }

    /// Generate all code for the given registry.
    ///
    /// This method:
    /// 1. Splits the registry by namespace and checks each module that it
    ///    generates
    /// 2. Installs the appropriate runtimes based on the configured encoding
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
    /// and fails before writing anything when a namespace's package collides
    /// with a class or with another namespace's source file, or when a type
    /// hides the package that a module's type references begin with. Such
    /// output would not compile, or would lose a module; the error names the
    /// namespace or package and what it collides with. It also fails before
    /// writing anything when a plugin declares a reference to a type that is
    /// not in the registry. It also fails before writing anything when a
    /// generated module has a name that the generated code cannot use, such
    /// as a type named like an import of the generated code. It also fails
    /// before writing anything when a type or a plugin's declared format holds
    /// a tuple of more than twelve elements, for which the serde runtime has
    /// no type, or when two variants
    /// of an enum or two fields of a struct would get the same identifier. It
    /// also fails before writing anything when the [`version`](Self::version)
    /// is empty or has only whitespace.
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
    /// use facet_generate::{generation::kotlin, reflect};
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
    /// let installer = kotlin::Installer::new("Example", &output);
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
    /// - an error that a plugin returns from `module_helpers`, `type_body_preamble`
    ///   or `type_body`.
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
        self.check_version()?;
        plugin::check_modules_of_plugins(
            LANGUAGE,
            &self.plugins,
            modules,
            &self.external_packages,
        )?;
        let generated =
            install::nested_modules(modules, &self.package_name, &self.external_packages);

        // Plan each module that the installer generates. A plan asks each
        // plugin for its references, one time for each module.
        let mut planned = Vec::new();
        for (config, module_registry) in generated {
            let plan = self.generator(&config).plan(module_registry)?;
            planned.push(Planned {
                registry: module_registry,
                config,
                plan,
            });
        }
        self.check_namespaces(&planned)?;

        // The checks of each module, and then the items of the plugins. Every
        // check above, which does not need the items, comes before this line.
        let checked = CheckedPlan::of_modules(planned.into_iter().map(|p| p.plan))?;

        // An item can have a file that the module cannot have, so render the
        // files before anything is written.
        checked
            .into_iter()
            .map(|plan| {
                let item_files = KotlinCodeGenerator::render_item_files(&plan)?;
                Ok(Ready { plan, item_files })
            })
            .collect()
    }

    /// Writes the runtime files, each module of `modules` and the package
    /// manifest. This function runs no check. The caller must call
    /// [`prepare`](Self::prepare) first, and give its result as `modules`.
    fn write(&self, modules: &[Ready]) -> Result<(), GenerationError> {
        if !self.external_packages.contains_key(SERDE_NAMESPACE) {
            install::write_runtime_files(
                &self.install_dir,
                self.plugins.iter().flat_map(|p| p.runtime_files()),
            )?;
        }

        // Write each module from its plan.
        for Ready { plan, item_files } in modules {
            self.write_module(plan, item_files)?;
        }

        // Write the package manifest
        if self.package_manifest {
            let package_name = self.package_name.clone();
            self.install_manifest(&package_name)?;
        }

        Ok(())
    }

    /// Fails when the [`version`](Self::version) is empty or has only
    /// whitespace.
    fn check_version(&self) -> Result<(), GenerationError> {
        if self.version.trim().is_empty() {
            return Err(invalid(
                "Kotlin: the version of the package is empty or has only whitespace. Give \
                 `version` a version, for example \"1.0.0\"",
            )
            .into());
        }
        Ok(())
    }

    /// Fails when a namespace's module cannot be generated as it is named.
    ///
    /// A namespace becomes the package `<root package>.<namespace>`, keeping
    /// the namespace's spelling, written to
    /// `<root/package/path>/<namespace>/<Namespace>.kt`, and every type
    /// reference is written fully qualified. So this fails when:
    ///
    /// - a namespace is spelled like a ROOT type (`Kit` beside `data class
    ///   Kit`), whose class would have the same fully qualified name as the
    ///   namespace's package ("package conflicts with classifier").
    /// - two modules' source files differ only in case (namespaces `kv` and
    ///   `Kv`), which are the same file on a case-insensitive file system, so
    ///   one module would be lost. These are rejected whatever the file
    ///   system, so that the output does not depend on where it is generated.
    /// - a module declares a type named like the first segment of a qualified
    ///   type reference it writes (a ROOT type `Example` in root package
    ///   `Example`), which Kotlin would resolve to the type instead of the
    ///   package.
    ///
    /// A namespace spelled like a ROOT type only in another case (`kv` beside
    /// `Kv`) is fine: Kotlin names are case-sensitive.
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
    /// module.
    fn check_namespaces(&self, planned: &[Planned]) -> Result<(), GenerationError> {
        collision::check_root_package(LANGUAGE, &self.package_name, &self.external_packages)?;

        let root_types = install::root_types(planned.iter().map(|p| (&p.config, p.registry)));

        for Planned { config, .. } in planned {
            if let Namespace::Named(namespace) = config.namespace()
                && let Some(class) = root_types.iter().find(|t| &t.name == namespace)
            {
                return Err(collision::error(
                    LANGUAGE,
                    format_args!(
                        "namespace \"{namespace}\" becomes the package `{}`",
                        config.module_name()
                    ),
                    format_args!(
                        "{}, the class `{}.{}`",
                        TypeName(class),
                        self.package_name,
                        class.name
                    ),
                    Origin::Namespace(namespace).rename_type(),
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

        for p in planned {
            Self::check_qualified_references(&p.config, p.registry)?;
        }

        Ok(())
    }

    /// Fails when `registry`'s module writes a qualified type reference whose
    /// first segment is the name of a type that the module declares. Kotlin
    /// would resolve the first segment to the type, not to the package.
    fn check_qualified_references(
        config: &CodeGeneratorConfig,
        registry: &Registry,
    ) -> Result<(), GenerationError> {
        for reference in registry_references(registry) {
            let qualified = KotlinCodeGenerator::requalify(config, &reference);
            let Namespace::Named(package) = &qualified.namespace else {
                continue;
            };
            let first = package.split('.').next().unwrap_or(package);
            if let Some(hiding) = registry.keys().find(|t| t.name == first) {
                return Err(collision::error(
                    LANGUAGE,
                    format_args!(
                        "package `{}` refers to {} as `{package}.{}`, whose first segment \
                         is `{first}`",
                        config.module_name(),
                        TypeName(&reference),
                        qualified.name,
                    ),
                    TypeName(hiding),
                    Fix::RenameTypeOrPackage,
                )
                .into());
            }
        }

        Ok(())
    }

    /// Where [`install_module`](Self::install_module) writes the
    /// module for `config`, relative to the install directory, with `/` as
    /// the separator: the package's directory, and a file named after the
    /// package's last segment.
    fn source_path(config: &CodeGeneratorConfig) -> String {
        let directory = config.module_name().replace('.', "/");
        format!("{directory}/{}", module_file(config))
    }

    /// The config a module is generated with: `config`, with the installer's
    /// external packages.
    fn module_config(&self, config: CodeGeneratorConfig) -> CodeGeneratorConfig {
        config.with_external_packages(self.external_packages.clone())
    }

    /// A generator for the module config `config`, with this installer's
    /// plugins.
    fn generator<'a>(&self, config: &'a CodeGeneratorConfig) -> KotlinCodeGenerator<'a> {
        KotlinCodeGenerator::new(config).with_plugins(self.plugins.clone())
    }

    /// Writes the source file of the module of `plan`, and the files of its
    /// items, into the module's package directory.
    fn write_module(
        &self,
        plan: &CheckedPlan<ModulePlan>,
        item_files: &[ItemFile],
    ) -> Result<(), GenerationError> {
        let config = plan.config();
        // Convert module name to package path (e.g., "com.example.types" -> "com/example/types")
        let package_path = config.module_name().replace('.', "/");
        let module_dir = self.install_dir.join(&package_path);
        std::fs::create_dir_all(&module_dir)?;

        let source_path = module_dir.join(module_file(config));

        let generator = self.generator(config);
        install::write_file(&source_path, |w| generator.write_module(w, plan))?;

        // The files of the items are written into the package directory of the
        // module, beside the file of the module.
        for file in item_files {
            std::fs::write(module_dir.join(&file.file_name), &file.contents)?;
        }

        Ok(())
    }

    /// Installs the serde Kotlin runtime sources into the output directory.
    ///
    /// Delegates to `BincodePlugin::runtime_files`, writing only the
    /// `com/novi/serde/` files, which embed the serde sources via
    /// `include_dir!`. The JSON plugin's `JsonCoding.kt`, which needs
    /// kotlinx.serialization, is not among them. This method is provided for
    /// callers that need fine-grained control; most callers should prefer
    /// [`generate`](Self::generate).
    ///
    /// # Errors
    ///
    /// Returns an error if any file I/O fails.
    // Hidden: only the tests call this, and its shape differs by language.
    #[doc(hidden)]
    pub fn install_serde_runtime(&mut self) -> Result<(), GenerationError> {
        install::write_runtime_files(
            &self.install_dir,
            EmitterPlugin::<Kotlin>::runtime_files(&BincodePlugin)
                .into_iter()
                .filter(|f| f.relative_path.starts_with("com/novi/serde/")),
        )?;
        Ok(())
    }

    /// Installs the bincode Kotlin runtime sources into the output directory.
    ///
    /// Delegates to `BincodePlugin::runtime_files`, writing only the
    /// `com/novi/bincode/` files.  Most callers should prefer
    /// [`generate`](Self::generate).
    ///
    /// # Errors
    ///
    /// Returns an error if any file I/O fails.
    // Hidden: only the tests call this, and its shape differs by language.
    #[doc(hidden)]
    pub fn install_bincode_runtime(&self) -> Result<(), GenerationError> {
        install::write_runtime_files(
            &self.install_dir,
            EmitterPlugin::<Kotlin>::runtime_files(&BincodePlugin)
                .into_iter()
                .filter(|f| f.relative_path.starts_with("com/novi/bincode/")),
        )?;
        Ok(())
    }

    /// Produces the contents of a `build.gradle.kts` file.
    ///
    /// Includes `kotlinx-serialization-json` when [`JsonPlugin`](crate::generation::json::JsonPlugin)
    /// is configured, as that plugin's manifest dependency, and adds
    /// `implementation(files(…))` or `implementation("artifact:version")` for
    /// each configured external package. The package version is the one that
    /// [`version`](Self::version) sets.
    ///
    /// Each value that the caller gives (the group, the version, and the path,
    /// artifact name and version of an external package) is in a Kotlin
    /// string literal that escapes `"`, `\`, `$` and control characters. Thus
    /// the build script compiles, and Gradle does not interpolate a `$`.
    #[must_use]
    pub fn make_manifest(&self, package_name: &str) -> String {
        let group = string_literal(package_name);
        let package_version = string_literal(&self.version);

        // Collect manifest dependencies from active plugins. For example,
        // JsonPlugin contributes the kotlinx-serialization-json dependency.
        let mut dependencies = plugin::manifest_dependencies(&self.plugins);

        // Add external package dependencies
        for external_package in self.external_packages.values() {
            match &external_package.location {
                PackageLocation::Path(path) => {
                    dependencies.push(format!(
                        "    implementation(files({}))",
                        string_literal(path)
                    ));
                }
                PackageLocation::Url(url) => {
                    let default_version = "1.0.0".to_string();
                    let version = external_package
                        .version
                        .as_ref()
                        .unwrap_or(&default_version);

                    // The artifact name is the last segment of the URL. If
                    // that segment is empty, the name is the namespace.
                    let artifact_name = package_url_path(url)
                        .rsplit('/')
                        .next()
                        .filter(|name| !name.is_empty())
                        .unwrap_or(&external_package.for_namespace);

                    dependencies.push(format!(
                        "    implementation({})",
                        string_literal(&format!("{artifact_name}:{version}"))
                    ));
                }
            }
        }

        let dependencies_str = if dependencies.is_empty() {
            String::new()
        } else {
            format!("\n{}\n", dependencies.join("\n"))
        };

        let plugins = indoc!(
            r#"
            plugins {
                kotlin("jvm") version "2.2.0"
                kotlin("plugin.serialization") version "2.2.0"
                `java-library`
            }"#
        );

        formatdoc!(
            r#"
                {plugins}

                group = {group}
                version = {package_version}

                repositories {{
                    mavenCentral()
                }}

                dependencies {{{dependencies_str}}}

                tasks.withType<Jar> {{
                    manifest {{
                        attributes["Implementation-Title"] = {group}
                        attributes["Implementation-Version"] = {package_version}
                    }}
                }}
            "#
        )
    }

    /// Returns `true` if an external package supplies the module split from
    /// the registry as `config`, so that the installer does not generate it.
    fn is_external(&self, config: &CodeGeneratorConfig) -> bool {
        install::is_external(&self.external_packages, config)
    }
}

impl Installer {
    /// Generates a single `.kt` source file for one namespace module.
    ///
    /// Skips modules whose namespace matches an external package (those types
    /// are provided by the external dependency, not generated). For the rest,
    /// it checks the module first. Then it converts the dot-separated module
    /// name to a directory path, creates it, and writes the output of
    /// [`KotlinCodeGenerator::output`] into a `PascalCased` `.kt` file (e.g.
    /// module `com.example.types` → `com/example/types/Types.kt`).
    ///
    /// This method checks only the one module that it writes. It does not run
    /// the checks that [`generate`](Installer::generate) runs before it writes
    /// anything. Examples are the checks that compare one module with
    /// another and the checks of the installer's settings, such as the Kotlin
    /// `version`. So this method can write a module, and a later call can then
    /// fail. To check all of the registry before anything is written, use
    /// `generate`.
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
        let plan = CheckedPlan::of_module(self.generator(&updated_config).plan(registry)?)?;
        let item_files = KotlinCodeGenerator::render_item_files(&plan)?;
        self.write_module(&plan, &item_files)
    }

    /// Writes `build.gradle.kts` to the output directory.
    ///
    /// # Errors
    ///
    /// Fails when the file can't be written.
    pub fn install_manifest(&self, package_name: &str) -> std::result::Result<(), GenerationError> {
        let manifest = self.make_manifest(package_name);

        let manifest_path = self.install_dir.join("build.gradle.kts");
        let mut file = std::fs::File::create(manifest_path)?;
        file.write_all(manifest.as_bytes())?;

        Ok(())
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "collision_tests.rs"]
mod collision_tests;
