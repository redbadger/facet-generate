//! Top-level orchestrator for C# code generation.
//!
//! [`CSharpCodeGenerator`] produces a complete C# source file from a
//! [`Registry`](crate::Registry). It resolves qualified type names using the
//! dotted-namespace convention, then delegates AST-to-source rendering to the
//! [emitter](super::emitter) layer.

use std::io::{Result, Write};

use std::sync::Arc;

use crate::{
    Registry,
    generation::{
        CodeGeneratorConfig, Container, Emitter,
        checked_plan::{CheckedPlan, Plan},
        csharp::{
            CSharpConfig,
            emitter::{
                CSharp, check_json_tuple_sizes, check_member_names, check_nested_options,
                write_module_header,
            },
            naming,
        },
        indent::IndentedWriter,
        module::Module,
        module_view::ModuleView,
        naming::check_reserved_names,
        plugin::{self, EmitterPlugin},
        plugin_items::{self, ItemFile, PluginItem},
    },
    reflection::format::{FormatHolder, Namespace, QualifiedTypeName},
};

/// Main configuration object for C# code generation.
///
/// Wraps a [`CodeGeneratorConfig`], and is the entry point for producing C#
/// source from a registry.
pub struct CSharpCodeGenerator<'a> {
    /// Language-independent configuration.
    pub(crate) config: &'a CodeGeneratorConfig,
    /// C#-specific namespace settings.
    csharp_config: CSharpConfig,
    /// Pre-built plugins to apply during code generation.
    pub(crate) plugins: Vec<Arc<dyn EmitterPlugin<CSharp>>>,
}

/// What the generator needs to check and write one module, without the items of
/// the plugins. [`CSharpCodeGenerator::plan`] builds it, and [`CheckedPlan`] checks it
/// and adds the items.
pub(crate) struct ModulePlan<'r> {
    /// The config the module is written with, as
    /// [`module_config`](CSharpCodeGenerator::module_config) returns it.
    config: CodeGeneratorConfig,
    /// The module's registry as the caller gave it, in registry spelling.
    /// The checks read it.
    original: &'r Registry,
    /// The module's registry with every type reference requalified. The
    /// declarations are written from it, and the language tag reads it.
    requalified: Registry,
    /// The generator's plugins that write into the module (see
    /// [`plugins_of_module`](plugin::plugins_of_module)).
    plugins: Vec<Arc<dyn EmitterPlugin<CSharp>>>,
}

impl ModulePlan<'_> {
    /// The config the module is written with.
    pub(crate) const fn config(&self) -> &CodeGeneratorConfig {
        &self.config
    }

    /// The module's registry as the caller gave it, in registry spelling.
    pub(crate) const fn registry(&self) -> &Registry {
        self.original
    }

    /// The plugins that write into the module.
    pub(crate) fn plugins(&self) -> &[Arc<dyn EmitterPlugin<CSharp>>] {
        &self.plugins
    }
}

impl Plan for ModulePlan<'_> {
    /// Fails if the module has a name that the generated code cannot use, an
    /// `Option<Option<T>>`, or two members that would get the same name. With
    /// the JSON plugin, it also fails if the module has a tuple of more than
    /// twelve elements. It also fails if a type has the name of a class that a
    /// plugin declares with
    /// [`module_declarations`](EmitterPlugin::module_declarations) (see
    /// [`check_plugin_declarations`](naming::check_plugin_declarations)).
    ///
    /// The checks read the registry in registry spelling. The check for
    /// `Option<Option<T>>` also reads the formats that the plugins declare.
    /// The check for reserved names also gets these formats. They have no
    /// effect there, because no C# reserved name is bound to a format. The
    /// check of the tuples for the JSON plugin does not read them, because the
    /// JSON plugin writes no converter for a declared format.
    fn check(&self) -> Result<()> {
        check_reserved_names(
            self.original,
            self.config.declared_formats(),
            &naming::RULES,
        )?;
        check_nested_options(self.original, &self.config)?;
        check_member_names(self.original)?;
        check_json_tuple_sizes(self.original, &self.plugins)?;
        naming::check_plugin_declarations(self.original, &self.config, &self.plugins)
    }

    fn collect_items(&self) -> Result<Vec<PluginItem>> {
        plugin_items::collect_items(
            &CSharpCodeGenerator::lang(self),
            &self.requalified,
            &ModuleView::new(&self.config, self.original),
        )
    }

    /// Fails if an item has the name of a type, of another item or of a module
    /// declaration.
    fn check_items(&self, items: &[PluginItem]) -> Result<()> {
        plugin_items::check_items(self.original, &naming::RULES, items)?;
        plugin_items::check_items_with_declarations(
            naming::RULES.language,
            &self.plugins,
            &self.config,
            items,
        )
    }
}

