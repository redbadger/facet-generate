//! Tests for the TypeScript installer's namespace collision check (#153) and
//! for two names that become one identifier (#308): every rejected registry
//! fails to type-check, or loses a module, when generated without the check,
//! and every allowed one type-checks.

use std::sync::LazyLock;

use facet::Facet;

use crate as fg;
use crate::{
    Registry,
    generation::{
        CodeGeneratorConfig, ExternalPackage, GenerationError, PackageLocation,
        bincode::BincodePlugin,
        code::Code,
        json::JsonPlugin,
        plugin::{EmitterPlugin, Item, ModuleView},
        typescript::{TypeScript, installer::Installer},
    },
    reflect,
    reflection::format::{Format, QualifiedTypeName},
};

/// The error generating `registry` fails with, after checking that nothing
/// was written.
fn rejection(package: &str, registry: &Registry) -> String {
    rejection_with(package, registry, &[])
}

/// [`rejection`], with `external_packages` provided by external packages.
fn rejection_with(
    package: &str,
    registry: &Registry,
    external_packages: &[ExternalPackage],
) -> String {
    let dir = tempfile::tempdir().unwrap();
    let error = Installer::new(package, dir.path())
        .plugin(BincodePlugin)
        .external_packages(external_packages)
        .generate(registry)
        .unwrap_err();
    assert!(
        std::fs::read_dir(dir.path()).unwrap().next().is_none(),
        "nothing is written"
    );
    let GenerationError::Invalid(error) = error else {
        panic!("expected an invalid-input error, got {error:?}");
    };
    error
}

fn generates(package: &str, registry: &Registry) {
    let dir = tempfile::tempdir().unwrap();
    Installer::new(package, dir.path())
        .plugin(BincodePlugin)
        .generate(registry)
        .unwrap();
}

/// "TS2440: Import declaration conflicts with local declaration of 'Kv'".
#[test]
fn rejects_a_root_type_named_like_a_namespace() {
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

    assert_eq!(
        rejection("Example", &reflect!(App).unwrap()),
        "TypeScript: namespace \"kv\" is imported as `Kv` in `Example.ts`, the same as type `Kv` \
         in the root namespace. Rename the type with `#[facet(rename = \"...\")]` or choose a \
         different namespace"
    );
}

/// A sibling namespace's import conflicts with a declaration the same way
/// (TS2440).
#[test]
fn rejects_a_type_named_like_a_namespace_its_module_imports() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kv")]
    struct Get {
        key: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "other")]
    struct Kv {
        get: Get,
    }

    #[derive(Facet)]
    struct App {
        kv: Kv,
    }

    assert_eq!(
        rejection("Example", &reflect!(App).unwrap()),
        "TypeScript: namespace \"kv\" is imported as `Kv` in `other.ts`, the same as type `Kv` \
         in namespace \"other\". Rename the type with `#[facet(rename = \"...\")]` or choose a \
         different namespace"
    );
}

/// A namespaced module imports the root package's module to reach ROOT
/// types, which a type of its own named like the package conflicts with
/// (TS2440).
#[test]
fn rejects_a_type_named_like_the_root_package() {
    #[derive(Facet)]
    #[facet(fg::namespace)]
    struct Leaf {
        n: u32,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "shared")]
    struct Example {
        leaf: Leaf,
    }

    assert_eq!(
        rejection("Example", &reflect!(Example).unwrap()),
        "TypeScript: the root package \"Example\" is imported as `Example` in `shared.ts`, the \
         same as type `Example` in namespace \"shared\". Rename the type with \
         `#[facet(rename = \"...\")]` or choose a different package name"
    );
}

/// `import * as MyNs` is written once, for `my_ns`, so `MyNs.B` does not
/// exist (TS2694).
#[test]
fn rejects_namespaces_imported_under_the_same_name() {
    #[derive(Facet)]
    #[facet(fg::namespace = "my_ns")]
    struct A {
        x: u32,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "MyNs")]
    struct B {
        y: u32,
    }

    #[derive(Facet)]
    struct Root {
        a: A,
        b: B,
    }

    assert_eq!(
        rejection("Example", &reflect!(Root).unwrap()),
        "TypeScript: namespace \"my_ns\" is imported as `MyNs` in `Example.ts`, the same as \
         namespace \"MyNs\". Choose a different namespace"
    );
}

/// `app.ts` and `App.ts` are one file on a case-insensitive file system, so
/// one module would be lost there.
#[test]
fn rejects_a_namespace_whose_file_differs_from_the_root_package_only_in_case() {
    #[derive(Facet)]
    #[facet(fg::namespace = "app")]
    struct Inner {
        x: u32,
    }

    #[derive(Facet)]
    struct Outer {
        inner: Inner,
    }

    assert_eq!(
        rejection("App", &reflect!(Outer).unwrap()),
        "TypeScript: namespace \"app\" is written to `app.ts`, the same as the root package \
         \"App\", whose `App.ts` is the same file on a case-insensitive file system. Choose a \
         different namespace or package name"
    );
}

/// "TS1261: Already included file name 'kv.ts' differs from file name
/// 'Kv.ts' only in casing".
#[test]
fn rejects_namespaces_whose_files_differ_only_in_case() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kv")]
    struct A {
        x: u32,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "Kv")]
    struct B {
        y: u32,
    }

    #[derive(Facet)]
    struct Root {
        a: A,
        b: B,
    }

    assert_eq!(
        rejection("Example", &reflect!(Root).unwrap()),
        "TypeScript: namespace \"kv\" is written to `kv.ts`, the same as namespace \"Kv\", whose \
         `Kv.ts` is the same file on a case-insensitive file system. Choose a different namespace"
    );
}

