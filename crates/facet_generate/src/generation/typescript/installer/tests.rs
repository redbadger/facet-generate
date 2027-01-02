//! Snapshot tests for the TypeScript [`Installer`] — **project scaffolding**.
//!
//! These tests verify the `package.json` manifest that the installer
//! generates, and the file layout produced by `install_module`. They cover:
//!
//! - Basic manifest structure: package name, version, devDependencies.
//! - External URL dependencies: registry package references with version
//!   strings (including scoped `@org/package` names).
//! - External path dependencies: local file-system dependencies via
//!   `file:` paths.
//! - Serde/bincode runtime installation.
//! - Multi-module (namespace) scenarios where each namespace becomes a
//!   separate `.ts` file.
//! - Plugin-provided dependency pairs, merged with the external ones.
//! - Plugin-declared type references, imported like the registry's own.
//! - The full list of files that the installer writes for two modules.

use facet::Facet;

use crate as fg;
use crate::{
    generation::{
        CodeGeneratorConfig, ExternalPackage, GenerationError, PackageLocation,
        bincode::BincodePlugin,
        code::Code,
        json::JsonPlugin,
        module::split,
        plugin::{EmitterPlugin, Item, ModuleView},
        typescript::TypeScript,
    },
    reflect,
    reflection::format::{Format, QualifiedTypeName},
};

use super::Installer;

