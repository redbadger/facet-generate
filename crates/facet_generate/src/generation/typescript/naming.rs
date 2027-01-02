//! TypeScript reserved words.
//!
//! Source: ECMA-262 — `ReservedWord`, plus the words reserved only in strict
//! mode (which modules always are) and the two identifiers that strict mode
//! forbids as binding names, `arguments` and `eval`.
//!
//! These are illegal only as *binding* identifiers (parameters, `const`
//! declarations). They are perfectly legal as property names, so the emitter
//! keeps property and wire names untouched and renames bindings instead.

use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet, btree_map::Entry},
    io,
    sync::{Arc, LazyLock},
};

use heck::{ToLowerCamelCase, ToUpperCamelCase};
use regex::Regex;

use crate::{
    Registry,
    generation::{
        config::{CodeGeneratorConfig, DeclaredFormat},
        invalid,
        naming::{
            EscapeStyle, ForbiddenNames, IdentifierCheck, NamingRules, Owner, mentions, qualify,
        },
        plugin::EmitterPlugin,
        plugin_items::{PluginItem, declared_names},
        shape::Shape,
    },
    reflection::format::{ContainerFormat, EnumFormat, Format, QualifiedTypeName},
};

use super::TypeScript;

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
/// each with the test for whether a module's code does. Sorted by name.
///
/// A namespace imported as one of these (`import * as Map`) shadows the
/// global's value, so `new Map()` fails (TS2351), but not its type, so a
/// global written only in type positions (`Map<K, V>`, `Uint8Array`) is
/// still found. The installer rejects such a namespace in a module whose
/// code constructs the global, whichever plugins generate it: the JSON
/// plugin's code names no global, reaching its runtime through `$json`, but
/// another plugin's may.
pub(crate) const CONSTRUCTED_GLOBALS: &[(&str, ConstructsGlobal)] = &[
    // The enum functions throw on an unknown variant, the `Uuid` helpers on a
    // malformed UUID, and the `char` helpers on a string or bytes that aren't
    // one Unicode scalar value.
    (
        "Error",
        ConstructsGlobal {
            by_enum: true,
            by_format: |format| matches!(format, Format::Uuid | Format::Char),
        },
    ),
    // The `deserializeMap` helper.
    (
        "Map",
        ConstructsGlobal {
            by_enum: false,
            by_format: |format| matches!(format, Format::Map { .. }),
        },
    ),
    // The Bincode plugin's `Uuid` helper.
    (
        "Uint8Array",
        ConstructsGlobal {
            by_enum: false,
            by_format: is_uuid,
        },
    ),
];

/// The test for whether a module's code constructs a global.
pub(crate) struct ConstructsGlobal {
    /// Whether the code of each enum constructs the global.
    by_enum: bool,
    /// Whether the code for a format constructs the global.
    by_format: fn(&Format) -> bool,
}

impl ConstructsGlobal {
    /// Returns `true` if the code of the module constructs the global. The
    /// module has the containers of `registry` and the formats that the
    /// plugins declare, `declared`.
    pub(crate) fn in_module(&self, registry: &Registry, declared: &[DeclaredFormat]) -> bool {
        registry.values().any(|container| {
            (self.by_enum && matches!(container, ContainerFormat::Enum(..)))
                || mentions(container, self.by_format)
        }) || declared.iter().any(|d| mentions(&d.format, self.by_format))
    }
}

