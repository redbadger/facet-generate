//! Top-level orchestrator for Swift code generation.
//!
//! [`SwiftCodeGenerator`] is the entry point for producing a single Swift
//! source file from a [`Registry`].

use std::{
    collections::BTreeSet,
    io::{self, Write},
    sync::Arc,
};

use crate::{
    Registry,
    generation::{
        CodeGeneratorConfig, Container, Emitter, GenerationError,
        checked_plan::{CheckedPlan, Plan},
        indent::IndentedWriter,
        module::Module,
        module_view::ModuleView,
        naming::{check_identifiers, check_reserved_names},
        plugin::{self, EmitterPlugin, Requalify},
        plugin_items::{self, ItemFile, PluginItem},
        registry_references,
        swift::{
            conformance::{Conformance, check_hashable},
            emitter::{Swift, write_module_header},
            indirect::Indirection,
            naming,
        },
    },
    reflection::format::{FormatHolder, Namespace, QualifiedTypeName},
};

/// Main configuration object for Swift code generation.
///
/// Wraps a [`CodeGeneratorConfig`]. The installer uses it for each module.
pub struct SwiftCodeGenerator<'a> {
    /// Language-independent configuration.
    pub(crate) config: &'a CodeGeneratorConfig,
    /// Pre-built plugins supplied by the caller (e.g. from the installer).
    pub(crate) plugins: Vec<Arc<dyn EmitterPlugin<Swift>>>,
    /// Which types conform to `Hashable` and `Equatable`, decided over the
    /// whole registry, when the installer supplies it. Without it, they are
    /// decided over the registry the generator is given, and every type from
    /// elsewhere is assumed to conform.
    pub(crate) conformance: Option<Arc<Conformance>>,
}

/// What the generator needs to check and write one module, without the items of
/// the plugins. [`SwiftCodeGenerator::plan`] builds it, and [`CheckedPlan`] checks it
/// and adds the items.
pub(crate) struct ModulePlan<'r> {
    /// The config the module is written with, as
    /// [`module_config`](SwiftCodeGenerator::module_config) returns it.
    config: CodeGeneratorConfig,
    /// The module's registry as the caller gave it, in registry spelling.
    /// Every check and the conformance read it (#293).
    original: &'r Registry,
    /// The module's registry with every type reference requalified. The
    /// declarations are written from it.
    requalified: Registry,
    /// Which types conform to `Hashable` and `Equatable`.
    conformance: Arc<Conformance>,
    /// The members of the module's structs that need a box, found in
    /// `original`.
    indirection: Arc<Indirection>,
    /// The generator's plugins that write into the module (see
    /// [`plugins_of_module`](plugin::plugins_of_module)).
    plugins: Vec<Arc<dyn EmitterPlugin<Swift>>>,
}

impl ModulePlan<'_> {
    /// The config the module is written with.
    pub(crate) const fn config(&self) -> &CodeGeneratorConfig {
        &self.config
    }

    /// The plugins that write into the module.
    pub(crate) fn plugins(&self) -> &[Arc<dyn EmitterPlugin<Swift>>] {
        &self.plugins
    }
}

