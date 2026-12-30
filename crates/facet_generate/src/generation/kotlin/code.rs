//! Constructors of [`Code`] values for Kotlin.
//!
//! A hole of [`code!`](crate::generation::code::code) inserts only [`Code`].
//! Each function here has the name of the helper that it wraps, or a similar
//! name, and returns the result of the helper as `Code`.
//!
//! This module is hidden, and it does not follow semver. See
//! [`generation::code`](crate::generation::code).

use crate::{
    generation::{CodeGeneratorConfig, code::Code},
    reflection::format::Format,
};

/// The Kotlin name of the type `name`, as the emitter declares it: `name` without
/// a change. The emitter doesn't escape the name of a type, so this function
/// doesn't either.
#[must_use]
pub fn type_name(name: &str) -> Code {
    Code::raw(name)
}

/// The Kotlin constant for the variant `variant_name` of an `enum class`, from
/// [`kotlin::enum_constant_name`](super::enum_constant_name).
#[must_use]
pub fn enum_constant_name(variant_name: &str) -> Code {
    Code::raw(super::enum_constant_name(variant_name))
}

/// The Kotlin class for the variant `variant_name` of the `sealed interface`
/// `enum_name`, from
/// [`kotlin::nested_variant_class_name`](super::nested_variant_class_name).
#[must_use]
pub fn nested_variant_class_name(enum_name: &str, variant_name: &str) -> Code {
    Code::raw(super::nested_variant_class_name(enum_name, variant_name))
}

/// The Kotlin property name of the field `name`, from
/// [`kotlin::field_name`](super::field_name).
#[must_use]
pub fn field_name(name: &str) -> Code {
    Code::raw(super::field_name(name))
}

/// `identifier`, in backticks if it is a Kotlin hard keyword, from
/// [`kotlin::escape_identifier`](super::escape_identifier).
///
/// Use it for a name that is already a valid identifier in the correct case.
/// It doesn't replace a character that an identifier can't hold.
#[must_use]
pub fn escape_identifier(identifier: &str) -> Code {
    Code::raw(super::escape_identifier(identifier))
}

/// A Kotlin string literal that holds `value`, with its quotes.
///
/// It escapes `"`, `\`, `$` and control characters, so Kotlin reads `value`
/// back without a change.
#[must_use]
pub fn string_literal(value: &str) -> Code {
    Code::raw(super::string_literal(value))
}

/// The Kotlin type expression for `format`, from
/// [`kotlin::render_type`](super::render_type). The type names in `format`
/// must be in the emitter's spelling.
#[must_use]
pub fn render_type(format: &Format, config: &CodeGeneratorConfig) -> Code {
    Code::raw(super::render_type(format, config))
}

/// A `KDoc` comment that holds `lines`, from
/// [`kotlin::write_doc`](super::write_doc). It is empty if `lines` has no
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
    fn each_value_is_escaped() {
        let field = field_name("in");
        let name = escape_identifier("object");
        let literal = string_literal("a \"$b\"\n");
        let ty = render_type(
            &Format::Option(Box::new(Format::Str)),
            &CodeGeneratorConfig::new("test".to_string()),
        );
        assert_eq!(
            code! { $name.f($field as $ty, $literal) }.as_str(),
            r#"`object`.f(`in` as String?, "a \"\$b\"\n")"#
        );
    }

    #[test]
    fn a_type_and_a_variant_have_the_names_that_the_emitter_declares() {
        let name = type_name("Effect");
        let constant = enum_constant_name("on-hold");
        let class = nested_variant_class_name("Effect", "Effect");
        assert_eq!(
            code! { $name.$constant, $name.$class }.as_str(),
            "Effect.ON_HOLD, Effect.Effect_"
        );
    }

    #[test]
    fn a_doc_gets_the_indentation_of_its_line() {
        let doc_a = doc(&["One.", "", "Ends */ here."]);
        let doc_b = doc::<&str>(&[]);
        let class = code! {
            class A {
                $doc_a
                val a: Int
                $doc_b
                val b: Int
            }
        };
        assert_eq!(
            class.as_str(),
            r"class A {
    /**
     * One.
     *
     * Ends *\/ here.
     */
    val a: Int
    val b: Int
}"
        );
    }
}
