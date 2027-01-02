//! Snapshot tests for the Kotlin [`Installer`] — **project scaffolding**.
//!
//! These tests verify the `build.gradle.kts` manifest that the installer
//! generates, and the item files it writes. They cover:
//!
//! - Basic manifest structure: Kotlin JVM and serialization plugins, `group`
//!   metadata.
//! - External URL dependencies: Maven-style `implementation` entries with
//!   version strings, plus the `kotlinx-serialization-json` runtime.
//! - External path dependencies: local file-system dependencies via
//!   `files("…")`.
//! - Files of plugin items written into the module's package directory.
//! - The full list of files that the installer writes for two modules.

use facet::Facet;
use indoc::indoc;

use crate as fg;
use crate::{
    Registry,
    generation::{
        CodeGeneratorConfig, ExternalPackage, GenerationError, PackageLocation,
        bincode::BincodePlugin,
        code::{Code, code},
        json::JsonPlugin,
        kotlin::{Installer, Kotlin},
        plugin::{EmitterPlugin, Item, ModuleView},
    },
    reflect,
    reflection::format::{Format, QualifiedTypeName},
};

#[test]
fn test_new_installer() {
    let _installer = Installer::new("test-package", "/tmp");
    // Basic smoke test - just ensure we can create an installer without panicking
}

