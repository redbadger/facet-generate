//! Language-agnostic naming support.
//!
//! Every target language has words that cannot be used as a bare identifier.
//! Each language module owns its own word list (`<lang>/naming.rs`); this
//! module owns the shared driver that turns a word list plus an escaping
//! style into an escape function, so all four languages behave identically
//! apart from the syntax they use.
//!
//! Escaping is applied to the **post-casing** identifier: a Rust variant
//! `Default` becomes the Swift case `default` and only then is escaped to
//! `` `default` ``.

use std::{borrow::Cow, collections::BTreeMap, fmt, io};

use super::shape::Shape;
use crate::{
    Registry,
    reflection::format::{
        ContainerFormat, Format, FormatHolder, Named, QualifiedTypeName, VariantFormat,
    },
};

/// How a target language makes a reserved word usable as an identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EscapeStyle {
    /// Wrap in backticks — Swift and Kotlin. Pure quoting: the identifier's
    /// spelling (and therefore any wire name derived from it) is unchanged.
    #[cfg(any(feature = "kotlin", feature = "swift", test))]
    Backticks,
    /// Prefix with `@` — C# verbatim identifiers. Also pure quoting.
    #[cfg(any(feature = "csharp", test))]
    AtPrefix,
    /// Append an underscore — TypeScript, where reserved words are illegal in
    /// binding positions and cannot be quoted, so the identifier is renamed.
    #[cfg(any(feature = "typescript", test))]
    UnderscoreSuffix,
}

/// A forbidden name together with the clause explaining why, used to build the
/// pre-pass error message. Entries are sorted by name for `binary_search`.
pub(crate) type ForbiddenNames = &'static [(&'static str, &'static str)];

/// A forbidden name that only matters beside a field of a particular format,
/// together with the test for that format. Entries are sorted by name for
/// `binary_search`.
pub(crate) type FormatBoundNames = &'static [(&'static str, fn(&Format) -> bool)];

/// The type that declares a member, by its Rust names.
///
/// A language can name a member after its type: C# adds a trailing underscore
/// to a property named like the type that declares it.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(feature = "csharp"), allow(dead_code))]
pub(crate) enum Owner<'a> {
    /// A struct, a newtype struct or a tuple struct, by its name.
    Container(&'a str),
    /// A variant, by the name of its enum and then its own name.
    Variant(&'a str, &'a str),
}

/// The naming rules for one target language.
///
/// Keeping the rules in one struct per language means call sites do not have to
/// know which list they need: Tier A escaping reads `reserved_words` /
/// `escape_style`, and the Tier C pre-pass reads everything else.
pub(crate) struct NamingRules {
    /// The language name as it appears at the start of a pre-pass error.
    pub language: &'static str,
    /// Words that cannot be used as a bare identifier, sorted for
    /// `binary_search`.
    pub reserved_words: &'static [&'static str],
    /// How a reserved word is escaped.
    pub escape_style: EscapeStyle,
    /// Type names the generated module already uses for something else, each
    /// with the clause naming what it collides with.
    pub forbidden_types: ForbiddenNames,
    /// Member names the generated code cannot accommodate, each with the clause
    /// explaining why.
    pub forbidden_members: ForbiddenNames,
    /// The entries of `forbidden_types` that the generated code mentions only
    /// beside a field of a particular format, each with the test for that
    /// format. Where no such field exists the import is not even written, so a
    /// declaration of that name only collides within the scope that has one:
    /// the whole module for a top-level type, and the enclosing enum for a
    /// variant that becomes a nested type (a nested class outranks the file's
    /// imports inside the class that declares it). Sorted by name.
    pub format_bound_types: FormatBoundNames,
    /// How a container or variant name is cased in the generated source.
    pub type_case: fn(&str) -> String,
    /// How a field name is cased in the generated source.
    pub member_case: fn(&str) -> String,
    /// The identifier that the generated code declares for a member of the
    /// type `owner`. The member is a field, or the synthetic name `value` or
    /// `field0`, `field1`, and so on (see [`Shape::member_refs`]).
    pub member_identifier: fn(Owner<'_>, &str) -> String,
    /// The identifier that the generated code declares for the variant
    /// `variant` of the enum `enum_name`. The third argument is `true` if
    /// every variant of the enum is a unit variant (see
    /// [`Shape::all_unit`]).
    pub variant_identifier: fn(&str, &str, bool) -> String,
    /// Whether each variant of a data-carrying enum becomes a type of its own
    /// (a nested class in Kotlin, a record in C#).
    pub variants_are_types: bool,
    /// Whether `component1`..`componentN` are generated for an N-field type
    /// (Kotlin data classes).
    pub numbered_components_forbidden: bool,
    /// Whether a variant or field whose identifier would start with a digit,
    /// such as one renamed `"2fa"`, is rejected: the generated code writes it
    /// as an identifier, which cannot start with a digit. Kotlin rewrites such
    /// a name instead (see [`sanitize_identifier`]) and TypeScript quotes it.
    pub leading_digit_forbidden: bool,
}

