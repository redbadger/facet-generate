//! Constructors of [`Code`] values for C#.
//!
//! A hole of [`code!`](crate::generation::code::code) inserts only [`Code`].
//! Each function here has the name of the helper that it wraps, or a similar
//! name, and returns the result of the helper as `Code`.
//!
//! This module is hidden, and it does not follow semver. See
//! [`generation::code`](crate::generation::code).

use super::naming;
use crate::{
    generation::{CodeGeneratorConfig, code::Code},
    reflection::format::Format,
};

/// The C# name of the type that has the Rust name `name`, from
/// [`csharp::type_name`](super::type_name).
#[must_use]
pub fn type_name(name: &str) -> Code {
    Code::raw(super::type_name(name))
}

/// The C# namespace of the module that has the dotted name `module`, from
/// [`csharp::namespace_name`](super::namespace_name).
#[must_use]
pub fn namespace_name(module: &str) -> Code {
    Code::raw(super::namespace_name(module))
}

/// The C# name of the record for the variant `variant` of the enum
/// `enum_name`, from [`csharp::variant_record_name`](super::variant_record_name).
#[must_use]
pub fn variant_record_name(enum_name: &str, variant: &str) -> Code {
    Code::raw(super::variant_record_name(enum_name, variant))
}

/// The C# name of the property for the member `member` of the variant `variant`
/// of the enum `enum_name`, from
/// [`csharp::variant_property_name`](super::variant_property_name).
#[must_use]
pub fn variant_property_name(enum_name: &str, variant: &str, member: &str) -> Code {
    Code::raw(super::variant_property_name(enum_name, variant, member))
}

/// The C# name of the member for the variant `variant` of a unit enum: `variant`
/// in `UpperCamelCase`.
#[must_use]
pub fn enum_member_name(variant: &str) -> Code {
    Code::raw(naming::enum_member_name(variant))
}

/// `identifier`, with an `@` before it if it is a reserved C# keyword, from
/// [`csharp::escape_identifier`](super::escape_identifier).
///
/// Use it for a name that is already a valid identifier in the correct case.
/// It doesn't replace a character that an identifier can't hold.
#[must_use]
pub fn escape_identifier(identifier: &str) -> Code {
    Code::raw(super::escape_identifier(identifier))
}

/// A C# string literal that holds `value`, with its quotes.
///
/// It escapes `"`, `\`, control characters, U+2028 and U+2029, so C# reads
/// `value` back without a change. The literal is not an interpolated string.
#[must_use]
pub fn string_literal(value: &str) -> Code {
    Code::raw(super::string_literal(value))
}

/// The C# type expression for `format`, from
/// [`csharp::render_type`](super::render_type). The type names in `format`
/// must be in the emitter's spelling.
#[must_use]
pub fn render_type(format: &Format, config: &CodeGeneratorConfig) -> Code {
    Code::raw(super::render_type(format, config))
}

/// An XML doc comment that holds `lines`, from
/// [`csharp::write_doc`](super::write_doc). It is empty if `lines` has no
/// text, so a hole that is alone on its line then removes the line.
#[must_use]
pub fn doc<S: AsRef<str>>(lines: &[S]) -> Code {
    Code::from_writer(|w| super::write_doc(w, lines)).expect("writing to a Vec cannot fail")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generation::code::code;

    #[test]
    fn a_variant_has_the_name_that_the_emitter_declares() {
        let record = variant_record_name("Event", "Event");
        let property = variant_property_name("Effect", "Value", "value");
        let member = enum_member_name("on_hold");
        assert_eq!(
            code! { $record, $property, $member }.as_str(),
            "Event_, Value_, OnHold"
        );
    }

    #[test]
    fn a_local_is_escaped_and_a_type_is_rendered() {
        let namespace = namespace_name("example.shared");
        let ty = render_type(
            &Format::Option(Box::new(Format::Str)),
            &CodeGeneratorConfig::new("test".to_string()),
        );
        let local = escape_identifier("event");
        assert_eq!(
            code! { $namespace.Send($ty $local) }.as_str(),
            "Example.Shared.Send(string? @event)"
        );
    }

    #[test]
    fn a_string_literal_is_escaped() {
        let literal = string_literal("a \"b\" \\ \n\u{1} \u{2028}");
        assert_eq!(
            code! { var a = $literal; }.as_str(),
            r#"var a = "a \"b\" \\ \n\u0001 \u2028";"#
        );
    }

    #[test]
    fn a_name_is_in_upper_camel_case_and_a_doc_is_indented() {
        let doc_a = doc(&["One <T>.", "", "Two."]);
        let doc_b = doc::<&str>(&[]);
        let name = type_name("my_record");
        let code = code! {
            class A {
                $doc_a
                record $name;
                $doc_b
                record B;
            }
        };
        assert_eq!(
            code.as_str(),
            "\
class A {
    /// <summary>
    /// One &lt;T&gt;.
    ///
    /// Two.
    /// </summary>
    record MyRecord;
    record B;
}"
        );
    }
}
