#![allow(dead_code, clippy::unsafe_derive_deserialize)]
#![cfg(feature = "swift")]
// Copyright (c) Facebook, Inc. and its affiliates
// SPDX-License-Identifier: MIT OR Apache-2.0

pub mod common;

use crate::common::{
    SwiftSerdeData, Tree,
    doc_separator::{fence, put_separator},
    get_swift_registry,
};

use facet::Facet;
use facet_generate as fg;
use facet_generate::{
    Registry,
    generation::{
        CodeGeneratorConfig, ExternalPackage, PackageLocation,
        bincode::BincodePlugin,
        indent,
        json::JsonPlugin,
        plugin::EmitterPlugin,
        swift::{Installer as SwiftInstaller, Swift as SwiftLang, SwiftCodeGenerator},
    },
    reflect,
    reflection::format::{ContainerFormat, Doc, Format, Named, Namespace, QualifiedTypeName},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs::File, io::Write, process::Command, sync::Arc};
use tempfile::{TempDir, tempdir};

#[derive(Serialize, Deserialize)]
struct Test {
    a: Vec<u32>,
}

fn test_that_swift_code_compiles_with_config(
    config: &CodeGeneratorConfig,
    plugins: Vec<Arc<dyn EmitterPlugin<SwiftLang>>>,
) -> (TempDir, std::path::PathBuf) {
    test_that_swift_code_compiles_with_config_and_registry(config, &get_swift_registry(), plugins)
}

fn test_that_swift_code_compiles_with_config_and_registry(
    config: &CodeGeneratorConfig,
    registry: &Registry,
    plugins: Vec<Arc<dyn EmitterPlugin<SwiftLang>>>,
) -> (TempDir, std::path::PathBuf) {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("Sources/Testing")).unwrap_or(());
    let serde_package_path = std::env::current_dir().unwrap().join("runtime/swift");
    let mut file = File::create(dir.path().join("Package.swift")).unwrap();

    if plugins.is_empty() {
        write!(
            file,
            r#"// swift-tools-version:6.0

import PackageDescription

let package = Package(
    name: "Testing",
    platforms: [.macOS(.v15)],
    products: [
        .library(
            name: "Testing",
            targets: ["Testing"]),
    ],
    targets: [
        .target(
            name: "Testing",
            dependencies: []),
    ]
)
"#
        )
        .unwrap();
    } else {
        write!(
            file,
            r#"// swift-tools-version:6.0

import PackageDescription

let package = Package(
    name: "Testing",
    platforms: [.macOS(.v15)],
    products: [
        .library(
            name: "Testing",
            targets: ["Testing"]),
    ],
    dependencies: [
        .package(name: "Serde", path: "{}"),
    ],
    targets: [
        .target(
            name: "Testing",
            dependencies: ["Serde"]),
    ]
)
"#,
            // Swift reads a backslash in a string literal as an escape.
            serde_package_path.to_str().unwrap().replace('\\', "/")
        )
        .unwrap();
    }

    let source_path = dir.path().join("Sources/Testing/Testing.swift");
    let mut source = File::create(&source_path).unwrap();

    let generator = SwiftCodeGenerator::new(config).with_plugins(plugins);
    generator.output(&mut source, registry).unwrap();

    // Disable the index store: it's not needed for compilation checks, and on
    // Windows parallel builds race over index-store .pcm files because Windows
    // enforces mandatory file locks.
    let status = Command::new("swift")
        .current_dir(dir.path())
        .args(["build", "--disable-index-store"])
        .status()
        .unwrap();
    assert!(status.success());

    (dir, source_path)
}

/// Field and variant names that collide with Swift keywords must be escaped
/// with backticks everywhere they are written — property declarations,
/// initializer labels, `case` declarations and patterns, and the plugins'
/// serialize / deserialize bodies.
#[test]
fn test_that_swift_code_with_keyword_names_compiles_with_bincode() {
    let config = CodeGeneratorConfig::new("testing".to_string());
    test_that_swift_code_compiles_with_config_and_registry(
        &config,
        &common::get_keyword_registry(),
        vec![Arc::new(BincodePlugin)],
    );
}

/// A type named `Set` shadows `Swift.Set` for the whole module, so every
/// `Set<T>` the emitter and the bincode plugin write must be qualified.
#[test]
fn test_that_swift_code_shadowing_builtin_names_compiles_with_bincode() {
    let config = CodeGeneratorConfig::new("testing".to_string());
    test_that_swift_code_compiles_with_config_and_registry(
        &config,
        &common::get_shadowing_registry(),
        vec![Arc::new(BincodePlugin)],
    );
}

/// Types named `Character` and `Unicode` shadow the standard library's, which
/// both plugins' `char` helpers name (#213).
#[test]
fn test_that_swift_code_with_chars_beside_types_named_like_builtins_compiles() {
    #[derive(Facet)]
    pub struct Character {
        pub letter: char,
    }

    #[derive(Facet)]
    pub struct Unicode {
        pub letters: Vec<char>,
        pub maybe: Option<char>,
        pub by_letter: BTreeMap<char, char>,
        pub other: Character,
    }

    let dir = tempdir().unwrap();
    SwiftInstaller::new("Example", dir.path())
        .plugin(BincodePlugin)
        .plugin(JsonPlugin)
        .generate(&reflect!(Unicode).unwrap())
        .unwrap();
    let status = Command::new("swift")
        .current_dir(dir.path())
        .args(["build", "--disable-index-store"])
        .status()
        .unwrap();
    assert!(status.success());
}

/// A `Path` package in a directory whose name has `"` builds: `Package.swift`
/// escapes the path in its string literal (#333). The package name is plain,
/// because `SwiftPM` puts it in a build directory name, which the Linux
/// toolchain does not handle for a name with `\` or `(`. The unit tests
/// check that the name is escaped.
#[test]
fn test_that_a_package_with_special_characters_builds() {
    #[derive(Facet)]
    struct Order {
        id: u32,
    }

    let dir = tempdir().unwrap();
    let root = dir.path();

    let library = root.join("Lib\"x");
    std::fs::create_dir_all(library.join("Sources/Lib")).unwrap();
    std::fs::write(
        library.join("Package.swift"),
        r#"// swift-tools-version: 5.8
import PackageDescription

let package = Package(
    name: "Lib",
    products: [.library(name: "Lib", targets: ["Lib"])],
    targets: [.target(name: "Lib")]
)
"#,
    )
    .unwrap();
    std::fs::write(
        library.join("Sources/Lib/Lib.swift"),
        "public struct Lib {}\n",
    )
    .unwrap();

    let package = root.join("Package");
    SwiftInstaller::new("MyPkg", &package)
        .plugin(BincodePlugin)
        .external_packages(&[ExternalPackage {
            for_namespace: "lib".to_string(),
            location: PackageLocation::Path("../Lib\"x".to_string()),
            module_name: None,
            version: None,
        }])
        .generate(&reflect!(Order).unwrap())
        .unwrap();

    let status = Command::new("swift")
        .current_dir(&package)
        .args(["build", "--disable-index-store"])
        .status()
        .unwrap();
    assert!(status.success());
}

// ---------------------------------------------------------------------------
// Error-case tests: non-Hashable types used as Set elements / Map keys
// ---------------------------------------------------------------------------

