//! AST-to-C# source rendering.
//!
//! This module implements [`Emitter<CSharp>`](super::super::Emitter) for each
//! node type in the format AST, turning abstract type descriptions into
//! idiomatic C# code.
//!
//! # Emitter implementations
//!
//! | AST node | C# output |
//! |---|---|
//! | [`Module`] | `using` directives, file-scoped `namespace` declaration |
//! | [`Container`] | `sealed record`, `partial class : ObservableObject`, `public enum`, or `abstract record` + `sealed record` variant hierarchy |
//! | [`Named<Format>`](Named) | `[ObservableProperty]` private field (+ `[JsonPropertyName]` for JSON) |
//! | [`Format`] | Inline type expression (`int`, `string`, `ObservableCollection<T>`, …) |
//! | [`Doc`] | `///` XML doc comments with a `<summary>` element, written by [`write_doc`](crate::generation::csharp::write_doc), and a `<param>` element for each field of a struct variant |
//!
//! # C# type mapping
//!
//! The [`Format`] emitter maps Rust/reflection types to C# equivalents:
//! `I32` → `int`, `I64` → `long`, `U8` → `byte`, `Str` → `string`,
//! `Bytes` → `byte[]`, `Seq(T)` → `ObservableCollection<T>`,
//! `Set(T)` → `HashSet<T>`, `Map(K,V)` → `Dictionary<K, V>`,
//! `Option(T)` → `T?`, tuples → `(T1, T2, …)`, `TupleArray` → `T[]`,
//! `Unit` → `Unit` (custom readonly record struct).
//!
//! # Plugin-dependent output
//!
//! The [`CSharp`] language tag carries a list of [`EmitterPlugin`]s. All
//! encoding-specific behaviour is delegated to those plugins — the emitter
//! itself contains no encoding checks. For example:
//!
//! - `JsonPlugin` supplies `System.Text.Json` annotations (`[JsonConverter]`,
//!   `[JsonPropertyName]`), a `JsonConverter` for each type, and `JsonSerde`
//!   static helper methods.
//! - `BincodePlugin` supplies `IFacetSerializable`/`IFacetDeserializable<T>`
//!   interface implementations with `Serialize`/`Deserialize` methods and
//!   `BincodeSerialize`/`BincodeDeserialize` wrappers.
//! - With no plugins, only plain MVVM type declarations are emitted.
//!
//! # Feature helpers via `FacetHelpers.cs`
//!
//! Like Kotlin, Swift, and TypeScript, C# uses reusable helper functions for
//! serializing/deserializing generic container types (collections, maps,
//! options, arrays). Instead of per-module snippet files (as the other
//! languages use), C# places these helpers in a single shared runtime file
//! (`Facet/Runtime/Bincode/FacetHelpers.cs`). This works because C#
//! file-scoped namespaces and `using` directives make a helper class in
//! `Facet.Runtime.Bincode` accessible from any generated namespace without
//! duplication. The generated code calls helpers with lambdas rather than
//! emitting inline loops, e.g.:
//!
//! ```csharp
//! FacetHelpers.SerializeCollection(Items, serializer, (item, s) => s.SerializeStr(item));
//! var items = FacetHelpers.DeserializeList(deserializer, d => d.DeserializeStr());
//! ```

use super::naming::{
    backing_field, builtin, enum_member_name, format_qualified_type_name, global_name,
    struct_properties, variant_properties, variant_record_name,
};
use std::{
    borrow::Cow,
    collections::BTreeMap,
    io::{Result, Write},
    sync::Arc,
};

use crate::Registry;

use heck::{ToLowerCamelCase, ToUpperCamelCase};

use crate::{
    generation::{
        CodeGeneratorConfig, Container, Emitter,
        collision::{TypeName, VariantName},
        indent::{IndentWrite, Newlines},
        module::Module,
        plugin::{EmitContext, EmitterPlugin, any_plugin, collect_from_plugins},
    },
    reflection::format::{
        ContainerFormat, Doc, Format, FormatHolder, Named, QualifiedTypeName, VariantFormat,
    },
};

/// Language tag for C#.
///
/// Passed to every [`Emitter`](super::super::Emitter) implementation.
/// All encoding-specific behaviour is delegated to plugins — the emitter
/// itself contains no encoding checks.
#[derive(Debug, Clone)]
pub struct CSharp {
    /// The code-generator configuration (namespace, feature flags, etc.).
    pub(crate) config: CodeGeneratorConfig,
    /// Plugins to apply during code generation.
    pub(crate) plugins: Vec<Arc<dyn EmitterPlugin<Self>>>,
}

