//! C# reserved words.
//!
//! Source: learn.microsoft.com — C# reference → Keywords. Contextual keywords
//! are intentionally omitted: the generated identifiers that need escaping are
//! method locals and parameters, where those words are valid unescaped.

use std::{borrow::Cow, sync::LazyLock};

use heck::{ToLowerCamelCase, ToUpperCamelCase};
use regex::Regex;

use crate::{
    generation::{
        collision::{TypeName, VariantName},
        config::CodeGeneratorConfig,
        naming::{
            EscapeStyle, ForbiddenNames, FormatBoundNames, IdentifierCheck, NamingRules, Owner,
            distinct_variants, qualify,
        },
        shape::Shape,
    },
    reflection::format::{Format, Named, Namespace, QualifiedTypeName, VariantFormat},
};

/// C# keywords, sorted.
pub(crate) const KEYWORDS: &[&str] = &[
    "abstract",
    "as",
    "base",
    "bool",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "checked",
    "class",
    "const",
    "continue",
    "decimal",
    "default",
    "delegate",
    "do",
    "double",
    "else",
    "enum",
    "event",
    "explicit",
    "extern",
    "false",
    "finally",
    "fixed",
    "float",
    "for",
    "foreach",
    "goto",
    "if",
    "implicit",
    "in",
    "int",
    "interface",
    "internal",
    "is",
    "lock",
    "long",
    "namespace",
    "new",
    "null",
    "object",
    "operator",
    "out",
    "override",
    "params",
    "private",
    "protected",
    "public",
    "readonly",
    "ref",
    "return",
    "sbyte",
    "sealed",
    "short",
    "sizeof",
    "stackalloc",
    "static",
    "string",
    "struct",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "uint",
    "ulong",
    "unchecked",
    "unsafe",
    "ushort",
    "using",
    "virtual",
    "void",
    "volatile",
    "while",
];

/// The runtime type installed even when no codec plugin is active.
pub(crate) const CORE_UNIT: &str = "Facet.Runtime.Serde.Unit";

/// CLR identities of the common C# runtime types supplied by codec plugins.
pub(crate) const SERDE_RUNTIME_TYPES: &[&str] = &[
    "Facet.Runtime.Serde.DeserializationError",
    "Facet.Runtime.Serde.IDeserializer",
    "Facet.Runtime.Serde.ISerializer",
    "Facet.Runtime.Serde.SerializationError",
    CORE_UNIT,
];

/// Plain identifier characters from C# specification section 6.4.3, excluding
/// source escapes and formatting characters (which change identifier identity).
/// See the [C# identifier rules](https://learn.microsoft.com/dotnet/csharp/language-reference/language-specification/lexical-structure#643-identifiers).
pub(crate) fn plain_identifier(name: &str) -> bool {
    static IDENTIFIER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\A@?[_\p{L}\p{Nl}][\p{L}\p{Nl}\p{Mn}\p{Mc}\p{Nd}\p{Pc}]*\z")
            .expect("valid plain C# identifier pattern")
    });
    IDENTIFIER.is_match(name)
}

/// A plain CLR type identifier, optionally carrying generic metadata arity.
pub(crate) fn plain_type_identifier(name: &str) -> bool {
    match name.split_once('`') {
        Some((name, arity)) => {
            plain_identifier(name)
                && arity
                    .parse::<u32>()
                    .is_ok_and(|count| count > 0 && count.to_string() == arity)
        }
        None => plain_identifier(name),
    }
}

/// A full CLR name, including namespace, generic arity and nested types.
pub(crate) fn plain_clr_type_name(name: &str) -> bool {
    let (namespace, types) = name
        .rsplit_once('.')
        .map_or((None, name), |(namespace, types)| (Some(namespace), types));
    namespace.is_none_or(|namespace| namespace.split('.').all(plain_identifier))
        && types.split('+').all(plain_type_identifier)
}