#[test]
fn set_of_tuple_errors() {
    #[derive(Facet)]
    struct MyStruct {
        items: std::collections::HashSet<(String, i32)>,
    }

    use facet_generate::generation::bincode::BincodePlugin;
    use facet_generate::generation::swift::Swift;
    use facet_generate::generation::{
        Container,
        indent::{IndentConfig, IndentedWriter},
    };
    use std::sync::Arc;

    let registry = reflect!(MyStruct).unwrap();
    let config = CodeGeneratorConfig::new("test".to_string());
    let lang = Swift::new(&config, &registry).with_plugin(Arc::new(BincodePlugin));
    let mut out = Vec::new();
    let mut w = IndentedWriter::new(&mut out, IndentConfig::Space(4));
    let result: std::io::Result<()> = (|| {
        for container in registry.iter().map(Container::from) {
            use facet_generate::generation::Emitter as _;
            container.write(&mut w, &lang)?;
        }
        Ok(())
    })();
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("Hashable"),
        "expected Hashable error, got: {msg}"
    );
}

#[test]
fn map_with_tuple_key_errors() {
    #[derive(Facet)]
    struct MyStruct {
        data: std::collections::HashMap<(String, i32), bool>,
    }

    use facet_generate::generation::bincode::BincodePlugin;
    use facet_generate::generation::swift::Swift;
    use facet_generate::generation::{
        Container,
        indent::{IndentConfig, IndentedWriter},
    };
    use std::sync::Arc;

    let registry = reflect!(MyStruct).unwrap();
    let config = CodeGeneratorConfig::new("test".to_string());
    let lang = Swift::new(&config, &registry).with_plugin(Arc::new(BincodePlugin));
    let mut out = Vec::new();
    let mut w = IndentedWriter::new(&mut out, IndentConfig::Space(4));
    let result: std::io::Result<()> = (|| {
        for container in registry.iter().map(Container::from) {
            use facet_generate::generation::Emitter as _;
            container.write(&mut w, &lang)?;
        }
        Ok(())
    })();
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("Hashable"),
        "expected Hashable error, got: {msg}"
    );
}

#[test]
fn test_that_swift_code_compiles() {
    let config = CodeGeneratorConfig::new("Testing".to_string());
    test_that_swift_code_compiles_with_config(
        &config,
        vec![Arc::new(BincodePlugin) as Arc<dyn EmitterPlugin<SwiftLang>>],
    );
}

