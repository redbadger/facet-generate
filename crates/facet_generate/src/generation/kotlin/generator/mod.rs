//! Top-level orchestrator for Kotlin code generation.
//!
//! [`KotlinCodeGenerator`] is the entry point for producing a single Kotlin
//! source file from a [`Registry`].

use std::{
    io::{self, Write},
    sync::Arc,
};

use crate::{
    Registry,
    generation::{
        CodeGeneratorConfig, Container, Emitter, GenerationError,
        checked_plan::{CheckedPlan, Plan},
        config::PackageLocation,
        indent::IndentedWriter,
        kotlin::{
            emitter::{Kotlin, check_identifiers, check_tuple_sizes, write_module_header},
            naming,
        },
        module::Module,
        module_view::ModuleView,
        naming::check_reserved_names,
        plugin::{self, EmitterPlugin, Requalify},
        plugin_items::{self, ItemFile, PluginItem},
    },
    reflection::format::{FormatHolder, Namespace, QualifiedTypeName},
};

/// Kotlin code generator — holds a reference to the shared
/// [`CodeGeneratorConfig`].
pub struct KotlinCodeGenerator<'a> {
    /// Language-independent configuration (module name, external packages, etc.).
    pub(crate) config: &'a CodeGeneratorConfig,
    /// Plugins applied during code generation.
    pub(crate) plugins: Vec<Arc<dyn EmitterPlugin<Kotlin>>>,
}

/// What the generator needs to check and write one module, without the items of
/// the plugins. [`KotlinCodeGenerator::plan`] builds it, and [`CheckedPlan`] checks it
/// and adds the items.
pub(crate) struct ModulePlan<'r> {
    /// The config the module is written with, as
    /// [`module_config`](KotlinCodeGenerator::module_config) returns it.
    config: CodeGeneratorConfig,
    /// The module's registry as the caller gave it, in registry spelling.
    /// The checks and the language tag read it.
    original: &'r Registry,
    /// The module's registry with every type reference requalified. The
    /// declarations are written from it.
    requalified: Registry,
    /// The generator's plugins that write into the module (see
    /// [`plugins_of_module`](plugin::plugins_of_module)).
    plugins: Vec<Arc<dyn EmitterPlugin<Kotlin>>>,
}

impl ModulePlan<'_> {
    /// The config the module is written with.
    pub(crate) const fn config(&self) -> &CodeGeneratorConfig {
        &self.config
    }
}

impl Plan for ModulePlan<'_> {
    /// Fails if the module has a name that the generated code cannot use, or a
    /// tuple of more than twelve elements.
    ///
    /// The checks read the registry in registry spelling. The check for
    /// reserved names also reads the formats that the plugins declare.
    fn check(&self) -> Result<(), GenerationError> {
        check_reserved_names(
            self.original,
            self.config.declared_formats(),
            &naming::RULES,
        )?;
        check_tuple_sizes(self.original, &self.config)?;
        check_identifiers(self.original)
    }

    fn check_with_plugins(&self) -> Result<(), GenerationError> {
        plugin::check_module(&self.plugins, &ModuleView::new(&self.config, self.original))
    }

    fn collect_items(&self) -> Result<Vec<PluginItem>, GenerationError> {
        plugin_items::collect_items(
            &KotlinCodeGenerator::lang(self),
            &self.requalified,
            &ModuleView::new(&self.config, self.original),
        )
    }

    /// Fails if an item has the name of a type or of another item.
    fn check_items(&self, items: &[PluginItem]) -> Result<(), GenerationError> {
        plugin_items::check_items(self.original, &naming::RULES, items)?;
        plugin_items::check_constants(self.original, &naming::RULES, items)
    }
}

#[cfg(all(
    test,
    any(feature = "kotlin", feature = "swift", feature = "typescript")
))]
impl<'a> crate::generation::CodeGenerator<'a> for KotlinCodeGenerator<'a> {
    fn new(config: &'a CodeGeneratorConfig) -> Self {
        KotlinCodeGenerator::new(config)
    }

    fn write_output<W: std::io::Write>(
        &mut self,
        writer: &mut W,
        registry: &Registry,
    ) -> Result<(), GenerationError> {
        self.output(writer, registry)
    }
}

impl<'a> KotlinCodeGenerator<'a> {
    /// Create a Kotlin code generator for the given config with no plugins
    /// (plain type declarations only, no serialize/deserialize methods).
    ///
    /// Call [`with_plugins`](Self::with_plugins) to enable serialization.
    #[must_use]
    pub const fn new(config: &'a CodeGeneratorConfig) -> Self {
        Self {
            config,
            plugins: vec![],
        }
    }

