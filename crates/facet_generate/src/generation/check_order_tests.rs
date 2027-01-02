//! Tests of the order of the checks. First come the checks that do not need the
//! items of the plugins, for every module. Then the plugins check every module
//! ([`EmitterPlugin::check`]). Then they make their items
//! ([`EmitterPlugin::type_items`] and [`EmitterPlugin::module_items`]), and then
//! come the checks of the items.

use std::{
    io,
    sync::{Arc, Mutex},
};

use facet::Facet;

use super::{
    CodeGeneratorConfig, GenerationError,
    bincode::BincodePlugin,
    code::Code,
    plugin::{EmitContext, EmitterPlugin, Item, ModuleView},
};
use crate::{
    Registry, reflect,
    reflection::format::{ContainerFormat, Doc, Format, Named, Namespace, QualifiedTypeName},
};

#[derive(Facet)]
#[repr(C)]
#[expect(dead_code, reason = "the variants only have to exist for reflection")]
enum Color {
    Red,
    Green,
}

/// A hook of `RecordsCalls` that can fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hook {
    Check,
    Type,
    Module,
}

/// Records each call of `check`, as `check` and the namespace of the module, each
/// call of `type_items`, as the name of the type, and each call of
/// `module_items`, as the namespace of the module. The hook `fails` fails in the
/// module of the namespace `fails_in`. In the other modules, `type_items` returns
/// `type_items` and `module_items` returns `items`.
#[derive(Debug, Clone)]
struct RecordsCalls {
    calls: Arc<Mutex<Vec<String>>>,
    fails_in: Namespace,
    fails: Hook,
    items: Vec<Item>,
    type_items: Vec<Item>,
    module_of: Option<QualifiedTypeName>,
}

impl RecordsCalls {
    fn failing_in(namespace: Namespace) -> Self {
        Self {
            calls: Arc::default(),
            fails_in: namespace,
            fails: Hook::Module,
            items: vec![],
            type_items: vec![],
            module_of: None,
        }
    }

    /// A plugin of which no hook fails, because no module has the namespace.
    fn accepting() -> Self {
        Self::failing_in(Namespace::Named("none".to_string()))
    }

    fn rejecting(namespace: Namespace) -> Self {
        Self {
            fails: Hook::Check,
            ..Self::failing_in(namespace)
        }
    }

