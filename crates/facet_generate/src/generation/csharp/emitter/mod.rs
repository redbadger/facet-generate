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

use super::{
    code,
    naming::{
        self, builtin, format_qualified_type_name, global_name, namespace_name, variant_properties,
    },
};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    io::Result,
    slice,
    sync::Arc,
};

use crate::Registry;

use heck::ToUpperCamelCase;

use crate::{
    generation::{
        CodeGeneratorConfig, Container, Emitter,
        code::{Code, code},
        collision::TypeName,
        indent::IndentWrite,
        invalid,
        module::Module,
        plugin::{self, EmitContext, EmitterPlugin, any_plugin, collect_from_plugins},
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
    ///
    /// The tag always calls `plugin`. It does not read
    /// [`module_of`](EmitterPlugin::module_of).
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
/// item in its own file, which needs the same header but none of the module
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
    // Two plugins can return the same one, and C# gives a warning for the second
    // (CS0105).
    let mut seen = BTreeSet::new();
    let imports = lang
        .plugins()
        .iter()
        .flat_map(|plugin| plugin.imports(config));
    for import in imports.chain(extra_imports.iter().cloned()) {
        if seen.insert(import.clone()) {
            writeln!(w, "{import}")?;
        }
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
        let ctx = EmitContext::top_level(self, &lang.config);
        let declaration = match shape {
            Shape::Enum(variants) if shape.all_unit() => enum_(name, variants, doc, lang, &ctx),
            Shape::Enum(variants) => {
                let variants: Vec<_> = variants.values().collect();
                variant_record_hierarchy(name, &variants, doc, lang, &ctx)?
            }
            Shape::Unit | Shape::Struct([]) => sealed_record(name, doc, lang, &ctx)?,
            Shape::NewType(_) | Shape::Tuple(_) | Shape::Struct(_) => {
                class(name, &shape.members(), doc, lang, &ctx)?
            }
        };
        declaration.write(w)?;

        // Plugin after-type hook — fires once per top-level type, after its
        // closing brace.
        for plugin in lang.plugins() {
            plugin.after_type(w, &ctx)?;
        }

        Ok(())
    }
}

/// Writes a field as an `[ObservableProperty]` partial property, after its doc
/// comment, without plugin annotations.
///
/// The generator does not call this impl. `class` also gives `property` the
/// field annotations of each plugin and the name of the property in the class.
impl Emitter<CSharp> for Named<Format> {
    /// Write a field as a property, without plugin annotations.
    ///
    /// This impl does not know the class of the field, so the property name
    /// is the field name in `UpperCamelCase`, with no trailing underscore.
    fn write<W: IndentWrite>(&self, w: &mut W, lang: &CSharp) -> Result<()> {
        property(self, &self.name.to_upper_camel_case(), vec![], lang).write(w)
    }
}

/// `[ObservableProperty]` and the partial property `name` of `field`, after
/// its doc and `annotations`, which each go on their own line. The MVVM toolkit
/// writes the implementation of the property.
///
/// The property is `required`, unless its type is an `Option`. Thus code that
/// makes an instance must set each property that is not optional in an object
/// initializer, and the compiler knows that the property is not `null`
/// (redbadger/facet-generate#386).
fn property(field: &Named<Format>, name: &str, annotations: Vec<String>, lang: &CSharp) -> Code {
    let doc = code::doc(field.doc.comments());
    let annotations: Vec<Code> = annotations.into_iter().map(Code::raw).collect();
    let required = (!matches!(field.value, Format::Option(_))).then(|| Code::raw("required "));
    let ty = code::render_type(&field.value, &lang.config);
    let name = Code::raw(name);

    code! {
        $doc
        $annotations
        [ObservableProperty]
        public $(required)partial $ty $name { get; set; }
    }
}

impl Emitter<CSharp> for Doc {
    fn write<W: IndentWrite>(&self, w: &mut W, _lang: &CSharp) -> Result<()> {
        super::doc::write_doc(w, self.comments())
    }
}

/// Emits a C# `sealed record`, for a type with no members.
fn sealed_record(name: &str, doc: &Doc, lang: &CSharp, ctx: &EmitContext) -> Result<Code> {
    let doc = code::doc(doc.comments());
    let annotations = plugin::type_annotations(lang.plugins(), ctx);
    let name = code::type_name(name);
    let conformances = conformance_list(lang, ctx).with_prefix(" : ");
    let declaration = code! {
        $doc
        $annotations
        public sealed record $name$conformances
    };

    if !any_plugin(lang.plugins(), |p| p.has_type_body(ctx)) {
        return Ok(code! { $declaration; });
    }
    let body = plugin::hook_output(lang.plugins(), |plugin, w| plugin.type_body(w, ctx))?;

    Ok(code! {
        $declaration {
            $body
        }
    })
}

/// Emits a C# `partial class` with a property for each of `fields`.
fn class(
    name: &str,
    fields: &[Named<Format>],
    doc: &Doc,
    lang: &CSharp,
    ctx: &EmitContext,
) -> Result<Code> {
    let doc = code::doc(doc.comments());
    let annotations = plugin::type_annotations(lang.plugins(), ctx);
    let class_name = code::type_name(name);
    let conformances = conformance_list(lang, ctx).with_prefix(", ");
    let declaration = code! {
        $doc
        $annotations
        public partial class $class_name : ObservableObject$conformances
    };

    let has_body = any_plugin(lang.plugins(), |p| p.has_type_body(ctx));
    if fields.is_empty() && !has_body {
        return Ok(code! { $declaration {} });
    }
    let properties: Vec<Code> = fields
        .iter()
        .map(|field| {
            let name = naming::property_name(ctx.name(), &field.name);
            let annotations =
                collect_from_plugins(lang.plugins(), |p| p.field_annotations(field, ctx));
            property(field, &name, annotations, lang)
        })
        .collect();
    let bodies = if has_body {
        type_bodies(lang, ctx, !fields.is_empty())?
    } else {
        vec![]
    };

    Ok(code! {
        $declaration {
            $properties
            $bodies
        }
    })
}

/// Emits a C# `enum`, for an enum with only unit variants.
fn enum_(
    name: &str,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    doc: &Doc,
    lang: &CSharp,
    ctx: &EmitContext,
) -> Code {
    let doc = code::doc(doc.comments());
    let annotations = plugin::type_annotations(lang.plugins(), ctx);
    let enum_name = code::type_name(name);
    let members: Vec<Code> = variants
        .values()
        .map(|variant| {
            let doc = code::doc(variant.doc.comments());
            let name = code::enum_member_name(&variant.name);
            code! {
                $doc
                $name
            }
        })
        .collect();

    code! {
        $doc
        $annotations
        public enum $enum_name {
            $(members ",\n")
        }
    }
}

/// Emits a C# `abstract record` that holds a `sealed record` for each variant,
/// for an enum with a variant that has data.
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
fn variant_record_hierarchy(
    name: &str,
    variants: &[&Named<VariantFormat>],
    doc: &Doc,
    lang: &CSharp,
    ctx: &EmitContext,
) -> Result<Code> {
    let doc = code::doc(doc.comments());
    let annotations = plugin::type_annotations(lang.plugins(), ctx);
    let base = code::type_name(name);
    // For example `IBincodeSerializable`, `IBincodeDeserializable<T>`.
    let conformances = conformance_list(lang, ctx).with_prefix(" : ");
    // A plugin that adds an interface opens each variant record again, to add
    // its overrides, so the record must be `partial`.
    let partial = !conformances.as_str().is_empty();
    let nested: Vec<String> = variants
        .iter()
        .map(|variant| naming::RULES.variant_identifier(name, &variant.name, false))
        .collect();
    let records = variants
        .iter()
        .zip(&nested)
        .map(|(variant, record)| variant_record(variant, record, name, &nested, partial, lang))
        .collect::<Result<Vec<_>>>()?;
    let bodies = type_bodies(lang, ctx, !variants.is_empty())?;

    Ok(code! {
        $doc
        $annotations
        public abstract record $base$conformances {
            $(records "\n\n")
            $bodies
        }
    })
}

/// A positional property of a variant record.
struct Property<'a> {
    ty: Code,
    name: Code,
    format: &'a Format,
}