#[test]
fn test_make_manifest_basic() {
    let installer = Installer::new("test-package", "/tmp");
    let manifest = installer.make_manifest("test-package");

    // Check that the manifest contains expected Kotlin/Gradle content
    assert!(manifest.contains(r#"kotlin("jvm")"#));
    assert!(manifest.contains(r#"kotlin("plugin.serialization")"#));
    assert!(manifest.contains(r#"group = "test-package""#));
}

#[test]
fn test_make_manifest_with_external_packages() {
    let external_packages = vec![ExternalPackage {
        for_namespace: "external.package".to_string(),
        module_name: Some("external.package".to_string()),
        location: PackageLocation::Url("https://example.com/external-lib".to_string()),
        version: Some("2.0.0".to_string()),
    }];

    let installer = Installer::new("test-package", "/tmp")
        .plugin(JsonPlugin)
        .external_packages(&external_packages);
    let manifest = installer.make_manifest("test-package");

    // Check that external dependencies are included
    assert!(manifest.contains("external-lib:2.0.0"));
    assert!(manifest.contains("kotlinx-serialization-json"));
}

/// The `implementation` line that the manifest writes for a `Url` package at
/// `url`.
fn url_dependency(url: &str) -> String {
    let installer = Installer::new("test-package", "/tmp").external_packages(&[ExternalPackage {
        for_namespace: "geometry".to_string(),
        module_name: None,
        location: PackageLocation::Url(url.to_string()),
        version: Some("2.0.0".to_string()),
    }]);
    let manifest = installer.make_manifest("test-package");
    manifest
        .lines()
        .find(|line| line.contains("implementation(") && line.contains("2.0.0"))
        .unwrap_or_else(|| panic!("no dependency on {url} in {manifest}"))
        .trim()
        .to_string()
}

#[test]
fn artifact_name_of_a_plain_url() {
    assert_eq!(
        url_dependency("https://example.com/shapes"),
        r#"implementation("shapes:2.0.0")"#
    );
}

/// The artifact name of a `Url` package ignores trailing slashes, a `.git`
/// suffix, a `?` query and a `#` fragment (#292).
#[test]
fn artifact_name_ignores_trailing_slashes() {
    assert_eq!(
        url_dependency("https://example.com/shapes/"),
        r#"implementation("shapes:2.0.0")"#
    );
    assert_eq!(
        url_dependency("https://example.com/shapes//"),
        r#"implementation("shapes:2.0.0")"#
    );
}

#[test]
fn artifact_name_ignores_a_git_suffix() {
    assert_eq!(
        url_dependency("https://github.com/example/shapes.git"),
        r#"implementation("shapes:2.0.0")"#
    );
}

#[test]
fn artifact_name_ignores_a_query() {
    assert_eq!(
        url_dependency("https://example.com/shapes?v=1"),
        r#"implementation("shapes:2.0.0")"#
    );
}

#[test]
fn artifact_name_ignores_a_fragment() {
    assert_eq!(
        url_dependency("https://github.com/example/shapes#main"),
        r#"implementation("shapes:2.0.0")"#
    );
    assert_eq!(
        url_dependency("https://example.com/shapes#a?b"),
        r#"implementation("shapes:2.0.0")"#
    );
}

#[test]
fn artifact_name_ignores_all_suffixes_together() {
    assert_eq!(
        url_dependency("https://github.com/example/shapes.git/?ref=v1#readme"),
        r#"implementation("shapes:2.0.0")"#
    );
}

/// If the URL gives no artifact name, the artifact name is the namespace.
#[test]
fn artifact_name_of_a_url_without_a_name_is_the_namespace() {
    assert_eq!(url_dependency("/"), r#"implementation("geometry:2.0.0")"#);
}

#[test]
fn test_make_manifest_with_path_dependency() {
    let external_packages = vec![ExternalPackage {
        for_namespace: "local.package".to_string(),
        module_name: Some("local.package".to_string()),
        location: PackageLocation::Path("../local-lib".to_string()),
        version: None,
    }];

    let installer = Installer::new("test-package", "/tmp").external_packages(&external_packages);
    let manifest = installer.make_manifest("test-package");

    // Check that path dependencies are handled correctly
    assert!(manifest.contains(r#"files("../local-lib")"#));
}

/// The trimmed lines of `manifest`.
fn trimmed_lines(manifest: &str) -> Vec<&str> {
    manifest.lines().map(str::trim).collect()
}

/// The manifest escapes `"`, `\`, `$` and control characters in the group
/// and in the version, in each Kotlin string literal that holds them (#333).
#[test]
fn group_and_version_are_escaped() {
    let installer = Installer::new("com.example", "/tmp").version("1.0\"${x}\\y\u{1}");
    let manifest = installer.make_manifest("com.\"$g\\h");
    let lines = trimmed_lines(&manifest);

    for expected in [
        r#"group = "com.\"\$g\\h""#,
        r#"version = "1.0\"\${x}\\y\u0001""#,
        r#"attributes["Implementation-Title"] = "com.\"\$g\\h""#,
        r#"attributes["Implementation-Version"] = "1.0\"\${x}\\y\u0001""#,
    ] {
        assert!(lines.contains(&expected), "no `{expected}` in {manifest}");
    }
    for raw in ["group = \"com.\"$g\\h\"", "version = \"1.0\"${x}\\y\u{1}\""] {
        assert!(!lines.contains(&raw), "unescaped `{raw}` in {manifest}");
    }
}

/// The manifest escapes `"`, `\` and `$` in the path of a `Path` package,
/// and in the artifact name and the version of a `Url` package (#333).
#[test]
fn external_package_values_are_escaped() {
    let installer = Installer::new("com.example", "/tmp").external_packages(&[
        ExternalPackage {
            for_namespace: "local".to_string(),
            module_name: None,
            location: PackageLocation::Path(r#"C:\libs\"$p"#.to_string()),
            version: None,
        },
        ExternalPackage {
            for_namespace: "remote".to_string(),
            module_name: None,
            location: PackageLocation::Url(r#"https://example.com/sha"pe$s"#.to_string()),
            version: Some(r#"2.0"$v\w"#.to_string()),
        },
    ]);
    let manifest = installer.make_manifest("com.example");
    let lines = trimmed_lines(&manifest);

    for expected in [
        r#"implementation(files("C:\\libs\\\"\$p"))"#,
        r#"implementation("sha\"pe\$s:2.0\"\$v\\w")"#,
    ] {
        assert!(lines.contains(&expected), "no `{expected}` in {manifest}");
    }
    for raw in [
        r#"implementation(files("C:\libs\"$p"))"#,
        r#"implementation("sha"pe$s:2.0"$v\w")"#,
    ] {
        assert!(!lines.contains(&raw), "unescaped `{raw}` in {manifest}");
    }
}

/// A plugin standing in for one that bridges to an FFI package: it contributes
/// an item in its own file that needs an import of its own.
#[derive(Debug)]
struct FfiPlugin;

impl EmitterPlugin<Kotlin> for FfiPlugin {
    fn module_items(&self, _module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        let bridge = code! { class FfiBridge(private val ffi: CoreFfi = CoreFfi()) };
        Ok(vec![
            Item::class("FfiBridge", bridge).in_own_file(["import com.example.shared.CoreFfi"]),
        ])
    }
}

#[test]
fn item_file_is_written_in_the_package_directory() {
    #[derive(Facet)]
    struct MyStruct {
        id: u32,
    }

    let registry = reflect!(MyStruct).unwrap();

    let install_dir = tempfile::tempdir().unwrap();

    Installer::new("com.example", install_dir.path())
        .plugin(BincodePlugin)
        .plugin(FfiPlugin)
        .generate(&registry)
        .unwrap();

    let file =
        std::fs::read_to_string(install_dir.path().join("com/example/FfiBridge.kt")).unwrap();

    // The module's package and imports, merged with those of the item, and none
    // of the other items.
    insta::assert_snapshot!(file, @r"
    package com.example

    import com.example.shared.CoreFfi
    import com.novi.bincode.BincodeDeserializer
    import com.novi.bincode.BincodeSerializer
    import com.novi.serde.DeserializationError
    import com.novi.serde.Deserializer
    import com.novi.serde.Serializer

    class FfiBridge(private val ffi: CoreFfi = CoreFfi())
    ");
}

/// A plugin with one item `Handler` in its own file, with the imports `imports`.
#[derive(Debug)]
struct ImportingPlugin {
    imports: &'static [&'static str],
    code: &'static str,
}

impl EmitterPlugin<Kotlin> for ImportingPlugin {
    fn module_items(&self, _module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        let handler = Item::class("Handler", Code::raw(self.code));
        Ok(vec![handler.in_own_file(self.imports.iter().copied())])
    }
}

/// Install `registry` with `BincodePlugin` and `plugin`, and return the
/// file `Handler.kt` of the item.
fn handler_file(registry: &Registry, plugin: ImportingPlugin) -> String {
    let install_dir = tempfile::tempdir().unwrap();
    Installer::new("com.example", install_dir.path())
        .plugin(BincodePlugin)
        .plugin(plugin)
        .generate(registry)
        .unwrap();
    std::fs::read_to_string(install_dir.path().join("com/example/Handler.kt")).unwrap()
}

/// The imports of an item's file go into the header of the module,
/// so an import that the module also has occurs once (#135).
#[test]
fn item_file_imports_that_the_module_has_are_not_repeated() {
    #[derive(Facet)]
    struct Payload {
        #[facet(fg::bytes)]
        data: Vec<u8>,
    }

    let registry = reflect!(Payload).unwrap();
    let file = handler_file(
        &registry,
        ImportingPlugin {
            imports: &[
                "import com.novi.serde.Bytes",
                "import kotlinx.coroutines.CoroutineScope",
            ],
            code: indoc! {r"
            // Runs on the scope it is given.
            class Handler(val scope: CoroutineScope, val data: Bytes)"},
        },
    );

    insta::assert_snapshot!(file, @r"
    package com.example

    import com.novi.bincode.BincodeDeserializer
    import com.novi.bincode.BincodeSerializer
    import com.novi.serde.Bytes
    import com.novi.serde.DeserializationError
    import com.novi.serde.Deserializer
    import com.novi.serde.Serializer
    import kotlinx.coroutines.CoroutineScope

    // Runs on the scope it is given.
    class Handler(val scope: CoroutineScope, val data: Bytes)
    ");
}

/// The import of an item's file of a class wins over the module's import of a
/// different class with the same name, because Kotlin rejects two imports
/// of one name (#135).
#[test]
fn item_file_import_replaces_a_module_import_of_the_same_name() {
    #[derive(Facet)]
    struct Payload {
        id: u32,
    }

    let registry = reflect!(Payload).unwrap();
    let file = handler_file(
        &registry,
        ImportingPlugin {
            imports: &[
                "import com.example.json.Serializer",
                "import kotlinx.serialization.builtins.*",
            ],
            code: indoc! {r"
            class Handler(val serializer: Serializer)"},
        },
    );

    insta::assert_snapshot!(file, @r"
    package com.example

    import com.example.json.Serializer
    import com.novi.bincode.BincodeDeserializer
    import com.novi.bincode.BincodeSerializer
    import com.novi.serde.DeserializationError
    import com.novi.serde.Deserializer
    import kotlinx.serialization.builtins.*

    class Handler(val serializer: Serializer)
    ");
}

/// The import of an item's file with a trailing `;` or a `//` comment is the
/// same import as the module's, so it occurs once, and a class import with
/// a `;` still replaces a module import of the same name (#135).
#[test]
fn item_file_imports_with_semicolons_and_comments_are_not_repeated() {
    #[derive(Facet)]
    struct Payload {
        #[facet(fg::bytes)]
        data: Vec<u8>,
    }

    let registry = reflect!(Payload).unwrap();
    let file = handler_file(
        &registry,
        ImportingPlugin {
            imports: &[
                "import com.novi.serde.Bytes;",
                "import com.example.json.Serializer // not the serde one",
                "import kotlinx.coroutines.CoroutineScope ; // a comment; with a semicolon",
            ],
            code: indoc! {r"
            class Handler(val scope: CoroutineScope, val data: Bytes, val s: Serializer)"},
        },
    );

    insta::assert_snapshot!(file, @"
    package com.example

    import com.example.json.Serializer
    import com.novi.bincode.BincodeDeserializer
    import com.novi.bincode.BincodeSerializer
    import com.novi.serde.Bytes
    import com.novi.serde.DeserializationError
    import com.novi.serde.Deserializer
    import kotlinx.coroutines.CoroutineScope

    class Handler(val scope: CoroutineScope, val data: Bytes, val s: Serializer)
    ");
}

/// An item's file can import an upper-case function under an alias, so
/// that it keeps a module import of a class with the same name.
#[test]
fn item_file_import_with_an_alias_keeps_a_module_import() {
    #[derive(Facet)]
    struct Payload {
        id: u32,
    }

    let registry = reflect!(Payload).unwrap();
    let file = handler_file(
        &registry,
        ImportingPlugin {
            imports: &["import com.example.ui.Serializer as SerializerView"],
            code: indoc! {r"
            fun Handler(serializer: Serializer) = SerializerView(serializer)"},
        },
    );

    insta::assert_snapshot!(file, @"
    package com.example

    import com.example.ui.Serializer as SerializerView
    import com.novi.bincode.BincodeDeserializer
    import com.novi.bincode.BincodeSerializer
    import com.novi.serde.DeserializationError
    import com.novi.serde.Deserializer
    import com.novi.serde.Serializer

    fun Handler(serializer: Serializer) = SerializerView(serializer)
    ");
}

/// The root package `com.kv` ends in the name of namespace `kv`, which is
/// still its own package, `com.kv.kv`: the root module refers to it there, and
/// the `kv` module refers to its own types and to ROOT ones as before (#164).
#[test]
fn root_module_refers_to_a_namespace_named_like_the_package_leaf() {
    use crate as fg;

    #[derive(Facet)]
    #[facet(fg::namespace = "kv")]
    struct Entry {
        id: u32,
        tag: Tag,
        shared: Shared,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "kv")]
    struct Tag {
        name: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace)]
    struct Shared {
        id: u32,
    }

    #[derive(Facet)]
    struct App {
        entry: Entry,
    }

    let registry = reflect!(App).unwrap();
    let install_dir = tempfile::tempdir().unwrap();

    Installer::new("com.kv", install_dir.path())
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();

    let root = std::fs::read_to_string(install_dir.path().join("com/kv/Kv.kt")).unwrap();
    assert!(root.starts_with("package com.kv\n"), "{root}");
    assert!(root.contains("val entry: com.kv.kv.Entry,"), "{root}");
    assert!(
        root.contains("val entry = com.kv.kv.Entry.deserialize(deserializer)"),
        "{root}"
    );
    assert!(!root.contains("com.kv.Entry"), "{root}");

    let kv = std::fs::read_to_string(install_dir.path().join("com/kv/kv/Kv.kt")).unwrap();
    assert!(kv.starts_with("package com.kv.kv\n"), "{kv}");
    assert!(kv.contains("val tag: com.kv.kv.Tag,"), "{kv}");
    assert!(kv.contains("val shared: com.kv.Shared,"), "{kv}");
    assert!(!kv.contains("com.kv.kv.kv"), "{kv}");
}

/// The root module is named after the package, whose last segment `shared`
/// is spelled like an external namespace: it is still written, and the
/// external namespace's module is not (#186).
#[test]
fn root_module_is_written_when_the_package_ends_in_an_external_namespace() {
    use crate as fg;

    #[derive(Facet)]
    #[facet(fg::namespace = "shared")]
    struct Ext {
        x: u32,
    }

    #[derive(Facet)]
    struct App {
        e: Ext,
    }

    let registry = reflect!(App).unwrap();
    let install_dir = tempfile::tempdir().unwrap();
    Installer::new("com.acme.shared", install_dir.path())
        .plugin(BincodePlugin)
        .external_packages(&[ExternalPackage {
            for_namespace: "shared".to_string(),
            module_name: None,
            location: PackageLocation::Path("../shared".to_string()),
            version: None,
        }])
        .generate(&registry)
        .unwrap();

    let root =
        std::fs::read_to_string(install_dir.path().join("com/acme/shared/Shared.kt")).unwrap();
    assert!(root.contains("data class App("), "{root}");
    assert!(
        !install_dir
            .path()
            .join("com/acme/shared/shared/Shared.kt")
            .exists()
    );

    let manifest = std::fs::read_to_string(install_dir.path().join("build.gradle.kts")).unwrap();
    assert!(manifest.contains(r#"files("../shared")"#), "{manifest}");
}

/// A tuple of more than twelve elements has no `TupleN` in the serde runtime,
/// so generation fails before writing anything (#129). `facet` reflects no
/// tuple that long, so the registry is built by hand; a tuple struct of any
/// length is fine, as the generated code declares its own class.
#[test]
fn rejects_a_tuple_of_more_than_twelve_elements() {
    use std::sync::Arc;

    use crate::{
        Registry,
        generation::{GenerationError, kotlin::KotlinCodeGenerator},
        reflection::format::{ContainerFormat, Doc, Format, Named, QualifiedTypeName},
    };

    fn registry(len: usize) -> Registry {
        let tuple = Format::Tuple(vec![Format::U8; len]);
        Registry::from([
            (
                QualifiedTypeName::root("Wide".to_string()),
                ContainerFormat::Struct(
                    vec![Named {
                        name: "list".to_string(),
                        doc: Doc::new(),
                        value: Format::Seq(Box::new(tuple)),
                    }],
                    Doc::new(),
                ),
            ),
            (
                QualifiedTypeName::root("Long".to_string()),
                ContainerFormat::TupleStruct(vec![Format::U8; 13], Doc::new()),
            ),
        ])
    }

    let message = "Kotlin: type `Wide` in the root namespace holds a tuple of 13 elements, \
                   but the serde runtime's tuple types stop at `Tuple12`; group some of its \
                   elements into a struct or a nested tuple";

    for plugin in [
        Arc::new(BincodePlugin) as Arc<dyn EmitterPlugin<Kotlin>>,
        Arc::new(JsonPlugin),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut installer = Installer::new("com.example", dir.path());
        installer.plugins.push(plugin.clone());
        let GenerationError::Invalid(error) = installer.generate(&registry(13)).unwrap_err() else {
            panic!("expected an invalid-input error");
        };
        assert_eq!(error, message);
        assert!(
            std::fs::read_dir(dir.path()).unwrap().next().is_none(),
            "nothing is written"
        );

        // The generator on its own rejects it too, having written nothing.
        let config = CodeGeneratorConfig::new("com.example".to_string());
        let generator = KotlinCodeGenerator::new(&config).with_plugins(vec![plugin.clone()]);
        let mut out = Vec::new();
        let error = generator.output(&mut out, &registry(13)).unwrap_err();
        assert_eq!(error.to_string(), message);
        assert!(out.is_empty(), "nothing is written");

        // Twelve is the most there is a `TupleN` for.
        let dir = tempfile::tempdir().unwrap();
        let mut installer = Installer::new("com.example", dir.path());
        installer.plugins.push(plugin);
        installer.generate(&registry(12)).unwrap();
    }
}

/// Two variants of an enum, or two fields of a struct, whose names differ
/// only in what the Kotlin identifier rewrites would be declared twice, so
/// they are rejected before anything is written (#233).
#[test]
fn rejects_two_names_with_the_same_identifier() {
    use crate::generation::{GenerationError, kotlin::KotlinCodeGenerator};

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Status {
        #[facet(rename = "on-hold")]
        OnHold,
        #[facet(rename = "on_hold")]
        OnHoldToo,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Event {
        #[facet(rename = "in review")]
        InReview(u8),
        #[facet(rename = "in-review")]
        InReviewToo(u8),
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Change {
        Edit {
            #[facet(rename = "old-name")]
            old: String,
            old_name: String,
        },
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    struct Person {
        #[facet(rename = "first-name")]
        first: String,
        first_name: String,
    }

    for (registry, message) in [
        (
            reflect!(Status).unwrap(),
            "Kotlin: variants `on-hold` and `on_hold` of `Status` would both become `ON_HOLD`; \
             rename one of them with #[facet(rename = \"...\")]",
        ),
        (
            reflect!(Event).unwrap(),
            "Kotlin: variants `in review` and `in-review` of `Event` would both become \
             `in_review`; rename one of them with #[facet(rename = \"...\")]",
        ),
        (
            reflect!(Change).unwrap(),
            "Kotlin: fields `old-name` and `old_name` of `Change::Edit` would both become \
             `oldName`; rename one of them with #[facet(rename = \"...\")]",
        ),
        (
            reflect!(Person).unwrap(),
            "Kotlin: fields `first-name` and `first_name` of `Person` would both become \
             `firstName`; rename one of them with #[facet(rename = \"...\")]",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let installer = Installer::new("com.example", dir.path()).plugin(BincodePlugin);
        let GenerationError::Invalid(error) = installer.generate(&registry).unwrap_err() else {
            panic!("expected an invalid-input error");
        };
        assert_eq!(error, message);
        assert!(
            std::fs::read_dir(dir.path()).unwrap().next().is_none(),
            "nothing is written"
        );

        let config = CodeGeneratorConfig::new("com.example".to_string());
        let mut out = Vec::new();
        let error = KotlinCodeGenerator::new(&config)
            .output(&mut out, &registry)
            .unwrap_err();
        assert_eq!(error.to_string(), message);
        assert!(out.is_empty(), "nothing is written");
    }
}

/// A plugin whose output, in the module `module`, names `types`.
#[derive(Debug)]
struct ReferencesPlugin {
    module: &'static str,
    types: Vec<QualifiedTypeName>,
}

impl EmitterPlugin<Kotlin> for ReferencesPlugin {
    fn references(&self, config: &CodeGeneratorConfig) -> Vec<Format> {
        if config.module_name() == self.module {
            self.types.iter().cloned().map(Format::TypeName).collect()
        } else {
            vec![]
        }
    }
}

/// A plugin naming a type the registry does not have is a bug in the plugin,
/// though Kotlin writes the reference fully qualified and needs nothing from it.
#[test]
fn a_plugin_s_reference_to_an_unregistered_type_is_rejected() {
    #[derive(Facet)]
    struct App {
        id: u32,
    }

    let registry = reflect!(App).unwrap();
    let error = Installer::new("com.example", tempfile::tempdir().unwrap().path())
        .plugin(ReferencesPlugin {
            module: "com.example",
            types: vec![QualifiedTypeName::namespaced(
                "kit".to_string(),
                "Presence".to_string(),
            )],
        })
        .generate(&registry)
        .unwrap_err();

    let crate::generation::GenerationError::Invalid(error) = error else {
        panic!("expected an invalid-input error, got {error:?}");
    };
    assert!(
        error.ends_with(
            "declares that module `com.example` references `kit::Presence`, which is not a \
             type in the registry"
        ),
        "{error}"
    );
}

/// The relative paths of the files under `dir`, sorted.
fn written_files(dir: &std::path::Path) -> Vec<String> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, files: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, files);
            } else {
                let relative = path.strip_prefix(root).unwrap();
                files.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files);
    files.sort();
    files
}

/// By default the installer writes `build.gradle.kts`. With
/// `package_manifest(false)` it writes the same runtime and sources, and no
/// manifest.
#[test]
fn package_manifest_can_be_left_out() {
    #[derive(Facet)]
    struct MyStruct {
        id: u32,
    }

    let registry = reflect!(MyStruct).unwrap();

    let with_manifest = tempfile::tempdir().unwrap();
    Installer::new("com.example", with_manifest.path())
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();

    let without_manifest = tempfile::tempdir().unwrap();
    Installer::new("com.example", without_manifest.path())
        .plugin(BincodePlugin)
        .package_manifest(false)
        .generate(&registry)
        .unwrap();

    let with_manifest = written_files(with_manifest.path());
    let without_manifest = written_files(without_manifest.path());

    assert!(with_manifest.iter().any(|file| file == "build.gradle.kts"));
    assert!(without_manifest.iter().any(|file| {
        std::path::Path::new(file)
            .extension()
            .is_some_and(|extension| extension == "kt")
    }));
    assert!(!without_manifest.iter().any(|file| {
        std::path::Path::new(file)
            .extension()
            .is_some_and(|extension| extension == "kts")
    }));

    let expected: Vec<String> = with_manifest
        .into_iter()
        .filter(|file| file != "build.gradle.kts")
        .collect();
    assert_eq!(without_manifest, expected);
}

/// `version` sets the package version in the `build.gradle.kts` that
/// `generate` writes, in the project `version` and in the
/// `Implementation-Version` attribute. Without it, the version is `1.0.0`.
#[test]
fn version_sets_the_package_version() {
    #[derive(Facet)]
    struct MyStruct {
        id: u32,
    }

    let registry = reflect!(MyStruct).unwrap();

    let read_manifest =
        |dir: &std::path::Path| std::fs::read_to_string(dir.join("build.gradle.kts")).unwrap();

    let default_dir = tempfile::tempdir().unwrap();
    Installer::new("com.example", default_dir.path())
        .generate(&registry)
        .unwrap();
    let manifest = read_manifest(default_dir.path());
    assert!(manifest.contains(r#"version = "1.0.0""#));
    assert!(manifest.contains(r#"attributes["Implementation-Version"] = "1.0.0""#));

    let custom_dir = tempfile::tempdir().unwrap();
    Installer::new("com.example", custom_dir.path())
        .version("2.1.0-beta.1")
        .generate(&registry)
        .unwrap();
    let manifest = read_manifest(custom_dir.path());
    assert!(manifest.contains(r#"version = "2.1.0-beta.1""#));
    assert!(manifest.contains(r#"attributes["Implementation-Version"] = "2.1.0-beta.1""#));
    assert!(!manifest.contains("1.0.0"));
}

/// An empty or whitespace-only `version` is rejected before anything is
/// written, also when `build.gradle.kts` is not written.
#[test]
fn empty_version_is_rejected_before_writing() {
    use crate::generation::GenerationError;

    #[derive(Facet)]
    struct MyStruct {
        id: u32,
    }

    let registry = reflect!(MyStruct).unwrap();

    for (version, package_manifest) in [("", true), ("  \t", true), ("", false)] {
        let dir = tempfile::tempdir().unwrap();
        let GenerationError::Invalid(error) = Installer::new("com.example", dir.path())
            .plugin(BincodePlugin)
            .package_manifest(package_manifest)
            .version(version)
            .generate(&registry)
            .unwrap_err()
        else {
            panic!("expected an invalid-input error");
        };

        assert_eq!(
            error,
            "Kotlin: the version of the package is empty or has only whitespace. Give \
             `version` a version, for example \"1.0.0\""
        );
        assert!(
            std::fs::read_dir(dir.path()).unwrap().next().is_none(),
            "nothing is written"
        );
    }
}

/// A type named like an import of the generated code is rejected before
/// anything is written, not even the runtime, in the root module or in a
/// namespace (#250). A module that an external package supplies is not
/// generated, so its names are not checked.
#[test]
fn reserved_name_is_rejected_before_writing() {
    use crate as fg;
    use crate::generation::GenerationError;

    #[derive(Facet)]
    #[facet(rename = "Serializer")]
    #[allow(dead_code)]
    struct Root {
        name: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "kit", rename = "Serializer")]
    #[allow(dead_code)]
    struct Kit {
        name: String,
    }

    for registry in [reflect!(Root).unwrap(), reflect!(Kit).unwrap()] {
        let dir = tempfile::tempdir().unwrap();
        let GenerationError::Invalid(error) = Installer::new("com.example", dir.path())
            .plugin(BincodePlugin)
            .generate(&registry)
            .unwrap_err()
        else {
            panic!("expected an invalid-input error");
        };

        assert_eq!(
            error,
            "Kotlin: type `Serializer` collides with the `Serializer` import used by the \
             generated code; rename it with #[facet(rename = \"...\")]"
        );
        assert!(
            std::fs::read_dir(dir.path()).unwrap().next().is_none(),
            "nothing is written"
        );
    }

    let dir = tempfile::tempdir().unwrap();
    Installer::new("com.example", dir.path())
        .external_packages(&[ExternalPackage {
            for_namespace: "kit".to_string(),
            location: PackageLocation::Path("../kit".to_string()),
            module_name: None,
            version: None,
        }])
        .plugin(BincodePlugin)
        .generate(&reflect!(Kit).unwrap())
        .unwrap();
}

/// A plugin that references a type that is not in the registry makes
/// `generate` fail. The installer writes no file, not even the runtime or an
/// empty source file (#320).
#[test]
fn a_plugin_s_reference_to_an_unregistered_type_writes_nothing() {
    use crate::generation::GenerationError;

    #[derive(Facet)]
    struct App {
        id: u32,
    }

    let registry = reflect!(App).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let GenerationError::Invalid(error) = Installer::new("com.example", dir.path())
        .plugin(BincodePlugin)
        .plugin(ReferencesPlugin {
            module: "com.example",
            types: vec![QualifiedTypeName::namespaced(
                "kit".to_string(),
                "Presence".to_string(),
            )],
        })
        .generate(&registry)
        .unwrap_err()
    else {
        panic!("expected an invalid-input error");
    };

    assert!(
        error.ends_with("references `kit::Presence`, which is not a type in the registry"),
        "{error}"
    );
    assert_eq!(written_files(dir.path()), Vec::<String>::new());
}

/// The installer does not generate a namespace that an external package
/// provides, so it does not check that namespace. A tuple of 13 elements there
/// does not stop `generate`. The same tuple in a generated namespace fails
/// (#321).
#[test]
fn a_long_tuple_in_an_external_namespace_is_not_checked() {
    use crate::{
        generation::GenerationError,
        reflection::format::{ContainerFormat, Doc, Format, Named},
    };

    let wide = QualifiedTypeName::namespaced("shared".to_string(), "Wide".to_string());
    let registry = Registry::from([
        (
            wide.clone(),
            ContainerFormat::Struct(
                vec![Named {
                    name: "list".to_string(),
                    doc: Doc::new(),
                    value: Format::Seq(Box::new(Format::Tuple(vec![Format::U8; 13]))),
                }],
                Doc::new(),
            ),
        ),
        (
            QualifiedTypeName::root("App".to_string()),
            ContainerFormat::Struct(
                vec![Named {
                    name: "wide".to_string(),
                    doc: Doc::new(),
                    value: Format::TypeName(wide),
                }],
                Doc::new(),
            ),
        ),
    ]);

    let dir = tempfile::tempdir().unwrap();
    Installer::new("com.example", dir.path())
        .plugin(BincodePlugin)
        .external_packages(&[ExternalPackage {
            for_namespace: "shared".to_string(),
            module_name: None,
            location: PackageLocation::Path("../shared".to_string()),
            version: None,
        }])
        .generate(&registry)
        .unwrap();
    assert!(dir.path().join("com/example/Example.kt").exists());
    assert!(!dir.path().join("com/example/shared").exists());

    let dir = tempfile::tempdir().unwrap();
    let GenerationError::Invalid(error) = Installer::new("com.example", dir.path())
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap_err()
    else {
        panic!("expected an invalid-input error");
    };
    assert!(
        error.starts_with(
            "Kotlin: type `Wide` in namespace \"shared\" holds a tuple of 13 elements"
        ),
        "{error}"
    );
    assert_eq!(written_files(dir.path()), Vec::<String>::new());
}

/// The installer writes each runtime file, the source of both modules, the
/// item file of both modules and `build.gradle.kts`. A file that the
/// installer stops writing fails this test.
#[test]
fn installer_writes_every_file() {
    #[derive(Facet)]
    #[facet(fg::namespace = "child")]
    struct Child {
        id: u32,
    }

    #[derive(Facet)]
    struct Root {
        child: Child,
    }

    let registry = reflect!(Root).unwrap();
    let dir = tempfile::tempdir().unwrap();
    Installer::new("com.example", dir.path())
        .plugin(BincodePlugin)
        .plugin(FfiPlugin)
        .generate(&registry)
        .unwrap();

    assert_eq!(
        written_files(dir.path()),
        [
            "build.gradle.kts",
            "com/example/Example.kt",
            "com/example/FfiBridge.kt",
            "com/example/child/Child.kt",
            "com/example/child/FfiBridge.kt",
            "com/novi/bincode/BincodeDeserializer.kt",
            "com/novi/bincode/BincodeSerializer.kt",
            "com/novi/serde/BinaryDeserializer.kt",
            "com/novi/serde/BinarySerializer.kt",
            "com/novi/serde/Bytes.kt",
            "com/novi/serde/DeserializationError.kt",
            "com/novi/serde/Deserializer.kt",
            "com/novi/serde/Int128.kt",
            "com/novi/serde/SerdeByteArrayOutput.kt",
            "com/novi/serde/SerializationError.kt",
            "com/novi/serde/Serializer.kt",
            "com/novi/serde/Slice.kt",
            "com/novi/serde/Tuple10.kt",
            "com/novi/serde/Tuple11.kt",
            "com/novi/serde/Tuple12.kt",
            "com/novi/serde/Tuple4.kt",
            "com/novi/serde/Tuple5.kt",
            "com/novi/serde/Tuple6.kt",
            "com/novi/serde/Tuple7.kt",
            "com/novi/serde/Tuple8.kt",
            "com/novi/serde/Tuple9.kt",
            "com/novi/serde/UInt128.kt",
        ]
    );
}

/// A plugin that declares, in each module, that its code uses `formats`.
#[derive(Debug)]
struct FormatsPlugin {
    formats: Vec<Format>,
}

impl EmitterPlugin<Kotlin> for FormatsPlugin {
    fn references(&self, _config: &CodeGeneratorConfig) -> Vec<Format> {
        self.formats.clone()
    }
}

/// A format that a plugin declares gives the module the same imports and the
/// same functions of the Bincode plugin as a field of that format (#425).
#[test]
fn a_plugin_s_referenced_format_is_declared_as_a_field_of_that_format_is() {
    mod declared {
        use facet::Facet;

        #[derive(Facet)]
        pub struct App {
            pub flag: bool,
        }
    }

    mod field {
        use facet::Facet;

        #[derive(Facet)]
        pub struct App {
            pub flag: bool,
            pub value: Option<char>,
        }
    }

    let generate = |registry: &crate::Registry, formats: Vec<Format>| {
        let install_dir = tempfile::tempdir().unwrap();
        Installer::new("com.example", install_dir.path())
            .plugin(BincodePlugin)
            .plugin(FormatsPlugin { formats })
            .generate(registry)
            .unwrap();
        let root =
            std::fs::read_to_string(install_dir.path().join("com/example/Example.kt")).unwrap();
        let (header, rest) = root.split_once("App").unwrap();
        let (_, items) = rest.split_once("\n}\n").unwrap();
        format!("{header}{items}")
    };

    let declared = generate(
        &reflect!(declared::App).unwrap(),
        vec![Format::Option(Box::new(Format::Char))],
    );
    let field = generate(&reflect!(field::App).unwrap(), vec![]);
    assert_eq!(declared, field);
    assert!(
        declared.contains("fun <T> T?.serializeOptionOf("),
        "{declared}"
    );
}

/// A format that a plugin declares takes part in the check for a type named
/// like an import that the format adds, as a field of that format does
/// (#427).
#[test]
fn a_plugin_s_referenced_format_rejects_a_type_named_like_its_import() {
    mod declared {
        use facet::Facet;

        #[derive(Facet)]
        pub struct BigInteger {
            pub flag: bool,
        }
    }

    mod field {
        use facet::Facet;

        #[derive(Facet)]
        pub struct BigInteger {
            pub flag: bool,
            pub value: u128,
        }
    }

    let rejection = |registry: &Registry, formats: Vec<Format>| {
        let install_dir = tempfile::tempdir().unwrap();
        let error = Installer::new("com.example", install_dir.path())
            .plugin(BincodePlugin)
            .plugin(FormatsPlugin { formats })
            .generate(registry)
            .unwrap_err();
        let crate::generation::GenerationError::Invalid(error) = error else {
            panic!("expected an invalid-input error, got {error:?}");
        };
        error
    };

    let declared = rejection(&reflect!(declared::BigInteger).unwrap(), vec![Format::U128]);
    let field = rejection(&reflect!(field::BigInteger).unwrap(), vec![]);
    assert_eq!(declared, field);
    assert_eq!(
        declared,
        "Kotlin: type `BigInteger` collides with the `java.math.BigInteger` import used by the \
         generated code; rename it with #[facet(rename = \"...\")]"
    );
}

/// A tuple that a plugin declares is checked against the runtime's tuple
/// types, as a field of that tuple is. No type holds the tuple, so the error
/// names the plugin and the module (#428).
#[test]
fn a_plugin_s_referenced_tuple_of_more_than_twelve_elements_is_rejected() {
    #[derive(Facet)]
    struct App {
        flag: bool,
    }

    let generate = |len: usize| {
        let plugin = FormatsPlugin {
            formats: vec![Format::Tuple(vec![Format::U8; len])],
        };
        let name = EmitterPlugin::name(&plugin).to_string();
        let result = Installer::new("com.example", tempfile::tempdir().unwrap().path())
            .plugin(BincodePlugin)
            .plugin(plugin)
            .generate(&reflect!(App).unwrap());
        (name, result)
    };

    let (plugin, result) = generate(13);
    let crate::generation::GenerationError::Invalid(error) = result.unwrap_err() else {
        panic!("expected an invalid-input error");
    };
    assert!(error.starts_with("Kotlin: "), "{error}");
    assert!(error.contains(&plugin), "{error}");
    assert!(error.contains("module `com.example`"), "{error}");
    assert!(error.contains("a tuple of 13 elements"), "{error}");

    // Twelve is the most there is a `TupleN` for.
    generate(12).1.unwrap();
}