const fn is_uuid(format: &Format) -> bool {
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

/// Reject a type of `registry`, or a name that a plugin declares, if an attached
/// plugin imports that name into the module of `config`.
///
/// A class or an exported type cannot have the name of an import (TS2440,
/// TS2395). The names are those that the [`imports`](EmitterPlugin::imports)
/// of `plugins` bind (see [`scope_names`]). So the name of a plugin that is not
/// attached is not reserved. As in the check of
/// [`FORBIDDEN_TYPES`], the verbatim registry name is compared first, and then
/// its `UpperCamelCase` form.
///
/// The names that a plugin declares are those that [`declared_names`] gives. If
/// the plugins did not make their items yet, `items` is empty. An exported type
/// can have the name of a value, so this check does not compare them with the
/// types. [`check_module_values`] compares them with the classes.
///
/// Run before anything is written, so a failing registry produces no output.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`](std::io::ErrorKind::InvalidInput)
/// naming the first type, in registry order, whose name a plugin imports, and
/// then the first declared name that a plugin imports.
pub(crate) fn check_plugin_imports(
    registry: &Registry,
    config: &CodeGeneratorConfig,
    plugins: &[Arc<dyn EmitterPlugin<TypeScript>>],
    items: &[PluginItem],
) -> io::Result<()> {
    let imports: Vec<String> = plugins
        .iter()
        .flat_map(|plugin| plugin.imports(config))
        .collect();
    let imported: Vec<String> = scope_names(&imports.join("\n"), "")
        .map(|(name, _)| name)
        .collect();
    for type_name in registry.keys() {
        let name = &type_name.name;
        let cased = name.to_upper_camel_case();
        let Some(import) = imported
            .iter()
            .find(|import| *import == name)
            .or_else(|| imported.iter().find(|import| **import == cased))
        else {
            continue;
        };
        return Err(invalid(format!(
            "TypeScript: type `{name}` collides with the `{import}` import used by the \
             generated code; rename it with #[facet(rename = \"...\")]"
        )));
    }
    for declared in declared_names(plugins, config, items) {
        if imported.contains(&declared.name) {
            return Err(invalid(format!(
                "TypeScript: {}, collides with the `{}` import used by the generated code",
                declared.describe(plugins),
                declared.name
            )));
        }
    }
    Ok(())
}

/// Type names the generated module already uses for something else, with the
/// clause that names what each collides with. Sorted by name.
///
/// Both the verbatim registry name and its `UpperCamelCase` form are checked,
/// because the emitter upper-camel-cases type references.
///
/// The table holds only the names that the emitter itself declares. The names
/// that a plugin imports come from the plugin (see [`check_plugin_imports`]).
pub(crate) const FORBIDDEN_TYPES: ForbiddenNames = &[
    ("ListTuple", "the module-level `ListTuple<T>` alias"),
    ("Optional", "the module-level `Optional<T>` alias"),
    ("Seq", "the module-level `Seq<T>` alias"),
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

/// TypeScript writes container and variant names verbatim.
fn type_case(name: &str) -> String {
    name.to_string()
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
    variant.map_or_else(
        || format!("`{}`", name.name),
        |variant| format!("`{}::{variant}`", name.name),
    )
}

/// The parts of the identifier check that are TypeScript's.
pub(crate) const IDENTIFIERS: IdentifierCheck = IdentifierCheck {
    owner: identifier_owner,
    field: "",
    unit_variant: "",
    variant: "",
};

/// Reject a module in which two values that it declares at module scope get
/// one name.
///
/// The constructor functions of all the enums of a module are in one scope,
/// with the match function of each enum (`match{Enum}`), the class of each
/// other type, and the functions that the plugins write. So the variant
/// `Http::RequestError` and the variant `HttpRequest::Error` both become
/// `httpRequestError`, the variant `Match::Status` becomes `matchStatus`, the
/// match function of `Status`, and with the Bincode plugin the variant
/// `Serialize::Color` becomes `serializeColor`, the function that the plugin
/// writes for the enum `Color` (#327).
/// [`check_identifiers`](crate::generation::naming::check_identifiers) finds
/// two variants of one enum with one constructor function, so this check
/// runs after it.
///
/// The names of a plugin are those that [`declared_names`] gives for the module
/// of `config` (its module declarations, then its items that are values), then
/// those that its [`module_helpers`](EmitterPlugin::module_helpers) declare. If
/// the plugins did not make their items yet, `items` is empty. A plugin can
/// give one name two times, for example the function `serializeArray` for an
/// enum `Array` and the helper `serializeArray` (#363).
///
/// Run before anything is written, so a failing registry produces no output.
///
/// # Errors
///
/// Returns an error if a plugin fails to write its module helpers, and
/// [`io::ErrorKind::InvalidInput`](std::io::ErrorKind::InvalidInput) naming
/// the first two values with one name. The checks run in this order, and each
/// reads the registry, then the plugins, in their order:
///
/// 1. For each enum, and each of its variants in order, the constructor
///    function is compared first with those of the earlier enums, and then
///    with the match functions and the classes.
/// 2. The match functions and the classes are compared with each other.
/// 3. Each name of each plugin is compared with the constructor functions,
///    the match functions and the classes.
/// 4. Each name of each plugin is compared with the earlier names of the
///    plugins.
pub(crate) fn check_module_values(
    registry: &Registry,
    config: &CodeGeneratorConfig,
    plugins: &[Arc<dyn EmitterPlugin<TypeScript>>],
    items: &[PluginItem],
) -> io::Result<()> {
    // The match functions and the classes, each with the phrase that names
    // it. The first of two with one name is kept, and check 2 reports the
    // second.
    let mut others = BTreeMap::new();
    let mut duplicate_other = None;
    for (name, container) in registry {
        let (value, what) = match container {
            ContainerFormat::Enum(..) => (
                format!("match{}", name.name),
                format!("the match function of `{}`", name.name),
            ),
            _ => (name.name.clone(), format!("the class `{}`", name.name)),
        };
        match others.entry(value) {
            Entry::Vacant(entry) => {
                entry.insert(what);
            }
            Entry::Occupied(entry) => {
                duplicate_other
                    .get_or_insert_with(|| (entry.key().clone(), entry.get().clone(), what));
            }
        }
    }

    // 1. The constructor functions.
    let mut constructors: BTreeMap<String, String> = BTreeMap::new();
    for (name, container) in registry {
        let ContainerFormat::Enum(EnumFormat { variants, .. }) = container else {
            continue;
        };
        let all_unit = Shape::of_container(container).all_unit();
        for variant in variants.values() {
            let function = RULES.variant_identifier(&name.name, &variant.name, all_unit);
            let this = format!("{}::{}", name.name, variant.name);
            if let Some(first) = constructors.get(&function) {
                return Err(rename_one(&format!(
                    "variants `{first}` and `{this}` would both become `{function}`"
                )));
            }
            if let Some(other) = others.get(&function) {
                return Err(rename_one(&format!(
                    "variant `{this}` would become `{function}`, the same as {other}"
                )));
            }
            constructors.insert(function, this);
        }
    }

    // 2. The match functions and the classes.
    if let Some((value, first, second)) = duplicate_other {
        return Err(rename_one(&format!(
            "{first} and {second} would both be `{value}`"
        )));
    }

    // The names of the plugins, each with the phrase that names it.
    let enums: BTreeSet<&str> = registry
        .iter()
        .filter(|(_, container)| matches!(container, ContainerFormat::Enum(..)))
        .map(|(name, _)| name.name.as_str())
        .collect();
    let mut plugin_names = Vec::new();
    let declared = declared_names(plugins, config, items);
    for (index, plugin) in plugins.iter().enumerate() {
        for declared in declared.iter().filter(|d| d.plugin_index == index) {
            let name = declared.name.clone();
            let what = match declared.item {
                // An interface and a value can have the same name.
                Some(item) if !item.is_value() => continue,
                Some(item) => item.describe(),
                None => describe_plugin_name(&enums, &**plugin, &name),
            };
            plugin_names.push((name, what));
        }
        for name in super::emitter::helper_names(config, &**plugin)? {
            let what = format!("the module helper `{name}` of `{}`", plugin.name());
            plugin_names.push((name, what));
        }
    }

    // 3. The names of the plugins with the values of the module.
    for (name, what) in &plugin_names {
        if let Some(variant) = constructors.get(name) {
            return Err(rename_one(&format!(
                "variant `{variant}` would become `{name}`, the same as {what}"
            )));
        }
        if let Some(other) = others.get(name) {
            return Err(rename_one(&format!(
                "{other} and {what} would both be `{name}`"
            )));
        }
    }

    // 4. The names of the plugins with each other.
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    for (name, what) in &plugin_names {
        if let Some(first) = seen.insert(name, what) {
            return Err(invalid(format!(
                "TypeScript: {first} and {what} would both be `{name}`; rename a type with \
                 #[facet(rename = \"...\")]"
            )));
        }
    }
    Ok(())
}

/// The error for two values with one name that `message` describes.
fn rename_one(message: &str) -> io::Error {
    invalid(format!(
        "TypeScript: {message}; rename one of them with #[facet(rename = \"...\")]"
    ))
}

/// The phrase that names `name`, which `plugin` gives in its
/// [`module_declarations`](EmitterPlugin::module_declarations): the function
/// that it writes for an enum of `enums`, if a prefix of [`ENUM_FUNCTIONS`] and
/// the name of the enum make `name`, and otherwise only the name.
fn describe_plugin_name(
    enums: &BTreeSet<&str>,
    plugin: &dyn EmitterPlugin<TypeScript>,
    name: &str,
) -> String {
    let enum_name = ENUM_FUNCTIONS
        .iter()
        .flat_map(|prefixes| prefixes.iter())
        .filter_map(|prefix| name.strip_prefix(prefix))
        .find(|enum_name| enums.contains(enum_name));
    match enum_name {
        Some(enum_name) => {
            format!(
                "the function `{name}` that `{}` writes for the enum `{enum_name}`",
                plugin.name()
            )
        }
        None => format!("`{name}`, which `{}` declares", plugin.name()),
    }
}

/// The prefix of the function `serialize{Enum}` that the Bincode plugin
/// writes beside each enum.
pub(crate) const SERIALIZE: &str = "serialize";
/// The prefix of the function `deserialize{Enum}` that the Bincode plugin
/// writes beside each enum.
pub(crate) const DESERIALIZE: &str = "deserialize";
/// The prefix of the function `toJson{Enum}` that the JSON plugin writes
/// beside each enum.
pub(crate) const TO_JSON: &str = "toJson";
/// The prefix of the function `fromJson{Enum}` that the JSON plugin writes
/// beside each enum.
pub(crate) const FROM_JSON: &str = "fromJson";
/// The prefix of the function `jsonSerialize{Enum}` that the JSON plugin
/// writes beside each enum.
pub(crate) const JSON_SERIALIZE: &str = "jsonSerialize";
/// The prefix of the function `jsonDeserialize{Enum}` that the JSON plugin
/// writes beside each enum.
pub(crate) const JSON_DESERIALIZE: &str = "jsonDeserialize";

/// The prefixes of the functions that the Bincode plugin writes beside each
/// enum.
pub(crate) const BINCODE_ENUM_FUNCTIONS: &[&str] = &[SERIALIZE, DESERIALIZE];
/// The prefixes of the functions that the JSON plugin writes beside each
/// enum.
pub(crate) const JSON_ENUM_FUNCTIONS: &[&str] =
    &[TO_JSON, FROM_JSON, JSON_SERIALIZE, JSON_DESERIALIZE];
/// The prefixes of the functions that the plugins of this crate write beside
/// each enum.
const ENUM_FUNCTIONS: &[&[&str]] = &[BINCODE_ENUM_FUNCTIONS, JSON_ENUM_FUNCTIONS];

/// The name of the function `{prefix}{Enum}` that a plugin writes beside the
/// enum `enum_name`, in the module of the enum (`serializeColor`).
pub(crate) fn enum_function_name(prefix: &str, enum_name: &str) -> String {
    format!("{prefix}{enum_name}")
}

/// The functions with the prefixes `prefixes` that a plugin writes beside
/// each enum that the module of `config` generates, for its
/// [`module_declarations`](EmitterPlugin::module_declarations). The enums are
/// in the order of the registry, and the functions of each enum in the order
/// of `prefixes`.
pub(crate) fn enum_functions(config: &CodeGeneratorConfig, prefixes: &[&str]) -> Vec<String> {
    config
        .registry_type_names()
        .iter()
        .filter(|name| config.generates(name))
        .filter(|name| config.is_enum(name) || config.is_enum(&super::requalify(config, name)))
        .flat_map(|name| {
            prefixes
                .iter()
                .map(|prefix| enum_function_name(prefix, &name.name))
        })
        .collect()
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
    config.declares_upper_camel(name)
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

/// `value` as a string literal in double quotes. The literal escapes each
/// `"`, each `\` and each control character.
pub(crate) fn string_literal(value: &str) -> String {
    serde_json::to_string(value).expect("a string always serializes")
}

/// The property `name` as an object-literal key or a type member: bare when
/// it is an identifier, and quoted otherwise (`"with-dash"`).
///
/// The key of `__proto__` is computed (`["__proto__"]`). In an object literal,
/// `__proto__: value` sets the prototype of the object, with or without quotes,
/// and does not make a property. A type member can have either form, so the
/// computed key is correct in both places.
pub(crate) fn property_key(name: &str) -> Cow<'_, str> {
    if name == "__proto__" {
        Cow::Borrowed(r#"["__proto__"]"#)
    } else if is_identifier(name) {
        Cow::Borrowed(name)
    } else {
        Cow::Owned(string_literal(name))
    }
}

/// The property `name` of `owner`: `owner.name`, or `owner["with-dash"]`.
pub(crate) fn member(owner: &str, name: &str) -> String {
    if is_identifier(name) {
        format!("{owner}.{name}")
    } else {
        format!("{owner}[{}]", string_literal(name))
    }
}

/// A reference to the standalone function `{prefix}{Name}` that the plugins
/// emit beside an enum (`serializeColor`, `deserializeColor`), qualified the
/// same way as a reference to the enum itself: bare within its own module,
/// and through the namespace import otherwise (`Kit.serializeColor`).
pub(crate) fn enum_function(prefix: &str, name: &QualifiedTypeName) -> String {
    QualifiedTypeName {
        namespace: name.namespace.clone(),
        name: enum_function_name(prefix, &name.name),
    }
    .format(ToUpperCamelCase::to_upper_camel_case, ".")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_property_has_a_key_that_makes_a_property() {
        for (name, key, access) in [
            ("a", "a", "value.a"),
            ("default", "default", "value.default"),
            ("with-dash", r#""with-dash""#, r#"value["with-dash"]"#),
            ("__proto__", r#"["__proto__"]"#, "value.__proto__"),
        ] {
            assert_eq!(property_key(name), key);
            assert_eq!(member("value", name), access);
        }
    }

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

    /// The names read from the module helpers of the Bincode plugin, with
    /// every feature, are the functions and the `HEX` constant that it
    /// writes, in order.
    #[test]
    fn bincode_helper_names_are_read_from_its_helpers() {
        use crate::generation::{Feature, bincode::BincodePlugin};

        let config = CodeGeneratorConfig::new("test".to_string()).with_features([
            Feature::BigInt,
            Feature::Bytes,
            Feature::Char,
            Feature::ListOfT,
            Feature::MapOfT,
            Feature::OptionOfT,
            Feature::SetOfT,
            Feature::Tuple(4),
            Feature::TupleArray,
            Feature::Uuid,
        ]);
        let names = super::super::emitter::helper_names(&config, &BincodePlugin).unwrap();
        assert_eq!(
            names,
            [
                "writeChar",
                "readChar",
                "serializeArray",
                "deserializeArray",
                "serializeMap",
                "deserializeMap",
                "serializeOption",
                "deserializeOption",
                "serializeSet",
                "deserializeSet",
                "serializeTupleArray",
                "deserializeTupleArray",
                "HEX",
                "uuidStringToBytes",
                "bytesToUuidString",
                "serializeUuid",
                "deserializeUuid",
            ]
        );
    }

    #[test]
    fn a_declared_type_shadows_its_upper_camel_name() {
        use crate::reflection::format::{Doc, EnumTagging, Named, VariantFormat};

        let root = |name: &str| QualifiedTypeName::root(name.to_string());
        let unit = || ContainerFormat::UnitStruct(Doc::new());
        let value = VariantFormat::NewType(Box::new(Format::Str));
        let variants = BTreeMap::from([(0, Named::new(&value, "Date".to_string()))]);
        let module = Registry::from([
            (root("Map"), unit()),
            (root("big_int"), unit()),
            (
                root("Data"),
                ContainerFormat::Enum(EnumFormat {
                    variants,
                    tagging: EnumTagging::External,
                    doc: Doc::new(),
                }),
            ),
        ]);
        let mut registry = module.clone();
        registry.insert(
            QualifiedTypeName::namespaced("other".to_string(), "Set".to_string()),
            unit(),
        );
        let mut config = CodeGeneratorConfig::new("test".to_string());
        config.index_types(&registry);
        config.update_from(&module);

        assert!(shadows("Map", &config));
        assert!(shadows("BigInt", &config));
        assert!(!shadows("big_int", &config));
        assert!(shadows("Date", &config));
        // Another module declares `Set`.
        assert!(!shadows("Set", &config));
    }

    #[test]
    fn describes_the_function_that_a_plugin_writes_for_an_enum() {
        use crate::generation::json::JsonPlugin;

        let enums = BTreeSet::from(["Color", "JsonColor"]);
        let describe = |name: &str| describe_plugin_name(&enums, &JsonPlugin, name);
        assert_eq!(
            describe("jsonSerializeColor"),
            "the function `jsonSerializeColor` that `JsonPlugin` writes for the enum `Color`"
        );
        assert_eq!(
            describe("toJsonJsonColor"),
            "the function `toJsonJsonColor` that `JsonPlugin` writes for the enum `JsonColor`"
        );
        assert_eq!(
            describe("serializeOther"),
            "`serializeOther`, which `JsonPlugin` declares"
        );
    }
}