/// The `sealed record` of a variant of the enum `enum_name`. Its name is
/// `record`, which is one of `nested`, the names of all the variant records.
fn variant_record(
    variant: &Named<VariantFormat>,
    record: &str,
    enum_name: &str,
    nested: &[String],
    partial: bool,
    lang: &CSharp,
) -> Result<Code> {
    let properties: Vec<Property> = variant_properties(enum_name, variant)
        .into_iter()
        .map(|(name, format)| Property {
            ty: Code::raw(csharp_type_in(format, &lang.config, nested)),
            name: Code::raw(name),
            format,
        })
        .collect();
    // Only the fields of a struct variant have docs. A positional
    // parameter takes its doc from a `<param>` element on the record.
    let param_docs: Vec<(&str, &[String])> = match &variant.value {
        VariantFormat::Struct(fields) => properties
            .iter()
            .zip(fields)
            .map(|(property, field)| (property.name.as_str(), field.doc.comments()))
            .collect(),
        _ => vec![],
    };

    let doc = Code::from_writer(|w| {
        super::doc::write_doc_with_params(w, variant.doc.comments(), &param_docs)
    })?;
    let partial = partial.then(|| Code::raw("partial "));
    let name = Code::raw(record);
    let parameters: Vec<Code> = properties
        .iter()
        .map(|Property { ty, name, .. }| code! { $ty $name })
        .collect();
    let base = code::type_name(enum_name);
    let declaration = code! {
        $doc
        public sealed $(partial)record $name($(parameters ", ")) : $base
    };

    let hiding: Vec<Code> = properties
        .iter()
        .filter(|property| nested.iter().any(|name| name == property.name.as_str()))
        .map(|Property { ty, name, .. }| {
            // An explicit property does not take the doc of its `<param>`.
            let doc = param_docs
                .iter()
                .find(|(param, _)| *param == name.as_str())
                .map(|(_, comments)| code::doc(comments));
            code! {
                $doc
                public new $ty $name { get; init; } = $name;
            }
        })
        .collect();
    let deep = properties.iter().any(|p| needs_deep_equality(p.format));
    if hiding.is_empty() && !deep {
        return Ok(code! { $declaration; });
    }
    let equality = deep.then(|| {
        // A property hides a name in an expression, and a nested
        // record hides it in an expression and in a type.
        let hidden: Vec<String> = nested
            .iter()
            .cloned()
            .chain(properties.iter().map(|p| p.name.as_str().to_string()))
            .collect();
        deep_equality(&name, &properties, &hidden, &lang.config)
    });

    Ok(code! {
        $declaration {
            $hiding

            $equality
        }
    })
}