/// The key under which the reason for a `componentN` clash is looked up in
/// [`NamingRules::forbidden_members`].
const COMPONENT_N: &str = "componentN";

impl NamingRules {
    /// Returns `true` if `identifier` cannot be written bare in this language.
    pub(crate) fn is_reserved(&self, identifier: &str) -> bool {
        self.reserved_words.binary_search(&identifier).is_ok()
    }

    /// Escape `identifier` if it is reserved, otherwise return it unchanged.
    ///
    /// Idempotent: an already-escaped identifier is never reserved, so
    /// escaping it a second time is a no-op.
    pub(crate) fn escape<'a>(&self, identifier: &'a str) -> Cow<'a, str> {
        if self.is_reserved(identifier) {
            Cow::Owned(match self.escape_style {
                #[cfg(any(feature = "kotlin", feature = "swift", test))]
                EscapeStyle::Backticks => format!("`{identifier}`"),
                #[cfg(any(feature = "csharp", test))]
                EscapeStyle::AtPrefix => format!("@{identifier}"),
                #[cfg(any(feature = "typescript", test))]
                EscapeStyle::UnderscoreSuffix => format!("{identifier}_"),
            })
        } else {
            Cow::Borrowed(identifier)
        }
    }

    /// The identifier of the member `member` of `owner`, by the field
    /// `member_identifier`.
    #[cfg_attr(
        not(any(
            feature = "kotlin",
            feature = "swift",
            feature = "csharp",
            feature = "typescript"
        )),
        allow(dead_code)
    )]
    pub(crate) fn member_identifier(&self, owner: Owner<'_>, member: &str) -> String {
        (self.member_identifier)(owner, member)
    }

    /// The identifier of the variant `variant` of the enum `enum_name`, by the
    /// field `variant_identifier`.
    #[cfg_attr(
        not(any(
            feature = "kotlin",
            feature = "swift",
            feature = "csharp",
            feature = "typescript"
        )),
        allow(dead_code)
    )]
    pub(crate) fn variant_identifier(
        &self,
        enum_name: &str,
        variant: &str,
        all_unit: bool,
    ) -> String {
        (self.variant_identifier)(enum_name, variant, all_unit)
    }

    /// The reason clause for a forbidden type name, if it is forbidden.
    fn forbidden_type(&self, name: &str) -> Option<&'static str> {
        self.forbidden_types
            .binary_search_by_key(&name, |(n, _)| *n)
            .ok()
            .map(|i| self.forbidden_types[i].1)
    }

    /// The reason clause for a forbidden member name, if it is forbidden.
    fn forbidden_member(&self, name: &str) -> Option<&'static str> {
        self.forbidden_members
            .binary_search_by_key(&name, |(n, _)| *n)
            .ok()
            .map(|i| self.forbidden_members[i].1)
    }

    /// The format test for a forbidden type name that only matters beside a
    /// field of that format, if it is one.
    fn format_bound(&self, name: &str) -> Option<fn(&Format) -> bool> {
        self.format_bound_types
            .binary_search_by_key(&name, |(n, _)| *n)
            .ok()
            .map(|i| self.format_bound_types[i].1)
    }

    fn reason_for(&self, key: &str) -> &'static str {
        self.forbidden_member(key)
            .expect("forbidden member reason must be present")
    }
}