#[test]
fn test_that_swift_code_compiles_without_serialization() {
    #[derive(Facet)]
    struct Child {
        name: String,
        age: u32,
        tags: Vec<String>,
        nickname: Option<String>,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Parent {
        Single(Child),
        Pair { left: Child, right: Child },
        Empty,
    }

    let registry = reflect!(Parent).unwrap();
    let config = CodeGeneratorConfig::new("Testing".to_string());
    test_that_swift_code_compiles_with_config_and_registry(&config, &registry, vec![]);
}

#[test]
fn test_that_swift_code_compiles_with_bincode() {
    let config = CodeGeneratorConfig::new("Testing".to_string());
    test_that_swift_code_compiles_with_config(
        &config,
        vec![Arc::new(BincodePlugin) as Arc<dyn EmitterPlugin<SwiftLang>>],
    );
}

/// JSON output builds for the broad fixture, and for the keyword and
/// shadowing ones, with the generated manifest and the runtime the installer
/// writes (#157).
#[test]
fn test_that_swift_code_compiles_with_json() {
    for registry in [
        get_swift_registry(),
        common::get_keyword_registry(),
        common::get_shadowing_registry(),
        common::get_uuid_registry(),
    ] {
        build_installed_package_for(&registry, "json", MACOS_15)
            .unwrap_or_else(|errors| panic!("does not build:\n{errors}"));
    }

    // Both encodings at once share the runtime target.
    let dir = tempdir().unwrap();
    SwiftInstaller::new("Example", dir.path())
        .platforms(&[MACOS_15.to_string()])
        .plugin(BincodePlugin)
        .plugin(JsonPlugin)
        .generate(&get_swift_registry())
        .unwrap();
    let status = Command::new("swift")
        .current_dir(dir.path())
        .args(["build", "--disable-index-store"])
        .status()
        .unwrap();
    assert!(status.success());
}

/// Types named like the JSON runtime's own build beside fields that use them,
/// as the generated code qualifies those as `Serde.JsonKey` and so on (#205).
#[test]
fn test_that_swift_code_with_types_named_like_the_json_runtime_compiles() {
    #[derive(Facet)]
    #[facet(rename = "JsonKey")]
    pub struct Key {
        pub x: u32,
    }

    #[derive(Facet)]
    #[facet(rename = "JsonUnit")]
    pub struct Unit {
        pub x: u32,
    }

    #[derive(Facet)]
    #[facet(rename = "JsonChar")]
    pub struct Char {
        pub x: u32,
    }

    #[derive(Facet)]
    #[facet(rename = "JsonUuid")]
    pub struct Uuid {
        pub x: u32,
    }

    #[derive(Facet)]
    #[repr(C)]
    pub enum Payload {
        Empty {},
        Renamed {
            #[facet(rename = "a-char")]
            c: char,
        },
    }

    #[derive(Facet)]
    pub struct App {
        #[facet(rename = "a-unit")]
        pub unit: (),
        pub c: char,
        pub id: uuid::Uuid,
        pub map: BTreeMap<u32, char>,
        pub payload: Payload,
        pub types: (Key, Unit, Char, Uuid),
    }

    assert_installed_package_compiles(&reflect!(App).unwrap(), JsonPlugin);
}

// ---------------------------------------------------------------------------
// Conformance compile-and-run tests
//
// Each test generates Swift code with Bincode encoding, adds a `main.swift`
// that exercises the declared conformance (`: Hashable` or `: Equatable`),
// and asserts that `swift run` succeeds — proving both that the conformance
// synthesizes correctly and that it behaves correctly at runtime.
// ---------------------------------------------------------------------------

/// Build and run a Swift package that exercises a generated conformance.
///
/// * Installs the Serde runtime and generated code for `registry` into a
///   temp directory.
/// * Writes `main_swift` as `Sources/main/main.swift`.
/// * Writes a `Package.swift` with `Serde`, `Testing`, and `main` targets.
/// * Asserts that `swift run` exits successfully.
fn assert_swift_conformance_runs(registry: &Registry, main_swift: &str) {
    let dir = tempdir().unwrap();
    let config = CodeGeneratorConfig::new("Testing".to_string());

    let mut installer = SwiftInstaller::new(config.module_name(), dir.path()).plugin(BincodePlugin);
    installer.install_module(&config, registry).unwrap();
    installer.install_serde_runtime().unwrap();

    std::fs::create_dir_all(dir.path().join("Sources/main")).unwrap();
    let mut main = File::create(dir.path().join("Sources/main/main.swift")).unwrap();
    main.write_all(main_swift.as_bytes()).unwrap();

    // Write a Package.swift that exposes Serde and Testing as library
    // targets and main as an executable.
    let mut pkg = File::create(dir.path().join("Package.swift")).unwrap();
    write!(
        pkg,
        r#"// swift-tools-version:6.0
import PackageDescription

let package = Package(
    name: "Testing",
    platforms: [.macOS(.v15)],
    targets: [
        .target(
            name: "Serde",
            dependencies: []),
        .target(
            name: "Testing",
            dependencies: ["Serde"]),
        .target(
            name: "main",
            dependencies: ["Serde", "Testing"]),
    ]
)
"#
    )
    .unwrap();

    let status = Command::new("swift")
        .current_dir(dir.path())
        .args(["run", "--disable-index-store"])
        .status()
        .unwrap();
    assert!(status.success());
}

/// A struct with only primitive (non-`Void`) fields gets `: Hashable` and can
/// therefore be inserted into a `Set` and used as a `Dictionary` key.
///
/// Note: `Void` (`()`) does **not** conform to `Hashable` or `Equatable` in
/// Swift, so structs with a `unit: ()` field receive no protocol conformance.
/// This test uses only genuinely `Hashable` field types to prove the end-to-end
/// path: field-type analysis → `: Hashable` declaration → Swift synthesis →
/// runtime use in `Set` and `Dictionary`.
#[test]
fn test_hashable_conformance_simple_struct() {
    #[derive(Facet)]
    struct SimpleStruct {
        name: String,
        value: i32,
    }

    let registry = reflect!(SimpleStruct).unwrap();
    assert_swift_conformance_runs(
        &registry,
        r#"
import Serde
import Testing

let a = SimpleStruct(name: "hello", value: 42)
let b = SimpleStruct(name: "hello", value: 42)
let c = SimpleStruct(name: "world", value: 0)

// Hashable: usable as a Set element.
var s: Set<SimpleStruct> = []
s.insert(a)
assert(s.contains(b), "identical SimpleStruct values should be found in Set")
assert(!s.contains(c), "different SimpleStruct value should not be in Set")

// Hashable: usable as a Dictionary key.
let d: [SimpleStruct: String] = [a: "value"]
assert(d[b] == "value", "SimpleStruct should be usable as Dictionary key")
"#,
    );
}

/// A struct whose fields are all `Hashable` except for a `[K: V]` Dictionary
/// field should receive `: Equatable` via **auto-synthesis** — `Dictionary`
/// is `Equatable` but not `Hashable` in Swift.
///
/// Proved by comparing instances with `==` and `!=`.
#[test]
fn test_equatable_auto_synthesis_with_dict_field() {
    #[derive(Facet)]
    struct DictField {
        data: BTreeMap<String, i32>,
    }

    let registry = reflect!(DictField).unwrap();
    assert_swift_conformance_runs(
        &registry,
        r#"
import Serde
import Testing

let a = DictField(data: ["key": 1])
let b = DictField(data: ["key": 1])
let c = DictField(data: ["other": 2])

assert(a == b, "DictField with equal contents should compare equal")
assert(a != c, "DictField with different contents should compare unequal")
"#,
    );
}

/// A struct with a tuple field gets `: Equatable` with a **manual**
/// `static func ==`, because native Swift tuples do not conform to the
/// `Equatable` protocol (though `==` works on them as a built-in operator).
///
/// Proved by comparing instances with `==` and `!=`.
#[test]
fn test_equatable_manual_eq_with_tuple_field() {
    #[derive(Facet)]
    struct TupleField {
        pair: (String, i32),
    }

    let registry = reflect!(TupleField).unwrap();
    assert_swift_conformance_runs(
        &registry,
        r#"
import Serde
import Testing

let a = TupleField(pair: ("hello", 42))
let b = TupleField(pair: ("hello", 42))
let c = TupleField(pair: ("world", 0))

assert(a == b, "TupleField with equal tuple should compare equal")
assert(a != c, "TupleField with different tuple should compare unequal")
"#,
    );
}

/// A struct with a deeply nested `Option<BTreeMap<String, Vec<bool>>>` field
/// gets `: Equatable` via **auto-synthesis**, proving that the Swift compiler
/// can synthesize `Equatable` through arbitrarily nested `Dictionary`
/// containers (`[K: V]: Equatable when K: Equatable, V: Equatable`).
///
/// Proved by comparing `nil`, matching, and differing instances.
#[test]
fn test_equatable_auto_synthesis_with_nested_generics() {
    #[derive(Facet)]
    struct NestedDict {
        data: Option<BTreeMap<String, Vec<bool>>>,
    }

    let registry = reflect!(NestedDict).unwrap();
    assert_swift_conformance_runs(
        &registry,
        r#"
import Serde
import Testing

let empty  = NestedDict(data: nil)
let some1  = NestedDict(data: ["key": [true, false]])
let some2  = NestedDict(data: ["key": [true, false]])
let some3  = NestedDict(data: ["other": []])

assert(empty == empty, "nil nested-dict should equal itself")
assert(some1 == some2, "nested-dicts with equal contents should compare equal")
assert(some1 != some3, "nested-dicts with different contents should compare unequal")
assert(empty != some1, "nil should not equal Some(_)")
"#,
    );
}

#[test]
fn test_swift_code_with_external_definitions() {
    #[derive(Facet, Debug, Serialize, Deserialize, PartialEq)]
    #[repr(C)]
    pub enum TestData {
        Tree(#[facet(fg::namespace = "foo")] Tree<Box<SwiftSerdeData>>),
        // The tree holds `SwiftSerdeData` in `foo`, so this field must also put it in `foo`.
        Data(#[facet(fg::namespace = "foo")] SwiftSerdeData),
    }

    let registry = reflect!(TestData).unwrap();
    let dir = tempdir().unwrap();
    let source_path = dir.path().join("Testing.swift");
    let mut source = File::create(&source_path).unwrap();

    // Pretend that "Tree" is external.
    let mut definitions = BTreeMap::new();
    definitions.insert("foo".to_string(), vec!["Tree".to_string()]);
    let config =
        CodeGeneratorConfig::new("Testing".to_string()).with_external_definitions(definitions);
    let generator = SwiftCodeGenerator::new(&config);
    generator.output(&mut source, &registry).unwrap();

    // References were updated.
    let content = std::fs::read_to_string(source_path).unwrap();
    assert!(content.contains("Foo.Tree"));
}

#[test]
fn test_that_swift_code_follow_case_convention() {
    let config = CodeGeneratorConfig::new("Testing".to_string());

    let (_dir, source_path) = test_that_swift_code_compiles_with_config(
        &config,
        vec![Arc::new(BincodePlugin) as Arc<dyn EmitterPlugin<SwiftLang>>],
    );
    // Case convention were correctly followed.
    let content = std::fs::read_to_string(source_path).unwrap();

    // Enum variants are `lowerCamelCase`.
    assert!(content.contains(r"case primitiveTypes"));
    assert!(!content.contains(r"case PrimitiveTypes"));
    assert!(!content.contains(r"case primitive_types"));
    // Field names are `lowerCamelCase`.
    assert!(content.contains(r"public var fBool: Bool"));
    assert!(!content.contains(r"public var f_bool: Bool"));
}

/// Generate `registry` as a Swift package with the installer and `plugin`,
/// then build it.
fn assert_installed_package_compiles(
    registry: &Registry,
    plugin: impl EmitterPlugin<SwiftLang> + 'static,
) {
    let dir = tempdir().unwrap();
    SwiftInstaller::new("Example", dir.path())
        .plugin(plugin)
        .generate(registry)
        .unwrap();

    let status = Command::new("swift")
        .current_dir(dir.path())
        .args(["build", "--disable-index-store"])
        .status()
        .unwrap();
    assert!(status.success());
}

/// Types referencing enums and structs in other namespaces, including a type
/// in one named namespace referencing another, and one referencing ROOT types
/// (one of them named like a type of its own), directly and nested in generics.
/// Types with no namespace attribute are generated in, and referenced in, the
/// namespace they inherit, so `Detail` doesn't depend on the root target that
/// depends on it (#167). `Kit` declares a `Set`, which shadows `Swift.Set` in
/// every module that imports it.
#[test]
fn test_that_swift_code_with_types_from_other_namespaces_compiles() {
    for registry in [
        common::across_namespaces::get_registry(),
        common::across_namespaces::get_sibling_registry(),
        common::across_namespaces::to_root::get_namespace_registry(),
        common::across_namespaces::inherited::get_registry(),
    ] {
        assert_installed_package_compiles(&registry, BincodePlugin);
        assert_installed_package_compiles(&registry, JsonPlugin);
    }
}

/// A plugin whose output in the root module names `Kit.Presence`, a type
/// nothing else in that module references.
#[derive(Debug)]
struct NamesPresencePlugin;

impl EmitterPlugin<SwiftLang> for NamesPresencePlugin {
    fn referenced_types(
        &self,
        config: &CodeGeneratorConfig,
    ) -> Vec<facet_generate::reflection::format::QualifiedTypeName> {
        if config.module_name() == "Example" {
            vec![
                facet_generate::reflection::format::QualifiedTypeName::namespaced(
                    "kit".to_string(),
                    "Presence".to_string(),
                ),
            ]
        } else {
            vec![]
        }
    }

    fn module_helpers(
        &self,
        w: &mut dyn facet_generate::generation::indent::IndentWrite,
        config: &CodeGeneratorConfig,
    ) -> std::io::Result<()> {
        if config.module_name() == "Example" {
            writeln!(w, "public typealias CurrentPresence = Kit.Presence")?;
        }
        Ok(())
    }
}

/// A type that only a plugin's output names is imported, and its target is a
/// dependency, so the package builds (redbadger/crux#614).
#[test]
fn test_that_swift_code_naming_a_plugin_s_referenced_type_compiles() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    struct Presence {
        online: bool,
    }

    #[derive(Facet)]
    struct App {
        id: u32,
    }

    let registry = reflect!(App, Presence).unwrap();

    // Alone, the plugin imports no `Serde`, so no target depends on it (#231).
    assert_installed_package_compiles(&registry, NamesPresencePlugin);

    // With `BincodePlugin` too, which imports `Serde` and writes its target.
    let dir = tempdir().unwrap();
    SwiftInstaller::new("Example", dir.path())
        .plugin(BincodePlugin)
        .plugin(NamesPresencePlugin)
        .generate(&registry)
        .unwrap();

    let status = Command::new("swift")
        .current_dir(dir.path())
        .args(["build", "--disable-index-store"])
        .status()
        .unwrap();
    assert!(status.success());
}

/// A plugin that serializes, in the root module, a value of each format of
/// [`common::plugin_formats::formats`], and declares the formats with
/// `referenced_formats` (#425).
#[derive(Debug)]
struct UsesFormatsPlugin;

impl EmitterPlugin<SwiftLang> for UsesFormatsPlugin {
    fn referenced_formats(&self, config: &CodeGeneratorConfig) -> Vec<Format> {
        if config.generates(&common::plugin_formats::app()) {
            common::plugin_formats::formats()
        } else {
            vec![]
        }
    }

    fn module_footer(
        &self,
        w: &mut dyn facet_generate::generation::indent::IndentWrite,
        config: &CodeGeneratorConfig,
    ) -> std::io::Result<()> {
        if !config.generates(&common::plugin_formats::app()) {
            return Ok(());
        }
        for (index, mut format) in common::plugin_formats::formats().into_iter().enumerate() {
            facet_generate::generation::swift::requalify_format(config, &mut format);
            let ty = facet_generate::generation::swift::render_type(&format, config);
            writeln!(w)?;
            write!(
                w,
                "func serializeDeclared{index}<S: Serializer>(value: {ty}, serializer: S) throws "
            )?;
            indent::block(w, |w| {
                facet_generate::generation::bincode::swift::write_serialize_value(
                    w, "value", &format, config,
                )
            })?;
        }
        Ok(())
    }
}

/// The code of a plugin that uses formats that no type of its module uses
/// compiles, if the plugin declares the formats (#425).
#[test]
fn test_that_swift_code_using_a_plugin_s_referenced_formats_compiles() {
    let registry = common::plugin_formats::get_registry();

    let dir = tempdir().unwrap();
    SwiftInstaller::new("Example", dir.path())
        .platforms(&[MACOS_15.to_string()])
        .plugin(BincodePlugin)
        .plugin(UsesFormatsPlugin)
        .generate(&registry)
        .unwrap();

    let status = Command::new("swift")
        .current_dir(dir.path())
        .args(["build", "--disable-index-store"])
        .status()
        .unwrap();
    assert!(status.success());
}

/// With every type in a named namespace, the ROOT module has no types, so the
/// package declares no target of its own, which would have no sources
/// (#158).
#[test]
fn test_that_swift_code_with_no_root_types_compiles() {
    #[derive(Facet)]
    #[facet(fg::namespace = "b")]
    struct Inner {
        x: u32,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "a")]
    struct Outer {
        inner: Inner,
    }

    let registry = reflect!(Outer).unwrap();

    assert_installed_package_compiles(&registry, BincodePlugin);
}

/// A type holding a type from another module that isn't `Hashable` is not
/// declared `Hashable` either, and the package builds (#156): `Kit.Holder` has
/// a native tuple field, so it is only `Equatable`, and `SwHash` holds it.
#[test]
fn test_that_swift_code_holding_a_non_hashable_type_from_another_module_compiles() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    struct Holder {
        t: (u32, u32),
    }

    #[derive(Facet)]
    struct SwHash {
        h: Holder,
    }

    let registry = reflect!(SwHash).unwrap();

    assert_installed_package_compiles(&registry, BincodePlugin);
}