#[cfg(all(
    test,
    any(feature = "kotlin", feature = "swift", feature = "typescript")
))]
impl<'a> crate::generation::CodeGenerator<'a> for CSharpCodeGenerator<'a> {
    fn new(config: &'a CodeGeneratorConfig) -> Self {
        CSharpCodeGenerator::new(config)
    }

    fn write_output<W: Write>(&mut self, writer: &mut W, registry: &Registry) -> Result<()> {
        self.output(writer, registry)
    }
}

impl<'a> CSharpCodeGenerator<'a> {
    /// Create a C# code generator with no plugins.
    ///
    /// Call [`with_plugins`](Self::with_plugins) to add serialization plugins.
    #[must_use]
    pub fn new(config: &'a CodeGeneratorConfig) -> Self {
        Self {
            config,
            csharp_config: CSharpConfig::default(),
            plugins: vec![],
        }
    }

    /// Set C#-specific settings without changing the shared module config.
    ///
    /// The generator checks the external namespace mappings before it writes
    /// output. See [`output`](Self::output) for the errors.
    #[must_use]
    pub fn with_csharp_config(mut self, config: CSharpConfig) -> Self {
        self.csharp_config = config;
        self
    }

    /// Set pre-built plugins, returning the modified generator.
    ///
    /// The generator calls a plugin that has a
    /// [`module_of`](EmitterPlugin::module_of) type only if the registry of the
    /// module has that type. If it does not, the generator does not return an
    /// error, because the type can be in another module.
    #[must_use]
    pub fn with_plugins(mut self, plugins: Vec<Arc<dyn EmitterPlugin<CSharp>>>) -> Self {
        self.plugins = plugins;
        self
    }

    /// Output type definitions for `registry`.
    ///
    /// # Errors
    ///
    /// Returns an error if writing to `out` fails, or an
    /// [`InvalidInput`](std::io::ErrorKind::InvalidInput) one, before writing
    /// anything, if the registry has a name the generated code cannot use, two
    /// fields that would get the same property name, or an
    /// `Option<Option<T>>`, or a plugin declares a reference to a type that
    /// is not in the registry. It also returns such an error if an external
    /// namespace mapping is not valid or maps a namespace that the registry
    /// declares, or, with the JSON plugin, if the registry has a tuple of more
    /// than twelve elements. A plugin that declares such an option or tuple
    /// with [`references`](EmitterPlugin::references) also
    /// gets this error. It also returns such an error if a type has the
    /// name of a class that a plugin declares in the namespace.
    ///
    /// Each plugin makes its items, with
    /// [`type_items`](EmitterPlugin::type_items) and
    /// [`module_items`](EmitterPlugin::module_items), only after every check of the
    /// registry. This function also returns an error, before it
    /// writes anything, if a plugin cannot make its items, if an item has the
    /// name of a type, or if an item goes in its own file. Only the
    /// installer writes such a file.
    pub fn output(&self, out: &mut impl Write, registry: &Registry) -> Result<()> {
        let plan = CheckedPlan::of_module(self.plan(registry)?)?;
        plugin_items::reject_item_files(
            naming::RULES.language,
            plan.items(),
            "`output` writes one file. Use the installer",
        )?;
        self.write_module(out, &plan)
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
    /// Returns an error if an external namespace mapping is not valid, or maps
    /// a namespace that this module generates. It also returns an error if a
    /// plugin declares a reference to a type that is not in the registry.
    pub(crate) fn plan<'r>(&self, registry: &'r Registry) -> Result<ModulePlan<'r>> {
        let plugins = plugin::plugins_of_module(&self.plugins, registry);
        let config = self.module_config(registry, &plugins)?;
        let requalified = plugin::requalify_registry(registry, |name| {
            self.csharp_config.requalify(&config, name)
        });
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
    /// The type names in these formats are only checked. C# writes every
    /// reference fully qualified, so a reference does not add an import.
    ///
    /// # Errors
    ///
    /// Returns an error if an external namespace mapping is not valid, or
    /// maps a namespace that this module generates. It also returns an error
    /// if a plugin declares a reference to a type that is not in the registry.
    fn module_config(
        &self,
        registry: &Registry,
        plugins: &[Arc<dyn EmitterPlugin<CSharp>>],
    ) -> Result<CodeGeneratorConfig> {
        self.csharp_config.check(self.config, registry)?;
        let mut config = self.config.clone();
        config.update_from(registry);
        self.csharp_config.requalify_enums(&mut config, registry);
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
    ) -> Result<()> {
        let w = &mut IndentedWriter::new(out, self.config.indent());
        let config = &plan.config;
        let lang = Self::lang(plan);

        Module::new(config).write(w, &lang)?;

        for (index, container) in plan.requalified.iter().map(Container::from).enumerate() {
            if index > 0 {
                writeln!(w)?;
            }
            plugin_items::write_type(w, &container, &lang, plan.items())?;
        }

        plugin_items::write_module_items(w, plan.items())
    }