    /// Records `call` of `hook` in the module of `config`.
    fn record(&self, hook: Hook, call: String, config: &CodeGeneratorConfig) -> io::Result<()> {
        self.calls.lock().unwrap().push(call);
        if hook == self.fails && *config.namespace() == self.fails_in {
            return Err(io::Error::other(match hook {
                Hook::Check => "not this module",
                Hook::Type | Hook::Module => "no items today",
            }));
        }
        Ok(())
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl<L> EmitterPlugin<L> for RecordsCalls {
    fn module_of(&self) -> Option<&QualifiedTypeName> {
        self.module_of.as_ref()
    }

    fn check(&self, module: &ModuleView) -> Result<(), GenerationError> {
        let config = module.config();
        self.record(Hook::Check, format!("check {}", config.namespace()), config)?;
        Ok(())
    }

    fn type_items(&self, ctx: &EmitContext) -> Result<Vec<Item>, GenerationError> {
        self.record(Hook::Type, ctx.container.name.to_string(), ctx.config)?;
        Ok(self.type_items.clone())
    }

    fn module_items(&self, module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        let config = module.config();
        self.record(Hook::Module, config.namespace().to_string(), config)?;
        Ok(self.items.clone())
    }
}

fn kit() -> Namespace {
    Namespace::Named("kit".to_string())
}

/// A registry with the struct `Core` in ROOT and the struct `Row` in `kit`.
fn two_modules() -> Registry {
    let mut registry = in_namespace(holder("Row", Format::U32), &kit());
    registry.extend(holder("Core", Format::U32));
    registry
}

/// A registry with the struct `name`, which has one field of `format`.
fn holder(name: &str, format: Format) -> Registry {
    Registry::from([(
        QualifiedTypeName::root(name.to_string()),
        ContainerFormat::Struct(
            vec![Named {
                name: "value".to_string(),
                doc: Doc::new(),
                value: format,
            }],
            Doc::new(),
        ),
    )])
}

/// `registry` with each type in `namespace`. The types must not refer to each
/// other.
fn in_namespace(registry: Registry, namespace: &Namespace) -> Registry {
    registry
        .into_iter()
        .map(|(name, container)| {
            let name = QualifiedTypeName {
                namespace: namespace.clone(),
                ..name
            };
            (name, container)
        })
        .collect()
}

/// Registries that `language` rejects, each with a part of the error. The
/// checks that find the faults are different.
fn faults(language: &str) -> Vec<(Registry, &'static str)> {
    let reserved = |name| holder(name, Format::U32);
    let tuple = |len| Format::Tuple(vec![Format::U8; len]);
    match language {
        "swift" => vec![
            (reserved("Any"), "type `Any`"),
            (
                holder("Holder", Format::Set(Box::new(tuple(2)))),
                "not Hashable",
            ),
        ],
        "kotlin" => vec![
            (reserved("Any"), "type `Any`"),
            (holder("Holder", tuple(13)), "a tuple of 13 elements"),
        ],
        "csharp" => vec![
            (reserved("Enum"), "type `Enum`"),
            (
                holder(
                    "Holder",
                    Format::Option(Box::new(Format::Option(Box::new(Format::U32)))),
                ),
                "Option<Option<T>>",
            ),
        ],
        "typescript" => vec![
            (reserved("Optional"), "type `Optional`"),
            (
                {
                    let mut registry = reflect!(Color).unwrap();
                    registry.extend(holder("matchColor", Format::U32));
                    registry
                },
                "would both be `matchColor`",
            ),
        ],
        _ => panic!("{language}"),
    }
}

/// Checks that `check` and `generate` of the installer of `$language` return an
/// error that contains `$expected`, and do not write anything. `$calls` are the
/// calls that `$plugin` must record.
macro_rules! assert_installer_rejects {
    ($language:ident, $registry:expr, $plugin:expr, $expected:expr, $calls:expr) => {{
        let dir = tempfile::tempdir().unwrap();
        for entry in ["check", "generate"] {
            let plugin: RecordsCalls = $plugin;
            let installer = $language::Installer::new("Example", dir.path())
                .plugin(BincodePlugin)
                .plugin(plugin.clone());
            let result = if entry == "check" {
                installer.check($registry)
            } else {
                installer.generate($registry)
            };
            let error = result.expect_err(entry).to_string();
            assert!(error.contains($expected), "{entry}: {error}");
            assert_eq!(plugin.calls(), $calls as &[&str], "{entry}: {error}");
            assert!(dir.path().read_dir().unwrap().next().is_none(), "{entry}");
        }
    }};
}

/// The tests for one language.
macro_rules! tests_of {
    ($language:ident, $generator:ident) => {
        mod $language {
            use super::*;
            use crate::generation::$language;

            #[test]
            fn a_generator_checks_the_registry_before_it_asks_for_items() {
                for (registry, expected) in faults(stringify!($language)) {
                    let plugin = RecordsCalls::failing_in(Namespace::Root);
                    let config = CodeGeneratorConfig::new("Example".to_string());
                    let mut out = Vec::new();
                    let error = $language::$generator::new(&config)
                        .with_plugins(vec![Arc::new(BincodePlugin), Arc::new(plugin.clone())])
                        .output(&mut out, &registry)
                        .unwrap_err()
                        .to_string();
                    assert!(error.contains(expected), "{error}");
                    assert!(plugin.calls().is_empty(), "{error}");
                    assert!(out.is_empty());
                }
            }

            #[test]
            fn install_module_checks_the_registry_before_it_asks_for_items() {
                for (registry, expected) in faults(stringify!($language)) {
                    let plugin = RecordsCalls::failing_in(Namespace::Root);
                    let config = CodeGeneratorConfig::new("Example".to_string());
                    let dir = tempfile::tempdir().unwrap();
                    let error = $language::Installer::new("Example", dir.path())
                        .plugin(BincodePlugin)
                        .plugin(plugin.clone())
                        .install_module(&config, &registry)
                        .unwrap_err()
                        .to_string();
                    assert!(error.contains(expected), "{error}");
                    assert!(plugin.calls().is_empty(), "{error}");
                    assert!(dir.path().read_dir().unwrap().next().is_none());
                }
            }

            #[test]
            fn an_installer_checks_the_registry_before_it_asks_for_items() {
                for (registry, expected) in faults(stringify!($language)) {
                    assert_installer_rejects!(
                        $language,
                        &registry,
                        RecordsCalls::failing_in(Namespace::Root),
                        expected,
                        &[]
                    );
                }
            }

            /// The fault is in the second module, and the plugin fails in the
            /// first one.
            #[test]
            fn an_installer_checks_every_module_before_it_asks_for_items() {
                for (registry, expected) in faults(stringify!($language)) {
                    let mut registry = in_namespace(registry, &kit());
                    registry.extend(holder("Core", Format::U32));
                    assert_installer_rejects!(
                        $language,
                        &registry,
                        RecordsCalls::failing_in(Namespace::Root),
                        expected,
                        &[]
                    );
                }
            }

            /// The installer compares the modules with each other before it
            /// asks for items. The type `Kit` has the name of the module of the
            /// namespace `Kit`.
            #[test]
            fn an_installer_compares_the_modules_before_it_asks_for_items() {
                let kit = Namespace::Named("Kit".to_string());
                let row = QualifiedTypeName {
                    namespace: kit.clone(),
                    name: "Row".to_string(),
                };
                let mut registry = in_namespace(holder("Row", Format::U32), &kit);
                registry.extend(holder("Kit", Format::TypeName(row)));
                assert_installer_rejects!(
                    $language,
                    &registry,
                    RecordsCalls::failing_in(Namespace::Root),
                    "type `Kit` in the root namespace",
                    &[]
                );
            }

            /// The item of the first module has a fault, and the plugin fails in
            /// the second module.
            #[test]
            fn an_installer_asks_for_the_items_of_every_module_before_it_checks_them() {
                let registry = two_modules();
                for (name, code) in [("Core", "class Core {}"), ("Other", "class Misnamed {}")] {
                    assert_installer_rejects!(
                        $language,
                        &registry,
                        RecordsCalls {
                            items: vec![Item::class(name, Code::raw(code))],
                            ..RecordsCalls::failing_in(kit())
                        },
                        "no items today",
                        &[
                            "check ROOT",
                            "check kit",
                            "ROOT::Core",
                            "ROOT",
                            "kit::Row",
                            "kit"
                        ]
                    );
                }
            }

            /// The same with an item of a type. `module_items` is not called in
            /// the module in which `type_items` fails.
            #[test]
            fn an_installer_asks_for_the_items_of_every_type_before_it_checks_them() {
                let registry = two_modules();
                for (name, code) in [("Core", "class Core {}"), ("Other", "class Misnamed {}")] {
                    assert_installer_rejects!(
                        $language,
                        &registry,
                        RecordsCalls {
                            fails: Hook::Type,
                            type_items: vec![Item::class(name, Code::raw(code))],
                            ..RecordsCalls::failing_in(kit())
                        },
                        "no items today",
                        &["check ROOT", "check kit", "ROOT::Core", "ROOT", "kit::Row"]
                    );
                }
            }

            /// A plugin can check each module one time, and no plugin makes its
            /// items before every plugin checked every module.
            #[test]
            fn the_plugins_check_every_module_before_they_make_items() {
                let first = RecordsCalls::accepting();
                // The two plugins record their calls in one list.
                let second = first.clone();
                let dir = tempfile::tempdir().unwrap();
                $language::Installer::new("Example", dir.path())
                    .plugin(first.clone())
                    .plugin(second)
                    .generate(&two_modules())
                    .unwrap();
                assert_eq!(
                    first.calls(),
                    [
                        "check ROOT",
                        "check ROOT",
                        "check kit",
                        "check kit",
                        "ROOT::Core",
                        "ROOT::Core",
                        "ROOT",
                        "ROOT",
                        "kit::Row",
                        "kit::Row",
                        "kit",
                        "kit",
                    ]
                );
            }

            /// The plugin rejects the second module, and is not asked for the
            /// items of the first one.
            #[test]
            fn an_installer_does_not_ask_for_items_if_a_plugin_rejects_a_module() {
                assert_installer_rejects!(
                    $language,
                    &two_modules(),
                    RecordsCalls::rejecting(kit()),
                    "not this module",
                    &["check ROOT", "check kit"]
                );
            }

            #[test]
            fn a_plugin_with_a_type_checks_only_the_module_of_the_type() {
                let plugin = RecordsCalls {
                    module_of: Some(QualifiedTypeName::namespaced(
                        "kit".to_string(),
                        "Row".to_string(),
                    )),
                    ..RecordsCalls::rejecting(Namespace::Root)
                };
                let dir = tempfile::tempdir().unwrap();
                $language::Installer::new("Example", dir.path())
                    .plugin(plugin.clone())
                    .generate(&two_modules())
                    .unwrap();
                assert_eq!(plugin.calls(), ["check kit", "kit::Row", "kit"]);
            }

            #[test]
            fn a_generator_does_not_write_if_a_plugin_rejects_the_module() {
                let plugin = RecordsCalls::rejecting(Namespace::Root);
                let config = CodeGeneratorConfig::new("Example".to_string());
                let mut out = Vec::new();
                let error = $language::$generator::new(&config)
                    .with_plugins(vec![Arc::new(plugin.clone())])
                    .output(&mut out, &holder("Core", Format::U32))
                    .unwrap_err()
                    .to_string();
                assert_eq!(error, "not this module");
                assert_eq!(plugin.calls(), ["check ROOT"]);
                assert!(out.is_empty());
            }

            #[test]
            fn install_module_does_not_write_if_a_plugin_rejects_the_module() {
                let plugin = RecordsCalls::rejecting(Namespace::Root);
                let config = CodeGeneratorConfig::new("Example".to_string());
                let dir = tempfile::tempdir().unwrap();
                let error = $language::Installer::new("Example", dir.path())
                    .plugin(plugin.clone())
                    .install_module(&config, &holder("Core", Format::U32))
                    .unwrap_err()
                    .to_string();
                assert_eq!(error, "not this module");
                assert_eq!(plugin.calls(), ["check ROOT"]);
                assert!(dir.path().read_dir().unwrap().next().is_none());
            }
        }
    };
}

tests_of!(swift, SwiftCodeGenerator);
tests_of!(kotlin, KotlinCodeGenerator);
tests_of!(csharp, CSharpCodeGenerator);
tests_of!(typescript, TypeScriptCodeGenerator);