/// Without the installer, a generator for a namespaced module whose config has
/// a parent declares a type `Hashable` only when every type it holds is, and
/// the package builds (#293). The ROOT `Shared` has a native tuple field, so
/// it is not `Hashable`, and neither are `Geo.Point`, which holds it, and
/// `Geo.Holder`, which holds a `Point`. The `Geo` target is generated from the
/// whole registry, so it also declares a `Shared` of its own, which nothing
/// uses.
#[test]
fn test_that_swift_code_holding_a_non_hashable_root_type_with_a_parent_compiles() {
    // By hand, because a reflected type with no namespace attribute takes
    // the namespace of the type that holds it, so `Shared` would be in `geo`.
    let field = |name: &str, value: Format| Named {
        name: name.to_string(),
        doc: Doc::new(),
        value,
    };
    let shared = QualifiedTypeName::root("Shared".to_string());
    let point = QualifiedTypeName::namespaced("geo".to_string(), "Point".to_string());
    let holder = QualifiedTypeName::namespaced("geo".to_string(), "Holder".to_string());

    let mut registry = Registry::new();
    registry.insert(
        shared.clone(),
        ContainerFormat::Struct(
            vec![field("t", Format::Tuple(vec![Format::U32, Format::U32]))],
            Doc::new(),
        ),
    );
    registry.insert(
        point.clone(),
        ContainerFormat::Struct(vec![field("s", Format::TypeName(shared))], Doc::new()),
    );
    registry.insert(
        holder,
        ContainerFormat::Struct(vec![field("p", Format::TypeName(point))], Doc::new()),
    );

    let mut root_registry = registry.clone();
    root_registry.retain(|name, _| name.namespace == Namespace::Root);

    let dir = tempdir().unwrap();
    let generate = |config: &CodeGeneratorConfig, registry: &Registry, target: &str| {
        let sources = dir.path().join("Sources").join(target);
        std::fs::create_dir_all(&sources).unwrap();
        let mut source = File::create(sources.join(format!("{target}.swift"))).unwrap();
        SwiftCodeGenerator::new(config)
            .with_plugins(vec![Arc::new(BincodePlugin)])
            .output(&mut source, registry)
            .unwrap();
    };
    generate(
        &CodeGeneratorConfig::new("Example".to_string()),
        &root_registry,
        "Example",
    );
    let geo_config = CodeGeneratorConfig::new("geo".to_string()).with_root_package("Example");
    generate(&geo_config, &registry, "Geo");

    let serde_package_path = std::env::current_dir().unwrap().join("runtime/swift");
    std::fs::write(
        dir.path().join("Package.swift"),
        format!(
            r#"// swift-tools-version:6.0

import PackageDescription

let package = Package(
    name: "Testing",
    platforms: [.macOS(.v15)],
    dependencies: [
        .package(name: "Serde", path: "{}"),
    ],
    targets: [
        .target(name: "Example", dependencies: ["Serde"]),
        .target(name: "Geo", dependencies: ["Example", "Serde"]),
    ]
)
"#,
            // Swift reads a backslash in a string literal as an escape.
            serde_package_path.to_str().unwrap().replace('\\', "/")
        ),
    )
    .unwrap();

    let status = Command::new("swift")
        .current_dir(dir.path())
        .args(["build", "--disable-index-store"])
        .status()
        .unwrap();
    assert!(status.success());
}

