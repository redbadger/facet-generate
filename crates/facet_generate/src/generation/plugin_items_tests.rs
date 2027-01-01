//! Tests of the items that a plugin adds to a module
//! ([`EmitterPlugin::module_items`]).

use std::{io, path::Path, sync::Arc};

use facet::Facet;

use super::{
    CodeGeneratorConfig, GenerationError,
    bincode::BincodePlugin,
    code::{Code, code},
    csharp,
    json::JsonPlugin,
    kotlin,
    plugin::{EmitterPlugin, Item, ModuleView},
    swift, typescript,
};
use crate::{
    self as fg, Registry, reflect,
    reflection::format::{Format, QualifiedTypeName},
};

/// A type in ROOT, which refers to a type in the namespace `kit`.
#[derive(Facet)]
struct Request {
    row: Row,
}

#[derive(Facet)]
#[facet(fg::namespace = "kit")]
struct Row {
    id: u32,
}

#[derive(Facet)]
struct Core {
    id: u32,
}

/// Adds a class `Core` to the module of `type_name`, or to each module, and an
/// optional `Bridge` in its own file.
#[derive(Debug, Clone, Default)]
struct CorePlugin {
    type_name: Option<QualifiedTypeName>,
    bridge: bool,
}

impl CorePlugin {
    fn in_module_of(type_name: &QualifiedTypeName) -> Self {
        Self {
            type_name: Some(type_name.clone()),
            ..Self::default()
        }
    }
}

impl<L> EmitterPlugin<L> for CorePlugin {
    fn module_of(&self) -> Option<&QualifiedTypeName> {
        self.type_name.as_ref()
    }

    fn module_items(&self, module: &ModuleView) -> io::Result<Vec<Item>> {
        // The formats that the plugin declares are in the config.
        let core = if module
            .config()
            .declared_formats()
            .iter()
            .any(|declared| declared.format == Format::U64)
        {
            code! { class Core { /* u64 */ } }
        } else {
            code! { class Core {} }
        };
        let mut items = vec![Item::class("Core", core)];
        if self.bridge {
            items.push(
                Item::class("Bridge", code! { class Bridge {} }).in_own_file(["import bridge"]),
            );
        }
        Ok(items)
    }

    fn references(&self, _config: &CodeGeneratorConfig) -> Vec<Format> {
        vec![Format::U64]
    }
}

