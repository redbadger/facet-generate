//! Internal bincode plugin — provides bincode-specific imports and module
//! helpers through the `EmitterPlugin` trait.
//!
//! This module lives inside the core crate so it can share types and feature
//! constants with the language emitters.
//!
//! # What the plugin handles
//!
//! | Extension point | What it provides |
//! |---|---|
//! | `imports` | Language-specific bincode package imports |
//! | `module_helpers` | Feature helper snippets (`ListOfT`, `SetOfT`, …) |
//! | `module_declarations` | the `buildList` polyfill, so no import hides it (Kotlin); the `{Enum}Bincode`, `UuidSerde` and `CharSerde` classes (C#); an enum's `serialize{Enum}` / `deserialize{Enum}` functions (TypeScript) |
//! | `has_type_body` | `true`, except in C#, which returns `false` for an enum whose variants are all unit variants |
//! | `type_body` | `serialize` / `deserialize` methods + wrappers |

#[cfg(feature = "kotlin")]
pub mod kotlin;

#[cfg(feature = "swift")]
pub mod swift;

#[cfg(feature = "typescript")]
pub mod typescript;

#[cfg(feature = "csharp")]
pub mod csharp;

#[cfg(any(
    feature = "csharp",
    feature = "kotlin",
    feature = "swift",
    feature = "typescript"
))]
use std::collections::BTreeMap;

#[cfg(any(
    feature = "csharp",
    feature = "kotlin",
    feature = "swift",
    feature = "typescript"
))]
use crate::reflection::format::{Format, Named, VariantFormat};

/// Bincode serialization plugin.
///
/// A lightweight, language-agnostic plugin token. All languages currently
/// use this struct directly — no language-specific fields are required.
#[derive(Debug, Clone, Default)]
pub struct BincodePlugin;

/// Gives the two variant indexes of each variant of an enum, in declaration
/// order: `(write, read, variant)`.
///
/// serde does not use the same index on the two sides of the wire when an
/// enum has a skipped variant ([serde#2614]):
///
/// - `Serialize` writes the declaration index, which counts the skipped
///   variants. The registry keeps this index as the key of the variant.
/// - `Deserialize` reads the position among the variants that are not
///   skipped. This is the position of the variant in the registry.
///
/// The generated code mirrors the Rust side to which it talks. It reads
/// `read`, which is the key that Rust writes. It writes `write`, which is the
/// position that Rust reads. The two are equal when no skipped variant comes
/// before the variant.
///
/// [serde#2614]: https://github.com/serde-rs/serde/issues/2614
#[cfg(any(
    feature = "csharp",
    feature = "kotlin",
    feature = "swift",
    feature = "typescript"
))]
pub(crate) fn wire_indexes(
    variants: &BTreeMap<u32, Named<VariantFormat>>,
) -> impl Iterator<Item = (usize, u32, &Named<VariantFormat>)> {
    variants
        .iter()
        .enumerate()
        .map(|(write, (read, variant))| (write, *read, variant))
}

/// A format that the bincode runtime reads and writes with one call.
///
/// [`leaf`] gives the leaf of a format. Each language spells the calls of a
/// leaf in its own way.
#[cfg(any(
    feature = "csharp",
    feature = "kotlin",
    feature = "swift",
    feature = "typescript"
))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Leaf {
    /// A primitive that the runtime serializer reads and writes itself. The
    /// string is the name of the primitive in upper camel case, for example `I64`
    /// or `Str`.
    Plain(&'static str),
    /// A `char`. Each language writes it through a helper.
    Char,
    /// A UUID. Each language writes it through a helper.
    Uuid,
}

/// The leaf of `format`, or `None` for a named type or a compound format.
///
/// The match names each variant of [`Format`]. So a new variant does not
/// compile until it is put on one side or the other.
#[cfg(any(
    feature = "csharp",
    feature = "kotlin",
    feature = "swift",
    feature = "typescript"
))]
pub(crate) const fn leaf(format: &Format) -> Option<Leaf> {
    Some(match format {
        Format::Unit => Leaf::Plain("Unit"),
        Format::Bool => Leaf::Plain("Bool"),
        Format::I8 => Leaf::Plain("I8"),
        Format::I16 => Leaf::Plain("I16"),
        Format::I32 => Leaf::Plain("I32"),
        Format::I64 => Leaf::Plain("I64"),
        Format::I128 => Leaf::Plain("I128"),
        Format::U8 => Leaf::Plain("U8"),
        Format::U16 => Leaf::Plain("U16"),
        Format::U32 => Leaf::Plain("U32"),
        Format::U64 => Leaf::Plain("U64"),
        Format::U128 => Leaf::Plain("U128"),
        Format::F32 => Leaf::Plain("F32"),
        Format::F64 => Leaf::Plain("F64"),
        Format::Str => Leaf::Plain("Str"),
        Format::Bytes => Leaf::Plain("Bytes"),
        Format::Char => Leaf::Char,
        Format::Uuid => Leaf::Uuid,
        Format::TypeName(_)
        | Format::Option(_)
        | Format::Seq(_)
        | Format::Set(_)
        | Format::Map { .. }
        | Format::Tuple(_)
        | Format::TupleArray { .. } => return None,
    })
}
