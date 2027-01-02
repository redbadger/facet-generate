use super::CodeGeneratorConfig;
use crate::Registry;

/// A module, as a plugin sees it when it
/// [checks](super::plugin::EmitterPlugin::check) the module, and when it makes the
/// [items](super::plugin::EmitterPlugin::module_items) of the module.
#[derive(Debug, Clone, Copy)]
pub struct ModuleView<'a> {
    config: &'a CodeGeneratorConfig,
    registry: &'a Registry,
}

impl<'a> ModuleView<'a> {
    /// Makes the view of the module that `config` describes. `registry` holds
    /// the types of the module.
    ///
    /// The generator makes the view for each plugin. Call this function only
    /// from a test that calls a hook directly.
    #[must_use]
    pub const fn new(config: &'a CodeGeneratorConfig, registry: &'a Registry) -> Self {
        Self { config, registry }
    }

    /// The config of the module. It is complete: it has the formats and the
    /// types that the [`references`](super::plugin::EmitterPlugin::references)
    /// of each plugin return.
    #[must_use]
    pub const fn config(&self) -> &'a CodeGeneratorConfig {
        self.config
    }

    /// The types that the module generates. It does not hold the types of the
    /// other modules.
    ///
    /// Each name in the registry, and in the formats of its types, is a registry
    /// name. Requalify it before you write it as a type reference (see
    /// [Naming references correctly](crate::guide::plugins#naming-references-correctly)).
    #[must_use]
    pub const fn registry(&self) -> &'a Registry {
        self.registry
    }
}
