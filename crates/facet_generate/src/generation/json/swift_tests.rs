//! Unit tests for the Swift JSON plugin. They cover the parts that the
//! emitter snapshots do not show: the imports, the runtime files, the
//! predicates and the literals.

use super::*;
use crate::generation::{CodeGeneratorConfig, Feature};
use std::collections::BTreeSet;

fn make_config(features: &[Feature]) -> CodeGeneratorConfig {
    let mut cfg = CodeGeneratorConfig::new("com.example".to_string());
    cfg.features = features.iter().copied().collect::<BTreeSet<_>>();
    cfg
}

#[test]
fn imports_serde() {
    let plugin = &JsonPlugin as &dyn EmitterPlugin<Swift>;
    assert_eq!(plugin.imports(&make_config(&[])), vec!["Serde"]);
    // The emitter imports `Foundation` for `UUID` (#191).
    assert_eq!(
        plugin.imports(&make_config(&[Feature::Uuid])),
        vec!["Serde"]
    );
}

#[test]
fn runtime_files_are_the_json_subset_of_serde() {
    let plugin = &JsonPlugin as &dyn EmitterPlugin<Swift>;
    let paths: Vec<_> = plugin
        .runtime_files()
        .into_iter()
        .map(|f| f.relative_path)
        .collect();
    assert_eq!(
        paths,
        [
            "Sources/Serde/Indirect.swift",
            "Sources/Serde/Int128.swift",
            "Sources/Serde/UInt128.swift",
            "Sources/Serde/JsonCoding.swift",
        ]
    );
}

#[test]
fn conforms_to_codable() {
    use crate::generation::Container;
    use crate::reflection::format::{Doc, QualifiedTypeName};

    let plugin = &JsonPlugin as &dyn EmitterPlugin<Swift>;
    let config = CodeGeneratorConfig::new("test".to_string());
    let name = QualifiedTypeName::root("Foo".to_string());
    let format = ContainerFormat::UnitStruct(Doc::default());
    let container = Container {
        name: &name,
        format: &format,
    };
    let ctx = EmitContext::top_level(&container, &config);
    assert!(plugin.has_type_body(&ctx));
    assert_eq!(plugin.type_conformances(&ctx), vec!["Codable"]);
}

#[test]
fn literals_are_escaped() {
    assert_eq!(string_literal(r#"a"b\c"#), r#""a\"b\\c""#);
    assert_eq!(string_literal("a\u{1}b\u{7f}"), r#""a\u{1}b\u{7f}""#);
    // A Swift string literal can contain LINE SEPARATOR and PARAGRAPH SEPARATOR.
    assert_eq!(
        string_literal("a\u{2028}b\u{2029}"),
        "\"a\u{2028}b\u{2029}\""
    );
}