/// A type holding a type from another module that is neither `Equatable` nor
/// `Hashable` is declared neither, and the package builds (#156): `Kit.Holder`
/// has a `Void` field.
#[test]
fn test_that_swift_code_holding_a_non_equatable_type_from_another_module_compiles() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    struct Holder {
        u: (),
    }

    #[derive(Facet)]
    struct SwEq {
        h: Holder,
    }

    let registry = reflect!(SwEq).unwrap();

    assert_installed_package_compiles(&registry, BincodePlugin);
}

/// Non-conformance propagates across two module boundaries (root → kit →
/// other), through generic containers (#156).
#[test]
fn test_that_swift_code_with_non_conformance_across_modules_compiles() {
    #[derive(Facet)]
    #[facet(fg::namespace = "other")]
    struct Leaf {
        pair: (u32, u32),
        unit: Vec<()>,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    struct Middle {
        leaves: Vec<Leaf>,
    }

    #[derive(Facet)]
    struct Top {
        middle: Option<Middle>,
        by_name: BTreeMap<String, Middle>,
    }

    let registry = reflect!(Top).unwrap();

    assert_installed_package_compiles(&registry, BincodePlugin);
}

/// A type in a cycle is not `Hashable` when another type in the cycle isn't,
/// whichever of them is looked at first, and a type in another module holding
/// it is not declared `Hashable` either (#156). `Ping` is looked at first; it
/// holds a native tuple and a `Pong`, which holds only a `Ping`.
#[test]
fn test_that_swift_code_holding_a_type_in_a_non_hashable_cycle_compiles() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    #[repr(C)]
    #[allow(dead_code)]
    enum Ping {
        Pong(Box<Pong>),
        Pair((u32, u32)),
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    #[repr(C)]
    #[allow(dead_code)]
    enum Pong {
        Done,
        Ping(Box<Ping>),
    }

    #[derive(Facet)]
    struct HoldsPong {
        pong: Pong,
    }

    let registry = reflect!(HoldsPong).unwrap();

    assert_installed_package_compiles(&registry, BincodePlugin);
}

/// A type holding a type that can't be compared with `==` (an array of native
/// tuples, which is not `Equatable`) is not declared `Equatable`, in the same
/// module or another: a type's conformance is decided with the rules it is
/// declared with.
#[test]
fn test_that_swift_code_holding_an_array_of_tuples_compiles() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    struct Pairs {
        pairs: Vec<(u32, u32)>,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    struct HoldsPairs {
        pairs: Pairs,
    }

    #[derive(Facet)]
    struct Top {
        pairs: Pairs,
        holds: HoldsPairs,
    }

    let registry = reflect!(Top).unwrap();

    assert_installed_package_compiles(&registry, BincodePlugin);
}

/// Generate `registry` as a Swift package with the installer, with no plugin
/// and with each serialization plugin, add `extra_sources` to the root
/// (`Example`) target, and build it.
///
/// Returns the generated root module source from each build.
fn assert_installed_package_compiles_with_sources(
    registry: &Registry,
    extra_sources: &[(&str, &str)],
) -> Vec<String> {
    let configurations: [fn(SwiftInstaller) -> SwiftInstaller; 3] = [
        |installer| installer,
        |installer| installer.plugin(BincodePlugin),
        |installer| installer.plugin(JsonPlugin),
    ];
    configurations
        .into_iter()
        .map(|configure| {
            let dir = tempdir().unwrap();
            configure(SwiftInstaller::new("Example", dir.path()))
                .generate(registry)
                .unwrap();

            let root = dir.path().join("Sources/Example");
            for (name, source) in extra_sources {
                std::fs::write(root.join(name), source).unwrap();
            }

            let status = Command::new("swift")
                .current_dir(dir.path())
                .args(["build", "--disable-index-store"])
                .status()
                .unwrap();
            assert!(status.success());

            std::fs::read_to_string(root.join("Example.swift")).unwrap()
        })
        .collect()
}

/// A namespaced type named `Set` doesn't shadow `Swift.Set` in the root
/// module that imports its namespace: the root's own `Set<T>` is qualified
/// (#152).
#[test]
fn test_that_swift_code_importing_a_type_named_set_compiles() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kv")]
    pub struct Set {
        pub key: String,
    }

    #[derive(Facet)]
    pub struct App {
        pub op: Set,
        pub tags: std::collections::HashSet<i32>,
    }

    let registry = reflect!(App).unwrap();

    let check = "func check(a: App) -> Swift.Set<Int32> { a.tags }\n";
    for root in assert_installed_package_compiles_with_sources(&registry, &[("Check.swift", check)])
    {
        assert!(
            root.contains("public var tags: Swift.Set<Int32>"),
            "`tags` is not qualified as `Swift.Set`:\n{root}"
        );
    }
}

/// A namespaced type named `String` doesn't shadow `Swift.String` in the
/// root module that imports its namespace (#152). The extra source proves
/// `name` really is a `Swift.String`, not `Kv.String`.
#[test]
fn test_that_swift_code_importing_a_type_named_string_compiles() {
    mod kv {
        use facet::Facet;
        use facet_generate as fg;

        #[derive(Facet)]
        #[facet(fg::namespace = "kv")]
        pub struct String {
            pub bytes: Vec<u8>,
        }
    }

    #[derive(Facet)]
    pub struct App {
        pub op: kv::String,
        pub name: std::string::String,
    }

    let registry = reflect!(App).unwrap();

    let check = "func check(a: App) -> Swift.String { a.name }\n";
    for root in assert_installed_package_compiles_with_sources(&registry, &[("Check.swift", check)])
    {
        assert!(
            root.contains("public var name: Swift.String"),
            "`name` is not qualified as `Swift.String`:\n{root}"
        );
    }
}

/// Two different types named `Child`, one explicitly in namespace `a` and one
/// inherited into namespace `b`, are each generated in their own module, and
/// the package builds (#138).
#[test]
fn test_that_swift_code_with_same_named_types_in_two_namespaces_compiles() {
    mod one {
        use facet::Facet;
        use facet_generate as fg;

        #[derive(Facet)]
        #[facet(fg::namespace = "a")]
        pub struct Child {
            pub x: u8,
        }
    }
    mod two {
        use facet::Facet;

        #[derive(Facet)]
        pub struct Child {
            pub y: u8,
        }
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "b")]
    pub struct Parent {
        pub first: one::Child,
        pub second: two::Child,
    }

    #[derive(Facet)]
    pub struct App {
        pub parent: Parent,
    }

    let registry = reflect!(App).unwrap();

    let check = "import A\nimport B\n\
        func first(p: B.Parent) -> A.Child { p.first }\n\
        func second(p: B.Parent) -> B.Child { p.second }\n";
    assert_installed_package_compiles_with_sources(&registry, &[("Check.swift", check)]);
}