impl CSharp {
    /// Create a [`CSharp`] language tag with no plugins.
    ///
    /// To add plugins, call [`with_plugin`](Self::with_plugin) after construction.
    #[must_use]
    pub fn new(config: &CodeGeneratorConfig, _registry: &Registry) -> Self {
        Self {
            config: config.clone(),
            plugins: vec![],
        }
    }

    /// Access the code-generator configuration.
    #[must_use]
    pub const fn config(&self) -> &CodeGeneratorConfig {
        &self.config
    }

    /// Append a plugin to this language tag's plugin list.
    ///
    /// Useful for adding custom plugins on top of the defaults returned by
    /// [`new`](Self::new).
    #[must_use]
    pub fn with_plugin(mut self, plugin: Arc<dyn EmitterPlugin<Self>>) -> Self {
        self.plugins.push(plugin);
        self
    }

    /// Access the plugin list.
    #[must_use]
    pub fn plugins(&self) -> &[Arc<dyn EmitterPlugin<Self>>] {
        &self.plugins
    }
}

/// Write the module header — the `using` directives (built-in,
/// plugin-provided, and the caller's `extra_imports`, each a whole
/// `using …;` directive) and the file-scoped `namespace` declaration.
///
/// Shared by [`Module`]'s emitter and by the generator when it renders a
/// plugin's companion file, which needs the same header but none of the module
/// helpers (they are declared once, in the module file).
///
/// # Errors
///
/// Returns an error if writing to `w` fails.
pub(crate) fn write_module_header<W: IndentWrite>(
    w: &mut W,
    config: &CodeGeneratorConfig,
    lang: &CSharp,
    extra_imports: &[String],
) -> Result<()> {
    let CodeGeneratorConfig { module_name, .. } = config;
    writeln!(w, "using CommunityToolkit.Mvvm.ComponentModel;")?;
    writeln!(w, "using Facet.Runtime.Serde;")?;
    writeln!(w, "using System.Collections.Generic;")?;
    writeln!(w, "using System.Collections.ObjectModel;")?;
    // Plugin-provided using directives (e.g. Facet.Runtime.Json / Bincode).
    for plugin in lang.plugins() {
        for import in plugin.imports(config) {
            writeln!(w, "{import}")?;
        }
    }
    for import in extra_imports {
        writeln!(w, "{import}")?;
    }
    writeln!(w)?;
    writeln!(w, "namespace {};", namespace_name(module_name))
}

impl Emitter<CSharp> for Module {
    fn write<W: IndentWrite>(&self, w: &mut W, lang: &CSharp) -> Result<()> {
        write_module_header(w, self.config(), lang, &[])?;
        // Plugin module helpers (e.g. UuidSerde from BincodePlugin).
        // These are emitted per-module file rather than into a shared runtime
        // file because they reference types (e.g. Guid) that may not be in
        // scope in the shared runtime namespace.
        for plugin in lang.plugins() {
            plugin.module_helpers(w, self.config())?;
        }
        writeln!(w)
    }
}

impl Emitter<CSharp> for Container<'_> {
    fn write<W: IndentWrite>(&self, w: &mut W, lang: &CSharp) -> Result<()> {
        let Container {
            name: QualifiedTypeName { namespace: _, name },
            format,
        } = self;

        match format {
            ContainerFormat::UnitStruct(doc) => write_sealed_record(w, self, name, doc, lang),
            ContainerFormat::NewTypeStruct(format, doc) => write_class(
                w,
                self,
                name,
                &[Named::new(format, "value".to_string())],
                doc,
                lang,
            ),
            ContainerFormat::TupleStruct(formats, doc) => {
                write_class(w, self, name, &named(formats), doc, lang)
            }
            ContainerFormat::Struct(fields, doc) => {
                if fields.is_empty() {
                    write_sealed_record(w, self, name, doc, lang)
                } else {
                    write_class(w, self, name, fields, doc, lang)
                }
            }
            ContainerFormat::Enum(variants, _, doc) => {
                let all_unit_variants = variants
                    .values()
                    .all(|variant| matches!(variant.value, VariantFormat::Unit));
                if all_unit_variants {
                    write_enum(w, self, name, variants, doc, lang)
                } else {
                    let variant_list: Vec<_> = variants.values().cloned().collect();
                    write_variant_record_hierarchy(w, self, name, &variant_list, doc, lang)
                }
            }
        }
    }
}