/// `deserializeMap` constructs the global, which the import shadows:
/// "TS2351: This expression is not constructable".
#[test]
fn rejects_a_namespace_named_like_a_global_the_module_constructs() {
    #[derive(Facet)]
    #[facet(fg::namespace = "map")]
    struct Thing {
        x: u32,
    }

    #[derive(Facet)]
    struct App {
        thing: Thing,
        m: std::collections::HashMap<String, u32>,
    }

    assert_eq!(
        rejection("Example", &reflect!(App).unwrap()),
        "TypeScript: namespace \"map\" is imported as `Map` in `Example.ts`, the same as the \
         global `Map`, which `Example.ts` constructs, so `new Map(...)` would find the namespace \
         instead. Choose a different namespace"
    );
}

/// An enum's `deserialize` function throws `new Error(...)` (TS2351).
#[test]
fn rejects_a_namespace_named_like_a_global_an_enum_constructs() {
    #[derive(Facet)]
    #[facet(fg::namespace = "error")]
    struct Thing {
        x: u32,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Choice {
        A,
        B(u32),
    }

    #[derive(Facet)]
    struct App {
        thing: Thing,
        choice: Choice,
    }

    assert_eq!(
        rejection("Example", &reflect!(App).unwrap()),
        "TypeScript: namespace \"error\" is imported as `Error` in `Example.ts`, the same as the \
         global `Error`, which `Example.ts` constructs, so `new Error(...)` would find the namespace \
         instead. Choose a different namespace"
    );
}

/// The Bincode `Uuid` helper constructs a `Uint8Array` (TS2351).
#[test]
fn rejects_a_namespace_named_like_a_global_the_uuid_helper_constructs() {
    #[derive(Facet)]
    #[facet(fg::namespace = "uint8_array")]
    struct Thing {
        x: u32,
    }

    #[derive(Facet)]
    struct App {
        thing: Thing,
        id: uuid::Uuid,
    }

    assert_eq!(
        rejection("Example", &reflect!(App).unwrap()),
        "TypeScript: namespace \"uint8_array\" is imported as `Uint8Array` in `Example.ts`, the \
         same as the global `Uint8Array`, which `Example.ts` constructs, so `new Uint8Array(...)` \
         would find the namespace instead. Choose a different namespace"
    );
}

/// A plugin that declares, in the module `Example`, that its code uses
/// `formats`.
#[derive(Debug)]
struct FormatsPlugin {
    formats: Vec<Format>,
}

impl EmitterPlugin<TypeScript> for FormatsPlugin {
    fn references(&self, config: &CodeGeneratorConfig) -> Vec<Format> {
        if config.module_name() == "Example" {
            self.formats.clone()
        } else {
            vec![]
        }
    }
}

/// A map that a plugin declares makes `deserializeMap` construct the global,
/// as a map field does (#427).
#[test]
fn rejects_a_namespace_named_like_a_global_that_a_plugin_s_format_constructs() {
    mod declared {
        use facet::Facet;

        use crate as fg;

        #[derive(Facet)]
        #[facet(fg::namespace = "map")]
        pub struct Thing {
            pub x: u32,
        }

        #[derive(Facet)]
        pub struct App {
            pub thing: Thing,
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let error = Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .plugin(FormatsPlugin {
            formats: vec![Format::Map {
                key: Box::new(Format::Str),
                value: Box::new(Format::U32),
            }],
        })
        .generate(&reflect!(declared::App).unwrap())
        .unwrap_err();
    let GenerationError::Invalid(error) = error else {
        panic!("expected an invalid-input error, got {error:?}");
    };

    assert_eq!(
        error,
        "TypeScript: namespace \"map\" is imported as `Map` in `Example.ts`, the same as the \
         global `Map`, which `Example.ts` constructs, so `new Map(...)` would find the namespace \
         instead. Choose a different namespace"
    );
}

/// `./serde` resolves to `serde.ts` before `serde/index.ts`: "TS2459:
/// Module '"./serde"' declares 'Serializer' locally, but it is not exported".
#[test]
fn rejects_a_namespace_written_over_the_serde_runtime() {
    #[derive(Facet)]
    #[facet(fg::namespace = "serde")]
    struct Thing {
        x: u32,
    }

    #[derive(Facet)]
    struct App {
        thing: Thing,
    }

    assert_eq!(
        rejection("Example", &reflect!(App).unwrap()),
        "TypeScript: namespace \"serde\" is written to `serde.ts`, the same as the runtime module \
         `./serde`, which the generated code imports `Serializer` and `Deserializer` from. Choose \
         a different namespace"
    );
}

/// The JSON plugin's code imports `./serde/json`, which `serde.ts` does not
/// shadow.
#[test]
fn allows_a_namespace_named_serde_beside_the_json_runtime() {
    #[derive(Facet)]
    #[facet(fg::namespace = "serde")]
    struct Thing {
        x: u32,
    }

    #[derive(Facet)]
    struct App {
        thing: Thing,
    }

    let dir = tempfile::tempdir().unwrap();
    Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .generate(&reflect!(App).unwrap())
        .unwrap();
    assert!(dir.path().join("serde.ts").exists());
    assert!(dir.path().join("serde/json.ts").exists());
}

/// The Bincode plugin imports `Serializer` and `Deserializer`: "TS2300:
/// Duplicate identifier 'Serializer'".
#[test]
fn rejects_a_namespace_named_like_a_plugin_import() {
    #[derive(Facet)]
    #[facet(fg::namespace = "serializer")]
    struct Thing {
        x: u32,
    }

    #[derive(Facet)]
    struct App {
        thing: Thing,
    }

    assert_eq!(
        rejection("Example", &reflect!(App).unwrap()),
        "TypeScript: namespace \"serializer\" is imported as `Serializer` in `Example.ts`, the \
         same as `Serializer`, which `Example.ts` imports from `./serde`. Choose a different \
         namespace"
    );
}

/// Declares a class `Kit` in its helpers, and gives its name in
/// `module_declarations`.
#[derive(Debug)]
struct KitDeclaration;

impl EmitterPlugin<TypeScript> for KitDeclaration {
    fn module_declarations(&self, config: &CodeGeneratorConfig) -> Vec<String> {
        if config.module_name() == "Example" {
            vec!["Kit".to_string()]
        } else {
            vec![]
        }
    }
}

/// "TS2440: Import declaration conflicts with local declaration of 'Kit'".
#[test]
fn rejects_a_namespace_named_like_a_module_declaration() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    struct Thing {
        x: u32,
    }

    #[derive(Facet)]
    struct App {
        thing: Thing,
    }

    let dir = tempfile::tempdir().unwrap();
    let error = Installer::new("Example", dir.path())
        .plugin(KitDeclaration)
        .generate(&reflect!(App).unwrap())
        .unwrap_err();
    assert!(dir.path().read_dir().unwrap().next().is_none());
    assert_eq!(
        error.to_string(),
        "TypeScript: namespace \"kit\" is imported as `Kit` in `Example.ts`, the same as `Kit`, \
         which `KitDeclaration` declares. Choose a different namespace"
    );
}

/// An item is a declaration too. "TS2395: Individual declarations in merged
/// declaration 'Kit' must be all exported or all local". An interface that is
/// not exported merges with the import.
#[rstest::rstest]
#[case::class("export class Kit {}", Item::class, false)]
#[case::local_class("class Kit {}", Item::class, false)]
#[case::exported_interface("export interface Kit {}", Item::interface, false)]
#[case::local_interface("interface Kit {}", Item::interface, true)]
fn rejects_a_namespace_named_like_an_item(
    #[case] code: &'static str,
    #[case] constructor: fn(&'static str, Code) -> Item,
    #[case] allowed: bool,
) {
    #[derive(Debug)]
    struct KitItem(Item);

    impl EmitterPlugin<TypeScript> for KitItem {
        fn module_of(&self) -> Option<&QualifiedTypeName> {
            static APP: LazyLock<QualifiedTypeName> =
                LazyLock::new(|| QualifiedTypeName::root("App".to_string()));
            Some(&APP)
        }

        fn module_items(&self, _module: &ModuleView) -> std::io::Result<Vec<Item>> {
            Ok(vec![self.0.clone()])
        }
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    struct Thing {
        x: u32,
    }

    #[derive(Facet)]
    struct App {
        thing: Thing,
    }

    let result = Installer::new("Example", "")
        .plugin(KitItem(constructor("Kit", Code::raw(code))))
        .check(&reflect!(App).unwrap());
    if allowed {
        result.unwrap();
    } else {
        assert_eq!(
            result.unwrap_err().to_string(),
            "TypeScript: namespace \"kit\" is imported as `Kit` in `Example.ts`, the same as \
             `Kit`, which `KitItem` declares. Choose a different namespace"
        );
    }
}

/// A module with a `Uuid` field exports the `Uuid` alias: "TS2395:
/// Individual declarations in merged declaration 'Uuid' must be all exported
/// or all local".
#[test]
fn rejects_a_namespace_named_like_an_exported_alias() {
    #[derive(Facet)]
    #[facet(fg::namespace = "uuid")]
    struct Thing {
        x: u32,
    }

    #[derive(Facet)]
    struct App {
        thing: Thing,
        id: uuid::Uuid,
    }

    let dir = tempfile::tempdir().unwrap();
    let error = Installer::new("Example", dir.path())
        .generate(&reflect!(App).unwrap())
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "TypeScript: namespace \"uuid\" is imported as `Uuid` in `Example.ts`, the same as the \
         type `Uuid`, which `Example.ts` exports. Choose a different namespace"
    );
    assert_eq!(
        rejection("Example", &reflect!(App).unwrap()),
        error.to_string()
    );
}

/// The Bincode plugin's `Uuid` helpers declare `const HEX`: "TS2440: Import
/// declaration conflicts with local declaration of 'HEX'".
#[test]
fn rejects_a_namespace_named_like_a_plugin_helper() {
    #[derive(Facet)]
    #[facet(fg::namespace = "h_e_x")]
    struct Thing {
        x: u32,
    }

    #[derive(Facet)]
    struct App {
        thing: Thing,
        id: uuid::Uuid,
    }

    assert_eq!(
        rejection("Example", &reflect!(App).unwrap()),
        "TypeScript: namespace \"h_e_x\" is imported as `HEX` in `Example.ts`, the same as `HEX`, \
         which `Example.ts` declares. Choose a different namespace"
    );
}

/// Each name is only in scope where the module binds it, so each of these
/// type-checks: `serializer` with no plugin, or with the JSON plugin, which
/// imports its runtime as `$json`; `uuid` with no `Uuid` field; and, with
/// the Bincode plugin, `h_e_x` with no `Uuid` helpers, and `seq`, `optional`, `tuple` and `list_tuple` beside
/// their aliases, which are local types that merge with a namespace import.
#[test]
fn allows_namespaces_named_like_names_the_module_does_not_bind() {
    mod serializer {
        use super::*;

        #[derive(Facet)]
        #[facet(fg::namespace = "serializer")]
        pub struct Thing {
            x: u32,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "uuid")]
        pub struct Id {
            x: u32,
        }

        #[derive(Facet)]
        pub struct App {
            thing: Thing,
            id: Id,
        }
    }

    mod aliases {
        use super::*;

        #[derive(Facet)]
        #[facet(fg::namespace = "seq")]
        pub struct A {
            x: u32,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "optional")]
        pub struct B {
            x: u32,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "tuple")]
        pub struct C {
            x: u32,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "list_tuple")]
        pub struct D {
            x: u32,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "h_e_x")]
        pub struct E {
            x: u32,
        }

        #[derive(Facet)]
        pub struct App {
            a: A,
            b: B,
            c: C,
            d: D,
            e: E,
            seq: Vec<u32>,
            optional: Option<u32>,
            tuple: (u32, u32),
            list_tuple: [u32; 3],
        }
    }

    let serializer = {
        use serializer::App;
        reflect!(App).unwrap()
    };
    for plugins in 0..2 {
        let dir = tempfile::tempdir().unwrap();
        let mut installer = Installer::new("Example", dir.path());
        if plugins == 1 {
            installer = installer.plugin(JsonPlugin);
        }
        installer.generate(&serializer).unwrap();
    }
    generates("Example", &{
        use aliases::App;
        reflect!(App).unwrap()
    });
}