    /// Set pre-built plugins, returning the modified generator.
    ///
    /// The generator calls a plugin that has a
    /// [`module_of`](EmitterPlugin::module_of) type only if the registry of the
    /// module has that type. If it does not, the generator does not return an
    /// error, because the type can be in another module.
    #[must_use]
    pub fn with_plugins(mut self, plugins: Vec<Arc<dyn EmitterPlugin<Kotlin>>>) -> Self {
        self.plugins = plugins;
        self
    }

    /// Produce a complete Kotlin source file for the given `registry`.
    ///
    /// # Errors
    ///
    /// Returns an error if the underlying writer fails, or
    /// [`GenerationError::Invalid`], before writing anything, if the registry
    /// has a name the generated code cannot use or a tuple of more than twelve
    /// elements, or if a plugin declares a reference to a type that is not in
    /// the registry. A plugin that declares such a tuple with
    /// [`references`](EmitterPlugin::references) also gets this error.
    ///
    /// Each plugin checks the module, with [`check`](EmitterPlugin::check), only
    /// after every check of the registry. Then each plugin makes its items, with
    /// [`type_items`](EmitterPlugin::type_items) and
    /// [`module_items`](EmitterPlugin::module_items). This function also returns an
    /// error, before it writes anything, if a plugin rejects the module or cannot
    /// make its items, if an item has the name of a type, or if an item goes in its
    /// own file. Only the installer writes such a file.
    pub fn output(&self, out: &mut impl Write, registry: &Registry) -> Result<(), GenerationError> {
        let plan = CheckedPlan::of_module(self.plan(registry)?)?;
        plugin_items::reject_item_files(
            naming::RULES.language,
            plan.items(),
            "`output` writes one file. Use the installer",
        )?;
        self.write_module(out, &plan)?;
        Ok(())
    }

