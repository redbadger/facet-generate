//! Compilation test for Kotlin code generation.
//!
//! This integration test verifies that the Kotlin code we generate is
//! **syntactically and type-correct** by actually compiling it with
//! `gradle build`. It does *not* run the generated code — see
//! `kotlin_runtime.rs` (if present) for end-to-end round-trip tests.
//!
//! # How it works
//!
//! Every test builds a [`Registry`] from a fixture in [`common`] and hands it
//! to [`assert_generated_code_compiles`], which
//!
//! 1. runs the full [`Installer`](facet_generate::generation::kotlin::Installer)
//!    pipeline into a temporary directory, producing `.kt` source files and a
//!    `build.gradle.kts` manifest,
//! 2. rearranges that output into a shape Gradle can build (see
//!    [`move_sources_into_gradle_source_set`] and [`pin_jvm_target`]),
//! 3. invokes `gradle build`, asserting both a zero exit code and that
//!    `compileKotlin` actually had sources to compile.
//!
//! The test is gated on `#[cfg(feature = "kotlin")]` so it only runs when the
//! Kotlin/Gradle toolchain is available.

#![cfg(feature = "kotlin")]

use std::{path::Path, process::Command};

use facet::Facet;
use facet_generate::{
    self as fg, Registry,
    generation::{
        CodeGeneratorConfig,
        bincode::BincodePlugin,
        code::{Code, code},
        indent,
        json::JsonPlugin,
        kotlin::{self, Kotlin},
        plugin::{EmitterPlugin, Item, ModuleView},
    },
    reflect,
};
use tempfile::tempdir;

pub mod common;

fn gradle_command() -> Command {
    Command::new("gradle")
}

/// Which encoding plugin the generated Gradle project is installed with.
///
/// Without a plugin the installer ships no runtime sources, so `Plain` suits
/// only a fixture with nothing the emitter renders as a runtime type (such as
/// `Bytes`, #130).
#[derive(Clone, Copy, Debug)]
enum Encoding {
    Plain,
    Bincode,
    Json,
    /// Bincode and JSON on one module.
    Both,
}

/// The installer writes the package tree at the project root, but Gradle's
/// Kotlin source set is `src/main/kotlin`, so `gradle build` would find no
/// sources. Move everything except the manifest there.
fn move_sources_into_gradle_source_set(dir: &Path) {
    let source_set = dir.join("src").join("main").join("kotlin");
    std::fs::create_dir_all(&source_set).unwrap();
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name == "src" || name == "build.gradle.kts" {
            continue;
        }
        std::fs::rename(entry.path(), source_set.join(&name)).unwrap();
    }
}

/// Pin both the Java and the Kotlin JVM target so the build does not fail with
/// "Inconsistent JVM-target compatibility" on a JDK newer than the one the
/// Kotlin compiler supports.
fn pin_jvm_target(dir: &Path) {
    let manifest = dir.join("build.gradle.kts");
    let mut contents = std::fs::read_to_string(&manifest).unwrap();
    contents.push_str(
        r"
java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}
",
    );
    std::fs::write(&manifest, contents).unwrap();
}

/// Generate `registry` for `encoding` into a throwaway Gradle project and
/// compile it, asserting that `compileKotlin` ran and succeeded.
fn assert_generated_code_compiles(registry: &Registry, encoding: Encoding) {
    assert_generated_code_compiles_in("com.example.testing", registry, encoding);
}

/// [`assert_generated_code_compiles`] for a registry generated into package
/// `package`.
fn assert_generated_code_compiles_in(package: &str, registry: &Registry, encoding: Encoding) {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("testing");

    let installer = kotlin::Installer::new(package, &dir);
    let installer = match encoding {
        Encoding::Bincode => installer.plugin(BincodePlugin),
        Encoding::Json => installer.plugin(JsonPlugin),
        Encoding::Both => installer.plugin(BincodePlugin).plugin(JsonPlugin),
        Encoding::Plain => installer,
    };
    installer.generate(registry).unwrap();

    assert_gradle_project_compiles(&dir, &format!("{encoding:?}"));
}

