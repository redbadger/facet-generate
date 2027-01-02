//! Unit tests for [`CSharpCodeGenerator`] — namespace resolution and preamble
//! generation.
//!
//! Tests build small registries by hand to exercise the qualified-name
//! rewriting rules without depending on snapshot output.
//!
//! # Coverage
//!
//! - Same-namespace stripping (`Users` inside the `Users` module,
//!   `Company.Models.Users` → bare name)
//! - External namespace rooting under module (`Payments` → `Company.Models.Payments`)
//! - Root-to-dotted promotion (`Root` inside `Company.Models` → `Named("Company.Models")`)
//! - References from a namespaced module rooted at the root package, not the
//!   module (`Root` and `kit` inside `Company.Models.feature` →
//!   `Company.Models.Shared`, `Company.Models.Kit.Row`)
//! - Preamble (`using` directives + `namespace` declaration)
//! - Plugin-specific imports (JSON adds `System.Text.Json.Serialization`,
//!   Bincode adds `Facet.Runtime.Bincode`)

use std::{collections::BTreeMap, sync::Arc};

use super::*;
use crate::{
    generation::{
        CodeGeneratorConfig, bincode::BincodePlugin, csharp::emitter::CSharp, json::JsonPlugin,
        plugin::EmitterPlugin,
    },
    reflection::format::{
        ContainerFormat, Doc, EnumFormat, Format, Named, Namespace, QualifiedTypeName,
    },
};

/// Rewrites every type reference in `registry` as the `plan` of `generator`
/// does.
fn requalify_registry(
    generator: &CSharpCodeGenerator,
    config: &CodeGeneratorConfig,
    registry: &Registry,
) -> Registry {
    plugin::requalify_registry(registry, |name| {
        generator.csharp_config.requalify(config, name)
    })
}

fn registry_with_struct_field(field_type: Format) -> Registry {
    let mut registry = Registry::new();
    let fields = vec![Named {
        name: "value".to_string(),
        doc: Doc::new(),
        value: field_type,
    }];
    registry.insert(
        QualifiedTypeName::root("Holder".to_string()),
        ContainerFormat::Struct(fields, Doc::new()),
    );
    registry
}

fn first_field_type(registry: &Registry) -> &Format {
    let (_, container) = registry.iter().next().unwrap();
    let ContainerFormat::Struct(fields, _) = container else {
        panic!("expected struct container");
    };
    &fields[0].value
}

fn render_output(
    config: &CodeGeneratorConfig,
    plugins: Vec<Arc<dyn EmitterPlugin<CSharp>>>,
    registry: &Registry,
) -> String {
    let generator = CSharpCodeGenerator::new(config).with_plugins(plugins);
    let mut output = Vec::new();
    generator.output(&mut output, registry).unwrap();
    String::from_utf8(output).unwrap()
}

#[test]
fn requalify_registry_strips_same_namespace() {
    // The module of namespace `Users`, as `module::split` and the installer
    // make it: its namespace, not the last segment of its name, says which
    // references are its own.
    let config = CodeGeneratorConfig::new("Users".to_string())
        .with_parent("Company.Models")
        .with_namespace(Namespace::Named("Users".to_string()));
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "Users".to_string(),
        "UserSummary".to_string(),
    )));

    let updated = requalify_registry(&CSharpCodeGenerator::new(&config), &config, &registry);

    let Format::TypeName(type_name) = first_field_type(&updated) else {
        panic!("expected type name");
    };
    assert_eq!(type_name.namespace, Namespace::Root);
    assert_eq!(type_name.name, "UserSummary");
}

#[test]
fn requalify_registry_roots_external_namespace_under_module() {
    let config = CodeGeneratorConfig::new("Company.Models".to_string());
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "Payments".to_string(),
        "Invoice".to_string(),
    )));

    let updated = requalify_registry(&CSharpCodeGenerator::new(&config), &config, &registry);

    let Format::TypeName(type_name) = first_field_type(&updated) else {
        panic!("expected type name");
    };
    assert_eq!(
        type_name.namespace,
        Namespace::Named("Company.Models.Payments".to_string())
    );
    assert_eq!(type_name.name, "Invoice");
}

