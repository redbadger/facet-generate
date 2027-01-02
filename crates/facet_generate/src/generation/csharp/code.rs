//! Constructors of [`Code`] values for C#.
//!
//! A hole of [`code!`](crate::generation::code::code) inserts only [`Code`].
//! Each function here returns a name, a type or other text as the emitter writes
//! it, so the output of a plugin agrees with the generated code. To get the text
//! of a value, use [`Code::as_str`] or [`Code::into_string`].

use super::{doc::write_doc, emitter::render_type_hiding, naming};
use crate::{
    generation::{CodeGeneratorConfig, code::Code},
    reflection::format::Format,
};

/// Returns the C# name of the type that has the Rust name `name`, as the
/// emitter declares it.
///
/// The C# name is `name` in `UpperCamelCase`. Give the name as the registry
/// has it, which is the name after a `#[facet(rename = "...")]`. A plugin
/// can use this function to refer to a type that the emitter declares.
///
/// The result does not include a namespace. To refer to a type of another
/// namespace, use [`requalify_format`](super::requalify_format) or
/// [`CSharpConfig::requalify_format`](super::CSharpConfig::requalify_format),
/// then [`render_type`].
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::csharp;
///
/// assert_eq!(csharp::code::type_name("my_effect").as_str(), "MyEffect");
/// assert_eq!(csharp::code::type_name("Event").as_str(), "Event");
/// ```
pub fn type_name(name: &str) -> Code {
    Code::raw(naming::type_case(name))
}

/// Returns the C# namespace of the module that has the dotted name
/// `module`, as the emitter declares it.
///
/// Each segment of `module` is in `UpperCamelCase`. Give the module name of
/// the module that the generator writes, which
/// [`CodeGeneratorConfig::module_name`](crate::generation::CodeGeneratorConfig::module_name)
/// returns.
///
/// This function does not read the mappings of
/// [`CSharpConfig::external_namespace`](super::CSharpConfig::external_namespace).
/// The generator does not write a module in a mapped namespace, so the mappings
/// do not change the namespace of a module that it writes. To refer to a type of
/// another namespace, use
/// [`CSharpConfig::requalify_format`](super::CSharpConfig::requalify_format),
/// which applies the mappings, then [`render_type`].
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::csharp;
///
/// assert_eq!(csharp::code::namespace_name("example.shared").as_str(), "Example.Shared");
/// assert_eq!(csharp::code::namespace_name("my_app").as_str(), "MyApp");
/// ```
pub fn namespace_name(module: &str) -> Code {
    Code::raw(naming::namespace_name(module))
}

/// Returns the C# name of the nested record for the variant `variant` of
/// the enum `enum_name`, as the emitter declares it.
///
/// Give both names as the registry has them. The emitter writes a record for
/// each variant of an enum that has a variant with data. The record name is
/// `variant` in `UpperCamelCase`. C# does not let a nested type have the name
/// of the type that holds it (CS0542). Thus, if the record name is the
/// [`type_name`] of the enum, the record name gets a trailing underscore.
///
/// An enum with unit variants only is a C# `enum`, not a record hierarchy. For
/// the names of its members, use [`enum_member_name`].
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::csharp;
///
/// assert_eq!(csharp::code::variant_record_name("Event", "Clicked").as_str(), "Clicked");
/// assert_eq!(csharp::code::variant_record_name("Event", "Event").as_str(), "Event_");
/// assert_eq!(csharp::code::variant_record_name("my_event", "MyEvent").as_str(), "MyEvent_");
/// ```
pub fn variant_record_name(enum_name: &str, variant: &str) -> Code {
    Code::raw(naming::variant_record_name(enum_name, variant))
}

/// Returns the C# name of the property for the member `member` of the
/// variant `variant` of the enum `enum_name`, as the emitter declares it.
///
/// Give each name as the registry has it. The member of a variant is one of
/// these:
///
/// - `"value"` for the payload of a newtype variant.
/// - `"field0"`, `"field1"` and so on for the fields of a tuple variant.
/// - The field name for a field of a struct variant.
///
/// The property name is `member` in `UpperCamelCase`. C# does not let a
/// member have the name of the type that holds it (CS0542). Thus, if the
/// property name is the [`variant_record_name`], the property name gets a
/// trailing underscore.
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::csharp;
///
/// assert_eq!(csharp::code::variant_property_name("Effect", "Http", "value").as_str(), "Value");
/// assert_eq!(csharp::code::variant_property_name("Effect", "Value", "value").as_str(), "Value_");
/// assert_eq!(csharp::code::variant_property_name("Event", "Moved", "field0").as_str(), "Field0");
/// ```
pub fn variant_property_name(enum_name: &str, variant: &str, member: &str) -> Code {
    Code::raw(naming::variant_property_name(enum_name, variant, member))
}