/// A `Uuid` field builds with no plugin, as with each plugin (#191). Only the
/// plugins imported `Foundation`, so with none `UUID` was missing: "error:
/// cannot find type 'UUID' in scope".
#[test]
fn test_that_swift_code_with_a_uuid_compiles() {
    assert_installed_package_compiles_with_sources(&common::get_uuid_registry(), &[]);
}

/// With no plugin, a module named like an SDK module builds beside one that
/// imports `Foundation` for a `UUID`, as long as it doesn't import that one.
#[test]
fn test_that_swift_code_with_a_uuid_beside_a_module_named_like_an_sdk_module_compiles() {
    #[derive(Facet)]
    #[facet(fg::namespace = "system")]
    struct Thing {
        x: u32,
    }

    #[derive(Facet)]
    struct App {
        thing: Thing,
        id: uuid::Uuid,
    }

    let dir = tempdir().unwrap();
    SwiftInstaller::new("Example", dir.path())
        .generate(&reflect!(App).unwrap())
        .unwrap();
    let status = Command::new("swift")
        .current_dir(dir.path())
        .args(["build", "--disable-index-store"])
        .status()
        .unwrap();
    assert!(status.success());
}

/// A tuple nested in a tuple, two tuples in one type, and a tuple inside a
/// list, an option, a map's value, a `[T; N]` and an enum variant, compile
/// with each plugin.
#[test]
fn test_that_swift_code_with_nested_tuples_compiles() {
    let registry = common::tuples::get_swift_registry();
    assert_installed_package_compiles(&registry, BincodePlugin);
    assert_installed_package_compiles(&registry, JsonPlugin);
}

/// Variants and fields renamed with a hyphen or a space compile with each
/// plugin (#233): the casing drops the hyphen and the space.
#[test]
fn test_that_swift_code_with_renames_that_are_not_identifiers_compiles() {
    let registry = common::renames::get_registry();
    assert_installed_package_compiles(&registry, BincodePlugin);
    assert_installed_package_compiles(&registry, JsonPlugin);
}

/// Wire names with control characters compile with the JSON plugin (#223).
/// The coding keys held the control characters as they were, and `swift`
/// rejected them: "unprintable ASCII character found in source file".
#[test]
fn test_that_swift_code_with_control_characters_in_renames_compiles() {
    let registry = common::renames::get_control_character_registry();
    assert_installed_package_compiles(&registry, JsonPlugin);
}

/// One-element tuples, bare and inside a list, an option, a tuple, a map and
/// enum variants, compile with each plugin (#236). Bincode wrote one declared
/// as its element as `self.number.0`: "value of type `UInt8` has no member
/// `0`".
#[test]
fn test_that_swift_code_with_one_element_tuples_compiles() {
    let registry = common::single_tuples::get_registry();
    assert_installed_package_compiles(&registry, BincodePlugin);
    assert_installed_package_compiles(&registry, JsonPlugin);
}

