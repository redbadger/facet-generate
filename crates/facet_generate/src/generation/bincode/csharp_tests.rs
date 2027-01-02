//! Unit tests for the C# Bincode plugin. They cover the parts that the
//! emitter snapshots do not show: the imports, the predicates, the public
//! `serialize_value` and the member `Scope`.

use super::*;
use crate::generation::{
    CodeGeneratorConfig, Container,
    bincode::BincodePlugin,
    indent::{IndentConfig, IndentedWriter},
    plugin::EmitContext,
};
use crate::reflection::format::{ContainerFormat, Doc, EnumFormat, EnumTagging, QualifiedTypeName};

fn render(f: impl FnOnce(&mut dyn IndentWrite) -> io::Result<()>) -> String {
    let mut buf = Vec::new();
    let mut w = IndentedWriter::new(&mut buf, IndentConfig::Space(4));
    f(&mut w).unwrap();
    String::from_utf8(buf).unwrap()
}

// ---------------------------------------------------------------------------
// imports
// ---------------------------------------------------------------------------

#[test]
fn imports_returns_bincode() {
    let plugin = &BincodePlugin as &dyn EmitterPlugin<CSharp>;
    let cfg = CodeGeneratorConfig::new("test".to_string());
    let imports: Vec<String> = plugin.imports(&cfg);
    assert_eq!(imports, vec!["using Facet.Runtime.Bincode;"]);
}

// ---------------------------------------------------------------------------
// type_conformances
// ---------------------------------------------------------------------------

#[test]
fn type_conformances_struct() {
    let plugin = &BincodePlugin as &dyn EmitterPlugin<CSharp>;
    let config = CodeGeneratorConfig::new("test".to_string());
    let name = QualifiedTypeName::root("MyStruct".to_string());
    let format = ContainerFormat::Struct(vec![], Doc::default());
    let container = Container {
        name: &name,
        format: &format,
    };
    let ctx = EmitContext::top_level(&container, &config);

    assert_eq!(
        plugin.type_conformances(&ctx),
        vec!["IBincodeSerializable", "IBincodeDeserializable<MyStruct>"]
    );
}

#[test]
fn type_conformances_unit_enum_returns_empty() {
    let plugin = &BincodePlugin as &dyn EmitterPlugin<CSharp>;
    let config = CodeGeneratorConfig::new("test".to_string());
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
    let ctx = EmitContext::top_level(&container, &config);

    assert_eq!(plugin.type_conformances(&ctx), Vec::<String>::new());
}

// ---------------------------------------------------------------------------
// has_type_body
// ---------------------------------------------------------------------------

#[test]
fn has_type_body_true_for_a_unit_struct() {
    let plugin = &BincodePlugin as &dyn EmitterPlugin<CSharp>;
    let config = CodeGeneratorConfig::new("test".to_string());
    let name = QualifiedTypeName::root("Foo".to_string());
    let format = ContainerFormat::UnitStruct(Doc::default());
    let container = Container {
        name: &name,
        format: &format,
    };
    let ctx = EmitContext::top_level(&container, &config);

    assert!(plugin.has_type_body(&ctx));
}

#[test]
fn has_type_body_false_for_unit_enum() {
    let plugin = &BincodePlugin as &dyn EmitterPlugin<CSharp>;
    let config = CodeGeneratorConfig::new("test".to_string());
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
    let ctx = EmitContext::top_level(&container, &config);

    assert!(!plugin.has_type_body(&ctx));
}

// ---------------------------------------------------------------------------
// serialize_value — public helper for plugin authors
// ---------------------------------------------------------------------------

#[test]
fn serialize_value_emits_a_primitive_call() {
    let cfg = CodeGeneratorConfig::new("test".to_string());
    let out = serialize_value(&code! { output }, &Format::Str, &cfg);
    insta::assert_snapshot!(out.as_str(), @"serializer.SerializeStr(output);");
}

#[test]
fn serialize_value_emits_a_method_call_for_a_named_type() {
    let cfg = CodeGeneratorConfig::new("test".to_string());
    let format = Format::TypeName(QualifiedTypeName::root("HttpResult".to_string()));
    let out = serialize_value(&code! { output }, &format, &cfg);
    insta::assert_snapshot!(out.as_str(), @"output.Serialize(serializer);");
}

