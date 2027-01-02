//! Unit tests for [`SwiftCodeGenerator`] — import generation and qualified-name
//! resolution.
//!
//! Tests build small [`Registry`] values by hand (rather than via the
//! `reflect!` macro) so that module and external-package configurations can
//! be controlled precisely.
//!
//! # Coverage
//!
//! | Area | What is tested |
//! |------|----------------|
//! | Serde imports | `BincodePlugin` triggers `import Serde`; no plugin does not |
//! | External definitions | External namespaces appear as `import` statements |
//! | Plugin config | Plugins propagate through to generated output |
//! | Container functions | Complex types (e.g. `Seq`) trigger the container functions when a plugin is active |

use std::collections::BTreeMap;

use std::sync::Arc;

use crate::{
    generation::{
        CodeGeneratorConfig, bincode::BincodePlugin, json::JsonPlugin, plugin::EmitterPlugin,
    },
    reflection::format::{
        ContainerFormat, Doc, EnumFormat, EnumTagging, Format, Named, Namespace, QualifiedTypeName,
        VariantFormat,
    },
};

use super::*;
use crate::generation::{
    ExternalPackages,
    swift::{conformance::Conformance, emitter::Swift},
};

fn generate(
    config: &CodeGeneratorConfig,
    plugins: Vec<Arc<dyn EmitterPlugin<Swift>>>,
    registry: &Registry,
) -> String {
    let generator = SwiftCodeGenerator::new(config).with_plugins(plugins);
    let mut output = Vec::new();
    generator.output(&mut output, registry).unwrap();
    String::from_utf8(output).unwrap()
}

#[test]
fn test_no_encoding_does_not_import_serde() {
    let config = CodeGeneratorConfig::new("MyPackage".to_string());

    let mut registry = Registry::new();
    let fields = vec![Named {
        name: "id".to_string(),
        doc: Doc::new(),
        value: Format::U32,
    }];
    registry.insert(
        QualifiedTypeName::root("MyStruct".to_string()),
        ContainerFormat::Struct(fields, Doc::new()),
    );

    let output = generate(&config, vec![], &registry);

    assert!(
        !output.contains("import Serde"),
        "Should not import Serde when encoding is None: {output}"
    );
}

