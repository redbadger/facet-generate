//! Unit tests for the Swift Bincode plugin. They cover the parts that the
//! emitter snapshots do not show: the imports, the module helpers, the
//! predicates and the public `write_serialize_value`.

use super::*;
use crate::generation::CodeGeneratorConfig;
use crate::generation::indent::IndentedWriter;
use std::collections::BTreeSet;

fn make_config(features: &[Feature]) -> CodeGeneratorConfig {
    let mut cfg = CodeGeneratorConfig::new("com.example".to_string());
    cfg.features = features.iter().copied().collect::<BTreeSet<_>>();
    cfg
}

#[test]
fn imports_returns_serde() {
    let cfg = make_config(&[]);
    let plugin = &BincodePlugin as &dyn EmitterPlugin<Swift>;
    let imports = plugin.imports(&cfg);

    assert_eq!(imports, vec!["Serde"]);
}

#[test]
fn module_helpers_emit_list_of_t() {
    let cfg = make_config(&[Feature::ListOfT]);
    let plugin = &BincodePlugin as &dyn EmitterPlugin<Swift>;

    let mut buf = Vec::new();
    {
        let mut w = IndentedWriter::new(&mut buf, cfg.indent());
        plugin.module_helpers(&mut w, &cfg).unwrap();
    }

    let output = String::from_utf8(buf).unwrap();
    insta::assert_snapshot!(output, @"

    func serializeArray<T, S: Serializer>(
        value: [T],
        serializer: S,
        serializeElement: (T, S) throws -> Void
    ) throws {
        try serializer.serialize_len(value: value.count)
        for item in value {
            try serializeElement(item, serializer)
        }
    }

    func deserializeArray<T, D: Deserializer>(
        deserializer: D,
        deserializeElement: (D) throws -> T
    ) throws -> [T] {
        let length = try deserializer.deserialize_len()
        var obj: [T] = []
        for _ in 0..<length {
            obj.append(try deserializeElement(deserializer))
        }
        return obj
    }
    ");
}

#[test]
fn module_helpers_emit_only_requested_features() {
    let cfg = make_config(&[Feature::SetOfT]);
    let plugin = &BincodePlugin as &dyn EmitterPlugin<Swift>;

    let mut buf = Vec::new();
    {
        let mut w = IndentedWriter::new(&mut buf, cfg.indent());
        plugin.module_helpers(&mut w, &cfg).unwrap();
    }

    let output = String::from_utf8(buf).unwrap();
    insta::assert_snapshot!(output, @"

    func serializeSet<T: Hashable, S: Serializer>(
        value: Set<T>,
        serializer: S,
        serializeElement: (T, S) throws -> Void
    ) throws {
        try serializer.serialize_len(value: value.count)
        for item in value {
            try serializeElement(item, serializer)
        }
    }

    func deserializeSet<T: Hashable, D: Deserializer>(
        deserializer: D,
        deserializeElement: (D) throws -> T
    ) throws -> Set<T> {
        let length = try deserializer.deserialize_len()
        var obj: Set<T> = []
        for _ in 0..<length {
            obj.insert(try deserializeElement(deserializer))
        }
        return obj
    }
    ");
}

#[test]
fn has_type_body_true_for_a_unit_struct() {
    use crate::generation::Container;
    use crate::reflection::format::{ContainerFormat, Doc, QualifiedTypeName};

    let plugin = &BincodePlugin as &dyn EmitterPlugin<Swift>;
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

// ---------------------------------------------------------------------------
// write_serialize_value — public helper for plugin authors
// ---------------------------------------------------------------------------

fn render(f: impl FnOnce(&mut dyn IndentWrite) -> io::Result<()>) -> String {
    use crate::generation::indent::IndentConfig;
    let mut buf = Vec::new();
    {
        let mut w = IndentedWriter::new(&mut buf, IndentConfig::Space(4));
        f(&mut w).unwrap();
    }
    String::from_utf8(buf).unwrap()
}

#[test]
fn write_serialize_value_emits_a_primitive_call() {
    let cfg = make_config(&[]);
    let out = render(|w| write_serialize_value(w, "output", &Format::Str, &cfg));
    insta::assert_snapshot!(out, @"try serializer.serialize_str(value: output)");
}

#[test]
fn write_serialize_value_emits_a_method_call_for_a_named_type() {
    use crate::reflection::format::QualifiedTypeName;
    let cfg = make_config(&[]);
    let format = Format::TypeName(QualifiedTypeName::root("HttpResult".to_string()));
    let out = render(|w| write_serialize_value(w, "output", &format, &cfg));
    insta::assert_snapshot!(out, @"try output.serialize(serializer: serializer)");
}

#[test]
fn write_serialize_value_emits_a_helper_call_for_a_container() {
    let cfg = make_config(&[]);
    let format = Format::Seq(Box::new(Format::U8));
    let out = render(|w| write_serialize_value(w, "output", &format, &cfg));
    insta::assert_snapshot!(out, @"
    try serializeArray(value: output, serializer: serializer) { item, serializer in
        try serializer.serialize_u8(value: item)
    }
    ");
}
