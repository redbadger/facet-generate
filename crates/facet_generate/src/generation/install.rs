#[cfg(any(feature = "kotlin", feature = "csharp"))]
use std::collections::BTreeMap;
use std::{
    collections::BTreeSet,
    fs::File,
    io::{BufWriter, Write as _},
    path::Path,
};

#[cfg(any(feature = "kotlin", feature = "csharp"))]
use crate::{Registry, generation::module::Module, reflection::format::QualifiedTypeName};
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
    match config.namespace() {
        Namespace::Root => false,
        Namespace::Named(namespace) => external_packages.contains_key(namespace),
    }
}

/// The config that the Swift and TypeScript installers generate a module
/// with: `config`, as split from the registry, with `external_packages`, and
/// with `package_name` as its parent when it is a namespaced module.
///
/// The module keeps its name, so a namespaced module keeps the namespace as
/// its name. The parent only records the root package, which the module
/// refers to for the ROOT types it references. The Kotlin and C# installers
/// nest a namespaced module under the root package instead, so its name
/// changes (see [`nested_modules`]).
#[cfg(any(feature = "swift", feature = "typescript"))]
pub(crate) fn flat_module_config(
    config: &CodeGeneratorConfig,
    package_name: &str,
    external_packages: &ExternalPackages,
) -> CodeGeneratorConfig {
    config
        .clone()
        .with_external_packages(external_packages.clone())
        .with_root_package(package_name)
}

/// The types of the root module among `generated`, each module with the
/// config of its generator. Every generated module has them in scope.
#[cfg(any(feature = "kotlin", feature = "csharp"))]
pub(crate) fn root_types<'r>(
    generated: impl Iterator<Item = (&'r CodeGeneratorConfig, &'r Registry)>,
) -> Vec<&'r QualifiedTypeName> {
    generated
        .filter(|(config, _)| *config.namespace() == Namespace::Root)
        .flat_map(|(_, registry)| registry.keys())
        .collect()
}

/// The modules that the Kotlin and C# installers generate, in the order of
/// `modules`, each with the config that its generator uses.
///
/// It skips each module that one of `external_packages` supplies (see
/// [`is_external`]). It nests each other module under `package_name` with
/// [`with_parent`](CodeGeneratorConfig::with_parent), so a namespaced module
/// gets the name `<package_name>.<namespace>`. Each config gets
/// `external_packages`. The Swift and TypeScript installers keep the module
/// name and only record the parent instead (see [`flat_module_config`]).
#[cfg(any(feature = "kotlin", feature = "csharp"))]
pub(crate) fn nested_modules<'m>(
    modules: &'m BTreeMap<Module, Registry>,
    package_name: &str,
    external_packages: &ExternalPackages,
) -> Vec<(CodeGeneratorConfig, &'m Registry)> {
    modules
        .iter()
        .filter(|(m, _)| !is_external(external_packages, m.config()))
        .map(|(m, registry)| {
            let config = m
                .config()
                .clone()
                .with_parent(package_name)
                .with_external_packages(external_packages.clone());
            (config, registry)
        })
        .collect()
}

/// Creates the file at `path`, and gives `write` a buffered writer for it.
///
/// The emitters write short pieces of text, and without the buffer each piece
/// is a system call. If `write` fails, the file keeps the text that `write`
/// wrote before the error.
///
/// # Errors
///
/// Returns an error if the file cannot be created or written, and each error
/// that `write` returns.
pub(crate) fn write_file(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut writer = BufWriter::new(File::create(path)?);
    write(&mut writer)?;
    // A drop also flushes the buffer, but it ignores an error.
    writer.flush()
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

/// Puts `prefix` at the start of each line of `text` that is not empty.
///
/// The function splits `text` with [`str::lines`], so a line can end with `\n` or `\r\n`. The
/// result joins the lines with `\n`. If `text` ends with `\n`, the result ends with `\n` too.
#[cfg(any(feature = "swift", feature = "csharp"))]
pub(crate) fn indent_lines(prefix: &str, text: &str) -> String {
    let mut output = String::with_capacity(text.len() + text.len() / 2);
    for (i, line) in text.lines().enumerate() {
        if i > 0 {
            output.push('\n');
        }
        if !line.is_empty() {
            output.push_str(prefix);
        }
        output.push_str(line);
    }
    if text.ends_with('\n') {
        output.push('\n');
    }
    output
}

#[cfg(test)]
mod write_file_tests {
    use std::io::{Error, Write as _};

    use super::write_file;

    #[test]
    fn writes_the_contents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("module.txt");
        std::fs::write(&path, "the old contents of the file").unwrap();
        write_file(&path, |w| {
            write!(w, "one ")?;
            writeln!(w, "two")
        })
        .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one two\n");
    }

    #[test]
    fn returns_an_error_and_keeps_the_text_before_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("module.txt");
        let error = write_file(&path, |w| {
            write!(w, "one")?;
            Err(Error::other("no more"))
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "no more");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one");
    }

    #[test]
    fn returns_an_error_if_the_directory_does_not_exist() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing").join("module.txt");
        let error = write_file(&path, |_| Ok(())).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    }
}

#[cfg(all(test, any(feature = "swift", feature = "csharp")))]
mod tests {
    use super::indent_lines;

    // These tests come from the `indent_all_*` tests of the `indent` crate (0.1.1), which this
    // function replaces.

    #[test]
    fn single_line_without_newline() {
        assert_eq!(indent_lines("  ", "foo"), "  foo");
    }

    #[test]
    fn single_line_with_newline() {
        assert_eq!(indent_lines("  ", "foo\n"), "  foo\n");
    }

    #[test]
    fn empty_text() {
        assert_eq!(indent_lines("  ", ""), "");
    }

    #[test]
    fn empty_first_line() {
        assert_eq!(indent_lines("  ", "\nfoo\n\nbar"), "\n  foo\n\n  bar");
    }

    #[test]
    fn empty_line_in_the_middle() {
        assert_eq!(indent_lines("  ", "foo\n\nbar"), "  foo\n\n  bar");
    }

    #[test]
    fn multiline_with_newline() {
        assert_eq!(indent_lines("- ", "foo\nbar\n"), "- foo\n- bar\n");
    }

    #[test]
    fn crlf_becomes_lf() {
        assert_eq!(indent_lines("  ", "foo\r\nbar\r\n"), "  foo\n  bar\n");
    }
}
