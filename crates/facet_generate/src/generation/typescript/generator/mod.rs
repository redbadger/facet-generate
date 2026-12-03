//! Top-level orchestrator for TypeScript code generation.
//!
//! [`TypeScriptCodeGenerator`] implements [`CodeGenerator`] and is the entry point for
//! producing a single TypeScript source file from a [`Registry`]. It carries the
//! configuration and the plugins, and delegates writing to the emitter layer.

use std::{
    io::{Result, Write},
    sync::Arc,
};

use crate::{
    Registry,
    generation::{
        CodeGenerator, CodeGeneratorConfig, Container, Emitter,
        indent::IndentedWriter,
        module::Module,
        naming::check_reserved_names,
        plugin::{self, EmitterPlugin, Requalify},
        registry_references,
        typescript::{emitter::TypeScript, naming},
    },
    reflection::format::{Format, FormatHolder, Namespace, QualifiedTypeName},
};

/// Main configuration object for TypeScript code generation.
///
/// Wraps a [`CodeGeneratorConfig`] and implements [`CodeGenerator`] so it
/// can be used by the installer pipeline.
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
}

impl ModulePlan<'_> {
    /// The config the module is written with.
    pub(crate) fn config(&self) -> &CodeGeneratorConfig {
        &self.config
    }
}

impl<'a> CodeGenerator<'a> for TypeScriptCodeGenerator<'a> {
    fn new(config: &'a CodeGeneratorConfig) -> Self {
        Self {
            config,
            plugins: vec![],
        }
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
        let config = self.module_config(registry)?;
        let requalified = Self::update_qualified_names(&config, registry);
        Ok(ModulePlan {
            config,
            original: registry,
            requalified,
        })
    }

    /// Fails if the module of `plan` has a name that the generated code
    /// cannot use.
    ///
    /// The check reads the registry in registry spelling.
    ///
    /// # Errors
    ///
    /// Returns an [`InvalidInput`](std::io::ErrorKind::InvalidInput) error
    /// that names the first fault.
    pub(crate) fn validate(plan: &ModulePlan) -> Result<()> {
        check_reserved_names(plan.original, &naming::RULES)
    }

    /// The config the module for `registry` is written with: this generator's
    /// config, completed from the registry and from the types the plugins
    /// reference, including every namespace the module imports
    /// ([`referenced_namespaces`](CodeGeneratorConfig::referenced_namespaces)).
    ///
    /// # Errors
    ///
    /// Returns an error if a plugin declares a reference to a type that is not
    /// in the registry.
    fn module_config(&self, registry: &Registry) -> Result<CodeGeneratorConfig> {
        let mut config = self.config.clone();
        config.update_from(registry);
        <TypeScript as Requalify>::requalify_enums(&mut config, registry);
        Self::reference_requalified_namespaces(&mut config, registry_references(registry).iter());
        let plugin_references = plugin::referenced_types(&self.plugins, &config)?;
        config.reference_types(&plugin_references);
        Self::reference_requalified_namespaces(&mut config, plugin_references.iter());
        Ok(config)
    }

    /// Write the module of `plan`. This function does not run the checks of
    /// [`validate`](Self::validate). The caller must run them first.
    ///
    /// # Errors
    ///
    /// Returns an error if writing to `out` fails.
    pub(crate) fn write_module(&self, out: &mut impl Write, plan: &ModulePlan) -> Result<()> {
        let w = &mut IndentedWriter::new(out, self.config.indent);
        let config = &plan.config;
        let lang = self.lang(plan);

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
    /// this generator's plugins. It reads the registry in registry spelling.
    fn lang(&self, plan: &ModulePlan) -> TypeScript {
        let mut lang = TypeScript::new(&plan.config, plan.original);
        for p in &self.plugins {
            lang = lang.with_plugin(p.clone());
        }
        lang
    }

    /// Updates [`QualifiedTypeName`] instances for TypeScript's ES-module
    /// namespacing:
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
    fn update_qualified_names(config: &CodeGeneratorConfig, registry: &Registry) -> Registry {
        let mut updated_registry = registry.clone();

        for container_format in updated_registry.values_mut() {
            Self::requalify_type_names(config, container_format);
        }

        updated_registry
    }

    /// Rewrites every type reference in `holder` with
    /// [`requalify`](Self::requalify), exported to plugins for a [`Format`] as
    /// [`typescript::requalify_format`](crate::generation::typescript::requalify_format).
    pub(crate) fn requalify_type_names(
        config: &CodeGeneratorConfig,
        holder: &mut impl FormatHolder,
    ) {
        let _ = holder.visit_mut(&mut |format| {
            if let Format::TypeName(qualified_name) = format {
                *qualified_name = Self::requalify(config, qualified_name);
            }
            Ok(())
        });
    }

    /// The spelling [`update_qualified_names`](Self::update_qualified_names)
    /// gives a reference to `name`, exported to plugins as
    /// [`typescript::requalify`](crate::generation::typescript::requalify).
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
    /// [`referenced_namespaces`](CodeGeneratorConfig::referenced_namespaces),
    /// so that the module imports it. `update_from` (for the registry's
    /// references) and
    /// [`reference_types`](CodeGeneratorConfig::reference_types) (for the
    /// plugins') have already recorded the references that name their
    /// namespace; this adds the root package for the root types a namespaced
    /// module references.
    fn reference_requalified_namespaces<'n>(
        config: &mut CodeGeneratorConfig,
        names: impl Iterator<Item = &'n QualifiedTypeName>,
    ) {
        let namespaces: Vec<String> = names
            .filter_map(|name| match Self::requalify(config, name).namespace {
                Namespace::Named(namespace) if namespace != config.module_name() => Some(namespace),
                _ => None,
            })
            .collect();
        config.referenced_namespaces.extend(namespaces);
    }
}

#[cfg(test)]
mod tests;