// ---------------------------------------------------------------------------
// Tier B — qualifying a builtin that a declaration shadows
// ---------------------------------------------------------------------------

/// The fully qualified spelling of `name`, when the generated module declares a
/// type of that name and would otherwise resolve the bare word to the
/// declaration instead of the builtin.
///
/// `table` maps the bare builtin to its qualified form and is sorted by the
/// bare name; `is_shadowed` decides, in the target language's own casing,
/// whether a declaration of that name exists.
pub(crate) fn qualify<'a>(
    name: &'a str,
    table: &[(&'static str, &'static str)],
    is_shadowed: impl Fn(&str) -> bool,
) -> Cow<'a, str> {
    match table.binary_search_by_key(&name, |(bare, _)| *bare) {
        Ok(i) if is_shadowed(name) => Cow::Borrowed(table[i].1),
        _ => Cow::Borrowed(name),
    }
}

fn is_identifier_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Rewrite every shadowed builtin in a module-level helper snippet to its
/// qualified form.
///
/// Replacement is word-boundary aware: `List<T>` is rewritten but
/// `ArrayList<T>` is not (it has its own table entry), nor is `List` inside a
/// longer identifier such as `deserializeListOf`. A name already preceded by a
/// `.` is part of a qualified path and is left alone.
pub(crate) fn qualify_helper<'a>(
    src: &'a str,
    table: &[(&'static str, &'static str)],
    is_shadowed: impl Fn(&str) -> bool,
) -> Cow<'a, str> {
    let shadowed: Vec<(&str, &str)> = table
        .iter()
        .filter(|(bare, _)| is_shadowed(bare))
        .copied()
        .collect();
    if shadowed.is_empty() {
        return Cow::Borrowed(src);
    }

    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    let mut at_word_start = true;
    while !rest.is_empty() {
        let matched = if at_word_start {
            shadowed.iter().find(|(bare, _)| {
                rest.starts_with(*bare)
                    && rest[bare.len()..]
                        .chars()
                        .next()
                        .is_none_or(|c| !is_identifier_char(c))
            })
        } else {
            None
        };

        if let Some((bare, qualified)) = matched {
            out.push_str(qualified);
            rest = &rest[bare.len()..];
            at_word_start = false;
        } else {
            let ch = rest.chars().next().expect("rest is not empty");
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
            at_word_start = !is_identifier_char(ch) && ch != '.';
        }
    }
    Cow::Owned(out)
}

// ---------------------------------------------------------------------------
// Tier C — the reserved-name pre-pass
// ---------------------------------------------------------------------------

/// Reject any registry name that the generated code cannot accommodate by
/// escaping (Tier A) or by qualifying the builtin it shadows (Tier B).
///
/// Run before anything is written, so a failing registry produces no output.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`] naming the offending type or field.
pub(crate) fn check_reserved_names(registry: &Registry, rules: &NamingRules) -> io::Result<()> {
    for (type_name, container) in registry {
        // A top-level declaration competes with the module's imports, which
        // are written for the module as a whole.
        check_type_name(&type_name.name, rules, |uses| {
            registry.values().any(|container| mentions(container, uses))
        })?;

        match Shape::of_container(container) {
            Shape::Enum(variants) => {
                for variant in variants.values() {
                    check_variant(&type_name.name, container, variant, rules)?;
                }
            }
            shape => check_members(&type_name.name, &shape, rules)?,
        }
    }

    Ok(())
}