    /// Renders the files of the items that go in their own file (see
    /// [`Item::in_own_file`](plugin::Item::in_own_file)). Each file has the
    /// header of the module without the module helpers, which the file of the
    /// module declares.
    ///
    /// # Errors
    ///
    /// Returns an error if an item cannot go in its own file.
    pub(crate) fn render_item_files(plan: &CheckedPlan<ModulePlan>) -> Result<Vec<ItemFile>> {
        let config = &plan.config;
        let lang = Self::lang(plan);

        plugin_items::item_files(
            naming::RULES.language,
            plan.items(),
            &module_file(config),
            config,
            |w, imports| write_module_header(w, config, &lang, imports),
        )
    }

    /// The language tag the module of `plan` is written with. It carries
    /// the plugins of the plan. It reads the requalified registry.
    fn lang(plan: &ModulePlan) -> CSharp {
        CSharp::new(&plan.config, &plan.requalified).with_plugins(&plan.plugins)
    }

    /// Rewrites every type reference in `holder` with
    /// [`requalify`](Self::requalify), exported to plugins for a
    /// [`Format`](crate::reflection::format::Format) as
    /// [`csharp::requalify_format`](crate::generation::csharp::requalify_format).
    pub(crate) fn requalify_type_names(
        config: &CodeGeneratorConfig,
        holder: &mut impl FormatHolder,
    ) {
        plugin::requalify_type_names(holder, |name| Self::requalify(config, name));
    }

    /// Default namespace spelling without explicit external mappings, exported
    /// to plugins as [`csharp::requalify`](crate::generation::csharp::requalify).
    /// Mapped references use [`CSharpConfig::requalify`] instead.
    ///
    /// It follows the C# rules for dotted namespaces.
    ///
    /// Unmapped namespaces are declared under the *root package* (the parent the
    /// installer nested this module under, or the module itself when it has
    /// none), so references are rooted there rather than at `module_name()`,
    /// which for a namespaced module already ends in its own namespace.
    ///
    /// 1. **Same namespace** — a `Named("Users")` reference inside the module
    ///    of namespace `Users`, `Company.Models.Users`, is stripped to `Root`
    ///    (bare name). Which namespace is the module's own comes from its
    ///    config (see [`CodeGeneratorConfig::generates`]), not from the last
    ///    segment of its name: inside the root module `Example.Kv`, a
    ///    `Named("Kv")` reference is another namespace (rule 2).
    /// 2. **Other namespace** — a `Named("Payments")` reference inside module
    ///    `Company.Models`, or inside its child `Company.Models.Users`, becomes
    ///    `Named("Company.Models.Payments")`.
    /// 3. **Root from a dotted root module** — a `Root` reference inside module
    ///    `Company.Models` is promoted to `Named("Company.Models")`, and stays
    ///    bare inside an undotted one (`Example`).
    /// 4. **Root from a namespaced module** — a `Root` reference inside
    ///    `Company.Models.Users` (parent `Company.Models`) becomes
    ///    `Named("Company.Models")`, and inside `Example.Users` (parent
    ///    `Example`) becomes `Named("Example")`, so that it cannot mean a
    ///    same-named type of the module's own.
    /// 5. **Explicit external namespace** — uses its full CLR namespace with
    ///    exact casing and a `global::` qualifier, independently of this
    ///    module's root package.
    ///
    /// This function applies rules 1 to 4. [`CSharpConfig::requalify`] applies
    /// rule 5, and calls this function for the other rules.
    pub(crate) fn requalify(
        config: &CodeGeneratorConfig,
        name: &QualifiedTypeName,
    ) -> QualifiedTypeName {
        match &name.namespace {
            Namespace::Named(namespace) => {
                if config.is_own_namespace(namespace) {
                    QualifiedTypeName::root(name.name.clone())
                } else {
                    QualifiedTypeName::namespaced(
                        format!("{}.{}", config.root_package(), namespace),
                        name.name.clone(),
                    )
                }
            }
            Namespace::Root => {
                if config.parent().is_some() || config.module_name().contains('.') {
                    QualifiedTypeName::namespaced(
                        config.root_package().to_string(),
                        name.name.clone(),
                    )
                } else {
                    name.clone()
                }
            }
        }
    }
}

/// The name of the source file of the module that `config` describes, without
/// its directory.
pub(crate) fn module_file(config: &CodeGeneratorConfig) -> String {
    let name = config.module_name();
    let leaf = name.rsplit('.').next().unwrap_or(name);
    format!("{}.cs", heck::AsUpperCamelCase(leaf))
}

#[cfg(test)]
mod tests;
