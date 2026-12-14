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
//! | [`Container`] | `sealed record`, `partial class : ObservableObject`, `public enum`, or `abstract record` + `sealed record` variant hierarchy (a variant record with a bytes, collection or tuple field compares it by content, see [Equality](#equality)) |
//! | [`Named<Format>`](Named) | `[ObservableProperty]` partial property, `required` unless the field is an `Option` (+ `[JsonPropertyName]` for JSON) |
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
//! # Equality
//!
//! C# compares a `byte[]`, an `ObservableCollection<T>`, a `HashSet<T>`, a
//! `Dictionary<K, V>`, a `T[]` and a tuple that holds one of them by
//! reference, but Rust compares these values by content. The record of a
//! variant with such a field (see [`needs_deep_equality`]) gets its own
//! `Equals` and `GetHashCode`, which compare the field with a comparer from
//! the runtime class `Facet.Runtime.Serde.StructuralEquality` (see
//! [`render_comparer`]). The Bincode and JSON plugins give the same comparer
//! to a `HashSet` or `Dictionary` that they read, for its elements or keys
//! (redbadger/facet-generate#347).
//!
//! A generated class compares by reference, as an `ObservableObject` does, so
//! a variant field whose type is a class compares by identity
//! (redbadger/facet-generate#350). A `HashSet<byte[]>` that the user makes
//! needs `StructuralEquality.Bytes` as its comparer.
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
//! - `BincodePlugin` supplies `IBincodeSerializable`/`IBincodeDeserializable<T>`
//!   interface implementations with `Serialize`/`Deserialize` methods and
//!   `BincodeSerialize`/`BincodeDeserialize` wrappers.
//! - With no plugins, only plain MVVM type declarations are emitted.
//!
//! # Feature helpers via `BincodeHelpers.cs`
//!
//! Like Kotlin, Swift, and TypeScript, C# uses reusable helper functions for
//! serializing/deserializing generic container types (collections, maps,
//! options, arrays). Instead of per-module snippet files (as the other
//! languages use), C# places these helpers in a single shared runtime file
//! (`Facet/Runtime/Bincode/BincodeHelpers.cs`). This works because C#
//! file-scoped namespaces and `using` directives make a helper class in
//! `Facet.Runtime.Bincode` accessible from any generated namespace without
//! duplication. The generated code calls helpers with lambdas rather than
//! emitting inline loops, e.g.:
//!
//! ```csharp
//! BincodeHelpers.SerializeCollection(Items, serializer, (item, s) => s.SerializeStr(item));
//! var items = BincodeHelpers.DeserializeList(deserializer, d => d.DeserializeStr());
//! ```

use super::naming::{
    self, builtin, format_qualified_type_name, global_name, namespace_name, variant_properties,
};
use std::{borrow::Cow, io::Result, sync::Arc};

use crate::Registry;

use heck::ToUpperCamelCase;

use crate::{
    generation::{
        CodeGeneratorConfig, Container, Emitter,
        collision::TypeName,
        indent::{self, IndentWrite},
        invalid,
        module::Module,
        plugin::{EmitContext, EmitterPlugin, any_plugin, collect_from_plugins},
        shape::{Shape, container_doc},
    },
    reflection::format::{Doc, Format, FormatHolder, Named, QualifiedTypeName, VariantFormat},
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

    /// Append clones of `plugins` to this language tag, in order.
    #[must_use]
    pub(crate) fn with_plugins(mut self, plugins: &[Arc<dyn EmitterPlugin<Self>>]) -> Self {
        self.plugins.extend(plugins.iter().cloned());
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
    let module_name = config.module_name();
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
        writeln!(w)?;
        // Plugin module helpers (e.g. UuidSerde from BincodePlugin).
        // These are emitted per-module file rather than into a shared runtime
        // file because they reference types (e.g. Guid) that may not be in
        // scope in the shared runtime namespace. Each helper ends with a
        // blank line.
        for plugin in lang.plugins() {
            plugin.module_helpers(w, self.config())?;
        }
        Ok(())
    }
}