/// Returns `true` if any format reachable from `container` satisfies `uses`.
///
/// Types the container refers to by name are not followed: their fields are
/// written in their own scope, not this one.
pub(crate) fn mentions(container: &ContainerFormat, uses: fn(&Format) -> bool) -> bool {
    let mut found = false;
    // The visitor only fails on an unresolved variable, which a finished
    // registry never contains; a failure would just leave `found` as is.
    let _ = container.visit(&mut |format| {
        found |= uses(format);
        Ok(())
    });
    found
}

/// Reject `name` if the generated code already uses it for something else.
///
/// `scope_uses` says whether the scope the declaration lands in has a field of
/// a given format, which decides the format-bound names: those are only
/// written — imported, aliased, or generated — beside such a field.
fn check_type_name(
    name: &str,
    rules: &NamingRules,
    scope_uses: impl Fn(fn(&Format) -> bool) -> bool,
) -> io::Result<()> {
    let cased = (rules.type_case)(name);
    let spelling = if rules.forbidden_type(name).is_some() {
        Cow::Borrowed(name)
    } else {
        Cow::Owned(cased)
    };
    let Some(what) = rules.forbidden_type(&spelling) else {
        return Ok(());
    };
    if let Some(uses) = rules.format_bound(&spelling)
        && !scope_uses(uses)
    {
        return Ok(());
    }
    Err(invalid(format!(
        "{lang}: type `{name}` collides with {what} used by the generated code; \
         rename it with #[facet(rename = \"...\")]",
        lang = rules.language,
    )))
}

fn check_variant(
    enum_name: &str,
    enum_format: &ContainerFormat,
    variant: &Named<VariantFormat>,
    rules: &NamingRules,
) -> io::Result<()> {
    check_leading_digit("variant", &variant.name, enum_name, rules)?;

    if rules.variants_are_types {
        // A nested class is only visible inside the enum that declares it, so
        // it only shadows an import there.
        check_type_name(&variant.name, rules, |uses| mentions(enum_format, uses))?;
    }

    // The type that encloses a variant's members is the variant itself where
    // variants become types, and the enum otherwise.
    let owner = if rules.variants_are_types {
        &variant.name
    } else {
        enum_name
    };

    match Shape::of_variant(&variant.value) {
        None => Ok(()),
        Some(shape) => check_members(owner, &shape, rules),
    }
}

/// Checks the name of each member of `shape`, whose type is `owner`.
fn check_members(owner: &str, shape: &Shape, rules: &NamingRules) -> io::Result<()> {
    let members = shape.member_refs();
    for (name, _) in &members {
        check_member(owner, name, rules, members.len())?;
    }
    Ok(())
}

fn check_member(
    owner: &str,
    rust_name: &str,
    rules: &NamingRules,
    field_count: usize,
) -> io::Result<()> {
    check_leading_digit("field", rust_name, owner, rules)?;

    let ident = (rules.member_case)(rust_name);

    if let Some(reason) = rules.forbidden_member(&ident) {
        return Err(invalid(format!(
            "{lang}: field `{rust_name}` of `{owner}` would become `{ident}`, which {reason}; \
             rename it with #[facet(rename = \"...\")]",
            lang = rules.language,
        )));
    }

    if rules.numbered_components_forbidden
        && let Some(n) = ident
            .strip_prefix("component")
            .and_then(|n| n.parse::<usize>().ok())
        && n >= 1
        && n <= field_count
    {
        return Err(invalid(format!(
            "{lang}: field `{rust_name}` of `{owner}` would become `{ident}`, which {reason}; \
             rename it with #[facet(rename = \"...\")]",
            lang = rules.language,
            reason = rules.reason_for(COMPONENT_N),
        )));
    }

    Ok(())
}

