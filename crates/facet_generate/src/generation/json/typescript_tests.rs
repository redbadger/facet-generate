//! Unit tests for the TypeScript JSON plugin. They cover the parts that the
//! emitter snapshots do not show: the imports, the runtime files, the module
//! items and the map and object keys.

use super::*;
use crate::generation::{Feature, hook_probe::module_items_source};

fn make_config(features: &[Feature]) -> CodeGeneratorConfig {
    CodeGeneratorConfig::new("test".to_string()).with_features(features.iter().copied())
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
/// module items.
#[test]
fn module_items_emit_nothing() {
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
    assert_eq!(module_items_source::<TypeScript>(&JsonPlugin, &all), "");
}

#[test]
fn map_keys_are_written_as_strings() {
    let config = make_config(&[]);
    let codec = Codec { config: &config };
    let key = code! { k };
    assert_eq!(codec.write_key(&Format::Str, &key, 0).as_str(), "k");
    assert_eq!(codec.write_key(&Format::U128, &key, 0).as_str(), "`${k}`");
    assert_eq!(codec.write_key(&Format::Bool, &key, 0).as_str(), "`${k}`");
    let name = Format::TypeName(QualifiedTypeName::root("Key".to_string()));
    assert_eq!(
        codec.write_key(&name, &key, 0).as_str(),
        "$json.writeKey(Key.toJson(k))"
    );
}

#[test]
fn map_keys_are_read_from_strings() {
    let config = make_config(&[]);
    let codec = Codec { config: &config };
    let key = code! { k };
    assert_eq!(codec.read_key(&Format::Str, &key, 0).as_str(), "k");
    assert_eq!(
        codec.read_key(&Format::I64, &key, 0).as_str(),
        "$json.readI64($json.keyLiteral(k))"
    );
    let name = Format::TypeName(QualifiedTypeName::root("Key".to_string()));
    assert_eq!(
        codec.read_key(&name, &key, 0).as_str(),
        "$json.readKey(k, Key.fromJson)"
    );
}

#[test]
fn a_field_named_proto_is_an_own_property() {
    assert_eq!(json_key("__proto__").as_str(), r#"["__proto__"]"#);
    assert_eq!(json_key("with-dash").as_str(), r#""with-dash""#);
}
