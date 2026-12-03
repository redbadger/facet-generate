use std::{collections::BTreeSet, path::Path};

use crate::{
    generation::{CodeGeneratorConfig, ExternalPackages, plugin::RuntimeFile},
    reflection::format::Namespace,
};

/// Returns `true` if one of `external_packages` supplies the module split
/// from the registry as `config`, so that the installer does not generate it.
pub(crate) fn is_external(
    external_packages: &ExternalPackages,
    config: &CodeGeneratorConfig,
) -> bool {
    // Decide from the module's namespace, not its name. The root module's
    // name is the package name, which can be spelled like an external
    // namespace.
    match &config.namespace {
        Namespace::Root => false,
        Namespace::Named(namespace) => external_packages.contains_key(namespace),
    }
}

/// Writes each of `files` into `install_dir` at its relative path, and
/// returns the relative paths that it wrote, in order.
///
/// It writes each relative path one time. If two files have the same path,
/// the first one wins, because plugins share runtime files. It creates the
/// parent directories of each file.
///
/// # Errors
///
/// Returns an error if a directory or a file cannot be written.
pub(crate) fn write_runtime_files(
    install_dir: &Path,
    files: impl IntoIterator<Item = RuntimeFile>,
) -> std::io::Result<Vec<String>> {
    let mut seen = BTreeSet::new();
    let mut written = Vec::new();
    for file in files {
        if !seen.insert(file.relative_path.clone()) {
            continue;
        }
        let dest = install_dir.join(&file.relative_path);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&dest, &file.contents)?;
        written.push(file.relative_path);
    }
    Ok(written)
}