#[test]
fn requalify_registry_roots_root_namespace_for_dotted_module() {
    let config = CodeGeneratorConfig::new("Company.Models".to_string());
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::root(
        "User".to_string(),
    )));

    let updated = requalify_registry(&CSharpCodeGenerator::new(&config), &config, &registry);

    let Format::TypeName(type_name) = first_field_type(&updated) else {
        panic!("expected type name");
    };
    assert_eq!(
        type_name.namespace,
        Namespace::Named("Company.Models".to_string())
    );
    assert_eq!(type_name.name, "User");
}

/// A module named `namespace` (or the root module, for `None`) the way the
/// installer configures it under `root_package`.
fn module_config(root_package: &str, namespace: Option<&str>) -> CodeGeneratorConfig {
    CodeGeneratorConfig::new(namespace.unwrap_or(root_package).to_string())
        .with_parent(root_package)
}

fn requalified(config: &CodeGeneratorConfig, name: &QualifiedTypeName) -> QualifiedTypeName {
    CSharpCodeGenerator::requalify(config, name)
}

#[test]
fn requalify_roots_a_root_reference_at_the_root_package() {
    let shared = QualifiedTypeName::root("Shared".to_string());

    // From the root module: qualified when the package is dotted, bare when
    // it is not (the bare name is declared right there).
    assert_eq!(
        requalified(&module_config("Company.Models", None), &shared),
        QualifiedTypeName::namespaced("Company.Models".to_string(), "Shared".to_string())
    );
    assert_eq!(
        requalified(&module_config("Example", None), &shared),
        shared
    );

    // From a namespaced module: always the root package, never the module's
    // own namespace (`Company.Models.kv`), dotted or not.
    assert_eq!(
        requalified(&module_config("Company.Models", Some("kv")), &shared),
        QualifiedTypeName::namespaced("Company.Models".to_string(), "Shared".to_string())
    );
    assert_eq!(
        requalified(&module_config("Example", Some("kv")), &shared),
        QualifiedTypeName::namespaced("Example".to_string(), "Shared".to_string())
    );
}

#[test]
fn requalify_roots_a_sibling_namespace_at_the_root_package() {
    let row = QualifiedTypeName::namespaced("kit".to_string(), "Row".to_string());

    for root_package in ["Company.Models", "Example"] {
        let expected =
            QualifiedTypeName::namespaced(format!("{root_package}.kit"), "Row".to_string());

        // From the root module, and from another namespace, which must not
        // nest `kit` inside itself (`Company.Models.feature.kit`).
        assert_eq!(
            requalified(&module_config(root_package, None), &row),
            expected
        );
        assert_eq!(
            requalified(&module_config(root_package, Some("feature")), &row),
            expected
        );
    }
}

#[test]
fn requalify_leaves_a_same_namespace_reference_bare() {
    let row = QualifiedTypeName::namespaced("kit".to_string(), "Row".to_string());

    for root_package in ["Company.Models", "Example"] {
        assert_eq!(
            requalified(&module_config(root_package, Some("kit")), &row),
            QualifiedTypeName::root("Row".to_string())
        );
    }
}

#[test]
fn external_namespace_mapping_preserves_casing_and_escapes_keywords() {
    let point = QualifiedTypeName::namespaced("geometry".to_string(), "Point".to_string());
    for namespace in [None, Some("views")] {
        let config = module_config("Example.App", namespace);
        let csharp_config =
            CSharpConfig::default().external_namespace("geometry", "Vendor.API.event");
        let expected = QualifiedTypeName::namespaced(
            "global::Vendor.API.@event".to_string(),
            "Point".to_string(),
        );
        assert_eq!(csharp_config.requalify(&config, &point), expected);

        let registry = registry_with_struct_field(Format::TypeName(point.clone()));
        let mut output = Vec::new();
        CSharpCodeGenerator::new(&config)
            .with_csharp_config(csharp_config)
            .with_plugins(vec![Arc::new(BincodePlugin), Arc::new(JsonPlugin)])
            .output(&mut output, &registry)
            .unwrap();
        let output = String::from_utf8(output).unwrap();
        assert!(
            output.contains("global::Vendor.API.@event.Point"),
            "{output}"
        );
        assert!(!output.contains("Example.App.Geometry"), "{output}");
        assert!(
            output.contains("global::Vendor.API.@event.Point.Deserialize(deserializer)"),
            "{output}"
        );
        assert!(
            output.contains("JsonConverters.Of<global::Vendor.API.@event.Point>()"),
            "{output}"
        );
    }
}