#[test]
fn simple_manifest() {
    let package_name = "my-package";
    let install_dir = tempfile::tempdir().unwrap();

    let installer = Installer::new(package_name, install_dir.path());

    let manifest = installer.make_manifest(package_name);

    insta::assert_json_snapshot!(manifest, @r#"
    {
      "devDependencies": {
        "typescript": "^5.8.3"
      },
      "name": "my-package",
      "version": "0.1.0"
    }
    "#);
}

#[test]
fn manifest_with_dependencies() {
    let package_name = "my-package";
    let install_dir = tempfile::tempdir().unwrap();

    let external_pkgs = vec![
        ExternalPackage {
            for_namespace: "lodash".to_string(),
            location: PackageLocation::Url("https://registry.npmjs.org/lodash".to_string()),
            module_name: None,
            version: Some("^4.17.21".to_string()),
        },
        ExternalPackage {
            for_namespace: "axios".to_string(),
            location: PackageLocation::Url("https://registry.npmjs.org/axios".to_string()),
            module_name: None,
            version: Some("^1.6.0".to_string()),
        },
    ];

    let installer =
        Installer::new(package_name, install_dir.path()).external_packages(&external_pkgs);

    let manifest = installer.make_manifest(package_name);

    insta::assert_json_snapshot!(manifest, @r#"
    {
      "dependencies": {
        "axios": "^1.6.0",
        "lodash": "^4.17.21"
      },
      "devDependencies": {
        "typescript": "^5.8.3"
      },
      "name": "my-package",
      "version": "0.1.0"
    }
    "#);
}

#[test]
fn manifest_with_local_dependencies() {
    let package_name = "my-package";
    let install_dir = tempfile::tempdir().unwrap();

    let external_pkgs = vec![ExternalPackage {
        for_namespace: "shared-types".to_string(),
        location: PackageLocation::Path("../shared-types".to_string()),
        module_name: None,
        version: None,
    }];

    let installer =
        Installer::new(package_name, install_dir.path()).external_packages(&external_pkgs);

    let manifest = installer.make_manifest(package_name);
    insta::assert_json_snapshot!(manifest, @r#"
    {
      "dependencies": {
        "shared-types": "file:../shared-types"
      },
      "devDependencies": {
        "typescript": "^5.8.3"
      },
      "name": "my-package",
      "version": "0.1.0"
    }
    "#);
}

#[test]
fn manifest_with_mixed_dependencies() {
    let package_name = "my-package";
    let install_dir = tempfile::tempdir().unwrap();

    let external_pkgs = vec![
        ExternalPackage {
            for_namespace: "lodash".to_string(),
            location: PackageLocation::Url("https://registry.npmjs.org/lodash".to_string()),
            module_name: None,
            version: Some("^4.17.21".to_string()),
        },
        ExternalPackage {
            for_namespace: "shared-types".to_string(),
            location: PackageLocation::Path("../shared-types".to_string()),
            module_name: None,

            version: None,
        },
    ];

    let installer =
        Installer::new(package_name, install_dir.path()).external_packages(&external_pkgs);

    let manifest = installer.make_manifest(package_name);
    insta::assert_json_snapshot!(manifest, @r#"
    {
      "dependencies": {
        "lodash": "^4.17.21",
        "shared-types": "file:../shared-types"
      },
      "devDependencies": {
        "typescript": "^5.8.3"
      },
      "name": "my-package",
      "version": "0.1.0"
    }
    "#);
}

#[test]
fn manifest_with_serde_module() {
    #[derive(Facet)]
    struct MyStruct {
        id: u32,
        name: String,
    }

    let registry = reflect!(MyStruct).unwrap();

    let package_name = "my-package";
    let install_dir = tempfile::tempdir().unwrap();

    let mut installer = Installer::new(package_name, install_dir.path());

    for (module, registry) in split(package_name, &registry) {
        installer
            .install_module(module.config(), &registry)
            .unwrap();
    }

    installer.install_serde_runtime().unwrap();

    let manifest = installer.make_manifest(package_name);
    insta::assert_json_snapshot!(manifest, @r#"
    {
      "devDependencies": {
        "typescript": "^5.8.3"
      },
      "name": "my-package",
      "version": "0.1.0"
    }
    "#);
}

#[test]
fn manifest_with_namespaces() {
    #[derive(Facet)]
    #[facet(fg::namespace = "another_module")]
    struct Child {
        name: String,
    }

    #[derive(Facet)]
    struct Root {
        child: Child,
    }

    let registry = reflect!(Root).unwrap();

    let package_name = "my-package";
    let install_dir = tempfile::tempdir().unwrap();
    let mut installer = Installer::new(package_name, install_dir.path());

    for (module, registry) in split(package_name, &registry) {
        installer
            .install_module(module.config(), &registry)
            .unwrap();
    }

    let manifest = installer.make_manifest(package_name);
    insta::assert_json_snapshot!(manifest, @r#"
    {
      "devDependencies": {
        "typescript": "^5.8.3"
      },
      "name": "my-package",
      "version": "0.1.0"
    }
    "#);
}

#[test]
fn manifest_with_external_namespace_dependencies() {
    #[derive(Facet)]
    #[facet(fg::namespace = "external_package")]
    struct Child {
        name: String,
    }

    #[derive(Facet)]
    struct Root {
        child: Child,
    }

    let registry = reflect!(Root).unwrap();

    let package_name = "my-package";
    let install_dir = tempfile::tempdir().unwrap();

    let external_pkgs = vec![ExternalPackage {
        for_namespace: "external_package".to_string(),
        location: PackageLocation::Url("https://registry.npmjs.org/external-package".to_string()),
        module_name: None,
        version: Some("^1.0.0".to_string()),
    }];

    let mut installer =
        Installer::new(package_name, install_dir.path()).external_packages(&external_pkgs);

    for (module, registry) in split(package_name, &registry) {
        installer
            .install_module(module.config(), &registry)
            .unwrap();
    }

    let manifest = installer.make_manifest(package_name);
    insta::assert_json_snapshot!(manifest, @r#"
    {
      "dependencies": {
        "external-package": "^1.0.0"
      },
      "devDependencies": {
        "typescript": "^5.8.3"
      },
      "name": "my-package",
      "version": "0.1.0"
    }
    "#);
}

#[test]
fn manifest_with_scoped_package() {
    let package_name = "my-package";
    let install_dir = tempfile::tempdir().unwrap();

    let external_pkgs = vec![ExternalPackage {
        for_namespace: "types".to_string(),
        location: PackageLocation::Url("https://registry.npmjs.org/@types/node".to_string()),
        module_name: None,
        version: Some("^20.0.0".to_string()),
    }];

    let installer =
        Installer::new(package_name, install_dir.path()).external_packages(&external_pkgs);

    let manifest = installer.make_manifest(package_name);
    insta::assert_json_snapshot!(manifest, @r#"
    {
      "dependencies": {
        "@types/node": "^20.0.0"
      },
      "devDependencies": {
        "typescript": "^5.8.3"
      },
      "name": "my-package",
      "version": "0.1.0"
    }
    "#);
}

/// Each import of a `Url` package names the package that `package.json`
/// depends on, also when the namespace has a different name. This includes
/// the `serde` runtime that `BincodePlugin` and `JsonPlugin` import. The
/// import does not use the `module_name` of a `Url` package (#242).
#[test]
fn a_url_package_is_imported_by_its_dependency_name() {
    #[derive(Facet)]
    #[facet(fg::namespace = "geometry")]
    struct Point {
        x: i32,
    }

    #[derive(Facet)]
    struct Shape {
        origin: Point,
    }

    let registry = reflect!(Shape).unwrap();
    let install_dir = tempfile::tempdir().unwrap();
    Installer::new("my-package", install_dir.path())
        .external_packages(&[
            ExternalPackage {
                for_namespace: "geometry".to_string(),
                location: PackageLocation::Url(
                    "https://registry.npmjs.org/@example/geometry-types".to_string(),
                ),
                module_name: None,
                version: Some("^1.0.0".to_string()),
            },
            ExternalPackage {
                for_namespace: "serde".to_string(),
                location: PackageLocation::Url(
                    "https://registry.npmjs.org/@example/runtime".to_string(),
                ),
                module_name: Some("serde".to_string()),
                version: Some("^2.0.0".to_string()),
            },
        ])
        .plugin(BincodePlugin)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();

    let manifest = std::fs::read_to_string(install_dir.path().join("package.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    insta::assert_json_snapshot!(manifest["dependencies"], @r#"
    {
      "@example/geometry-types": "^1.0.0",
      "@example/runtime": "^2.0.0"
    }
    "#);

    let root = std::fs::read_to_string(install_dir.path().join("my-package.ts")).unwrap();
    let imports: Vec<&str> = root.lines().filter(|l| l.starts_with("import ")).collect();
    insta::assert_snapshot!(imports.join("\n"), @r#"
    import type { Serializer, Deserializer } from "@example/runtime";
    import * as $json from "@example/runtime/json";
    import * as Geometry from "@example/geometry-types";
    "#);
}

/// A plugin standing in for one that bridges to an FFI package: it contributes
/// a `package.json` dependency pair.
#[derive(Debug)]
struct FfiPlugin;

impl EmitterPlugin<TypeScript> for FfiPlugin {
    fn manifest_dependencies(&self) -> Vec<String> {
        vec![r#""shared": "file:../pkg""#.to_string()]
    }
}

#[test]
fn manifest_with_plugin_dependencies() {
    let package_name = "my-package";
    let install_dir = tempfile::tempdir().unwrap();

    let installer = Installer::new(package_name, install_dir.path()).plugin(FfiPlugin);

    let manifest = installer.make_manifest(package_name);

    insta::assert_json_snapshot!(manifest, @r#"
    {
      "dependencies": {
        "shared": "file:../pkg"
      },
      "devDependencies": {
        "typescript": "^5.8.3"
      },
      "name": "my-package",
      "version": "0.1.0"
    }
    "#);
}

#[test]
fn manifest_with_plugin_and_external_dependencies() {
    let package_name = "my-package";
    let install_dir = tempfile::tempdir().unwrap();

    let installer = Installer::new(package_name, install_dir.path())
        .external_packages(&[ExternalPackage {
            for_namespace: "serde".to_string(),
            location: PackageLocation::Path("../serde".to_string()),
            module_name: None,
            version: None,
        }])
        .plugin(FfiPlugin);

    let manifest = installer.make_manifest(package_name);

    insta::assert_json_snapshot!(manifest, @r#"
    {
      "dependencies": {
        "serde": "file:../serde",
        "shared": "file:../pkg"
      },
      "devDependencies": {
        "typescript": "^5.8.3"
      },
      "name": "my-package",
      "version": "0.1.0"
    }
    "#);
}

/// A namespaced module imports the root types it references from the root
/// package's module, bound and located the way every namespace import is:
/// `my-package` is written to `my-package.ts` and bound as `MyPackage`.
#[test]
fn namespaced_module_imports_the_root_package_for_root_types() {
    #[derive(Facet)]
    #[facet(fg::namespace)]
    struct Shared {
        id: u32,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "kv")]
    struct Entry {
        shared: Shared,
    }

    #[derive(Facet)]
    struct App {
        entry: Entry,
        shared: Shared,
    }

    let registry = reflect!(App).unwrap();
    let install_dir = tempfile::tempdir().unwrap();
    Installer::new("my-package", install_dir.path())
        .generate(&registry)
        .unwrap();

    let kv = std::fs::read_to_string(install_dir.path().join("kv.ts")).unwrap();
    insta::assert_snapshot!(kv, @r#"
    import * as MyPackage from "./my-package";

    export class Entry {
        constructor (public shared: MyPackage.Shared) {
        }
    }
    "#);

    // The root module's own references are unchanged.
    let root = std::fs::read_to_string(install_dir.path().join("my-package.ts")).unwrap();
    assert!(root.contains("constructor (public entry: Kv.Entry, public shared: Shared)"));
}

/// A plugin whose output, in the module `module`, names `types`.
#[derive(Debug)]
struct ReferencesPlugin {
    module: &'static str,
    types: Vec<QualifiedTypeName>,
}

impl EmitterPlugin<TypeScript> for ReferencesPlugin {
    fn references(&self, config: &CodeGeneratorConfig) -> Vec<Format> {
        if config.module_name() == self.module {
            self.types.iter().cloned().map(Format::TypeName).collect()
        } else {
            vec![]
        }
    }
}

fn kit_presence() -> QualifiedTypeName {
    QualifiedTypeName::namespaced("kit".to_string(), "Presence".to_string())
}

#[derive(Facet)]
#[facet(fg::namespace = "kit")]
struct Presence {
    online: bool,
}

/// A namespace that only a plugin's output names is imported all the same.
#[test]
fn a_plugin_s_reference_imports_its_namespace() {
    #[derive(Facet)]
    struct App {
        id: u32,
    }

    let registry = reflect!(App, Presence).unwrap();
    let install_dir = tempfile::tempdir().unwrap();
    Installer::new("my-package", install_dir.path())
        .plugin(ReferencesPlugin {
            module: "my-package",
            types: vec![kit_presence()],
        })
        .generate(&registry)
        .unwrap();

    let root = std::fs::read_to_string(install_dir.path().join("my-package.ts")).unwrap();
    insta::assert_snapshot!(root, @r#"
    import * as Kit from "./kit";
    type uint32 = number;

    export class App {
        constructor (public id: uint32) {
        }
    }
    "#);
}

/// A namespace that both the registry and a plugin reference is imported once.
#[test]
fn a_plugin_s_reference_to_a_namespace_the_registry_references_is_imported_once() {
    #[derive(Facet)]
    struct App {
        presence: Presence,
    }

    let registry = reflect!(App).unwrap();
    let install_dir = tempfile::tempdir().unwrap();
    Installer::new("my-package", install_dir.path())
        .plugin(ReferencesPlugin {
            module: "my-package",
            types: vec![kit_presence(), kit_presence()],
        })
        .generate(&registry)
        .unwrap();

    let root = std::fs::read_to_string(install_dir.path().join("my-package.ts")).unwrap();
    assert_eq!(
        root.matches(r#"import * as Kit from "./kit";"#).count(),
        1,
        "{root}"
    );
}

/// A ROOT type a plugin names in a namespaced module is reached through the
/// root package's module, like one the registry references.
#[test]
fn a_plugin_s_reference_to_a_root_type_imports_the_root_package() {
    #[derive(Facet)]
    struct App {
        id: u32,
    }

    let registry = reflect!(App, Presence).unwrap();
    let install_dir = tempfile::tempdir().unwrap();
    Installer::new("my-package", install_dir.path())
        .plugin(ReferencesPlugin {
            module: "kit",
            types: vec![QualifiedTypeName::root("App".to_string())],
        })
        .generate(&registry)
        .unwrap();

    let kit = std::fs::read_to_string(install_dir.path().join("kit.ts")).unwrap();
    assert!(
        kit.starts_with("import * as MyPackage from \"./my-package\";\n"),
        "{kit}"
    );
}

/// A plugin naming a type the registry does not have is a bug in the plugin.
#[test]
fn a_plugin_s_reference_to_an_unregistered_type_is_rejected() {
    #[derive(Facet)]
    struct App {
        id: u32,
    }

    let registry = reflect!(App).unwrap();
    let error = Installer::new("my-package", tempfile::tempdir().unwrap().path())
        .plugin(ReferencesPlugin {
            module: "my-package",
            types: vec![kit_presence()],
        })
        .generate(&registry)
        .unwrap_err();

    let crate::generation::GenerationError::Invalid(error) = error else {
        panic!("expected an invalid-input error, got {error:?}");
    };
    assert_eq!(
        error,
        "plugin ReferencesPlugin declares that module `my-package` references \
         `kit::Presence`, which is not a type in the registry"
    );
}

/// The installer plans every module before it checks the names that a
/// module imports, as the other installers do. So a later module's
/// unregistered reference fails before an earlier module's collision.
#[test]
fn every_module_is_planned_before_its_imports_are_checked() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kv")]
    struct Get {
        key: String,
    }

    #[derive(Facet)]
    struct Kv {
        size: u32,
    }

    #[derive(Facet)]
    struct App {
        get: Get,
        kv: Kv,
    }

    // Module `Example` imports `kv` as `Kv`, the name of its type `Kv`.
    // Module `kv` comes after `Example`, and its plugin names a type that is
    // not in the registry.
    let registry = reflect!(App).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let error = Installer::new("Example", dir.path())
        .plugin(ReferencesPlugin {
            module: "kv",
            types: vec![kit_presence()],
        })
        .generate(&registry)
        .unwrap_err();

    let crate::generation::GenerationError::Invalid(error) = error else {
        panic!("expected an invalid-input error, got {error:?}");
    };
    assert_eq!(
        error,
        "plugin ReferencesPlugin declares that module `kv` references \
         `kit::Presence`, which is not a type in the registry"
    );
    assert!(written_files(dir.path()).is_empty(), "nothing is written");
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

/// By default the installer writes `package.json`. With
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
    Installer::new("example", with_manifest.path())
        .plugin(crate::generation::bincode::BincodePlugin)
        .generate(&registry)
        .unwrap();

    let without_manifest = tempfile::tempdir().unwrap();
    Installer::new("example", without_manifest.path())
        .plugin(crate::generation::bincode::BincodePlugin)
        .package_manifest(false)
        .generate(&registry)
        .unwrap();

    let with_manifest = written_files(with_manifest.path());
    let without_manifest = written_files(without_manifest.path());

    assert!(with_manifest.iter().any(|file| file == "package.json"));
    assert!(without_manifest.iter().any(|file| {
        std::path::Path::new(file)
            .extension()
            .is_some_and(|extension| extension == "ts")
    }));

    let expected: Vec<String> = with_manifest
        .into_iter()
        .filter(|file| file != "package.json")
        .collect();
    assert_eq!(without_manifest, expected);
}

/// `typescript_version` sets the range of the `typescript` dev dependency in
/// the `package.json` that `generate` writes. Without it, the range is
/// `^5.8.3`.
#[test]
fn typescript_version_sets_the_dev_dependency() {
    #[derive(Facet)]
    struct MyStruct {
        id: u32,
    }

    let registry = reflect!(MyStruct).unwrap();

    let read_manifest = |dir: &std::path::Path| -> serde_json::Value {
        let text = std::fs::read_to_string(dir.join("package.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    };

    let default_dir = tempfile::tempdir().unwrap();
    Installer::new("example", default_dir.path())
        .generate(&registry)
        .unwrap();
    assert_eq!(
        read_manifest(default_dir.path())["devDependencies"],
        serde_json::json!({ "typescript": "^5.8.3" })
    );

    let custom_dir = tempfile::tempdir().unwrap();
    Installer::new("example", custom_dir.path())
        .typescript_version("^7.0.2")
        .generate(&registry)
        .unwrap();
    assert_eq!(
        read_manifest(custom_dir.path())["devDependencies"],
        serde_json::json!({ "typescript": "^7.0.2" })
    );
}

/// An empty or whitespace-only `typescript_version` is rejected before
/// anything is written, also when `package.json` is not written.
#[test]
fn empty_typescript_version_is_rejected_before_writing() {
    use crate::generation::{GenerationError, bincode::BincodePlugin};

    #[derive(Facet)]
    struct MyStruct {
        id: u32,
    }

    let registry = reflect!(MyStruct).unwrap();

    for (version, package_manifest) in [("", true), ("  \t", true), ("", false)] {
        let dir = tempfile::tempdir().unwrap();
        let GenerationError::Invalid(error) = Installer::new("example", dir.path())
            .plugin(BincodePlugin)
            .package_manifest(package_manifest)
            .typescript_version(version)
            .generate(&registry)
            .unwrap_err()
        else {
            panic!("expected an invalid-input error");
        };

        assert_eq!(
            error,
            "TypeScript: the version of the `typescript` dev dependency is empty or has only \
             whitespace. Give `typescript_version` an npm version range, for example \"^5.8.3\""
        );
        assert!(
            std::fs::read_dir(dir.path()).unwrap().next().is_none(),
            "nothing is written"
        );
    }
}

#[test]
fn manifest_with_typescript_version() {
    let package_name = "my-package";
    let install_dir = tempfile::tempdir().unwrap();

    let installer = Installer::new(package_name, install_dir.path()).typescript_version("~6.0.0");

    let manifest = installer.make_manifest(package_name);

    insta::assert_json_snapshot!(manifest, @r#"
    {
      "devDependencies": {
        "typescript": "~6.0.0"
      },
      "name": "my-package",
      "version": "0.1.0"
    }
    "#);
}

/// A type named like an import of the generated code is rejected before
/// anything is written, not even the runtime, in the root module or in a
/// namespace (#250). A module that an external package supplies is not
/// generated, so its names are not checked.
#[test]
fn reserved_name_is_rejected_before_writing() {
    use crate::generation::{GenerationError, bincode::BincodePlugin};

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
        let GenerationError::Invalid(error) = Installer::new("example", dir.path())
            .plugin(BincodePlugin)
            .generate(&registry)
            .unwrap_err()
        else {
            panic!("expected an invalid-input error");
        };

        assert_eq!(
            error,
            "TypeScript: type `Serializer` collides with the `Serializer` import used by the \
             generated code; rename it with #[facet(rename = \"...\")]"
        );
        assert!(
            std::fs::read_dir(dir.path()).unwrap().next().is_none(),
            "nothing is written"
        );
    }

    let dir = tempfile::tempdir().unwrap();
    Installer::new("example", dir.path())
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

/// The root module of package `app.kit` is generated, so its names are
/// checked, although an external package provides namespace `kit` (#284).
#[test]
fn root_module_is_checked_when_the_package_ends_in_an_external_namespace() {
    use crate::generation::{GenerationError, bincode::BincodePlugin};

    #[derive(Facet)]
    #[facet(rename = "Serializer")]
    #[allow(dead_code)]
    struct Root {
        name: String,
    }

    let dir = tempfile::tempdir().unwrap();
    let GenerationError::Invalid(error) = Installer::new("app.kit", dir.path())
        .external_packages(&[ExternalPackage {
            for_namespace: "kit".to_string(),
            location: PackageLocation::Path("../kit".to_string()),
            module_name: None,
            version: None,
        }])
        .plugin(BincodePlugin)
        .generate(&reflect!(Root).unwrap())
        .unwrap_err()
    else {
        panic!("expected an invalid-input error");
    };

    assert_eq!(
        error,
        "TypeScript: type `Serializer` collides with the `Serializer` import used by the \
         generated code; rename it with #[facet(rename = \"...\")]"
    );
    assert!(std::fs::read_dir(dir.path()).unwrap().next().is_none());
}

/// The installer skips a module when an external package provides its
/// namespace, not when its name is spelled like an external namespace. A
/// ROOT config named `kit` is generated (#284).
#[test]
fn root_config_named_like_an_external_namespace_is_generated() {
    #[derive(Facet)]
    #[allow(dead_code)]
    struct App {
        name: String,
    }

    let registry = reflect!(App).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut installer =
        Installer::new("app.kit", dir.path()).external_packages(&[ExternalPackage {
            for_namespace: "kit".to_string(),
            location: PackageLocation::Path("../kit".to_string()),
            module_name: None,
            version: None,
        }]);

    let root = CodeGeneratorConfig::new("kit".to_string());
    installer.install_module(&root, &registry).unwrap();
    assert!(dir.path().join("kit.ts").exists());

    for (module, registry) in &split("app.kit", &registry) {
        installer.install_module(module.config(), registry).unwrap();
    }
    assert!(dir.path().join("app.kit.ts").exists());
}

/// The installer writes each runtime file, the source of both modules and
/// `package.json`. A file that the installer stops writing fails this test.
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
    Installer::new("my-package", dir.path())
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();

    assert_eq!(
        written_files(dir.path()),
        [
            "bincode/bincodeDeserializer.ts",
            "bincode/bincodeSerializer.ts",
            "bincode/index.ts",
            "child.ts",
            "my-package.ts",
            "package.json",
            "serde/binaryDeserializer.ts",
            "serde/binarySerializer.ts",
            "serde/deserializer.ts",
            "serde/index.ts",
            "serde/serializer.ts",
            "serde/types.ts",
        ]
    );
}

/// A plugin that declares, in the module `module`, that its code uses
/// `formats`, and declares the module values `values`.
#[derive(Debug)]
struct FormatsPlugin {
    module: &'static str,
    formats: Vec<Format>,
    values: Vec<String>,
}

impl EmitterPlugin<TypeScript> for FormatsPlugin {
    fn references(&self, config: &CodeGeneratorConfig) -> Vec<Format> {
        if config.module_name() == self.module {
            self.formats.clone()
        } else {
            vec![]
        }
    }

    fn module_items(&self, module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        if module.config().module_name() != self.module {
            return Ok(vec![]);
        }
        let constant = |name: &String| {
            let code = Code::raw(format!("const {name} = 1;"));
            Item::constant(name, code)
        };
        Ok(self.values.iter().map(constant).collect())
    }
}

fn option_of_u64() -> Format {
    Format::Option(Box::new(Format::U64))
}

/// A format that a plugin declares gives the module the same aliases and the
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
            pub value: Option<u64>,
        }
    }

    let without_app = |root: &str| {
        let (header, rest) = root.split_once("\nexport class App").unwrap();
        let (_, items) = rest.split_once("\n}\n").unwrap();
        format!("{header}{items}")
    };

    let install_dir = tempfile::tempdir().unwrap();
    Installer::new("my-package", install_dir.path())
        .plugin(BincodePlugin)
        .plugin(FormatsPlugin {
            module: "my-package",
            formats: vec![option_of_u64()],
            values: vec![],
        })
        .generate(&reflect!(declared::App).unwrap())
        .unwrap();
    let declared = std::fs::read_to_string(install_dir.path().join("my-package.ts")).unwrap();

    let install_dir = tempfile::tempdir().unwrap();
    Installer::new("my-package", install_dir.path())
        .plugin(BincodePlugin)
        .generate(&reflect!(field::App).unwrap())
        .unwrap();
    let field = std::fs::read_to_string(install_dir.path().join("my-package.ts")).unwrap();

    assert_eq!(without_app(&declared), without_app(&field));
    insta::assert_snapshot!(without_app(&declared), @r#"
    import type { Serializer, Deserializer } from "./serde";
    type bool = boolean;
    type Optional<T> = T | null;
    type uint64 = bigint;

    function serializeOption<T>(
        value: T | null,
        serializer: Serializer,
        serializeElement: (value: T, serializer: Serializer) => void,
    ): void {
        if (value !== null) {
            serializer.serializeOptionTag(true);
            serializeElement(value, serializer);
        } else {
            serializer.serializeOptionTag(false);
        }
    }

    function deserializeOption<T>(
        deserializer: Deserializer,
        deserializeElement: (deserializer: Deserializer) => T,
    ): T | null {
        const tag = deserializer.deserializeOptionTag();
        if (!tag) {
            return null;
        } else {
            return deserializeElement(deserializer);
        }
    }
    "#);
}

/// A type name in a format that a plugin declares is a reference that the
/// module makes, so the module imports its namespace (#425).
#[test]
fn a_type_in_a_plugin_s_referenced_format_imports_its_namespace() {
    #[derive(Facet)]
    struct App {
        id: u32,
    }

    let registry = reflect!(App, Presence).unwrap();
    let install_dir = tempfile::tempdir().unwrap();
    Installer::new("my-package", install_dir.path())
        .plugin(FormatsPlugin {
            module: "my-package",
            formats: vec![Format::Seq(Box::new(Format::TypeName(kit_presence())))],
            values: vec![],
        })
        .generate(&registry)
        .unwrap();

    let root = std::fs::read_to_string(install_dir.path().join("my-package.ts")).unwrap();
    insta::assert_snapshot!(root, @r#"
    import * as Kit from "./kit";
    type Seq<T> = T[];
    type uint32 = number;

    export class App {
        constructor (public id: uint32) {
        }
    }
    "#);
}

/// A type name in a format that a plugin declares must be a type in the
/// registry (#425).
#[test]
fn a_plugin_s_referenced_format_naming_an_unregistered_type_is_rejected() {
    #[derive(Facet)]
    struct App {
        id: u32,
    }

    let registry = reflect!(App).unwrap();
    let error = Installer::new("my-package", tempfile::tempdir().unwrap().path())
        .plugin(FormatsPlugin {
            module: "my-package",
            formats: vec![Format::Option(Box::new(Format::TypeName(kit_presence())))],
            values: vec![],
        })
        .generate(&registry)
        .unwrap_err();

    let crate::generation::GenerationError::Invalid(error) = error else {
        panic!("expected an invalid-input error, got {error:?}");
    };
    assert!(
        error.ends_with(
            "declares that module `my-package` references \
             `kit::Presence`, which is not a type in the registry"
        ),
        "{error}"
    );
}

/// The items that a plugin's referenced format adds take part in the check
/// for two module values with one name (#425).
#[test]
fn an_item_for_a_plugin_s_referenced_format_collides_with_a_plugin_value() {
    #[derive(Facet)]
    struct App {
        id: u32,
    }

    let registry = reflect!(App).unwrap();
    let error = Installer::new("my-package", tempfile::tempdir().unwrap().path())
        .plugin(BincodePlugin)
        .plugin(FormatsPlugin {
            module: "my-package",
            formats: vec![option_of_u64()],
            values: vec!["serializeOption".to_string()],
        })
        .generate(&registry)
        .unwrap_err();

    let crate::generation::GenerationError::Invalid(error) = error else {
        panic!("expected an invalid-input error, got {error:?}");
    };
    assert!(error.contains("`serializeOption`"), "{error}");
}

/// `typescript::package_name` gives the key of the package in the
/// `dependencies` of `package.json` (#302).
#[test]
fn package_name_is_the_key_in_the_manifest() {
    use crate::generation::typescript::package_name;

    let url = ExternalPackage {
        for_namespace: "geometry".to_string(),
        location: PackageLocation::Url(
            "https://registry.npmjs.org/@example/geometry-types.git".to_string(),
        ),
        module_name: None,
        version: Some("^1.0.0".to_string()),
    };
    let path = ExternalPackage {
        for_namespace: "shapes".to_string(),
        location: PackageLocation::Path("../local-shapes".to_string()),
        module_name: Some("polygons".to_string()),
        version: None,
    };
    assert_eq!(package_name(&url), "@example/geometry-types");
    assert_eq!(package_name(&path), "shapes");

    let install_dir = tempfile::tempdir().unwrap();
    let installer = Installer::new("my-package", install_dir.path())
        .external_packages(&[url.clone(), path.clone()]);
    let manifest = installer.make_manifest("my-package");
    let dependencies = manifest["dependencies"].as_object().unwrap();
    for package in [&url, &path] {
        assert!(
            dependencies.contains_key(&package_name(package)),
            "{manifest}"
        );
    }
    assert_eq!(dependencies.len(), 2, "{manifest}");
}