/// A global written only as a type (`Map<K, V>`, `type bytes = Uint8Array`)
/// is still found through a namespace import of the same name, and one that
/// nothing constructs is not written at all.
#[test]
fn allows_a_namespace_named_like_a_global_the_module_does_not_construct() {
    #[derive(Facet)]
    #[facet(fg::namespace = "map")]
    struct Thing {
        x: u32,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "uint8_array")]
    struct Other {
        y: u32,
    }

    #[derive(Facet)]
    struct App {
        thing: Thing,
        other: Other,
        #[facet(fg::bytes)]
        bytes: Vec<u8>,
    }

    generates("Example", &reflect!(App).unwrap());
}

/// Without a plugin nothing constructs a global.
#[test]
fn allows_a_namespace_named_like_a_global_without_plugins() {
    #[derive(Facet)]
    #[facet(fg::namespace = "map")]
    struct Thing {
        x: u32,
    }

    #[derive(Facet)]
    struct App {
        thing: Thing,
        m: std::collections::HashMap<String, u32>,
    }

    let dir = tempfile::tempdir().unwrap();
    Installer::new("Example", dir.path())
        .generate(&reflect!(App).unwrap())
        .unwrap();
}

/// The import is only written where the namespace is referenced, and the
/// root module, which imports `kv`, declares no `Kv`.
#[test]
fn allows_a_type_named_like_its_own_namespace() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kv")]
    struct Kv {
        x: u32,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "kv")]
    struct Get {
        key: String,
    }

    #[derive(Facet)]
    struct App {
        kv: Kv,
        get: Get,
    }

    generates("Example", &reflect!(App).unwrap());
}