impl Emitter<CSharp> for Container<'_> {
    fn write<W: IndentWrite>(&self, w: &mut W, lang: &CSharp) -> Result<()> {
        let Container {
            name: QualifiedTypeName { namespace: _, name },
            format,
        } = self;

        let shape = Shape::of_container(format);
        let doc = container_doc(format);
        match shape {
            Shape::Enum(variants) => {
                if shape.all_unit() {
                    write_enum(w, self, name, variants, doc, lang)
                } else {
                    let variant_list: Vec<_> = variants.values().cloned().collect();
                    write_variant_record_hierarchy(w, self, name, &variant_list, doc, lang)
                }
            }
            Shape::Unit | Shape::Struct([]) => write_sealed_record(w, self, name, doc, lang),
            Shape::NewType(_) | Shape::Tuple(_) | Shape::Struct(_) => {
                write_class(w, self, name, &shape.members(), doc, lang)
            }
        }
    }
}

/// Writes a field as an `[ObservableProperty]` partial property, after its doc
/// comment, without plugin annotations.
///
/// The generator does not call this impl. `write_class` writes each field with
/// `write_field`, which also writes the field annotations of each plugin and
/// gives the property its name in the class.
impl Emitter<CSharp> for Named<Format> {
    /// Write a field as a property, without plugin annotations.
    ///
    /// This impl does not know the class of the field, so the property name
    /// is the field name in `UpperCamelCase`, with no trailing underscore.
    fn write<W: IndentWrite>(&self, w: &mut W, lang: &CSharp) -> Result<()> {
        self.doc.write(w, lang)?;
        write_property(w, &self.value, &self.name.to_upper_camel_case(), lang)
    }
}

/// Write a single field as a property, including plugin-provided annotations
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
    write_property(
        w,
        &field.value,
        &naming::property_name(ctx.name(), &field.name),
        lang,
    )
}

/// Writes `[ObservableProperty]` and the partial property `property` of the
/// type `format`. The MVVM toolkit writes the implementation of the property.
///
/// The property is `required`, unless `format` is an `Option`. Thus code that
/// makes an instance must set each property that is not optional in an object
/// initializer, and the compiler knows that the property is not `null`
/// (redbadger/facet-generate#386).
fn write_property<W: IndentWrite>(
    w: &mut W,
    format: &Format,
    property: &str,
    lang: &CSharp,
) -> Result<()> {
    let required = if matches!(format, Format::Option(_)) {
        ""
    } else {
        "required "
    };
    writeln!(w, "[ObservableProperty]")?;
    writeln!(
        w,
        "public {required}partial {} {property} {{ get; set; }}",
        csharp_type(format, &lang.config)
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
    indent::block(w, |w| {
        for plugin in lang.plugins() {
            plugin.type_body(w, &ctx)?;
        }
        Ok(())
    })?;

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
        plugin.after_type(w, ctx)?;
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
        writeln!(w, "{{}}")?;
        return write_after_type(w, &ctx, lang);
    }

    indent::block(w, |w| {
        for field in fields {
            write_field(w, field, &ctx, lang)?;
        }

        for plugin in lang.plugins() {
            if plugin.has_type_body(&ctx) {
                if !fields.is_empty() {
                    writeln!(w)?;
                }
                plugin.type_body(w, &ctx)?;
            }
        }
        Ok(())
    })?;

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
    indent::block(w, |w| {
        let len = variants.len();
        for (index, variant) in variants.values().enumerate() {
            variant.doc.write(w, lang)?;
            write!(
                w,
                "{}",
                naming::RULES.variant_identifier(name, &variant.name, true)
            )?;
            if index + 1 < len {
                writeln!(w, ",")?;
            } else {
                writeln!(w)?;
            }
        }
        Ok(())
    })?;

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

    // Type conformances from plugins (e.g. IBincodeSerializable, IBincodeDeserializable<T>).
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
    indent::block(w, |w| {
        write_variant_records(w, name, variants, partial, lang)?;

        // Plugin type bodies (JSON helpers or Bincode abstract method +
        // partial record overrides), after a blank line.
        for plugin in lang.plugins() {
            if plugin.has_type_body(&ctx) && !variants.is_empty() {
                writeln!(w)?;
            }
            plugin.type_body(w, &ctx)?;
        }
        Ok(())
    })?;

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
/// renamed, by [`variant_record_name`](naming::variant_record_name), and a
/// property named like its own record is renamed, by [`variant_properties`].
/// None of these changes a record that doesn't clash.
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
        .map(|variant| naming::RULES.variant_identifier(name, &variant.name, false))
        .collect();
    let render = |format: &Format| csharp_type_in(format, &lang.config, &nested);

    for (index, (variant, variant_name)) in variants.iter().zip(&nested).enumerate() {
        if index > 0 {
            writeln!(w)?;
        }
        let formats = variant_properties(name, variant);
        let properties: Vec<(String, String)> = formats
            .iter()
            .map(|(name, format)| (render(format), name.clone()))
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
        let deep = formats
            .iter()
            .any(|(_, format)| needs_deep_equality(format));
        if hiding.is_empty() && !deep {
            writeln!(w, ";")?;
        } else {
            write!(w, " ")?;
            indent::block(w, |w| {
                for (ty, name) in &hiding {
                    // An explicit property does not take the doc of its `<param>`.
                    if let Some((_, comments)) = params.iter().find(|(param, _)| param == name) {
                        super::doc::write_doc(w, comments)?;
                    }
                    writeln!(w, "public new {ty} {name} {{ get; init; }} = {name};")?;
                }
                if deep {
                    if !hiding.is_empty() {
                        writeln!(w)?;
                    }
                    // A property hides a name in an expression, and a nested
                    // record hides it in an expression and in a type.
                    let hidden: Vec<String> = nested
                        .iter()
                        .chain(properties.iter().map(|(_, name)| name))
                        .cloned()
                        .collect();
                    let members: Vec<_> = properties
                        .iter()
                        .zip(&formats)
                        .map(|((ty, name), (_, format))| (ty.as_str(), name.as_str(), *format))
                        .collect();
                    write_deep_equality(w, variant_name, &members, &hidden, &lang.config)?;
                }
                Ok(())
            })?;
        }
    }

    Ok(())
}

