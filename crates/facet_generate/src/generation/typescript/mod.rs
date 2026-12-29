//! TypeScript code generation.
//!
//! This module translates a [`Registry`](crate::Registry) of reflected type
//! definitions into idiomatic TypeScript source code.
//!
//! # Submodules (in pipeline order)
//!
//! 1. **generator** — Top-level orchestrator. [`TypeScriptCodeGenerator`] produces a complete
//!    TypeScript source file from a registry. It resolves qualified type names against the
//!    configuration (external packages, namespaces), and delegates writing to the emitter layer.
//!
//! 2. **emitter** — AST-to-source rendering. Implements
//!    [`Emitter<TypeScript>`](crate::generation::Emitter) for each AST node type
//!    ([`Module`](crate::generation::module::Module), [`Container`](crate::generation::Container),
//!    `Named<Format>`, `Format`, `Doc`). This is where the TypeScript language
//!    mapping lives: type aliases, an `export class` per struct and a
//!    discriminated-union `export type` per enum, and, through the plugins,
//!    serialize/deserialize code. Feature helpers
//!    (`ArrayOfT`, `SetOfT`, etc.) are embedded as `include_bytes!` snippets
//!    and emitted as needed.
//!
//! 3. **installer** — Project scaffolding. [`Installer`] writes a ready-to-build
//!    TypeScript project: it copies serde/bincode runtime sources, splits the
//!    registry by namespace into per-module files, and generates a
//!    `package.json` manifest.

pub use doc::write_doc;
pub(crate) use emitter::tag_field_name;
pub use emitter::{
    TypeScript, is_reserved_word, param_name, render_type, requalify, requalify_format,
};
pub use generator::TypeScriptCodeGenerator;
pub use installer::Installer;

// Hidden for the same reason as `generation::code`: the API is not stable yet.
#[doc(hidden)]
pub mod code;
mod doc;
mod emitter;
mod generator;
mod installer;
pub(crate) mod naming;

use crate::generation::{ExternalPackage, PackageLocation, config::package_url_path};

/// Returns the npm name of `package`, which is its key in the
/// `dependencies` of `package.json`.
///
/// For a [`PackageLocation::Path`] package, the name is its `for_namespace`.
/// For a [`PackageLocation::Url`] package, the name is the last segment of the
/// URL, or the last two segments for a scoped `@scope/name` package. Before
/// it splits the URL, this function removes a `?` query, a `#` fragment,
/// trailing slashes and a `.git` suffix.
///
/// The [`Installer`] writes this name in `package.json`. A plugin can use it
/// to refer to the same package.
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::{ExternalPackage, PackageLocation, typescript};
///
/// let package = ExternalPackage {
///     for_namespace: "geometry".to_string(),
///     location: PackageLocation::Url(
///         "https://registry.npmjs.org/@example/geometry.git".to_string(),
///     ),
///     module_name: None,
///     version: Some("^1.0.0".to_string()),
/// };
/// assert_eq!(typescript::package_name(&package), "@example/geometry");
/// ```
#[must_use]
pub fn package_name(package: &ExternalPackage) -> String {
    match &package.location {
        PackageLocation::Path(_) => package.for_namespace.clone(),
        PackageLocation::Url(url) => {
            let url = package_url_path(url);
            let parts: Vec<&str> = url.split('/').collect();
            if parts.len() >= 2 && parts[parts.len() - 2].starts_with('@') {
                format!("{}/{}", parts[parts.len() - 2], parts[parts.len() - 1])
            } else if let Some(last_segment) = parts.last() {
                (*last_segment).to_string()
            } else {
                url.to_string()
            }
        }
    }
}

/// Returns the path from which the generated code imports `package`.
///
/// The path starts with the [`package_name`]. For a [`PackageLocation::Path`]
/// package with a [`module_name`](ExternalPackage::module_name), the path
/// then has `/` and the `module_name`. A [`PackageLocation::Url`] package
/// does not use its `module_name`, because C# reads the same field as the
/// `NuGet` package ID of a `Url` package.
///
/// The emitter writes this path in the `import` of the namespace of
/// `package`. A plugin can use it to import from the same package.
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::{ExternalPackage, PackageLocation, typescript};
///
/// let package = ExternalPackage {
///     for_namespace: "geometry".to_string(),
///     location: PackageLocation::Path("../geometry".to_string()),
///     module_name: Some("shapes".to_string()),
///     version: None,
/// };
/// assert_eq!(typescript::import_path(&package), "geometry/shapes");
/// ```
#[must_use]
pub fn import_path(package: &ExternalPackage) -> String {
    let name = package_name(package);
    match (&package.location, &package.module_name) {
        (PackageLocation::Path(_), Some(module_name)) => format!("{name}/{module_name}"),
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url_package(url: &str) -> ExternalPackage {
        ExternalPackage {
            for_namespace: "geometry".to_string(),
            location: PackageLocation::Url(url.to_string()),
            module_name: None,
            version: None,
        }
    }

    #[test]
    fn package_name_of_a_plain_url() {
        let name = package_name(&url_package("https://registry.npmjs.org/shapes"));
        assert_eq!(name, "shapes");
    }

    #[test]
    fn package_name_of_a_scoped_url() {
        let name = package_name(&url_package("https://registry.npmjs.org/@example/shapes"));
        assert_eq!(name, "@example/shapes");
    }

    #[test]
    fn package_name_ignores_trailing_slashes() {
        let name = package_name(&url_package("https://registry.npmjs.org/shapes//"));
        assert_eq!(name, "shapes");
        let name = package_name(&url_package("https://registry.npmjs.org/@example/shapes/"));
        assert_eq!(name, "@example/shapes");
    }

    #[test]
    fn package_name_ignores_a_git_suffix() {
        let name = package_name(&url_package("https://github.com/example/shapes.git"));
        assert_eq!(name, "shapes");
    }

    #[test]
    fn package_name_ignores_a_query_and_a_fragment() {
        let name = package_name(&url_package("https://registry.npmjs.org/shapes?v=1"));
        assert_eq!(name, "shapes");
        let name = package_name(&url_package("https://github.com/example/shapes#main"));
        assert_eq!(name, "shapes");
        let name = package_name(&url_package("https://example.com/shapes#a?b"));
        assert_eq!(name, "shapes");
    }

    #[test]
    fn package_name_ignores_all_suffixes_together() {
        let name = package_name(&url_package(
            "https://example.com/git/@example/shapes.git/?ref=v1#readme",
        ));
        assert_eq!(name, "@example/shapes");
    }

    #[test]
    fn import_path_ignores_the_module_name_of_a_url_package() {
        let package = ExternalPackage {
            module_name: Some("Example.Shapes".to_string()),
            ..url_package("https://registry.npmjs.org/@example/shapes")
        };
        assert_eq!(import_path(&package), "@example/shapes");
    }

    #[test]
    fn import_path_appends_the_module_name_of_a_path_package() {
        let package = ExternalPackage {
            for_namespace: "geometry".to_string(),
            location: PackageLocation::Path("../geometry".to_string()),
            module_name: Some("geometry".to_string()),
            version: None,
        };
        assert_eq!(import_path(&package), "geometry/geometry");
    }
}