/// Types the emitter writes bare through a `using` directive, and the fully
/// qualified form to use instead when the module declares a type of the same
/// name. Sorted by the bare name.
///
/// A declaration in the generated namespace outranks a `using`-imported type,
/// so `HashSet<string>` in a namespace that also declares a `HashSet` record
/// would resolve to the record. Lower-case keyword types (`int`, `string`, …)
/// cannot be shadowed and are not listed.
pub(crate) const QUALIFIED: &[(&str, &str)] = &[
    (
        "Dictionary",
        "global::System.Collections.Generic.Dictionary",
    ),
    ("Guid", "global::System.Guid"),
    ("HashSet", "global::System.Collections.Generic.HashSet"),
    ("Int128", "global::System.Int128"),
    (
        "ObservableCollection",
        "global::System.Collections.ObjectModel.ObservableCollection",
    ),
    (
        "StructuralEquality",
        "global::Facet.Runtime.Serde.StructuralEquality",
    ),
    ("UInt128", "global::System.UInt128"),
    ("Unit", "global::Facet.Runtime.Serde.Unit"),
];

/// The formats each entry of [`QUALIFIED`] is written for, so a registry that
/// has none of them never writes that builtin. Sorted by the bare name.
///
/// A namespace named after a builtin cannot be qualified around, as a type
/// can: it is a member of the root package's namespace, which every generated
/// module is nested in, so the installer rejects it when the registry has a
/// format that writes the builtin bare.
pub(crate) const QUALIFIED_FORMATS: FormatBoundNames = &[
    ("Dictionary", |format| matches!(format, Format::Map { .. })),
    ("Guid", |format| matches!(format, Format::Uuid)),
    ("HashSet", |format| matches!(format, Format::Set(_))),
    ("Int128", |format| matches!(format, Format::I128)),
    ("ObservableCollection", |format| {
        matches!(format, Format::Seq(_))
    }),
    // A variant record or a set or map that the runtime makes compares these
    // formats with `StructuralEquality`. The check visits every nested
    // format, so an option or a tuple that holds one is found too, as
    // `needs_deep_equality` finds it.
    ("StructuralEquality", |format| {
        matches!(
            format,
            Format::Bytes
                | Format::Seq(_)
                | Format::Set(_)
                | Format::Map { .. }
                | Format::TupleArray { .. }
        )
    }),
    ("UInt128", |format| matches!(format, Format::U128)),
    ("Unit", |format| match format {
        Format::Unit => true,
        Format::Tuple(formats) => formats.is_empty(),
        _ => false,
    }),
];

/// Type names the generated module already uses for something else, with the
/// clause that names what each collides with. Sorted by name.
pub(crate) const FORBIDDEN_TYPES: ForbiddenNames = &[
    (
        "BincodeDeserializer",
        "the runtime type `Facet.Runtime.Bincode.BincodeDeserializer`",
    ),
    (
        "BincodeSerializer",
        "the runtime type `Facet.Runtime.Bincode.BincodeSerializer`",
    ),
    ("CharSerde", "the generated `CharSerde` helper class"),
    (
        "DeserializationError",
        "the runtime type `Facet.Runtime.Serde.DeserializationError`",
    ),
    ("Enum", "the .NET base type `System.Enum`"),
    ("Facet", "the `Facet` root namespace"),
    (
        "FacetHelpers",
        "the runtime type `Facet.Runtime.Bincode.FacetHelpers`",
    ),
    (
        "IDeserializer",
        "the runtime interface `Facet.Runtime.Serde.IDeserializer`",
    ),
    (
        "IFacetDeserializable",
        "the runtime interface `Facet.Runtime.Bincode.IFacetDeserializable`",
    ),
    (
        "IFacetSerializable",
        "the runtime interface `Facet.Runtime.Bincode.IFacetSerializable`",
    ),
    (
        "ISerializer",
        "the runtime interface `Facet.Runtime.Serde.ISerializer`",
    ),
    (
        "JsonCharConverter",
        "the generated `JsonCharConverter` converter",
    ),
    (
        "JsonConverter",
        "the `System.Text.Json.Serialization.JsonConverter` attribute",
    ),
    (
        "JsonDerivedType",
        "the `System.Text.Json.Serialization.JsonDerivedType` attribute",
    ),
    (
        "JsonPolymorphic",
        "the `System.Text.Json.Serialization.JsonPolymorphic` attribute",
    ),
    (
        "JsonPropertyName",
        "the `System.Text.Json.Serialization.JsonPropertyName` attribute",
    ),
    (
        "JsonSerde",
        "the runtime type `Facet.Runtime.Json.JsonSerde`",
    ),
    (
        "JsonStringEnumConverter",
        "the `System.Text.Json.Serialization.JsonStringEnumConverter` converter",
    ),
    ("Object", "the .NET base type `System.Object`"),
    (
        "ObservableObject",
        "the `CommunityToolkit.Mvvm.ComponentModel.ObservableObject` base class",
    ),
    (
        "ObservableProperty",
        "the `CommunityToolkit.Mvvm.ComponentModel.ObservableProperty` attribute",
    ),
    (
        "SerializationError",
        "the runtime type `Facet.Runtime.Serde.SerializationError`",
    ),
    ("String", "the .NET type `System.String`"),
    ("System", "the `System` root namespace"),
    ("Task", "the .NET type `System.Threading.Tasks.Task`"),
    (
        "UuidSerde",
        "the runtime type `Facet.Runtime.Serde.UuidSerde`",
    ),
];

