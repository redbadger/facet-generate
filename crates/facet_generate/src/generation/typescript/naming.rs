//! TypeScript reserved words.
//!
//! Source: ECMA-262 — `ReservedWord`, plus the words reserved only in strict
//! mode (which modules always are) and the two identifiers that strict mode
//! forbids as binding names, `arguments` and `eval`.
//!
//! These are illegal only as *binding* identifiers (parameters, `const`
//! declarations). They are perfectly legal as property names, so the emitter
//! keeps property and wire names untouched and renames bindings instead.

use std::{borrow::Cow, collections::BTreeMap, io, sync::LazyLock};

use heck::{ToLowerCamelCase, ToUpperCamelCase};
use regex::Regex;

use crate::{
    Registry,
    generation::{
        config::CodeGeneratorConfig,
        naming::{
            EscapeStyle, ForbiddenNames, IdentifierCheck, NamingRules, Owner, distinct_variants,
            mentions, qualify,
        },
        shape::Shape,
    },
    reflection::format::{ContainerFormat, Format, QualifiedTypeName},
};

/// TypeScript reserved words, sorted.
pub(crate) const KEYWORDS: &[&str] = &[
    "arguments",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "eval",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
];

/// Global types the emitter writes bare, and the fully qualified form to use
/// instead when the module declares a type of the same name. Sorted by the
/// bare name.
///
/// A module-level `class Map` shadows the global `Map` for the whole module,
/// including type positions; `globalThis.Map<K, V>` reaches the global one.
pub(crate) const QUALIFIED: &[(&str, &str)] = &[
    ("Error", "globalThis.Error"),
    ("Map", "globalThis.Map"),
    ("Uint8Array", "globalThis.Uint8Array"),
];

/// Globals the Bincode plugin's code constructs bare (`new Map`, `new Error`),
/// each with the test for whether a container's code does. Sorted by name.
///
/// A namespace imported as one of these (`import * as Map`) shadows the
/// global's value, so `new Map()` fails (TS2351), but not its type, so a
/// global written only in type positions (`Map<K, V>`, `Uint8Array`) is
/// still found. The installer rejects such a namespace in a module whose
/// containers construct the global, whichever plugins generate it: the JSON
/// plugin's code names no global, reaching its runtime through `$json`, but
/// another plugin's may.
pub(crate) const CONSTRUCTED_GLOBALS: &[(&str, ConstructsGlobal)] = &[
    // The enum functions throw on an unknown variant, the `Uuid` helpers on a
    // malformed UUID, and the `char` helpers on a string or bytes that aren't
    // one Unicode scalar value.
    ("Error", |container| {
        matches!(container, ContainerFormat::Enum(..))
            || mentions(container, |format| {
                matches!(format, Format::Uuid | Format::Char)
            })
    }),
    // The `deserializeMap` helper.
    ("Map", |container| {
        mentions(container, |format| matches!(format, Format::Map { .. }))
    }),
    // The Bincode plugin's `Uuid` helper.
    ("Uint8Array", |container| mentions(container, is_uuid)),
];

/// Whether a container's code constructs a global.
type ConstructsGlobal = fn(&ContainerFormat) -> bool;

fn is_uuid(format: &Format) -> bool {
    matches!(format, Format::Uuid)
}