/// Reject a variant or field `name` of `owner` whose identifier would start
/// with a digit, where the language cannot write one (a `#[facet(rename)]`
/// such as `"2fa"`: casing keeps the digit in front).
fn check_leading_digit(what: &str, name: &str, owner: &str, rules: &NamingRules) -> io::Result<()> {
    if !rules.leading_digit_forbidden {
        return Ok(());
    }
    let ident = (rules.member_case)(name);
    if ident.starts_with(|c: char| c.is_ascii_digit()) {
        return Err(invalid(format!(
            "{lang}: {what} `{name}` of `{owner}` would become `{ident}`, which is not a valid \
             identifier because it starts with a digit; rename it with \
             #[facet(rename = \"...\")] to a name that starts with a letter",
            lang = rules.language,
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Two names that become one identifier
// ---------------------------------------------------------------------------

/// The parts of the error of [`check_identifiers`] that differ between
/// languages, and how a language checks the variants of one enum.
#[cfg_attr(
    not(any(feature = "kotlin", feature = "swift", feature = "csharp")),
    allow(dead_code)
)]
pub(crate) struct IdentifierCheck {
    /// The owner of the names as the error names it: the type, or the
    /// variant (by its name) of the enum.
    pub owner: fn(&QualifiedTypeName, Option<&str>) -> String,
    /// The words before the identifier of a field, such as `"the property "`,
    /// or an empty string.
    pub field: &'static str,
    /// The words before the identifier of a variant of an enum whose variants
    /// are all unit variants.
    pub unit_variant: &'static str,
    /// The words before the identifier of a variant of any other enum.
    pub variant: &'static str,
    /// Checks the variants of the enum `name`. The last argument is `true` if
    /// every variant is a unit variant. [`distinct_variants`] rejects two
    /// variants with one [`variant_identifier`](NamingRules::variant_identifier).
    pub variants: VariantCheck,
}

/// The check of the variants of one enum: see [`IdentifierCheck::variants`].
pub(crate) type VariantCheck = fn(
    &NamingRules,
    &IdentifierCheck,
    &QualifiedTypeName,
    &BTreeMap<u32, Named<VariantFormat>>,
    bool,
) -> io::Result<()>;

/// Reject a registry in which two variants of one enum, or two fields of one
/// struct or struct variant, would get the same identifier.
///
/// For each type in the registry, in order, this checks the fields of a
/// struct, or the variants of an enum and then the fields of each struct
/// variant.
///
/// Run before anything is written, so a failing registry produces no output.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`] naming the first two names that
/// collide.
#[cfg_attr(
    not(any(feature = "kotlin", feature = "swift", feature = "csharp")),
    allow(dead_code)
)]
pub(crate) fn check_identifiers(
    registry: &Registry,
    rules: &NamingRules,
    check: &IdentifierCheck,
) -> io::Result<()> {
    let check_fields = |owner: Owner<'_>, display: String, fields: &[Named<Format>]| {
        check_distinct(
            rules,
            "field",
            display,
            check.field,
            fields
                .iter()
                .map(|f| (f.name.as_str(), rules.member_identifier(owner, &f.name))),
        )
    };

    for (name, container) in registry {
        match Shape::of_container(container) {
            Shape::Struct(fields) => {
                check_fields(
                    Owner::Container(&name.name),
                    (check.owner)(name, None),
                    fields,
                )?;
            }
            shape @ Shape::Enum(variants) => {
                (check.variants)(rules, check, name, variants, shape.all_unit())?;
                for variant in variants.values() {
                    if let VariantFormat::Struct(fields) = &variant.value {
                        check_fields(
                            Owner::Variant(&name.name, &variant.name),
                            (check.owner)(name, Some(&variant.name)),
                            fields,
                        )?;
                    }
                }
            }
            Shape::Unit | Shape::NewType(_) | Shape::Tuple(_) => {}
        }
    }
    Ok(())
}