/// Write `Equals` and `GetHashCode` for the variant record `record`, whose
/// positional properties are `members` (C# type, name and format), when one
/// of them needs a comparer from `StructuralEquality` (see
/// [`needs_deep_equality`]).
///
/// The `Equals(R?)` that C# generates for a record compares each property with
/// `EqualityComparer<T>.Default`, so it compares a `byte[]`, a collection or
/// a tuple that holds one by reference (redbadger/facet-generate#347). These
/// members compare such a property with its comparer, and any other property
/// with `EqualityComparer<T>.Default`, as C# does. Each comparer is a
/// `private static readonly` field, so the record makes it once. The name of
/// the field is not in `hidden`, the names of the members and the nested types
/// (see [`unused_name`]).
///
/// The record is `sealed`, so its `Equals(R?)` is not `virtual`. The
/// `Equals(Base?)`, `Equals(object?)` and `==` that C# generates call it.
/// `base.Equals` compares the `EqualityContract` and any member of the base
/// record.
fn write_deep_equality<W: IndentWrite>(
    w: &mut W,
    record: &str,
    members: &[(&str, &str, &Format)],
    hidden: &[String],
    config: &CodeGeneratorConfig,
) -> Result<()> {
    const EQUALITY_COMPARER: &str = "global::System.Collections.Generic.EqualityComparer";
    const COMPARER: &str = "global::System.Collections.Generic.IEqualityComparer";

    // The comparer of each member that needs one, by the index of the member.
    let comparers: Vec<Option<String>> = members
        .iter()
        .enumerate()
        .map(|(index, (_, _, format))| {
            needs_deep_equality(format).then(|| unused_name(&format!("_comparer{index}"), hidden))
        })
        .collect();

    for ((ty, _, format), comparer) in members.iter().zip(&comparers) {
        if let Some(comparer) = comparer {
            writeln!(
                w,
                "private static readonly {COMPARER}<{ty}> {comparer} = {};",
                render_comparer(format, config, hidden)
            )?;
        }
    }
    writeln!(w)?;

    writeln!(w, "public bool Equals({record}? other) =>")?;
    indent::indent(w, |w| {
        writeln!(w, "other is not null")?;
        write!(w, "&& base.Equals(other)")?;
        for ((ty, name, _), comparer) in members.iter().zip(&comparers) {
            writeln!(w)?;
            match comparer {
                Some(comparer) => write!(w, "&& {comparer}.Equals({name}, other.{name})")?,
                None => write!(
                    w,
                    "&& {EQUALITY_COMPARER}<{ty}>.Default.Equals({name}, other.{name})"
                )?,
            }
        }
        writeln!(w, ";")
    })?;
    writeln!(w)?;

    write!(w, "public override int GetHashCode() ")?;
    indent::block(w, |w| {
        writeln!(w, "var hash = new global::System.HashCode();")?;
        writeln!(w, "hash.Add(base.GetHashCode());")?;
        for ((_, name, _), comparer) in members.iter().zip(&comparers) {
            match comparer {
                Some(comparer) => writeln!(w, "hash.Add({name}, {comparer});")?,
                None => writeln!(w, "hash.Add({name});")?,
            }
        }
        writeln!(w, "return hash.ToHashCode();")
    })
}

