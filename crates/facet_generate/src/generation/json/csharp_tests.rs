//! Unit tests for the C# JSON plugin. They cover the parts that the emitter
//! snapshots do not show: the literals, the imports and the predicates.

use super::*;
use crate::generation::{CodeGeneratorConfig, Container, plugin::EmitContext};
use crate::reflection::format::{
    ContainerFormat, Doc, EnumFormat, EnumTagging, Format, Named, QualifiedTypeName,
};

/// C# reads LINE SEPARATOR and PARAGRAPH SEPARATOR as new lines, so a
/// literal writes them as Unicode escapes (#290).
#[test]
fn literals_escape_line_and_paragraph_separators() {
    assert_eq!(string_literal(r#"a"b\c"#), r#""a\"b\\c""#);
    assert_eq!(string_literal("a\u{1}b\u{7f}"), r#""a\u0001b\u007f""#);
    assert_eq!(string_literal("a\u{2028}b\u{2029}"), r#""a\u2028b\u2029""#);
}

// ---------------------------------------------------------------------------
// imports
// ---------------------------------------------------------------------------

#[test]
fn imports_returns_json_usings() {
    let plugin = &JsonPlugin as &dyn EmitterPlugin<CSharp>;
    let cfg = CodeGeneratorConfig::new("test".to_string());
    assert_eq!(
        plugin.imports(&cfg),
        [
            "using Facet.Runtime.Json;",
            "using System.Text.Json;",
            "using System.Text.Json.Serialization;",
        ]
    );
}

// ---------------------------------------------------------------------------
// type_annotations
// ---------------------------------------------------------------------------

#[test]
fn type_annotations_unit_enum() {
    let plugin = &JsonPlugin as &dyn EmitterPlugin<CSharp>;

    let mut variants = std::collections::BTreeMap::new();
    variants.insert(0u32, Named::new(&VariantFormat::Unit, "Alpha".to_string()));
    variants.insert(1u32, Named::new(&VariantFormat::Unit, "Beta".to_string()));

    let name = QualifiedTypeName::root("MyEnum".to_string());
    let format = ContainerFormat::Enum(EnumFormat {
        variants,
        tagging: EnumTagging::External,
        doc: Doc::default(),
    });
    let container = Container {
        name: &name,
        format: &format,
    };
    let config = CodeGeneratorConfig::new("test".to_string());
    let ctx = EmitContext::top_level(&container, &config);

    assert_eq!(
        plugin.type_annotations(&ctx),
        ["[JsonConverter(typeof(MyEnumJsonConverter))]"]
    );
}

#[test]
fn type_annotations_data_enum_names_its_converter() {
    let plugin = &JsonPlugin as &dyn EmitterPlugin<CSharp>;

    let mut variants = std::collections::BTreeMap::new();
    variants.insert(
        0u32,
        Named::new(
            &VariantFormat::NewType(Box::new(Format::Str)),
            "Ok".to_string(),
        ),
    );
    variants.insert(
        1u32,
        Named::new(
            &VariantFormat::NewType(Box::new(Format::I32)),
            "Err".to_string(),
        ),
    );

    let name = QualifiedTypeName::root("Result".to_string());
    let format = ContainerFormat::Enum(EnumFormat {
        variants,
        tagging: EnumTagging::External,
        doc: Doc::default(),
    });
    let container = Container {
        name: &name,
        format: &format,
    };
    let config = CodeGeneratorConfig::new("test".to_string());
    let ctx = EmitContext::top_level(&container, &config);

    assert_eq!(
        plugin.type_annotations(&ctx),
        ["[JsonConverter(typeof(ResultJsonConverter))]"]
    );
}

#[test]
fn type_annotations_struct_names_its_converter() {
    let plugin = &JsonPlugin as &dyn EmitterPlugin<CSharp>;

    let name = QualifiedTypeName::root("Foo".to_string());
    let format = ContainerFormat::Struct(vec![], Doc::default());
    let container = Container {
        name: &name,
        format: &format,
    };
    let config = CodeGeneratorConfig::new("test".to_string());
    let ctx = EmitContext::top_level(&container, &config);

    assert_eq!(
        plugin.type_annotations(&ctx),
        ["[JsonConverter(typeof(FooJsonConverter))]"]
    );
}

// ---------------------------------------------------------------------------
// field_annotations
// ---------------------------------------------------------------------------

#[test]
fn field_annotations_returns_json_property_name() {
    let plugin = &JsonPlugin as &dyn EmitterPlugin<CSharp>;

    let field = Named::new(&Format::Str, "firstName".to_string());

    let name = QualifiedTypeName::root("Foo".to_string());
    let format = ContainerFormat::Struct(vec![], Doc::default());
    let container = Container {
        name: &name,
        format: &format,
    };
    let config = CodeGeneratorConfig::new("test".to_string());
    let ctx = EmitContext::top_level(&container, &config);

    let annotations = plugin.field_annotations(&field, &ctx);
    assert_eq!(annotations, ["[JsonPropertyName(\"firstName\")]"]);
}

#[test]
fn field_annotations_keep_the_wire_name() {
    let plugin = &JsonPlugin as &dyn EmitterPlugin<CSharp>;

    let field = Named::new(&Format::I32, "with-\"dash\"".to_string());

    let name = QualifiedTypeName::root("Foo".to_string());
    let format = ContainerFormat::Struct(vec![], Doc::default());
    let container = Container {
        name: &name,
        format: &format,
    };
    let config = CodeGeneratorConfig::new("test".to_string());
    let ctx = EmitContext::top_level(&container, &config);

    let annotations = plugin.field_annotations(&field, &ctx);
    assert_eq!(annotations, [r#"[JsonPropertyName("with-\"dash\"")]"#]);
}

// ---------------------------------------------------------------------------
// has_type_body
// ---------------------------------------------------------------------------

#[test]
fn has_type_body_true_for_struct() {
    let plugin = &JsonPlugin as &dyn EmitterPlugin<CSharp>;

    let name = QualifiedTypeName::root("Foo".to_string());
    let format = ContainerFormat::Struct(vec![], Doc::default());
    let container = Container {
        name: &name,
        format: &format,
    };
    let config = CodeGeneratorConfig::new("test".to_string());
    let ctx = EmitContext::top_level(&container, &config);

    assert!(plugin.has_type_body(&ctx));
}

#[test]
fn has_type_body_false_for_unit_enum() {
    let plugin = &JsonPlugin as &dyn EmitterPlugin<CSharp>;

    let mut variants = std::collections::BTreeMap::new();
    variants.insert(0u32, Named::new(&VariantFormat::Unit, "A".to_string()));

    let name = QualifiedTypeName::root("MyEnum".to_string());
    let format = ContainerFormat::Enum(EnumFormat {
        variants,
        tagging: EnumTagging::External,
        doc: Doc::default(),
    });
    let container = Container {
        name: &name,
        format: &format,
    };
    let config = CodeGeneratorConfig::new("test".to_string());
    let ctx = EmitContext::top_level(&container, &config);

    assert!(!plugin.has_type_body(&ctx));
}
