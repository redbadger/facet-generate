use std::{
    collections::BTreeSet,
    fmt::{self, Display, Formatter},
    fs,
    path::{Path, PathBuf},
};

use expect_test::{ExpectFile, expect_file};
use ignore::WalkBuilder;
use tempfile::tempdir;

/// Target languages included in snapshot integration tests. Used to loop over languages
/// in a single test, dispatching to the appropriate installer for each.
#[derive(Clone, Copy, Debug)]
pub enum TargetLanguage {
    Kotlin,
    Swift,
    TypeScript,
    CSharp,
}

impl Display for TargetLanguage {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Kotlin => write!(f, "Kotlin"),
            Self::Swift => write!(f, "Swift"),
            Self::TypeScript => write!(f, "TypeScript"),
            Self::CSharp => write!(f, "CSharp"),
        }
    }
}

mod basic;
mod with_bytes;
mod with_enums_across_namespaces;
mod with_namespaces_as_external;
mod with_namespaces_as_internal;
mod with_same_name_in_two_namespaces;
mod with_serialization;
mod with_serialization_and_namespaces_as_external;
mod with_serialization_and_serde_external;
mod with_serialization_and_serde_internal;
mod with_serialization_and_serde_local;
mod with_sibling_namespaces;
mod with_uuid;

/// A target of a snapshot test: an installer setup with a snapshot directory
/// of its own. [`TargetLanguage`] is the usual target.
trait SnapshotTarget: Copy + Display {
    /// The name of the snapshot directory of the target.
    fn dir_name(self) -> String;

    /// The directories, relative to the root of a package, into which the
    /// installer and its plugins write runtime files.
    fn runtime_dirs(self) -> &'static [&'static str];
}

impl SnapshotTarget for TargetLanguage {
    /// The `Display` name of the language in lowercase, for example `kotlin`.
    fn dir_name(self) -> String {
        self.to_string().to_lowercase()
    }

    /// The plugins write runtime files with `install::write_runtime_files`.
    /// The C# installer also writes its core runtime files into
    /// `Facet/Runtime`.
    fn runtime_dirs(self) -> &'static [&'static str] {
        match self {
            Self::Kotlin => &["com/novi"],
            Self::Swift => &["Sources/Serde"],
            Self::TypeScript => &["serde", "bincode"],
            Self::CSharp => &["Facet/Runtime"],
        }
    }
}

/// The name of the snapshot file that lists the runtime files of a target.
const RUNTIME_LIST: &str = "runtime.txt";

/// Runs `install` once for each target in `targets`, each time into a new
/// temporary directory. Then checks the files that `install` writes against
/// the snapshot directory of the target, `snapshots/<dir name>` (see
/// [`SnapshotTarget::dir_name`]).
///
/// A file in a runtime directory of the target (see
/// [`SnapshotTarget::runtime_dirs`]) is a copy of a runtime source of the
/// crate, so the check does not compare its contents. The check compares the
/// list of these files, sorted, with `runtime.txt` in the snapshot directory.
/// If `install` writes no runtime file, there is no `runtime.txt`. The check
/// compares each other file with the file at the same relative path in the
/// snapshot directory.
///
/// At the end, the check fails if `snapshots` holds a file that no installer
/// wrote, for example a file of a type that the generator no longer writes.
/// The check ignores the files that `.gitignore` ignores, such as a Swift
/// `.build` directory.
fn check_installers<T: SnapshotTarget>(
    snapshots: &Path,
    targets: &[T],
    install: impl Fn(T, &Path),
) {
    check_installers_with_runtime_root(snapshots, targets, |_| "", install);
}

/// Does the same as [`check_installers`], but for each target the runtime
/// directories are in `runtime_root(target)`, relative to the temporary
/// directory. Use it when `install` writes the runtime as a package of its
/// own, in a subdirectory.
fn check_installers_with_runtime_root<T: SnapshotTarget>(
    snapshots: &Path,
    targets: &[T],
    runtime_root: impl Fn(T) -> &'static str,
    install: impl Fn(T, &Path),
) {
    // The files that the snapshots must hold, relative to `snapshots`.
    let mut expected_files = BTreeSet::new();

    for &target in targets {
        let target_dir = PathBuf::from(target.dir_name());
        let tmp_dir = tempdir().unwrap();
        let tmp_path = tmp_dir.path();

        let snapshot_dir = snapshots.join(&target_dir);
        fs::create_dir_all(&snapshot_dir).unwrap();

        install(target, tmp_path);

        let root = Path::new(runtime_root(target));
        let runtime_dirs: Vec<PathBuf> = target
            .runtime_dirs()
            .iter()
            .map(|dir| root.join(dir))
            .collect();

        let mut runtime_files = Vec::new();
        for relative_path in files_in(tmp_path) {
            assert_ne!(
                relative_path,
                Path::new(RUNTIME_LIST),
                "{target} installed a file with the name of the runtime list"
            );
            if runtime_dirs
                .iter()
                .any(|dir| relative_path.starts_with(dir))
            {
                let components: Vec<_> = relative_path
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                runtime_files.push(components.join("/"));
                continue;
            }
            expected_files.insert(target_dir.join(&relative_path));
            let expected = snapshot_dir.join(&relative_path);
            fs::create_dir_all(expected.parent().unwrap()).unwrap();
            let actual = fs::read_to_string(tmp_path.join(&relative_path)).unwrap();
            check(&actual, &expect_file!(&expected));
        }

        runtime_files.sort();
        let mut list = String::new();
        for path in &runtime_files {
            list.push_str(path);
            list.push('\n');
        }
        if !list.is_empty() {
            expected_files.insert(target_dir.join(RUNTIME_LIST));
        }
        check(&list, &expect_file!(&snapshot_dir.join(RUNTIME_LIST)));
    }

    let stale: Vec<_> = files_in(snapshots)
        .into_iter()
        .filter(|path| !expected_files.contains(path))
        .collect();
    assert!(
        stale.is_empty(),
        "{} holds files that no installer writes. Delete them:\n{}",
        snapshots.display(),
        stale
            .iter()
            .map(|path| format!("  {}", path.display()))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// Returns the path of each file in `dir`, relative to `dir`. It does not
/// return a file that a `.gitignore` file ignores.
fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    // `require_git(false)`: use `.gitignore` also in a checkout with no
    // `.git`, such as a jj repository that is not colocated.
    for entry in WalkBuilder::new(dir)
        .hidden(false)
        .require_git(false)
        .follow_links(true)
        .build()
    {
        if let Ok(entry) = entry
            && let Some(file_type) = entry.file_type()
            && file_type.is_file()
        {
            files.push(entry.path().strip_prefix(dir).unwrap().to_path_buf());
        }
    }
    files
}

fn check(actual: &str, expect: &ExpectFile) {
    expect.assert_eq(actual);
}
