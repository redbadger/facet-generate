//! Tests of the order of the checks. First come the checks that do not need the
//! items of the plugins, for every module. Then the plugins make their items
//! ([`EmitterPlugin::type_items`] and [`EmitterPlugin::module_items`]), and then
//! come the checks of the items.

use std::{
    io,
    sync::{Arc, Mutex},
};

use facet::Facet;

use super::{
    CodeGeneratorConfig,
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

/// The hook of `RecordsItems` that fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hook {
    Type,
    Module,
}

/// Records each call of `type_items`, as the name of the type, and each call of
/// `module_items`, as the namespace of the module. The hook `fails` fails in the
/// module of the namespace `fails_in`. In the other modules, `type_items` returns
/// `type_items` and `module_items` returns `items`.
#[derive(Debug, Clone)]
struct RecordsItems {
    calls: Arc<Mutex<Vec<String>>>,
    fails_in: Namespace,
    fails: Hook,
    items: Vec<Item>,
    type_items: Vec<Item>,
}

impl RecordsItems {
    fn failing_in(namespace: Namespace) -> Self {
        Self {
            calls: Arc::default(),
            fails_in: namespace,
            fails: Hook::Module,
            items: vec![],
            type_items: vec![],
        }
    }

    /// Records `call` of `hook` in the module of `config`.
    fn record(&self, hook: Hook, call: String, config: &CodeGeneratorConfig) -> io::Result<()> {
        self.calls.lock().unwrap().push(call);
        if hook == self.fails && *config.namespace() == self.fails_in {
            return Err(io::Error::other("no items today"));
        }
        Ok(())
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl<L> EmitterPlugin<L> for RecordsItems {
    fn type_items(&self, ctx: &EmitContext) -> io::Result<Vec<Item>> {
        self.record(Hook::Type, ctx.container.name.to_string(), ctx.config)?;
        Ok(self.type_items.clone())
    }

    fn module_items(&self, module: &ModuleView) -> io::Result<Vec<Item>> {
        let config = module.config();
        self.record(Hook::Module, config.namespace().to_string(), config)?;
        Ok(self.items.clone())
    }
}

fn kit() -> Namespace {
    Namespace::Named("kit".to_string())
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
            // `BincodePlugin` declares this class in its helpers.
            (
                holder("UuidSerde", Format::Uuid),
                "has the same name as `UuidSerde`",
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
            // `BincodePlugin` declares this constant in its helpers.
            (holder("HEX", Format::Uuid), "has the same name as `HEX`"),
        ],
        _ => panic!("{language}"),
    }
}

/// Checks that `check` and `generate` of the installer of `$language` return an
/// error that contains `$expected`, and do not write anything. `$calls` are the
/// namespaces of the modules for which `$plugin` must be asked for its items.
macro_rules! assert_installer_rejects {
    ($language:ident, $registry:expr, $plugin:expr, $expected:expr, $calls:expr) => {{
        let dir = tempfile::tempdir().unwrap();
        for entry in ["check", "generate"] {
            let plugin: RecordsItems = $plugin;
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
                    let plugin = RecordsItems::failing_in(Namespace::Root);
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
                    let plugin = RecordsItems::failing_in(Namespace::Root);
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
                        RecordsItems::failing_in(Namespace::Root),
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
                        RecordsItems::failing_in(Namespace::Root),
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
                    RecordsItems::failing_in(Namespace::Root),
                    "type `Kit` in the root namespace",
                    &[]
                );
            }

            /// The item of the first module has a fault, and the plugin fails in
            /// the second module.
            #[test]
            fn an_installer_asks_for_the_items_of_every_module_before_it_checks_them() {
                let mut registry = in_namespace(holder("Row", Format::U32), &kit());
                registry.extend(holder("Core", Format::U32));
                for (name, code) in [("Core", "class Core {}"), ("Other", "class Misnamed {}")] {
                    assert_installer_rejects!(
                        $language,
                        &registry,
                        RecordsItems {
                            items: vec![Item::class(name, Code::raw(code))],
                            ..RecordsItems::failing_in(kit())
                        },
                        "no items today",
                        &["ROOT::Core", "ROOT", "kit::Row", "kit"]
                    );
                }
            }

            /// The same with an item of a type. `module_items` is not called in
            /// the module in which `type_items` fails.
            #[test]
            fn an_installer_asks_for_the_items_of_every_type_before_it_checks_them() {
                let mut registry = in_namespace(holder("Row", Format::U32), &kit());
                registry.extend(holder("Core", Format::U32));
                for (name, code) in [("Core", "class Core {}"), ("Other", "class Misnamed {}")] {
                    assert_installer_rejects!(
                        $language,
                        &registry,
                        RecordsItems {
                            fails: Hook::Type,
                            type_items: vec![Item::class(name, Code::raw(code))],
                            ..RecordsItems::failing_in(kit())
                        },
                        "no items today",
                        &["ROOT::Core", "ROOT", "kit::Row"]
                    );
                }
            }
        }
    };
}

tests_of!(swift, SwiftCodeGenerator);
tests_of!(kotlin, KotlinCodeGenerator);
tests_of!(csharp, CSharpCodeGenerator);
tests_of!(typescript, TypeScriptCodeGenerator);