/// Adds a function, which is a value in TypeScript.
#[derive(Debug)]
struct FunctionPlugin(&'static str);

impl<L> EmitterPlugin<L> for FunctionPlugin {
    fn module_items(&self, _module: &ModuleView) -> io::Result<Vec<Item>> {
        Ok(vec![Item::function(
            self.0,
            Code::raw(format!("function {}() {{}}", self.0)),
        )])
    }
}

/// Generates `$registry` in `$dir` with an installer of `$language`, to which
/// `$attach` adds the plugins.
macro_rules! generate {
    ($language:ident, $dir:expr, $registry:expr, $attach:expr) => {
        $attach($language::Installer::new("Example", $dir).plugin(BincodePlugin))
            .generate($registry)
    };
}

/// The result of each language for one plugin. Each language writes to a folder of `dir` with its name.
fn generate_all(
    dir: &Path,
    registry: &Registry,
    plugin: &CorePlugin,
) -> [(&'static str, Result<(), GenerationError>); 4] {
    [
        (
            "swift",
            generate!(swift, dir.join("swift"), registry, |i: swift::Installer| i
                .plugin(plugin.clone())),
        ),
        (
            "kotlin",
            generate!(
                kotlin,
                dir.join("kotlin"),
                registry,
                |i: kotlin::Installer| i.plugin(plugin.clone())
            ),
        ),
        (
            "csharp",
            generate!(
                csharp,
                dir.join("csharp"),
                registry,
                |i: csharp::Installer| i.plugin(plugin.clone())
            ),
        ),
        (
            "typescript",
            generate!(
                typescript,
                dir.join("typescript"),
                registry,
                |i: typescript::Installer| i.plugin(plugin.clone())
            ),
        ),
    ]
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// The source files of the module of ROOT and of the module of `kit`.
const MODULES: [(&str, &str); 4] = [
    (
        "swift/Sources/Example/Example.swift",
        "swift/Sources/Kit/Kit.swift",
    ),
    ("kotlin/Example/Example.kt", "kotlin/Example/kit/Kit.kt"),
    ("csharp/Example/Example.cs", "csharp/Example/kit/Kit.cs"),
    ("typescript/Example.ts", "typescript/kit.ts"),
];

#[test]
fn the_items_come_last_and_only_in_the_module_of_the_type() {
    let dir = tempfile::tempdir().unwrap();
    let registry = reflect!(Request).unwrap();
    let request = QualifiedTypeName::root("Request".to_string());
    for (language, result) in
        generate_all(dir.path(), &registry, &CorePlugin::in_module_of(&request))
    {
        result.unwrap_or_else(|e| panic!("{language}: {e}"));
    }

    for (root, kit) in MODULES {
        let root = read(dir.path(), root);
        assert!(root.ends_with("\n\nclass Core { /* u64 */ }\n"), "{root}");
        let kit = read(dir.path(), kit);
        assert!(!kit.contains("class Core"), "{kit}");
    }
}

/// The name of an item and the name of a type cannot be the same, in the module
/// of the item only.
#[test]
fn an_item_cannot_have_the_name_of_a_type_of_its_module() {
    let dir = tempfile::tempdir().unwrap();
    let registry = reflect!(Request, Core).unwrap();
    let request = QualifiedTypeName::root("Request".to_string());
    for (language, result) in
        generate_all(dir.path(), &registry, &CorePlugin::in_module_of(&request))
    {
        let error = result.expect_err(language).to_string();
        assert!(
            error.contains(
                "type `Core` in the root namespace has the same name as `Core`, which \
                 `CorePlugin` declares. Rename the type with `#[facet(rename = \"...\")]`"
            ),
            "{error}"
        );
        assert!(!dir.path().join(language).exists(), "{language}");
    }

    let row = QualifiedTypeName::namespaced("kit".to_string(), "Row".to_string());
    for (language, result) in generate_all(dir.path(), &registry, &CorePlugin::in_module_of(&row)) {
        result.unwrap_or_else(|e| panic!("{language}: {e}"));
    }
}

/// The check compares the name of an item with the name that the generated code
/// declares for a type. Only C# changes the case of that name.
#[test]
fn an_item_is_compared_with_the_declared_name_of_a_type() {
    /// Adds an interface, which is only a type in TypeScript.
    #[derive(Debug, Clone)]
    struct InterfacePlugin(&'static str);

    impl<L> EmitterPlugin<L> for InterfacePlugin {
        fn module_items(&self, _module: &ModuleView) -> io::Result<Vec<Item>> {
            let code = Code::raw(format!("interface {} {{}}", self.0));
            Ok(vec![Item::interface(self.0, code)])
        }
    }

    #[derive(Facet)]
    #[facet(rename = "my_type")]
    struct MyType {
        id: u32,
    }

    let registry = reflect!(MyType).unwrap();
    for (item, clashes) in [
        ("my_type", ["swift", "kotlin", "typescript"].as_slice()),
        ("MyType", ["csharp"].as_slice()),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let plugin = InterfacePlugin(item);
        let results = [
            (
                "swift",
                generate!(swift, dir.path(), &registry, |i: swift::Installer| i
                    .plugin(plugin.clone())),
            ),
            (
                "kotlin",
                generate!(kotlin, dir.path(), &registry, |i: kotlin::Installer| i
                    .plugin(plugin.clone())),
            ),
            (
                "csharp",
                generate!(csharp, dir.path(), &registry, |i: csharp::Installer| i
                    .plugin(plugin.clone())),
            ),
            (
                "typescript",
                generate!(
                    typescript,
                    dir.path(),
                    &registry,
                    |i: typescript::Installer| i.plugin(plugin.clone())
                ),
            ),
        ];
        for (language, result) in results {
            assert_eq!(
                result.is_err(),
                clashes.contains(&language),
                "{language}, `{item}`: {result:?}"
            );
        }
    }
}

#[test]
fn two_items_cannot_have_one_name() {
    let dir = tempfile::tempdir().unwrap();
    let error = swift::Installer::new("Example", dir.path())
        .plugin(CorePlugin::default())
        .plugin(CorePlugin::default())
        .generate(&reflect!(Row).unwrap())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("two items have the same name: `Core`, which `CorePlugin` declares"),
        "{error}"
    );
}

/// In TypeScript, the function of an item and the constructor function of a
/// variant are both values.
#[test]
fn a_typescript_function_cannot_have_the_name_of_a_constructor_function() {
    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the variants only have to exist for reflection")]
    enum Color {
        Red,
    }

    let dir = tempfile::tempdir().unwrap();
    let error = typescript::Installer::new("example", dir.path())
        .plugin(FunctionPlugin("colorRed"))
        .generate(&reflect!(Color).unwrap())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(
            "variant `Color::Red` would become `colorRed`, the same as `colorRed`, which \
             `FunctionPlugin` declares"
        ),
        "{error}"
    );
}

#[test]
fn an_item_can_go_in_its_own_file() {
    let dir = tempfile::tempdir().unwrap();
    let registry = reflect!(Request).unwrap();
    let request = QualifiedTypeName::root("Request".to_string());
    for (language, result) in generate_all(
        dir.path(),
        &registry,
        &CorePlugin {
            bridge: true,
            ..CorePlugin::in_module_of(&request)
        },
    ) {
        if language == "typescript" {
            let error = result.expect_err(language).to_string();
            assert!(error.contains("a module has one file"), "{error}");
        } else {
            result.unwrap_or_else(|e| panic!("{language}: {e}"));
        }
    }

    for (file, module) in [
        ("swift/Sources/Example/Bridge.swift", MODULES[0].0),
        ("kotlin/Example/Bridge.kt", MODULES[1].0),
        ("csharp/Example/Bridge.cs", MODULES[2].0),
    ] {
        let contents = read(dir.path(), file);
        assert!(contents.contains("import bridge"), "{contents}");
        assert!(contents.ends_with("\n\nclass Bridge {}\n"), "{contents}");
        assert!(!read(dir.path(), module).contains("class Bridge"));
    }
}

// ---------------------------------------------------------------------------
// Files of items
// ---------------------------------------------------------------------------

/// Adds `items` to each module. It also imports `imports`, declares
/// `declarations`.
#[derive(Debug, Clone, Default)]
struct ItemsPlugin {
    items: Vec<Item>,
    imports: Vec<&'static str>,
    declarations: Vec<&'static str>,
}

impl ItemsPlugin {
    fn new(items: impl Into<Vec<Item>>) -> Self {
        Self {
            items: items.into(),
            ..Self::default()
        }
    }
}

impl<L> EmitterPlugin<L> for ItemsPlugin {
    fn imports(&self, _config: &CodeGeneratorConfig) -> Vec<String> {
        self.imports.iter().map(ToString::to_string).collect()
    }

    fn module_items(&self, _module: &ModuleView) -> io::Result<Vec<Item>> {
        Ok(self.items.clone())
    }

    fn module_declarations(&self, _config: &CodeGeneratorConfig) -> Vec<String> {
        self.declarations.iter().map(ToString::to_string).collect()
    }
}

/// The languages in which an item can have its own file, each with the
/// extension of its files.
const FILE_LANGUAGES: [(&str, &str); 3] = [("swift", "swift"), ("kotlin", "kt"), ("csharp", "cs")];

/// The result for a registry with only `Core` in ROOT, in the language
/// `language`, with the package `Example`.
fn generate_core(dir: &Path, language: &str, plugin: &ItemsPlugin) -> Result<(), GenerationError> {
    let registry = &reflect!(Core).unwrap();
    let dir = dir.join(language);
    let plugin = plugin.clone();
    match language {
        "swift" => swift::Installer::new("Example", dir)
            .plugin(plugin)
            .generate(registry),
        "kotlin" => kotlin::Installer::new("Example", dir)
            .plugin(plugin)
            .generate(registry),
        "csharp" => csharp::Installer::new("Example", dir)
            .plugin(plugin)
            .generate(registry),
        "typescript" => typescript::Installer::new("Example", dir)
            .plugin(plugin)
            .generate(registry),
        _ => panic!("{language}"),
    }
}

/// Checks that `language` rejects `plugin` with a message that contains
/// `expected`, before it writes anything.
#[track_caller]
fn assert_rejected(language: &str, plugin: &ItemsPlugin, expected: &str) {
    let dir = tempfile::tempdir().unwrap();
    let error = generate_core(dir.path(), language, plugin)
        .expect_err(language)
        .to_string();
    assert!(error.contains(expected), "{error}");
    assert!(!dir.path().join(language).exists(), "{language}");
}

/// Items with one name go in one file, with each import one time.
#[test]
fn a_class_and_its_extension_share_a_file() {
    let dir = tempfile::tempdir().unwrap();
    for (language, extension) in FILE_LANGUAGES {
        let [a, b, c] = ["a", "b", "c"].map(|name| match language {
            "swift" => name.to_string(),
            "kotlin" => format!("import {name}"),
            _ => format!("using {name};"),
        });
        let plugin = ItemsPlugin::new([
            Item::class("Foo", code! { class Foo {} }).in_own_file([&a, &b]),
            Item::class("Bar", code! { class Bar {} }).in_own_file(None::<&str>),
            Item::extension("Foo", code! { extension Foo {} }).in_own_file([&b, &c]),
        ]);
        generate_core(dir.path(), language, &plugin).unwrap();
        let folder = match language {
            "swift" => "swift/Sources/Example".to_string(),
            _ => format!("{language}/Example"),
        };
        let foo = read(dir.path(), &format!("{folder}/Foo.{extension}"));
        assert!(
            foo.ends_with("\n\nclass Foo {}\n\nextension Foo {}\n"),
            "{foo}"
        );
        for import in [&a, &b, &c] {
            let line = match language {
                "swift" => format!("import {import}\n"),
                _ => format!("{import}\n"),
            };
            assert_eq!(foo.matches(&line).count(), 1, "{import} {foo}");
        }
        let bar = read(dir.path(), &format!("{folder}/Bar.{extension}"));
        assert!(bar.ends_with("class Bar {}\n"), "{bar}");
    }
}

#[test]
fn an_item_cannot_go_in_the_file_of_the_module() {
    for (language, extension) in FILE_LANGUAGES {
        for name in ["Example", "example"] {
            let item = Item::class(name, Code::raw(format!("class {name} {{}}")));
            assert_rejected(
                language,
                &ItemsPlugin::new([item.in_own_file(None::<&str>)]),
                &format!(
                    "`{name}`, which `ItemsPlugin` declares, cannot go in its own file \
                     `{name}.{extension}`, because the file of the module is \
                     `Example.{extension}`"
                ),
            );
        }
    }
}

/// Some file systems do not tell these two files apart.
#[test]
fn the_files_of_two_items_cannot_differ_only_in_case() {
    for (language, extension) in FILE_LANGUAGES {
        assert_rejected(
            language,
            &ItemsPlugin::new([
                Item::class("Foo", code! { class Foo {} }).in_own_file(None::<&str>),
                Item::class("foo", code! { class foo {} }).in_own_file(None::<&str>),
            ]),
            &format!("cannot go in its own file `foo.{extension}`"),
        );
    }
}

// ---------------------------------------------------------------------------
// The names of items in the checks of each language
// ---------------------------------------------------------------------------

/// In Kotlin, an import hides a declaration of the package with the same name.
/// An extension does not declare its name, so the import of its type stays.
#[test]
fn a_kotlin_import_does_not_hide_an_item() {
    let source = |item: Item| {
        let dir = tempfile::tempdir().unwrap();
        let plugin = ItemsPlugin {
            imports: vec!["import com.other.Widget"],
            ..ItemsPlugin::new([item])
        };
        generate_core(dir.path(), "kotlin", &plugin).unwrap();
        read(dir.path(), "kotlin/Example/Example.kt")
    };

    let class = source(Item::class("Widget", code! { class Widget }));
    assert!(!class.contains("import com.other.Widget"), "{class}");
    let extension = source(Item::extension("Widget", code! { fun Widget.name() = 1 }));
    assert!(extension.contains("import com.other.Widget"), "{extension}");
}

/// An item and a module declaration are names of one module, also if they come
/// from two hooks.
#[test]
fn an_item_cannot_have_the_name_of_a_module_declaration() {
    for (language, expected) in [
        (
            "kotlin",
            "has the same name as a declaration of `ItemsPlugin`",
        ),
        ("csharp", "would both be `Helper`"),
        ("typescript", "would both be `Helper`"),
    ] {
        assert_rejected(
            language,
            &ItemsPlugin {
                declarations: vec!["Helper"],
                ..ItemsPlugin::new([Item::class("Helper", code! { class Helper {} })])
            },
            expected,
        );
    }
}

/// The checks read the name of an item, so it must be the name in the code.
#[test]
fn the_code_of_an_item_must_contain_its_name() {
    for (name, code) in [
        ("Coer", "class Core {}"),
        // The name must be a whole word.
        ("Cor", "class Core {}"),
        ("Core", "class My_Core {}"),
    ] {
        for language in ["swift", "kotlin", "csharp", "typescript"] {
            assert_rejected(
                language,
                &ItemsPlugin::new([Item::class(name, Code::raw(code))]),
                &format!("the code of `{name}`, which `ItemsPlugin` declares, does not contain"),
            );
        }
    }

    let dir = tempfile::tempdir().unwrap();
    for (language, item) in [
        (
            "swift",
            Item::function("default", Code::raw("func `default`() {}")),
        ),
        (
            "kotlin",
            Item::extension("Foo", Code::raw("val a.b.Foo.size get() = 1")),
        ),
        ("csharp", Item::class("event", Code::raw("class @event {}"))),
        (
            "typescript",
            Item::class("Sink", Code::raw("class Sink<T> {}")),
        ),
    ] {
        generate_core(dir.path(), language, &ItemsPlugin::new([item])).unwrap();
    }
}

/// The origin of an item is in the error, whether the item clashes with a type
/// or with another item.
#[test]
fn a_name_error_gives_the_origin_of_the_item() {
    let handler = |origin| {
        Item::interface("Core", code! { interface Core {} }).origin(format!("the group `{origin}`"))
    };
    for language in ["swift", "kotlin", "csharp", "typescript"] {
        assert_rejected(
            language,
            &ItemsPlugin::new([handler("A")]),
            "type `Core` in the root namespace has the same name as `Core`, which `ItemsPlugin` \
             declares for the group `A`",
        );
    }

    let error = swift::Installer::new("Example", "")
        .plugin(ItemsPlugin::new([handler("A"), handler("B")]))
        .check(&reflect!(Row).unwrap())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(
            "`Core`, which `ItemsPlugin` declares for the group `A`, and `Core`, which \
             `ItemsPlugin` declares for the group `B`"
        ),
        "{error}"
    );
}

/// `check` gives the error that `generate` gives, and does not write anything.
#[test]
fn check_runs_the_checks_and_does_not_write() {
    macro_rules! assert_checks {
        ($($language:ident),*) => {$({
            let dir = tempfile::tempdir().unwrap();
            let out = dir.path().join("out");
            let installer = |plugin: ItemsPlugin| {
                $language::Installer::new("Example", &out)
                    .plugin(BincodePlugin)
                    .plugin(plugin)
            };
            let registry = &reflect!(Request, Core).unwrap();

            let clash = ItemsPlugin::new([Item::class("Core", code! { class Core {} })]);
            let checked = installer(clash.clone()).check(registry).unwrap_err();
            assert!(!out.exists());
            let generated = installer(clash).generate(registry).unwrap_err();
            assert_eq!(checked.to_string(), generated.to_string());

            let valid = installer(ItemsPlugin::default());
            valid.check(registry).unwrap();
            assert!(!out.exists());
            // The same installer can generate after the check.
            valid.generate(registry).unwrap();
            assert!(out.exists());
        })*};
    }
    assert_checks!(swift, kotlin, csharp, typescript);
}

/// The view has the types of its own module, with their registry names.
#[test]
fn a_plugin_sees_the_types_of_its_module() {
    #[derive(Debug)]
    struct NamesPlugin;

    impl<L> EmitterPlugin<L> for NamesPlugin {
        fn module_items(&self, module: &ModuleView) -> io::Result<Vec<Item>> {
            let names: Vec<_> = module.registry().keys().map(ToString::to_string).collect();
            let names = Code::raw(format!("// Names {}", names.join(", ")));
            Ok(vec![Item::class("Names", names)])
        }
    }

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path().join("swift"))
        .plugin(NamesPlugin)
        .generate(&reflect!(Request, Core).unwrap())
        .unwrap();
    let (root, kit) = MODULES[0];
    let root = read(dir.path(), root);
    assert!(
        root.ends_with("// Names ROOT::Core, ROOT::Request\n"),
        "{root}"
    );
    let kit = read(dir.path(), kit);
    assert!(kit.ends_with("// Names kit::Row\n"), "{kit}");
}

