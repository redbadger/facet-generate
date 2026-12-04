#![allow(clippy::too_long_first_doc_paragraph)]
//! Code generation — transforms a [`Registry`] into source code.
//!
//! Each language has its own submodule (`kotlin`, `csharp`, `swift`, `typescript`)
//! behind a feature flag.
//!
//! ## Generation pipeline
//!
//! The generation pipeline has three layers, and each layer calls the next:
//! - **Installer** — (language-specific) scaffolds project files, package manifests, and
//!   generated source into an output directory. It calls the generator for each module.
//! - **Generator** ([`CodeGenerator`]) — writes a complete output file from a registry. It calls
//!   the emitter for each type.
//! - **Emitter** ([`Emitter`]) — walks the [`Format`](crate::reflection::format::Format) AST
//!   inside each [`Container`] and emits the target language equivalent for each node
//!   (type declarations, fields, serialization logic, etc.).
//!
//! ## Shared infrastructure
//!
//! - [`CodeGeneratorConfig`] — configuration (package name, encoding, custom types, etc.)
//! - [`indent`] — indentation-aware writer
//! - [`module`] — splits a registry by namespace into separate output modules
//! - [`plugin`] — extension point trait for injecting additional code into the pipeline

/// Utility function to generate indented text
pub mod indent;

/// Modules for code generation that map to Namespaces declared as `#[facet(fg::namespace = "my_namespace")]`
pub mod module;

/// Plugin infrastructure for extending code generation.
pub mod plugin;

/// Bincode serialization plugin — provides bincode-specific imports and helpers
/// through the plugin trait.
pub mod bincode;

/// JSON serialization plugin — provides JSON-specific imports, annotations, and
/// helpers through the plugin trait.
pub mod json;

/// Support for code-generation in C#
#[cfg(feature = "csharp")]
pub mod csharp;

/// Support for code-generation in Kotlin
#[cfg(feature = "kotlin")]
pub mod kotlin;

/// Support for code-generation in Swift
#[cfg(feature = "swift")]
pub mod swift;

/// Support for code-generation in TypeScript
#[cfg(feature = "typescript")]
pub mod typescript;

/// Common configuration objects and traits used in public APIs.
mod config;

/// Shared machinery for keeping generated identifiers out of the target
/// language's reserved words.
#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
pub(crate) mod naming;

/// Doc-comment text rules that every language module shares.
#[cfg_attr(
    not(any(
        feature = "swift",
        feature = "typescript",
        feature = "kotlin",
        feature = "csharp"
    )),
    allow(dead_code)
)]
pub(crate) mod doc_comment;

/// The error the installers report when a namespace's generated name collides
/// with a type, the root package or another namespace.
#[cfg_attr(
    not(any(
        feature = "swift",
        feature = "typescript",
        feature = "kotlin",
        feature = "csharp"
    )),
    allow(dead_code)
)]
pub(crate) mod collision;

/// Helpers that every installer shares: the check for an external module and
/// the step that writes the runtime files of the plugins.
#[cfg_attr(
    not(any(
        feature = "swift",
        feature = "typescript",
        feature = "kotlin",
        feature = "csharp"
    )),
    allow(dead_code)
)]
pub(crate) mod install;

/// The shape of a container or a variant, and the names of its members.
pub(crate) mod shape;

/// String literals in generated code, escaped for each language.
#[cfg(any(feature = "swift", feature = "kotlin", feature = "csharp"))]
pub(crate) mod literal;

/// The check for a tuple that is too long for a language's runtime.
#[cfg_attr(not(any(feature = "kotlin", feature = "csharp")), allow(dead_code))]
pub(crate) mod tuple_size;

use std::io::{Result, Write};

pub use config::*;
use indent::IndentWrite;

use crate::{
    Registry,
    reflection::format::{ContainerFormat, QualifiedTypeName},
};

#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
pub(crate) const SERDE_NAMESPACE: &str = "serde";
#[cfg(feature = "kotlin")]
pub(crate) const BINCODE_NAMESPACE: &str = "bincode";