#[test]
fn test_bincode_encoding_has_serde_import() {
    let config = CodeGeneratorConfig::new("MyPackage".to_string());

    let mut registry = Registry::new();
    let fields = vec![Named {
        name: "name".to_string(),
        doc: Doc::new(),
        value: Format::Str,
    }];
    registry.insert(
        QualifiedTypeName::root("MyStruct".to_string()),
        ContainerFormat::Struct(fields, Doc::new()),
    );

    let output = generate(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(
        output.contains("import Serde"),
        "Bincode encoding should import Serde: {output}"
    );
}

#[test]
fn test_preamble_includes_external_definition_imports() {
    let mut external_definitions = BTreeMap::new();
    external_definitions.insert("another_target".to_string(), vec!["Child".to_string()]);

    let config = CodeGeneratorConfig::new("MyPackage".to_string())
        .with_external_definitions(external_definitions);

    let mut registry = Registry::new();
    registry.insert(
        QualifiedTypeName::root("MyStruct".to_string()),
        ContainerFormat::UnitStruct(Doc::new()),
    );

    let output = generate(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(
        output.contains("import AnotherTarget"),
        "Should import UpperCamelCase external definitions: {output}"
    );
    assert!(
        output.contains("import Serde"),
        "Should always import Serde when encoding is set: {output}"
    );
}

#[test]
fn test_container_functions_emitted_for_complex_types() {
    let config = CodeGeneratorConfig::new("MyPackage".to_string());

    let mut registry = Registry::new();
    let fields = vec![Named {
        name: "items".to_string(),
        doc: Doc::new(),
        value: Format::Seq(Box::new(Format::Str)),
    }];
    registry.insert(
        QualifiedTypeName::root("MyStruct".to_string()),
        ContainerFormat::Struct(fields, Doc::new()),
    );

    let output = generate(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(
        output.contains("func serializeArray<T, S: Serializer>"),
        "Should emit generic array serialization function: {output}"
    );
    assert!(
        output.contains("func deserializeArray<T, D: Deserializer>"),
        "Should emit generic array deserialization function: {output}"
    );
}

#[test]
fn test_no_container_functions_without_encoding() {
    let config = CodeGeneratorConfig::new("MyPackage".to_string());

    let mut registry = Registry::new();
    let fields = vec![Named {
        name: "items".to_string(),
        doc: Doc::new(),
        value: Format::Seq(Box::new(Format::Str)),
    }];
    registry.insert(
        QualifiedTypeName::root("MyStruct".to_string()),
        ContainerFormat::Struct(fields, Doc::new()),
    );

    let output = generate(&config, vec![], &registry);

    assert!(
        !output.contains("func serializeArray"),
        "No encoding means no container functions: {output}"
    );
    assert!(
        !output.contains("func deserializeArray"),
        "No encoding means no container functions: {output}"
    );
}

#[test]
fn test_map_with_hashable_k_v_implement_hashable_and_equatable() {
    let config = CodeGeneratorConfig::new("MyPackage".to_string());

    let mut registry = Registry::new();
    let fields = vec![Named {
        name: "items".to_string(),
        doc: Doc::new(),
        value: Format::Map {
            key: Box::new(Format::Str),
            value: Box::new(Format::Str),
        },
    }];
    registry.insert(
        QualifiedTypeName::root("MyStruct".to_string()),
        ContainerFormat::Struct(fields, Doc::new()),
    );

    let output = generate(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(
        output.contains("public struct MyStruct: Hashable, Equatable, Sendable {"),
        "Struct is not hashable and equatable:\n{output}"
    );
}

#[test]
fn test_struct_with_hashable_scalar_implements_hashable_and_equatable() {
    let config = CodeGeneratorConfig::new("MyPackage".to_string());

    let mut registry = Registry::new();
    let fields = vec![Named {
        name: "items".to_string(),
        doc: Doc::new(),
        value: Format::U8,
    }];
    registry.insert(
        QualifiedTypeName::root("MyStruct".to_string()),
        ContainerFormat::Struct(fields, Doc::new()),
    );

    let output = generate(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(
        output.contains("public struct MyStruct: Hashable, Equatable, Sendable {"),
        "Struct is not hashable and equatable:\n{output}"
    );
}

#[test]
fn test_struct_with_hashable_map_implements_hashable_and_equatable() {
    let config = CodeGeneratorConfig::new("MyPackage".to_string());

    let mut registry = Registry::new();
    let fields = vec![Named {
        name: "items".to_string(),
        doc: Doc::new(),
        value: Format::Map {
            key: Box::new(Format::Str),
            value: Box::new(Format::Str),
        },
    }];
    registry.insert(
        QualifiedTypeName::root("MyStruct".to_string()),
        ContainerFormat::Struct(fields, Doc::new()),
    );

    let output = generate(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(
        output.contains("public struct MyStruct: Hashable, Equatable, Sendable {"),
        "Struct is not hashable and equatable:\n{output}"
    );
}

#[test]
fn test_enum_with_hashable_variants_implements_hashable_and_equatable() {
    let config = CodeGeneratorConfig::new("MyPackage".to_string());

    let mut registry = Registry::new();
    let mut variants = BTreeMap::new();

    let str_variant = Named {
        name: "StrVariant".to_string(),
        doc: Doc::new(),
        value: VariantFormat::NewType(Box::new(Format::Str)),
    };

    variants.insert(0, str_variant);

    let map_variant = Named {
        name: "MapVariant".to_string(),
        doc: Doc::new(),
        value: VariantFormat::NewType(Box::new(Format::Map {
            key: Box::new(Format::Str),
            value: Box::new(Format::Str),
        })),
    };
    variants.insert(1, map_variant);

    registry.insert(
        QualifiedTypeName::root("MyEnum".to_string()),
        ContainerFormat::Enum(EnumFormat {
            variants,
            tagging: EnumTagging::External,
            doc: Doc::new(),
        }),
    );

    let output = generate(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(
        output.contains("indirect public enum MyEnum: Hashable, Equatable, Sendable {"),
        "MyEnum is not hashable:\n{output}"
    );
}

#[test]
fn test_with_enum_and_struct_variant_implements_hashable_and_equatable() {
    let config = CodeGeneratorConfig::new("MyPackage".to_string());

    let mut registry = Registry::new();

    let fields = vec![
        Named {
            name: "str_item".to_string(),
            doc: Doc::new(),
            value: Format::Str,
        },
        Named {
            name: "str_map".to_string(),
            doc: Doc::new(),
            value: Format::Map {
                key: Box::new(Format::Str),
                value: Box::new(Format::Str),
            },
        },
        Named {
            name: "str_option".to_string(),
            doc: Doc::new(),
            value: Format::Option(Box::new(Format::Str)),
        },
    ];

    registry.insert(
        QualifiedTypeName::root("MyStruct".to_string()),
        ContainerFormat::Struct(fields, Doc::new()),
    );

    let mut variants = BTreeMap::new();

    let str_variant = Named {
        name: "StrVariant".to_string(),
        doc: Doc::new(),
        value: VariantFormat::NewType(Box::new(Format::Str)),
    };

    variants.insert(0, str_variant);

    let struct_variant = Named {
        name: "StructVariant".to_string(),
        doc: Doc::new(),
        value: VariantFormat::NewType(Box::new(Format::TypeName(QualifiedTypeName {
            namespace: Namespace::Root,
            name: "MyStruct".to_string(),
        }))),
    };
    variants.insert(1, struct_variant);

    registry.insert(
        QualifiedTypeName::root("MyEnum".to_string()),
        ContainerFormat::Enum(EnumFormat {
            variants,
            tagging: EnumTagging::External,
            doc: Doc::new(),
        }),
    );

    let output = generate(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(
        output.contains("indirect public enum MyEnum: Hashable, Equatable, Sendable {"),
        "MyEnum is not hashable:\n{output}"
    );
}

#[test]
fn test_type_cycle_is_hashable_and_equatable() {
    let config = CodeGeneratorConfig::new("MyPackage".to_string());

    let mut registry = Registry::new();

    let fields = vec![Named {
        name: "str_item".to_string(),
        doc: Doc::new(),
        value: Format::Str,
    }];

    registry.insert(
        QualifiedTypeName::root("MyStruct".to_string()),
        ContainerFormat::Struct(fields, Doc::new()),
    );

    let mut variants = BTreeMap::new();

    let struct_variant = Named {
        name: "StructVariant".to_string(),
        doc: Doc::new(),
        value: VariantFormat::NewType(Box::new(Format::TypeName(QualifiedTypeName {
            namespace: Namespace::Root,
            name: "MyStruct".to_string(),
        }))),
    };

    let self_enum_variant = Named {
        name: "EnumVariant".to_string(),
        doc: Doc::new(),
        value: VariantFormat::NewType(Box::new(Format::TypeName(QualifiedTypeName {
            namespace: Namespace::Root,
            name: "MyEnum".to_string(),
        }))),
    };
    variants.insert(0, struct_variant);
    variants.insert(1, self_enum_variant);

    registry.insert(
        QualifiedTypeName::root("MyEnum".to_string()),
        ContainerFormat::Enum(EnumFormat {
            variants,
            tagging: EnumTagging::External,
            doc: Doc::new(),
        }),
    );

    let output = generate(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(
        output.contains("indirect public enum MyEnum: Hashable, Equatable, Sendable {"),
        "MyEnum is not hashable:\n{output}"
    );
}

#[test]
fn test_struct_declaration_easy_order() {
    let config = CodeGeneratorConfig::new("MyPackage".to_string());
    let fields = vec![
        Named {
            name: "items".to_string(),
            doc: Doc::new(),
            value: Format::Map {
                key: Box::new(Format::Str),
                value: Box::new(Format::Str),
            },
        },
        // MyStruct2, it will be added to the registry before MyStruct1
        Named {
            name: "struct_2".to_string(),
            doc: Doc::new(),
            value: Format::TypeName(QualifiedTypeName {
                namespace: Namespace::Root,
                name: "MyStruct2".to_string(),
            }),
        },
    ];
    let struct1 = ContainerFormat::Struct(fields.clone(), Doc::new());
    let struct2 = ContainerFormat::Struct(fields, Doc::new());

    let mut registry = Registry::new();

    registry.insert(QualifiedTypeName::root("MyStruct2".to_string()), struct2);
    registry.insert(QualifiedTypeName::root("MyStruct1".to_string()), struct1);

    let output = generate(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(
        output.contains("public struct MyStruct1: Hashable, Equatable, Sendable {"),
        "MyStruct1 is not hashable and equatable:\n{output}"
    );
    assert!(
        output.contains("public struct MyStruct2: Hashable, Equatable, Sendable {"),
        "MyStruct2 is not hashable and equatable:\n{output}"
    );
}

#[test]
fn test_struct_declaration_inv_order() {
    let config = CodeGeneratorConfig::new("MyPackage".to_string());
    let fields = vec![
        Named {
            name: "items".to_string(),
            doc: Doc::new(),
            value: Format::Map {
                key: Box::new(Format::Str),
                value: Box::new(Format::Str),
            },
        },
        // MyStruct2, will be added to the registry after MyStruct1
        Named {
            name: "struct_2".to_string(),
            doc: Doc::new(),
            value: Format::TypeName(QualifiedTypeName {
                namespace: Namespace::Root,
                name: "MyStruct2".to_string(),
            }),
        },
    ];
    let struct1 = ContainerFormat::Struct(fields.clone(), Doc::new());
    let struct2 = ContainerFormat::Struct(fields, Doc::new());

    let mut registry = Registry::new();

    registry.insert(QualifiedTypeName::root("MyStruct1".to_string()), struct1);
    registry.insert(QualifiedTypeName::root("MyStruct2".to_string()), struct2);

    let output = generate(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(
        output.contains("public struct MyStruct1: Hashable, Equatable, Sendable {"),
        "MyStruct1 is not hashable and equatable:\n{output}"
    );
    assert!(
        output.contains("public struct MyStruct2: Hashable, Equatable, Sendable {"),
        "MyStruct2 is not hashable and equatable:\n{output}"
    );
}

#[test]
#[allow(clippy::similar_names)]
fn test_mutual_recursion_equatable() {
    let config = CodeGeneratorConfig::new("MyPackage".to_string());

    let struct_a_fields = vec![
        Named {
            name: "value".to_string(),
            doc: Doc::new(),
            value: Format::U32,
        },
        Named {
            name: "other".to_string(),
            doc: Doc::new(),
            value: Format::TypeName(QualifiedTypeName {
                namespace: Namespace::Root,
                name: "StructB".to_string(),
            }),
        },
    ];

    let struct_b_fields = vec![
        Named {
            name: "value".to_string(),
            doc: Doc::new(),
            value: Format::U32,
        },
        Named {
            name: "other".to_string(),
            doc: Doc::new(),
            value: Format::TypeName(QualifiedTypeName {
                namespace: Namespace::Root,
                name: "StructA".to_string(),
            }),
        },
    ];

    let struct_a = ContainerFormat::Struct(struct_a_fields, Doc::new());
    let struct_b = ContainerFormat::Struct(struct_b_fields, Doc::new());

    let mut registry = Registry::new();
    registry.insert(QualifiedTypeName::root("StructA".to_string()), struct_a);
    registry.insert(QualifiedTypeName::root("StructB".to_string()), struct_b);

    let output = generate(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(
        output.contains("public struct StructA: Hashable, Equatable, Sendable {"),
        "StructA should be hashable and equatable:\n{output}"
    );
    assert!(
        output.contains("public struct StructB: Hashable, Equatable, Sendable {"),
        "StructB should be hashable and equatable:\n{output}"
    );
}

#[test]
fn test_named_namespace_map_key_value_are_hashable() {
    let config = CodeGeneratorConfig::new("other".to_string());

    let child = ContainerFormat::Struct(
        vec![Named {
            name: "value".to_string(),
            doc: Doc::new(),
            value: Format::Map {
                key: Box::new(Format::TypeName(QualifiedTypeName::namespaced(
                    "other".to_string(),
                    "Key".to_string(),
                ))),
                value: Box::new(Format::TypeName(QualifiedTypeName::namespaced(
                    "other".to_string(),
                    "Value".to_string(),
                ))),
            },
        }],
        Doc::new(),
    );
    let key = ContainerFormat::NewTypeStruct(Box::new(Format::Str), Doc::new());
    let value = ContainerFormat::NewTypeStruct(Box::new(Format::I32), Doc::new());

    let mut registry = Registry::new();
    registry.insert(
        QualifiedTypeName::namespaced("other".to_string(), "Child".to_string()),
        child,
    );
    registry.insert(
        QualifiedTypeName::namespaced("other".to_string(), "Key".to_string()),
        key,
    );
    registry.insert(
        QualifiedTypeName::namespaced("other".to_string(), "Value".to_string()),
        value,
    );

    let output = generate(&config, vec![], &registry);

    assert!(
        output.contains("public var value: [Key: Value]"),
        "same-module map key/value should render with bare names and not be rejected as non-Hashable:\n{output}"
    );
}

#[test]
fn test_named_namespace_struct_implements_hashable_and_equatable() {
    let config = CodeGeneratorConfig::new("other".to_string());

    let parent = ContainerFormat::Struct(
        vec![Named {
            name: "child".to_string(),
            doc: Doc::new(),
            value: Format::TypeName(QualifiedTypeName::namespaced(
                "other".to_string(),
                "Child".to_string(),
            )),
        }],
        Doc::new(),
    );
    let child = ContainerFormat::NewTypeStruct(Box::new(Format::Str), Doc::new());

    let mut registry = Registry::new();
    registry.insert(
        QualifiedTypeName::namespaced("other".to_string(), "Parent".to_string()),
        parent,
    );
    registry.insert(
        QualifiedTypeName::namespaced("other".to_string(), "Child".to_string()),
        child,
    );

    let output = generate(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(
        output.contains("public struct Parent: Hashable, Equatable, Sendable {"),
        "Parent referencing a same-module Hashable type should be Hashable, Equatable:\n{output}"
    );
    assert!(
        output.contains("public struct Child: Hashable, Equatable, Sendable {"),
        "Child in a named namespace should be Hashable, Equatable:\n{output}"
    );
}

/// Builds the post-split `other` registry: `Child { value: [Key: Value] }`
/// with `Key(String)` and `Value(i32)`, all in namespace `other`.
fn other_namespace_map_registry() -> Registry {
    let child = ContainerFormat::Struct(
        vec![Named {
            name: "value".to_string(),
            doc: Doc::new(),
            value: Format::Map {
                key: Box::new(Format::TypeName(QualifiedTypeName::namespaced(
                    "other".to_string(),
                    "Key".to_string(),
                ))),
                value: Box::new(Format::TypeName(QualifiedTypeName::namespaced(
                    "other".to_string(),
                    "Value".to_string(),
                ))),
            },
        }],
        Doc::new(),
    );
    let key = ContainerFormat::NewTypeStruct(Box::new(Format::Str), Doc::new());
    let value = ContainerFormat::NewTypeStruct(Box::new(Format::I32), Doc::new());

    let mut registry = Registry::new();
    registry.insert(
        QualifiedTypeName::namespaced("other".to_string(), "Child".to_string()),
        child,
    );
    registry.insert(
        QualifiedTypeName::namespaced("other".to_string(), "Key".to_string()),
        key,
    );
    registry.insert(
        QualifiedTypeName::namespaced("other".to_string(), "Value".to_string()),
        value,
    );
    registry
}

#[test]
fn test_compute_hashable_types_covers_named_namespace() {
    let registry = other_namespace_map_registry();

    let hashable = Conformance::of(&registry, &ExternalPackages::new()).hashable;

    for name in ["Child", "Key", "Value"] {
        assert!(
            hashable.contains(&QualifiedTypeName::namespaced(
                "other".to_string(),
                name.to_string()
            )),
            "other::{name} should be computed as hashable, got {hashable:?}"
        );
    }
}

#[test]
fn test_compute_hashable_types_is_collision_safe() {
    let root_child = ContainerFormat::Struct(
        vec![Named {
            name: "x".to_string(),
            doc: Doc::new(),
            value: Format::U32,
        }],
        Doc::new(),
    );
    // A multi-element native tuple is not Hashable in Swift.
    let other_child = ContainerFormat::Struct(
        vec![Named {
            name: "pair".to_string(),
            doc: Doc::new(),
            value: Format::Tuple(vec![Format::U32, Format::U32]),
        }],
        Doc::new(),
    );

    let mut registry = Registry::new();
    registry.insert(QualifiedTypeName::root("Child".to_string()), root_child);
    registry.insert(
        QualifiedTypeName::namespaced("other".to_string(), "Child".to_string()),
        other_child,
    );

    let hashable = Conformance::of(&registry, &ExternalPackages::new()).hashable;

    assert!(
        hashable.contains(&QualifiedTypeName::root("Child".to_string())),
        "root Child (scalar field) should be hashable: {hashable:?}"
    );
    assert!(
        !hashable.contains(&QualifiedTypeName::namespaced(
            "other".to_string(),
            "Child".to_string()
        )),
        "other::Child (tuple field) should not be hashable; same bare name must not leak: {hashable:?}"
    );
}

#[test]
fn test_compute_hashable_types_assumes_external_hashable() {
    let parent = ContainerFormat::Struct(
        vec![Named {
            name: "m".to_string(),
            doc: Doc::new(),
            value: Format::Map {
                key: Box::new(Format::TypeName(QualifiedTypeName::namespaced(
                    "external".to_string(),
                    "Key".to_string(),
                ))),
                value: Box::new(Format::Str),
            },
        }],
        Doc::new(),
    );

    let mut registry = Registry::new();
    registry.insert(QualifiedTypeName::root("Parent".to_string()), parent);

    let hashable = Conformance::of(&registry, &ExternalPackages::new()).hashable;

    assert!(
        hashable.contains(&QualifiedTypeName::root("Parent".to_string())),
        "Parent keyed by an absent external type should be hashable: {hashable:?}"
    );
}

#[test]
fn test_non_hashable_local_named_map_key_is_rejected() {
    let config = CodeGeneratorConfig::new("other".to_string());

    let child = ContainerFormat::Struct(
        vec![Named {
            name: "m".to_string(),
            doc: Doc::new(),
            value: Format::Map {
                key: Box::new(Format::TypeName(QualifiedTypeName::namespaced(
                    "other".to_string(),
                    "Bad".to_string(),
                ))),
                value: Box::new(Format::Str),
            },
        }],
        Doc::new(),
    );
    let bad = ContainerFormat::Struct(
        vec![Named {
            name: "pair".to_string(),
            doc: Doc::new(),
            value: Format::Tuple(vec![Format::U32, Format::U32]),
        }],
        Doc::new(),
    );

    let mut registry = Registry::new();
    registry.insert(
        QualifiedTypeName::namespaced("other".to_string(), "Child".to_string()),
        child,
    );
    registry.insert(
        QualifiedTypeName::namespaced("other".to_string(), "Bad".to_string()),
        bad,
    );

    let generator = SwiftCodeGenerator::new(&config);
    let mut output = Vec::new();
    let error = generator.output(&mut output, &registry).unwrap_err();

    assert!(matches!(error, GenerationError::Invalid(_)), "{error:?}");
    assert_eq!(
        error.to_string(),
        "Swift: type `Child` in namespace \"other\" holds a map whose key type is not \
         Hashable; native tuples, `()`, and types that contain them are not Hashable"
    );
    assert!(output.is_empty(), "nothing is written");
}

/// A dictionary is `Hashable` when its keys and values are, so it can be a
/// map key or a set element (#238).
#[test]
fn map_of_hashables_is_a_valid_map_key() {
    let config = CodeGeneratorConfig::new("Example".to_string());
    let map = Format::Map {
        key: Box::new(Format::U32),
        value: Box::new(Format::U32),
    };
    let registry = Registry::from([(
        QualifiedTypeName::root("Nested".to_string()),
        ContainerFormat::Struct(
            vec![
                Named {
                    name: "by_map".to_string(),
                    doc: Doc::new(),
                    value: Format::Map {
                        key: Box::new(map.clone()),
                        value: Box::new(Format::U32),
                    },
                },
                Named {
                    name: "maps".to_string(),
                    doc: Doc::new(),
                    value: Format::Set(Box::new(map)),
                },
            ],
            Doc::new(),
        ),
    )]);

    let output = generate(&config, vec![], &registry);
    assert!(
        output.contains("public var byMap: [[UInt32: UInt32]: UInt32]\n"),
        "{output}"
    );
    assert!(
        output.contains("public var maps: Set<[UInt32: UInt32]>\n"),
        "{output}"
    );
}

#[test]
fn test_self_referential_named_type_is_hashable() {
    let node = ContainerFormat::Struct(
        vec![Named {
            name: "next".to_string(),
            doc: Doc::new(),
            value: Format::Option(Box::new(Format::TypeName(QualifiedTypeName::namespaced(
                "other".to_string(),
                "Node".to_string(),
            )))),
        }],
        Doc::new(),
    );

    let mut registry = Registry::new();
    registry.insert(
        QualifiedTypeName::namespaced("other".to_string(), "Node".to_string()),
        node,
    );

    let hashable = Conformance::of(&registry, &ExternalPackages::new()).hashable;

    assert!(
        hashable.contains(&QualifiedTypeName::namespaced(
            "other".to_string(),
            "Node".to_string()
        )),
        "a self-referential Named type should be hashable via cycle optimism: {hashable:?}"
    );
}

#[test]
fn test_named_namespace_map_struct_implements_hashable_with_plugin() {
    let config = CodeGeneratorConfig::new("other".to_string());
    let registry = other_namespace_map_registry();

    let output = generate(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(
        output.contains("public struct Child: Hashable, Equatable, Sendable {"),
        "Child with a [Key: Value] map of same-module Hashable types should be Hashable, Equatable:\n{output}"
    );
    assert!(
        output.contains("public struct Key: Hashable, Equatable, Sendable {"),
        "Key should be Hashable, Equatable:\n{output}"
    );
    assert!(
        output.contains("public struct Value: Hashable, Equatable, Sendable {"),
        "Value should be Hashable, Equatable:\n{output}"
    );
}

/// The conformances do not depend on a plugin (#237).
#[test]
fn test_named_namespace_map_struct_has_conformance_without_plugin() {
    let config = CodeGeneratorConfig::new("other".to_string());
    let registry = other_namespace_map_registry();

    let output = generate(&config, vec![], &registry);

    for name in ["Child", "Key", "Value"] {
        let declaration = format!("public struct {name}: Hashable, Equatable, Sendable {{");
        assert!(output.contains(&declaration), "{declaration}\n{output}");
    }
}

// ---------------------------------------------------------------------------
// Reserved-name pre-pass
// ---------------------------------------------------------------------------

#[test]
fn type_named_serializer_is_rejected() {
    #[derive(facet::Facet)]
    #[facet(rename = "Serializer")]
    struct Renamed {
        name: String,
    }

    let registry = crate::reflect!(Renamed).unwrap();
    let cfg = CodeGeneratorConfig::new("Testing".to_string());
    let err = SwiftCodeGenerator::new(&cfg)
        .output(&mut Vec::new(), &registry)
        .unwrap_err();

    assert!(matches!(err, GenerationError::Invalid(_)), "{err:?}");
    assert_eq!(
        err.to_string(),
        "Swift: type `Serializer` collides with the runtime protocol `Serde.Serializer` used by the generated code; rename it with #[facet(rename = \"...\")]"
    );
}

/// The runtime doesn't have a type named `Indirect`, so a user type can have
/// that name.
#[test]
fn type_named_indirect_is_accepted() {
    #[derive(facet::Facet)]
    struct Indirect {
        name: String,
    }

    let registry = crate::reflect!(Indirect).unwrap();
    let cfg = CodeGeneratorConfig::new("Testing".to_string());
    let output = generate(&cfg, vec![Arc::new(BincodePlugin)], &registry);
    assert!(output.contains("public struct Indirect: "), "{output}");
}

/// A type of the module shadows a standard-library type with the same name, so
/// the 128-bit integers are qualified, as each other builtin is.
#[test]
fn types_named_like_128_bit_integers_are_accepted() {
    #[derive(facet::Facet)]
    struct Int128 {
        value: i128,
    }

    #[derive(facet::Facet)]
    struct UInt128 {
        value: Option<u128>,
    }

    let registry = crate::reflect!(Int128, UInt128).unwrap();
    let cfg = CodeGeneratorConfig::new("Testing".to_string());
    let plugins: [Vec<Arc<dyn EmitterPlugin<Swift>>>; 3] = [
        vec![],
        vec![Arc::new(BincodePlugin)],
        vec![Arc::new(JsonPlugin)],
    ];
    for plugins in plugins {
        let output = generate(&cfg, plugins, &registry);
        for line in [
            "public struct Int128: ",
            "public var value: Swift.Int128\n",
            "public init(value: Swift.Int128) {",
            "public struct UInt128: ",
            "public var value: Swift.UInt128?\n",
            "public init(value: Swift.UInt128?) {",
        ] {
            assert!(output.contains(line), "{line}\n{output}");
        }
    }
}

/// The runtime does not have 128-bit integers of its own, with which the names
/// of the standard library would be ambiguous.
#[test]
fn runtime_does_not_declare_128_bit_integers() {
    for plugin in [&BincodePlugin as &dyn EmitterPlugin<Swift>, &JsonPlugin] {
        let types = naming::runtime_types(&plugin.runtime_files());
        for name in ["Int128", "UInt128"] {
            assert!(!types.contains(name), "{types:?}");
        }
    }
}

/// The standard library has 128-bit integers only from macOS 15 and iOS 18, so
/// each function of the runtime that uses them is marked with `@available`.
/// Without that, a package with no 128-bit field does not build for an older
/// system. CI builds Swift only on Linux, which has no deployment targets, so a
/// build there cannot find a mark that is missing.
#[test]
fn runtime_functions_with_128_bit_integers_are_marked_as_available() {
    const AVAILABLE: &str =
        "@available(macOS 15.0, iOS 18.0, watchOS 11.0, tvOS 18.0, visionOS 2.0, *)";

    let marked_functions = |plugin: &dyn EmitterPlugin<Swift>| {
        let mut count = 0;
        for file in plugin.runtime_files() {
            let source = String::from_utf8(file.contents).unwrap();
            let lines: Vec<&str> = source.lines().map(str::trim).collect();
            for (index, line) in lines.iter().enumerate() {
                if line.starts_with("//") || !line.contains("Int128") {
                    continue;
                }
                let function = (0..=index)
                    .rev()
                    .find(|&i| lines[i].contains("func "))
                    .unwrap_or_else(|| panic!("{}: not in a function: {line}", file.relative_path));
                assert!(
                    function > 0 && lines[function - 1] == AVAILABLE,
                    "{}: no `@available` before `{}`",
                    file.relative_path,
                    lines[function]
                );
                if function == index {
                    count += 1;
                }
            }
        }
        count
    };

    // Two functions in each of the two protocols and the two binary
    // implementations.
    assert_eq!(marked_functions(&BincodePlugin), 8);
    // Two functions in each of the two containers behind `jsonUntagged`.
    assert_eq!(marked_functions(&JsonPlugin), 4);
}

#[test]
fn field_named_serializer_is_rejected() {
    #[derive(facet::Facet)]
    struct Foo {
        serializer: String,
    }

    let registry = crate::reflect!(Foo).unwrap();
    let cfg = CodeGeneratorConfig::new("Testing".to_string());
    let err = SwiftCodeGenerator::new(&cfg)
        .output(&mut Vec::new(), &registry)
        .unwrap_err();

    assert!(matches!(err, GenerationError::Invalid(_)), "{err:?}");
    assert_eq!(
        err.to_string(),
        "Swift: field `serializer` of `Foo` would become `serializer`, which shadows the `serializer` parameter in the generated serialize method; rename it with #[facet(rename = \"...\")]"
    );
}

// ---------------------------------------------------------------------------
// References to ROOT types
// ---------------------------------------------------------------------------

/// A `kv` struct holding the ROOT `Shared` and `Presence`, and the `kv`
/// `Presence` that shares the ROOT enum's name.
fn kv_registry() -> Registry {
    let field = |name: &str, qtn: QualifiedTypeName| Named {
        name: name.to_string(),
        doc: Doc::new(),
        value: Format::TypeName(qtn),
    };
    let kv = |name: &str| QualifiedTypeName::namespaced("kv".to_string(), name.to_string());

    let mut registry = Registry::new();
    registry.insert(
        kv("Entry"),
        ContainerFormat::Struct(
            vec![
                field("shared", QualifiedTypeName::root("Shared".to_string())),
                field("status", QualifiedTypeName::root("Presence".to_string())),
                field("local", kv("Presence")),
            ],
            Doc::new(),
        ),
    );
    registry.insert(
        kv("Presence"),
        ContainerFormat::Struct(
            vec![Named {
                name: "since".to_string(),
                doc: Doc::new(),
                value: Format::U64,
            }],
            Doc::new(),
        ),
    );
    registry
}

/// The `kv` module as the installer configures it for package `Example`.
fn kv_config() -> CodeGeneratorConfig {
    CodeGeneratorConfig::new("kv".to_string()).with_root_package("Example")
}

#[test]
fn root_reference_from_a_namespaced_module_is_qualified_with_the_root_package() {
    let shared = QualifiedTypeName::root("Shared".to_string());
    assert_eq!(
        SwiftCodeGenerator::requalify(&kv_config(), &shared),
        QualifiedTypeName::namespaced("Example".to_string(), "Shared".to_string()),
    );

    // The module's own types and those of other namespaces are unchanged.
    for name in [
        QualifiedTypeName::namespaced("kv".to_string(), "Entry".to_string()),
        QualifiedTypeName::namespaced("kit".to_string(), "Row".to_string()),
    ] {
        assert_eq!(SwiftCodeGenerator::requalify(&kv_config(), &name), name);
    }
}

#[test]
fn root_reference_is_unchanged_in_the_root_module_or_without_a_parent() {
    let shared = QualifiedTypeName::root("Shared".to_string());
    for config in [
        CodeGeneratorConfig::new("Example".to_string()),
        CodeGeneratorConfig::new("kv".to_string()),
    ] {
        assert_eq!(SwiftCodeGenerator::requalify(&config, &shared), shared);
    }
}

#[test]
fn namespaced_module_imports_the_root_package_and_qualifies_its_types() {
    let output = generate(&kv_config(), vec![Arc::new(BincodePlugin)], &kv_registry());

    assert!(output.contains("import Example\n"), "{output}");
    assert!(
        output.contains("public var shared: Example.Shared\n"),
        "{output}"
    );
    assert!(
        output.contains("let shared = try Example.Shared.deserialize(deserializer: deserializer)"),
        "{output}"
    );
    // The ROOT enum is qualified, and the module's own type of the same name
    // is not.
    assert!(
        output.contains("public var status: Example.Presence\n"),
        "{output}"
    );
    assert!(output.contains("public var local: Presence\n"), "{output}");
}

#[test]
fn namespaced_module_without_a_parent_is_unchanged() {
    let config = CodeGeneratorConfig::new("kv".to_string());
    let output = generate(&config, vec![Arc::new(BincodePlugin)], &kv_registry());

    assert!(!output.contains("Example"), "{output}");
    assert!(output.contains("public var shared: Shared\n"), "{output}");
}

#[test]
fn root_type_imported_into_a_namespaced_module_shadows_a_builtin() {
    let mut registry = kv_registry();
    registry.insert(
        QualifiedTypeName::namespaced("kv".to_string(), "Tags".to_string()),
        ContainerFormat::Struct(
            vec![Named {
                name: "ids".to_string(),
                doc: Doc::new(),
                value: Format::Set(Box::new(Format::U32)),
            }],
            Doc::new(),
        ),
    );

    // A ROOT struct `Set`, in scope in `kv` once it imports `Example`.
    let mut config = kv_config();
    config.index_types(&Registry::from([(
        QualifiedTypeName::root("Set".to_string()),
        ContainerFormat::UnitStruct(Doc::new()),
    )]));

    let output = generate(&config, vec![], &registry);
    assert!(
        output.contains("public var ids: Swift.Set<UInt32>\n"),
        "{output}"
    );

    // Without a ROOT reference, `kv` does not import `Example`, so `Set` is
    // the builtin.
    registry.retain(|name, _| name.name == "Tags");
    let output = generate(&config, vec![], &registry);
    assert!(output.contains("public var ids: Set<UInt32>\n"), "{output}");
}

/// A variant or field renamed to a name that starts with a digit would be
/// written as an identifier that does not compile, so it is rejected; a
/// hyphen or a space is dropped by the casing (#233).
#[test]
fn rename_starting_with_a_digit_is_rejected() {
    #[derive(facet::Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Status {
        #[facet(rename = "on-hold")]
        OnHold,
        #[facet(rename = "2fa")]
        TwoFactor,
    }

    #[derive(facet::Facet)]
    #[allow(dead_code)]
    struct Probe {
        #[facet(rename = "with space")]
        with_space: bool,
        #[facet(rename = "2nd")]
        second: u8,
    }

    let cfg = CodeGeneratorConfig::new("Testing".to_string());
    for (registry, message) in [
        (
            crate::reflect!(Status).unwrap(),
            "Swift: variant `2fa` of `Status` would become `2fa`, which is not a valid identifier \
             because it starts with a digit; rename it with #[facet(rename = \"...\")] to a name \
             that starts with a letter",
        ),
        (
            crate::reflect!(Probe).unwrap(),
            "Swift: field `2nd` of `Probe` would become `2nd`, which is not a valid identifier \
             because it starts with a digit; rename it with #[facet(rename = \"...\")] to a name \
             that starts with a letter",
        ),
    ] {
        let err = SwiftCodeGenerator::new(&cfg)
            .output(&mut Vec::new(), &registry)
            .unwrap_err();
        assert!(matches!(err, GenerationError::Invalid(_)), "{err:?}");
        assert_eq!(err.to_string(), message);
    }
}

// ---------------------------------------------------------------------------
// Plugin `module_items` hook
// ---------------------------------------------------------------------------

/// A plugin that adds an item to each type and an item to the module, to make
/// sure that the item of the module comes one time, after every type and its
/// item.
#[derive(Debug)]
struct ItemProbe;

impl crate::generation::plugin::EmitterPlugin<Swift> for ItemProbe {
    fn type_items(
        &self,
        ctx: &crate::generation::plugin::EmitContext,
    ) -> std::result::Result<Vec<crate::generation::plugin::Item>, crate::generation::GenerationError>
    {
        Ok(vec![crate::generation::plugin::Item::extension(
            ctx.name(),
            crate::generation::code::Code::raw(format!("// type item: {}", ctx.name())),
        )])
    }

    fn module_items(
        &self,
        module: &crate::generation::plugin::ModuleView,
    ) -> std::result::Result<Vec<crate::generation::plugin::Item>, crate::generation::GenerationError>
    {
        let code = format!("// item: {}", module.config().module_name());
        Ok(vec![crate::generation::plugin::Item::class(
            "item",
            crate::generation::code::Code::raw(code),
        )])
    }
}

/// A plugin that overrides nothing.
#[derive(Debug)]
struct NoItems;

impl crate::generation::plugin::EmitterPlugin<Swift> for NoItems {}

fn two_struct_registry() -> Registry {
    let mut registry = Registry::new();
    for name in ["First", "Second"] {
        registry.insert(
            QualifiedTypeName::root(name.to_string()),
            ContainerFormat::Struct(
                vec![Named {
                    name: "id".to_string(),
                    doc: Doc::new(),
                    value: Format::U32,
                }],
                Doc::new(),
            ),
        );
    }
    registry
}

#[test]
fn a_module_item_comes_once_after_every_type_and_its_items() {
    let config = CodeGeneratorConfig::new("MyPackage".to_string());
    let registry = two_struct_registry();
    let output = generate(&config, vec![Arc::new(ItemProbe)], &registry);

    assert_eq!(output.matches("// item: MyPackage").count(), 1, "{output}");
    let item = output.find("// item: ").unwrap();
    let last_type_item = output.find("// type item: Second").unwrap();
    assert!(
        output.find("// type item: First").unwrap() < last_type_item,
        "{output}"
    );
    assert!(last_type_item < item, "{output}");
    assert!(output[..item].ends_with("\n\n"), "{output}");
    assert!(
        output.trim_end().ends_with("// item: MyPackage"),
        "{output}"
    );
}

#[test]
fn a_plugin_without_items_changes_nothing() {
    let config = CodeGeneratorConfig::new("MyPackage".to_string());
    let registry = two_struct_registry();
    assert_eq!(
        generate(&config, vec![Arc::new(NoItems)], &registry),
        generate(&config, vec![], &registry),
    );
}

/// The ROOT `Shared`, which holds a native tuple and so is not `Hashable`,
/// the `geo` `Point`, which holds a `Shared`, and the `geo` `Holder`, which
/// holds a `Point`.
fn non_hashable_root_registry() -> Registry {
    let field = |name: &str, value: Format| Named {
        name: name.to_string(),
        doc: Doc::new(),
        value,
    };
    let geo = |name: &str| QualifiedTypeName::namespaced("geo".to_string(), name.to_string());

    let mut registry = Registry::new();
    registry.insert(
        QualifiedTypeName::root("Shared".to_string()),
        ContainerFormat::Struct(
            vec![field("t", Format::Tuple(vec![Format::U32, Format::U32]))],
            Doc::new(),
        ),
    );
    registry.insert(
        geo("Point"),
        ContainerFormat::Struct(
            vec![field(
                "s",
                Format::TypeName(QualifiedTypeName::root("Shared".to_string())),
            )],
            Doc::new(),
        ),
    );
    registry.insert(
        geo("Holder"),
        ContainerFormat::Struct(vec![field("p", Format::TypeName(geo("Point")))], Doc::new()),
    );
    registry
}

/// A type is not `Hashable` when it holds a type that holds a ROOT type that
/// is not `Hashable`, also in a namespaced module whose config has a parent
/// (#293).
#[test]
fn holder_of_a_type_holding_a_non_hashable_root_type_is_not_hashable() {
    let config = CodeGeneratorConfig::new("geo".to_string()).with_root_package("Example");

    let output = generate(
        &config,
        vec![Arc::new(BincodePlugin)],
        &non_hashable_root_registry(),
    );

    assert!(
        output.contains("public var s: Example.Shared\n"),
        "{output}"
    );
    assert!(
        output.contains("public struct Point: Equatable, Sendable {"),
        "{output}"
    );
    assert!(
        output.contains("public struct Holder: Equatable, Sendable {"),
        "{output}"
    );
}
