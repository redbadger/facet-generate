//! Constructors of [`Code`] values for TypeScript.
//!
//! A hole of [`code!`](crate::generation::code::code) inserts only [`Code`].
//! Each function here has the name of the helper that it wraps, or a similar
//! name, and returns the result of the helper as `Code`.
//!
//! This module is hidden, and it does not follow semver. See
//! [`generation::code`](crate::generation::code).
//!
//! A field has three spellings, and each one is correct only in its own place:
//!
//! | Function | Place | `default` | `with-dash` |
//! |---|---|---|---|
//! | [`property_key`] | a declaration or an object literal | `default` | `"with-dash"` |
//! | [`member`] | an access | `value.default` | `value["with-dash"]` |
//! | [`param_name`] | a parameter or a `const` | `default_` | `with_dash` |

use super::naming;
use crate::{
    generation::{CodeGeneratorConfig, code::Code},
    reflection::format::Format,
};

/// The TypeScript name of the type `name`, as the emitter declares it: `name` without
/// a change. The emitter doesn't escape the name of a type, so this function
/// doesn't either.
#[must_use]
pub fn type_name(name: &str) -> Code {
    Code::raw(name)
}

/// The key of the property `name` in a class declaration or an object
/// literal. The key has quotes if `name` is not an identifier.
///
/// The key of `__proto__` is `["__proto__"]`, because `__proto__: value` in an
/// object literal sets the prototype and does not make a property.
#[must_use]
pub fn property_key(name: &str) -> Code {
    Code::raw(naming::property_key(name))
}

/// The property `name` of the expression `owner`: `owner.name`, or
/// `owner["with-dash"]` if `name` is not an identifier.
#[must_use]
pub fn member(owner: &Code, name: &str) -> Code {
    Code::raw(naming::member(owner.as_str(), name))
}

/// The name of a parameter or a `const` for the field `name`, from
/// [`typescript::param_name`](super::param_name).
#[must_use]
pub fn param_name(name: &str) -> Code {
    Code::raw(super::param_name(name))
}

/// A TypeScript string literal that holds `value`, with its quotes.
///
/// It escapes `"`, `\` and control characters, so TypeScript reads `value`
/// back without a change.
#[must_use]
pub fn string_literal(value: &str) -> Code {
    Code::raw(naming::string_literal(value))
}

/// The TypeScript type expression for `format`, from
/// [`typescript::render_type`](super::render_type). The type names in
/// `format` must be in the emitter's spelling.
#[must_use]
pub fn render_type(format: &Format, config: &CodeGeneratorConfig) -> Code {
    Code::raw(super::render_type(format, config))
}

/// A doc comment that holds `lines`, from
/// [`typescript::write_doc`](super::write_doc). It is empty if `lines` has no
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