/// The generator checks each mapping itself, so a caller that does not use
/// the installer gets the same errors, before any output.
#[rstest::rstest]
#[case::whitespace("Foo Bar", "requires plain CLR identifiers")]
#[case::empty_segment("Foo..Bar", "requires a nonempty dotted CLR namespace")]
#[case::alias_qualifier(
    "global::Foo.Bar",
    "must name a CLR namespace without an alias qualifier"
)]
#[case::leading_digit("Foo.2Bar", "requires plain CLR identifiers")]
fn generator_rejects_an_invalid_external_namespace(#[case] mapped: &str, #[case] expected: &str) {
    let config = module_config("Example.App", None);
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "geo".to_string(),
        "Point".to_string(),
    )));
    let generator = CSharpCodeGenerator::new(&config)
        .with_csharp_config(CSharpConfig::default().external_namespace("geo", mapped))
        .with_plugins(vec![Arc::new(BincodePlugin), Arc::new(JsonPlugin)]);

    let mut output = Vec::new();
    let error = generator.output(&mut output, &registry).unwrap_err();
    assert!(matches!(error, GenerationError::Invalid(_)), "{error:?}");
    assert!(
        error.to_string().contains(&format!(
            "external namespace mapping for \"geo\" {expected}"
        )),
        "{error}"
    );
    assert!(output.is_empty(), "{}", String::from_utf8_lossy(&output));
}

/// A mapping for a namespace that the generator declares would send each
/// reference to the external type, not to the declaration.
#[rstest::rstest]
#[case::root_module(None)]
#[case::own_module(Some("geo"))]
fn generator_rejects_a_mapping_for_a_declared_namespace(#[case] namespace: Option<&str>) {
    let config = module_config("Example.App", namespace);
    let point = QualifiedTypeName::namespaced("geo".to_string(), "Point".to_string());
    let mut registry = registry_with_struct_field(Format::TypeName(point.clone()));
    registry.insert(point, ContainerFormat::UnitStruct(Doc::new()));
    let generator = CSharpCodeGenerator::new(&config)
        .with_csharp_config(CSharpConfig::default().external_namespace("geo", "Vendor.Geometry"));

    let mut output = Vec::new();
    let error = generator.output(&mut output, &registry).unwrap_err();
    assert!(matches!(error, GenerationError::Invalid(_)), "{error:?}");
    assert!(
        error.to_string().contains(
            "external namespace mapping for \"geo\" maps a namespace that this module generates"
        ),
        "{error}"
    );
    assert!(output.is_empty(), "{}", String::from_utf8_lossy(&output));
}

/// The generator checks a module's own namespace too, also when its registry
/// declares no type in that namespace.
#[test]
fn generator_rejects_a_mapping_for_its_own_namespace() {
    let config = module_config("Example.App", Some("geo"));
    let error = CSharpCodeGenerator::new(&config)
        .with_csharp_config(CSharpConfig::default().external_namespace("geo", "Vendor.Geometry"))
        .output(&mut Vec::new(), &Registry::new())
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("maps a namespace that this module generates"),
        "{error}"
    );
}

#[test]
fn forbidden_bincode_names_report_the_runtime_namespace() {
    for (name, kind) in [
        ("BincodeContainers", "type"),
        ("IBincodeDeserializable", "interface"),
        ("IBincodeSerializable", "interface"),
    ] {
        let mut registry = Registry::new();
        registry.insert(
            QualifiedTypeName::root(name.to_string()),
            ContainerFormat::UnitStruct(Doc::new()),
        );
        let error = CSharpCodeGenerator::new(&module_config("Example", None))
            .output(&mut Vec::new(), &registry)
            .unwrap_err();
        assert!(
            error.to_string().contains(&format!(
                "the runtime {kind} `Facet.Runtime.Bincode.{name}`"
            )),
            "{error}"
        );
    }
}

