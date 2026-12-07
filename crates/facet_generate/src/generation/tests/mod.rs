use std::{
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

/// Runs `install` once for each language in `targets`, each time into a new
/// temporary directory. Then checks each file that `install` writes against
/// the file at the same relative path in `snapshots/<language>`.
///
/// The name of the snapshot directory for a language is its `Display` name in
/// lowercase, for example `kotlin`.
fn check_installers(
    snapshots: &Path,
    targets: &[TargetLanguage],
    install: impl Fn(TargetLanguage, &Path),
) {
    for &target in targets {
        let tmp_dir = tempdir().unwrap();
        let tmp_path = tmp_dir.path();

        let snapshot_dir = snapshots.join(target.to_string().to_lowercase());
        fs::create_dir_all(&snapshot_dir).unwrap();

        install(target, tmp_path);

        for (actual, expected) in read_files_and_create_expect_dirs(tmp_path, &snapshot_dir) {
            check(&actual, &expect_file!(&expected));
        }
    }
}

fn read_files_and_create_expect_dirs(
    tmp_path: impl AsRef<Path>,
    out_dir: impl AsRef<Path>,
) -> Vec<(String, PathBuf)> {
    let mut files = Vec::new();
    for entry in WalkBuilder::new(&tmp_path)
        .hidden(false)
        .follow_links(true)
        .build()
    {
        if let Ok(entry) = entry
            && let Some(file_type) = entry.file_type()
            && file_type.is_file()
        {
            let relative_path = entry.path().strip_prefix(&tmp_path).unwrap();
            let expected = out_dir.as_ref().join(relative_path);

            fs::create_dir_all(expected.parent().unwrap()).unwrap();

            let actual = fs::read_to_string(entry.path()).unwrap();

            files.push((actual, expected));
        }
    }
    files
}

fn check(actual: &str, expect: &ExpectFile) {
    expect.assert_eq(actual);
}