impl Plan for ModulePlan<'_> {
    /// Fails if the module has a name that the generated code cannot use, or a
    /// map key or set element that is not `Hashable`.
    ///
    /// The checks read the registry in registry spelling. The check for
    /// `Hashable` also reads the formats that the plugins declare. The check
    /// for reserved names also gets these formats. They have no effect there,
    /// because no Swift reserved name is bound to a format.
    fn check(&self) -> Result<(), GenerationError> {
        check_reserved_names(
            self.original,
            self.config.declared_formats(),
            &naming::RULES,
        )?;
        check_hashable(self.original, &self.conformance, &self.config)?;
        check_identifiers(self.original, &naming::RULES, &naming::IDENTIFIERS)
    }

    fn check_with_plugins(&self) -> Result<(), GenerationError> {
        plugin::check_module(&self.plugins, &ModuleView::new(&self.config, self.original))
    }

    fn collect_items(&self) -> Result<Vec<PluginItem>, GenerationError> {
        plugin_items::collect_items(
            &SwiftCodeGenerator::lang(self),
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
impl<'a> crate::generation::CodeGenerator<'a> for SwiftCodeGenerator<'a> {
    fn new(config: &'a CodeGeneratorConfig) -> Self {
        SwiftCodeGenerator::new(config)
    }

    fn write_output<W: std::io::Write>(
        &mut self,
        writer: &mut W,
        registry: &Registry,
    ) -> Result<(), GenerationError> {
        self.output(writer, registry)
    }
}

impl<'a> SwiftCodeGenerator<'a> {
    /// Create a Swift code generator with no encoding (plain types only).
    ///
    /// Call [`with_plugins`](Self::with_plugins) to enable serialization.
    #[must_use]
    pub fn new(config: &'a CodeGeneratorConfig) -> Self {
        Self {
            config,
            plugins: vec![],
            conformance: None,
        }
    }

    /// Set the pre-built plugin list, returning the modified generator.
    ///
    /// The generator calls a plugin that has a
    /// [`module_of`](EmitterPlugin::module_of) type only if the registry of the
    /// module has that type. If it does not, the generator does not return an
    /// error, because the type can be in another module.
    #[must_use]
    pub fn with_plugins(mut self, plugins: Vec<Arc<dyn EmitterPlugin<Swift>>>) -> Self {
        self.plugins = plugins;
        self
    }

    /// Set the conformance, decided over the whole registry, that the module
    /// is written with, returning the modified generator.
    #[must_use]
    pub(crate) fn with_conformance(mut self, conformance: Arc<Conformance>) -> Self {
        self.conformance = Some(conformance);
        self
    }

    /// The conformance the module for `registry` is written with: the one
    /// from the installer, or else the one decided over `registry`.
    ///
    /// `registry` must be in registry spelling, not requalified. A requalified
    /// reference to a ROOT type (`Example.Shared`) is not in the registry, so
    /// the conformance code takes that type to conform.
    fn conformance(&self, config: &CodeGeneratorConfig, registry: &Registry) -> Arc<Conformance> {
        self.conformance
            .clone()
            .unwrap_or_else(|| Arc::new(Conformance::of(registry, config.external_packages())))
    }

    /// The language tag the module of `plan` is written with. It carries
    /// the plugins of the plan, the type sets of the plan's conformance, and
    /// the plan's members that need a box.
    fn lang(plan: &ModulePlan) -> Swift {
        Swift::decided_by(&plan.config, &plan.conformance, plan.indirection.clone())
            .with_plugins(&plan.plugins)
    }

    /// Produce a complete Swift source file for `registry`.
    ///
    /// # Errors
    ///
    /// Returns an error if writing to `out` fails, or if a plugin declares a
    /// reference to a type that is not in the registry. Returns
    /// [`GenerationError::Invalid`], before it writes anything, if the registry
    /// has a name that the generated code cannot use, or a map key or set
    /// element that is not `Hashable`.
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
    /// (see [`module_config`](Self::module_config)), the registry in its two
    /// spellings, the conformance that the module is written with, and the
    /// members that need a box.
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
        // The checks and the declarations use the same conformance, decided
        // before the registry is requalified (#293).
        let conformance = self.conformance(&config, registry);
        // The emitter asks by the name of a struct and of a member, which
        // requalification does not change.
        let indirection = Arc::new(Indirection::of(registry));
        let requalified =
            plugin::requalify_registry(registry, |name| Self::requalify(&config, name));
        Ok(ModulePlan {
            config,
            original: registry,
            requalified,
            conformance,
            indirection,
            plugins,
        })
    }

    /// The config the module for `registry` is written with: this
    /// generator's, updated from the registry, with every type reference the
    /// registry and the plugins make recorded in
    /// [`external_definitions`](CodeGeneratorConfig::external_definitions),
    /// which decide the module's imports and its target's dependencies.
    ///
    /// Asks each plugin for its
    /// [`references`](EmitterPlugin::references). The config
    /// records each format as if a type of the module had a field of that
    /// format.
    ///
    /// # Errors
    ///
    /// Returns an error if a plugin declares a reference to a type that is not
    /// in the registry.
    fn module_config(
        &self,
        registry: &Registry,
        plugins: &[Arc<dyn EmitterPlugin<Swift>>],
    ) -> Result<CodeGeneratorConfig, GenerationError> {
        let mut config = self.config.clone();
        config.update_from(registry);
        <Swift as Requalify>::requalify_enums(&mut config, registry);
        Self::reference_requalified_types(&mut config, &registry_references(registry));

        let plugin_references = plugin::collect_references(plugins, &config)?;
        config.use_formats(&plugin_references.formats);
        config.reference_types(&plugin_references.types);
        Self::reference_requalified_types(&mut config, &plugin_references.types);

        Ok(config)
    }

    /// Write the module of `plan`.
    pub(crate) fn write_module(
        &self,
        out: &mut impl Write,
        plan: &CheckedPlan<ModulePlan>,
    ) -> io::Result<()> {
        let w = &mut IndentedWriter::new(out, self.config.indent());
        let config = &plan.config;
        let lang = Self::lang(plan);

        Module::new(config).write(w, &lang)?;

        for container in plan.requalified.iter().map(Container::from) {
            writeln!(w)?;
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
        let lang = Self::lang(plan);

        plugin_items::item_files(
            naming::RULES.language,
            plan.items(),
            &module_file(config),
            config,
            |w, imports| write_module_header(w, config, &lang, imports),
        )
    }

    /// Rewrites every type reference in `holder` with
    /// [`requalify`](Self::requalify), exported to plugins for a
    /// [`Format`](crate::reflection::format::Format) as
    /// [`swift::requalify_format`](crate::generation::swift::requalify_format).
    pub(crate) fn requalify_type_names(
        config: &CodeGeneratorConfig,
        holder: &mut impl FormatHolder,
    ) {
        plugin::requalify_type_names(holder, |name| Self::requalify(config, name));
    }

    /// The spelling a reference to `name` is written with.
    ///
    /// A ROOT type seen from a namespaced module lives in the root package's
    /// target, so it is qualified with it (`Example.Shared`), which also keeps
    /// a same-named type of the module's own from capturing it. Only when the
    /// config knows the root package ([`CodeGeneratorConfig::parent`], which
    /// the installer sets); otherwise, and in the root module itself, every
    /// reference is unchanged. Exported to plugins as
    /// [`swift::requalify`](crate::generation::swift::requalify).
    pub(crate) fn requalify(
        config: &CodeGeneratorConfig,
        name: &QualifiedTypeName,
    ) -> QualifiedTypeName {
        match &name.namespace {
            Namespace::Root if config.root_package() != config.module_name() => {
                QualifiedTypeName::namespaced(config.root_package().to_string(), name.name.clone())
            }
            _ => name.clone(),
        }
    }

    /// Records the ROOT types among `names` (the types a namespaced module
    /// references, in registry spelling) in its
    /// [`external_definitions`](CodeGeneratorConfig::external_definitions),
    /// under the root package, so that the module imports the root package's
    /// target and the installer makes it a dependency.
    pub(crate) fn reference_requalified_types<'n>(
        config: &mut CodeGeneratorConfig,
        names: impl IntoIterator<Item = &'n QualifiedTypeName>,
    ) {
        let root_package = config.root_package().to_string();
        if root_package == config.module_name() {
            return;
        }

        let names: BTreeSet<&str> = names
            .into_iter()
            .filter(|name| name.namespace == Namespace::Root)
            .map(|name| name.name.as_str())
            .collect();
        if names.is_empty() {
            return;
        }

        config.add_external_definitions(root_package, names);
    }
}

/// The name of the source file of the module that `config` describes, without
/// its directory.
pub(crate) fn module_file(config: &CodeGeneratorConfig) -> String {
    format!("{}.swift", heck::AsUpperCamelCase(config.module_name()))
}

#[cfg(test)]
mod tests;
