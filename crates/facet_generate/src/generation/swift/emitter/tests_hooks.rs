//! Tests of what the emitter does with the output of a plugin's hooks.

use facet::Facet;

use super::*;
use crate::{emit, generation::hook_probe::HookProbe, reflect};

#[derive(Facet)]
struct Point {
    x: i32,
}

#[derive(Facet)]
#[repr(C)]
#[expect(dead_code, reason = "the payload only has to exist for reflection")]
enum Shape {
    Empty,
    Round(u32),
}

fn point(probe: HookProbe) -> String {
    emit!(Point as Swift with probe).unwrap()
}

#[test]
fn a_missing_final_newline_is_added() {
    insta::assert_snapshot!(point(HookProbe::body("a\nb")), @"

    public struct Point: Hashable, Equatable, Sendable {
        public var x: Int32

        public init(x: Int32) {
            self.x = x
        }
        a
        b
    }
    ");
    assert_eq!(
        point(HookProbe::body("a\nb")),
        point(HookProbe::body("a\nb\n"))
    );
}

#[test]
fn a_body_that_has_only_whitespace_is_ignored() {
    insta::assert_snapshot!(emit!(Point, Shape as Swift with HookProbe::default()).unwrap(), @"

    public struct Point: Hashable, Equatable, Sendable {
        public var x: Int32

        public init(x: Int32) {
            self.x = x
        }
    }

    indirect public enum Shape: Hashable, Equatable, Sendable {
        case empty
        case round(UInt32)
    }
    ");
    for probe in HookProbe::BLANK {
        assert_eq!(
            emit!(Point, Shape as Swift with probe).unwrap(),
            emit!(Point, Shape as Swift with HookProbe::default()).unwrap(),
            "{probe:?}"
        );
    }
}

#[test]
fn the_output_of_each_plugin_is_separate() {
    let emit = |first, second| {
        let (first, second) = (HookProbe::body(first), HookProbe::body(second));
        emit!(Point as Swift with first, second).unwrap()
    };
    assert_eq!(emit("a", "b"), emit("a\n", "b\n"));
    assert_eq!(emit("a\n", "\n\n"), point(HookProbe::body("a\n")));
    assert_eq!(emit("\n\n", "a\n"), point(HookProbe::body("a\n")));
}

/// A line that has only spaces can be in a multi-line string literal.
#[test]
fn a_line_that_has_only_spaces_keeps_them() {
    let actual = point(HookProbe::body("a\n    \n  \n\nb\n"));
    assert!(
        actual.contains("\n    a\n        \n      \n\n    b\n}"),
        "{actual}"
    );
}

#[test]
fn a_type_with_an_error_is_not_written() {
    let registry = reflect!(Point).unwrap();
    let config = CodeGeneratorConfig::new("test".to_string());
    let probe = HookProbe {
        error: Some("no body"),
        ..HookProbe::body("a\n")
    };
    let lang = Swift::new(&config, &registry).with_plugin(Arc::new(probe));
    let mut out = Vec::new();
    let mut w = crate::generation::indent::IndentedWriter::new(&mut out, config.indent());
    let (name, format) = registry.first_key_value().unwrap();

    let error = Container::from((name, format))
        .write(&mut w, &lang)
        .unwrap_err();

    assert_eq!(error.to_string(), "no body");
    assert_eq!(out, b"");
}

#[test]
fn an_empty_conformance_is_ignored() {
    let emit = |conformances| {
        point(HookProbe {
            conformances,
            ..HookProbe::default()
        })
    };
    assert_eq!(emit(&[""]), emit(&[]));
    assert_eq!(emit(&["", "A", "", "B"]), emit(&["A", "B"]));
    assert!(emit(&["A", "B"]).contains(", A, B {\n"));
}