/// The qualified paths match the `namespace` declaration each module writes,
/// which upper-camel-cases every segment (`Company.Models.Kit`).
#[test]
fn output_from_a_namespaced_module_names_root_and_sibling_types_as_declared() {
    let mut registry = Registry::new();
    registry.insert(
        QualifiedTypeName::namespaced("feature".to_string(), "FeatureView".to_string()),
        ContainerFormat::Struct(
            vec![
                Named {
                    name: "row".to_string(),
                    doc: Doc::new(),
                    value: Format::TypeName(QualifiedTypeName::namespaced(
                        "kit".to_string(),
                        "Row".to_string(),
                    )),
                },
                Named {
                    name: "shared".to_string(),
                    doc: Doc::new(),
                    value: Format::TypeName(QualifiedTypeName::root("Shared".to_string())),
                },
            ],
            Doc::new(),
        ),
    );

    let output = render_output(
        &module_config("Company.Models", Some("feature")),
        vec![],
        &registry,
    );
    assert!(
        output.contains("namespace Company.Models.Feature;"),
        "{output}"
    );
    assert!(
        output.contains("public required partial Company.Models.Kit.Row Row { get; set; }"),
        "{output}"
    );
    assert!(
        output.contains("public required partial Company.Models.Shared Shared { get; set; }"),
        "{output}"
    );

    let output = render_output(
        &module_config("Example", Some("feature")),
        vec![],
        &registry,
    );
    assert!(output.contains("namespace Example.Feature;"), "{output}");
    assert!(
        output.contains("public required partial Example.Kit.Row Row { get; set; }"),
        "{output}"
    );
    assert!(
        output.contains("public required partial Example.Shared Shared { get; set; }"),
        "{output}"
    );
}

#[test]
fn output_writes_preamble_and_namespace() {
    let config = CodeGeneratorConfig::new("Company.Models".to_string());
    let registry = registry_with_struct_field(Format::Str);

    let output = render_output(&config, vec![], &registry);

    assert!(output.contains("using CommunityToolkit.Mvvm.ComponentModel;"));
    assert!(output.contains("namespace Company.Models;"));
    assert!(output.contains("public partial class Holder : ObservableObject"));
}

#[test]
fn output_uses_rooted_namespace_for_external_types() {
    let config = CodeGeneratorConfig::new("Company.Models".to_string());
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "Shared".to_string(),
        "Child".to_string(),
    )));

    let output = render_output(&config, vec![], &registry);
    assert!(
        output.contains("public required partial Company.Models.Shared.Child Value { get; set; }")
    );
}

#[test]
fn output_json_encoding_adds_json_imports() {
    let config = CodeGeneratorConfig::new("Company.Models".to_string());
    let registry = registry_with_struct_field(Format::Str);

    let output = render_output(&config, vec![Arc::new(JsonPlugin)], &registry);
    assert!(output.contains("using System.Text.Json.Serialization;"));
}

#[test]
fn output_bincode_encoding_adds_runtime_imports() {
    let config = CodeGeneratorConfig::new("Company.Models".to_string());
    let registry = registry_with_struct_field(Format::Str);

    let output = render_output(&config, vec![Arc::new(BincodePlugin)], &registry);
    assert!(output.contains("using Facet.Runtime.Serde;"));
    assert!(output.contains("using Facet.Runtime.Bincode;"));
}

/// Each item of the module has one blank line before it, after a type and after
/// another item, and the last one ends the file (#385).
#[test]
fn module_items_have_one_blank_line_between_them() {
    let config = CodeGeneratorConfig::new("Example".to_string());
    let bincode: Vec<Arc<dyn EmitterPlugin<CSharp>>> = vec![Arc::new(BincodePlugin)];
    let both: Vec<Arc<dyn EmitterPlugin<CSharp>>> =
        vec![Arc::new(BincodePlugin), Arc::new(JsonPlugin)];
    let cases = [
        (Format::Uuid, bincode.clone(), vec!["UuidSerde"]),
        (Format::Char, bincode.clone(), vec!["CharSerde"]),
        (
            Format::Tuple(vec![Format::Uuid, Format::Char]),
            bincode,
            vec!["CharSerde", "UuidSerde"],
        ),
        (Format::Char, both, vec!["CharSerde", "JsonCharConverter"]),
    ];

    for (field_type, plugins, classes) in cases {
        let registry = registry_with_struct_field(field_type);
        let output = render_output(&config, plugins, &registry);

        assert!(!output.contains("\n\n\n"), "two blank lines:\n{output}");
        for class in classes {
            let line = format!("class {class}");
            let start = output.find(&line).unwrap();
            let line_start = output[..start].rfind('\n').unwrap() + 1;
            assert!(
                output[..line_start].ends_with("}\n\n"),
                "no single blank line before {class}:\n{output}"
            );
        }
        assert!(output.ends_with("\n}\n"), "{output}");
    }
}

