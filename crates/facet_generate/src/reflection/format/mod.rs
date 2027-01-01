// Copyright (c) Facebook, Inc. and its affiliates
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The format AST — a language-neutral representation of type shapes for code generation.
//!
//! The [`RegistryBuilder`](super::RegistryBuilder) populates these nodes by walking `facet`
//! type metadata; code generators consume them to emit equivalent types in target languages.
//!
//! The key types form a hierarchy:
//!
//! - [`ContainerFormat`] — a named top-level type: unit struct, newtype, struct with fields,
//!   or enum with variants. These are the values in the [`Registry`](crate::Registry).
//! - [`Format`] — the shape of a value: primitives (`Bool`, `U32`, `Str`, ...),
//!   composites (`Option`, `Seq`, `Map`, `Tuple`), or a reference to another container
//!   via `TypeName`.
//! - [`VariantFormat`] — the payload shape of an enum variant: `Unit`, `NewType`, `Tuple`,
//!   or `Struct`.
//! - [`Named<T>`] — wraps a `Format` or `VariantFormat` with a name and doc comments,
//!   used for struct fields and enum variants.
//! - [`QualifiedTypeName`] — a type name qualified by a [`Namespace`] (root or named),
//!   used as the registry key.
#![allow(clippy::missing_errors_doc)]

#[cfg(test)]
mod tests;

use crate::Result;
use facet::{Field, Shape, Variant};
use serde::{
    Deserialize, Serialize, de, ser,
    ser::{SerializeMap, SerializeStruct},
};
use std::{collections::BTreeMap, fmt};

/// Controls how types are grouped in generated code.
///
/// Types in [`Root`](Namespace::Root) appear at the top level. Types in a
/// [`Named`](Namespace::Named) namespace are grouped together — how this manifests depends
/// on the target language (e.g. nested objects in Kotlin, namespaces in C#). Languages
/// without namespaces (e.g. Swift) flatten everything to the top level.
#[derive(Serialize, Deserialize, Debug, Eq, Clone, PartialEq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "UPPERCASE")]
pub enum Namespace {
    /// The root namespace (no namespace prefix).
    Root,
    /// A named namespace.
    Named(String),
}

impl fmt::Display for Namespace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Root => write!(f, "ROOT"),
            Self::Named(name) => write!(f, "{name}"),
        }
    }
}

/// A string gives a [`Named`](Namespace::Named) namespace. The string `"ROOT"` is a named
/// namespace too. Use [`Namespace::Root`] for the root namespace.
impl From<&str> for Namespace {
    fn from(name: &str) -> Self {
        Self::Named(name.to_string())
    }
}

/// A string gives a [`Named`](Namespace::Named) namespace. The string `"ROOT"` is a named
/// namespace too. Use [`Namespace::Root`] for the root namespace.
impl From<String> for Namespace {
    fn from(name: String) -> Self {
        Self::Named(name)
    }
}

/// The key used to identify types in the [`Registry`](crate::Registry) — a type name
/// paired with its [`Namespace`].
///
/// For example, a type `User` in namespace `Api` would be
/// `QualifiedTypeName { namespace: Named("Api"), name: "User" }`, displayed as `Api::User`.
#[derive(Serialize, Deserialize, Debug, Eq, Clone, PartialEq, Hash, PartialOrd, Ord)]
pub struct QualifiedTypeName {
    /// The namespace containing this type.
    pub namespace: Namespace,
    /// The simple name of the type.
    pub name: String,
}

impl fmt::Display for QualifiedTypeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}::{}", self.namespace, self.name)
    }
}

/// Splits the name at the first `.` or `_`.
///
/// The part before the separator is the namespace. A name with no separator is in the root
/// namespace. This conversion splits on `_` too, so `"my_type"` becomes `my::type`. Use
/// [`QualifiedTypeName::root`] or [`QualifiedTypeName::namespaced`] instead. Version 0.23
/// removes this conversion.
impl From<&str> for QualifiedTypeName {
    fn from(value: &str) -> Self {
        if let Some((namespace, name)) = value.split_once(['.', '_']) {
            Self::namespaced(namespace.to_string(), name.to_string())
        } else {
            Self::root(value.to_string())
        }
    }
}