/// An error of the hook stops the installer before it writes anything.
#[test]
fn an_error_from_the_hook_leaves_the_output_directory_empty() {
    #[derive(Debug, Clone)]
    struct FailsPlugin;

    impl<L> EmitterPlugin<L> for FailsPlugin {
        fn module_items(&self, _module: &ModuleView) -> io::Result<Vec<Item>> {
            Err(io::Error::other("no items today"))
        }
    }

    macro_rules! assert_fails {
        ($($language:ident),*) => {$({
            let dir = tempfile::tempdir().unwrap();
            let installer = || {
                $language::Installer::new("Example", dir.path())
                    .plugin(BincodePlugin)
                    .plugin(FailsPlugin)
            };
            let registry = &reflect!(Request).unwrap();
            for result in [installer().check(registry), installer().generate(registry)] {
                let error = result.unwrap_err().to_string();
                assert!(error.contains("no items today"), "{error}");
                assert!(dir.path().read_dir().unwrap().next().is_none());
            }
        })*};
    }
    assert_fails!(swift, kotlin, csharp, typescript);
}

/// `output` writes one file, so it cannot write the file of an item. It must not
/// lose the item without an error.
#[test]
fn the_output_of_a_generator_rejects_an_item_in_its_own_file() {
    macro_rules! assert_rejects {
        ($($language:ident :: $generator:ident),*) => {$({
            let config = CodeGeneratorConfig::new("Example".to_string());
            let plugin = ItemsPlugin::new([
                Item::class("Foo", code! { class Foo {} }).in_own_file(None::<&str>),
            ]);
            let mut out = Vec::new();
            let error = $language::$generator::new(&config)
                .with_plugins(vec![Arc::new(plugin)])
                .output(&mut out, &reflect!(Core).unwrap())
                .unwrap_err()
                .to_string();
            assert!(
                error.contains(
                    "`Foo`, which `ItemsPlugin` declares, cannot go in its own file, because"
                ),
                "{error}"
            );
            assert!(out.is_empty());
        })*};
    }
    assert_rejects!(
        swift::SwiftCodeGenerator,
        kotlin::KotlinCodeGenerator,
        csharp::CSharpCodeGenerator,
        typescript::TypeScriptCodeGenerator
    );
}

