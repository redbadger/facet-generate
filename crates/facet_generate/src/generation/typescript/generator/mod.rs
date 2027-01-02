//! Top-level orchestrator for TypeScript code generation.
//!
//! [`TypeScriptCodeGenerator`] is the entry point for producing a single
//! TypeScript source file from a [`Registry`]. It carries the configuration and
//! the plugins, and delegates writing to the emitter layer.

use std::{
    io::{Result, Write},
    sync::Arc,
};

use crate::{
    Registry,
    generation::{
        CodeGeneratorConfig, Container, Emitter,
        indent::IndentedWriter,
        module::Module,
        naming::{check_identifiers, check_reserved_names},
        plugin::{self, EmitterPlugin, Requalify},
        registry_references,
        typescript::{emitter::TypeScript, naming},
    },
    reflection::format::{FormatHolder, Namespace, QualifiedTypeName},
};

/// Main configuration object for TypeScript code generation.
///
/// Wraps a [`CodeGeneratorConfig`]. The installer uses it for each module.
pub struct TypeScriptCodeGenerator<'a> {
    /// Language-independent configuration.
    pub(crate) config: &'a CodeGeneratorConfig,
    /// Plugins that control encoding-specific code generation.
    pub(crate) plugins: Vec<Arc<dyn EmitterPlugin<TypeScript>>>,
}

/// What the generator needs to check and write one module.
/// [`TypeScriptCodeGenerator::plan`] builds it.
pub(crate) struct ModulePlan<'r> {
    /// The config the module is written with, as
    /// [`module_config`](TypeScriptCodeGenerator::module_config) returns it.
    config: CodeGeneratorConfig,
    /// The module's registry as the caller gave it, in registry spelling.
    /// The check and the language tag read it.
    original: &'r Registry,
    /// The module's registry with every type reference requalified. The
    /// declarations are written from it.
    requalified: Registry,
    /// The generator's plugins that write into the module (see
    /// [`plugins_of_module`](plugin::plugins_of_module)).
    plugins: Vec<Arc<dyn EmitterPlugin<TypeScript>>>,
}

impl ModulePlan<'_> {
    /// The config the module is written with.
    pub(crate) const fn config(&self) -> &CodeGeneratorConfig {
        &self.config
    }

    /// The plugins that write into the module.
    pub(crate) fn plugins(&self) -> &[Arc<dyn EmitterPlugin<TypeScript>>] {
        &self.plugins
    }
}

#[cfg(all(
    test,
    any(feature = "kotlin", feature = "swift", feature = "typescript")
))]
impl<'a> crate::generation::CodeGenerator<'a> for TypeScriptCodeGenerator<'a> {
    fn new(config: &'a CodeGeneratorConfig) -> Self {
        TypeScriptCodeGenerator::new(config)
    }

    fn write_output<W: Write>(&mut self, writer: &mut W, registry: &Registry) -> Result<()> {
        self.output(writer, registry)
    }
}

impl<'a> TypeScriptCodeGenerator<'a> {
    /// Create a TypeScript code generator with no plugins (plain types only).
    ///
    /// Call [`with_plugins`](Self::with_plugins) to enable serialization.
    #[must_use]
    pub fn new(config: &'a CodeGeneratorConfig) -> Self {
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
    pub fn with_plugins(mut self, plugins: Vec<Arc<dyn EmitterPlugin<TypeScript>>>) -> Self {
        self.plugins = plugins;
        self
    }

    /// Produce a complete TypeScript source file for the types in `registry`.
    ///
    /// # Errors
    ///
    /// Returns an error if writing to `out` fails, or if a plugin declares a
    /// reference to a type that is not in the registry.
    pub fn output(&self, out: &mut impl Write, registry: &Registry) -> Result<()> {
        let plan = self.plan(registry)?;
        Self::validate(&plan)?;
        self.write_module(out, &plan)
    }

    /// The plan of the module for `registry`. It holds the module's config
    /// (see [`module_config`](Self::module_config)) and the registry in its two
    /// spellings.
    ///
    /// This function writes nothing. It does not run the checks of
    /// [`validate`](Self::validate), because the installer runs its own
    /// checks on the plan first.
    ///
    /// # Errors
    ///
    /// Returns an error if a plugin declares a reference to a type that is not
    /// in the registry.
    pub(crate) fn plan<'r>(&self, registry: &'r Registry) -> Result<ModulePlan<'r>> {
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

    /// Fails if the module of `plan` has a name that the generated code
    /// cannot use, or two values at module scope with one name. The values
    /// include the names that this generator's plugins declare (see
    /// [`check_module_values`](naming::check_module_values)). A type cannot
    /// have the name of an import of a plugin (see
    /// [`check_plugin_imports`](naming::check_plugin_imports)).
    ///
    /// The checks read the registry in registry spelling. The check for
    /// reserved names also gets the formats that the plugins declare. They
    /// have no effect there, because no TypeScript reserved name is bound to
    /// a format.
    ///
    /// # Errors
    ///
    /// Returns an [`InvalidInput`](std::io::ErrorKind::InvalidInput) error
    /// that names the first fault, or an error if a plugin fails to write its
    /// module helpers.
    pub(crate) fn validate(plan: &ModulePlan) -> Result<()> {
        check_reserved_names(
            plan.original,
            plan.config.declared_formats(),
            &naming::RULES,
        )?;
        naming::check_plugin_imports(plan.original, &plan.config, &plan.plugins)?;
        check_identifiers(plan.original, &naming::RULES, &naming::IDENTIFIERS)?;
        naming::check_module_values(plan.original, &plan.config, &plan.plugins)
    }