/// `module::split` puts a namespace spelled exactly like the root package in
/// the root module, so it is not a module of its own.
#[test]
fn allows_a_namespace_spelled_like_the_root_package() {
    #[derive(Facet)]
    #[facet(fg::namespace = "Example")]
    struct Inner {
        x: u32,
    }

    #[derive(Facet)]
    struct Outer {
        inner: Inner,
    }

    generates("Example", &reflect!(Outer).unwrap());
}

/// A ROOT type named like the root package is fine: the root module never
/// imports itself, and the namespaced module declares no `Example`.
#[test]
fn allows_a_root_type_named_like_the_root_package() {
    #[derive(Facet)]
    #[facet(fg::namespace = "shared")]
    struct Row {
        label: String,
        owner: Leaf,
    }

    #[derive(Facet)]
    #[facet(fg::namespace)]
    struct Leaf {
        n: u32,
    }

    #[derive(Facet)]
    struct Example {
        row: Row,
    }

    generates("Example", &reflect!(Example).unwrap());
}

/// `module::split` merges namespace "shared" into the root module of package
/// `shared`, which would then be both generated and provided by the external
/// package for namespace "shared" (#186).
#[test]
fn rejects_a_root_package_named_like_an_external_namespace() {
    #[derive(Facet)]
    #[facet(fg::namespace = "shared")]
    struct Ext {
        x: u32,
    }

    #[derive(Facet)]
    struct App {
        e: Ext,
    }

    let external = [ExternalPackage {
        for_namespace: "shared".to_string(),
        module_name: None,
        location: PackageLocation::Path("../shared".to_string()),
        version: None,
    }];
    let expected = "TypeScript: the root package is \"shared\", the same as namespace \"shared\", \
                    which an external package provides, so it would be merged into the root \
                    module. Choose a different namespace or package name";

    assert_eq!(
        rejection_with("shared", &reflect!(App).unwrap(), &external),
        expected
    );
    // Whether or not the registry has types in that namespace.
    assert_eq!(
        rejection_with("shared", &reflect!(Ext).unwrap(), &external),
        expected
    );
}

// Two names that become one TypeScript identifier (#308). Each rejected
// registry fails `deno check` today with the plugin that its test uses. Each
// allowed registry passes `deno check`.

/// A plugin set for the identifier tests.
#[derive(Clone, Copy, Debug)]
enum Plugins {
    None,
    Bincode,
    Json,
}

impl Plugins {
    fn installer(self, dir: &std::path::Path) -> Installer {
        let installer = Installer::new("example", dir);
        match self {
            Self::None => installer,
            Self::Bincode => installer.plugin(BincodePlugin),
            Self::Json => installer.plugin(JsonPlugin),
        }
    }

