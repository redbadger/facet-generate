//! Tests for the C# installer's namespace collision check (#153): every
//! rejected registry fails to build with `dotnet build`, or loses a module,
//! when generated without the check, and every allowed one builds.

use facet::Facet;

use crate as fg;
use crate::{
    Registry,
    generation::{
        CodeGeneratorConfig, ExternalPackage, GenerationError, PackageLocation,
        bincode::BincodePlugin,
        csharp::{CSharp, installer::Installer},
        plugin::EmitterPlugin,
    },
    reflect,
    reflection::format::Format,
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

/// "CS0101: The namespace 'Example' already contains a definition for 'Kv'".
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
        "C#: namespace \"kv\" becomes `Example.Kv`, the same as type `Kv` in the root namespace. \
         Rename the type with `#[facet(rename = \"...\")]` or choose a different namespace"
    );
}

/// CS0101 again, for a namespace in `UpperCamelCase`.
#[test]
fn rejects_a_namespace_spelled_like_a_root_type() {
    #[derive(Facet)]
    #[facet(fg::namespace = "Kit")]
    struct Row {
        label: String,
    }

    #[derive(Facet)]
    struct Kit {
        size: u32,
    }

    #[derive(Facet)]
    struct App {
        row: Row,
        kit: Kit,
    }

    assert_eq!(
        rejection("Example", &reflect!(App).unwrap()),
        "C#: namespace \"Kit\" becomes `Example.Kit`, the same as type `Kit` in the root \
         namespace. Rename the type with `#[facet(rename = \"...\")]` or choose a different \
         namespace"
    );
}

/// "CS0426: The type name 'Shared' does not exist in the type 'Example'".
#[test]
fn rejects_a_root_type_named_like_the_first_segment_of_a_qualified_reference() {
    #[derive(Facet)]
    #[facet(fg::namespace = "shared")]
    struct Row {
        label: String,
    }

    #[derive(Facet)]
    struct Example {
        row: Row,
    }

    assert_eq!(
        rejection("Example", &reflect!(Example).unwrap()),
        "C#: `Example` refers to type `Row` in namespace \"shared\" as `Example.Shared.Row`, \
         whose first segment is `Example`, the same as type `Example` in the root namespace. \
         Rename the type with `#[facet(rename = \"...\")]` or choose a different package name"
    );
}

/// A namespaced module sees the root package's types, and its own:
/// "CS0426: The type name 'Leaf' does not exist in the type 'Example'".
#[test]
fn rejects_a_namespaced_type_named_like_the_root_package() {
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
        "C#: `Example.Shared` refers to type `Leaf` in the root namespace as `Example.Leaf`, \
         whose first segment is `Example`, the same as type `Example` in namespace \"shared\". \
         Rename the type with `#[facet(rename = \"...\")]` or choose a different package name"
    );
}

/// `App.App` captures `App.App.Inner`: "CS0234: The type or namespace name
/// 'App' does not exist in the namespace 'App.App'".
#[test]
fn rejects_a_namespace_named_like_the_first_segment_of_the_root_package() {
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
        "C#: `App` refers to type `Inner` in namespace \"app\" as `App.App.Inner`, whose first \
         segment is `App`, the same as namespace \"app\", which becomes `App.App`. Choose a \
         different namespace or package name"
    );
}

/// "CS0118: 'Unit' is a namespace but is used like a type".
#[test]
fn rejects_a_namespace_named_like_a_builtin_the_registry_uses() {
    #[derive(Facet)]
    #[facet(fg::namespace = "unit")]
    struct Thing {
        x: u32,
    }

    #[derive(Facet)]
    struct Top {
        thing: Thing,
        nothing: (),
    }

    assert_eq!(
        rejection("Example", &reflect!(Top).unwrap()),
        "C#: namespace \"unit\" becomes `Example.Unit`, the same as the builtin `Unit`, which the \
         generated code writes unqualified, so every module in `Example` would find the \
         namespace instead. Choose a different namespace"
    );
}

/// A plugin that declares, in each module, that its code uses `formats`.
#[derive(Debug)]
struct FormatsPlugin {
    formats: Vec<Format>,
}

impl EmitterPlugin<CSharp> for FormatsPlugin {
    fn referenced_formats(&self, _config: &CodeGeneratorConfig) -> Vec<Format> {
        self.formats.clone()
    }
}