#[test]
fn serialize_value_routes_c_style_enums_through_their_helper() {
    let cfg = CodeGeneratorConfig::new("test".to_string())
        .with_unit_enum(QualifiedTypeName::root("Flag".to_string()));
    let format = Format::TypeName(QualifiedTypeName::root("Flag".to_string()));
    let out = serialize_value(&code! { output }, &format, &cfg);
    insta::assert_snapshot!(out.as_str(), @"FlagBincode.Serialize(output, serializer);");
}

#[test]
fn serialize_value_qualifies_the_helper_of_an_enum_in_another_namespace() {
    let name = QualifiedTypeName::namespaced("Example.kit".to_string(), "Flag".to_string());
    let cfg = CodeGeneratorConfig::new("test".to_string()).with_unit_enum(name.clone());
    let format = Format::TypeName(name);
    let out = serialize_value(&code! { output }, &format, &cfg);
    insta::assert_snapshot!(out.as_str(), @"Example.Kit.FlagBincode.Serialize(output, serializer);");
}

#[test]
fn serialize_value_writes_each_element_of_a_tuple() {
    let cfg = CodeGeneratorConfig::new("test".to_string());
    let pair = Format::Tuple(vec![Format::Str, Format::Char]);
    let format = Format::Tuple(vec![Format::I32, pair.clone(), Format::Seq(Box::new(pair))]);
    let out = serialize_value(&code! { output }, &format, &cfg);
    insta::assert_snapshot!(out.as_str(), @"
    serializer.SerializeI32(output.Item1);
    serializer.SerializeStr(output.Item2.Item1);
    CharSerde.Serialize(output.Item2.Item2, serializer);
    BincodeHelpers.SerializeCollection(output.Item3, serializer, (item, s) => { s.SerializeStr(item.Item1); CharSerde.Serialize(item.Item2, s); });
    ");
}

// ---------------------------------------------------------------------------
// Scope — a member named like a type (#159)
// ---------------------------------------------------------------------------

#[test]
fn a_property_named_like_a_root_type_qualifies_it_with_the_module() {
    let cfg = CodeGeneratorConfig::new("Example.Shared".to_string());
    let scope = Scope::new(&cfg).with_members([("Presence".to_string(), Some(&Format::U32))]);
    let format = Format::TypeName(QualifiedTypeName::root("Presence".to_string()));
    let out = render(|w| write_deserialize_expr(w, "d", &format, &scope));
    insta::assert_snapshot!(out, @"global::Example.Shared.Presence.Deserialize(d)");
}

#[test]
fn a_property_named_like_a_namespace_qualifies_the_type_from_global() {
    let cfg = CodeGeneratorConfig::new("Example".to_string());
    let scope = Scope::new(&cfg).with_members([("Example".to_string(), Some(&Format::U32))]);
    let format = Format::TypeName(QualifiedTypeName::namespaced(
        "Example.kit".to_string(),
        "Presence".to_string(),
    ));
    let out = render(|w| write_deserialize_expr(w, "d", &format, &scope));
    insta::assert_snapshot!(out, @"global::Example.Kit.Presence.Deserialize(d)");
}

#[test]
fn a_property_of_the_type_it_is_named_after_leaves_the_type_bare() {
    let cfg = CodeGeneratorConfig::new("Example".to_string());
    let format = Format::TypeName(QualifiedTypeName::root("Presence".to_string()));
    let scope = Scope::new(&cfg).with_members([("Presence".to_string(), Some(&format))]);
    let out = render(|w| write_deserialize_expr(w, "d", &format, &scope));
    insta::assert_snapshot!(out, @"Presence.Deserialize(d)");
}

#[test]
fn a_nested_type_named_like_a_type_qualifies_it() {
    let cfg = CodeGeneratorConfig::new("Example".to_string());
    let format = Format::TypeName(QualifiedTypeName::root("Presence".to_string()));
    let scope = Scope::new(&cfg).with_members([("Presence".to_string(), None)]);
    let out = render(|w| write_deserialize_expr(w, "d", &format, &scope));
    insta::assert_snapshot!(out, @"global::Example.Presence.Deserialize(d)");
}