/// Scan the registry (if available) and collect the **names** of every enum
/// whose variants are all [`VariantFormat::Unit`] (C-style enums).
///
/// These enums are emitted as plain C# `enum` types rather than class
/// hierarchies, so their bincode serialization must go through a static
/// `{Enum}Bincode` helper class instead of instance methods.
///
/// We collect bare type names (`String`) rather than full
/// [`QualifiedTypeName`]s because `update_qualified_names` rewrites the
/// namespace on `Format::TypeName` references without touching registry keys.
/// Within a single module the bare name is unambiguous (types are grouped by
/// namespace via `module::split`).
impl Emitter<CSharp> for Named<Format> {
    /// Write a field declaration without plugin annotations.
    ///
    /// In the code-generation pipeline, fields inside `write_class` are
    /// rendered via `write_field` instead, which also calls
    /// `plugin.field_annotations()`. This impl is kept for completeness.
    fn write<W: IndentWrite>(&self, w: &mut W, lang: &CSharp) -> Result<()> {
        self.doc.write(w, lang)?;
        writeln!(w, "[ObservableProperty]")?;
        writeln!(
            w,
            "private {} _{};",
            csharp_type(&self.value, &lang.config),
            self.name.to_lower_camel_case()
        )
    }
}

/// Write a single field declaration, including plugin-provided annotations
/// (e.g. `[JsonPropertyName]`).
fn write_field<W: IndentWrite>(
    w: &mut W,
    field: &Named<Format>,
    ctx: &EmitContext<'_>,
    lang: &CSharp,
) -> Result<()> {
    field.doc.write(w, lang)?;
    for annotation in collect_from_plugins(lang.plugins(), |p| p.field_annotations(field, ctx)) {
        writeln!(w, "{annotation}")?;
    }
    writeln!(w, "[ObservableProperty]")?;
    writeln!(
        w,
        "private {} {};",
        csharp_type(&field.value, &lang.config),
        backing_field(ctx.name(), &field.name)
    )
}

impl Emitter<CSharp> for Doc {
    fn write<W: IndentWrite>(&self, w: &mut W, _lang: &CSharp) -> Result<()> {
        super::doc::write_doc(w, self.comments())
    }
}

fn write_sealed_record<W: IndentWrite>(
    w: &mut W,
    container: &Container<'_>,
    name: &str,
    doc: &Doc,
    lang: &CSharp,
) -> Result<()> {
    doc.write(w, lang)?;

    let record_name = name.to_upper_camel_case();
    let ctx = EmitContext::top_level(container, &lang.config);
    write_type_annotations(w, &ctx, lang)?;

    let conformances = collect_from_plugins(lang.plugins(), |p| p.type_conformances(&ctx));
    let conforms = if conformances.is_empty() {
        String::new()
    } else {
        format!(" : {}", conformances.join(", "))
    };

    if !any_plugin(lang.plugins(), |p| p.has_type_body(&ctx)) {
        writeln!(w, "public sealed record {record_name}{conforms};")?;
        return write_after_type(w, &ctx, lang);
    }

    write!(w, "public sealed record {record_name}{conforms} ")?;
    {
        let mut w = w.block(Newlines::BOTH)?;
        for plugin in lang.plugins() {
            plugin.type_body(&mut w as &mut dyn IndentWrite, &ctx)?;
        }
    }

    write_after_type(w, &ctx, lang)
}

/// Write the plugin type annotations (e.g. `[JsonConverter(…)]`) for a
/// top-level type, each on its own line.
fn write_type_annotations<W: IndentWrite>(
    w: &mut W,
    ctx: &EmitContext<'_>,
    lang: &CSharp,
) -> Result<()> {
    for annotation in collect_from_plugins(lang.plugins(), |p| p.type_annotations(ctx)) {
        writeln!(w, "{annotation}")?;
    }
    Ok(())
}

/// Run the plugin `after_type` hook for a top-level type, at the indentation
/// level of the type declaration itself.
fn write_after_type<W: IndentWrite>(w: &mut W, ctx: &EmitContext<'_>, lang: &CSharp) -> Result<()> {
    for plugin in lang.plugins() {
        plugin.after_type(w as &mut dyn IndentWrite, ctx)?;
    }
    Ok(())
}

fn write_class<W: IndentWrite>(
    w: &mut W,
    container: &Container<'_>,
    name: &str,
    fields: &[Named<Format>],
    doc: &Doc,
    lang: &CSharp,
) -> Result<()> {
    doc.write(w, lang)?;

    let class_name = name.to_upper_camel_case();
    let ctx = EmitContext::top_level(container, &lang.config);
    write_type_annotations(w, &ctx, lang)?;

    let conformances = collect_from_plugins(lang.plugins(), |p| p.type_conformances(&ctx));
    let conforms = if conformances.is_empty() {
        String::new()
    } else {
        format!(", {}", conformances.join(", "))
    };

    write!(
        w,
        "public partial class {class_name} : ObservableObject{conforms} "
    )?;

    let has_plugin_body = any_plugin(lang.plugins(), |p| p.has_type_body(&ctx));

    if fields.is_empty() && !has_plugin_body {
        let _ = w.block(Newlines::CLOSE)?;
        return write_after_type(w, &ctx, lang);
    }

    {
        let mut w = w.block(Newlines::BOTH)?;
        for field in fields {
            write_field(&mut w, field, &ctx, lang)?;
        }

        for plugin in lang.plugins() {
            if plugin.has_type_body(&ctx) {
                if !fields.is_empty() {
                    writeln!(w)?;
                }
                plugin.type_body(&mut w as &mut dyn IndentWrite, &ctx)?;
            }
        }
    }

    write_after_type(w, &ctx, lang)
}