/// The entries of [`FORBIDDEN_TYPES`] that the generated code declares only
/// for a field of a particular format: the helper classes of a `char`. A
/// module with no such field doesn't declare them, so a type of that name
/// only collides where one exists. Sorted by name.
pub(crate) const FORMAT_BOUND_TYPES: FormatBoundNames =
    &[("CharSerde", is_char), ("JsonCharConverter", is_char)];

const fn is_char(format: &Format) -> bool {
    matches!(format, Format::Char)
}

/// Property names the generated code cannot accommodate, with the clause
/// explaining why. Sorted by name.
pub(crate) const FORBIDDEN_MEMBERS: ForbiddenNames = &[
    (
        "Deserializer",
        "yields a `deserializer` local that shadows the parameter of the generated Deserialize method",
    ),
    ("Equals", "hides an inherited member of every C# object"),
    (
        "GetHashCode",
        "hides an inherited member of every C# object",
    ),
    ("GetType", "hides an inherited member of every C# object"),
    (
        "Serializer",
        "yields a `serializer` local that shadows the parameter of the generated Serialize method",
    ),
    ("ToString", "hides an inherited member of every C# object"),
];

fn type_case(name: &str) -> String {
    name.to_upper_camel_case()
}

fn member_case(name: &str) -> String {
    name.to_upper_camel_case()
}

/// The owner of two names in the error of the identifier check: the type, or
/// the variant of the enum, each with its namespace.
fn identifier_owner(name: &QualifiedTypeName, variant: Option<&str>) -> String {
    match variant {
        None => TypeName(name).to_string(),
        Some(variant) => VariantName(name, variant).to_string(),
    }
}

/// The parts of the identifier check that are C#'s.
pub(crate) const IDENTIFIERS: IdentifierCheck = IdentifierCheck {
    owner: identifier_owner,
    field: "the property ",
    unit_variant: "the enum member ",
    variant: "the record ",
    variants: distinct_variants,
};

/// The naming rules for this language.
pub(crate) const RULES: NamingRules = NamingRules {
    language: "C#",
    reserved_words: KEYWORDS,
    escape_style: EscapeStyle::AtPrefix,
    forbidden_types: FORBIDDEN_TYPES,
    forbidden_members: FORBIDDEN_MEMBERS,
    format_bound_types: FORMAT_BOUND_TYPES,
    type_case,
    member_case,
    member_identifier,
    variant_identifier,
    variants_are_types: true,
    numbered_components_forbidden: false,
    leading_digit_forbidden: true,
};

/// Returns `true` if a type whose `UpperCamelCase` name is `name` is in scope
/// in the module: one it declares, or a ROOT type, which a namespaced module
/// sees because its namespace is nested inside the root module's.
pub(crate) fn shadows(name: &str, config: &CodeGeneratorConfig) -> bool {
    config
        .declared_type_names()
        .iter()
        .chain(
            config
                .registry_type_names()
                .iter()
                .filter(|declared| declared.namespace == Namespace::Root)
                .map(|declared| &declared.name),
        )
        .any(|declared| declared.to_upper_camel_case() == name)
}

/// The C# spelling of the dotted module name or namespace `name`, as the
/// emitter declares and qualifies it: each segment in `UpperCamelCase`.
pub(crate) fn namespace_name(name: &str) -> String {
    name.split('.')
        .map(str::to_upper_camel_case)
        .collect::<Vec<_>>()
        .join(".")
}

