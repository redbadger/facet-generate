//! TypeScript code generation.
//!
//! This module translates a [`Registry`] of reflected type
//! definitions into idiomatic TypeScript source code.
//!
//! # Submodules (in pipeline order)
//!
//! 1. **generator** — Top-level orchestrator. [`TypeScriptCodeGenerator`](crate::generation::typescript::TypeScriptCodeGenerator) implements
//!    [`CodeGenerator`] to produce a complete TypeScript source file
//!    from a registry. It resolves qualified type names against the
//!    configuration (external packages, namespaces), and delegates writing to the emitter layer.
//!
//! 2. **emitter** — AST-to-source rendering. Implements
//!    [`Emitter<TypeScript>`] for each AST node type
//!    ([`Module`](crate::generation::module::Module), [`Container`],
//!    `Named<Format>`, `Format`, `Doc`). This is where the TypeScript language
//!    mapping lives: type aliases, an `export class` per struct and a
//!    discriminated-union `export type` per enum, and, through the plugins,
//!    serialize/deserialize code. Feature helpers
//!    (`ArrayOfT`, `SetOfT`, etc.) are embedded as `include_bytes!` snippets
//!    and emitted as needed.
//!
//! 3. **installer** — Project scaffolding. [`Installer`](crate::generation::typescript::Installer) implements
//!    [`SourceInstaller`] to write a ready-to-build
//!    TypeScript project: it copies serde/bincode runtime sources, splits the
//!    registry by namespace into per-module files, and generates a
//!    `package.json` manifest.

pub use doc::write_doc;
pub use emitter::{
    TypeScript, is_reserved_word, param_name, render_type, requalify, requalify_format,
};
pub use generator::TypeScriptCodeGenerator;
pub use installer::Installer;

mod doc;
mod emitter;
mod generator;
mod installer;
pub(crate) mod naming;

use crate::generation::{ExternalPackage, PackageLocation};

/// The npm name of `package`, which is its key in `package.json`.
///
/// For a [`PackageLocation::Path`] package, the name is its `for_namespace`.
/// For a [`PackageLocation::Url`] package, the name is the last segment of the
/// URL, or the last two segments for a scoped `@scope/name` package.
pub(crate) fn package_name(package: &ExternalPackage) -> String {
    match &package.location {
        PackageLocation::Path(_) => package.for_namespace.clone(),
        PackageLocation::Url(url) => {
            let parts: Vec<&str> = url.split('/').collect();
            if parts.len() >= 2 && parts[parts.len() - 2].starts_with('@') {
                format!("{}/{}", parts[parts.len() - 2], parts[parts.len() - 1])
            } else if let Some(last_segment) = parts.last() {
                (*last_segment).to_string()
            } else {
                url.clone()
            }
        }
    }
}

/// The path from which the generated code imports `package`: its
/// [`package_name`], then `/module_name` when the package has a `module_name`.
pub(crate) fn import_path(package: &ExternalPackage) -> String {
    let name = package_name(package);
    match &package.module_name {
        Some(module_name) => format!("{name}/{module_name}"),
        None => name,
    }
}