/// The names that the top-level statements of `source`, a part of the file
/// `file`, bind and that a namespace import of the same name collides with,
/// each with the clause that says where it is from: every import (TS2300), an
/// exported declaration (TS2395) and a value (TS2440). A type that is not
/// exported merges with a namespace import, so it is left out.
pub(crate) fn scope_names<'a>(
    source: &'a str,
    file: &'a str,
) -> impl Iterator<Item = (String, String)> + 'a {
    static IMPORT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"^import\s+(?:type\s+)?(.*?)\s+from\s+"([^"]*)""#).expect("a valid regex")
    });
    static DECLARATION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^(export\s+)?(?:declare\s+)?(?:async\s+)?(?:abstract\s+)?(function\*?|const|let|var|class|enum|namespace|type|interface)\s+([\w$]+)",
        )
        .expect("a valid regex")
    });
    source.lines().flat_map(move |line| {
        if let Some(import) = IMPORT.captures(line) {
            let from = import[2].to_string();
            let clause = |name: &str| format!("`{name}`, which `{file}` imports from `{from}`");
            // `* as X`, `X`, `{ A, B as C, type D }`, or a default and braces.
            import[1]
                .split([',', '{', '}'])
                .filter_map(|binding| binding.split_whitespace().last())
                .filter(|name| *name != "*" && *name != "type")
                .map(|name| (name.to_string(), clause(name)))
                .collect::<Vec<_>>()
        } else if let Some(declaration) = DECLARATION.captures(line) {
            let name = &declaration[3];
            let exported = declaration.get(1).is_some();
            let is_type = matches!(&declaration[2], "type" | "interface");
            match (exported, is_type) {
                (true, true) => vec![(
                    name.to_string(),
                    format!("the type `{name}`, which `{file}` exports"),
                )],
                (_, false) => vec![(
                    name.to_string(),
                    format!("`{name}`, which `{file}` declares"),
                )],
                (false, true) => vec![],
            }
        } else {
            vec![]
        }
    })
}

/// Type names the generated module already uses for something else, with the
/// clause that names what each collides with. Sorted by name.
///
/// Both the verbatim registry name and its `UpperCamelCase` form are checked,
/// because the emitter upper-camel-cases type references.
pub(crate) const FORBIDDEN_TYPES: ForbiddenNames = &[
    (
        "BinaryDeserializer",
        "the runtime type `BinaryDeserializer`",
    ),
    ("BinarySerializer", "the runtime type `BinarySerializer`"),
    (
        "BincodeDeserializer",
        "the runtime type `BincodeDeserializer`",
    ),
    ("BincodeSerializer", "the runtime type `BincodeSerializer`"),
    ("Deserializer", "the `Deserializer` import"),
    ("ListTuple", "the module-level `ListTuple<T>` alias"),
    ("Optional", "the module-level `Optional<T>` alias"),
    ("Seq", "the module-level `Seq<T>` alias"),
    ("Serializer", "the `Serializer` import"),
    ("Tuple", "the module-level `Tuple<T>` alias"),
    ("Uuid", "the module-level `Uuid` alias"),
    ("bool", "the TypeScript type alias `bool`"),
    ("bytes", "the TypeScript type alias `bytes`"),
    ("char", "the TypeScript type alias `char`"),
    ("float32", "the TypeScript type alias `float32`"),
    ("float64", "the TypeScript type alias `float64`"),
    ("int128", "the TypeScript type alias `int128`"),
    ("int16", "the TypeScript type alias `int16`"),
    ("int32", "the TypeScript type alias `int32`"),
    ("int64", "the TypeScript type alias `int64`"),
    ("int8", "the TypeScript type alias `int8`"),
    ("str", "the TypeScript type alias `str`"),
    ("uint128", "the TypeScript type alias `uint128`"),
    ("uint16", "the TypeScript type alias `uint16`"),
    ("uint32", "the TypeScript type alias `uint32`"),
    ("uint64", "the TypeScript type alias `uint64`"),
    ("uint8", "the TypeScript type alias `uint8`"),
    ("unit", "the TypeScript type alias `unit`"),
];

/// Property names the generated code cannot accommodate, with the clause
/// explaining why. Sorted by name.
pub(crate) const FORBIDDEN_MEMBERS: ForbiddenNames = &[
    (
        "constructor",
        "is the constructor of every JavaScript class",
    ),
    (
        "deserializer",
        "shadows the `deserializer` parameter in the generated deserialize method",
    ),
    ("prototype", "is reserved on every JavaScript class"),
    (
        "serializer",
        "shadows the `serializer` parameter in the generated serialize method",
    ),
];

fn type_case(name: &str) -> String {
    name.to_upper_camel_case()
}

/// TypeScript property names are written verbatim.
fn member_case(name: &str) -> String {
    name.to_string()
}