/// `name`, a type of `namespace` as the emitter writes it, spelled through
/// `global::` so no member of an enclosing type can hide it. A bare name is a
/// type of the module's own namespace; any other is already written from the
/// root package.
pub(crate) fn global_name(
    name: &str,
    namespace: &Namespace,
    config: &CodeGeneratorConfig,
) -> String {
    if name.starts_with("global::") {
        return name.to_string();
    }
    match namespace {
        Namespace::Root => {
            format!("global::{}.{name}", namespace_name(config.module_name()))
        }
        Namespace::Named(_) => format!("global::{name}"),
    }
}

/// The C# name of the property for the member `member` of `owner`: of the
/// class for a struct (see [`property_name`]), or of the record for a variant
/// (see [`variant_record_name`]).
fn member_identifier(owner: Owner<'_>, member: &str) -> String {
    match owner {
        Owner::Container(name) => property_name(name, member),
        Owner::Variant(enum_name, variant) => {
            property_in(&variant_record_name(enum_name, variant), member)
        }
    }
}

/// An enum whose variants are all unit variants is a C# `enum`, and each
/// variant is a member of it (see [`enum_member_name`]). Any other enum is a
/// record hierarchy, and each variant is a nested record (see
/// [`variant_record_name`]).
fn variant_identifier(enum_name: &str, variant: &str, all_unit: bool) -> String {
    if all_unit {
        enum_member_name(variant)
    } else {
        variant_record_name(enum_name, variant)
    }
}

/// The C# name of the property for the member `member` of the type `owner`,
/// where both are Rust names: `member` in `UpperCamelCase`.
///
/// C# forbids a member named like its enclosing type (CS0542), so a property
/// named like its type takes a trailing underscore. `struct Keys { keys }`
/// becomes `Keys.Keys_` (redbadger/facet-generate#268), and the variant
/// `Presence { presence }` becomes `Presence(uint Presence_)`
/// (redbadger/facet-generate#193). The new name can be the same as the
/// name of another property: in `struct Keys { keys, keys_ }`, both fields
/// become `Keys_`. The generator rejects such a struct with
/// [`check_member_names`](super::emitter::check_member_names)
/// (redbadger/facet-generate#272).
pub(crate) fn property_name(owner: &str, member: &str) -> String {
    property_in(&type_case(owner), member)
}

/// The C# name of the property for the member `member` in the C# type
/// `type_name`: `member` in `UpperCamelCase`, with a trailing underscore when
/// that is `type_name`.
fn property_in(type_name: &str, member: &str) -> String {
    let property = member_case(member);
    if property == type_name {
        format!("{property}_")
    } else {
        property
    }
}

/// The C# name of the nested record for the variant `variant` of the data enum
/// `enum_name`, where both are Rust names: `variant` in `UpperCamelCase`.
///
/// C# forbids a nested type named like its enclosing type (CS0542), so a
/// variant named like its enum takes a trailing underscore. The variant
/// `Event(u32)` of `enum Event` becomes the record `Event.Event_`
/// (redbadger/facet-generate#270). The new name can be the same as the name
/// of another variant: in `enum Event { Event, Event_ }`, both variants become
/// `Event_`. The generator rejects such an enum with
/// [`check_member_names`](super::emitter::check_member_names).
///
/// A unit enum is a C# `enum`, which can have a member named like the enum.
/// Use [`enum_member_name`] for its members.
pub(crate) fn variant_record_name(enum_name: &str, variant: &str) -> String {
    let record = type_case(variant);
    if record == type_case(enum_name) {
        format!("{record}_")
    } else {
        record
    }
}

/// The C# name of the member for the variant `variant` of a unit enum, where
/// `variant` is a Rust name: `variant` in `UpperCamelCase`.
///
/// A unit enum is a C# `enum`, which can have a member named like the enum, so
/// the name gets no trailing underscore. Two variants can get the same name:
/// in `enum Color { Color, Color_ }`, both variants become `Color`. The
/// generator rejects such an enum with
/// [`check_member_names`](super::emitter::check_member_names)
/// (redbadger/facet-generate#282).
pub(crate) fn enum_member_name(variant: &str) -> String {
    member_case(variant)
}