/// Two packages generated with a plugin share one runtime, generated on its
/// own and named as their external `serde` package, so an app can depend on
/// both: each would otherwise declare a `Serde` target, which `SwiftPM`
/// refuses (#243).
#[test]
fn test_that_two_swift_packages_sharing_the_runtime_build_in_one_app() {
    #[derive(Facet)]
    struct Order {
        id: u32,
    }

    #[derive(Facet)]
    struct Invoice {
        total: u64,
    }

    let dir = tempdir().unwrap();
    let root = dir.path();

    SwiftInstaller::new("Serde", root.join("Serde"))
        .plugin(BincodePlugin)
        .generate(&Registry::new())
        .unwrap();

    let serde = ExternalPackage {
        for_namespace: "serde".to_string(),
        location: PackageLocation::Path("../Serde".to_string()),
        module_name: None,
        version: None,
    };
    SwiftInstaller::new("Orders", root.join("Orders"))
        .plugin(BincodePlugin)
        .external_packages(std::slice::from_ref(&serde))
        .generate(&reflect!(Order).unwrap())
        .unwrap();
    SwiftInstaller::new("Invoices", root.join("Invoices"))
        .plugin(BincodePlugin)
        .external_packages(&[serde])
        .generate(&reflect!(Invoice).unwrap())
        .unwrap();

    let app = root.join("App");
    std::fs::create_dir_all(app.join("Sources/App")).unwrap();
    std::fs::write(
        app.join("Package.swift"),
        indoc::indoc! {r#"
            // swift-tools-version: 5.8
            import PackageDescription

            let package = Package(
                name: "App",
                dependencies: [
                    .package(path: "../Orders"),
                    .package(path: "../Invoices"),
                ],
                targets: [
                    .executableTarget(
                        name: "App",
                        dependencies: [
                            .product(name: "Orders", package: "Orders"),
                            .product(name: "Invoices", package: "Invoices"),
                        ]
                    ),
                ]
            )
        "#},
    )
    .unwrap();
    std::fs::write(
        app.join("Sources/App/main.swift"),
        indoc::indoc! {r"
            import Invoices
            import Orders

            let bytes = try Order(id: 1).bincodeSerialize()
                + Invoice(total: 2).bincodeSerialize()
            print(bytes)
        "},
    )
    .unwrap();

    let status = Command::new("swift")
        .current_dir(&app)
        .args(["build", "--disable-index-store"])
        .status()
        .unwrap();
    assert!(status.success());
}

/// An app that depends on the generated package's library product can import
/// a namespace module that the root module depends on, and name a type from
/// it (#421).
#[test]
fn test_that_an_app_can_import_a_namespace_module_of_the_product() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    struct Presence {
        online: bool,
    }

    #[derive(Facet)]
    struct Session {
        presence: Presence,
    }

    let dir = tempdir().unwrap();
    let root = dir.path();

    SwiftInstaller::new("Example", root.join("Example"))
        .plugin(BincodePlugin)
        .generate(&reflect!(Session).unwrap())
        .unwrap();

    let app = root.join("App");
    std::fs::create_dir_all(app.join("Sources/App")).unwrap();
    std::fs::write(
        app.join("Package.swift"),
        indoc::indoc! {r#"
            // swift-tools-version: 5.8
            import PackageDescription

            let package = Package(
                name: "App",
                dependencies: [
                    .package(path: "../Example"),
                ],
                targets: [
                    .executableTarget(
                        name: "App",
                        dependencies: [
                            .product(name: "Example", package: "Example"),
                        ]
                    ),
                ]
            )
        "#},
    )
    .unwrap();
    std::fs::write(
        app.join("Sources/App/main.swift"),
        indoc::indoc! {r"
            import Kit

            let presence: Kit.Presence = Presence(online: true)
            print(try presence.bincodeSerialize())
        "},
    )
    .unwrap();

    let status = Command::new("swift")
        .current_dir(&app)
        .args(["build", "--disable-index-store"])
        .status()
        .unwrap();
    assert!(status.success());
}

/// A plugin that writes a doc with a separator through [`swift::write_doc`],
/// as a plugin hook can do. If `fenced` is true, the doc is a fenced code
/// block.
///
/// [`swift::write_doc`]: facet_generate::generation::swift::write_doc
#[derive(Debug)]
struct SeparatorDocPlugin {
    separator: &'static str,
    fenced: bool,
}

impl EmitterPlugin<SwiftLang> for SeparatorDocPlugin {
    fn module_footer(
        &self,
        w: &mut dyn facet_generate::generation::indent::IndentWrite,
        _config: &CodeGeneratorConfig,
    ) -> std::io::Result<()> {
        let separator = self.separator;
        let lines = vec![
            format!("{separator}A doc that a plugin writes,"),
            format!("with a separator{separator}in it."),
        ];
        writeln!(w)?;
        facet_generate::generation::swift::write_doc(w, &fence(lines, self.fenced))?;
        writeln!(w, "public enum PluginDoc {{}}")
    }
}

/// Builds code whose docs hold `separator`, in each place where the Swift
/// generator writes a doc. If `fenced` is true, each of these docs is a
/// fenced code block.
fn docs_with_separator_build(separator: &'static str, fenced: bool) {
    /// A struct~with a separator.
    #[derive(Facet)]
    struct Documented {
        /// A field~with a separator.
        field: String,
        shape: Shape,
        mark: Mark,
    }

    /// An enum~with a separator.
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Shape {
        Unit,
        /// A variant~with a separator.
        Circle(f64),
        Square {
            /// A parameter on one line~with a separator.
            side: f64,
        },
        /// A variant with parameters~and a separator.
        Rectangle {
            /// A parameter on two lines,
            /// with a separator~in it.
            width: f64,
            height: f64,
        },
    }

    /// An enum of unit variants~with a separator.
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Mark {
        /// A unit variant~with a separator.
        First,
        Second,
    }

    let mut registry = reflect!(Documented).unwrap();
    assert_eq!(put_separator(&mut registry, separator, fenced), 9);

    assert_installed_package_compiles(&registry, SeparatorDocPlugin { separator, fenced });
}

/// Swift ends a `///` comment at a carriage return (CR), as at a line feed.
/// Thus the generator must not write this character in a doc (#444).
#[test]
fn test_that_swift_docs_with_a_carriage_return_compile() {
    docs_with_separator_build("\r", false);
}

/// The generator writes each line of a paragraph on its own `///` line, but
/// it writes a line of a fenced code block as it is. Thus a line feed (LF)
/// in a line of a code block must not end the `///` comment (#444).
#[test]
fn test_that_swift_docs_with_a_line_feed_in_a_code_block_compile() {
    docs_with_separator_build("\n", true);
}

/// A CR LF in a line of a fenced code block must not end the `///` comment
/// (#444).
#[test]
fn test_that_swift_docs_with_a_crlf_in_a_code_block_compile() {
    docs_with_separator_build("\r\n", true);
}

/// Swift does not end a `///` comment at NEXT LINE (U+0085), LINE SEPARATOR
/// (U+2028) or PARAGRAPH SEPARATOR (U+2029). Thus a doc with these characters
/// builds.
#[test]
fn test_that_swift_docs_with_other_unicode_line_breaks_compile() {
    for separator in ["\u{85}", "\u{2028}", "\u{2029}"] {
        docs_with_separator_build(separator, false);
    }
}

// ---------------------------------------------------------------------------
// `Sendable` (#120)
// ---------------------------------------------------------------------------

/// Generates `registry` as a Swift package with each serialization plugin, and
/// adds `check` to the root (`Example`) target. Then builds the package in the
/// Swift 6 language mode, in which a data race is an error.
fn assert_installed_package_compiles_in_swift_6_mode(registry: &Registry, check: &str) {
    let failed: Vec<_> = ["bincode", "json"]
        .into_iter()
        .filter(|plugin| {
            !installed_package_compiles_in_swift_6_mode(registry, check, |installer| {
                let installer = installer.platforms(&[MACOS_15.to_string()]);
                match *plugin {
                    "bincode" => installer.plugin(BincodePlugin),
                    _ => installer.plugin(JsonPlugin),
                }
            })
        })
        .collect();
    assert!(failed.is_empty(), "does not build with: {failed:?}");
}

/// Generates `registry` with the installer that `configure` returns, adds
/// `check` to the root (`Example`) target, and builds the package in the Swift 6
/// language mode. Returns `true` if the build succeeds.
fn installed_package_compiles_in_swift_6_mode(
    registry: &Registry,
    check: &str,
    configure: impl FnOnce(SwiftInstaller) -> SwiftInstaller,
) -> bool {
    let dir = tempdir().unwrap();
    configure(SwiftInstaller::new("Example", dir.path()))
        .generate(registry)
        .unwrap();

    // The tools version selects the language mode.
    let manifest_path = dir.path().join("Package.swift");
    let manifest = std::fs::read_to_string(&manifest_path).unwrap();
    let (tools_version, rest) = manifest.split_once('\n').unwrap();
    assert!(
        tools_version.starts_with("// swift-tools-version:"),
        "{manifest}"
    );
    std::fs::write(
        &manifest_path,
        format!("// swift-tools-version: 6.0\n{rest}"),
    )
    .unwrap();

    std::fs::write(dir.path().join("Sources/Example/Check.swift"), check).unwrap();

    Command::new("swift")
        .current_dir(dir.path())
        .args(["build", "--disable-index-store"])
        .status()
        .unwrap()
        .success()
}

/// Each generated type is `Sendable`, whatever its fields hold.
///
/// Region-based isolation accepts some values that are not `Sendable`, so the
/// check requires the conformance itself, through a generic function.
#[test]
fn test_that_generated_swift_types_are_sendable() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    pub struct Child {
        pub name: String,
    }

    #[derive(Facet)]
    #[repr(C)]
    pub enum Shape {
        Empty,
        Circle(u32),
        Line { from: (i32, i32), to: (i32, i32) },
    }

    #[derive(Facet)]
    #[allow(
        clippy::use_self,
        reason = "A fixture names its own type, as user code does."
    )]
    pub struct Node {
        pub id: u32,
        pub next: Option<Box<Node>>,
    }

    #[derive(Facet)]
    pub struct Wide {
        pub signed: i128,
        pub unsigned: u128,
    }

    #[derive(Facet)]
    pub struct Collections {
        pub shapes: BTreeMap<String, Shape>,
        pub tags: std::collections::BTreeSet<String>,
    }

    #[derive(Facet)]
    pub struct App {
        pub pair: (String, i32),
        pub nothing: (),
        pub shape: Shape,
        pub node: Node,
        pub wide: Wide,
        pub collections: Collections,
        pub child: Child,
    }

    let check = r"
import Kit

func requireSendable<T: Sendable>(_: T.Type) {}

func check() {
    requireSendable(App.self)
    requireSendable(Shape.self)
    requireSendable(Node.self)
    requireSendable(Wide.self)
    requireSendable(Collections.self)
    requireSendable(Kit.Child.self)
}
";
    assert_installed_package_compiles_in_swift_6_mode(&reflect!(App).unwrap(), check);
}

/// A generated value can go to an actor, and come back from it to another
/// isolation.
#[test]
fn test_that_generated_swift_values_cross_an_isolation_boundary() {
    #[derive(Facet)]
    #[repr(C)]
    pub enum Shape {
        Empty,
        Circle(u32),
    }

    #[derive(Facet)]
    pub struct App {
        pub shape: Shape,
    }

    let check = r"
actor Store {
    var app: App

    init(app: App) {
        self.app = app
    }

    func current() -> App {
        app
    }

    func replace(_ app: App) {
        self.app = app
    }
}

@MainActor
final class Screen {
    var app: App

    init(app: App) {
        self.app = app
    }

    func save(to store: Store) async {
        await store.replace(app)
    }

    func load(from store: Store) async {
        app = await store.current()
    }
}
";
    assert_installed_package_compiles_in_swift_6_mode(&reflect!(App).unwrap(), check);
}