/// The JSON plugin declares a `Bytes` alias in a module that has a field of
/// bytes. Kotlin rejects a class with that name in the same package.
#[test]
fn a_kotlin_item_cannot_have_the_name_of_an_alias_of_the_json_plugin() {
    #[derive(Facet)]
    struct Payload {
        #[facet(fg::bytes)]
        data: Vec<u8>,
    }

    let error = kotlin::Installer::new("Example", "")
        .plugin(JsonPlugin)
        .plugin(ItemsPlugin::new([Item::class(
            "Bytes",
            code! { class Bytes },
        )]))
        .check(&reflect!(Payload).unwrap())
        .unwrap_err()
        .to_string();
    assert_eq!(
        error,
        "Kotlin: `Bytes`, which `ItemsPlugin` declares, has the same name as a declaration of \
         `JsonPlugin`"
    );
}

/// TypeScript rejects a declaration with the name of an import (TS2440), also if
/// both are types.
#[test]
fn a_typescript_item_cannot_have_the_name_of_an_import_of_a_plugin() {
    assert_rejected(
        "typescript",
        &ItemsPlugin {
            imports: vec![r#"import type { Widget } from "./widget";"#],
            ..ItemsPlugin::new([Item::interface(
                "Widget",
                code! { export interface Widget {} },
            )])
        },
        "`Widget`, which `ItemsPlugin` declares, collides with the `Widget` import used by the \
         generated code",
    );
}

/// Two plugins can return one import. TypeScript rejects the second line, and C#
/// gives a warning for it.
#[test]
fn an_import_that_two_plugins_return_is_written_once() {
    let registry = &reflect!(Core).unwrap();
    for (language, import) in [
        ("csharp", "using Example.Shared;"),
        ("typescript", r#"import type { Widget } from "./widget";"#),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let plugin = || ItemsPlugin {
            imports: vec![import],
            ..ItemsPlugin::default()
        };
        let source = if language == "csharp" {
            csharp::Installer::new("Example", dir.path())
                .plugin(plugin())
                .plugin(plugin())
                .generate(registry)
                .unwrap();
            read(dir.path(), "Example/Example.cs")
        } else {
            typescript::Installer::new("Example", dir.path())
                .plugin(plugin())
                .plugin(plugin())
                .generate(registry)
                .unwrap();
            read(dir.path(), "Example.ts")
        };
        assert_eq!(source.matches(import).count(), 1, "{source}");
    }
}