/// The field that backs the `[ObservableProperty]` for the member `member` of
/// the class `owner`: `_` and `member` in `lowerCamelCase`. The MVVM toolkit
/// names the property from it, so where [`property_name`] adds a trailing
/// underscore, the field has one too: `_keys_` makes `Keys_`.
pub(crate) fn backing_field(owner: &str, member: &str) -> String {
    let field = member.to_lower_camel_case();
    if property_name(owner, member) == member_case(member) {
        format!("_{field}")
    } else {
        format!("_{field}_")
    }
}

/// The C# properties of the class for a struct `owner` with `fields`, by
/// [`property_name`].
pub(crate) fn struct_properties(owner: &str, fields: &[Named<Format>]) -> Vec<String> {
    fields
        .iter()
        .map(|field| RULES.member_identifier(Owner::Container(owner), &field.name))
        .collect()
}

/// Render a requalified name, preserving the exact spelling of an explicit
/// external CLR namespace. Other namespaces follow the generated casing.
pub(crate) fn format_qualified_type_name(name: &QualifiedTypeName) -> String {
    let type_name = name.name.to_upper_camel_case();
    match &name.namespace {
        Namespace::Root => type_name,
        Namespace::Named(namespace) => {
            let namespace = if namespace.starts_with("global::") {
                namespace.clone()
            } else {
                namespace_name(namespace)
            };
            format!("{namespace}.{type_name}")
        }
    }
}

/// The positional properties of the record for `variant` of the data enum
/// `enum_name`: `Value` for a newtype, `Field0`, `Field1`, … for a tuple, and
/// the fields for a struct.
///
/// A property named like its record takes a trailing underscore, as with
/// [`property_name`]. The record is named by [`variant_record_name`], so in
/// `enum Holder { Holder { holder: u32 } }` the record is `Holder_` and the
/// property is `Holder`.
pub(crate) fn variant_properties<'a>(
    enum_name: &str,
    variant: &'a Named<VariantFormat>,
) -> Vec<(String, &'a Format)> {
    let owner = Owner::Variant(enum_name, &variant.name);
    let Some(shape) = Shape::of_variant(&variant.value) else {
        unreachable!("placeholders should not get this far")
    };
    shape
        .member_refs()
        .into_iter()
        .map(|(member, format)| (RULES.member_identifier(owner, &member), format))
        .collect()
}

