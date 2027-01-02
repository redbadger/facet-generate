//! Constructors of [`Code`] values for TypeScript.
//!
//! A hole of [`code!`](crate::generation::code::code) inserts only [`Code`].
//! Each function here returns a name, a type or other text as the emitter writes
//! it, so the output of a plugin agrees with the generated code. To get the text
//! of a value, use [`Code::as_str`] or [`Code::into_string`].
//!
//! A field has three spellings, and each one is correct only in its own place:
//!
//! | Function | Place | `default` | `with-dash` |
//! |---|---|---|---|
//! | [`property_key`] | a declaration or an object literal | `default` | `"with-dash"` |
//! | [`member`] | an access | `value.default` | `value["with-dash"]` |
//! | [`param_name`] | a parameter or a `const` | `default_` | `with_dash` |

use super::{doc::write_doc, emitter::write_type, naming};
use crate::{
    generation::{CodeGeneratorConfig, code::Code},
    reflection::format::Format,
};

/// Returns the TypeScript name of the type `name`, as the emitter declares it: `name`
/// without a change. The emitter doesn't escape the name of a type, so this
/// function doesn't either.
pub fn type_name(name: &str) -> Code {
    Code::raw(name)
}

/// Returns the key of the property `name` in a class declaration or an object
/// literal. The key has quotes if `name` is not an identifier.
///
/// The key of `__proto__` is `["__proto__"]`, because `__proto__: value` in an
/// object literal sets the prototype and does not make a property.
pub fn property_key(name: &str) -> Code {
    Code::raw(naming::property_key(name))
}

/// Returns the property `name` of the expression `owner`: `owner.name`, or
/// `owner["with-dash"]` if `name` is not an identifier.
pub fn member(owner: &Code, name: &str) -> Code {
    Code::raw(naming::member(owner.as_str(), name))
}

/// Returns the name that the emitter gives to a constructor parameter or a
/// `const` for the field `name`.
///
/// A reserved word is not a legal name there and can't be quoted, so it gets a `_`
/// at the end (`default` becomes `default_`). Each character that an identifier
/// can't hold becomes `_` (`with-dash` becomes `with_dash`).
///
/// The name of the property and the name in the serialized data do not change. So
/// use a parameter with another name in an assignment such as
/// `this.default = default_;`, or in an object entry such as `default: default_`.
/// [`is_reserved_word`](super::is_reserved_word) tells whether a name is a
/// reserved word.
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::typescript;
///
/// assert_eq!(typescript::code::param_name("default").as_str(), "default_");
/// assert_eq!(typescript::code::param_name("with-dash").as_str(), "with_dash");
/// ```
pub fn param_name(name: &str) -> Code {
    Code::raw(naming::binding(name))
}

/// Returns a TypeScript string literal that holds `value`, with its quotes.
///
/// It escapes `"`, `\` and control characters, so TypeScript reads `value`
/// back without a change.
pub fn string_literal(value: &str) -> Code {
    Code::raw(naming::string_literal(value))
}

/// Returns the TypeScript type expression that the emitter writes for a property
/// of the type `format`, such as `int32`, `Seq<str>`, `Optional<Foo>` or
/// `Map<str,Bar>`. For a type in another namespace, it is a name such as
/// `Other.Child`.
///
/// The type names in `format` must be in the emitter's spelling. A format from
/// [`EmitContext`](crate::generation::plugin::EmitContext) already is. If a
/// name comes from elsewhere, give it to [`requalify`](super::requalify) first.
///
/// `config` gives the names of the types that the module declares. If one of them
/// has the name of a global, such as `Map`, the global is written with
/// `globalThis`.
#[expect(
    clippy::missing_panics_doc,
    reason = "the emitter fails only on I/O, and writing to a Vec cannot fail"
)]
pub fn render_type(format: &Format, config: &CodeGeneratorConfig) -> Code {
    Code::from_writer(|w| write_type(w, format, config)).expect("writing to a Vec cannot fail")
}

/// Returns a `TSDoc` and `JSDoc` comment that holds `lines`.
///
/// Give it one string for each line of the doc, for example the lines of a Rust
/// `///` comment. The emitter writes each doc comment in the same form.
///
/// Trailing whitespace is trimmed from each line, and blank lines at the start
/// and at the end are removed. If no text remains, the result is empty, so a hole
/// that is alone on its line then removes the line.
///
/// A doc of one line becomes `/** Text. */`. A longer doc has `/**` and `*/` on
/// their own lines, and each line of text starts with ` * `.
///
/// Each `*/` in the text becomes `*\/`, so the text can't close the comment.
/// TypeScript block comments do not nest, so `/*` does not change.
///
/// Rustdoc links are also rewritten, because the Rust items to which they point
/// do not exist in the generated code. A link to a Rust item, for example
/// ``[`Value`](crate::Value)`` or ``[`Value`]``, becomes its text, `` `Value` ``.
/// Each reference definition line, for example ``[`Value`]: crate::Value``, is
/// removed. A link to a URL becomes an inline Markdown link, `[text](url)`. Code
/// spans and fenced code blocks are not changed.
#[expect(clippy::missing_panics_doc, reason = "a write to a `Vec` cannot fail")]
pub fn doc<S: AsRef<str>>(lines: &[S]) -> Code {
    Code::from_writer(|w| write_doc(w, lines)).expect("writing to a Vec cannot fail")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generation::code::code;

    #[test]
    fn a_type_has_the_name_that_the_emitter_declares() {
        let name = type_name("Event");
        assert_eq!(code! { class $name {} }.as_str(), "class Event {}");
    }

    #[test]
    fn a_field_has_a_spelling_for_each_place() {
        let owner = Code::raw("value");
        for (name, expected) in [
            ("a", "const a = value.a; ({ a: a })"),
            (
                "default",
                "const default_ = value.default; ({ default: default_ })",
            ),
            (
                "with-dash",
                r#"const with_dash = value["with-dash"]; ({ "with-dash": with_dash })"#,
            ),
        ] {
            let (key, value, local) = (property_key(name), member(&owner, name), param_name(name));
            assert_eq!(
                code! { const $local = $value; ({ $key: $local }) }.as_str(),
                expected
            );
        }
    }

    #[test]
    fn each_value_is_escaped() {
        let doc = doc(&["Ends */ here."]);
        let literal = string_literal("a \"b\"\n");
        let ty = render_type(
            &Format::Option(Box::new(Format::Str)),
            &CodeGeneratorConfig::new("test".to_string()),
        );
        assert_eq!(
            code! { $doc f($literal as $ty) }.as_str(),
            r#"/** Ends *\/ here. */ f("a \"b\"\n" as Optional<str>)"#
        );
    }
}
