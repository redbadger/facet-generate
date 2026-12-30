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
//!    (`Facet/Runtime/Bincode/BincodeHelpers.cs`) rather than per-module snippets,
//!    since C# `using` directives make a shared namespace globally accessible.
//!
//! 3. **installer** — Project scaffolding. [`Installer`] writes a ready-to-build
//!    C# project: it copies runtime files to `Facet/Runtime/` subdirectories,
//!    splits the registry by namespace into per-module `.cs` files, and
//!    generates a `.csproj` manifest with a `NuGet` `PackageReference` and
//!    `ProjectReference` entries.

// Hidden for the same reason as `generation::code`: the API is not stable yet.
#[doc(hidden)]
pub mod code;
mod config;
mod doc;
mod emitter;
mod generator;
mod installer;
pub(crate) mod naming;

pub use config::CSharpConfig;
pub use doc::write_doc;
pub use emitter::{CSharp, escape_identifier, render_type, requalify, requalify_format};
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

/// Returns the C# name of the type that has the Rust name `name`, as the
/// emitter declares it.
///
/// The C# name is `name` in `UpperCamelCase`. Give the name as the registry
/// has it, which is the name after a `#[facet(rename = "...")]`. A plugin
/// can use this function to refer to a type that the emitter declares.
///
/// The result does not include a namespace. To refer to a type of another
/// namespace, use [`requalify_format`] or [`CSharpConfig::requalify_format`],
/// then [`render_type`].
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::csharp;
///
/// assert_eq!(csharp::type_name("my_effect"), "MyEffect");
/// assert_eq!(csharp::type_name("Event"), "Event");
/// ```
#[must_use]
pub fn type_name(name: &str) -> String {
    naming::type_case(name)
}

/// Returns the C# namespace of the module that has the dotted name
/// `module`, as the emitter declares it.
///
/// Each segment of `module` is in `UpperCamelCase`. Give the module name of
/// the module that the generator writes, which
/// [`CodeGeneratorConfig::module_name`](crate::generation::CodeGeneratorConfig::module_name)
/// returns.
///
/// This function does not read the mappings of
/// [`CSharpConfig::external_namespace`]. The generator does not write a
/// module in a mapped namespace, so the mappings do not change the namespace
/// of a module that it writes. To refer to a type of another namespace, use
/// [`CSharpConfig::requalify_format`], which applies the mappings, then
/// [`render_type`].
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::csharp;
///
/// assert_eq!(csharp::namespace_name("example.shared"), "Example.Shared");
/// assert_eq!(csharp::namespace_name("my_app"), "MyApp");
/// ```
#[must_use]
pub fn namespace_name(module: &str) -> String {
    naming::namespace_name(module)
}

/// Returns the C# name of the nested record for the variant `variant` of
/// the enum `enum_name`, as the emitter declares it.
///
/// Give both names as the registry has them. The emitter writes a record for
/// each variant of an enum that has a variant with data. The record name is
/// `variant` in `UpperCamelCase`. C# does not let a nested type have the name
/// of the type that holds it (CS0542). Thus, if the record name is the
/// [`type_name`] of the enum, the record name gets a trailing underscore.
///
/// An enum with unit variants only is a C# `enum`, not a record hierarchy.
/// This function does not give the names of its members.
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::csharp;
///
/// assert_eq!(csharp::variant_record_name("Event", "Clicked"), "Clicked");
/// assert_eq!(csharp::variant_record_name("Event", "Event"), "Event_");
/// assert_eq!(csharp::variant_record_name("my_event", "MyEvent"), "MyEvent_");
/// ```
#[must_use]
pub fn variant_record_name(enum_name: &str, variant: &str) -> String {
    naming::variant_record_name(enum_name, variant)
}

/// Returns the C# name of the property for the member `member` of the
/// variant `variant` of the enum `enum_name`, as the emitter declares it.
///
/// Give each name as the registry has it. The member of a variant is one of
/// these:
///
/// - `"value"` for the payload of a newtype variant.
/// - `"field0"`, `"field1"` and so on for the fields of a tuple variant.
/// - The field name for a field of a struct variant.
///
/// The property name is `member` in `UpperCamelCase`. C# does not let a
/// member have the name of the type that holds it (CS0542). Thus, if the
/// property name is the [`variant_record_name`], the property name gets a
/// trailing underscore.
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::csharp;
///
/// assert_eq!(csharp::variant_property_name("Effect", "Http", "value"), "Value");
/// assert_eq!(csharp::variant_property_name("Effect", "Value", "value"), "Value_");
/// assert_eq!(csharp::variant_property_name("Event", "Moved", "field0"), "Field0");
/// ```
#[must_use]
pub fn variant_property_name(enum_name: &str, variant: &str, member: &str) -> String {
    naming::variant_property_name(enum_name, variant, member)
}