/// Rearrange the project that an installer wrote into `dir` and compile it
/// with Gradle, asserting that `compileKotlin` ran and succeeded. `what`
/// names the project in a failure message.
fn assert_gradle_project_compiles(dir: &Path, what: &str) {
    move_sources_into_gradle_source_set(dir);
    pin_jvm_target(dir);

    let output = gradle_command()
        .args(["--configuration-cache", "build"])
        .current_dir(dir)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        output.status.success(),
        "gradle build failed for {what}\n{stdout}\n{stderr}"
    );
    // A bare `> Task :compileKotlin` line means the task ran with sources;
    // `NO-SOURCE` (or no line at all) means the generated code was never
    // compiled, which would make the whole test vacuous. Match on whole lines
    // rather than a `"...\n"` substring: Gradle terminates its lines with
    // `\r\n` on Windows, which no `\n`-suffixed needle can ever match.
    assert!(
        stdout
            .lines()
            .any(|line| line.trim_end() == "> Task :compileKotlin"),
        "gradle did not compile any Kotlin sources for {what}\n{stdout}"
    );
}

/// The main fixture — the full [`SerdeData`](common::SerdeData) tree of
/// primitives, containers, tuples, maps and recursive enums.
///
/// Under each encoding and both together, where each plugin writes its own
/// helpers for 128-bit integers. Bincode did not compile it (#127): 128-bit
/// integers, declared as `BigInteger`, were serialized as the runtime's
/// `Int128`/`UInt128`; a `char`, declared as `String`, as a Kotlin `Char`; and
/// a fixed-size array such as `[u32; 2]`, alone or as the key of a
/// `BTreeMap<_, ()>`, through the `List<T>` helper without its
/// `serializeElement` argument.
#[test]
fn test_that_kotlin_code_compiles() {
    let registry = common::get_registry();
    for encoding in [Encoding::Bincode, Encoding::Json, Encoding::Both] {
        assert_generated_code_compiles(&registry, encoding);
    }
}

/// Field and variant names that collide with Kotlin hard keywords must be
/// escaped with backticks; soft keywords (`import`, `value`, `field0`) must
/// not be.
#[test]
fn test_that_kotlin_code_with_keyword_names_compiles() {
    let registry = common::get_keyword_registry();
    for encoding in [Encoding::Bincode, Encoding::Json] {
        assert_generated_code_compiles(&registry, encoding);
    }
}

/// A type named `Set` shadows `kotlin.collections.Set` for the whole package,
/// so every `Set<T>` the emitter and the bincode plugin write must be
/// qualified while the `data class Set` keeps its name.
///
/// The fixture's `Set.value` is a `#[facet(fg::bytes)]` field, so this also
/// covers `Bytes` being resolvable (and serializable) under each encoding and
/// both together, where Bincode's `Bytes` import hid JSON's alias (#204).
#[test]
fn test_that_kotlin_code_shadowing_builtin_names_compiles() {
    let registry = common::get_shadowing_registry();
    for encoding in [Encoding::Bincode, Encoding::Json, Encoding::Both] {
        assert_generated_code_compiles(&registry, encoding);
    }
}

/// Types referencing enums and structs in other namespaces, including a type
/// in one named namespace referencing another, one referencing ROOT types
/// directly and nested in generics, and types that inherit a namespace.
#[test]
fn test_that_kotlin_code_with_types_from_other_namespaces_compiles() {
    for registry in [
        common::across_namespaces::get_registry(),
        common::across_namespaces::get_sibling_registry(),
        common::across_namespaces::to_root::get_registry(),
        common::across_namespaces::inherited::get_registry(),
    ] {
        for encoding in [Encoding::Bincode, Encoding::Json] {
            assert_generated_code_compiles(&registry, encoding);
        }
    }
}