/// `Equals` and `GetHashCode` for the variant record `record`, whose
/// positional properties are `properties`, when one of them needs a comparer
/// from `StructuralEquality` (see [`needs_deep_equality`]).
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
fn deep_equality(
    record: &Code,
    properties: &[Property],
    hidden: &[String],
    config: &CodeGeneratorConfig,
) -> Code {
    let (mut comparers, mut comparisons, mut hashes) = (vec![], vec![], vec![]);
    for (index, Property { ty, name, format }) in properties.iter().enumerate() {
        if needs_deep_equality(format) {
            let comparer = Code::raw(unused_name(&format!("_comparer{index}"), hidden));
            let value = Code::raw(render_comparer(format, config, hidden));
            comparers.push(code! {
                private static readonly global::System.Collections.Generic.IEqualityComparer<$ty> $comparer = $value;
            });
            comparisons.push(code! {
                && $comparer.Equals($name, other.$name)
            });
            hashes.push(code! { hash.Add($name, $comparer); });
        } else {
            comparisons.push(code! {
                && global::System.Collections.Generic.EqualityComparer<$ty>.Default.Equals($name, other.$name)
            });
            hashes.push(code! { hash.Add($name); });
        }
    }

    code! {
        $comparers

        public bool Equals($record? other) =>
            other is not null
            && base.Equals(other)
            $comparisons;

        public override int GetHashCode() {
            var hash = new global::System.HashCode();
            hash.Add(base.GetHashCode());
            $hashes
            return hash.ToHashCode();
        }
    }
}

/// The interfaces that the plugins add to a type, with `, ` between them.
fn conformance_list(lang: &CSharp, ctx: &EmitContext) -> Code {
    let conformances: Vec<Code> =
        collect_from_plugins(lang.plugins(), |p| p.type_conformances(ctx))
            .into_iter()
            .map(Code::raw)
            .collect();
    code! { $(conformances ", ") }
}

/// The `type_body` of every plugin. If `separate` is true, a blank line comes
/// before each one that is not empty.
fn type_bodies(lang: &CSharp, ctx: &EmitContext, separate: bool) -> Result<Vec<Code>> {
    lang.plugins()
        .iter()
        .map(|plugin| {
            let body = plugin::hook_output(slice::from_ref(plugin), |plugin, w| {
                plugin.type_body(w, ctx)
            })?;
            Ok(if separate {
                body.with_prefix("\n")
            } else {
                body
            })
        })
        .collect()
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
mod tests_hooks;
#[cfg(test)]
mod tests_json;