    fn generator_output(self, registry: &Registry, out: &mut Vec<u8>) -> std::io::Result<()> {
        use std::sync::Arc;

        use crate::generation::{
            CodeGeneratorConfig,
            plugin::EmitterPlugin,
            typescript::{TypeScript, TypeScriptCodeGenerator},
        };

        let plugins: Vec<Arc<dyn EmitterPlugin<TypeScript>>> = match self {
            Self::None => vec![],
            Self::Bincode => vec![Arc::new(BincodePlugin)],
            Self::Json => vec![Arc::new(JsonPlugin)],
        };
        let config = CodeGeneratorConfig::new("example".to_string());
        TypeScriptCodeGenerator::new(&config)
            .with_plugins(plugins)
            .output(out, registry)
    }
}

/// The error that the installer and the generator, each with `plugins`, fail
/// with for `registry`, after checking that they fail with the same error and
/// write nothing.
fn identifier_rejection(registry: &Registry, plugins: Plugins) -> String {
    let dir = tempfile::tempdir().unwrap();
    let error = plugins
        .installer(dir.path())
        .generate(registry)
        .unwrap_err();
    assert!(
        std::fs::read_dir(dir.path()).unwrap().next().is_none(),
        "nothing is written"
    );
    let GenerationError::Invalid(error) = error else {
        panic!("expected an invalid-input error, got {error:?}");
    };

    let mut out = Vec::new();
    let generator_error = plugins.generator_output(registry, &mut out).unwrap_err();
    assert!(out.is_empty(), "nothing is written");
    assert_eq!(generator_error.kind(), std::io::ErrorKind::InvalidInput);
    assert_eq!(generator_error.to_string(), error);

    error
}

/// Checks that the installer and the generator, each with `plugins`, accept
/// `registry`.
fn identifiers_allowed(registry: &Registry, plugins: Plugins) {
    let dir = tempfile::tempdir().unwrap();
    plugins.installer(dir.path()).generate(registry).unwrap();
    plugins.generator_output(registry, &mut Vec::new()).unwrap();
}

/// Two variants of one enum whose constructor functions get one name:
/// "TS2451: Cannot redeclare block-scoped variable 'statusOnHold'".
#[test]
fn rejects_two_variants_with_the_same_constructor_function() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Status {
        OnHold,
        #[facet(rename = "on_hold")]
        Other(u8),
    }

    for plugins in [Plugins::None, Plugins::Bincode, Plugins::Json] {
        assert_eq!(
            identifier_rejection(&reflect!(Status).unwrap(), plugins),
            "TypeScript: variants `OnHold` and `on_hold` of `Status` would both become \
             `statusOnHold`; rename one of them with #[facet(rename = \"...\")]"
        );
    }
}

/// Two enums in one module whose constructor functions get one name:
/// "TS2451: Cannot redeclare block-scoped variable 'httpRequestError'".
#[test]
fn rejects_two_enums_with_the_same_constructor_function() {
    mod words {
        use super::*;

        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        pub enum Http {
            RequestError(u8),
        }

        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        pub enum HttpRequest {
            Error(u8),
        }

        #[derive(Facet)]
        #[allow(dead_code)]
        pub struct App {
            a: Http,
            b: HttpRequest,
        }
    }

    // `MyEnum` and `my_enum` are two types, but both constructor functions
    // start with `myEnum`.
    mod case {
        use super::*;

        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        pub enum MyEnum {
            A,
        }

        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        #[facet(rename = "my_enum")]
        pub enum Other {
            A,
        }

        #[derive(Facet)]
        #[allow(dead_code)]
        pub struct App {
            a: MyEnum,
            b: Other,
        }
    }

    let words = {
        use words::App;
        reflect!(App).unwrap()
    };
    let case = {
        use case::App;
        reflect!(App).unwrap()
    };
    for plugins in [Plugins::None, Plugins::Bincode, Plugins::Json] {
        assert_eq!(
            identifier_rejection(&words, plugins),
            "TypeScript: variants `Http::RequestError` and `HttpRequest::Error` would both \
             become `httpRequestError`; rename one of them with #[facet(rename = \"...\")]"
        );
        assert_eq!(
            identifier_rejection(&case, plugins),
            "TypeScript: variants `MyEnum::A` and `my_enum::A` would both become `myEnumA`; \
             rename one of them with #[facet(rename = \"...\")]"
        );
    }
}

