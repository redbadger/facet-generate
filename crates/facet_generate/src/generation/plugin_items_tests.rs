//! Tests of the items that a plugin adds to a module
//! ([`EmitterPlugin::module_items`]) and to a type
//! ([`EmitterPlugin::type_items`]).

use std::{io, path::Path, sync::Arc};

use facet::Facet;

use super::{
    CodeGeneratorConfig, GenerationError,
    bincode::BincodePlugin,
    code::{Code, code},
    csharp,
    json::JsonPlugin,
    kotlin,
    plugin::{EmitContext, EmitterPlugin, Item, ModuleView},
    swift, typescript,
};
use crate::{
    self as fg, Registry, reflect,
    reflection::format::{ContainerFormat, Doc, Format, Named, QualifiedTypeName},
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

    fn module_items(&self, module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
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
    fn module_items(&self, _module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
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
        fn module_items(&self, _module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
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

/// No language permits two constants with one name. Swift and Kotlin permit two
/// functions with one name, which are overloads.
#[test]
fn two_constants_cannot_have_one_name() {
    let clash = "two items have the same name: `LIMIT`, which `ItemsPlugin` declares, and \
                 `LIMIT`, which `ItemsPlugin` declares. ";
    let registry = reflect!(Core).unwrap();
    macro_rules! check {
        ($language:ident, $plugins:expr) => {{
            let mut installer = $language::Installer::new("Example", "");
            for plugin in $plugins {
                installer = installer.plugin(plugin);
            }
            installer.check(&registry).map_err(|e| e.to_string())
        }};
    }
    let check = |language, plugins: Vec<ItemsPlugin>| match language {
        "swift" => check!(swift, plugins),
        "kotlin" => check!(kotlin, plugins),
        _ => check!(typescript, plugins),
    };

    for (language, constant, functions) in [
        (
            "swift",
            "let LIMIT = 1",
            ["func limit(_ a: Int) {}", "func limit(_ a: String) {}"],
        ),
        (
            "kotlin",
            "val LIMIT = 1",
            ["fun limit(a: Int) {}", "fun limit(a: String) {}"],
        ),
        (
            "typescript",
            "const LIMIT = 1;",
            [
                "function limit(a: number) {}",
                "function limit(a: string) {}",
            ],
        ),
    ] {
        let constant = || Item::constant("LIMIT", Code::raw(constant));
        let one_plugin = vec![ItemsPlugin::new([constant(), constant()])];
        let two_plugins = vec![
            ItemsPlugin::new([constant()]),
            ItemsPlugin::new([constant()]),
        ];
        for (plugins, fix) in [
            (one_plugin, "Change one of the names in `ItemsPlugin`"),
            (
                two_plugins,
                "Use only one of the plugins, or change one of the names",
            ),
        ] {
            let error = check(language, plugins).expect_err(language);
            assert!(error.ends_with(&format!("{clash}{fix}")), "{error}");
        }

        let functions = functions.map(|code| Item::function("limit", Code::raw(code)));
        let result = check(language, vec![ItemsPlugin::new(functions)]);
        assert_eq!(
            result.is_err(),
            language == "typescript",
            "{language}: {result:?}"
        );
    }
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
            "the constructor function of variant `Color::Red` in the root namespace has the same \
             name as `colorRed`, which `FunctionPlugin` declares. Rename the variant with \
             `#[facet(rename = \"...\")]`"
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

/// Adds `items` to each module. It also imports `imports`.
#[derive(Debug, Clone, Default)]
struct ItemsPlugin {
    items: Vec<Item>,
    imports: Vec<&'static str>,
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

    fn module_items(&self, _module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        Ok(self.items.clone())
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

/// In Swift and Kotlin, a type alias and a constant each clash with a type and
/// with a constant. In TypeScript, an alias clashes with a type, and a constant
/// clashes with a value, which includes a class.
#[test]
fn an_alias_clashes_with_a_type_and_a_constant_with_a_value() {
    type Constructor = fn(&'static str, Code) -> Item;
    let others: [(&str, Constructor); 6] = [
        ("class", Item::class),
        ("interface", Item::interface),
        ("type_alias", Item::type_alias),
        ("function", Item::function),
        ("constant", Item::constant),
        ("extension", Item::extension),
    ];
    let types = ["class", "interface", "type_alias"].as_slice();
    let values = ["class", "function", "constant"].as_slice();
    let types_and_constants = ["class", "interface", "type_alias", "constant"].as_slice();

    for (language, alias, constant) in [
        ("swift", "typealias Name = Int", "let Name = 1"),
        ("kotlin", "typealias Name = Int", "val Name = 1"),
        ("typescript", "type Name = number;", "const Name = 1;"),
    ] {
        let (alias_clashes, constant_clashes) = if language == "typescript" {
            (types, values)
        } else {
            (types_and_constants, types_and_constants)
        };
        for (constructor, code, clashes) in [
            (Item::type_alias as Constructor, alias, alias_clashes),
            (Item::constant, constant, constant_clashes),
        ] {
            let item = |name| constructor(name, Code::raw(code.replace("Name", name)));
            let is_rejected = |items: Vec<Item>| {
                let dir = tempfile::tempdir().unwrap();
                match generate_core(dir.path(), language, &ItemsPlugin::new(items)) {
                    Ok(()) => false,
                    Err(error) => {
                        let error = error.to_string();
                        assert!(error.contains("the same name"), "{error}");
                        true
                    }
                }
            };

            // The registry has the type `Core`, which is a class in TypeScript.
            assert_eq!(
                is_rejected(vec![item("Core")]),
                clashes.contains(&"class"),
                "{language}, `{code}`, the type `Core`"
            );
            for (other, constructor) in others {
                let other_item = constructor("Widget", Code::raw("Widget"));
                assert_eq!(
                    is_rejected(vec![other_item, item("Widget")]),
                    clashes.contains(&other),
                    "{language}, `{code}`, {other}"
                );
            }
        }
    }
}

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

    for item in [
        Item::class("Widget", code! { class Widget }),
        Item::type_alias("Widget", code! { typealias Widget = Int }),
        Item::constant("Widget", code! { val Widget = 1 }),
    ] {
        let source = source(item);
        assert!(!source.contains("import com.other.Widget"), "{source}");
    }
    let extension = source(Item::extension("Widget", code! { fun Widget.name() = 1 }));
    assert!(extension.contains("import com.other.Widget"), "{extension}");
}

/// In C#, `Box` and `Box<T>` are different types, so an item can have the name of
/// a type with a different number of type parameters. In the other languages, one
/// name is one type.
#[test]
fn only_a_csharp_item_can_differ_from_another_type_in_its_type_parameters() {
    let item = |code| Item::class("Core", Code::raw(code));
    let generic = || item("class Core<T> {}");
    let clash = "type `Core` in the root namespace has the same name as `Core`";
    let two_items = "two items have the same name: `Core`, which `ItemsPlugin` declares";

    assert_rejected("csharp", &ItemsPlugin::new([item("class Core {}")]), clash);
    for language in ["swift", "kotlin", "typescript"] {
        assert_rejected(language, &ItemsPlugin::new([generic()]), clash);
    }
    assert_rejected(
        "csharp",
        &ItemsPlugin::new([generic(), generic()]),
        two_items,
    );

    let dir = tempfile::tempdir().unwrap();
    let plugin = ItemsPlugin::new([generic(), item("class Core<TKey, TValue> {}")]);
    generate_core(dir.path(), "csharp", &plugin).unwrap();
    let source = read(dir.path(), "csharp/Example/Example.cs");
    for code in ["class Core<T> {}", "class Core<TKey, TValue> {}"] {
        assert!(source.contains(code), "{source}");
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
        fn module_items(&self, module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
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
        fn module_items(&self, _module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
            Err(io::Error::other("no items today").into())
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

/// Fails with the error that `error` makes, in `type_items` or in `module_items`.
#[derive(Debug, Clone, Copy)]
struct RejectsPlugin {
    in_type_items: bool,
    error: fn() -> GenerationError,
}

impl RejectsPlugin {
    /// The plugin that fails in each of the two hooks.
    fn both(error: fn() -> GenerationError) -> [Self; 2] {
        [true, false].map(|in_type_items| Self {
            in_type_items,
            error,
        })
    }

    fn items(self, in_type_items: bool) -> Result<Vec<Item>, GenerationError> {
        if self.in_type_items == in_type_items {
            return Err((self.error)());
        }
        Ok(vec![])
    }
}

impl<L> EmitterPlugin<L> for RejectsPlugin {
    fn type_items(&self, _ctx: &EmitContext) -> Result<Vec<Item>, GenerationError> {
        self.items(true)
    }

    fn module_items(&self, _module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        self.items(false)
    }
}

fn rejected() -> GenerationError {
    GenerationError::Invalid("`Core` does not have a name".to_string())
}

fn not_found() -> GenerationError {
    io::Error::new(io::ErrorKind::NotFound, "no template").into()
}

fn bad_json() -> GenerationError {
    serde_json::from_str::<u32>("no").unwrap_err().into()
}

/// A caller can tell an input that a plugin rejects from a file that it can't
/// read.
#[test]
fn an_installer_returns_the_error_of_an_item_hook_unchanged() {
    macro_rules! assert_unchanged {
        ($($language:ident),*) => {$(
            for error in [rejected, not_found, bad_json] {
                for plugin in RejectsPlugin::both(error) {
                    let dir = tempfile::tempdir().unwrap();
                    let registry = &reflect!(Core).unwrap();
                    let installer =
                        || $language::Installer::new("Example", dir.path()).plugin(plugin);
                    for result in [installer().check(registry), installer().generate(registry)] {
                        let (actual, expected) = (result.unwrap_err(), error());
                        assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
                        assert_eq!(actual.to_string(), expected.to_string());
                        assert!(dir.path().read_dir().unwrap().next().is_none());
                    }
                }
            }
        )*};
    }
    assert_unchanged!(swift, kotlin, csharp, typescript);
}

/// An input that a plugin rejects gives the same kind of error as an input that
/// the generator rejects.
#[test]
fn the_output_of_a_generator_has_the_error_of_an_item_hook() {
    macro_rules! assert_error {
        ($($language:ident :: $generator:ident),*) => {$(
            for (error, kind) in [
                (rejected as fn() -> GenerationError, io::ErrorKind::InvalidInput),
                (not_found, io::ErrorKind::NotFound),
            ] {
                for plugin in RejectsPlugin::both(error) {
                    let config = CodeGeneratorConfig::new("Example".to_string());
                    let mut out = Vec::new();
                    let actual = $language::$generator::new(&config)
                        .with_plugins(vec![Arc::new(plugin)])
                        .output(&mut out, &reflect!(Core).unwrap())
                        .unwrap_err();
                    assert_eq!(actual.kind(), kind);
                    assert_eq!(actual.to_string(), error().to_string());
                    assert!(out.is_empty());
                }
            }
        )*};
    }
    assert_error!(
        swift::SwiftCodeGenerator,
        kotlin::KotlinCodeGenerator,
        csharp::CSharpCodeGenerator,
        typescript::TypeScriptCodeGenerator
    );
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
        "Kotlin: two items have the same name: `Bytes`, which `JsonPlugin` declares, and \
         `Bytes`, which `ItemsPlugin` declares. Use only one of the plugins, or change one of \
         the names"
    );
}

/// The result of `check` in `language` with `plugins`, for the struct `name` with
/// one field of `format`.
macro_rules! check_holder {
    ($language:expr, $name:expr, $format:expr, [$($plugin:expr),*]) => {{
        let registry = Registry::from([(
            QualifiedTypeName::root($name.to_string()),
            ContainerFormat::Struct(
                vec![Named::new(&$format, "value".to_string())],
                Doc::new(),
            ),
        )]);
        let result = match $language {
            "swift" => swift::Installer::new("Example", "")$(.plugin($plugin))*.check(&registry),
            "kotlin" => kotlin::Installer::new("Example", "")$(.plugin($plugin))*.check(&registry),
            "csharp" => csharp::Installer::new("Example", "")$(.plugin($plugin))*.check(&registry),
            "typescript" => {
                typescript::Installer::new("Example", "")$(.plugin($plugin))*.check(&registry)
            }
            language => panic!("{language}"),
        };
        result.map_err(|error| error.to_string())
    }};
}

/// The builtin plugins add their helpers to a module only if the module uses the
/// format that needs them. A type cannot have the name of such a helper. In Kotlin,
/// the checks of the registry find these types first. In Swift and Kotlin, a type
/// can have the name of a function.
#[test]
fn a_type_cannot_have_the_name_of_a_helper_of_a_builtin_plugin() {
    let option = Format::Option(Box::new(Format::U8));
    for (language, plugin, name, format) in [
        ("csharp", "BincodePlugin", "UuidSerde", &Format::Uuid),
        ("csharp", "BincodePlugin", "CharSerde", &Format::Char),
        ("csharp", "JsonPlugin", "JsonCharConverter", &Format::Char),
        ("typescript", "BincodePlugin", "HEX", &Format::Uuid),
        ("typescript", "BincodePlugin", "serializeOption", &option),
    ] {
        let check = |format: &Format| {
            if plugin == "BincodePlugin" {
                check_holder!(language, name, format, [BincodePlugin])
            } else {
                check_holder!(language, name, format, [JsonPlugin])
            }
        };
        check(&Format::U32).unwrap_or_else(|e| panic!("{language} {name}: {e}"));
        let error = check(format).unwrap_err();
        let expected = format!(
            "type `{name}` in the root namespace has the same name as `{name}`, which `{plugin}` \
             declares"
        );
        assert!(error.contains(&expected), "{language}: {error}");
    }

    for (name, format) in [
        ("Bytes", Format::Bytes),
        ("BytesSerializer", Format::Bytes),
        ("UUID", Format::Uuid),
        ("UUIDSerializer", Format::Uuid),
        ("BigIntegerSerializer", Format::U128),
    ] {
        let error = check_holder!("kotlin", name, format, [JsonPlugin]).unwrap_err();
        let expected = format!("Kotlin: type `{name}` collides with");
        assert!(error.contains(&expected), "{error}");
    }
}

/// The helpers of the two builtin plugins have different names.
#[test]
fn the_two_builtin_plugins_can_share_a_module() {
    let array = Format::TupleArray {
        content: Box::new(Format::U8),
        size: 3,
    };
    for language in ["swift", "kotlin", "csharp", "typescript"] {
        for format in [
            Format::U128,
            Format::Bytes,
            Format::Char,
            Format::Uuid,
            Format::Seq(Box::new(Format::U8)),
            Format::Set(Box::new(Format::Str)),
            Format::Option(Box::new(Format::U8)),
            Format::Map {
                key: Box::new(Format::Str),
                value: Box::new(Format::U8),
            },
            array.clone(),
        ] {
            check_holder!(language, "Holder", format, [BincodePlugin, JsonPlugin])
                .unwrap_or_else(|e| panic!("{language} {format:?}: {e}"));
        }
    }
}

/// Two plugins that return one helper declare it two times.
#[test]
fn two_plugins_cannot_return_the_same_helper() {
    for (language, format, helper) in [
        ("csharp", Format::Uuid, "UuidSerde"),
        ("csharp", Format::Char, "CharSerde"),
        ("typescript", Format::Uuid, "HEX"),
    ] {
        let error =
            check_holder!(language, "Holder", format, [BincodePlugin, BincodePlugin]).unwrap_err();
        let expected = format!(
            "two items have the same name: `{helper}`, which `BincodePlugin` declares, and \
             `{helper}`, which `BincodePlugin` declares"
        );
        assert!(error.contains(&expected), "{error}");
    }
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

// ---------------------------------------------------------------------------
// The items of a type
// ---------------------------------------------------------------------------

/// Adds the items that `items` makes from the name of each type, and the import
/// `import`.
#[derive(Debug, Clone)]
struct TypeItemsPlugin {
    items: fn(&str) -> Vec<Item>,
    import: Option<&'static str>,
}

impl TypeItemsPlugin {
    const fn new(items: fn(&str) -> Vec<Item>) -> Self {
        Self {
            items,
            import: None,
        }
    }
}

impl<L> EmitterPlugin<L> for TypeItemsPlugin {
    fn imports(&self, _config: &CodeGeneratorConfig) -> Vec<String> {
        self.import.iter().map(ToString::to_string).collect()
    }

    fn type_items(&self, ctx: &EmitContext) -> Result<Vec<Item>, GenerationError> {
        assert!(!ctx.is_variant());
        Ok((self.items)(ctx.name()))
    }
}

/// An item `{type}{suffix}` that `constructor` makes, with a class as its code.
fn class_beside(constructor: fn(String, Code) -> Item, name: &str, suffix: &str) -> Item {
    let name = format!("{name}{suffix}");
    let code = Code::raw(format!("class {name} {{}}"));
    constructor(name, code)
}

/// Generates `registry` with `plugins` in each of `languages`, and gives the
/// source of the ROOT module or the error. It fails if an error comes after
/// something is written.
fn generate_type_items(
    registry: &Registry,
    plugins: &[TypeItemsPlugin],
) -> [(&'static str, Result<String, String>); 4] {
    macro_rules! generate {
        ($language:ident, $file:literal) => {{
            let dir = tempfile::tempdir().unwrap();
            let mut installer = $language::Installer::new("Example", dir.path());
            for plugin in plugins {
                installer = installer.plugin(plugin.clone());
            }
            let checked = installer.check(registry).map_err(|e| e.to_string());
            let result = installer.generate(registry).map_err(|e| e.to_string());
            assert_eq!(checked, result);
            let result = result.map(|()| read(dir.path(), $file));
            if result.is_err() {
                assert!(dir.path().read_dir().unwrap().next().is_none());
            }
            (stringify!($language), result)
        }};
    }
    [
        generate!(swift, "Sources/Example/Example.swift"),
        generate!(kotlin, "Example/Example.kt"),
        generate!(csharp, "Example/Example.cs"),
        generate!(typescript, "Example.ts"),
    ]
}

#[derive(Facet)]
struct Leaf {
    id: u32,
}

/// The items of a type come directly after it, in the order of the plugins, and
/// each has one blank line before it. The items of the module come last.
#[test]
fn the_items_of_a_type_come_directly_after_it() {
    let first = TypeItemsPlugin::new(|name| {
        vec![
            class_beside(Item::class, name, "A"),
            class_beside(Item::class, name, "B"),
        ]
    });
    let second = TypeItemsPlugin::new(|name| vec![class_beside(Item::class, name, "C")]);
    let registry = reflect!(Core, Leaf).unwrap();
    for (language, source) in generate_type_items(&registry, &[first, second]) {
        let source = source.unwrap();
        // The declaration of the type `Leaf`, between the items of `Core` and its own.
        let (core, rest) = source
            .split_once("\n\nclass CoreA {}\n\nclass CoreB {}\n\nclass CoreC {}\n\n")
            .unwrap_or_else(|| panic!("{language}: {source}"));
        let (leaf, end) = rest
            .split_once("\n\nclass LeafA {}\n\nclass LeafB {}\n\nclass LeafC {}\n")
            .unwrap_or_else(|| panic!("{language}: {source}"));
        assert!(core.contains("Core") && !core.contains("Leaf"), "{source}");
        assert!(
            leaf.contains("class Leaf") || leaf.contains("struct Leaf"),
            "{source}"
        );
        assert!(
            !leaf.starts_with('\n') && end.is_empty(),
            "{language}: {source}"
        );
    }
}

/// A plugin of a third party gets the same message as the plugins of this crate
/// (#438). It gives both types, the plugin and the fix.
#[test]
fn an_item_of_a_type_cannot_have_the_name_of_another_type() {
    #[derive(Facet)]
    struct CoreCodec {
        id: u32,
    }

    let plugin = TypeItemsPlugin::new(|name| vec![class_beside(Item::class, name, "Codec")]);
    let registry = reflect!(Core, CoreCodec).unwrap();
    for ((_, result), prefix) in generate_type_items(&registry, &[plugin]).into_iter().zip([
        "Swift",
        "Kotlin",
        "C#",
        "TypeScript",
    ]) {
        assert_eq!(
            result.unwrap_err(),
            format!(
                "{prefix}: type `CoreCodec` in the root namespace has the same name as \
                 `CoreCodec`, which `TypeItemsPlugin` declares for type `Core` in the root \
                 namespace. Rename one of the types with `#[facet(rename = \"...\")]`"
            )
        );
    }
}

/// If one type causes both names, a new name for the type is not a fix.
#[test]
fn the_fix_for_a_clash_depends_on_the_owners() {
    let registry = reflect!(Core).unwrap();
    let codec = TypeItemsPlugin::new(|name| vec![class_beside(Item::class, name, "Codec")]);
    for (_, result) in generate_type_items(&registry, &[codec.clone(), codec]) {
        let error = result.unwrap_err();
        let codec = "`CoreCodec`, which `TypeItemsPlugin` declares for type `Core` in the root \
                     namespace";
        assert!(
            error.ends_with(&format!(
                ": two items have the same name: {codec}, and {codec}. Use only one of the \
                 plugins, or change one of the names"
            )),
            "{error}"
        );
    }

    let same = TypeItemsPlugin::new(|name| vec![class_beside(Item::class, name, "")]);
    for (_, result) in generate_type_items(&registry, &[same]) {
        let error = result.unwrap_err();
        assert!(
            error.ends_with("Change the name of the item in `TypeItemsPlugin`"),
            "{error}"
        );
    }
}

/// An item can have its own origin. The error then gives it, and not the type.
#[test]
fn the_origin_of_an_item_replaces_its_type_in_an_error() {
    let plugin = TypeItemsPlugin::new(|name| {
        let item = Item::class("Leaf", code! { class Leaf {} });
        if name == "Core" {
            vec![item.origin("the group `A`")]
        } else {
            vec![]
        }
    });
    for (_, result) in generate_type_items(&reflect!(Core, Leaf).unwrap(), &[plugin]) {
        let error = result.unwrap_err();
        assert!(
            error.contains("`Leaf`, which `TypeItemsPlugin` declares for the group `A`. Rename"),
            "{error}"
        );
    }
}

/// An item of a type can go in its own file, with the same checks as an item of
/// the module.
#[test]
fn an_item_of_a_type_can_go_in_its_own_file() {
    let registry = reflect!(Core).unwrap();
    let plugin = TypeItemsPlugin::new(|name| {
        vec![class_beside(Item::class, name, "Codec").in_own_file(["import codec"])]
    });
    macro_rules! generate {
        ($language:ident, $plugin:expr, $dir:expr) => {
            $language::Installer::new("Example", $dir)
                .plugin($plugin.clone())
                .generate(&registry)
        };
    }

    let dir = tempfile::tempdir().unwrap();
    generate!(swift, plugin, dir.path().join("swift")).unwrap();
    generate!(kotlin, plugin, dir.path().join("kotlin")).unwrap();
    generate!(csharp, plugin, dir.path().join("csharp")).unwrap();
    for (file, module) in [
        ("swift/Sources/Example/CoreCodec.swift", MODULES[0].0),
        ("kotlin/Example/CoreCodec.kt", MODULES[1].0),
        ("csharp/Example/CoreCodec.cs", MODULES[2].0),
    ] {
        let contents = read(dir.path(), file);
        assert!(contents.contains("import codec"), "{contents}");
        assert!(contents.ends_with("\n\nclass CoreCodec {}\n"), "{contents}");
        assert!(!read(dir.path(), module).contains("class CoreCodec"));
    }
    let described = "`CoreCodec`, which `TypeItemsPlugin` declares for type `Core` in the root \
                     namespace, cannot go in its own file";
    let error = generate!(typescript, plugin, dir.path().join("typescript")).unwrap_err();
    assert!(error.to_string().contains(described), "{error}");

    // The file of the module.
    let module = TypeItemsPlugin::new(|_| {
        vec![class_beside(Item::class, "Example", "").in_own_file(None::<&str>)]
    });
    let dir = tempfile::tempdir().unwrap();
    for result in [
        generate!(swift, module, dir.path()),
        generate!(kotlin, module, dir.path()),
        generate!(csharp, module, dir.path()),
    ] {
        let error = result.unwrap_err().to_string();
        assert!(
            error.contains("the file of the module is `Example."),
            "{error}"
        );
        assert!(dir.path().read_dir().unwrap().next().is_none());
    }
}

// The checks read the names of the items of a type. Each of the tests below has
// two equal names that the language permits, so the input must still generate.

/// Two functions with one name are overloads, and a function can have the name of
/// an imported one.
#[test]
fn functions_of_two_types_can_have_one_name_in_swift_and_kotlin() {
    let plugin = |language| TypeItemsPlugin {
        items: if language == "swift" {
            |name| {
                let code = format!("public func encode(_ value: {name}) -> String {{ \"\" }}");
                vec![Item::function("encode", Code::raw(code))]
            }
        } else {
            |name| {
                let code = format!("fun encode(value: {name}): String = encode(value.id)");
                vec![Item::function("encode", Code::raw(code))]
            }
        },
        import: (language == "kotlin").then_some("import com.codec.encode"),
    };
    let registry = reflect!(Core, Leaf).unwrap();
    let [swift, ..] = generate_type_items(&registry, &[plugin("swift")]);
    let swift = swift.1.unwrap();
    assert_eq!(swift.matches("func encode(").count(), 2, "{swift}");

    // The functions call the imported function, so the import must stay.
    let [_, kotlin, ..] = generate_type_items(&registry, &[plugin("kotlin")]);
    let kotlin = kotlin.1.unwrap();
    assert_eq!(kotlin.matches("fun encode(").count(), 2, "{kotlin}");
    assert!(kotlin.contains("import com.codec.encode\n"), "{kotlin}");
}

/// An import would hide a class, an alias or a constant that belongs to a type.
/// It stays for a function, which can be an overload of the imported one.
#[test]
fn a_kotlin_import_does_not_hide_an_item_of_a_type() {
    let class: fn(&str) -> Vec<Item> = |name| vec![class_beside(Item::class, name, "Codec")];
    let alias: fn(&str) -> Vec<Item> = |name| {
        let code = Code::raw(format!("typealias {name}Codec = {name}"));
        vec![Item::type_alias(format!("{name}Codec"), code)]
    };
    let constant: fn(&str) -> Vec<Item> = |name| {
        let code = Code::raw(format!("val {name}Codec = 1"));
        vec![Item::constant(format!("{name}Codec"), code)]
    };
    let function: fn(&str) -> Vec<Item> = |name| {
        let code = Code::raw(format!("fun {name}Codec(value: {name}) {{}}"));
        vec![Item::function(format!("{name}Codec"), code)]
    };
    for (items, has_import) in [
        (class, false),
        (alias, false),
        (constant, false),
        (function, true),
    ] {
        let plugin = TypeItemsPlugin {
            import: Some("import com.codec.CoreCodec"),
            ..TypeItemsPlugin::new(items)
        };
        let [_, kotlin, ..] = generate_type_items(&reflect!(Core).unwrap(), &[plugin]);
        let kotlin = kotlin.1.unwrap();
        assert_eq!(
            kotlin.contains("import com.codec.CoreCodec"),
            has_import,
            "{kotlin}"
        );
    }
}

/// The record of a variant is nested in the record of its enum, so a class of the
/// namespace can have its name. A `partial class` adds members to a class.
#[test]
fn a_csharp_class_can_have_the_name_of_a_variant_or_extend_a_type() {
    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the variants only have to exist for reflection")]
    enum Shape {
        ShapeCodec(u32),
        Empty,
    }

    let plugin = TypeItemsPlugin::new(|name| {
        if name == "Shape" {
            vec![class_beside(Item::class, name, "Codec")]
        } else {
            let code = Code::raw(format!("public partial class {name} {{}}"));
            vec![Item::extension(name, code)]
        }
    });
    let [_, _, csharp, _] = generate_type_items(&reflect!(Shape, Core).unwrap(), &[plugin]);
    let csharp = csharp.1.unwrap();
    assert!(csharp.contains("sealed record ShapeCodec("), "{csharp}");
    assert!(csharp.contains("\nclass ShapeCodec {}\n"), "{csharp}");
    assert_eq!(csharp.matches("public partial class Core").count(), 2);
}

/// A type and a value can have the same name in TypeScript: a function and the
/// union type of an enum, and an interface or an alias and a constructor or match
/// function.
#[test]
fn a_typescript_type_and_a_value_can_have_one_name() {
    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the variants only have to exist for reflection")]
    enum Shape {
        Empty,
        Round(u32),
    }

    let plugin = TypeItemsPlugin::new(|name| {
        let interface = |name: &str| {
            let code = Code::raw(format!("export interface {name} {{}}"));
            Item::interface(name, code)
        };
        vec![
            Item::function(name, Code::raw(format!("export function {name}() {{}}"))),
            interface("shapeEmpty"),
            interface("matchShape"),
            Item::type_alias("shapeRound", code! { export type shapeRound = string; }),
        ]
    });
    let [.., typescript] = generate_type_items(&reflect!(Shape).unwrap(), &[plugin]);
    let typescript = typescript.1.unwrap();
    for declaration in [
        "export type Shape =",
        "export function Shape()",
        "export const shapeEmpty =",
        "export interface shapeEmpty",
        "export const shapeRound =",
        "export type shapeRound =",
        "export function matchShape<",
        "export interface matchShape",
    ] {
        assert!(typescript.contains(declaration), "{typescript}");
    }
}

/// The plugins of this crate declare functions and classes with these prefixes and
/// suffixes. A type with such a name generates if the two names are not equal, or
/// if one is a type and the other a value.
#[test]
fn types_named_like_the_items_of_the_plugins_still_generate() {
    /// In TypeScript, `serializeColor` is a type here, and the function
    /// `serializeColor` of the enum `Color` is a value.
    #[derive(Facet)]
    #[repr(C)]
    #[facet(rename = "serializeColor")]
    #[expect(dead_code, reason = "the variants only have to exist for reflection")]
    enum SerializeColor {
        Red,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the variants only have to exist for reflection")]
    enum Color {
        Red,
    }

    /// Only an enum with unit variants has a class `{Enum}Bincode` in C#.
    #[derive(Facet)]
    struct CoreBincode {
        id: u32,
    }

    /// Only C# has a class `{Type}JsonConverter`.
    #[derive(Facet)]
    struct CoreJsonConverter {
        id: u32,
    }

    let dir = tempfile::tempdir().unwrap();
    macro_rules! generate {
        ($language:ident, $registry:expr) => {
            $language::Installer::new("Example", dir.path().join(stringify!($language)))
                .plugin(BincodePlugin)
                .plugin(JsonPlugin)
                .generate(&$registry)
                .unwrap()
        };
    }
    generate!(
        swift,
        reflect!(Core, CoreBincode, CoreJsonConverter, Color).unwrap()
    );
    generate!(
        kotlin,
        reflect!(Core, CoreBincode, CoreJsonConverter, Color).unwrap()
    );
    generate!(
        csharp,
        reflect!(Core, CoreBincode, SerializeColor, Color).unwrap()
    );
    generate!(
        typescript,
        reflect!(Core, CoreBincode, CoreJsonConverter, SerializeColor, Color).unwrap()
    );
}