/// A type named `Sendable` shadows `Swift.Sendable` for the whole module, and
/// for a module that imports it. Each generated type still conforms to
/// `Swift.Sendable`.
#[test]
fn test_that_swift_types_beside_a_type_named_sendable_are_sendable() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    pub struct Sendable {
        pub on: bool,
    }

    #[derive(Facet)]
    pub struct App {
        pub sendable: Sendable,
    }

    let check = r"
import Kit

func requireSendable<T: Swift.Sendable>(_: T.Type) {}

func check() {
    requireSendable(App.self)
    requireSendable(Kit.Sendable.self)
}
";
    assert_installed_package_compiles_in_swift_6_mode(&reflect!(App).unwrap(), check);
}

// ---------------------------------------------------------------------------
// Conformances with no plugin (#237)
// ---------------------------------------------------------------------------

/// With no plugin, a generated type is a map key and a set element, it is
/// compared with `==`, and it is `Sendable`.
///
/// `Segment` and `Path` hold native tuples, so they are not `Hashable`, and
/// their `==` is written by the emitter.
#[test]
fn test_that_swift_types_conform_with_no_plugin() {
    use std::collections::BTreeSet;

    #[derive(Facet, PartialEq, Eq, PartialOrd, Ord)]
    #[facet(fg::namespace = "kit")]
    pub struct Child {
        pub name: String,
    }

    #[derive(Facet, PartialEq, Eq, PartialOrd, Ord)]
    pub struct Point {
        pub x: i32,
        pub child: Child,
    }

    #[derive(Facet, PartialEq, Eq, PartialOrd, Ord)]
    #[repr(C)]
    pub enum Shape {
        Empty,
        Circle(u32),
        At { point: Point },
    }

    #[derive(Facet)]
    pub struct Segment {
        pub name: String,
        pub ends: (i32, i32),
    }

    #[derive(Facet)]
    #[repr(C)]
    pub enum Path {
        Empty,
        Step((i32, i32)),
        Line { from: (i32, i32), to: (i32, i32) },
    }

    #[derive(Facet)]
    pub struct App {
        pub by_point: BTreeMap<Point, String>,
        pub by_shape: BTreeMap<Shape, String>,
        pub by_child: BTreeMap<Child, String>,
        pub points: BTreeSet<Point>,
        pub shapes: BTreeSet<Shape>,
        pub children: BTreeSet<Child>,
        pub segment: Segment,
        pub path: Path,
    }

    let check = r"
import Kit

func requireHashable<T: Hashable>(_: T.Type) {}
func requireEquatable<T: Equatable>(_: T.Type) {}
func requireSendable<T: Sendable>(_: T.Type) {}

func check(left: App, right: App) -> Bool {
    requireHashable(Point.self)
    requireHashable(Shape.self)
    requireHashable(Kit.Child.self)

    requireEquatable(App.self)
    requireEquatable(Segment.self)
    requireEquatable(Path.self)

    requireSendable(App.self)
    requireSendable(Point.self)
    requireSendable(Shape.self)
    requireSendable(Segment.self)
    requireSendable(Path.self)
    requireSendable(Kit.Child.self)

    return left == right
        && left.segment == right.segment
        && left.path == right.path
}
";
    assert!(
        installed_package_compiles_in_swift_6_mode(&reflect!(App).unwrap(), check, |installer| {
            installer
        }),
        "does not build with no plugin"
    );
}

// ---------------------------------------------------------------------------
// 128-bit integers of the standard library (#487)
// ---------------------------------------------------------------------------

/// The first version of macOS that has the 128-bit integers of the Swift
/// standard library, for [`SwiftInstaller::platforms`].
const MACOS_15: &str = r#".macOS("15.0")"#;

/// Generates `registry` as a Swift package with the plugin named `plugin`
/// (`bincode`, `json` or `none`) and the deployment target `platform`, then
/// builds it. Returns the errors of the compiler if the build fails.
fn build_installed_package_for(
    registry: &Registry,
    plugin: &str,
    platform: &str,
) -> Result<(), String> {
    let dir = tempdir().unwrap();
    let installer = SwiftInstaller::new("Example", dir.path()).platforms(&[platform.to_string()]);
    match plugin {
        "bincode" => installer.plugin(BincodePlugin),
        "json" => installer.plugin(JsonPlugin),
        _ => installer,
    }
    .generate(registry)
    .unwrap();

    let output = Command::new("swift")
        .current_dir(dir.path())
        .args(["build", "--disable-index-store"])
        .output()
        .unwrap();
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
}

/// A package with no 128-bit field builds for a system that is older than the
/// 128-bit integers of the standard library.
///
/// On Linux there are no deployment targets, so the test can only fail on
/// macOS.
#[test]
fn test_that_a_swift_package_without_128_bit_fields_builds_for_an_old_system() {
    #[derive(Facet)]
    pub struct App {
        pub id: u64,
        pub names: BTreeMap<i64, String>,
    }

    let registry = reflect!(App).unwrap();
    for plugin in ["bincode", "json", "none"] {
        build_installed_package_for(&registry, plugin, ".macOS(.v11)")
            .unwrap_or_else(|errors| panic!("does not build with {plugin}:\n{errors}"));
    }
}

/// A package with a 128-bit field needs a system that has the 128-bit integers
/// of the standard library. For an older system, the error names the type and
/// the version.
#[cfg(target_os = "macos")]
#[test]
fn test_that_a_swift_package_with_128_bit_fields_needs_a_new_system() {
    #[derive(Facet)]
    pub struct App {
        pub signed: i128,
        pub unsigned: u128,
    }

    let registry = reflect!(App).unwrap();
    for plugin in ["bincode", "json", "none"] {
        build_installed_package_for(&registry, plugin, MACOS_15)
            .unwrap_or_else(|errors| panic!("does not build with {plugin}:\n{errors}"));

        let errors = build_installed_package_for(&registry, plugin, ".macOS(.v11)")
            .expect_err(&format!("builds for macOS 11 with {plugin}"));
        for name in ["Int128", "UInt128"] {
            let error = format!("'{name}' is only available in macOS 15.0 or newer");
            assert!(errors.contains(&error), "{plugin}: {error}\n{errors}");
        }
    }
}

/// Types named `Int128` and `UInt128` shadow those of the standard library, in
/// their module and in a module that imports it. Each 128-bit field still has
/// the type of the standard library.
#[test]
fn test_that_swift_code_with_types_named_like_128_bit_integers_compiles() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    pub struct Int128 {
        pub value: i128,
    }

    #[derive(Facet)]
    pub struct UInt128 {
        pub value: u128,
    }

    #[derive(Facet)]
    pub struct App {
        pub signed: i128,
        pub unsigned: Vec<u128>,
        pub by_signed: BTreeMap<i128, u128>,
        pub own_signed: Int128,
        pub own_unsigned: UInt128,
    }

    let registry = reflect!(App).unwrap();
    for plugin in ["bincode", "json", "none"] {
        build_installed_package_for(&registry, plugin, MACOS_15)
            .unwrap_or_else(|errors| panic!("does not build with {plugin}:\n{errors}"));
    }
}