/// The C# spelling of the builtin type `name`: fully qualified with
/// `global::` when a declaration in the generated namespace shadows it, and
/// bare otherwise.
pub(crate) fn builtin<'a>(name: &'a str, config: &CodeGeneratorConfig) -> Cow<'a, str> {
    qualify(name, QUALIFIED, |n| shadows(n, config))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_tables_are_sorted_for_binary_search() {
        assert!(
            QUALIFIED.windows(2).all(|w| w[0].0 < w[1].0),
            "QUALIFIED must be sorted by the bare name"
        );
        assert!(
            FORBIDDEN_TYPES.windows(2).all(|w| w[0].0 < w[1].0),
            "FORBIDDEN_TYPES must be sorted by name"
        );
        assert!(
            FORBIDDEN_MEMBERS.windows(2).all(|w| w[0].0 < w[1].0),
            "FORBIDDEN_MEMBERS must be sorted by name"
        );
        assert!(
            FORMAT_BOUND_TYPES.windows(2).all(|w| w[0].0 < w[1].0),
            "FORMAT_BOUND_TYPES must be sorted by name"
        );
    }

    #[test]
    fn every_format_bound_type_is_also_forbidden() {
        for (name, _) in FORMAT_BOUND_TYPES {
            assert!(
                FORBIDDEN_TYPES
                    .binary_search_by_key(name, |(n, _)| *n)
                    .is_ok(),
                "`{name}` is format-bound but not in FORBIDDEN_TYPES"
            );
        }
    }

    #[test]
    fn every_qualified_builtin_has_its_formats() {
        let qualified: Vec<&str> = QUALIFIED.iter().map(|(bare, _)| *bare).collect();
        let with_formats: Vec<&str> = QUALIFIED_FORMATS.iter().map(|(bare, _)| *bare).collect();
        assert_eq!(qualified, with_formats);
    }

    #[test]
    fn keywords_are_sorted_and_unique() {
        assert!(
            KEYWORDS.windows(2).all(|w| w[0] < w[1]),
            "KEYWORDS must be sorted"
        );
    }

    #[test]
    fn escapes_keywords_with_an_at_sign() {
        assert_eq!(RULES.escape("event"), "@event");
        assert_eq!(RULES.escape("class"), "@class");
        assert_eq!(RULES.escape("default"), "@default");
    }

    #[test]
    fn leaves_ordinary_and_contextual_words_alone() {
        assert_eq!(RULES.escape("value"), "value");
        assert_eq!(RULES.escape("field0"), "field0");
        assert_eq!(RULES.escape("var"), "var");
        assert_eq!(RULES.escape("record"), "record");
    }

    #[test]
    fn escaping_is_idempotent() {
        assert_eq!(RULES.escape("@class"), "@class");
    }

    #[test]
    fn renames_only_a_variant_property_named_like_the_variant() {
        let names = |name: &str, value: VariantFormat| -> Vec<String> {
            variant_properties("Event", &Named::new(&value, name.to_string()))
                .into_iter()
                .map(|(name, _)| name)
                .collect()
        };
        let fields = VariantFormat::Struct(vec![
            Named::new(&Format::U32, "presence".to_string()),
            Named::new(&Format::U8, "status".to_string()),
        ]);
        assert_eq!(names("Presence", fields.clone()), ["Presence_", "Status"]);
        assert_eq!(names("Seen", fields), ["Presence", "Status"]);
        let value = VariantFormat::NewType(Box::new(Format::U32));
        assert_eq!(names("Value", value.clone()), ["Value_"]);
        assert_eq!(names("Wrap", value), ["Value"]);
        let tuple = VariantFormat::Tuple(vec![Format::U32, Format::U32]);
        assert_eq!(names("Field1", tuple), ["Field0", "Field1_"]);
    }

    #[test]
    fn renames_only_a_data_variant_record_named_like_its_enum() {
        assert_eq!(variant_record_name("Event", "Event"), "Event_");
        assert_eq!(variant_record_name("event", "Event"), "Event_");
        assert_eq!(variant_record_name("Event", "Other"), "Other");
        // `Event_` is `Event` in UpperCamelCase, so it is renamed too.
        assert_eq!(variant_record_name("Event", "Event_"), "Event_");
        assert_eq!(variant_record_name("Other", "Event"), "Event");
    }

    #[test]
    fn compares_a_variant_property_with_the_renamed_record() {
        let fields = VariantFormat::Struct(vec![Named::new(&Format::U32, "holder".to_string())]);
        let variant = Named::new(&fields, "Holder".to_string());
        let names = |enum_name: &str| -> Vec<String> {
            variant_properties(enum_name, &variant)
                .into_iter()
                .map(|(name, _)| name)
                .collect()
        };
        // The record is `Holder_`, so the property `Holder` does not clash.
        assert_eq!(names("Holder"), ["Holder"]);
        assert_eq!(names("Event"), ["Holder_"]);
    }

    #[test]
    fn renames_only_a_struct_property_named_like_the_struct() {
        let fields = vec![
            Named::new(&Format::Str, "keys".to_string()),
            Named::new(&Format::U64, "next_cursor".to_string()),
        ];
        assert_eq!(struct_properties("Keys", &fields), ["Keys_", "NextCursor"]);
        assert_eq!(struct_properties("Page", &fields), ["Keys", "NextCursor"]);
        assert_eq!(property_name("next_cursor", "next_cursor"), "NextCursor_");
        assert_eq!(property_name("Value", "value"), "Value_");
        assert_eq!(property_name("Field1", "field1"), "Field1_");
    }

    #[test]
    fn a_backing_field_follows_its_property() {
        assert_eq!(backing_field("Keys", "keys"), "_keys_");
        assert_eq!(backing_field("Keys", "next_cursor"), "_nextCursor");
        assert_eq!(backing_field("NextCursor", "next_cursor"), "_nextCursor_");
        assert_eq!(backing_field("Value", "value"), "_value_");
        assert_eq!(backing_field("Wrap", "value"), "_value");
    }
}