/// The TypeScript binding for the member `member`, as a constructor parameter
/// or a `const` local: `member` with a trailing underscore if it is a
/// reserved word, and with each character that an identifier cannot hold
/// replaced by `_`.
pub(crate) fn binding(member: &str) -> Cow<'_, str> {
    if is_identifier(member) {
        return RULES.escape(member);
    }
    let mut binding: String = member
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '$' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if !binding.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == '$') {
        binding.insert(0, '_');
    }
    Cow::Owned(binding)
}

fn member_identifier(_owner: Owner<'_>, member: &str) -> String {
    binding(member).into_owned()
}

/// The name of the constructor function for the variant `variant` of the enum
/// `enum_name`: the enum in `lowerCamelCase`, then the variant in
/// `UpperCamelCase`.
fn variant_identifier(enum_name: &str, variant: &str, _all_unit: bool) -> String {
    format!(
        "{}{}",
        enum_name.to_lower_camel_case(),
        variant.to_upper_camel_case()
    )
}

/// The owner of two names in the error of the identifier check: `` `Type` ``
/// or `` `Enum::Variant` ``.
fn identifier_owner(name: &QualifiedTypeName, variant: Option<&str>) -> String {
    match variant {
        None => format!("`{}`", name.name),
        Some(variant) => format!("`{}::{variant}`", name.name),
    }
}

/// The parts of the identifier check that are TypeScript's.
pub(crate) const IDENTIFIERS: IdentifierCheck = IdentifierCheck {
    owner: identifier_owner,
    field: "",
    unit_variant: "",
    variant: "",
    variants: distinct_variants,
};

/// Reject a module in which the constructor function of a variant has the
/// name of another value that the module declares.
///
/// The constructor functions of all the enums of a module are in one scope,
/// with the match function of each enum (`match{Enum}`) and the class of each
/// other type. So the variant `Http::RequestError` and the variant
/// `HttpRequest::Error` both become `httpRequestError`, and the variant
/// `Match::Status` becomes `matchStatus`, the match function of `Status`.
/// [`check_identifiers`](crate::generation::naming::check_identifiers) finds
/// two variants of one enum with one constructor function, so this check
/// runs after it.
///
/// The functions that a plugin writes, such as `serializeColor`, are not
/// checked (#327).
///
/// Run before anything is written, so a failing registry produces no output.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`](std::io::ErrorKind::InvalidInput)
/// naming the first variant whose constructor function has the name of
/// another value. For each enum in the order of the registry, and each of its
/// variants in order, the constructor function is compared first with those of
/// the earlier enums, and then with the match functions and the classes.
pub(crate) fn check_constructor_functions(registry: &Registry) -> io::Result<()> {
    let mut others = BTreeMap::new();
    for (name, container) in registry {
        let what = match container {
            ContainerFormat::Enum(..) => format!("the match function of `{}`", name.name),
            _ => format!("the class `{}`", name.name),
        };
        let value = match container {
            ContainerFormat::Enum(..) => format!("match{}", name.name),
            _ => name.name.clone(),
        };
        others.insert(value, what);
    }

    let mut constructors: BTreeMap<String, String> = BTreeMap::new();
    for (name, container) in registry {
        let ContainerFormat::Enum(variants, ..) = container else {
            continue;
        };
        let all_unit = Shape::of_container(container).all_unit();
        for variant in variants.values() {
            let function = RULES.variant_identifier(&name.name, &variant.name, all_unit);
            let this = format!("{}::{}", name.name, variant.name);
            let message = if let Some(first) = constructors.get(&function) {
                format!("variants `{first}` and `{this}` would both become `{function}`")
            } else if let Some(other) = others.get(&function) {
                format!("variant `{this}` would become `{function}`, the same as {other}")
            } else {
                constructors.insert(function, this);
                continue;
            };
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "TypeScript: {message}; rename one of them with #[facet(rename = \"...\")]"
                ),
            ));
        }
    }
    Ok(())
}