fn write_enum<W: IndentWrite>(
    w: &mut W,
    container: &Container<'_>,
    name: &str,
    variants: &std::collections::BTreeMap<u32, Named<VariantFormat>>,
    doc: &Doc,
    lang: &CSharp,
) -> Result<()> {
    let enum_name = name.to_upper_camel_case();
    let ctx = EmitContext::top_level(container, &lang.config);

    doc.write(w, lang)?;
    write_type_annotations(w, &ctx, lang)?;

    write!(w, "public enum {enum_name} ")?;
    {
        let mut w = w.block(Newlines::BOTH)?;
        let len = variants.len();
        for (index, variant) in variants.values().enumerate() {
            variant.doc.write(&mut w, lang)?;
            write!(w, "{}", enum_member_name(&variant.name))?;
            if index + 1 < len {
                writeln!(w, ",")?;
            } else {
                writeln!(w)?;
            }
        }
    }

    // After-type content from plugins (e.g. {EnumName}Bincode static class).
    write_after_type(w, &ctx, lang)
}

fn write_variant_record_hierarchy<W: IndentWrite>(
    w: &mut W,
    container: &Container<'_>,
    name: &str,
    variants: &[Named<VariantFormat>],
    doc: &Doc,
    lang: &CSharp,
) -> Result<()> {
    let base_name = name.to_upper_camel_case();
    let ctx = EmitContext::top_level(container, &lang.config);

    doc.write(w, lang)?;
    write_type_annotations(w, &ctx, lang)?;

    // Type conformances from plugins (e.g. IFacetSerializable, IFacetDeserializable<T>).
    let conformances = collect_from_plugins(lang.plugins(), |p| p.type_conformances(&ctx));
    let conforms = if conformances.is_empty() {
        String::new()
    } else {
        format!(" : {}", conformances.join(", "))
    };

    // `partial` is required when bincode is active — variant partial records must
    // re-open the primary record declaration to add the Serialize override.
    let partial = if conformances.is_empty() {
        ""
    } else {
        " partial"
    };

    write!(w, "public abstract record {base_name}{conforms} ")?;
    {
        let mut w = w.block(Newlines::BOTH)?;
        write_variant_records(&mut w, name, variants, partial, lang)?;

        // Plugin type bodies (JSON helpers or Bincode abstract method +
        // partial record overrides).
        for plugin in lang.plugins() {
            plugin.type_body(&mut w as &mut dyn IndentWrite, &ctx)?;
        }
    }

    write_after_type(w, &ctx, lang)
}