impl QualifiedTypeName {
    /// Create a new qualified type name in the root namespace.
    #[must_use]
    pub const fn root(name: String) -> Self {
        Self {
            namespace: Namespace::Root,
            name,
        }
    }

    /// Create a new qualified type name in a named namespace.
    #[must_use]
    pub const fn namespaced(namespace: String, name: String) -> Self {
        Self {
            namespace: Namespace::Named(namespace),
            name,
        }
    }

    /// Build a string from the qualified type name using the supplied namespace formatter and separator.
    #[must_use]
    pub fn format(&self, namespace_formatter: fn(&str) -> String, separator: &str) -> String {
        match &self.namespace {
            Namespace::Root => self.name.clone(),
            Namespace::Named(ns) => {
                let namespace = namespace_formatter(ns);
                let name = self.name.clone();
                format!("{namespace}{separator}{name}")
            }
        }
    }
}

/// Documentation comments extracted from Rust source types, carried through to code generation.
///
/// Each entry is a single line of a doc comment. Code generators use these to emit equivalent
/// documentation in the target language (e.g. `///` in C#, `/** */` in Kotlin).
#[derive(Serialize, Deserialize, Default, Debug, Eq, Clone, PartialEq)]
#[serde(transparent)]
pub struct Doc(Vec<String>);

impl Doc {
    #[must_use]
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    pub fn push(&mut self, comment: String) {
        self.0.push(comment);
    }

    #[must_use]
    pub fn comments(&self) -> &[String] {
        &self.0
    }
}

impl From<&[&str]> for Doc {
    fn from(comments: &[&str]) -> Self {
        let doc = comments.iter().map(|c| c.trim().to_string()).collect();
        Self(doc)
    }
}

impl From<&Shape> for Doc {
    fn from(shape: &Shape) -> Self {
        shape.doc.into()
    }
}

impl From<&Field> for Doc {
    fn from(field: &Field) -> Self {
        field.doc.into()
    }
}

impl From<&Variant> for Doc {
    fn from(variant: &Variant) -> Self {
        variant.doc.into()
    }
}

/// The shape of a value type — an AST node describing how a field, variant payload, or nested
/// value is serialized.
///
/// Primitives are leaf nodes; composites (`Option`, `Seq`, `Map`, `Tuple`)
/// contain nested `Format` nodes; and `TypeName` is a reference to a [`ContainerFormat`] in
/// the [`Registry`](crate::Registry).
///
/// `Format` and [`ContainerFormat`] are separate types, not variants of the same enum.
/// A `ContainerFormat` is a type declaration (a struct or enum definition) that holds `Format`
/// nodes as its children (field types, variant payloads). A `Format` is a type usage — and
/// `Format::TypeName` closes the loop by referencing back to a `ContainerFormat` in the registry.
#[derive(Serialize, Deserialize, Debug, Eq, Clone, PartialEq)]
#[serde(rename_all = "UPPERCASE")]
#[non_exhaustive]
pub enum Format {
    /// A reference to a named container type in the [`Registry`](crate::Registry).
    TypeName(QualifiedTypeName),

    // The formats of primitive types
    Unit,
    Bool,
    I8,
    I16,
    I32,
    I64,
    I128,
    U8,
    U16,
    U32,
    U64,
    U128,
    F32,
    F64,
    Char,
    Str,
    Bytes,
    /// A UUID. On the wire this is identical to `Bytes` (16 raw bytes,
    /// length-prefixed) for non-human-readable encoders (e.g. bincode), and a
    /// lowercase hyphenated string for human-readable encoders (e.g. JSON).
    /// Foreign-language emitters map this to the native UUID type for the
    /// target language (e.g. `Foundation.UUID` in Swift, `java.util.UUID` in
    /// Kotlin, `System.Guid` in C#, branded `string` in TypeScript).
    Uuid,