/// Transforms a [`Registry`] into a complete source file. Each target language provides
/// its own implementation.
pub trait CodeGenerator<'a> {
    fn new(config: &'a CodeGeneratorConfig) -> Self;

    /// Generate code for the given [`Registry`] and write it to the provided `writer`.
    ///
    /// # Errors
    /// This function may fail if the writer encounters an error while writing the generated code.
    fn write_output<W: Write>(&mut self, writer: &mut W, registry: &Registry) -> Result<()>;
}

/// A borrowed view of a single type definition (struct or enum) from the
/// [`Registry`], ready to be passed to [`Emitter::write`].
#[derive(Debug)]
pub struct Container<'a> {
    pub name: &'a QualifiedTypeName,
    pub format: &'a ContainerFormat,
}

impl<'a> From<(&'a QualifiedTypeName, &'a ContainerFormat)> for Container<'a> {
    fn from(value: (&'a QualifiedTypeName, &'a ContainerFormat)) -> Self {
        Container {
            name: value.0,
            format: value.1,
        }
    }
}

/// Emits target-language source code for a single AST node.
///
/// `Emitter` is the core abstraction of the code-generation pipeline. Each target
/// language defines a **language tag** type — e.g.
/// [`csharp::CSharp`], [`kotlin::Kotlin`], [`swift::Swift`], [`typescript::TypeScript`]
/// — and then provides `Emitter<L>` implementations for the AST node types that
/// need to be rendered in that language.
///
/// # Type parameter
///
/// `L` is the **language tag**. It serves two purposes:
///
/// 1. **Dispatch** — A single AST type (e.g. [`Container`], [`Module`](module::Module),
///    `Named<Format>`) can implement `Emitter<L>` once per language, and the compiler
///    resolves the correct implementation from the tag alone.
/// 2. **Configuration** — Language tags carry per-invocation settings such as a list of
///    [`EmitterPlugin`](plugin::EmitterPlugin)s (e.g. `BincodePlugin` or `JsonPlugin`),
///    so implementations can conditionally emit serialization methods and delegate to
///    plugins at well-defined extension points.
///
/// # Typical implementors
///
/// | AST node | What it emits |
/// |---|---|
/// | [`Module`](module::Module) | File header: imports, package/namespace declarations |
/// | [`Container`] | A complete type: struct, enum, sealed class, etc. |
/// | `Named<Format>` | A single field / property declaration |
/// | `Format` | An inline type expression (e.g. `List<Int>`, `Optional<String>`) |
/// | `Doc` | Documentation comment (`///`, `/** */`, etc.) |
///
/// # Usage
///
/// Generators ([`CodeGenerator`] implementations) create an [`IndentedWriter`](indent::IndentedWriter),
/// construct the language tag, and then call `write` on each node in sequence:
///
/// ```rust,ignore
/// let w = &mut IndentedWriter::new(out, config.indent());
/// let lang = CSharp::new(&config, &registry);
///
/// Module::new(&config).write(w, &lang)?;       // header
/// for container in containers {
///     container.write(w, &lang)?;               // each type
/// }
/// ```
pub trait Emitter<L> {
    /// Write the code for this node to the provided [`IndentWrite`].
    ///
    /// `lang` selects the target language **and** carries configuration (e.g.
    /// encoding, plugins). When a type implements `Emitter` for multiple
    /// languages the compiler uses `lang` to disambiguate.
    ///
    /// The language tag is passed by shared reference so that it can be
    /// forwarded to sub-emitters without requiring `Clone` or `Copy`.
    ///
    /// # Errors
    ///
    /// Returns an error if the underlying writer fails.
    fn write<W: IndentWrite>(&self, writer: &mut W, lang: &L) -> Result<()>;
}

#[cfg(all(test, feature = "generate"))]
mod tests;

#[cfg(all(test, feature = "generate"))]
#[path = "./requalify_tests.rs"]
mod requalify_tests;

#[cfg(all(test, feature = "generate"))]
#[path = "./generates_tests.rs"]
mod generates_tests;