/// Rejects two variants of the enum `name` with one
/// [`variant_identifier`](NamingRules::variant_identifier).
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`] naming the first two variants that
/// collide.
#[cfg_attr(not(any(feature = "kotlin", feature = "csharp")), allow(dead_code))]
pub(crate) fn distinct_variants(
    rules: &NamingRules,
    check: &IdentifierCheck,
    name: &QualifiedTypeName,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    all_unit: bool,
) -> io::Result<()> {
    check_distinct(
        rules,
        "variant",
        (check.owner)(name, None),
        if all_unit {
            check.unit_variant
        } else {
            check.variant
        },
        variants.values().map(|v| {
            (
                v.name.as_str(),
                rules.variant_identifier(&name.name, &v.name, all_unit),
            )
        }),
    )
}

/// Rejects the first two of `names` that become one identifier. Each item is
/// a Rust name and its identifier, and each name is a `noun` (`"field"` or
/// `"variant"`) of `owner`.
///
/// The error names `owner` as it displays, and the identifier as `what`
/// followed by the identifier in backticks. So `what` is empty, or a noun
/// phrase with a space at its end, such as `"the property "`.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`] naming the two names.
#[cfg_attr(
    not(any(feature = "kotlin", feature = "swift", feature = "csharp")),
    allow(dead_code)
)]
pub(crate) fn check_distinct<'a>(
    rules: &NamingRules,
    noun: &str,
    owner: impl fmt::Display,
    what: &str,
    names: impl IntoIterator<Item = (&'a str, String)>,
) -> io::Result<()> {
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    for (name, identifier) in names {
        if let Some(first) = seen.get(&identifier) {
            return Err(collision(
                rules,
                noun,
                &owner,
                what,
                [first, name],
                &identifier,
            ));
        }
        seen.insert(identifier, name);
    }
    Ok(())
}

/// The error for two names, each a `noun` of `owner`, that both become
/// `identifier`. The arguments are those of [`check_distinct`].
pub(crate) fn collision(
    rules: &NamingRules,
    noun: &str,
    owner: &dyn fmt::Display,
    what: &str,
    [first, second]: [&str; 2],
    identifier: &str,
) -> io::Error {
    invalid(format!(
        "{lang}: {noun}s `{first}` and `{second}` of {owner} would both become \
         {what}`{identifier}`; rename one of them with #[facet(rename = \"...\")]",
        lang = rules.language,
    ))
}