/// `name`, with more leading underscores until it is not one of `taken`.
///
/// A generated member, such as the comparer field of a variant record, gets
/// its name from this function. Then the name of the member is not the name of
/// a property or a nested type. Today no Rust name gives a property or a type
/// with a leading underscore, because the C# names are in `UpperCamelCase`.
/// This function keeps the generated names correct if that changes.
fn unused_name(name: &str, taken: &[String]) -> String {
    let mut name = name.to_string();
    while taken.contains(&name) {
        name.insert(0, '_');
    }
    name
}

/// Whether a C# value of `format` compares by reference, or holds such a
/// value, where the Rust value compares by content: bytes (`byte[]`), a list,
/// a set, a map, a fixed-size array, or an option or a tuple that holds one.
///
/// Such a value needs a comparer from `StructuralEquality`, which
/// [`render_comparer`] writes. Any other value compares as the Rust value
/// does with `EqualityComparer<T>.Default`: a scalar, a string, a `Guid`,
/// `Unit`, a record or an enum. A generated class is the exception: it
/// compares by reference, and no comparer changes that
/// (redbadger/facet-generate#350).
pub(crate) fn needs_deep_equality(format: &Format) -> bool {
    match unwrap_single(format) {
        Format::Bytes
        | Format::Seq(_)
        | Format::Set(_)
        | Format::Map { .. }
        | Format::TupleArray { .. } => true,
        Format::Option(inner) => needs_deep_equality(inner),
        Format::Tuple(formats) => formats.iter().any(needs_deep_equality),
        _ => false,
    }
}

/// A C# expression for an `IEqualityComparer<T>` that compares a value of
/// `format` by content, where `T` is the C# type of `format`.
///
/// The comparers from `StructuralEquality` compose as the format does:
/// `StructuralEquality.List(StructuralEquality.Bytes)`. A format that does not
/// need one (see [`needs_deep_equality`]) gets
/// `EqualityComparer<T>.Default`. Each factory returns the exact C# type of
/// its format, so C# infers each type argument.
///
/// `hidden` holds the names of the members and nested types in scope where
/// the expression is written. A type of the same name is written through its
/// `global::` name, and so is `StructuralEquality`.
pub(crate) fn render_comparer(
    format: &Format,
    config: &CodeGeneratorConfig,
    hidden: &[String],
) -> String {
    let format = unwrap_single(format);
    if !needs_deep_equality(format) {
        return format!(
            "global::System.Collections.Generic.EqualityComparer<{}>.Default",
            csharp_type_in(format, config, hidden)
        );
    }
    let structural = if hidden.iter().any(|name| name == "StructuralEquality") {
        "global::Facet.Runtime.Serde.StructuralEquality".to_string()
    } else {
        builtin("StructuralEquality", config).into_owned()
    };
    let inner = |format: &Format| render_comparer(format, config, hidden);
    match format {
        Format::Bytes => format!("{structural}.Bytes"),
        Format::Seq(element) => format!("{structural}.List({})", inner(element)),
        Format::TupleArray { content, size: _ } => {
            format!("{structural}.Array({})", inner(content))
        }
        Format::Set(element) => format!("{structural}.Set({})", inner(element)),
        Format::Map { key, value } => {
            format!("{structural}.Map({}, {})", inner(key), inner(value))
        }
        Format::Option(element) if is_value_type(element, config) => {
            format!("{structural}.Nullable({})", inner(element))
        }
        Format::Option(element) => format!("{structural}.NullableRef({})", inner(element)),
        Format::Tuple(formats) => {
            let comparers: Vec<String> = formats.iter().map(inner).collect();
            tuple_comparer(&structural, &comparers)
        }
        _ => unreachable!("only the formats above need deep equality"),
    }
}