/// The naming rules for this language.
pub(crate) const RULES: NamingRules = NamingRules {
    language: "TypeScript",
    reserved_words: KEYWORDS,
    escape_style: EscapeStyle::UnderscoreSuffix,
    forbidden_types: FORBIDDEN_TYPES,
    forbidden_members: FORBIDDEN_MEMBERS,
    format_bound_types: &[],
    type_case,
    member_case,
    member_identifier,
    variant_identifier,
    variants_are_types: false,
    numbered_components_forbidden: false,
    leading_digit_forbidden: false,
};

/// Returns `true` if the module declares a type whose `UpperCamelCase` name is
/// `name`.
pub(crate) fn shadows(name: &str, config: &CodeGeneratorConfig) -> bool {
    config
        .declared_type_names()
        .iter()
        .any(|declared| declared.to_upper_camel_case() == name)
}

/// The TypeScript spelling of the builtin type `name`: reached through
/// `globalThis` when a declaration in the generated module shadows it, and bare
/// otherwise.
pub(crate) fn builtin<'a>(name: &'a str, config: &CodeGeneratorConfig) -> Cow<'a, str> {
    qualify(name, QUALIFIED, |n| shadows(n, config))
}

/// Whether `s` is a JavaScript identifier (reserved or not), which a property
/// name can be written as without quotes.
pub(crate) fn is_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
        && chars.all(|c| c.is_alphanumeric() || c == '_' || c == '$')
}

/// The property `name` as an object-literal key or a type member: bare when
/// it is an identifier, and quoted otherwise (`"with-dash"`).
pub(crate) fn property_key(name: &str) -> Cow<'_, str> {
    if is_identifier(name) {
        Cow::Borrowed(name)
    } else {
        Cow::Owned(serde_json::to_string(name).expect("a string always serializes"))
    }
}

/// The property `name` of `owner`: `owner.name`, or `owner["with-dash"]`.
pub(crate) fn member(owner: &str, name: &str) -> String {
    if is_identifier(name) {
        format!("{owner}.{name}")
    } else {
        format!("{owner}[{}]", property_key(name))
    }
}

/// A reference to the standalone function `{prefix}{Name}` that the plugins
/// emit beside an enum (`serializeColor`, `deserializeColor`), qualified the
/// same way as a reference to the enum itself: bare within its own module,
/// and through the namespace import otherwise (`Kit.serializeColor`).
pub(crate) fn enum_function(prefix: &str, name: &QualifiedTypeName) -> String {
    QualifiedTypeName {
        namespace: name.namespace.clone(),
        name: format!("{prefix}{}", name.name),
    }
    .format(ToUpperCamelCase::to_upper_camel_case, ".")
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
            CONSTRUCTED_GLOBALS.windows(2).all(|w| w[0].0 < w[1].0),
            "CONSTRUCTED_GLOBALS must be sorted by name"
        );
        assert!(
            FORBIDDEN_TYPES.windows(2).all(|w| w[0].0 < w[1].0),
            "FORBIDDEN_TYPES must be sorted by name"
        );
        assert!(
            FORBIDDEN_MEMBERS.windows(2).all(|w| w[0].0 < w[1].0),
            "FORBIDDEN_MEMBERS must be sorted by name"
        );
    }

    #[test]
    fn keywords_are_sorted_and_unique() {
        assert!(
            KEYWORDS.windows(2).all(|w| w[0] < w[1]),
            "KEYWORDS must be sorted"
        );
    }

    #[test]
    fn renames_reserved_words_with_a_trailing_underscore() {
        assert_eq!(RULES.escape("let"), "let_");
        assert_eq!(RULES.escape("default"), "default_");
        assert_eq!(RULES.escape("class"), "class_");
        assert_eq!(RULES.escape("arguments"), "arguments_");
    }

    #[test]
    fn leaves_ordinary_words_alone() {
        assert_eq!(RULES.escape("value"), "value");
        assert_eq!(RULES.escape("field0"), "field0");
        assert_eq!(RULES.escape("type"), "type");
        assert_eq!(RULES.escape("of"), "of");
    }

    #[test]
    fn escaping_is_idempotent() {
        assert_eq!(RULES.escape("let_"), "let_");
    }
}
