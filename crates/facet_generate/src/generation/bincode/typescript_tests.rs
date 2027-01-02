//! Unit tests for the TypeScript Bincode plugin. They cover the parts that
//! the emitter snapshots do not show: the module items, the predicates and
//! the public `serialize_value`.

use super::*;
use crate::generation::{
    CodeGeneratorConfig, Container, Feature, hook_probe::module_items_source, plugin::EmitContext,
};
use crate::{
    Registry,
    reflection::format::{ContainerFormat, Doc, EnumFormat, EnumTagging, QualifiedTypeName},
};

fn make_config(features: &[Feature]) -> CodeGeneratorConfig {
    CodeGeneratorConfig::new("test".to_string()).with_features(features.iter().copied())
}

// ---------------------------------------------------------------------------
// module_items
// ---------------------------------------------------------------------------

#[test]
fn module_items_emit_list_of_t() {
    let cfg = make_config(&[Feature::ListOfT]);
    let out = module_items_source::<TypeScript>(&BincodePlugin, &cfg);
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
fn module_items_emit_option_of_t() {
    let cfg = make_config(&[Feature::OptionOfT]);
    let out = module_items_source::<TypeScript>(&BincodePlugin, &cfg);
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
fn module_items_emit_only_requested_features() {
    let cfg = make_config(&[Feature::SetOfT]);
    let out = module_items_source::<TypeScript>(&BincodePlugin, &cfg);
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
fn module_items_no_features_emits_nothing() {
    let cfg = make_config(&[]);
    let out = module_items_source::<TypeScript>(&BincodePlugin, &cfg);
    assert!(out.is_empty(), "expected empty output, got:\n{out}");
}

/// Each item has the name that its code declares, in the order of the
/// features.
#[test]
fn module_items_have_the_names_of_the_declarations() {
    let config = make_config(&[
        Feature::BigInt,
        Feature::Bytes,
        Feature::Char,
        Feature::ListOfT,
        Feature::MapOfT,
        Feature::OptionOfT,
        Feature::SetOfT,
        Feature::Tuple(4),
        Feature::TupleArray,
        Feature::Uuid,
    ]);
    let items = EmitterPlugin::<TypeScript>::module_items(
        &BincodePlugin,
        &ModuleView::new(&config, &Registry::new()),
    )
    .unwrap();
    let names: Vec<_> = items.iter().map(Item::name).collect();
    assert_eq!(
        names,
        [
            "writeChar",
            "readChar",
            "serializeArray",
            "deserializeArray",
            "serializeMap",
            "deserializeMap",
            "serializeOption",
            "deserializeOption",
            "serializeSet",
            "deserializeSet",
            "serializeTupleArray",
            "deserializeTupleArray",
            "HEX",
            "uuidStringToBytes",
            "bytesToUuidString",
            "serializeUuid",
            "deserializeUuid",
        ]
    );
    for item in &items {
        let code = item.code().as_str();
        let declares = ["function ", "const "].map(|keyword| format!("{keyword}{}", item.name()));
        assert!(
            declares.iter().any(|start| code.starts_with(start)),
            "{code}"
        );
        // One item has one declaration.
        assert_eq!(code.matches("\n\n").count(), 0, "{code}");
    }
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

    assert_eq!(plugin.type_body(&ctx).unwrap(), Code::default());
}

// ---------------------------------------------------------------------------
// serialize_value — public helper for plugin authors
// ---------------------------------------------------------------------------

#[test]
fn serialize_value_emits_a_primitive_call() {
    let cfg = make_config(&[]);
    let out = serialize_value(&code! { output }, &Format::Str, &cfg);
    insta::assert_snapshot!(out.as_str(), @"serializer.serializeStr(output);");
}

#[test]
fn serialize_value_emits_a_method_call_for_a_named_type() {
    let cfg = make_config(&[]);
    let format = Format::TypeName(QualifiedTypeName::root("HttpResult".to_string()));
    let out = serialize_value(&code! { output }, &format, &cfg);
    insta::assert_snapshot!(out.as_str(), @"output.serialize(serializer);");
}

#[test]
fn serialize_value_routes_enums_through_the_standalone_function() {
    let cfg = make_config(&[]).with_enum(QualifiedTypeName::root("HttpResult".to_string()));
    let format = Format::TypeName(QualifiedTypeName::root("HttpResult".to_string()));
    let out = serialize_value(&code! { output }, &format, &cfg);
    insta::assert_snapshot!(out.as_str(), @"serializeHttpResult(output, serializer);");
}

#[test]
fn serialize_value_reaches_an_enum_in_another_namespace_through_its_import() {
    let name = QualifiedTypeName::namespaced("kit".to_string(), "HttpResult".to_string());
    let cfg = make_config(&[]).with_enum(name.clone());
    let format = Format::TypeName(name);
    let out = serialize_value(&code! { output }, &format, &cfg);
    insta::assert_snapshot!(out.as_str(), @"Kit.serializeHttpResult(output, serializer);");
}

#[test]
fn a_same_named_enum_in_another_namespace_does_not_make_a_struct_an_enum() {
    let cfg = make_config(&[]).with_enum(QualifiedTypeName::namespaced(
        "kit".to_string(),
        "HttpResult".to_string(),
    ));
    let format = Format::TypeName(QualifiedTypeName::root("HttpResult".to_string()));
    let out = serialize_value(&code! { output }, &format, &cfg);
    insta::assert_snapshot!(out.as_str(), @"output.serialize(serializer);");
}
