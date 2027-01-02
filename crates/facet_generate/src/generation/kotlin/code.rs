//! Constructors of [`Code`] values for Kotlin.
//!
//! A hole of [`code!`](crate::generation::code::code) inserts only [`Code`].
//! Each function here returns a name, a type or other text as the emitter writes
//! it, so the output of a plugin agrees with the generated code. To get the text
//! of a value, use [`Code::as_str`] or [`Code::into_string`].

use super::{doc::write_doc, emitter::write_type, naming};
use crate::{
    generation::{CodeGeneratorConfig, code::Code},
    reflection::format::Format,
};

/// Returns the Kotlin name of the type `name`, as the emitter declares it: `name`
/// without a change. The emitter doesn't escape the name of a type, so this
/// function doesn't either.
pub fn type_name(name: &str) -> Code {
    Code::raw(name)
}

/// Returns the name of the constant that the emitter generates for the variant
/// `variant_name` of an `enum class`, which is an enum with unit variants only.
///
/// The name is in upper case. Each character that an identifier can't hold
/// becomes `_`, and a digit at the start gets a `_` before it. The name of the
/// variant in the serialized data does not change.
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::kotlin;
///
/// assert_eq!(kotlin::code::enum_constant_name("Active").as_str(), "ACTIVE");
/// assert_eq!(kotlin::code::enum_constant_name("on-hold").as_str(), "ON_HOLD");
/// ```
pub fn enum_constant_name(variant_name: &str) -> Code {
    Code::raw(naming::constant_identifier(variant_name))
}

/// Returns the name of the nested `data class` or `data object` that the emitter
/// generates for the variant `variant_name` of the `sealed interface`
/// `enum_name`. Give both names as the registry has them.
///
/// The emitter writes a `sealed interface` for an enum that has a variant with
/// data. From outside the interface, the class is `Parent.Variant`.
///
/// The name is `variant_name`, with these changes:
///
/// - Each character that an identifier can't hold becomes `_`.
/// - A digit at the start gets a `_` before it.
/// - A Kotlin hard keyword is escaped with backticks.
/// - A variant with the name of its enum gets a `_` at the end. Without it, the
///   class hides the interface that it implements.
///
/// The name of the variant in the serialized data does not change.
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::kotlin::code::variant_class_name;
///
/// let class = |variant| variant_class_name("Effect", variant).into_string();
/// assert_eq!(class("NotFound"), "NotFound");
/// assert_eq!(class("on-hold"), "on_hold");
/// assert_eq!(class("Effect"), "Effect_");
/// ```
pub fn variant_class_name(enum_name: &str, variant_name: &str) -> Code {
    Code::raw(naming::class_identifier(enum_name, variant_name))
}

/// Returns the Kotlin property name that the emitter gives to a struct field, a
/// field of a struct variant, or a member of a tuple or a newtype.
///
/// The name is in `lowerCamelCase` (`not_found` becomes `notFound`). A Kotlin
/// hard keyword is escaped with backticks (`in` becomes `` `in` ``). A soft
/// keyword is not escaped, and neither are the names `value` and `field0`, which
/// the emitter gives to members without a name. If the name starts with a digit,
/// it gets a `_` before it (`2nd` becomes `_2nd`).
///
/// Use it for each property access, each local binding and each constructor
/// argument that a plugin makes from the name of a field.
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::kotlin;
///
/// assert_eq!(kotlin::code::field_name("not_found").as_str(), "notFound");
/// assert_eq!(kotlin::code::field_name("in").as_str(), "`in`");
/// ```
pub fn field_name(name: &str) -> Code {
    Code::raw(naming::field_identifier(name))
}

/// Returns `identifier`, in backticks if it is a Kotlin hard keyword.
///
/// Backticks only quote the identifier and do not change its spelling. So the
/// name in the serialized data, such as a `@SerialName` or a JSON key, is the
/// bare name. An identifier that already has backticks is returned without a
/// change.
///
/// Use it for a name that is already a valid identifier in the correct case.
/// It doesn't replace a character that an identifier can't hold.
pub fn escape_identifier(identifier: &str) -> Code {
    Code::raw(naming::RULES.escape(identifier))
}

/// Returns a Kotlin string literal that holds `value`, with its quotes.
///
/// It escapes `"`, `\`, `$` and control characters, so Kotlin reads `value`
/// back without a change.
pub fn string_literal(value: &str) -> Code {
    Code::raw(super::string_literal(value))
}

/// Returns the Kotlin type expression that the emitter writes for a property of
/// the type `format`, such as `Int`, `List<String>`, `Foo?` or
/// `Map<String, Bar>`. For a type in the namespace `other` of the root package
/// `com.example`, it is a name such as `com.example.other.Child`.
///
/// The type names in `format` must be in the emitter's spelling, which is a full
/// package path. A format from
/// [`EmitContext`](crate::generation::plugin::EmitContext) already is. If a
/// name comes from elsewhere, give it to [`requalify`](super::requalify) first.
/// Without that, `Named("other")/Child` becomes `other.Child`.
///
/// `config` gives the names of the types that the module declares. If one of them
/// has the name of a builtin type, such as `Set`, the builtin type is written with
/// its package.
#[expect(
    clippy::missing_panics_doc,
    reason = "the emitter fails only on I/O, and writing to a Vec cannot fail"
)]
pub fn render_type(format: &Format, config: &CodeGeneratorConfig) -> Code {
    Code::from_writer(|w| write_type(w, format, config)).expect("writing to a Vec cannot fail")
}

/// Returns a `KDoc` comment that holds `lines`.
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
/// Because Kotlin block comments nest, each `*/` in the text becomes `*\/`, and
/// each `/*` becomes `/\*`. So the text can't close the comment or open a new one.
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
        let class = variant_class_name("Effect", "Effect");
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
