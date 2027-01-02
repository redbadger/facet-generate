#![allow(clippy::too_long_first_doc_paragraph)]
//! Code generation — transforms a [`Registry`](crate::Registry) into source code.
//!
//! Each language has its own submodule (`kotlin`, `csharp`, `swift`, `typescript`)
//! behind a feature flag.
//!
//! ## Generation pipeline
//!
//! The generation pipeline has three layers, and each layer calls the next:
//! - **Installer** — (language-specific) scaffolds project files, package manifests, and
//!   generated source into an output directory. It calls the generator for each module.
//! - **Generator** — (language-specific, for example `KotlinCodeGenerator`) writes a complete
//!   output file from a registry with its `output` method. It calls the emitter for each type.
//! - **Emitter** ([`Emitter`]) — walks the [`Format`](crate::reflection::format::Format) AST
//!   inside each [`Container`] and emits the target language equivalent for each node
//!   (type declarations, fields, serialization logic, etc.).
//!
//! ## Shared infrastructure
//!
//! - [`CodeGeneratorConfig`] — configuration (package name, encoding, custom types, etc.)
//! - [`code`] — blocks of generated code that look like the code they generate
//! - [`indent`] — indentation-aware writer
//! - [`module`] — splits a registry by namespace into separate output modules
//! - [`plugin`] — extension point trait for injecting additional code into the pipeline

pub mod code;

pub mod indent;

pub mod module;

pub mod plugin;

mod item;
mod module_view;

#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
mod checked_plan;

#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
pub(crate) mod plugin_items;

#[cfg(all(
    test,
    any(
        feature = "swift",
        feature = "typescript",
        feature = "kotlin",
        feature = "csharp"
    )
))]
mod hook_probe;

pub mod bincode;

pub mod json;

#[cfg(feature = "csharp")]
pub mod csharp;

#[cfg(feature = "kotlin")]
pub mod kotlin;

#[cfg(feature = "swift")]
pub mod swift;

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

/// Functions that every installer shares: the check for an external module and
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
#[cfg(any(feature = "kotlin", feature = "csharp"))]
pub(crate) mod tuple_size;

use std::io;

pub use config::*;
use indent::IndentWrite;

use crate::reflection::format::{ContainerFormat, QualifiedTypeName};

#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
pub(crate) const SERDE_NAMESPACE: &str = "serde";
#[cfg(feature = "kotlin")]
pub(crate) const BINCODE_NAMESPACE: &str = "bincode";

/// Transforms a [`Registry`](crate::Registry) into a complete source file. Each
/// target language provides its own implementation.
///
/// Only the tests use this trait, to run each generator in the same way. Outside
/// the tests, each generator's own `new` and `output` methods do the same work.
/// The `cfg` names the features whose tests use the trait: `emit_two_modules!`
/// needs Kotlin, Swift or TypeScript, and the expect-file tests need all four.
#[cfg(all(
    test,
    any(feature = "kotlin", feature = "swift", feature = "typescript")
))]
pub(crate) trait CodeGenerator<'a> {
    fn new(config: &'a CodeGeneratorConfig) -> Self;

    /// Generate code for the given [`Registry`](crate::Registry) and write it to the provided `writer`.
    ///
    /// # Errors
    /// This function may fail if the writer encounters an error while writing the generated code.
    fn write_output<W: std::io::Write>(
        &mut self,
        writer: &mut W,
        registry: &crate::Registry,
    ) -> Result<(), GenerationError>;
}

/// A borrowed view of a single type definition (struct or enum) from the
/// [`Registry`](crate::Registry), ready to be passed to [`Emitter::write`].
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
/// | [`Container`] | A complete type: struct, enum, sealed class, etc., without the items of the plugins |
/// | `Named<Format>` | A single field / property declaration |
/// | `Format` | An inline type expression (e.g. `List<Int>`, `Optional<String>`) |
/// | `Doc` | Documentation comment (`///`, `/** */`, etc.) |
///
/// # The items of the plugins
///
/// An emitter does not write an [`Item`](plugin::Item). Only a generator calls
/// [`type_items`](plugin::EmitterPlugin::type_items) and
/// [`module_items`](plugin::EmitterPlugin::module_items), checks the names of the
/// items, and writes them. So if you call `write` on a [`Container`], you get the
/// type without declarations that a plugin puts beside it, such as the
/// `serialize{Enum}` function of `BincodePlugin` in TypeScript. If you call
/// `write` on a [`Module`](module::Module), you get the header without the
/// functions that the code of the types calls, such as `serializeArray`. To get
/// all the items, use the `output` function of a generator.
///
/// # Usage
///
/// Generators (such as `KotlinCodeGenerator`) create an [`IndentedWriter`](indent::IndentedWriter),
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
    /// Returns an error if the underlying writer fails. The Swift emitter also
    /// returns an error if the element of a set or the key of a map is not
    /// `Hashable`. The `?` operator converts that error to
    /// [`GenerationError::Invalid`].
    fn write<W: IndentWrite>(&self, writer: &mut W, lang: &L) -> io::Result<()>;
}

#[cfg(all(test, feature = "generate"))]
mod tests;

#[cfg(all(test, feature = "generate"))]
mod requalify_tests;

#[cfg(all(test, feature = "generate"))]
mod generates_tests;

#[cfg(all(test, feature = "generate"))]
mod plugin_name_tests;

#[cfg(all(test, feature = "generate"))]
mod module_of_tests;

#[cfg(all(test, feature = "generate"))]
mod plugin_items_tests;

#[cfg(all(test, feature = "generate"))]
mod check_order_tests;
