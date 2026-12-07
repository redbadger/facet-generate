//! Unit tests for the TypeScript JSON plugin. They cover the parts that the
//! emitter snapshots do not show: the imports, the runtime files, the module
//! helpers and the map and object keys.

use std::collections::BTreeSet;

use super::*;
use crate::generation::{Feature, indent::IndentConfig};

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

#[test]
fn imports_the_runtime_under_a_name_nothing_generated_can_shadow() {
    let plugin = &JsonPlugin as &dyn EmitterPlugin<TypeScript>;
    assert_eq!(
        plugin.imports(&make_config(&[])),
        [r#"import * as $json from "./serde/json";"#]
    );
}

#[test]
fn installs_only_the_json_runtime() {
    let plugin = &JsonPlugin as &dyn EmitterPlugin<TypeScript>;
    let paths: Vec<_> = plugin
        .runtime_files()
        .into_iter()
        .map(|f| f.relative_path)
        .collect();
    assert_eq!(paths, ["serde/json.ts"]);
}

/// The emitter declares the `Uuid` alias (#191), so the plugin has no
/// module helpers.
#[test]
fn module_helpers_emit_nothing() {
    let plugin = &JsonPlugin as &dyn EmitterPlugin<TypeScript>;
    let all = make_config(&[
        Feature::ListOfT,
        Feature::OptionOfT,
        Feature::SetOfT,
        Feature::MapOfT,
        Feature::TupleArray,
        Feature::BigInt,
        Feature::Bytes,
        Feature::Uuid,
    ]);
    assert_eq!(render(|w| plugin.module_helpers(w, &all)), "");
}

#[test]
fn map_keys_are_written_as_strings() {
    let config = make_config(&[]);
    let codec = Codec { config: &config };
    assert_eq!(codec.write_key(&Format::Str, "k", 0), "k");
    assert_eq!(codec.write_key(&Format::U128, "k", 0), "`${k}`");
    assert_eq!(codec.write_key(&Format::Bool, "k", 0), "`${k}`");
    let name = Format::TypeName(QualifiedTypeName::root("Key".to_string()));
    assert_eq!(
        codec.write_key(&name, "k", 0),
        "$json.writeKey(Key.toJson(k))"
    );
}

#[test]
fn map_keys_are_read_from_strings() {
    let config = make_config(&[]);
    let codec = Codec { config: &config };
    assert_eq!(codec.read_key(&Format::Str, "k", 0), "k");
    assert_eq!(
        codec.read_key(&Format::I64, "k", 0),
        "$json.readI64($json.keyLiteral(k))"
    );
    let name = Format::TypeName(QualifiedTypeName::root("Key".to_string()));
    assert_eq!(
        codec.read_key(&name, "k", 0),
        "$json.readKey(k, Key.fromJson)"
    );
}

#[test]
fn a_field_named_proto_is_an_own_property() {
    assert_eq!(json_key("__proto__"), r#"["__proto__"]"#);
    assert_eq!(json_key("with-dash"), r#""with-dash""#);
}