/// Returns the C# name of the member for the variant `variant` of a unit enum:
/// `variant` in `UpperCamelCase`.
pub fn enum_member_name(variant: &str) -> Code {
    Code::raw(naming::enum_member_name(variant))
}

/// Returns `identifier`, with an `@` before it if it is a reserved C# keyword.
///
/// The `@` does not change the spelling of the identifier, and it lets a keyword
/// be used in a declaration and in a reference. Contextual keywords do not get
/// it, because they are valid names for a local or a parameter.
///
/// Use it for the name of each parameter and each local that a plugin makes from
/// the name of a field or a variant.
///
/// Use it for a name that is already a valid identifier in the correct case.
/// It doesn't replace a character that an identifier can't hold.
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::csharp;
///
/// assert_eq!(csharp::code::escape_identifier("class").as_str(), "@class");
/// assert_eq!(csharp::code::escape_identifier("value").as_str(), "value");
/// ```
pub fn escape_identifier(identifier: &str) -> Code {
    Code::raw(naming::RULES.escape(identifier))
}

/// Returns a C# string literal that holds `value`, with its quotes.
///
/// It escapes `"`, `\`, control characters, U+2028 and U+2029, so C# reads
/// `value` back without a change. The literal is not an interpolated string.
pub fn string_literal(value: &str) -> Code {
    Code::raw(super::string_literal(value))
}

/// Returns the C# type expression that the emitter writes for a property of the
/// type `format`, such as `int`, `ObservableCollection<string>`, `Foo?` or
/// `Dictionary<string, Bar>`. For a type in the namespace `other` of the root
/// package `Example`, it is a name such as `Example.Other.Child`.
///
/// The type names in `format` must be in the emitter's spelling, which
/// has the root package before each other namespace. A format from
/// [`EmitContext`](crate::generation::plugin::EmitContext) already is. If a
/// name comes from elsewhere, give it to [`requalify`](super::requalify) first.
/// Without that, `Named("other")/Child` becomes `Other.Child`.
///
/// `config` gives the names of the types that the module declares. If one of them
/// has the name of a builtin type, such as `HashSet` or `Dictionary`, the builtin
/// type is written with its `global::` qualified name.
pub fn render_type(format: &Format, config: &CodeGeneratorConfig) -> Code {
    Code::raw(render_type_hiding(format, config, &[]))
}

/// Returns an XML doc comment that holds `lines`.
///
/// Give it one string for each line of the doc, for example the lines of a Rust
/// `///` comment. The emitter writes each doc comment in the same form.
///
/// Trailing whitespace is trimmed from each line, and blank lines at the start
/// and at the end are removed. If no text remains, the result is empty, so a hole
/// that is alone on its line then removes the line.
///
/// The text is in a `<summary>` element, in `///` lines. A blank line becomes
/// `///`. The characters `&`, `<` and `>` in the text are escaped, so the text
/// can't break the XML.
///
/// Rustdoc links are also rewritten, because the Rust items to which they point
/// do not exist in the generated code. A link to a Rust item, for example
/// ``[`Value`](crate::Value)`` or ``[`Value`]``, becomes its text, `` `Value` ``.
/// Each reference definition line, for example ``[`Value`]: crate::Value``, is
/// removed. A link to a URL becomes `text (url)`, because a C# doc
/// comment does not use Markdown.
/// Code spans and fenced code blocks are not changed.
///
/// C# ends a `///` comment at each of its line terminators. So a new `///` line
/// starts at each line terminator in a line, also in a fenced code block. The
/// line terminators are a carriage return (CR), a line feed (LF), CR LF, NEXT
/// LINE (U+0085), LINE SEPARATOR (U+2028) and PARAGRAPH SEPARATOR (U+2029).
#[expect(clippy::missing_panics_doc, reason = "a write to a `Vec` cannot fail")]
pub fn doc<S: AsRef<str>>(lines: &[S]) -> Code {
    Code::from_writer(|w| write_doc(w, lines)).expect("writing to a Vec cannot fail")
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
