//! Tests of a plugin that belongs to the module of a type
//! ([`EmitterPlugin::module_of`]), and of the installers' `check` and
//! `maybe_plugin`.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
    sync::{Arc, Mutex},
};

use facet::Facet;

use super::{
    CodeGeneratorConfig, ExternalPackage, PackageLocation,
    bincode::BincodePlugin,
    csharp,
    indent::IndentWrite,
    json::JsonPlugin,
    kotlin,
    plugin::{CompanionFile, EmitContext, EmitterPlugin, RuntimeFile},
    swift, typescript,
};
use crate::{
    self as fg, Registry, reflect,
    reflection::format::{Format, Named, QualifiedTypeName},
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
#[facet(fg::namespace = "kit")]
#[repr(C)]
#[expect(dead_code, reason = "the variants only have to exist for reflection")]
enum Color {
    Red,
    Green,
}

#[derive(Facet)]
#[facet(fg::namespace = "kit")]
#[repr(C)]
#[expect(dead_code, reason = "the variants only have to exist for reflection")]
enum Shape {
    Dot(u32),
    Empty,
}

fn request() -> QualifiedTypeName {
    QualifiedTypeName::root("Request".to_string())
}

fn row() -> QualifiedTypeName {
    QualifiedTypeName::namespaced("kit".to_string(), "Row".to_string())
}

/// A type that is not in the registry.
fn missing() -> QualifiedTypeName {
    QualifiedTypeName::root("Missing".to_string())
}

fn kit_package() -> ExternalPackage {
    ExternalPackage {
        for_namespace: "kit".to_string(),
        location: PackageLocation::Path("../kit".to_string()),
        module_name: None,
        version: None,
    }
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// Runs `$body` for each language, with `$language` as its module.
macro_rules! for_each_language {
    ($language:ident => $body:block) => {{
        {
            use swift as $language;
            $body
        }
        {
            use kotlin as $language;
            $body
        }
        {
            use csharp as $language;
            $body
        }
        {
            use typescript as $language;
            $body
        }
    }};
}

/// The hooks that were called, each with the namespaces of the modules for
/// which it was called. A hook for the package has no namespace.
type Calls = Arc<Mutex<BTreeMap<&'static str, BTreeSet<String>>>>;

/// Records each call of a hook, and belongs to the module of `module_of`.
#[derive(Debug, Clone, Default)]
struct Recorder {
    module_of: Option<QualifiedTypeName>,
    calls: Calls,
}

impl Recorder {
    fn record(&self, hook: &'static str, config: Option<&CodeGeneratorConfig>) {
        self.calls
            .lock()
            .unwrap()
            .entry(hook)
            .or_default()
            .extend(config.map(|config| config.namespace().to_string()));
    }

    /// The hooks that were called for a module, and the hooks that were called
    /// for the package.
    fn calls(&self) -> (BTreeMap<&'static str, BTreeSet<String>>, Vec<&'static str>) {
        let calls = self.calls.lock().unwrap().clone();
        let (package, module): (BTreeMap<_, _>, BTreeMap<_, _>) = calls
            .into_iter()
            .partition(|(_, modules)| modules.is_empty());
        (module, package.into_keys().collect())
    }
}

impl<L> EmitterPlugin<L> for Recorder {
    fn name(&self) -> &'static str {
        "Recorder"
    }

    fn module_of(&self) -> Option<&QualifiedTypeName> {
        self.module_of.as_ref()
    }

    fn imports(&self, config: &CodeGeneratorConfig) -> Vec<String> {
        self.record("imports", Some(config));
        vec![]
    }

    fn module_helpers(
        &self,
        _w: &mut dyn IndentWrite,
        config: &CodeGeneratorConfig,
    ) -> io::Result<()> {
        self.record("module_helpers", Some(config));
        Ok(())
    }

    fn module_footer(
        &self,
        _w: &mut dyn IndentWrite,
        config: &CodeGeneratorConfig,
    ) -> io::Result<()> {
        self.record("module_footer", Some(config));
        Ok(())
    }

    fn module_declarations(&self, config: &CodeGeneratorConfig) -> Vec<String> {
        self.record("module_declarations", Some(config));
        vec![]
    }

    fn type_annotations(&self, ctx: &EmitContext) -> Vec<String> {
        self.record("type_annotations", Some(ctx.config));
        vec![]
    }

    fn type_conformances(&self, ctx: &EmitContext) -> Vec<String> {
        self.record("type_conformances", Some(ctx.config));
        vec![]
    }

    fn has_type_body(&self, ctx: &EmitContext) -> bool {
        self.record("has_type_body", Some(ctx.config));
        false
    }

    fn type_body_preamble(&self, _w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        self.record("type_body_preamble", Some(ctx.config));
        Ok(())
    }

    fn type_body(&self, _w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        self.record("type_body", Some(ctx.config));
        Ok(())
    }

    fn after_type(&self, _w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        self.record("after_type", Some(ctx.config));
        Ok(())
    }

    fn field_annotations(&self, _field: &Named<Format>, ctx: &EmitContext) -> Vec<String> {
        self.record("field_annotations", Some(ctx.config));
        vec![]
    }

    fn enum_variant_annotations(&self, ctx: &EmitContext) -> Vec<String> {
        self.record("enum_variant_annotations", Some(ctx.config));
        vec![]
    }

    fn runtime_files(&self) -> Vec<RuntimeFile> {
        self.record("runtime_files", None);
        vec![]
    }

    fn runtime_declarations(&self) -> Vec<String> {
        self.record("runtime_declarations", None);
        vec![]
    }

    fn companion_files(&self, config: &CodeGeneratorConfig) -> Vec<CompanionFile> {
        self.record("companion_files", Some(config));
        vec![]
    }

    fn manifest_dependencies(&self) -> Vec<String> {
        self.record("manifest_dependencies", None);
        vec![]
    }

    fn target_dependencies(&self, config: &CodeGeneratorConfig) -> Vec<String> {
        self.record("target_dependencies", Some(config));
        vec![]
    }

    fn references(&self, config: &CodeGeneratorConfig) -> Vec<Format> {
        self.record("references", Some(config));
        vec![]
    }
}

/// A new hook must go in `Recorder`, or the test below does not cover it.
#[test]
fn the_recorder_has_every_hook() {
    fn hooks(source: &str, start: &str) -> BTreeSet<String> {
        let body = source.split_once(start).expect(start).1;
        let body = body.split_once("\n}\n").expect("the end of the block").0;
        body.lines()
            .filter_map(|line| line.strip_prefix("    fn "))
            .filter_map(|line| line.split('(').next())
            .map(ToString::to_string)
            .collect()
    }

    assert_eq!(
        hooks(
            include_str!("module_of_tests.rs"),
            "\nimpl<L> EmitterPlugin<L> for Recorder {"
        ),
        hooks(include_str!("plugin.rs"), "\npub trait EmitterPlugin<L>")
    );
}

/// The same hooks are called for a plugin that belongs to one module and for a
/// plugin that belongs to every module. Only the modules are different.
#[test]
fn the_hooks_for_a_module_are_called_only_in_the_module_of_the_type() {
    let registry = reflect!(Request, Row, Color, Shape).unwrap();
    let mut seen = BTreeSet::new();
    for_each_language!(language => {
        let dir = tempfile::tempdir().unwrap();
        let every = Recorder::default();
        let one = Recorder { module_of: Some(row()), ..Recorder::default() };
        language::Installer::new("Example", dir.path())
            .plugin(every.clone())
            .plugin(one.clone())
            .generate(&registry)
            .unwrap();

        let (every, every_package) = every.calls();
        let (one, one_package) = one.calls();
        assert!(every["module_footer"].len() == 2, "{every:?}");
        assert_eq!(every.keys().collect::<Vec<_>>(), one.keys().collect::<Vec<_>>());
        for (hook, modules) in one {
            assert_eq!(modules, BTreeSet::from(["kit".to_string()]), "{hook}");
            seen.insert(hook);
        }
        assert_eq!(every_package, one_package);
        assert!(one_package.contains(&"runtime_files"), "{one_package:?}");
        assert!(one_package.contains(&"manifest_dependencies"), "{one_package:?}");
        seen.extend(one_package);
    });
    // Together the languages call every hook of `Recorder` that records a call.
    assert_eq!(seen.len(), 18, "{seen:?}");
}

/// Writes `text` in the footer, and declares `name`.
#[derive(Debug, Clone)]
struct Footer {
    module_of: Option<QualifiedTypeName>,
    name: &'static str,
}

impl Footer {
    const fn of(type_name: QualifiedTypeName) -> Self {
        Self {
            module_of: Some(type_name),
            name: "footer",
        }
    }
}

impl<L> EmitterPlugin<L> for Footer {
    fn module_of(&self) -> Option<&QualifiedTypeName> {
        self.module_of.as_ref()
    }

    fn module_footer(
        &self,
        w: &mut dyn IndentWrite,
        _config: &CodeGeneratorConfig,
    ) -> io::Result<()> {
        writeln!(w, "// {}", self.name)
    }

    fn module_declarations(&self, _config: &CodeGeneratorConfig) -> Vec<String> {
        vec![self.name.to_string()]
    }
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

/// Generates `registry` with `plugins` in each language, in a folder of `dir`
/// with the name of the language.
fn generate_all(dir: &Path, registry: &Registry, plugins: &[Footer]) {
    for_each_language!(language => {
        let name = std::any::type_name::<language::Installer>()
            .split("::")
            .nth(2)
            .unwrap();
        plugins
            .iter()
            .fold(
                language::Installer::new("Example", dir.join(name)),
                |installer, plugin| installer.plugin(plugin.clone()),
            )
            .generate(registry)
            .unwrap();
    });
}

#[test]
fn one_plugin_type_can_belong_to_each_of_two_modules() {
    let dir = tempfile::tempdir().unwrap();
    generate_all(
        dir.path(),
        &reflect!(Request).unwrap(),
        &[Footer::of(request()), Footer::of(row())],
    );
    for file in MODULES.iter().flat_map(|(root, kit)| [root, kit]) {
        let source = read(dir.path(), file);
        assert_eq!(source.matches("// footer").count(), 1, "{source}");
    }
}

/// How many times `pattern` occurs in `text`. A manifest is a `String` or a JSON
/// value.
fn occurrences(text: &impl std::fmt::Display, pattern: &str) -> usize {
    text.to_string().matches(pattern).count()
}

/// Two plugins of one type return the same entry for the package manifest, and
/// the manifest has it one time.
#[test]
fn the_manifest_has_the_entry_of_two_plugins_one_time() {
    #[derive(Debug)]
    struct Shared;

    impl<L> EmitterPlugin<L> for Shared {
        fn manifest_dependencies(&self) -> Vec<String> {
            // A pair for `package.json`. The other installers do not read an
            // entry, so they write it as it is.
            vec![r#""shared-lib": "1.0.0""#.to_string()]
        }
    }

    for_each_language!(language => {
        let manifest = language::Installer::new("Example", "")
            .plugin(Shared)
            .plugin(Shared)
            .make_manifest("Example");
        assert_eq!(occurrences(&manifest, "shared-lib"), 1, "{manifest}");
    });
}

/// The types of a namespace with the name of the package are in the root module.
#[test]
fn a_namespace_with_the_name_of_the_package_is_the_root_module() {
    #[derive(Facet)]
    #[facet(fg::namespace = "Example")]
    struct Inner {
        id: u32,
    }

    let dir = tempfile::tempdir().unwrap();
    let inner = QualifiedTypeName::namespaced("Example".to_string(), "Inner".to_string());
    generate_all(
        dir.path(),
        &reflect!(Request, Inner).unwrap(),
        &[Footer::of(inner)],
    );
    for (root, kit) in MODULES {
        assert!(read(dir.path(), root).contains("// footer"), "{root}");
        assert!(!read(dir.path(), kit).contains("// footer"), "{kit}");
    }
}

/// The names that a plugin declares are checked only in the module to which it
/// belongs.
#[test]
fn a_declared_name_is_checked_only_in_the_module_of_the_type() {
    let registry = &reflect!(Request).unwrap();
    let plugin = |type_name| Footer {
        name: "Row",
        ..Footer::of(type_name)
    };
    let csharp = |type_name| {
        csharp::Installer::new("Example", "")
            .plugin(plugin(type_name))
            .check(registry)
    };
    let typescript = |type_name| {
        typescript::Installer::new("Example", "")
            .plugin(plugin(type_name))
            .check(registry)
    };
    csharp(request()).unwrap();
    typescript(request()).unwrap();
    for error in [csharp(row()).unwrap_err(), typescript(row()).unwrap_err()] {
        assert!(error.to_string().contains("would both be `Row`"), "{error}");
    }
}

/// A plugin that imports `Serde` in one module adds the dependency on the
/// runtime, and its own dependency, only to the target of that module.
#[test]
fn a_swift_target_gets_only_the_dependencies_of_its_plugins() {
    #[derive(Debug)]
    struct Dependencies;

    impl EmitterPlugin<swift::Swift> for Dependencies {
        fn module_of(&self) -> Option<&QualifiedTypeName> {
            static REQUEST: std::sync::LazyLock<QualifiedTypeName> =
                std::sync::LazyLock::new(request);
            Some(&REQUEST)
        }

        fn imports(&self, _config: &CodeGeneratorConfig) -> Vec<String> {
            vec!["Serde".to_string()]
        }

        fn target_dependencies(&self, _config: &CodeGeneratorConfig) -> Vec<String> {
            vec![r#".product(name: "Shared", package: "Shared")"#.to_string()]
        }

        fn runtime_files(&self) -> Vec<RuntimeFile> {
            EmitterPlugin::<swift::Swift>::runtime_files(&BincodePlugin)
        }
    }

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(Dependencies)
        .generate(&reflect!(Request).unwrap())
        .unwrap();
    let manifest = read(dir.path(), "Package.swift");
    assert!(
        manifest.contains(
            r#"name: "Example",
            dependencies: ["Kit", "Serde", .product(name: "Shared", package: "Shared")]"#
        ),
        "{manifest}"
    );
    assert!(
        manifest.contains("name: \"Kit\",\n            dependencies: []"),
        "{manifest}"
    );
}

/// The limit of the JSON runtime applies only where the JSON plugin writes.
#[test]
fn the_csharp_json_limit_applies_only_in_the_module_of_the_plugin() {
    #[derive(Debug)]
    struct JsonOf(QualifiedTypeName);

    impl EmitterPlugin<csharp::CSharp> for JsonOf {
        fn module_of(&self) -> Option<&QualifiedTypeName> {
            Some(&self.0)
        }

        fn runtime_declarations(&self) -> Vec<String> {
            EmitterPlugin::<csharp::CSharp>::runtime_declarations(&JsonPlugin)
        }
    }

    let mut registry = reflect!(Request).unwrap();
    registry.insert(
        QualifiedTypeName::root("Long".to_string()),
        fg::reflection::format::ContainerFormat::NewTypeStruct(
            Box::new(Format::Tuple(vec![Format::U8; 13])),
            fg::reflection::format::Doc::new(),
        ),
    );
    let check = |type_name| {
        csharp::Installer::new("Example", "")
            .plugin(JsonOf(type_name))
            .check(&registry)
    };
    check(row()).unwrap();
    assert!(
        check(request())
            .unwrap_err()
            .to_string()
            .contains("12 elements")
    );
}

/// A generator reads its registry, so it finds the type whatever the name of
/// its module is.
#[test]
fn a_generator_without_an_installer_reads_the_registry() {
    macro_rules! assert_output {
        ($($generator:path),*) => {$(
            let output = |plugin: Footer, registry: &Registry| {
                let config = CodeGeneratorConfig::new("other".to_string());
                let mut out = Vec::new();
                <$generator>::new(&config)
                    .with_plugins(vec![Arc::new(plugin)])
                    .output(&mut out, registry)
                    .unwrap();
                String::from_utf8(out).unwrap()
            };
            let registry = &reflect!(Row).unwrap();
            assert!(output(Footer::of(row()), registry).contains("// footer"));
            assert!(!output(Footer::of(request()), registry).contains("// footer"));
        )*};
    }
    assert_output!(
        swift::SwiftCodeGenerator,
        kotlin::KotlinCodeGenerator,
        csharp::CSharpCodeGenerator,
        typescript::TypeScriptCodeGenerator
    );
}

#[test]
fn the_type_must_be_in_the_registry() {
    let registry = &reflect!(Request).unwrap();
    for_each_language!(language => {
        let dir = tempfile::tempdir().unwrap();
        let error = language::Installer::new("Example", dir.path())
            .plugin(BincodePlugin)
            .plugin(Footer::of(missing()))
            .generate(registry)
            .unwrap_err()
            .to_string();
        assert!(
            error.ends_with(
                ": plugin `Footer` belongs to the module of type `Missing` in the root \
                 namespace, which is not in the registry"
            ),
            "{error}"
        );
        assert!(dir.path().read_dir().unwrap().next().is_none());
    });
}

#[test]
fn an_external_package_must_not_supply_the_type() {
    let registry = &reflect!(Request).unwrap();
    for_each_language!(language => {
        let dir = tempfile::tempdir().unwrap();
        let error = language::Installer::new("Example", dir.path())
            .external_packages(&[kit_package()])
            .plugin(Footer::of(row()))
            .generate(registry)
            .unwrap_err()
            .to_string();
        assert!(
            error.ends_with(
                ": plugin `Footer` belongs to the module of type `Row` in namespace \"kit\", \
                 which an external package supplies, so the plugin would not write anything"
            ),
            "{error}"
        );
        assert!(dir.path().read_dir().unwrap().next().is_none());
    });
}

/// `check` gives the error that `generate` gives, and does not write anything.
#[test]
fn check_runs_the_checks_and_does_not_write() {
    let registry = &reflect!(Request).unwrap();
    for_each_language!(language => {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out");
        let installer = |type_name| {
            language::Installer::new("Example", &out)
                .plugin(BincodePlugin)
                .plugin(Footer::of(type_name))
        };
        let checked = installer(missing()).check(registry).unwrap_err();
        let generated = installer(missing()).generate(registry).unwrap_err();
        assert_eq!(checked.to_string(), generated.to_string());
        assert!(!out.exists());

        let valid = installer(request());
        valid.check(registry).unwrap();
        valid.check(registry).unwrap();
        assert!(!out.exists());
        valid.generate(registry).unwrap();

        // The check leaves nothing in the installer that changes the output.
        let unchecked = dir.path().join("unchecked");
        language::Installer::new("Example", &unchecked)
            .plugin(BincodePlugin)
            .plugin(Footer::of(request()))
            .generate(registry)
            .unwrap();
        assert_eq!(contents(&out), contents(&unchecked));
    });
}

/// The files below `dir`, with their contents.
fn contents(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut directories = vec![dir.to_path_buf()];
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                directories.push(path);
            } else {
                let name = path.strip_prefix(dir).unwrap().display().to_string();
                files.insert(name, std::fs::read(path).unwrap());
            }
        }
    }
    files
}

/// An error from a hook that writes code occurs only in `generate`.
#[test]
fn check_does_not_find_an_error_from_a_hook_that_writes() {
    #[derive(Debug)]
    struct Fails;

    impl<L> EmitterPlugin<L> for Fails {
        fn after_type(&self, _w: &mut dyn IndentWrite, _ctx: &EmitContext) -> io::Result<()> {
            Err(io::Error::other("no code"))
        }
    }

    let registry = &reflect!(Request).unwrap();
    for_each_language!(language => {
        let dir = tempfile::tempdir().unwrap();
        let installer = language::Installer::new("Example", dir.path()).plugin(Fails);
        installer.check(registry).unwrap();
        assert_eq!(installer.generate(registry).unwrap_err().to_string(), "no code");
    });
}

#[test]
fn an_optional_plugin_is_added_if_there_is_one() {
    let registry = &reflect!(Request).unwrap();
    for_each_language!(language => {
        for plugin in [Some(Recorder::default()), None] {
            let recorder = plugin.clone().unwrap_or_default();
            let dir = tempfile::tempdir().unwrap();
            language::Installer::new("Example", dir.path())
                .maybe_plugin(plugin.clone())
                .generate(registry)
                .unwrap();
            let (calls, _) = recorder.calls();
            assert_eq!(!calls.is_empty(), plugin.is_some());
        }
    });
}