// ---------------------------------------------------------------------------
// Reserved-name pre-pass
// ---------------------------------------------------------------------------

#[test]
fn type_named_bincode_serializer_is_rejected() {
    #[derive(facet::Facet)]
    #[facet(rename = "BincodeSerializer")]
    struct Renamed {
        name: String,
    }

    let registry = crate::reflect!(Renamed).unwrap();
    let cfg = CodeGeneratorConfig::new("Example".to_string());
    let err = CSharpCodeGenerator::new(&cfg)
        .output(&mut Vec::new(), &registry)
        .unwrap_err();

    assert!(matches!(err, GenerationError::Invalid(_)), "{err:?}");
    assert_eq!(
        err.to_string(),
        "C#: type `BincodeSerializer` collides with the runtime type `Facet.Runtime.Bincode.BincodeSerializer` used by the generated code; rename it with #[facet(rename = \"...\")]"
    );
}

/// The error of the C# generator with `plugins` for `registry`.
fn plugin_rejection(plugins: &[Arc<dyn EmitterPlugin<CSharp>>], registry: &Registry) -> String {
    let cfg = CodeGeneratorConfig::new("Example".to_string());
    let err = CSharpCodeGenerator::new(&cfg)
        .with_plugins(plugins.to_vec())
        .output(&mut Vec::new(), registry)
        .unwrap_err();
    assert!(matches!(err, GenerationError::Invalid(_)), "{err:?}");
    err.to_string()
}

/// Whether the C# generator with `plugins` accepts `registry`.
fn plugin_accepts(plugins: &[Arc<dyn EmitterPlugin<CSharp>>], registry: &Registry) -> bool {
    let cfg = CodeGeneratorConfig::new("Example".to_string());
    CSharpCodeGenerator::new(&cfg)
        .with_plugins(plugins.to_vec())
        .output(&mut Vec::new(), registry)
        .is_ok()
}

/// A type with the name of a class that a plugin declares in the namespace
/// is rejected (#358): the class `{Enum}Bincode` of an enum with unit
/// variants only, and the class `{Type}JsonConverter` of each type.
#[test]
fn type_named_like_the_class_of_another_type_is_rejected() {
    #[derive(facet::Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Color {
        Red,
        Green,
    }

    #[derive(facet::Facet)]
    struct ColorBincode {
        value: u8,
    }

    #[derive(facet::Facet)]
    struct Foo {
        value: u8,
    }

    #[derive(facet::Facet)]
    struct FooJsonConverter {
        value: u8,
    }

    let bincode: Vec<Arc<dyn EmitterPlugin<CSharp>>> = vec![Arc::new(BincodePlugin)];
    let json: Vec<Arc<dyn EmitterPlugin<CSharp>>> = vec![Arc::new(JsonPlugin)];

    let registry = crate::reflect!(Color, ColorBincode).unwrap();
    assert_eq!(
        plugin_rejection(&bincode, &registry),
        "C#: type `ColorBincode` in the root namespace has the same name as `ColorBincode`, \
         which `BincodePlugin` declares for type `Color` in the root namespace. Rename one of \
         the types with `#[facet(rename = \"...\")]`"
    );
    assert!(plugin_accepts(&json, &registry));
    assert!(plugin_accepts(&[], &registry));

    let registry = crate::reflect!(Foo, FooJsonConverter).unwrap();
    assert_eq!(
        plugin_rejection(&json, &registry),
        "C#: type `FooJsonConverter` in the root namespace has the same name as \
         `FooJsonConverter`, which `JsonPlugin` declares for type `Foo` in the root namespace. \
         Rename one of the types with `#[facet(rename = \"...\")]`"
    );
    assert!(plugin_accepts(&bincode, &registry));
    assert!(plugin_accepts(&[], &registry));
}

