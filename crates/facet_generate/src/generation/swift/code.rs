//! Constructors of [`Code`] values for Swift.
//!
//! A hole of [`code!`](crate::generation::code::code) inserts only [`Code`].
//! Each function here returns a name, a type or other text as the emitter writes
//! it, so the output of a plugin agrees with the generated code. To get the text
//! of a value, use [`Code::as_str`] or [`Code::into_string`].

use heck::ToLowerCamelCase as _;

use super::{doc::write_doc, emitter::type_text, naming};
use crate::{
    generation::{CodeGeneratorConfig, code::Code},
    reflection::format::Format,
};

/// Returns the Swift name of the type `name`, as the emitter declares it: `name`
/// without a change. The emitter doesn't escape the name of a type, so this
/// function doesn't either.
pub fn type_name(name: &str) -> Code {
    Code::raw(name)
}

/// Returns the Swift property name that the emitter gives to a struct field, a
/// field of a struct variant, or a member of a tuple or a newtype.
///
/// The name is in `lowerCamelCase` (`not_found` becomes `notFound`). A Swift
/// keyword is escaped with backticks (`default` becomes `` `default` ``).
///
/// Use it for each property access and each binding that a plugin makes from the
/// name of a field. For the label of an argument in a call, use
/// [`argument_label`].
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::swift;
///
/// assert_eq!(swift::code::field_name("not_found").as_str(), "notFound");
/// assert_eq!(swift::code::field_name("default").as_str(), "`default`");
/// ```
pub fn field_name(name: &str) -> Code {
    Code::raw(naming::field_identifier(name))
}

/// Returns the Swift `case` name that the emitter gives to the enum variant
/// `variant_name`.
///
/// The name is in `lowerCamelCase` (`NotFound` becomes `notFound`). A Swift
/// keyword is escaped with backticks (`Default` becomes `` `default` ``).
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::swift;
///
/// assert_eq!(swift::code::case_name("NotFound").as_str(), "notFound");
/// assert_eq!(swift::code::case_name("Default").as_str(), "`default`");
/// ```
pub fn case_name(variant_name: &str) -> Code {
    Code::raw(naming::case_identifier(variant_name))
}

/// Returns the label of the argument for the field `name`, in a call.
///
/// It is [`field_name`] without backticks, because a keyword does not need them
/// as a label, and Swift warns about them.
pub fn argument_label(name: &str) -> Code {
    Code::raw(name.to_lower_camel_case())
}

/// Returns `identifier`, in backticks if it is a Swift keyword.
///
/// Backticks only quote the identifier and do not change its spelling. So an
/// escaped name and the bare name are the same, except in the source text. An
/// identifier that already has backticks is returned without a change.
///
/// Use it for a name that is already a valid identifier in the correct case.
/// It doesn't replace a character that an identifier can't hold.
pub fn escape_identifier(identifier: &str) -> Code {
    Code::raw(naming::RULES.escape(identifier))
}

/// Returns a Swift string literal that holds `value`, with its quotes.
///
/// It escapes `"`, `\` and control characters, so Swift reads `value` back
/// without a change. A `\(name)` in `value` is not an interpolation.
pub fn string_literal(value: &str) -> Code {
    Code::raw(super::string_literal(value))
}

/// Returns the Swift type expression that the emitter writes for a property of
/// the type `format`, such as `Int32`, `[String]`, `Foo?` or `[String: Bar]`. For
/// a type in another namespace, it is a name such as `Other.Child`.
///
/// The type names in `format` must be in the emitter's spelling. A format from
/// [`EmitContext`](crate::generation::plugin::EmitContext) already is. If a
/// name comes from elsewhere, give it to [`requalify`](super::requalify) first.
///
/// `config` gives the name of the current module, which decides whether the name
/// of a type in a namespace is qualified.
///
/// # Panics
///
/// Panics if Swift can't express `format`. This is a `Set` whose element type
/// does not conform to `Hashable`, such as a native tuple or `()`, or a `Map`
/// with such a key type. The installer and the generator reject the same formats
/// with an error, so a hook never gets one from the registry.
pub fn render_type(format: &Format, config: &CodeGeneratorConfig) -> Code {
    // Only the generator decides which types conform to `Hashable`, so each
    // named type counts as one that does.
    let ty = type_text(format, config, &|_| true);
    Code::raw(ty.expect("Swift type expression is not renderable"))
}

/// Returns a Swift `///` doc comment that holds `lines`.
///
/// Give it one string for each line of the doc, for example the lines of a Rust
/// `///` comment. The emitter writes each doc comment in the same form.
///
/// Trailing whitespace is trimmed from each line, and blank lines at the start
/// and at the end are removed. If no text remains, the result is empty, so a hole
/// that is alone on its line then removes the line.
///
/// Each line of text starts with `/// `. A blank line becomes `///`. A line
/// comment does not have an end marker, so the text doesn't need escapes.
///
/// Rustdoc links are also rewritten, because the Rust items to which they point
/// do not exist in the generated code. A link to a Rust item, for example
/// ``[`Value`](crate::Value)`` or ``[`Value`]``, becomes its text, `` `Value` ``.
/// Each reference definition line, for example ``[`Value`]: crate::Value``, is
/// removed. A link to a URL becomes an inline Markdown link, `[text](url)`. Code
/// spans and fenced code blocks are not changed.
///
/// Swift ends a `///` comment at each of its line terminators. So a new `///`
/// line starts at each line terminator in a line, also in a fenced code block.
/// The line terminators are a carriage return (CR), a line feed (LF) and CR LF.
#[expect(clippy::missing_panics_doc, reason = "a write to a `Vec` cannot fail")]
pub fn doc<S: AsRef<str>>(lines: &[S]) -> Code {
    Code::from_writer(|w| write_doc(w, lines)).expect("writing to a Vec cannot fail")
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