/// Two fields of a struct, or of a struct variant, whose constructor
/// parameters get one name. `param_name` renames `default` to `default_` and
/// `with-dash` to `with_dash`: "TS2300: Duplicate identifier 'default_'".
#[test]
fn rejects_two_fields_with_the_same_parameter_name() {
    #[derive(Facet)]
    #[allow(dead_code)]
    struct Person {
        #[facet(rename = "default")]
        a: u8,
        default_: u8,
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    struct Place {
        #[facet(rename = "with-dash")]
        a: u8,
        with_dash: u8,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Change {
        Edit {
            #[facet(rename = "default")]
            a: u8,
            default_: u8,
        },
    }

    for plugins in [Plugins::None, Plugins::Bincode, Plugins::Json] {
        for (registry, owner, first, second, ident) in [
            (
                reflect!(Person).unwrap(),
                "Person",
                "default",
                "default_",
                "default_",
            ),
            (
                reflect!(Place).unwrap(),
                "Place",
                "with-dash",
                "with_dash",
                "with_dash",
            ),
            (
                reflect!(Change).unwrap(),
                "Change::Edit",
                "default",
                "default_",
                "default_",
            ),
        ] {
            assert_eq!(
                identifier_rejection(&registry, plugins),
                format!(
                    "TypeScript: fields `{first}` and `{second}` of `{owner}` would both become \
                     `{ident}`; rename one of them with #[facet(rename = \"...\")]"
                )
            );
        }
    }
}

/// A constructor function with the name of a function or a class that the
/// module also declares: the match function of another enum ("TS2300:
/// Duplicate identifier 'matchStatus'"), or a struct whose name starts with
/// a lower-case letter ("TS2451: Cannot redeclare block-scoped variable
/// 'httpError'").
#[test]
fn rejects_a_constructor_function_named_like_another_declaration() {
    mod matcher {
        use super::*;

        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        pub enum Match {
            Status(u8),
        }

        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        pub enum Status {
            A,
        }

        #[derive(Facet)]
        #[allow(dead_code)]
        pub struct App {
            a: Match,
            b: Status,
        }
    }

    mod class {
        use super::*;

        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        pub enum Http {
            Error(u8),
        }

        #[derive(Facet)]
        #[allow(dead_code)]
        #[facet(rename = "httpError")]
        pub struct Other {
            x: u8,
        }

        #[derive(Facet)]
        #[allow(dead_code)]
        pub struct App {
            a: Http,
            b: Other,
        }
    }

    let matcher = {
        use matcher::App;
        reflect!(App).unwrap()
    };
    let class = {
        use class::App;
        reflect!(App).unwrap()
    };
    for plugins in [Plugins::None, Plugins::Bincode, Plugins::Json] {
        assert_eq!(
            identifier_rejection(&matcher, plugins),
            "TypeScript: variant `Match::Status` would become `matchStatus`, the same as the \
             match function of `Status`; rename one of them with #[facet(rename = \"...\")]"
        );
        assert_eq!(
            identifier_rejection(&class, plugins),
            "TypeScript: variant `Http::Error` would become `httpError`, the same as the class \
             `httpError`; rename one of them with #[facet(rename = \"...\")]"
        );
    }
}

/// An enum named `Serialize` with a variant `Color`, beside an enum `Color`.
mod serialize_color {
    use super::*;

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum Serialize {
        Color(u8),
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum Color {
        Red,
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    pub struct App {
        a: Serialize,
        c: Color,
    }
}

/// An enum named `ToJson` with a variant `Color`, beside an enum `Color`.
mod to_json_color {
    use super::*;

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum ToJson {
        Color(u8),
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum Color {
        Red,
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    pub struct App {
        a: ToJson,
        c: Color,
    }
}

/// Enums named like the other functions that the JSON plugin writes for an
/// enum, each with a variant `Color`, beside an enum `Color`.
mod json_functions {
    use super::*;

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum FromJson {
        Color(u8),
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum JsonSerialize {
        Color(u8),
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum JsonDeserialize {
        Color(u8),
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum Color {
        Red,
    }
}

/// The registries in which a constructor function has the name of a function
/// that the JSON plugin writes for `Color`, each with that name.
fn json_function_registries() -> Vec<(Registry, &'static str, &'static str)> {
    use json_functions::{Color, FromJson, JsonDeserialize, JsonSerialize};

    vec![
        (
            {
                use to_json_color::App;
                reflect!(App).unwrap()
            },
            "ToJson::Color",
            "toJsonColor",
        ),
        (
            reflect!(FromJson, Color).unwrap(),
            "FromJson::Color",
            "fromJsonColor",
        ),
        (
            reflect!(JsonSerialize, Color).unwrap(),
            "JsonSerialize::Color",
            "jsonSerializeColor",
        ),
        (
            reflect!(JsonDeserialize, Color).unwrap(),
            "JsonDeserialize::Color",
            "jsonDeserializeColor",
        ),
    ]
}

/// An enum `Read` with a variant `Char`, whose constructor function is
/// `readChar`. The Bincode plugin writes its own `readChar` helper only in a
/// module that uses `char`.
mod read_char {
    use super::*;

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum Read {
        Char(u8),
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    pub struct App {
        a: Read,
        c: char,
    }
}

/// A constructor function can have the name of a function that a plugin
/// writes for another enum: `serializeColor` with the Bincode plugin, and
/// `toJsonColor`, `fromJsonColor`, `jsonSerializeColor` and
/// `jsonDeserializeColor` with the JSON plugin. A plugin function name is
/// taken only if the plugin is used. Without the plugin, each registry
/// type-checks, so the installer accepts it.
#[test]
fn allows_a_constructor_function_named_like_a_function_of_a_plugin_not_used() {
    let serialize = {
        use serialize_color::App;
        reflect!(App).unwrap()
    };
    identifiers_allowed(&serialize, Plugins::None);
    identifiers_allowed(&serialize, Plugins::Json);
    for (registry, _, _) in json_function_registries() {
        identifiers_allowed(&registry, Plugins::None);
        identifiers_allowed(&registry, Plugins::Bincode);
    }
}

/// With the plugin, the module declares the name two times: "TS2300:
/// Duplicate identifier 'serializeColor'" with the Bincode plugin, and the
/// same for `toJsonColor`, `fromJsonColor`, `jsonSerializeColor` and
/// `jsonDeserializeColor` with the JSON plugin (#327).
#[test]
fn rejects_a_constructor_function_named_like_a_function_of_a_plugin() {
    let serialize = {
        use serialize_color::App;
        reflect!(App).unwrap()
    };
    let cases = std::iter::once((
        serialize,
        "Serialize::Color",
        "serializeColor",
        Plugins::Bincode,
    ))
    .chain(
        json_function_registries()
            .into_iter()
            .map(|(registry, variant, function)| (registry, variant, function, Plugins::Json)),
    );
    for (registry, variant, function, plugins) in cases {
        let plugin = match plugins {
            Plugins::Json => "JsonPlugin",
            _ => "BincodePlugin",
        };
        assert_eq!(
            identifier_rejection(&registry, plugins),
            format!(
                "TypeScript: the constructor function of variant `{variant}` in the root \
                 namespace has the same name as `{function}`, which `{plugin}` declares for type \
                 `Color` in the root namespace. Rename the variant or the type with \
                 `#[facet(rename = \"...\")]`"
            )
        );
    }
}

/// The plugins give the functions of the enums of a namespaced module too,
/// whose names the module config spells in two ways.
#[test]
fn rejects_a_constructor_function_named_like_a_function_of_a_plugin_in_a_namespace() {
    mod kit {
        use super::*;

        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        #[facet(fg::namespace = "kit")]
        pub enum Serialize {
            Color(u8),
        }

        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        #[facet(fg::namespace = "kit")]
        pub enum Color {
            Red,
        }

        #[derive(Facet)]
        #[allow(dead_code)]
        pub struct App {
            a: Serialize,
            c: Color,
        }
    }

    let registry = {
        use kit::App;
        reflect!(App).unwrap()
    };
    let message = rejection("example", &registry);
    assert!(message.contains("`Serialize::Color`"), "{message}");
    assert!(message.contains("`serializeColor`"), "{message}");
}

/// The `install_module` entry point rejects the Bincode `serializeColor`
/// case of [`rejects_a_constructor_function_named_like_a_function_of_a_plugin`]
/// with the same error as `generate`, and writes nothing (#327).
#[test]
fn install_module_rejects_a_constructor_function_named_like_a_function_of_a_plugin() {
    use crate::generation::module::split;

    let registry = {
        use serialize_color::App;
        reflect!(App).unwrap()
    };
    let dir = tempfile::tempdir().unwrap();
    let mut installer = Plugins::Bincode.installer(dir.path());
    let modules = split("example", &registry);
    let mut errors = modules
        .iter()
        .filter_map(|(module, registry)| installer.install_module(module.config(), registry).err());
    let error = errors.next().expect("install_module fails");
    assert!(
        std::fs::read_dir(dir.path()).unwrap().next().is_none(),
        "nothing is written"
    );
    let GenerationError::Invalid(error) = error else {
        panic!("expected an invalid-input error, got {error:?}");
    };
    assert_eq!(error, identifier_rejection(&registry, Plugins::Bincode));
}

/// The Bincode plugin writes the `readChar` helper only in a module that uses
/// `char`. Without `char`, `Read::Char` can have the name `readChar`. With
/// `char` but without the Bincode plugin, it can too.
#[test]
fn allows_a_constructor_function_named_like_a_helper_that_is_not_written() {
    let with_char = {
        use read_char::App;
        reflect!(App).unwrap()
    };
    let without_char = {
        use read_char::Read;
        reflect!(Read).unwrap()
    };
    identifiers_allowed(&without_char, Plugins::Bincode);
    identifiers_allowed(&with_char, Plugins::None);
    identifiers_allowed(&with_char, Plugins::Json);
}

/// In a module that uses `char`, the Bincode plugin writes the `readChar`
/// helper, so `Read::Char` collides with it: "TS2300: Duplicate identifier
/// 'readChar'" (#327).
#[test]
fn rejects_a_constructor_function_named_like_a_helper_of_a_plugin() {
    let registry = {
        use read_char::App;
        reflect!(App).unwrap()
    };
    assert_eq!(
        identifier_rejection(&registry, Plugins::Bincode),
        "TypeScript: the constructor function of variant `Read::Char` in the root namespace has \
         the same name as `readChar`, which `BincodePlugin` declares. Rename the variant with \
         `#[facet(rename = \"...\")]`"
    );
}

/// A class with the name of the match function of an enum. The check
/// compares only constructor functions with the other names, so it misses
/// this: "TS2323: Cannot redeclare exported variable 'matchStatus'", with
/// TS2813 and TS2814. This does not depend on a plugin (#327).
#[test]
fn rejects_a_class_named_like_the_match_function_of_an_enum() {
    #[derive(Facet)]
    #[allow(dead_code)]
    #[facet(rename = "matchStatus")]
    struct Other {
        x: u8,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Status {
        A,
        B(u8),
    }

    let registry = reflect!(Other, Status).unwrap();
    for plugins in [Plugins::None, Plugins::Bincode, Plugins::Json] {
        let message = identifier_rejection(&registry, plugins);
        assert!(message.starts_with("TypeScript: "), "{message}");
        assert!(message.contains("the class `matchStatus`"), "{message}");
        assert!(
            message.contains("the match function of `Status`"),
            "{message}"
        );
    }
}

/// A struct renamed `serializeColor`, beside an enum `Color`.
mod class_serialize_color {
    use super::*;

    #[derive(Facet)]
    #[allow(dead_code)]
    #[facet(rename = "serializeColor")]
    pub struct Other {
        x: u8,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum Color {
        Red,
    }
}

/// Without the Bincode plugin, nothing else in the module is named
/// `serializeColor`, so the class can have that name.
#[test]
fn allows_a_class_named_like_a_function_of_a_plugin_not_used() {
    use class_serialize_color::{Color, Other};

    let registry = reflect!(Other, Color).unwrap();
    identifiers_allowed(&registry, Plugins::None);
    identifiers_allowed(&registry, Plugins::Json);
}

/// A class with the name of the function that the Bincode plugin writes for
/// another enum: "TS2323: Cannot redeclare exported variable
/// 'serializeColor'", with TS2813 and TS2814 (#327).
#[test]
fn rejects_a_class_named_like_a_function_of_a_plugin() {
    use class_serialize_color::{Color, Other};

    let registry = reflect!(Other, Color).unwrap();
    assert_eq!(
        identifier_rejection(&registry, Plugins::Bincode),
        "TypeScript: type `serializeColor` in the root namespace has the same name as \
         `serializeColor`, which `BincodePlugin` declares for type `Color` in the root \
         namespace. Rename one of the types with `#[facet(rename = \"...\")]`"
    );
}

/// The `Uuid` helpers of the Bincode plugin declare the constant `HEX`, so a
/// class `HEX` in a module that uses a `Uuid` collides with it with that
/// plugin ("TS2451: Cannot redeclare block-scoped variable 'HEX'"), and not
/// without it.
#[test]
fn rejects_a_class_named_like_a_constant_of_a_helper() {
    #[derive(Facet)]
    #[allow(dead_code)]
    #[facet(rename = "HEX")]
    struct Hex {
        x: u8,
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    struct App {
        h: Hex,
        id: uuid::Uuid,
    }

    let registry = reflect!(App).unwrap();
    identifiers_allowed(&registry, Plugins::None);
    identifiers_allowed(&registry, Plugins::Json);
    assert_eq!(
        identifier_rejection(&registry, Plugins::Bincode),
        "TypeScript: type `HEX` in the root namespace has the same name as `HEX`, which \
         `BincodePlugin` declares. Rename the type with `#[facet(rename = \"...\")]`"
    );
}

/// Enums named like the generic helpers of the Bincode plugin, each in a
/// module that uses the matching format, so that the plugin writes the
/// helper.
mod helper_enums {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum Array {
        A,
        B(u8),
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    pub struct UsesArray {
        a: Array,
        list: Vec<u8>,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum Option {
        A,
        B(u8),
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    pub struct UsesOption {
        a: Option,
        o: core::option::Option<u8>,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum Set {
        A,
        B(u8),
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    pub struct UsesSet {
        a: Set,
        s: BTreeSet<u8>,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum Map {
        A,
        B(u8),
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    pub struct UsesMap {
        a: Map,
        m: BTreeMap<u8, u8>,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum TupleArray {
        A,
        B(u8),
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    pub struct UsesTupleArray {
        a: TupleArray,
        t: [u8; 3],
    }
}

/// Each registry of [`helper_enums`], with the name of its enum.
fn helper_enum_registries() -> Vec<(Registry, &'static str)> {
    use helper_enums::{UsesArray, UsesMap, UsesOption, UsesSet, UsesTupleArray};

    vec![
        (reflect!(UsesArray).unwrap(), "Array"),
        (reflect!(UsesOption).unwrap(), "Option"),
        (reflect!(UsesSet).unwrap(), "Set"),
        (reflect!(UsesMap).unwrap(), "Map"),
        (reflect!(UsesTupleArray).unwrap(), "TupleArray"),
    ]
}

/// Without the Bincode plugin, no `serialize{Enum}` function and no helper is
/// written, so each enum of [`helper_enums`] can have its name.
#[test]
fn allows_an_enum_named_like_a_helper_of_a_plugin_not_used() {
    for (registry, _) in helper_enum_registries() {
        identifiers_allowed(&registry, Plugins::None);
        identifiers_allowed(&registry, Plugins::Json);
    }
}

/// The Bincode plugin writes `serialize{Enum}` and `deserialize{Enum}` for
/// each enum, and also `serializeArray`, `serializeOption`, `serializeSet`,
/// `serializeMap` and `serializeTupleArray` (with their `deserialize`
/// pairs) in a module that uses the format. So an enum named `Array`,
/// `Option`, `Set`, `Map` or `TupleArray` gets two functions with one name:
/// "TS2393: Duplicate function implementation" (#363).
#[test]
fn rejects_an_enum_named_like_a_helper_of_a_plugin() {
    for (registry, name) in helper_enum_registries() {
        assert_eq!(
            identifier_rejection(&registry, Plugins::Bincode),
            format!(
                "TypeScript: two declarations have the same name: `serialize{name}`, which \
                 `BincodePlugin` declares for type `{name}` in the root namespace, and \
                 `serialize{name}`, which `BincodePlugin` declares. Rename the type with \
                 `#[facet(rename = \"...\")]`"
            )
        );
    }
}

/// TypeScript writes a type name as it is in the registry, so `MyType` and
/// `my_type` are two classes, in the root module and in a namespace.
#[test]
fn allows_two_types_with_the_same_upper_camel_case_name() {
    mod root {
        use super::*;

        #[derive(Facet)]
        #[allow(dead_code)]
        pub struct MyType {
            x: u8,
        }

        #[derive(Facet)]
        #[allow(dead_code)]
        #[facet(rename = "my_type")]
        pub struct Other {
            y: u8,
        }

        #[derive(Facet)]
        #[allow(dead_code)]
        pub struct App {
            a: MyType,
            b: Other,
        }
    }

    mod namespaced {
        use super::*;

        #[derive(Facet)]
        #[allow(dead_code)]
        #[facet(fg::namespace = "kit")]
        pub struct MyType {
            x: u8,
        }

        #[derive(Facet)]
        #[allow(dead_code)]
        #[facet(fg::namespace = "kit")]
        #[facet(rename = "my_type")]
        pub struct Other {
            y: u8,
        }

        #[derive(Facet)]
        #[allow(dead_code)]
        pub struct App {
            a: MyType,
            b: Other,
        }
    }

    let root = {
        use root::App;
        reflect!(App).unwrap()
    };
    let namespaced = {
        use namespaced::App;
        reflect!(App).unwrap()
    };
    for plugins in [Plugins::None, Plugins::Bincode, Plugins::Json] {
        identifiers_allowed(&root, plugins);
        identifiers_allowed(&namespaced, plugins);
    }
}