    /// The format of `Option<T>`.
    Option(Box<Self>),
    /// A sequence, e.g. the format of `Vec<Foo>`.
    Seq(Box<Self>),
    /// A set, e.g. the format of `HashSet<Foo>`.
    Set(Box<Self>),
    /// A map, e.g. the format of `BTreeMap<K, V>`.
    #[serde(rename_all = "UPPERCASE")]
    Map {
        key: Box<Self>,
        value: Box<Self>,
    },

    /// A tuple, e.g. the format of `(Foo, Bar)`.
    Tuple(Vec<Self>),
    /// Alias for `(Foo, ... Foo)`.
    /// E.g. the format of `[Foo; N]`.
    #[serde(rename_all = "UPPERCASE")]
    TupleArray {
        content: Box<Self>,
        size: usize,
    },
}

/// How an enum's variants are tagged during serialization.
///
/// Extracted from `#[facet(tag = "...")]` / `#[facet(tag = "...", content = "...")]`
/// on the Rust source type. Controls the discriminant field name and payload layout
/// in the generated TypeScript discriminated union.
#[derive(Serialize, Deserialize, Debug, Eq, Clone, PartialEq)]
#[serde(rename_all = "UPPERCASE")]
pub enum EnumTagging {
    /// No serde tag — the TypeScript discriminant defaults to `kind`.
    /// Variants render as `{ kind: "VariantName"; ...payload }`.
    External,
    /// `#[facet(tag = "X")]` — tag field is inlined with other variant fields.
    /// Variants render as `{ X: "VariantName"; ...fields }`.
    Internal { tag: String },
    /// `#[facet(tag = "X", content = "Y")]` — tag and payload in separate fields.
    /// Variants render as `{ X: "VariantName"; Y: payload }`.
    Adjacent { tag: String, content: String },
}

/// The shape of a named top-level type — a struct or enum that gets its own entry in the
/// [`Registry`](crate::Registry).
///
/// Each variant holds the [`Format`] nodes that describe
/// its fields or inner values, plus a [`Doc`] for documentation comments.
///
/// See [`Format`] for how these are referenced from within other containers.
#[derive(Serialize, Deserialize, Debug, Eq, Clone, PartialEq)]
#[serde(rename_all = "UPPERCASE")]
pub enum ContainerFormat {
    /// A unit struct, e.g. `struct A;`. A braced struct with no fields left,
    /// such as `struct A {}`, is an empty [`ContainerFormat::Struct`], because
    /// serde writes it as an empty map.
    UnitStruct(Doc),
    /// A struct with a single unnamed parameter, e.g. `struct A(u16)`
    NewTypeStruct(Box<Format>, Doc),
    /// A struct with several unnamed parameters, e.g. `struct A(u16, u32)`
    TupleStruct(Vec<Format>, Doc),
    /// A struct with named parameters, e.g. `struct A { a: Foo }`.
    Struct(Vec<Named<Format>>, Doc),
    /// An enum, that is, an enumeration of variants.
    /// Each variant has a unique name and index within the enum. See
    /// [`EnumFormat`].
    Enum(EnumFormat),
}

/// The format of an enum, as [`ContainerFormat::Enum`] holds it. Use it to keep
/// the format of an enum where the value cannot be any other container.
///
/// Its serialized form is the sequence `[variants, tagging, doc]`.
#[derive(Serialize, Deserialize, Debug, Eq, Clone, PartialEq)]
#[serde(from = "EnumFormatParts", into = "EnumFormatParts")]
pub struct EnumFormat {
    /// The variants of the enum, keyed by declaration index, which counts the
    /// variants that `#[facet(skip)]` leaves out. So the keys can have gaps.
    /// serde's `Serialize` writes this index. serde's `Deserialize` reads the
    /// position of the variant in the map, which is its position among the
    /// variants that are not skipped
    /// ([serde#2614](https://github.com/serde-rs/serde/issues/2614)).
    pub variants: BTreeMap<u32, Named<VariantFormat>>,
    /// How serde tags the variants.
    pub tagging: EnumTagging,
    /// The documentation comments of the enum.
    pub doc: Doc,
}