/// Write the `sealed record` declaration for each variant of an
/// `abstract record` hierarchy.
///
/// Every variant record is a nested type of the base record, so inside the
/// hierarchy a variant's name hides a type of the same name
/// (redbadger/facet-generate#174). A type named like a variant is written
/// through its `global::` name, and a positional property named like one is
/// declared again with `new`: otherwise the record would take the inherited
/// nested type for the property (CS8866). A record named like the enum is
/// renamed, by [`variant_record_name`], and a property named like its own
/// record is renamed, by [`variant_properties`]. None of these changes a
/// record that doesn't clash.
fn write_variant_records<W: IndentWrite>(
    w: &mut W,
    name: &str,
    variants: &[Named<VariantFormat>],
    partial: &str,
    lang: &CSharp,
) -> Result<()> {
    let base_name = name.to_upper_camel_case();
    let nested: Vec<String> = variants
        .iter()
        .map(|variant| variant_record_name(name, &variant.name))
        .collect();
    let render = |format: &Format| csharp_type_in(format, &lang.config, &nested);

    for (variant, variant_name) in variants.iter().zip(&nested) {
        let properties: Vec<(String, String)> = variant_properties(name, variant)
            .into_iter()
            .map(|(name, format)| (render(format), name))
            .collect();
        // Only the fields of a struct variant have docs. A positional
        // parameter takes its doc from a `<param>` element on the record.
        let params: Vec<(&str, &[String])> = match &variant.value {
            VariantFormat::Struct(fields) => properties
                .iter()
                .zip(fields)
                .map(|((_, name), field)| (name.as_str(), field.doc.comments()))
                .collect(),
            _ => vec![],
        };
        super::doc::write_doc_with_params(w, variant.doc.comments(), &params)?;
        let parameters = properties
            .iter()
            .map(|(ty, name)| format!("{ty} {name}"))
            .collect::<Vec<_>>()
            .join(", ");
        write!(
            w,
            "public sealed{partial} record {variant_name}({parameters}) : {base_name}"
        )?;

        let hiding: Vec<_> = properties
            .iter()
            .filter(|(_, name)| nested.contains(name))
            .collect();
        if hiding.is_empty() {
            writeln!(w, ";")?;
        } else {
            write!(w, " ")?;
            let mut w = w.block(Newlines::BOTH)?;
            for (ty, name) in hiding {
                // An explicit property does not take the doc of its `<param>`.
                if let Some((_, comments)) = params.iter().find(|(param, _)| param == name) {
                    super::doc::write_doc(&mut w, comments)?;
                }
                writeln!(w, "public new {ty} {name} {{ get; init; }} = {name};")?;
            }
        }
        writeln!(w)?;
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Public helpers for plugin authors
// ---------------------------------------------------------------------------

/// Render `format` as the C# type expression the emitter would use for a
/// property of that type — for example `int`, `ObservableCollection<string>`,
/// `Foo?`, `Dictionary<string, Bar>`, or `Example.Other.Child` for a type in
/// namespace `other` of root package `Example`.
///
/// The type names in `format` must be in the emitter's spelling, which roots
/// every other namespace at the root package: a format from [`EmitContext`]
/// already is, and a name a plugin knows from elsewhere goes through
/// [`requalify`] first. A registry-spelled `Named("other")/Child` would
/// render as a bare `Other.Child`.
///
/// `config` supplies the set of type names the module declares, so a builtin
/// a declaration shadows (`HashSet`, `Dictionary`, …) is written with its
/// `global::` qualified name.
#[must_use]
pub fn render_type(format: &Format, config: &CodeGeneratorConfig) -> String {
    csharp_type(format, config)
}

/// The spelling the emitter gives a reference to `name`, a type name in
/// registry spelling, from the module `config` describes.
///
/// Before emitting a module the generator rewrites every type reference in its
/// registry with this rule, which roots every namespace at the root package
/// (the parent the installer nested the module under, or the module itself):
///
/// - a type of the module's own namespace is written bare
///   (`Named("kit")/Row` → `Row` inside `Example.Shared.Kit`);
/// - a type of any other namespace is qualified with the root package
///   (`Named("kit")/Row` → `Named("Example.Shared.kit")/Row`, rendered
///   `Example.Shared.Kit.Row`);
/// - a ROOT type is qualified with the root package from a namespaced module,
///   and from a root module whose name is dotted (`Root/Event` →
///   `Named("Example.Shared")/Event`, rendered `Example.Shared.Event`), and
///   stays bare in an undotted root module (`Example`).
///
/// # Registry spelling and emitter spelling
///
/// The formats a plugin receives through [`EmitContext`] are already
/// requalified. A name a plugin knows from elsewhere is in registry spelling —
/// the key of the [`container`](EmitContext::container) being emitted, a name
/// the plugin built itself, or a type name inside a format from
/// [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of) —
/// and must go through `requalify` (a whole format through
/// [`requalify_format`]) before it is passed to [`render_type`],
/// [`write_serialize_value`](crate::generation::bincode::csharp::write_serialize_value),
/// [`CodeGeneratorConfig::is_enum`] /
/// [`is_unit_enum`](CodeGeneratorConfig::is_unit_enum), or any other function
/// that expects the emitter's spelling. Without it an enum lookup misses: for
/// a property `Event` of the ROOT all-unit enum `Event` in `Example.Shared`,
/// `write_serialize_value` writes `Event.Serialize(serializer);`, a method a
/// C# `enum` does not have, instead of
/// `Example.Shared.EventBincode.Serialize(Event, serializer);`.
///
/// To requalify every type name inside a format, use [`requalify_format`].
/// If the generator has external namespace mappings, give the plugin a
/// [`CSharpConfig`](super::CSharpConfig) with the same mappings. Then use
/// [`CSharpConfig::requalify`](super::CSharpConfig::requalify) instead.
/// This helper uses the default root-package rules without external mappings.
///
/// Apply it once, to a registry-spelled name: it is not idempotent. A second
/// pass roots an already-rooted name at the root package again
/// (`Example.Shared.Example.Shared.Event`).
#[must_use]
pub fn requalify(config: &CodeGeneratorConfig, name: &QualifiedTypeName) -> QualifiedTypeName {
    super::generator::CSharpCodeGenerator::requalify(config, name)
}

/// Requalifies every type name in `format` with [`requalify`], as the
/// generator does to each container of the module before emitting it.
///
/// Apply it exactly once, to a format in registry spelling such as one from
/// [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of).
/// The formats in [`EmitContext`] are already requalified; requalifying one
/// again nests the root package (`Example.Shared.Example.Shared.Event`).
///
/// ```
/// use facet_generate::{
///     generation::{CodeGeneratorConfig, csharp},
///     reflection::format::{Format, QualifiedTypeName},
/// };
///
/// let config = CodeGeneratorConfig::new("Example.Shared".to_string());
///
/// let event = QualifiedTypeName::root("Event".to_string());
/// let mut format = Format::Option(Box::new(Format::TypeName(event)));
/// csharp::requalify_format(&config, &mut format);
///
/// assert_eq!(csharp::render_type(&format, &config), "Example.Shared.Event?");
/// ```
pub fn requalify_format(config: &CodeGeneratorConfig, format: &mut Format) {
    super::generator::CSharpCodeGenerator::requalify_type_names(config, format);
}

/// Gives the free functions [`requalify`] and [`requalify_format`] on the
/// language tag `CSharp`.
///
/// If the generator has external namespace mappings, do not use this
/// implementation. Use
/// [`CSharpConfig::requalify`](crate::generation::csharp::CSharpConfig::requalify),
/// [`CSharpConfig::requalify_format`](crate::generation::csharp::CSharpConfig::requalify_format)
/// and
/// [`CSharpConfig::requalify_enums`](crate::generation::csharp::CSharpConfig::requalify_enums)
/// instead, on a `CSharpConfig` with the same mappings. This implementation
/// uses the root-package rules without mappings. So for a name in a mapped
/// namespace, it gives a different spelling from the generator.
impl crate::generation::plugin::Requalify for CSharp {
    fn requalify(config: &CodeGeneratorConfig, name: &QualifiedTypeName) -> QualifiedTypeName {
        requalify(config, name)
    }

    fn requalify_format(config: &CodeGeneratorConfig, format: &mut Format) {
        requalify_format(config, format);
    }
}

/// Escapes an identifier when it is a reserved C# keyword.
///
/// C# verbatim identifiers preserve the identifier's spelling while allowing a
/// keyword to be used in declaration and reference positions. Contextual
/// keywords are intentionally omitted because the generated identifiers are
/// method locals, where those words are valid without escaping.
///
/// Plugins that generate parameter or local names from field or variant names
/// should route them through this so the result matches the emitter.
#[must_use]
pub fn escape_identifier(identifier: &str) -> Cow<'_, str> {
    super::naming::RULES.escape(identifier)
}

fn csharp_type(format: &Format, config: &CodeGeneratorConfig) -> String {
    csharp_type_in(format, config, &[])
}

/// [`render_type`] inside a type whose members named `hidden` would hide a
/// type of the same name: such a type is written through its `global::` name.
pub(crate) fn render_type_hiding(
    format: &Format,
    config: &CodeGeneratorConfig,
    hidden: &[String],
) -> String {
    csharp_type_in(format, config, hidden)
}

/// The element of a one-element tuple, which C# declares as the element
/// itself (a `ValueTuple` needs two elements, CS8124), as Swift and Kotlin
/// do. Bincode writes it as the element, as Rust does, and JSON as a
/// one-element array.
pub(crate) fn unwrap_single(format: &Format) -> &Format {
    match format {
        Format::Tuple(formats) if formats.len() == 1 => unwrap_single(&formats[0]),
        format => format,
    }
}

/// Reject a registry that holds a tuple too long for the JSON converters, if one of `plugins` is
/// the JSON plugin.
///
/// The JSON converter of a tuple uses `FacetJson.Tuple`, which stops at
/// [`MAX_TUPLE_LEN`](crate::generation::json::csharp::MAX_TUPLE_LEN) elements. The type
/// declarations and the Bincode methods have no limit, so without the JSON plugin a tuple can
/// have any number of elements. A plugin is the JSON plugin if its
/// [`runtime_declarations`](EmitterPlugin::runtime_declarations) include the `FacetJson` class.
///
/// Run this check before anything is written, so that a registry that fails produces no output.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`](std::io::ErrorKind::InvalidInput) that names the
/// first type that holds such a tuple.
pub(crate) fn check_json_tuple_sizes(
    registry: &Registry,
    plugins: &[Arc<dyn EmitterPlugin<CSharp>>],
) -> Result<()> {
    use crate::generation::json::csharp::{FACET_JSON, MAX_TUPLE_LEN};

    let json = plugins.iter().any(|plugin| {
        plugin
            .runtime_declarations()
            .iter()
            .any(|declaration| declaration == FACET_JSON)
    });
    if !json {
        return Ok(());
    }
    crate::generation::tuple_size::check_tuple_sizes(
        registry,
        "C#",
        MAX_TUPLE_LEN,
        &format!(
            "the JSON runtime's `FacetJson.Tuple` converters stop at {MAX_TUPLE_LEN} elements"
        ),
    )
}

/// Reject a registry holding an `Option<Option<T>>`, which C# cannot declare:
/// `T??` is not a type (CS1519), and `Nullable<T>` cannot nest.
///
/// A wrapper type could keep bincode's `Some(None)` apart from `None`, but
/// `serde_json` writes both as `null`, so no representation round-trips JSON
/// with Rust either way. A one-element tuple is its element (see
/// [`unwrap_single`]), so `Option<(Option<T>,)>` is rejected too.
///
/// Run before anything is written, so a failing registry produces no output.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`](std::io::ErrorKind::InvalidInput)
/// naming the first type that holds one.
pub(crate) fn check_nested_options(registry: &Registry) -> Result<()> {
    for (name, container) in registry {
        let mut nested = false;
        // The visitor only fails on an unresolved variable, which a finished
        // registry never contains.
        let _ = container.visit(&mut |format| {
            if let Format::Option(inner) = format {
                nested |= matches!(unwrap_single(inner), Format::Option(_));
            }
            Ok(())
        });
        if nested {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "C#: {type_name} holds an `Option<Option<T>>`, which C# cannot declare \
                     (`T??`); wrap the inner option in a struct or an enum",
                    type_name = TypeName(name),
                ),
            ));
        }
    }
    Ok(())
}