/// `name` with every character that cannot appear in an identifier replaced
/// by `_`, and a `_` in front if it starts with a digit, so that a name
/// renamed to `"on-hold"`, `"with space"` or `"2fa"` can be written as
/// `on_hold`, `with_space` or `_2fa`. A name that is already an identifier is
/// borrowed unchanged.
///
/// Only the identifier changes: the wire name is still the name itself.
#[cfg_attr(not(feature = "kotlin"), allow(dead_code))]
pub(crate) fn sanitize_identifier(name: &str) -> Cow<'_, str> {
    let leading_digit = name.starts_with(|c: char| c.is_ascii_digit());
    if !leading_digit && name.chars().all(is_identifier_char) {
        return Cow::Borrowed(name);
    }
    let mut out = String::with_capacity(name.len() + 1);
    if leading_digit {
        out.push('_');
    }
    out.extend(
        name.chars()
            .map(|c| if is_identifier_char(c) { c } else { '_' }),
    );
    Cow::Owned(out)
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORDS: &[&str] = &["class", "default", "let"];

    fn identity(name: &str) -> String {
        name.to_string()
    }

    const fn rules(escape_style: EscapeStyle) -> NamingRules {
        NamingRules {
            language: "Test",
            reserved_words: WORDS,
            escape_style,
            forbidden_types: &[],
            forbidden_members: &[],
            format_bound_types: &[],
            type_case: identity,
            member_case: identity,
            member_identifier: |_, member| member.to_string(),
            variant_identifier: |_, variant, _| variant.to_string(),
            variants_are_types: false,
            numbered_components_forbidden: false,
            leading_digit_forbidden: false,
        }
    }

    const BACKTICKS: NamingRules = rules(EscapeStyle::Backticks);
    const AT_PREFIX: NamingRules = rules(EscapeStyle::AtPrefix);
    const UNDERSCORE: NamingRules = rules(EscapeStyle::UnderscoreSuffix);

    #[test]
    fn escapes_only_reserved_words() {
        assert_eq!(BACKTICKS.escape("default"), "`default`");
        assert_eq!(BACKTICKS.escape("name"), "name");
        assert_eq!(AT_PREFIX.escape("default"), "@default");
        assert_eq!(AT_PREFIX.escape("name"), "name");
        assert_eq!(UNDERSCORE.escape("let"), "let_");
        assert_eq!(UNDERSCORE.escape("name"), "name");
    }

    #[test]
    fn escaping_is_idempotent() {
        for rules in [&BACKTICKS, &AT_PREFIX, &UNDERSCORE] {
            let once = rules.escape("default").into_owned();
            assert_eq!(rules.escape(&once), once);
        }
    }

    #[test]
    fn non_reserved_words_are_borrowed() {
        assert!(matches!(BACKTICKS.escape("name"), Cow::Borrowed(_)));
    }

    const TABLE: &[(&str, &str)] = &[
        ("ArrayList", "kotlin.collections.ArrayList"),
        ("List", "kotlin.collections.List"),
        ("Set", "kotlin.collections.Set"),
    ];

    fn shadowed<'a>(names: &'a [&'a str]) -> impl Fn(&str) -> bool + 'a {
        move |name: &str| names.contains(&name)
    }

    #[test]
    fn qualify_rewrites_only_shadowed_entries() {
        assert_eq!(
            qualify("Set", TABLE, shadowed(&["Set"])),
            "kotlin.collections.Set"
        );
        assert_eq!(qualify("List", TABLE, shadowed(&["Set"])), "List");
        assert_eq!(qualify("Unit", TABLE, shadowed(&["Unit"])), "Unit");
    }

    #[test]
    fn qualify_helper_is_a_no_op_when_nothing_is_shadowed() {
        let src = "fun <T> List<T>.serialize()";
        assert!(matches!(
            qualify_helper(src, TABLE, shadowed(&[])),
            Cow::Borrowed(_)
        ));
    }

    #[test]
    fn qualify_helper_respects_word_boundaries() {
        assert_eq!(
            qualify_helper("fun <T> List<T>.serialize()", TABLE, shadowed(&["List"])),
            "fun <T> kotlin.collections.List<T>.serialize()"
        );
        // A longer identifier that merely starts with the bare name is left
        // alone — `ArrayList` has its own entry.
        assert_eq!(
            qualify_helper(
                "val list = ArrayList<T>(capacity)",
                TABLE,
                shadowed(&["List"])
            ),
            "val list = ArrayList<T>(capacity)"
        );
        assert_eq!(
            qualify_helper(
                "val list = ArrayList<T>(capacity)",
                TABLE,
                shadowed(&["ArrayList"])
            ),
            "val list = kotlin.collections.ArrayList<T>(capacity)"
        );
        // Nor is a bare name that sits inside a longer identifier.
        assert_eq!(
            qualify_helper(
                "deserializer.deserializeListOf {}",
                TABLE,
                shadowed(&["List"])
            ),
            "deserializer.deserializeListOf {}"
        );
        // An already-qualified path is not qualified again.
        assert_eq!(
            qualify_helper("kotlin.collections.List<T>", TABLE, shadowed(&["List"])),
            "kotlin.collections.List<T>"
        );
    }

    #[test]
    fn qualify_helper_rewrites_every_occurrence() {
        assert_eq!(
            qualify_helper("Set<T> to Set<U>", TABLE, shadowed(&["Set"])),
            "kotlin.collections.Set<T> to kotlin.collections.Set<U>"
        );
    }

    #[test]
    fn word_lists_are_sorted_for_binary_search() {
        for word in WORDS {
            assert!(BACKTICKS.is_reserved(word));
        }
    }
}
