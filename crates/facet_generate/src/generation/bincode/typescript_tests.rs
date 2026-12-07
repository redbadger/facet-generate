//! Unit tests for the TypeScript Bincode plugin. They cover the parts that
//! the emitter snapshots do not show: the module helpers, the predicates and
//! the public `write_serialize_value`.

use std::collections::BTreeSet;

use super::*;
use crate::generation::{
    CodeGeneratorConfig, Container, Feature,
    indent::{IndentConfig, IndentedWriter},
    plugin::EmitContext,
};
use crate::reflection::format::{ContainerFormat, Doc, EnumTagging, QualifiedTypeName};

fn make_config(features: &[Feature]) -> CodeGeneratorConfig {
    let mut cfg = CodeGeneratorConfig::new("test".to_string());
    cfg.features = features.iter().copied().collect::<BTreeSet<_>>();
    cfg
}

fn render(f: impl FnOnce(&mut dyn IndentWrite) -> io::Result<()>) -> String {
    let mut buf = Vec::new();
    let mut w = IndentedWriter::new(&mut buf, IndentConfig::Space(4));
    f(&mut w).unwrap();
    String::from_utf8(buf).unwrap()
}

// ---------------------------------------------------------------------------
// module_helpers
// ---------------------------------------------------------------------------

#[test]
fn module_helpers_emit_list_of_t() {
    let cfg = make_config(&[Feature::ListOfT]);
    let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;
    let out = render(|w| plugin.module_helpers(w, &cfg));
    insta::assert_snapshot!(out, @"

    function serializeArray<T>(
        value: T[],
        serializer: Serializer,
        serializeElement: (item: T, serializer: Serializer) => void,
    ): void {
        serializer.serializeLen(value.length);
        value.forEach((item) => {
            serializeElement(item, serializer);
        });
    }

    function deserializeArray<T>(
        deserializer: Deserializer,
        deserializeElement: (deserializer: Deserializer) => T,
    ): T[] {
        const length = deserializer.deserializeLen();
        const list: T[] = [];
        for (let i = 0; i < length; i++) {
            list.push(deserializeElement(deserializer));
        }
        return list;
    }
    ");
}

#[test]
fn module_helpers_emit_option_of_t() {
    let cfg = make_config(&[Feature::OptionOfT]);
    let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;
    let out = render(|w| plugin.module_helpers(w, &cfg));
    insta::assert_snapshot!(out, @"

    function serializeOption<T>(
        value: T | null,
        serializer: Serializer,
        serializeElement: (value: T, serializer: Serializer) => void,
    ): void {
        if (value !== null) {
            serializer.serializeOptionTag(true);
            serializeElement(value, serializer);
        } else {
            serializer.serializeOptionTag(false);
        }
    }

    function deserializeOption<T>(
        deserializer: Deserializer,
        deserializeElement: (deserializer: Deserializer) => T,
    ): T | null {
        const tag = deserializer.deserializeOptionTag();
        if (!tag) {
            return null;
        } else {
            return deserializeElement(deserializer);
        }
    }
    ");
}

#[test]
fn module_helpers_emit_only_requested_features() {
    let cfg = make_config(&[Feature::SetOfT]);
    let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;
    let out = render(|w| plugin.module_helpers(w, &cfg));
    insta::assert_snapshot!(out, @"

    function serializeSet<T>(
        value: T[],
        serializer: Serializer,
        serializeElement: (item: T, serializer: Serializer) => void,
    ): void {
        serializer.serializeLen(value.length);
        value.forEach((item) => {
            serializeElement(item, serializer);
        });
    }

    function deserializeSet<T>(
        deserializer: Deserializer,
        deserializeElement: (deserializer: Deserializer) => T,
    ): T[] {
        const length = deserializer.deserializeLen();
        const list: T[] = [];
        for (let i = 0; i < length; i++) {
            list.push(deserializeElement(deserializer));
        }
        return list;
    }
    ");
}

#[test]
fn module_helpers_no_features_emits_nothing() {
    let cfg = make_config(&[]);
    let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;
    let out = render(|w| plugin.module_helpers(w, &cfg));
    assert!(out.is_empty(), "expected empty output, got:\n{out}");
}

// ---------------------------------------------------------------------------
// has_type_body
// ---------------------------------------------------------------------------

#[test]
fn has_type_body_true_for_a_struct() {
    let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;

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

// ---------------------------------------------------------------------------
// type_body — enum shapes
// ---------------------------------------------------------------------------

#[test]
fn type_body_enum_emits_nothing() {
    use crate::reflection::format::VariantFormat;
    let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;

    let mut variants = BTreeMap::new();
    variants.insert(0u32, Named::new(&VariantFormat::Unit, "Alpha".to_string()));
    variants.insert(1u32, Named::new(&VariantFormat::Unit, "Beta".to_string()));

    let name = QualifiedTypeName::root("MyEnum".to_string());
    let format = ContainerFormat::Enum(variants, EnumTagging::External, Doc::default());
    let container = Container {
        name: &name,
        format: &format,
    };
    let config = CodeGeneratorConfig::new("test".to_string());
    let ctx = EmitContext::top_level(&container, &config);

    let out = render(|w| plugin.type_body(w, &ctx));
    assert!(
        out.is_empty(),
        "type_body for enum should emit nothing, got:\n{out}"
    );
}

// ---------------------------------------------------------------------------
// write_serialize_value — public helper for plugin authors
// ---------------------------------------------------------------------------

#[test]
fn write_serialize_value_emits_a_primitive_call() {
    let cfg = make_config(&[]);
    let out = render(|w| write_serialize_value(w, "output", &Format::Str, &cfg));
    insta::assert_snapshot!(out, @"serializer.serializeStr(output);");
}

#[test]
fn write_serialize_value_emits_a_method_call_for_a_named_type() {
    let cfg = make_config(&[]);
    let format = Format::TypeName(QualifiedTypeName::root("HttpResult".to_string()));
    let out = render(|w| write_serialize_value(w, "output", &format, &cfg));
    insta::assert_snapshot!(out, @"output.serialize(serializer);");
}

#[test]
fn write_serialize_value_routes_enums_through_the_standalone_function() {
    let mut cfg = make_config(&[]);
    cfg.enum_type_names
        .insert(QualifiedTypeName::root("HttpResult".to_string()));
    let format = Format::TypeName(QualifiedTypeName::root("HttpResult".to_string()));
    let out = render(|w| write_serialize_value(w, "output", &format, &cfg));
    insta::assert_snapshot!(out, @"serializeHttpResult(output, serializer);");
}

#[test]
fn write_serialize_value_reaches_an_enum_in_another_namespace_through_its_import() {
    let mut cfg = make_config(&[]);
    let name = QualifiedTypeName::namespaced("kit".to_string(), "HttpResult".to_string());
    cfg.enum_type_names.insert(name.clone());
    let format = Format::TypeName(name);
    let out = render(|w| write_serialize_value(w, "output", &format, &cfg));
    insta::assert_snapshot!(out, @"Kit.serializeHttpResult(output, serializer);");
}

#[test]
fn a_same_named_enum_in_another_namespace_does_not_make_a_struct_an_enum() {
    let mut cfg = make_config(&[]);
    cfg.enum_type_names.insert(QualifiedTypeName::namespaced(
        "kit".to_string(),
        "HttpResult".to_string(),
    ));
    let format = Format::TypeName(QualifiedTypeName::root("HttpResult".to_string()));
    let out = render(|w| write_serialize_value(w, "output", &format, &cfg));
    insta::assert_snapshot!(out, @"output.serialize(serializer);");
}