/// Reject a registry in which two members of one C# type would get the same
/// name. This check rejects these cases:
///
/// - Two fields of one struct, or of one struct variant, that get the same
///   C# property name.
/// - Two variants of one data enum that get the same C# record name.
/// - Two variants of one unit enum that get the same C# `enum` member name.
///
/// The property names come from [`struct_properties`] and
/// [`variant_properties`], so this check sees each rename that they make. Both
/// `keys` and `keys_` become `Keys`. In `struct Keys`, the field `keys` becomes
/// `Keys_`, because it has the name of its struct, and `keys_` becomes `Keys_`
/// too. C# rejects a class with two members of the same name (CS0102). The
/// backing fields of the properties come from the same names, so this check
/// covers them too.
///
/// The record names come from [`variant_record_name`]. In `enum Event`, the
/// variant `Event` becomes the record `Event_`, and a variant `Event_` becomes
/// `Event_` too.
///
/// A unit enum is a C# `enum`, and its member names come from
/// [`enum_member_name`]. A member can have the name of its enum, so in
/// `enum Color`, the variants `Color` and `Color_` both become the member
/// `Color`.
///
/// Run before anything is written, so a registry that fails produces no
/// output.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`](std::io::ErrorKind::InvalidInput)
/// naming the first two fields or variants that collide. The error also names
/// the type or the struct variant that holds them, and the namespace of that
/// type or of the enum.
pub(crate) fn check_member_names(registry: &Registry) -> Result<()> {
    fn check<'a>(
        owner: impl std::fmt::Display,
        fields: impl IntoIterator<Item = &'a str>,
        properties: impl IntoIterator<Item = String>,
    ) -> Result<()> {
        let mut seen = BTreeMap::new();
        for (field, property) in fields.into_iter().zip(properties) {
            if let Some(first) = seen.insert(property.clone(), field) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!(
                        "C#: fields `{first}` and `{field}` of {owner} would both become the \
                         property `{property}`; rename one of them with \
                         #[facet(rename = \"...\")]"
                    ),
                ));
            }
        }
        Ok(())
    }

    for (name, container) in registry {
        let owner = &name.name;
        match container {
            ContainerFormat::Struct(fields, _) => check(
                TypeName(name),
                fields.iter().map(|f| f.name.as_str()),
                struct_properties(owner, fields),
            )?,
            ContainerFormat::Enum(variants, _, _) => {
                if variants
                    .values()
                    .all(|variant| matches!(variant.value, VariantFormat::Unit))
                {
                    // A unit enum is a C# `enum`, not a record hierarchy.
                    let mut members = BTreeMap::new();
                    for variant in variants.values() {
                        let member = enum_member_name(&variant.name);
                        if let Some(first) = members.insert(member.clone(), &variant.name) {
                            return Err(std::io::Error::new(
                                std::io::ErrorKind::InvalidInput,
                                format!(
                                    "C#: variants `{first}` and `{second}` of {owner} would \
                                     both become the enum member `{member}`; rename one of \
                                     them with #[facet(rename = \"...\")]",
                                    second = variant.name,
                                    owner = TypeName(name),
                                ),
                            ));
                        }
                    }
                    continue;
                }
                let mut records = BTreeMap::new();
                for variant in variants.values() {
                    let record = variant_record_name(owner, &variant.name);
                    if let Some(first) = records.insert(record.clone(), &variant.name) {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::InvalidInput,
                            format!(
                                "C#: variants `{first}` and `{second}` of {owner} would both \
                                 become the record `{record}`; rename one of them with \
                                 #[facet(rename = \"...\")]",
                                second = variant.name,
                                owner = TypeName(name),
                            ),
                        ));
                    }
                    if let VariantFormat::Struct(fields) = &variant.value {
                        check(
                            VariantName(name, &variant.name),
                            fields.iter().map(|f| f.name.as_str()),
                            variant_properties(owner, variant)
                                .into_iter()
                                .map(|(p, _)| p),
                        )?;
                    }
                }
            }
            ContainerFormat::UnitStruct(_)
            | ContainerFormat::NewTypeStruct(..)
            | ContainerFormat::TupleStruct(..) => {}
        }
    }
    Ok(())
}