    /// The config the module for `registry` is written with: this generator's
    /// config, completed from the registry and from the types and the formats
    /// that the plugins reference, including every namespace the module
    /// imports
    /// ([`referenced_namespaces()`](CodeGeneratorConfig::referenced_namespaces())).
    ///
    /// # Errors
    ///
    /// Returns an error if a plugin declares a reference to a type that is not
    /// in the registry.
    fn module_config(
        &self,
        registry: &Registry,
        plugins: &[Arc<dyn EmitterPlugin<TypeScript>>],
    ) -> Result<CodeGeneratorConfig> {
        let mut config = self.config.clone();
        config.update_from(registry);
        <TypeScript as Requalify>::requalify_enums(&mut config, registry);
        Self::reference_requalified_types(&mut config, registry_references(registry).iter());
        let plugin_references = plugin::collect_references(plugins, &config)?;
        config.use_formats(&plugin_references.formats);
        config.reference_types(&plugin_references.types);
        Self::reference_requalified_types(&mut config, plugin_references.types.iter());
        Ok(config)
    }

    /// Write the module of `plan`. This function does not run the checks of
    /// [`validate`](Self::validate). The caller must run them first.
    ///
    /// # Errors
    ///
    /// Returns an error if writing to `out` fails.
    pub(crate) fn write_module(&self, out: &mut impl Write, plan: &ModulePlan) -> Result<()> {
        let w = &mut IndentedWriter::new(out, self.config.indent());
        let config = &plan.config;
        let lang = Self::lang(plan);

        Module::new(config).write(w, &lang)?;

        for container in plan.requalified.iter().map(Container::from) {
            container.write(w, &lang)?;
        }

        // Plugin module footers, once after every type.
        for plugin in lang.plugins() {
            plugin.module_footer(w as &mut dyn crate::generation::IndentWrite, config)?;
        }

        Ok(())
    }

    /// The language tag the module of `plan` is written with. It carries
    /// the plugins of the plan. It reads the registry in registry spelling.
    fn lang(plan: &ModulePlan) -> TypeScript {
        TypeScript::new(&plan.config, plan.original).with_plugins(&plan.plugins)
    }

    /// Rewrites every type reference in `holder` with
    /// [`requalify`](Self::requalify), exported to plugins for a
    /// [`Format`](crate::reflection::format::Format) as
    /// [`typescript::requalify_format`](crate::generation::typescript::requalify_format).
    pub(crate) fn requalify_type_names(
        config: &CodeGeneratorConfig,
        holder: &mut impl FormatHolder,
    ) {
        plugin::requalify_type_names(holder, |name| Self::requalify(config, name));
    }

    /// The spelling the emitter gives a reference to `name`, exported to
    /// plugins as
    /// [`typescript::requalify`](crate::generation::typescript::requalify).
    ///
    /// It follows the rules for TypeScript ES-module namespaces:
    ///
    /// 1. **Same-module type** — strip namespace to `Root` so it renders as a
    ///    bare name (e.g. `Child`).
    /// 2. **External type in different namespace** — keep its `Named` namespace,
    ///    which renders as `Namespace.Type` (e.g. `Other.Child`) via the
    ///    wildcard import added by the [`Module`](super::super::module::Module)
    ///    emitter.
    /// 3. **Root type seen from a namespaced module** — qualify it with the
    ///    root package (e.g. `Example.Shared`), which lives in a module of its
    ///    own. Only when the config knows the root package
    ///    ([`CodeGeneratorConfig::parent`], which the installer sets);
    ///    otherwise, and in the root module itself, it stays bare.
    pub(crate) fn requalify(
        config: &CodeGeneratorConfig,
        name: &QualifiedTypeName,
    ) -> QualifiedTypeName {
        match &name.namespace {
            // Same-module type: strip namespace so it renders as a bare name
            Namespace::Named(namespace) if namespace == config.module_name() => {
                QualifiedTypeName::root(name.name.clone())
            }
            // Root type from a namespaced module: reach it through the root
            // module's namespace import
            Namespace::Root if config.root_package() != config.module_name() => {
                QualifiedTypeName::namespaced(config.root_package().to_string(), name.name.clone())
            }
            _ => name.clone(),
        }
    }

    /// Adds the namespace of every reference in `names` that
    /// [`requalify`](Self::requalify) points into another module to
    /// [`referenced_namespaces()`](CodeGeneratorConfig::referenced_namespaces()),
    /// so that the module imports it. `update_from` (for the registry's
    /// references) and
    /// [`reference_types`](CodeGeneratorConfig::reference_types) (for the
    /// plugins') have already recorded the references that name their
    /// namespace; this adds the root package for the root types a namespaced
    /// module references.
    fn reference_requalified_types<'n>(
        config: &mut CodeGeneratorConfig,
        names: impl Iterator<Item = &'n QualifiedTypeName>,
    ) {
        let namespaces: Vec<String> = names
            .filter_map(|name| match Self::requalify(config, name).namespace {
                Namespace::Named(namespace) if namespace != config.module_name() => Some(namespace),
                _ => None,
            })
            .collect();
        config.add_referenced_namespaces(namespaces);
    }
}

#[cfg(test)]
mod tests;
