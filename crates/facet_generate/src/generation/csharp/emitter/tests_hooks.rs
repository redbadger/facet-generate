//! Tests of what the emitter does with the output of a plugin's hooks.

use facet::Facet;

use super::*;
use crate::{emit, generation::hook_probe::HookProbe, reflect};

#[derive(Facet)]
struct Point {
    x: i32,
}

#[derive(Facet)]
struct Unit;

#[derive(Facet)]
struct Empty {}

#[derive(Facet)]
#[repr(C)]
#[expect(dead_code, reason = "the payload only has to exist for reflection")]
enum Shape {
    Empty,
    Round(u32),
}

#[derive(Facet)]
#[repr(C)]
#[expect(dead_code, reason = "the variants only have to exist for reflection")]
enum Color {
    Red,
}

fn point(probe: HookProbe) -> String {
    emit!(Point as CSharp with probe).unwrap()
}

#[test]
fn a_missing_final_newline_is_added() {
    insta::assert_snapshot!(point(HookProbe::body("a\nb")), @"

    public partial class Point : ObservableObject {
        [ObservableProperty]
        public required partial int X { get; set; }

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
    insta::assert_snapshot!(emit!(Point, Shape as CSharp with HookProbe::default()).unwrap(), @"

    public partial class Point : ObservableObject {
        [ObservableProperty]
        public required partial int X { get; set; }
    }

    public abstract record Shape {
        public sealed record Empty() : Shape;

        public sealed record Round(uint Value) : Shape;
    }
    ");
    for probe in HookProbe::BLANK {
        assert_eq!(
            emit!(Point, Shape as CSharp with probe).unwrap(),
            emit!(Point, Shape as CSharp with HookProbe::default()).unwrap(),
            "{probe:?}"
        );
    }
}

#[test]
fn the_output_of_each_plugin_is_separate() {
    let emit = |first, second| {
        let (first, second) = (HookProbe::body(first), HookProbe::body(second));
        emit!(Point as CSharp with first, second).unwrap()
    };
    assert_eq!(emit("a", "b"), emit("a\n", "b\n"));
    assert_eq!(emit("a\n", "\n\n"), point(HookProbe::body("a\n")));
    assert_eq!(emit("\n\n", "a\n"), point(HookProbe::body("a\n")));
}

#[test]
fn a_class_body_has_the_output_of_every_plugin() {
    let actual = emit!(Point as CSharp with
        HookProbe::body("a"),
        HookProbe::body("b"),
        HookProbe::body(" \n\n"),
        HookProbe::body("c"),
    )
    .unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class Point : ObservableObject {
        [ObservableProperty]
        public required partial int X { get; set; }

        a

        b

        c
    }
    ");
}

/// A plugin does not have to say that it returns a body (#239).
#[test]
fn a_class_and_a_record_have_a_body_if_one_plugin_returns_one() {
    insta::assert_snapshot!(
        emit!(Point, Unit, Empty as CSharp with HookProbe::body("a")).unwrap(),
        @"

    public sealed record Empty {
        a
    }

    public partial class Point : ObservableObject {
        [ObservableProperty]
        public required partial int X { get; set; }

        a
    }

    public sealed record Unit {
        a
    }
    "
    );
}

/// The emitter writes a body only if it is not empty.
#[test]
fn a_class_and_a_record_have_no_body_if_no_plugin_returns_one() {
    for probe in HookProbe::BLANK {
        assert_eq!(
            emit!(Point, Shape, Unit, Empty as CSharp with probe, probe).unwrap(),
            emit!(Point, Shape, Unit, Empty as CSharp).unwrap(),
            "{probe:?}"
        );
    }
}

/// A body that has only whitespace doesn't get a blank line.
#[test]
fn a_blank_line_comes_before_each_output_in_an_abstract_record() {
    let actual = emit!(Shape as CSharp with
        HookProbe::body("a"),
        HookProbe::body(" \n\n"),
        HookProbe::body("b"),
    )
    .unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record Shape {
        public sealed record Empty() : Shape;

        public sealed record Round(uint Value) : Shape;

        a

        b
    }
    ");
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
    let lang = CSharp::new(&config, &registry).with_plugin(Arc::new(probe));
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
fn an_empty_annotation_is_ignored() {
    let emit = |annotations| {
        let probe = HookProbe {
            annotations,
            ..HookProbe::default()
        };
        emit!(Point, Color as CSharp with probe).unwrap()
    };
    assert_eq!(emit(&[""]), emit(&[]));
    assert_eq!(emit(&["", "[A]", ""]), emit(&["[A]"]));
    insta::assert_snapshot!(emit(&["[A]"]), @"

    [A]
    public enum Color {
        Red
    }

    [A]
    public partial class Point : ObservableObject {
        [A]
        [ObservableProperty]
        public required partial int X { get; set; }
    }
    ");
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