/// Whether the C# type of `format` is a value type — a primitive, `Guid`, a
/// tuple, `Unit` or a C-style enum — so that its option is a `Nullable<T>`.
pub(crate) fn is_value_type(format: &Format, config: &CodeGeneratorConfig) -> bool {
    let format = unwrap_single(format);
    matches!(
        format,
        Format::Unit
            | Format::Bool
            | Format::I8
            | Format::I16
            | Format::I32
            | Format::I64
            | Format::I128
            | Format::U8
            | Format::U16
            | Format::U32
            | Format::U64
            | Format::U128
            | Format::F32
            | Format::F64
            | Format::Uuid
            | Format::Tuple(_)
    ) || matches!(format, Format::TypeName(name) if config.is_unit_enum(name))
}

/// [`csharp_type`] inside a type whose nested types are named `nested`: a type
/// whose first name segment is one of them is written through its `global::`
/// name, which they can't hide.
fn csharp_type_in(format: &Format, config: &CodeGeneratorConfig, nested: &[String]) -> String {
    let render = |format: &Format| csharp_type_in(format, config, nested);
    match format {
        Format::Variable(_) => unreachable!("placeholders should not get this far"),
        Format::TypeName(qualified_type_name) => {
            let name = format_qualified_type_name(qualified_type_name);
            let first = name.split('.').next().unwrap_or(&name);
            if nested.iter().any(|nested| nested == first) {
                global_name(&name, &qualified_type_name.namespace, config)
            } else {
                name
            }
        }
        Format::Unit => builtin("Unit", config).into_owned(),
        Format::Bool => "bool".to_string(),
        Format::I8 => "sbyte".to_string(),
        Format::I16 => "short".to_string(),
        Format::I32 => "int".to_string(),
        Format::I64 => "long".to_string(),
        Format::I128 => builtin("Int128", config).into_owned(),
        Format::U8 => "byte".to_string(),
        Format::U16 => "ushort".to_string(),
        Format::U32 => "uint".to_string(),
        Format::U64 => "ulong".to_string(),
        Format::U128 => builtin("UInt128", config).into_owned(),
        Format::F32 => "float".to_string(),
        Format::F64 => "double".to_string(),
        // A C# `char` is one UTF-16 code unit, which can't hold a Rust `char`
        // outside the BMP, such as an emoji. A string can hold any Unicode
        // scalar value, and the plugins check that it holds exactly one.
        Format::Char | Format::Str => "string".to_string(),
        Format::Bytes => "byte[]".to_string(),
        Format::Uuid => builtin("Guid", config).into_owned(),
        Format::Option(inner) => format!("{}?", render(inner)),
        Format::Seq(inner) => format!(
            "{}<{}>",
            builtin("ObservableCollection", config),
            render(inner)
        ),
        Format::Set(inner) => format!("{}<{}>", builtin("HashSet", config), render(inner)),
        Format::Map { key, value } => {
            format!(
                "{}<{}, {}>",
                builtin("Dictionary", config),
                render(key),
                render(value)
            )
        }
        Format::Tuple(formats) => {
            match formats.as_slice() {
                [] => return builtin("Unit", config).into_owned(),
                [format] => return render(format),
                _ => {}
            }
            let values = formats.iter().map(render).collect::<Vec<_>>().join(", ");
            format!("({values})")
        }
        Format::TupleArray { content, size: _ } => format!("{}[]", render(content)),
    }
}

fn namespace_name(namespace: &str) -> String {
    namespace
        .split('.')
        .map(str::to_upper_camel_case)
        .collect::<Vec<_>>()
        .join(".")
}

fn named<Format: Clone>(formats: &[Format]) -> Vec<Named<Format>> {
    formats
        .iter()
        .enumerate()
        .map(|(i, f)| Named::new(f, format!("field{i}")))
        .collect()
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_bincode;
#[cfg(test)]
mod tests_json;