    /// The plan of the module for `registry`. It holds the module's config
    /// (see [`module_config`](Self::module_config)) and the registry in its two
    /// spellings.
    ///
    /// This function does not run the checks, and does not ask the plugins for
    /// their items. [`CheckedPlan`] does both, after the installer runs its own
    /// checks on the plans of all the modules.
    ///
    /// # Errors
    ///
    /// Returns an error if a plugin declares a reference to a type that is not
    /// in the registry.
    pub(crate) fn plan<'r>(
        &self,
        registry: &'r Registry,
    ) -> Result<ModulePlan<'r>, GenerationError> {
        let plugins = plugin::plugins_of_module(&self.plugins, registry);
        let config = self.module_config(registry, &plugins)?;
        let requalified =
            plugin::requalify_registry(registry, |name| Self::requalify(&config, name));
        Ok(ModulePlan {
            config,
            original: registry,
            requalified,
            plugins,
        })
    }

    /// The config the module for `registry` is written with: this generator's
    /// config, completed from the registry and from the formats that the
    /// plugins declare with
    /// [`references`](EmitterPlugin::references).
    ///
    /// The type names in these formats are only checked. Kotlin writes every
    /// reference fully qualified, so a reference does not add an import.
    ///
    /// # Errors
    ///
    /// Returns an error if a plugin declares a reference to a type that is not
    /// in the registry.
    fn module_config(
        &self,
        registry: &Registry,
        plugins: &[Arc<dyn EmitterPlugin<Kotlin>>],
    ) -> Result<CodeGeneratorConfig, GenerationError> {
        let mut config = self.config.clone();
        config.update_from(registry);
        <Kotlin as Requalify>::requalify_enums(&mut config, registry);
        let plugin_references = plugin::collect_references(plugins, &config)?;
        config.use_formats(&plugin_references.formats);
        Ok(config)
    }

    /// Write the module of `plan`.
    ///
    /// # Errors
    ///
    /// Returns an error if writing to `out` fails.
    pub(crate) fn write_module(
        &self,
        out: &mut impl Write,
        plan: &CheckedPlan<ModulePlan>,
    ) -> io::Result<()> {
        let w = &mut IndentedWriter::new(out, self.config.indent());
        let config = &plan.config;
        let lang = Self::lang(plan).with_items(plan.items());

        Module::new(config).write(w, &lang)?;

        for (i, container) in plan.requalified.iter().map(Container::from).enumerate() {
            if i > 0 {
                writeln!(w)?;
            }
            plugin_items::write_type(w, &container, &lang, plan.items())?;
        }

        plugin_items::write_module_items(w, plan.items())
    }

    /// Renders the files of the items that go in their own file (see
    /// [`Item::in_own_file`](plugin::Item::in_own_file)). Each file has the
    /// header of the module.
    ///
    /// # Errors
    ///
    /// Returns an error if an item cannot go in its own file.
    pub(crate) fn render_item_files(
        plan: &CheckedPlan<ModulePlan>,
    ) -> Result<Vec<ItemFile>, GenerationError> {
        let config = &plan.config;
        let lang = Self::lang(plan).with_items(plan.items());

        plugin_items::item_files(
            naming::RULES.language,
            plan.items(),
            &module_file(config),
            config,
            |w, imports| write_module_header(w, config, &lang, imports),
        )
    }

    /// The language tag the module of `plan` is written with. It carries
    /// the plugins of the plan. It reads the registry in registry spelling.
    /// It does not have the items of the plugins.
    fn lang(plan: &ModulePlan) -> Kotlin {
        Kotlin::new(&plan.config, plan.original).with_plugins(&plan.plugins)
    }

    /// Rewrites every type reference in `holder` with
    /// [`requalify`](Self::requalify), exported to plugins for a
    /// [`Format`](crate::reflection::format::Format) as
    /// [`kotlin::requalify_format`](crate::generation::kotlin::requalify_format).
    pub(crate) fn requalify_type_names(
        config: &CodeGeneratorConfig,
        holder: &mut impl FormatHolder,
    ) {
        plugin::requalify_type_names(holder, |name| Self::requalify(config, name));
    }

    /// The spelling the emitter gives a reference to `name`, a fully-qualified
    /// Kotlin package path. Exported to plugins as
    /// [`kotlin::requalify`](crate::generation::kotlin::requalify).
    ///
    /// The registry coming in from reflection uses short, language-agnostic
    /// names like `Namespace::Named("Other") + "MyType"`. Kotlin needs these
    /// turned into dot-separated package paths so the emitter can write e.g.
    /// `com.example.other.Other.MyType` in type references and deserialize
    /// calls.
    ///
    /// # Resolution rules (checked in this order)
    ///
    /// 1. **External package with a [`PackageLocation::Path`]** — the
    ///    configured path replaces the namespace prefix.
    ///    `Other::MyType` with path `com.acme.other` → `com.acme.other.Other.MyType`
    ///
    /// 2. **External definition in a different namespace** — prefixed with the
    ///    *root package* (the parent this module was nested under, or the module
    ///    itself when it has no parent), because sibling namespaces are peers
    ///    rather than children.
    ///    Module `com.example.main`, namespace `auth` → `com.example.main.auth.User`
    ///    Module `com.example.main.orders` (parent `com.example.main`), namespace
    ///    `auth` → `com.example.main.auth.User` — *not* `…main.orders.auth.User`
    ///
    /// 3. **Same namespace as the current module** — collapsed to just the
    ///    module name (no double-nesting). Which namespace is the module's own
    ///    comes from its config (see [`CodeGeneratorConfig::generates`]), not
    ///    from the last segment of its name.
    ///    Module `com.example.other` (namespace `other`) → `com.example.other.LocalType`
    ///    Root module `com.kv`, namespace `kv` → `com.kv.kv.Entry` — another
    ///    namespace, rooted as in rule 2, although the package ends in `kv`
    ///
    /// 4. **[`Namespace::Root`]** — uses the *root package*, for the same
    ///    reason as rule 2.
    ///    Module `com.example.service` → `com.example.service.RootType`
    ///    Module `com.example.kv` (parent `com.example`) →
    ///    `com.example.RootType` — *not* `com.example.kv.RootType`
    pub(crate) fn requalify(
        config: &CodeGeneratorConfig,
        name: &QualifiedTypeName,
    ) -> QualifiedTypeName {
        match &name.namespace {
            Namespace::Named(namespace) => {
                // First check if this namespace has an external package configuration with a Path
                if let Some(external_package) = config.external_packages().get(namespace)
                    && let PackageLocation::Path(path) = &external_package.location
                {
                    return QualifiedTypeName::namespaced(
                        format!("{path}.{namespace}"),
                        name.name.clone(),
                    );
                }
                // PackageLocation::Url is ignored for Kotlin generation - fall through

                if config.is_own_namespace(namespace) {
                    // The module's own namespace, which its name already
                    // ends in
                    QualifiedTypeName::namespaced(
                        config.module_name().to_string(),
                        name.name.clone(),
                    )
                } else {
                    // Any other namespace is a sibling, so the path is rooted
                    // at the root package — NOT at `module_name()`, which for
                    // a namespaced module already ends in *its* namespace and
                    // would yield `com.example.main.Directory.Kit.Row`.
                    QualifiedTypeName::namespaced(
                        format!("{}.{namespace}", config.root_package()),
                        name.name.clone(),
                    )
                }
            }
            Namespace::Root => {
                // Root types live in the root package, which is not
                // `module_name()` for a namespaced module (#148)
                QualifiedTypeName::namespaced(config.root_package().to_string(), name.name.clone())
            }
        }
    }
}

/// The name of the source file of the module that `config` describes, without
/// its directory.
pub(crate) fn module_file(config: &CodeGeneratorConfig) -> String {
    let name = config.module_name();
    let leaf = name.rsplit('.').next().unwrap_or(name);
    format!("{}.kt", heck::AsPascalCase(leaf))
}

#[cfg(test)]
mod tests;
