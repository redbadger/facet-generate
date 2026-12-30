//! Constructors of [`Code`] values for Swift.
//!
//! A hole of [`code!`](crate::generation::code::code) inserts only [`Code`].
//! Each function here has the name of the helper that it wraps, or a similar
//! name, and returns the result of the helper as `Code`.
//!
//! This module is hidden, and it does not follow semver. See
//! [`generation::code`](crate::generation::code).

use heck::ToLowerCamelCase as _;

use crate::{
    generation::{CodeGeneratorConfig, code::Code},
    reflection::format::Format,
};

/// The Swift name of the type `name`, as the emitter declares it: `name` without
/// a change. The emitter doesn't escape the name of a type, so this function
/// doesn't either.
#[must_use]
pub fn type_name(name: &str) -> Code {
    Code::raw(name)
}

/// The Swift property name of the field `name`, from
/// [`swift::field_name`](super::field_name).
#[must_use]
pub fn field_name(name: &str) -> Code {
    Code::raw(super::field_name(name))
}

/// The Swift `case` name of the enum variant `variant_name`, from
/// [`swift::case_name`](super::case_name).
#[must_use]
pub fn case_name(variant_name: &str) -> Code {
    Code::raw(super::case_name(variant_name))
}

/// The label of the argument for the field `name`, in a call.
///
/// It is [`field_name`] without backticks, because a keyword does not need them
/// as a label, and Swift warns about them.
#[must_use]
pub fn argument_label(name: &str) -> Code {
    Code::raw(name.to_lower_camel_case())
}

/// `identifier`, in backticks if it is a Swift keyword, from
/// [`swift::escape_identifier`](super::escape_identifier).
///
/// Use it for a name that is already a valid identifier in the correct case.
/// It doesn't replace a character that an identifier can't hold.
#[must_use]
pub fn escape_identifier(identifier: &str) -> Code {
    Code::raw(super::escape_identifier(identifier))
}

/// A Swift string literal that holds `value`, with its quotes.
///
/// It escapes `"`, `\` and control characters, so Swift reads `value` back
/// without a change. A `\(name)` in `value` is not an interpolation.
#[must_use]
pub fn string_literal(value: &str) -> Code {
    Code::raw(super::string_literal(value))
}

/// The Swift type expression for `format`, from
/// [`swift::render_type`](super::render_type). The type names in `format`
/// must be in the emitter's spelling.
///
/// # Panics
///
/// Panics if Swift can't express `format`, as `swift::render_type` does.
#[must_use]
pub fn render_type(format: &Format, config: &CodeGeneratorConfig) -> Code {
    Code::raw(super::render_type(format, config))
}

/// A `///` comment that holds `lines`, from
/// [`swift::write_doc`](super::write_doc). It is empty if `lines` has no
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
    fn a_label_has_no_backticks() {
        let name = type_name("Event");
        let (label, field) = (argument_label("in"), field_name("in"));
        assert_eq!(code! { $name($label: $field) }.as_str(), "Event(in: `in`)");
    }

    #[test]
    fn a_local_is_escaped_and_a_type_is_rendered() {
        let local = escape_identifier("default");
        let ty = render_type(
            &Format::Option(Box::new(Format::Str)),
            &CodeGeneratorConfig::new("test".to_string()),
        );
        assert_eq!(
            code! { let $local: $ty = nil }.as_str(),
            "let `default`: String? = nil"
        );
    }

    #[test]
    fn a_string_literal_is_escaped() {
        let literal = string_literal("a \"b\" \\ \n\u{1} \\(name)");
        assert_eq!(
            code! { let a = $literal }.as_str(),
            r#"let a = "a \"b\" \\ \n\u{1} \\(name)""#
        );
    }

    #[test]
    fn each_name_is_escaped_and_each_doc_is_indented() {
        let doc_a = doc(&["One.", "", "Two."]);
        let doc_b = doc::<&str>(&[]);
        let name = case_name("Default");
        let field = field_name("in");
        let code = code! {
            enum A {
                $doc_a
                case $name($field: Int32)
                $doc_b
                case b
            }
        };
        assert_eq!(
            code.as_str(),
            "\
enum A {
    /// One.
    ///
    /// Two.
    case `default`(`in`: Int32)
    case b
}"
        );
    }
}