/// The static classes of a `char` and a `Uuid` are declared only by their
/// plugin, in a module with a field of that format, so a type of that name
/// only collides there (#213, #358).
#[test]
fn type_named_like_a_static_class_is_rejected_beside_its_format() {
    #[derive(facet::Facet)]
    struct CharSerde {
        letter: char,
    }

    #[derive(facet::Facet)]
    struct JsonCharConverter {
        letter: char,
    }

    #[derive(facet::Facet)]
    struct UuidSerde {
        id: uuid::Uuid,
    }

    #[derive(facet::Facet)]
    struct Plain {
        value: u8,
    }

    let bincode: Vec<Arc<dyn EmitterPlugin<CSharp>>> = vec![Arc::new(BincodePlugin)];
    let json: Vec<Arc<dyn EmitterPlugin<CSharp>>> = vec![Arc::new(JsonPlugin)];
    let rename = "Rename the type with `#[facet(rename = \"...\")]`";

    let registry = crate::reflect!(CharSerde).unwrap();
    assert_eq!(
        plugin_rejection(&bincode, &registry),
        format!(
            "C#: type `CharSerde` in the root namespace has the same name as `CharSerde`, which \
             `BincodePlugin` declares. {rename}"
        )
    );
    assert!(plugin_accepts(&json, &registry));
    assert!(plugin_accepts(&[], &registry));

    let registry = crate::reflect!(JsonCharConverter).unwrap();
    assert_eq!(
        plugin_rejection(&json, &registry),
        format!(
            "C#: type `JsonCharConverter` in the root namespace has the same name as \
             `JsonCharConverter`, which `JsonPlugin` declares. {rename}"
        )
    );
    assert!(plugin_accepts(&bincode, &registry));
    assert!(plugin_accepts(&[], &registry));

    let registry = crate::reflect!(UuidSerde).unwrap();
    assert_eq!(
        plugin_rejection(&bincode, &registry),
        format!(
            "C#: type `UuidSerde` in the root namespace has the same name as `UuidSerde`, which \
             `BincodePlugin` declares. {rename}"
        )
    );
    assert!(plugin_accepts(&json, &registry));
    assert!(plugin_accepts(&[], &registry));

    // With no field of the format, no plugin declares the class.
    for name in ["CharSerde", "JsonCharConverter", "UuidSerde"] {
        let mut registry = crate::reflect!(Plain).unwrap();
        let plain = registry.pop_first().unwrap().1;
        registry.insert(QualifiedTypeName::root(name.to_string()), plain);
        assert!(plugin_accepts(&bincode, &registry), "{name}");
        assert!(plugin_accepts(&json, &registry), "{name}");
    }
}

#[test]
fn field_named_get_hash_code_is_rejected() {
    #[derive(facet::Facet)]
    struct Foo {
        get_hash_code: String,
    }

    let registry = crate::reflect!(Foo).unwrap();
    let cfg = CodeGeneratorConfig::new("Example".to_string());
    let err = CSharpCodeGenerator::new(&cfg)
        .output(&mut Vec::new(), &registry)
        .unwrap_err();

    assert!(matches!(err, GenerationError::Invalid(_)), "{err:?}");
    assert_eq!(
        err.to_string(),
        "C#: field `get_hash_code` of `Foo` would become `GetHashCode`, which hides an inherited member of every C# object; rename it with #[facet(rename = \"...\")]"
    );
}