/// The serialized form of [`EnumFormat`].
type EnumFormatParts = (BTreeMap<u32, Named<VariantFormat>>, EnumTagging, Doc);

impl From<EnumFormatParts> for EnumFormat {
    fn from((variants, tagging, doc): EnumFormatParts) -> Self {
        Self {
            variants,
            tagging,
            doc,
        }
    }
}

impl From<EnumFormat> for EnumFormatParts {
    fn from(format: EnumFormat) -> Self {
        (format.variants, format.tagging, format.doc)
    }
}

#[derive(Debug, Clone, Default, Eq, PartialEq)]
/// Attaches a name and [`Doc`] comments to a value — used to represent struct fields
/// (`Named<Format>`) and enum variants (`Named<VariantFormat>`).
pub struct Named<T> {
    pub name: String,
    pub doc: Doc,
    pub value: T,
}

impl<T> Named<T>
where
    T: Clone,
{
    /// Creates a new named value
    #[must_use]
    pub fn new(value: &T, name: String) -> Self {
        Self {
            name,
            doc: Doc::default(),
            value: value.clone(),
        }
    }

    /// Creates a new named value without documentation.
    #[must_use]
    pub fn without_docs(&self) -> Self {
        Self {
            doc: Doc::default(),
            ..self.clone()
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Eq, PartialEq)]
#[serde(rename_all = "UPPERCASE")]
/// A single variant within a [`ContainerFormat::Enum`] — describes what data the variant carries.
///
/// For example, given `enum Msg { Ping, Text(String), Move { x: f32, y: f32 } }`,
/// `Ping` is `Unit`, `Text` is `NewType(Str)`, and `Move` is `Struct([x: F32, y: F32])`.
pub enum VariantFormat {
    /// A variant without parameters, e.g. `A` in `enum X { A }`
    Unit,
    /// A variant with a single unnamed parameter, e.g. `A` in `enum X { A(u16) }`
    NewType(Box<Format>),
    /// A struct with several unnamed parameters, e.g. `A` in `enum X { A(u16, u32) }`
    Tuple(Vec<Format>),
    /// A struct with named parameters, e.g. `A` in `enum X { A { a: Foo } }`
    Struct(Vec<Named<Format>>),
}

/// Recursive traversal of format AST nodes, immutable and mutable.
///
/// Implemented by all AST node types: [`Format`], [`ContainerFormat`], [`VariantFormat`]
/// and [`Named<T>`].
pub trait FormatHolder {
    /// Visit all the formats in `self` in a depth-first way. A nested format comes before the
    /// format that holds it.
    fn visit<'a>(&'a self, f: &mut dyn FnMut(&'a Format));

    /// Mutably visit all the formats in `self` in a depth-first way. A nested format comes
    /// before the format that holds it.
    fn visit_mut(&mut self, f: &mut dyn FnMut(&mut Format));

    /// Visit all the formats in `self` as [`visit`](Self::visit) does, with a visitor that can
    /// fail. After the first error, `try_visit` calls `f` no more and returns that error.
    fn try_visit<'a>(&'a self, f: &mut dyn FnMut(&'a Format) -> Result<()>) -> Result<()> {
        let mut result = Ok(());
        self.visit(&mut |format| {
            if result.is_ok() {
                result = f(format);
            }
        });
        result
    }
}

impl FormatHolder for VariantFormat {
    fn visit<'a>(&'a self, f: &mut dyn FnMut(&'a Format)) {
        match self {
            Self::Unit => (),
            Self::NewType(format) => format.visit(f),
            Self::Tuple(formats) => {
                for format in formats {
                    format.visit(f);
                }
            }
            Self::Struct(named_formats) => {
                for format in named_formats {
                    format.visit(f);
                }
            }
        }
    }

    fn visit_mut(&mut self, f: &mut dyn FnMut(&mut Format)) {
        match self {
            Self::Unit => (),
            Self::NewType(format) => {
                format.visit_mut(f);
            }
            Self::Tuple(formats) => {
                for format in formats {
                    format.visit_mut(f);
                }
            }
            Self::Struct(named_formats) => {
                for format in named_formats {
                    format.visit_mut(f);
                }
            }
        }
    }
}

impl<T> FormatHolder for Named<T>
where
    T: FormatHolder + fmt::Debug,
{
    fn visit<'a>(&'a self, f: &mut dyn FnMut(&'a Format)) {
        self.value.visit(f);
    }

    fn visit_mut(&mut self, f: &mut dyn FnMut(&mut Format)) {
        self.value.visit_mut(f);
    }
}

impl FormatHolder for ContainerFormat {
    fn visit<'a>(&'a self, f: &mut dyn FnMut(&'a Format)) {
        match self {
            Self::UnitStruct(_doc) => (),
            Self::NewTypeStruct(format, _doc) => format.visit(f),
            Self::TupleStruct(formats, _doc) => {
                for format in formats {
                    format.visit(f);
                }
            }
            Self::Struct(named_formats, _doc) => {
                for format in named_formats {
                    format.visit(f);
                }
            }
            Self::Enum(EnumFormat { variants, .. }) => {
                for variant in variants {
                    variant.1.visit(f);
                }
            }
        }
    }

    fn visit_mut(&mut self, f: &mut dyn FnMut(&mut Format)) {
        match self {
            Self::UnitStruct(_doc) => (),
            Self::NewTypeStruct(format, _doc) => format.visit_mut(f),
            Self::TupleStruct(formats, _doc) => {
                for format in formats {
                    format.visit_mut(f);
                }
            }
            Self::Struct(named_formats, _doc) => {
                for format in named_formats {
                    format.visit_mut(f);
                }
            }
            Self::Enum(EnumFormat { variants, .. }) => {
                for variant in variants {
                    variant.1.visit_mut(f);
                }
            }
        }
    }
}

impl FormatHolder for Format {
    fn visit<'a>(&'a self, f: &mut dyn FnMut(&'a Format)) {
        match self {
            Self::TypeName(_)
            | Self::Unit
            | Self::Bool
            | Self::I8
            | Self::I16
            | Self::I32
            | Self::I64
            | Self::I128
            | Self::U8
            | Self::U16
            | Self::U32
            | Self::U64
            | Self::U128
            | Self::F32
            | Self::F64
            | Self::Char
            | Self::Str
            | Self::Bytes
            | Self::Uuid => (),

            Self::Option(format)
            | Self::Seq(format)
            | Self::Set(format)
            | Self::TupleArray {
                content: format, ..
            } => {
                format.visit(f);
            }

            Self::Map { key, value } => {
                key.visit(f);
                value.visit(f);
            }

            Self::Tuple(formats) => {
                for format in formats {
                    format.visit(f);
                }
            }
        }
        f(self);
    }

    fn visit_mut(&mut self, f: &mut dyn FnMut(&mut Format)) {
        match self {
            Self::TypeName(_)
            | Self::Unit
            | Self::Bool
            | Self::I8
            | Self::I16
            | Self::I32
            | Self::I64
            | Self::I128
            | Self::U8
            | Self::U16
            | Self::U32
            | Self::U64
            | Self::U128
            | Self::F32
            | Self::F64
            | Self::Char
            | Self::Str
            | Self::Bytes
            | Self::Uuid => (),

            Self::Option(format)
            | Self::Seq(format)
            | Self::Set(format)
            | Self::TupleArray {
                content: format, ..
            } => {
                format.visit_mut(f);
            }

            Self::Map { key, value } => {
                key.visit_mut(f);
                value.visit_mut(f);
            }

            Self::Tuple(formats) => {
                for format in formats {
                    format.visit_mut(f);
                }
            }
        }
        f(self);
    }
}

impl Format {
    /// Whether this format is a native/primitive type (not a container or
    /// reference).
    #[cfg(feature = "kotlin")]
    #[must_use]
    pub(crate) const fn is_native(&self) -> bool {
        matches!(
            self,
            Self::Unit
                | Self::Bool
                | Self::I8
                | Self::I16
                | Self::I32
                | Self::I64
                | Self::I128
                | Self::U8
                | Self::U16
                | Self::U32
                | Self::U64
                | Self::U128
                | Self::F32
                | Self::F64
                | Self::Char
                | Self::Str
                | Self::Bytes
                | Self::Uuid
        )
    }

    /// Whether this format is a leaf type — either a native primitive or a
    /// named type reference.
    #[cfg(feature = "kotlin")]
    #[must_use]
    pub(crate) const fn is_leaf(&self) -> bool {
        self.is_native() || matches!(self, Self::TypeName(..))
    }
}

// For better rendering in human readable formats, we wish to serialize
// `Named { name: x, value: y, doc: z }` as a map `{ x: (y, z) }`.
impl<T> Serialize for Named<T>
where
    T: Serialize,
{
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: ser::Serializer,
    {
        if serializer.is_human_readable() {
            let mut map = serializer.serialize_map(Some(1))?;
            map.serialize_entry(&self.name, &(&self.value, &self.doc))?;
            map.end()
        } else {
            let mut inner = serializer.serialize_struct("Named", 3)?;
            inner.serialize_field("name", &self.name)?;
            inner.serialize_field("value", &self.value)?;
            inner.serialize_field("doc", &self.doc)?;
            inner.end()
        }
    }
}

struct NamedVisitor<T> {
    marker: std::marker::PhantomData<T>,
}

impl<T> NamedVisitor<T> {
    const fn new() -> Self {
        Self {
            marker: std::marker::PhantomData,
        }
    }
}

impl<'de, T> de::Visitor<'de> for NamedVisitor<T>
where
    T: Deserialize<'de>,
{
    type Value = Named<T>;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a single entry map")
    }

    fn visit_map<M>(self, mut access: M) -> Result<Self::Value, M::Error>
    where
        M: de::MapAccess<'de>,
    {
        let named_value = match access.next_entry::<String, NamedEntry<T>>()? {
            Some((name, NamedEntry::WithDoc(value, doc))) => Named { name, doc, value },
            Some((name, NamedEntry::Bare(value))) => Named {
                name,
                doc: Doc::new(),
                value,
            },
            _ => {
                return Err(de::Error::custom("Missing entry"));
            }
        };
        if access.next_key::<de::IgnoredAny>()?.is_some() {
            return Err(de::Error::custom("Too many entries"));
        }
        Ok(named_value)
    }
}

/// The value of the one map entry in the human-readable form of a `Named` value.
///
/// `Serialize` writes the pair `[value, doc]`. A bare `value` is the form without a doc
/// comment, which earlier data can hold. A `Format` or a `VariantFormat` is never a
/// sequence, so the two forms are distinct.
#[derive(Deserialize)]
#[serde(untagged)]
enum NamedEntry<T> {
    WithDoc(T, Doc),
    Bare(T),
}

/// For deserialization of non-human readable `Named` values, we keep it simple and use derive macros.
/// A format such as bincode reads the fields in the order of this declaration.
/// This order is the order in which `Serialize` writes them.
#[derive(Deserialize)]
#[serde(rename = "Named")]
struct NamedInternal<T> {
    name: String,
    value: T,
    doc: Doc,
}

impl<'de, T> Deserialize<'de> for Named<T>
where
    T: Deserialize<'de>,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: de::Deserializer<'de>,
    {
        if deserializer.is_human_readable() {
            deserializer.deserialize_map(NamedVisitor::new())
        } else {
            let NamedInternal { name, doc, value } = NamedInternal::deserialize(deserializer)?;
            Ok(Self { name, doc, value })
        }
    }
}
