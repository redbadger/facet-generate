//! C# code generation — MVVM-friendly types with file-scoped namespaces.
//!
//! This module translates a [`Registry`](crate::Registry) of reflected type
//! definitions into idiomatic C# source code targeting .NET with the
//! `CommunityToolkit.Mvvm` MVVM pattern.
//!
//! # Submodules (in pipeline order)
//!
//! 1. **generator** — Top-level orchestrator. [`CSharpCodeGenerator`] produces a complete C# source
//!    file from a registry. It resolves qualified type names using the dotted namespace convention
//!    (e.g. `Company.Models.Shared.Child`) and then delegates writing to the emitter layer.
//!
//! 2. **emitter** — AST-to-source rendering. Implements
//!    [`Emitter<CSharp>`](crate::generation::Emitter) for each AST node type
//!    ([`Module`](crate::generation::module::Module), [`Container`](crate::generation::Container),
//!    `Named<Format>`, `Format`, `Doc`). Structs become
//!    `partial class : ObservableObject` with `[ObservableProperty]` partial
//!    properties, `required` unless the field is an `Option`; enums become either native `public enum` (all-unit) or
//!    `abstract record` + `sealed record` variant hierarchies (mixed/data).
//!    Serialization uses `System.Text.Json` annotations for JSON and
//!    `IBincodeSerializable`/`IBincodeDeserializable<T>` interfaces for Bincode.
//!    Like Kotlin/Swift/TypeScript, C# uses reusable helper functions for
//!    serializing container types. C# places these in a shared runtime file
//!    (`Facet/Runtime/Bincode/BincodeHelpers.cs`) rather than in each module,
//!    since C# `using` directives make a shared namespace globally accessible.
//!
//! 3. **installer** — Project scaffolding. [`Installer`] writes a ready-to-build
//!    C# project: it copies runtime files to `Facet/Runtime/` subdirectories,
//!    splits the registry by namespace into per-module `.cs` files, and
//!    generates a `.csproj` manifest with a `NuGet` `PackageReference` and
//!    `ProjectReference` entries.

pub mod code;
mod config;
mod doc;
mod emitter;
mod generator;
mod installer;
pub(crate) mod naming;

pub use config::CSharpConfig;
pub use emitter::{CSharp, requalify, requalify_format};
pub(crate) use emitter::{
    is_value_type, needs_deep_equality, render_comparer, render_type_hiding, unwrap_single,
};
pub use generator::CSharpCodeGenerator;
pub use installer::Installer;
pub(crate) use installer::serde_runtime_files;

/// A C# string literal that holds `value`.
///
/// The literal escapes `"`, `\` and control characters.
pub(crate) fn string_literal(value: &str) -> String {
    crate::generation::literal::string(
        value,
        crate::generation::literal::UnicodeEscape::FourDigits,
        &[],
        // C# reads LINE SEPARATOR and PARAGRAPH SEPARATOR as new lines, which a string
        // literal cannot contain (CS1010).
        &['\u{2028}', '\u{2029}'],
    )
}
