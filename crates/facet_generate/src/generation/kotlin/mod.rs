//! Kotlin code generation — the canonical target-language implementation.
//!
//! This module translates a [`Registry`](crate::Registry) of reflected type
//! definitions into idiomatic Kotlin source code. It serves as the reference
//! implementation for adding new target languages.
//!
//! # Submodules (in pipeline order)
//!
//! 1. **generator** — Top-level orchestrator. [`KotlinCodeGenerator`] implements
//!    [`CodeGenerator`](crate::generation::CodeGenerator) to produce a complete Kotlin source file from a
//!    registry. It resolves qualified type names against the configuration
//!    (external packages, namespaces) and then delegates writing to the emitter
//!    layer.
//!
//! 2. **emitter** — AST-to-source rendering. Implements
//!    [`Emitter<Kotlin>`](crate::generation::Emitter) for each AST node type
//!    ([`Module`](crate::generation::module::Module), [`Container`](crate::generation::Container),
//!    `Named<Format>`, `Format`, `Doc`). This is where the Kotlin language
//!    mapping lives: type names, serialization annotations, `data class` /
//!    `sealed interface` / `enum class` selection, and bincode
//!    serialize/deserialize method generation. Feature helpers (`BigInt`, `ListOfT`,
//!    etc.) are embedded as `include_bytes!` snippets and emitted as needed.
//!
//! 3. **installer** — Project scaffolding. [`Installer`] implements
//!    [`SourceInstaller`](crate::generation::SourceInstaller) to write a
//!    Kotlin project: it copies serde/bincode runtime sources, splits the
//!    registry by namespace into per-module files, and generates a
//!    `build.gradle.kts` manifest.

mod doc;
mod emitter;
mod generator;
mod installer;
pub(crate) mod naming;

use crate::generation::plugin::RuntimeFile;

pub use doc::write_doc;
pub use emitter::{
    Kotlin, enum_constant_name, escape_identifier, field_name, render_type, requalify,
    requalify_format, variant_class_name,
};
pub use generator::KotlinCodeGenerator;
pub use installer::Installer;

/// A Kotlin string literal that holds `value`.
///
/// The literal escapes `"`, `\`, `$` and control characters. Thus Kotlin
/// reads `value` back without a change, and does not interpolate a `$`.
pub(crate) fn string_literal(value: &str) -> String {
    crate::generation::literal::string(
        value,
        crate::generation::literal::UnicodeEscape::FourDigits,
        &['$'],
        &[],
    )
}

/// The serde Kotlin runtime sources, which each codec plugin installs under
/// `com/novi/serde/`.
pub(crate) fn serde_runtime_files() -> Vec<RuntimeFile> {
    static SERDE: include_dir::Dir<'static> =
        include_dir::include_dir!("$CARGO_MANIFEST_DIR/runtime/kotlin/com/novi/serde");
    SERDE
        .files()
        .map(|f| RuntimeFile {
            relative_path: format!("com/novi/serde/{}", f.path().display()),
            contents: f.contents().to_vec(),
        })
        .collect()
}