/// A struct's class renames a property named like it (#268).
#[test]
fn field_named_after_its_enclosing_type_is_accepted() {
    #[derive(facet::Facet)]
    struct Keys {
        keys: Vec<String>,
    }

    #[derive(facet::Facet)]
    struct Value(u32);

    #[derive(facet::Facet)]
    struct Field0(u32, u32);

    let registry = crate::reflect!(Keys, Value, Field0).unwrap();
    let cfg = CodeGeneratorConfig::new("Example".to_string());
    let mut out = Vec::new();
    CSharpCodeGenerator::new(&cfg)
        .output(&mut out, &registry)
        .unwrap();

    let out = String::from_utf8(out).unwrap();
    assert!(
        out.contains("public required partial ObservableCollection<string> Keys_ { get; set; }")
    );
    assert!(out.contains("public required partial uint Value_ { get; set; }"));
    assert!(out.contains("public required partial uint Field0_ { get; set; }"));
    assert!(out.contains("public required partial uint Field1 { get; set; }"));
}

/// A variant's record renames a property named like it instead (#193).
#[test]
fn field_named_after_its_variant_is_accepted() {
    #[derive(facet::Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Event {
        Presence { presence: u32 },
        Value(u32),
        Field0(u32),
    }

    let registry = crate::reflect!(Event).unwrap();
    let cfg = CodeGeneratorConfig::new("Example".to_string());
    CSharpCodeGenerator::new(&cfg)
        .output(&mut Vec::new(), &registry)
        .unwrap();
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

    let cfg = CodeGeneratorConfig::new("Example".to_string());
    for (registry, message) in [
        (
            crate::reflect!(Status).unwrap(),
            "C#: variant `2fa` of `Status` would become `2fa`, which is not a valid identifier \
             because it starts with a digit; rename it with #[facet(rename = \"...\")] to a name \
             that starts with a letter",
        ),
        (
            crate::reflect!(Probe).unwrap(),
            "C#: field `2nd` of `Probe` would become `2nd`, which is not a valid identifier \
             because it starts with a digit; rename it with #[facet(rename = \"...\")] to a name \
             that starts with a letter",
        ),
    ] {
        let err = CSharpCodeGenerator::new(&cfg)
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

impl crate::generation::plugin::EmitterPlugin<CSharp> for ItemProbe {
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

impl crate::generation::plugin::EmitterPlugin<CSharp> for NoItems {}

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
    let config = CodeGeneratorConfig::new("Company.Models".to_string());
    let registry = two_struct_registry();
    let output = render_output(&config, vec![Arc::new(ItemProbe)], &registry);

    assert_eq!(
        output.matches("// item: Company.Models").count(),
        1,
        "{output}"
    );
    let item = output.find("// item: ").unwrap();
    let last_type_item = output.find("// type item: Second").unwrap();
    assert!(
        output.find("// type item: First").unwrap() < last_type_item,
        "{output}"
    );
    assert!(last_type_item < item, "{output}");
    assert!(output[..item].ends_with("\n\n"), "{output}");
    assert!(
        output.trim_end().ends_with("// item: Company.Models"),
        "{output}"
    );
}

#[test]
fn a_plugin_without_items_changes_nothing() {
    let config = CodeGeneratorConfig::new("Company.Models".to_string());
    let registry = two_struct_registry();
    assert_eq!(
        render_output(&config, vec![Arc::new(NoItems)], &registry),
        render_output(&config, vec![], &registry),
    );
}

/// A registry with names that the C# naming functions change: a struct
/// `my_type`, a unit struct `my_unit`, a unit enum `my_color`, and the data
/// enums `my_event` and `Holder`, whose variants and members take a trailing
/// underscore or not.
fn naming_registry() -> Registry {
    use crate::reflection::format::{EnumTagging, VariantFormat};

    let variant = |name: &str, value: VariantFormat| Named::new(&value, name.to_string());
    let mut registry = Registry::new();
    registry.insert(
        QualifiedTypeName::root("my_unit".to_string()),
        ContainerFormat::UnitStruct(Doc::new()),
    );
    registry.insert(
        QualifiedTypeName::root("my_color".to_string()),
        ContainerFormat::Enum(EnumFormat {
            variants: BTreeMap::from([(0, variant("Red", VariantFormat::Unit))]),
            tagging: EnumTagging::External,
            doc: Doc::new(),
        }),
    );
    registry.insert(
        QualifiedTypeName::root("my_type".to_string()),
        ContainerFormat::Struct(
            vec![Named::new(&Format::U32, "count".to_string())],
            Doc::new(),
        ),
    );
    registry.insert(
        QualifiedTypeName::root("my_event".to_string()),
        ContainerFormat::Enum(EnumFormat {
            variants: BTreeMap::from([
                (
                    0,
                    variant("MyEvent", VariantFormat::NewType(Box::new(Format::U32))),
                ),
                (
                    1,
                    variant("Value", VariantFormat::NewType(Box::new(Format::U32))),
                ),
                (
                    2,
                    variant(
                        "moved",
                        VariantFormat::Tuple(vec![Format::U32, Format::U32]),
                    ),
                ),
            ]),
            tagging: EnumTagging::External,
            doc: Doc::new(),
        }),
    );
    registry.insert(
        QualifiedTypeName::root("Holder".to_string()),
        ContainerFormat::Enum(EnumFormat {
            variants: BTreeMap::from([(
                0,
                variant(
                    "Holder",
                    VariantFormat::Struct(vec![Named::new(&Format::U32, "holder".to_string())]),
                ),
            )]),
            tagging: EnumTagging::External,
            doc: Doc::new(),
        }),
    );
    registry
}

/// The public naming functions give the names that the emitter declares
/// (#302). Each expected line is built from a function, and each function is
/// also compared with a literal, so the two cannot drift.
#[test]
fn public_naming_functions_give_the_names_in_the_output() {
    use crate::generation::csharp::code::{
        namespace_name, type_name, variant_property_name, variant_record_name,
    };

    let config = CodeGeneratorConfig::new("example.shared".to_string());
    let output = render_output(&config, vec![], &naming_registry());

    assert_eq!(namespace_name("example.shared").as_str(), "Example.Shared");
    assert!(
        output.contains(&format!(
            "namespace {};",
            namespace_name("example.shared").as_str()
        )),
        "{output}"
    );

    assert_eq!(type_name("my_type").as_str(), "MyType");
    assert!(
        output.contains(&format!(
            "public partial class {} :",
            type_name("my_type").as_str()
        )),
        "{output}"
    );
    assert_eq!(type_name("my_unit").as_str(), "MyUnit");
    assert!(
        output.contains(&format!(
            "public sealed record {};",
            type_name("my_unit").as_str()
        )),
        "{output}"
    );
    assert_eq!(type_name("my_color").as_str(), "MyColor");
    assert!(
        output.contains(&format!("public enum {} ", type_name("my_color").as_str())),
        "{output}"
    );
    assert_eq!(type_name("my_event").as_str(), "MyEvent");
    assert!(
        output.contains(&format!(
            "abstract record {}",
            type_name("my_event").as_str()
        )),
        "{output}"
    );

    let record = |enum_name: &str, variant: &str, members: &[&str]| {
        let properties = members
            .iter()
            .map(|member| {
                format!(
                    "uint {}",
                    variant_property_name(enum_name, variant, member).as_str()
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "public sealed record {}({properties}) : {}",
            variant_record_name(enum_name, variant).as_str(),
            type_name(enum_name).as_str(),
        )
    };

    assert_eq!(
        variant_record_name("my_event", "MyEvent").as_str(),
        "MyEvent_"
    );
    assert_eq!(
        variant_property_name("my_event", "MyEvent", "value").as_str(),
        "Value"
    );
    assert!(
        output.contains(&record("my_event", "MyEvent", &["value"])),
        "{output}"
    );

    assert_eq!(variant_record_name("my_event", "Value").as_str(), "Value");
    assert_eq!(
        variant_property_name("my_event", "Value", "value").as_str(),
        "Value_"
    );
    assert!(
        output.contains(&record("my_event", "Value", &["value"])),
        "{output}"
    );

    assert_eq!(variant_record_name("my_event", "moved").as_str(), "Moved");
    assert_eq!(
        variant_property_name("my_event", "moved", "field1").as_str(),
        "Field1"
    );
    assert!(
        output.contains(&record("my_event", "moved", &["field0", "field1"])),
        "{output}"
    );

    assert_eq!(variant_record_name("Holder", "Holder").as_str(), "Holder_");
    assert_eq!(
        variant_property_name("Holder", "Holder", "holder").as_str(),
        "Holder"
    );
    assert!(
        output.contains(&record("Holder", "Holder", &["holder"])),
        "{output}"
    );
}
