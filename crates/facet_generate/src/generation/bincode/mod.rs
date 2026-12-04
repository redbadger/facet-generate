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
use crate::reflection::format::{Named, VariantFormat};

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