/// `StructuralEquality.Tuple(…)` of `comparers`. A `ValueTuple` of more than
/// seven elements holds the rest in a nested `TRest`, so past seven the last
/// comparer is the tuple comparer of the rest. For eight elements, `TRest` is
/// a one-element `ValueTuple`, and its comparer is a one-element `Tuple`.
fn tuple_comparer(structural: &str, comparers: &[String]) -> String {
    if comparers.len() <= 7 {
        format!("{structural}.Tuple({})", comparers.join(", "))
    } else {
        let (head, rest) = comparers.split_at(7);
        format!(
            "{structural}.Tuple({}, {})",
            head.join(", "),
            tuple_comparer(structural, rest)
        )
    }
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
/// The JSON converter of a tuple uses `JsonHelpers.Tuple`, which stops at
/// [`MAX_TUPLE_LEN`](crate::generation::json::csharp::MAX_TUPLE_LEN) elements. The type
/// declarations and the Bincode methods have no limit, so without the JSON plugin a tuple can
/// have any number of elements. A plugin is the JSON plugin if its
/// [`runtime_declarations`](EmitterPlugin::runtime_declarations) include the `JsonHelpers` class.
///
/// The check does not read the formats that the plugins declare. The JSON plugin writes a
/// converter only for each field of a type of the module, so it does not use
/// `JsonHelpers.Tuple` for a declared tuple.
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
    use crate::generation::json::csharp::{JSON_HELPERS, MAX_TUPLE_LEN};

    let json = plugins.iter().any(|plugin| {
        plugin
            .runtime_declarations()
            .iter()
            .any(|declaration| declaration == JSON_HELPERS)
    });
    if !json {
        return Ok(());
    }
    crate::generation::tuple_size::check_tuple_sizes(
        registry,
        "C#",
        MAX_TUPLE_LEN,
        &format!(
            "the JSON runtime's `JsonHelpers.Tuple` converters stop at {MAX_TUPLE_LEN} elements"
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
/// The check also reads the formats that the plugins declare in `config`.
///
/// Run before anything is written, so a failing registry produces no output.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`](std::io::ErrorKind::InvalidInput)
/// naming the first type that holds one. If no type holds one, the error
/// names the first plugin that declares one, and the module.
pub(crate) fn check_nested_options(
    registry: &Registry,
    config: &CodeGeneratorConfig,
) -> Result<()> {
    for (name, container) in registry {
        if holds_nested_option(container) {
            return Err(invalid(format!(
                "C#: {type_name} holds an `Option<Option<T>>`, which C# cannot declare \
                 (`T??`); wrap the inner option in a struct or an enum",
                type_name = TypeName(name),
            )));
        }
    }
    for declared in config.declared_formats() {
        if holds_nested_option(&declared.format) {
            return Err(invalid(format!(
                "C#: plugin {plugin} declares that module `{module}` uses an \
                 `Option<Option<T>>`, which C# cannot declare (`T??`); wrap the inner option in \
                 a struct or an enum",
                plugin = declared.plugin,
                module = config.module_name(),
            )));
        }
    }
    Ok(())
}

/// Whether `holder` holds an `Option<Option<T>>`, also through a one-element
/// tuple (see [`unwrap_single`]).
fn holds_nested_option(holder: &impl FormatHolder) -> bool {
    let mut nested = false;
    holder.visit(&mut |format| {
        if let Format::Option(inner) = format {
            nested |= matches!(unwrap_single(inner), Format::Option(_));
        }
    });
    nested
}

/// Reject a registry in which two members of one C# type would get the same
/// name. This check rejects these cases:
///
/// - Two fields of one struct, or of one struct variant, that get the same
///   C# property name.
/// - Two variants of one data enum that get the same C# record name.
/// - Two variants of one unit enum that get the same C# `enum` member name.
///
/// The property names come from the member identifier of
/// [`naming::RULES`], as in [`struct_properties`](naming::struct_properties)
/// and [`variant_properties`], so this check sees each rename that they make.
/// Both `keys` and `keys_` become `Keys`. In `struct Keys`, the field `keys`
/// becomes `Keys_`, because it has the name of its struct, and `keys_` becomes
/// `Keys_` too. C# rejects a class with two members of the same name
/// (CS0102).
///
/// The record names come from
/// [`variant_record_name`](naming::variant_record_name). In `enum Event`, the
/// variant `Event` becomes the record `Event_`, and a variant `Event_` becomes
/// `Event_` too.
///
/// A unit enum is a C# `enum`, and its member names come from
/// [`enum_member_name`](naming::enum_member_name). A member can have the name
/// of its enum, so in `enum Color`, the variants `Color` and `Color_` both
/// become the member `Color`.
///
/// The check is [`check_identifiers`](crate::generation::naming::check_identifiers),
/// as for Kotlin: for an enum, it checks all the variants first, and then the
/// fields of each struct variant.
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
    crate::generation::naming::check_identifiers(registry, &naming::RULES, &naming::IDENTIFIERS)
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

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_bincode;
#[cfg(test)]
mod tests_json;