/// A root package whose last segment is also a namespace (`com.kv` and `kv`):
/// the root module's references into `kv` are to `com.kv.kv`, not to the root
/// module itself, while `kv`'s own references and its references to ROOT
/// stay where they were (#164).
#[test]
fn test_that_kotlin_code_compiles_when_the_package_ends_in_a_namespace() {
    let registry = common::across_namespaces::to_root::get_registry();
    for encoding in [Encoding::Bincode, Encoding::Json] {
        assert_generated_code_compiles_in("com.kv", &registry, encoding);
    }
}

/// Tuples of four to twelve elements, bare and nested in tuples, lists,
/// options, maps and enum variants, are the runtime's `Tuple4` to `Tuple12`
/// with each plugin and with both on one module (#129). They were written as
/// an `NTupleN` that nothing declared: `Unresolved reference 'NTuple4'.`
#[test]
fn test_that_kotlin_code_with_wide_tuples_compiles() {
    let registry = common::get_wide_tuples_registry();
    for encoding in [Encoding::Bincode, Encoding::Json, Encoding::Both] {
        assert_generated_code_compiles(&registry, encoding);
    }
}

/// A tuple nested in a tuple, two tuples in one type, and a tuple inside a
/// list, an option, a map, a `[T; N]` and an enum variant, compile with each
/// plugin and with both on one module.
#[test]
fn test_that_kotlin_code_with_nested_tuples_compiles() {
    let registry = common::tuples::get_registry();
    for encoding in [Encoding::Bincode, Encoding::Json, Encoding::Both] {
        assert_generated_code_compiles(&registry, encoding);
    }
}

/// A `Uuid` field compiles with no plugin, as with each plugin (#191). Only
/// the Bincode plugin imported `java.util.UUID`, so with none it was missing:
/// "Unresolved reference 'UUID'."
#[test]
fn test_that_kotlin_code_with_a_uuid_compiles() {
    let registry = common::get_uuid_registry();
    for encoding in [Encoding::Plain, Encoding::Bincode, Encoding::Json] {
        assert_generated_code_compiles(&registry, encoding);
    }
}

/// A `Uuid` field compiles with Bincode and JSON on one module (#204).
/// Bincode's `import java.util.UUID` hid JSON's annotated `UUID` alias:
/// "Serializer has not been found for type 'UUID'."
#[test]
fn test_that_kotlin_code_with_a_uuid_compiles_with_both_plugins() {
    assert_generated_code_compiles(&common::get_uuid_registry(), Encoding::Both);
}

/// Variants and fields renamed with a hyphen or a space compile with each
/// plugin and with both (#233). The variant was written verbatim as a class
/// or an uppercased constant: `ON-HOLD`, which kotlinc rejects with
/// "Expecting ';' after the last enum entry".
#[test]
fn test_that_kotlin_code_with_renames_that_are_not_identifiers_compiles() {
    let registry = common::renames::get_registry();
    for encoding in [Encoding::Bincode, Encoding::Json, Encoding::Both] {
        assert_generated_code_compiles(&registry, encoding);
    }
}

/// Wire names with control characters compile with the JSON plugin (#223).
/// `@SerialName` writes each control character as a `\uXXXX` escape.
#[test]
fn test_that_kotlin_code_with_control_characters_in_renames_compiles() {
    let registry = common::renames::get_control_character_registry();
    assert_generated_code_compiles(&registry, Encoding::Json);
}

/// One-element tuples, bare and inside a list, an option, a tuple, a map and
/// enum variants, compile with each plugin and with both (#236). Bincode read
/// one into a stray `val value` and assigned the property the result of
/// `increase_container_depth()`: "Argument type mismatch: actual type is
/// `Unit`, but `UByte` was expected."
#[test]
fn test_that_kotlin_code_with_one_element_tuples_compiles() {
    let registry = common::single_tuples::get_registry();
    for encoding in [Encoding::Bincode, Encoding::Json, Encoding::Both] {
        assert_generated_code_compiles(&registry, encoding);
    }
}