/// A `Uuid` that a plugin declares makes the generated code write `Guid`
/// unqualified, as a `Uuid` field does (#429).
#[test]
#[ignore = "#429"]
fn rejects_a_namespace_named_like_a_builtin_that_a_plugin_s_format_uses() {
    mod declared {
        use facet::Facet;

        use crate as fg;

        #[derive(Facet)]
        #[facet(fg::namespace = "guid")]
        pub struct Thing {
            pub x: u32,
        }

        #[derive(Facet)]
        pub struct Top {
            pub thing: Thing,
        }
    }

    mod field {
        use facet::Facet;

        use crate as fg;

        #[derive(Facet)]
        #[facet(fg::namespace = "guid")]
        pub struct Thing {
            pub x: u32,
        }

        #[derive(Facet)]
        pub struct Top {
            pub thing: Thing,
            pub id: uuid::Uuid,
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let error = Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .plugin(FormatsPlugin {
            formats: vec![Format::Uuid],
        })
        .generate(&reflect!(declared::Top).unwrap())
        .unwrap_err();
    let GenerationError::Invalid(declared) = error else {
        panic!("expected an invalid-input error, got {error:?}");
    };

    assert_eq!(
        declared,
        rejection("Example", &reflect!(field::Top).unwrap())
    );
    assert_eq!(
        declared,
        "C#: namespace \"guid\" becomes `Example.Guid`, the same as the builtin `Guid`, which the \
         generated code writes unqualified, so every module in `Example` would find the \
         namespace instead. Choose a different namespace"
    );
}

/// `Example/kv/Kv.cs` and `Example/Kv/Kv.cs` are one file on a
/// case-insensitive file system: "CS0234: The type or namespace name 'B'
/// does not exist in the namespace 'Example.Kv'".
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
        "C#: namespace \"kv\" is written to `Example/kv/Kv.cs`, the same as namespace \"Kv\", \
         whose `Example/Kv/Kv.cs` is the same file on a case-insensitive file system. Choose a \
         different namespace"
    );
}

/// A namespace named like a builtin is fine while nothing writes the
/// builtin; so are a type named like its own namespace, two namespaces that
/// become one C# namespace from separate files, and a namespace spelled
/// exactly like the root package, which `module::split` merges into the root
/// module.
#[test]
fn allows_near_misses() {
    #[derive(Facet)]
    #[facet(fg::namespace = "unit")]
    struct Thing {
        x: u32,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "kv")]
    struct Kv {
        x: u32,
    }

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
    #[facet(fg::namespace = "Example")]
    struct Inner {
        x: u32,
    }

    #[derive(Facet)]
    struct Top {
        thing: Thing,
        kv: Kv,
        a: A,
        b: B,
        inner: Inner,
    }

    generates("Example", &reflect!(Top).unwrap());
}

/// The root module of an undotted package writes ROOT types bare, so a ROOT
/// type named like the package captures nothing.
#[test]
fn allows_a_root_type_named_like_an_undotted_package_without_qualified_references() {
    #[derive(Facet)]
    struct Leaf {
        n: u32,
    }

    #[derive(Facet)]
    struct Example {
        leaf: Leaf,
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
    let expected = "C#: the root package is \"shared\", the same as namespace \"shared\", \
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

/// A type with the name of a class that a plugin declares in the namespace
/// of the type (#358). `generate`, `install_module` and the generator's
/// `output` reject it before they write anything. The check compares only the
/// classes of one namespace: the class `ColorBincode` of the ROOT enum
/// `Color` does not collide with a struct `ColorBincode` in namespace "kit".
#[test]
fn rejects_a_type_named_like_a_class_that_a_plugin_declares() {
    use crate::generation::{CodeGeneratorConfig, csharp::CSharpCodeGenerator, module};

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Color {
        Red,
        Green,
    }

    mod apart {
        use facet::Facet;

        use crate as fg;

        #[derive(Facet)]
        #[facet(fg::namespace = "kit")]
        pub struct ColorBincode {
            value: u8,
        }
    }

    #[derive(Facet)]
    struct ColorBincode {
        value: u8,
    }

    #[derive(Facet)]
    struct Apart {
        color: Color,
        other: apart::ColorBincode,
    }

    #[derive(Facet)]
    struct Clash {
        color: Color,
        other: ColorBincode,
    }

    generates("Example", &reflect!(Apart).unwrap());

    let clash = reflect!(Clash).unwrap();
    let message = "C#: type `ColorBincode` in the root namespace and the class `ColorBincode` \
                   that `BincodePlugin` writes for the type `Color` in the root namespace would \
                   both be `ColorBincode`; rename one of them with #[facet(rename = \"...\")]";

    assert_eq!(rejection("Example", &clash), message);

    let dir = tempfile::tempdir().unwrap();
    let mut installer = Installer::new("Example", dir.path()).plugin(BincodePlugin);
    let mut errors = vec![];
    for (module, module_registry) in module::split("Example", &clash) {
        if let Err(error) = installer.install_module(module.config(), &module_registry) {
            errors.push(error.to_string());
        }
    }
    assert_eq!(errors, [message]);
    assert!(
        std::fs::read_dir(dir.path()).unwrap().next().is_none(),
        "nothing is written"
    );

    let config = CodeGeneratorConfig::new("Example".to_string());
    let mut out = Vec::new();
    let error = CSharpCodeGenerator::new(&config)
        .with_plugins(vec![std::sync::Arc::new(BincodePlugin)])
        .output(&mut out, &clash)
        .unwrap_err();
    assert_eq!(error.to_string(), message);
    assert!(out.is_empty(), "nothing is written");
}