/// The class of a variant named like its enum takes a trailing underscore.
/// Without it, `kotlinc` rejects the class, because it hides the sealed
/// interface that it implements (#303).
#[test]
fn test_that_kotlin_code_with_a_variant_named_like_its_enum_compiles() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Effect {
        Effect(u32),
        Other(String),
    }

    let registry = reflect!(Effect).unwrap();
    for encoding in [Encoding::Plain, Encoding::Bincode, Encoding::Json] {
        assert_generated_code_compiles(&registry, encoding);
    }
}

/// A plugin with an item in its own file, which imports `Bytes` as the module
/// does.
#[derive(Debug)]
struct BytesHandlerPlugin;

impl EmitterPlugin<Kotlin> for BytesHandlerPlugin {
    fn module_items(&self, _module: &ModuleView) -> std::io::Result<Vec<Item>> {
        let handler = code! { class Handler(val data: Bytes) };
        Ok(vec![
            Item::class("Handler", handler).in_own_file(["import com.novi.serde.Bytes"]),
        ])
    }
}

/// An item file that imports a name the module also imports compiles:
/// the header has one import of `Bytes`, not two (#135).
#[test]
fn test_that_kotlin_item_file_with_its_own_imports_compiles() {
    #[derive(Facet)]
    struct Payload {
        #[facet(fg::bytes)]
        data: Vec<u8>,
    }

    let registry = reflect!(Payload).unwrap();

    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("testing");
    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(BincodePlugin)
        .plugin(BytesHandlerPlugin)
        .generate(&registry)
        .unwrap();

    assert_gradle_project_compiles(&dir, "an item file with its own imports");
}

/// A plugin that serializes, in the root module, a value of each format of
/// [`common::plugin_formats::formats`], and declares the formats with
/// `references` (#425).
#[derive(Debug)]
struct UsesFormatsPlugin;

impl EmitterPlugin<Kotlin> for UsesFormatsPlugin {
    fn references(
        &self,
        config: &CodeGeneratorConfig,
    ) -> Vec<facet_generate::reflection::format::Format> {
        if config.generates(&common::plugin_formats::app()) {
            common::plugin_formats::formats()
        } else {
            vec![]
        }
    }

    fn module_items(&self, module: &ModuleView) -> std::io::Result<Vec<Item>> {
        let config = module.config();
        if !config.generates(&common::plugin_formats::app()) {
            return Ok(vec![]);
        }
        common::plugin_formats::formats()
            .into_iter()
            .enumerate()
            .map(|(index, mut format)| {
                kotlin::requalify_format(config, &mut format);
                let ty = kotlin::render_type(&format, config);
                let code = Code::from_writer(|w| {
                    write!(
                        w,
                        "fun serializeDeclared{index}(value: {ty}, serializer: Serializer) "
                    )?;
                    indent::block(w, |w| {
                        facet_generate::generation::bincode::kotlin::write_serialize_value(
                            w, "value", &format, config,
                        )
                    })
                })?;
                Ok(Item::function(format!("serializeDeclared{index}"), code))
            })
            .collect()
    }
}

/// The code of a plugin that uses formats that no type of its module uses
/// compiles, if the plugin declares the formats (#425).
#[test]
fn test_that_kotlin_code_using_a_plugin_s_references_compiles() {
    let registry = common::plugin_formats::get_registry();

    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("testing");
    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(BincodePlugin)
        .plugin(UsesFormatsPlugin)
        .generate(&registry)
        .unwrap();

    assert_gradle_project_compiles(&dir, "a plugin that uses formats");
}

/// A version with `"`, `$` and `\` builds: `build.gradle.kts` escapes it in
/// each Kotlin string literal that holds it (#333). The group is the Kotlin
/// package of the sources, so it cannot hold these characters.
#[test]
fn test_that_a_version_with_special_characters_builds() {
    let registry = common::get_registry();

    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("testing");
    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(BincodePlugin)
        .version("1.0\"$x\\y")
        .generate(&registry)
        .unwrap();

    assert_gradle_project_compiles(&dir, "a version with special characters");
}
