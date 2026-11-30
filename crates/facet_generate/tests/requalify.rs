//! Tests of the public respelling API, from outside the crate: the
//! [`Requalify`] trait and `CSharpConfig::requalify_enums`.
//!
//! A plugin test that calls one hook directly must give the hook what the
//! generator gives it: a config whose enum sets are respelled, and a container
//! whose formats are respelled. Each test does this through [`Requalify`]
//! alone, generically over the language. It then compares the result with what
//! the real generator hands a plugin and writes.
//!
//! The registry has a root module and a `kit` namespace. The structs in both
//! reference the ROOT all-unit enum `Event` and the `kit` all-unit enum
//! `Status`, so each language must respell some of the names.

#![cfg(all(
    feature = "swift",
    feature = "kotlin",
    feature = "typescript",
    feature = "csharp"
))]

use std::{
    collections::BTreeMap,
    io,
    sync::{Arc, Mutex},
};

use facet_generate::{
    Registry,
    generation::{
        CodeGeneratorConfig, Container,
        bincode::BincodePlugin,
        csharp::{self, CSharp, CSharpCodeGenerator, CSharpConfig},
        indent::{IndentConfig, IndentWrite, IndentedWriter},
        kotlin::{self, Kotlin, KotlinCodeGenerator},
        module,
        plugin::{EmitContext, EmitterPlugin, Requalify},
        swift::{self, Swift, SwiftCodeGenerator},
        typescript::{self, TypeScript, TypeScriptCodeGenerator},
    },
    reflection::format::{
        ContainerFormat, Doc, EnumTagging, Format, FormatHolder as _, Named, QualifiedTypeName,
        VariantFormat,
    },
};

fn root(name: &str) -> QualifiedTypeName {
    QualifiedTypeName::root(name.to_string())
}

fn kit(name: &str) -> QualifiedTypeName {
    QualifiedTypeName::namespaced("kit".to_string(), name.to_string())
}

fn field(name: &str, type_name: QualifiedTypeName) -> Named<Format> {
    Named {
        name: name.to_string(),
        doc: Doc::new(),
        value: Format::TypeName(type_name),
    }
}

fn unit_enum(variants: &[&str]) -> ContainerFormat {
    let variants = variants
        .iter()
        .enumerate()
        .map(|(index, name)| {
            (
                u32::try_from(index).unwrap(),
                Named {
                    name: (*name).to_string(),
                    doc: Doc::new(),
                    value: VariantFormat::Unit,
                },
            )
        })
        .collect();
    ContainerFormat::Enum(variants, EnumTagging::External, Doc::new())
}

fn registry() -> Registry {
    Registry::from([
        (root("Event"), unit_enum(&["Increment", "Decrement"])),
        (
            root("Holder"),
            ContainerFormat::Struct(
                vec![
                    field("event", root("Event")),
                    field("row", kit("Row")),
                    field("status", kit("Status")),
                ],
                Doc::new(),
            ),
        ),
        (
            kit("Row"),
            ContainerFormat::Struct(
                vec![
                    field("event", root("Event")),
                    field("status", kit("Status")),
                ],
                Doc::new(),
            ),
        ),
        (kit("Status"), unit_enum(&["Online"])),
    ])
}

/// Records the config that the generator hands a plugin.
#[derive(Debug, Default)]
struct Capture(Mutex<Option<CodeGeneratorConfig>>);

impl<L> EmitterPlugin<L> for Capture {
    fn after_type(&self, _w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        *self.0.lock().unwrap() = Some(ctx.config.clone());
        Ok(())
    }
}

/// One module: the config before generation, its registry, the config that
/// the plugin saw, and the generated source.
struct Generated {
    config: CodeGeneratorConfig,
    registry: Registry,
    seen: CodeGeneratorConfig,
    output: String,
}

/// Splits the registry into modules under `package`, configures each one as
/// the language's installer does, and generates it.
fn generate<L: 'static>(
    package: &str,
    configure: impl Fn(&CodeGeneratorConfig) -> CodeGeneratorConfig,
    output: impl Fn(&CodeGeneratorConfig, &Registry, Vec<Arc<dyn EmitterPlugin<L>>>) -> String,
) -> BTreeMap<String, Generated>
where
    BincodePlugin: EmitterPlugin<L>,
{
    module::split(package, &registry())
        .into_iter()
        .map(|(module, registry)| {
            let config = configure(module.config());
            let capture = Arc::new(Capture::default());
            let output = output(
                &config,
                &registry,
                vec![Arc::new(BincodePlugin), capture.clone()],
            );
            let seen = capture.0.lock().unwrap().clone().unwrap();
            let name = config.module_name().to_string();
            let generated = Generated {
                config,
                registry,
                seen,
                output,
            };
            (name, generated)
        })
        .collect()
}

/// The config for `registry`, completed and respelled as the generator does
/// before it calls a hook.
fn respelled_config<L: Requalify>(
    config: &CodeGeneratorConfig,
    registry: &Registry,
) -> CodeGeneratorConfig {
    let mut config = config.clone();
    config.update_from(registry);
    L::requalify_enums(&mut config, registry);
    config
}

/// `registry` with every type reference respelled, as the generator does
/// before it calls a hook. The keys stay in registry spelling.
fn respelled_registry<L: Requalify>(config: &CodeGeneratorConfig, registry: &Registry) -> Registry {
    let mut registry = registry.clone();
    for format in registry.values_mut() {
        format
            .visit_mut(&mut |format| {
                if let Format::TypeName(name) = format {
                    *name = L::requalify(config, name);
                }
                Ok(())
            })
            .unwrap();
    }
    registry
}

/// Each line of `text`, without the indentation.
fn unindented(text: &str) -> String {
    text.lines().map(str::trim).collect::<Vec<_>>().join("\n")
}

/// Checks each module of `generated` with the API of `L`:
///
/// - `requalify_enums` gives the enum sets that the generator gives a plugin.
/// - `type_body`, called on its own with a respelled context, writes what the
///   generator writes for the struct of the module.
fn check<L: Requalify>(
    generated: &BTreeMap<String, Generated>,
    plugin: &dyn EmitterPlugin<L>,
    struct_name: impl Fn(&str) -> QualifiedTypeName,
) {
    for (module_name, module) in generated {
        let config = respelled_config::<L>(&module.config, &module.registry);
        assert_eq!(
            config.enum_type_names, module.seen.enum_type_names,
            "enum_type_names in {module_name}"
        );
        assert_eq!(
            config.unit_variant_enums, module.seen.unit_variant_enums,
            "unit_variant_enums in {module_name}"
        );

        let registry = respelled_registry::<L>(&config, &module.registry);
        let name = struct_name(module_name);
        let format = &registry[&name];
        let container = Container::from((&name, format));
        let ctx = EmitContext::top_level(&container, &config);

        let mut buffer = Vec::new();
        plugin
            .type_body(
                &mut IndentedWriter::new(&mut buffer, IndentConfig::Space(4)),
                &ctx,
            )
            .unwrap();
        let body = String::from_utf8(buffer).unwrap();

        assert!(!body.trim().is_empty(), "type_body wrote nothing");
        assert!(
            unindented(&module.output).contains(&unindented(&body)),
            "expected\n{body}\nin\n{}",
            module.output
        );
    }
}

/// The struct of each module of the registry.
fn holder_or_row(root_module: &str) -> impl Fn(&str) -> QualifiedTypeName {
    let root_module = root_module.to_string();
    move |module_name| {
        if module_name == root_module {
            root("Holder")
        } else {
            kit("Row")
        }
    }
}

/// Configures a module as the Swift and TypeScript installers do.
fn with_root_package(package: &str) -> impl Fn(&CodeGeneratorConfig) -> CodeGeneratorConfig {
    move |config| {
        let mut config = config.clone();
        if config.module_name() != package {
            config.parent = Some(package.to_string());
        }
        config
    }
}

#[test]
fn swift_hook_with_respelled_context() {
    let generated = generate::<Swift>(
        "SharedTypes",
        with_root_package("SharedTypes"),
        |config, registry, plugins| {
            let mut output = Vec::new();
            SwiftCodeGenerator::new(config)
                .with_plugins(plugins)
                .output(&mut output, registry)
                .unwrap();
            String::from_utf8(output).unwrap()
        },
    );
    check::<Swift>(&generated, &BincodePlugin, holder_or_row("SharedTypes"));
}

#[test]
fn kotlin_hook_with_respelled_context() {
    let generated = generate::<Kotlin>(
        "com.example",
        |config| config.clone().with_parent("com.example"),
        |config, registry, plugins| {
            let mut output = Vec::new();
            KotlinCodeGenerator::new(config)
                .with_plugins(plugins)
                .output(&mut output, registry)
                .unwrap();
            String::from_utf8(output).unwrap()
        },
    );
    check::<Kotlin>(&generated, &BincodePlugin, holder_or_row("com.example"));
}

#[test]
fn typescript_hook_with_respelled_context() {
    let generated = generate::<TypeScript>(
        "example",
        with_root_package("example"),
        |config, registry, plugins| {
            let mut output = Vec::new();
            TypeScriptCodeGenerator::new(config)
                .with_plugins(plugins)
                .output(&mut output, registry)
                .unwrap();
            String::from_utf8(output).unwrap()
        },
    );
    check::<TypeScript>(&generated, &BincodePlugin, holder_or_row("example"));
}

#[test]
fn csharp_hook_with_respelled_context() {
    let generated = generate::<CSharp>(
        "Example.Shared",
        |config| config.clone().with_parent("Example.Shared"),
        |config, registry, plugins| {
            let mut output = Vec::new();
            CSharpCodeGenerator::new(config)
                .with_plugins(plugins)
                .output(&mut output, registry)
                .unwrap();
            String::from_utf8(output).unwrap()
        },
    );
    check::<CSharp>(&generated, &BincodePlugin, holder_or_row("Example.Shared"));
}

/// The trait's `requalify` and `requalify_format` are the language's free
/// functions.
#[test]
fn trait_functions_match_the_free_functions() {
    fn names<L: Requalify>(config: &CodeGeneratorConfig) -> (QualifiedTypeName, Format) {
        let name = L::requalify(config, &root("Event"));
        let mut format = Format::Option(Box::new(Format::TypeName(kit("Status"))));
        L::requalify_format(config, &mut format);
        (name, format)
    }

    fn free(
        config: &CodeGeneratorConfig,
        requalify: fn(&CodeGeneratorConfig, &QualifiedTypeName) -> QualifiedTypeName,
        requalify_format: fn(&CodeGeneratorConfig, &mut Format),
    ) -> (QualifiedTypeName, Format) {
        let name = requalify(config, &root("Event"));
        let mut format = Format::Option(Box::new(Format::TypeName(kit("Status"))));
        requalify_format(config, &mut format);
        (name, format)
    }

    let splits = module::split("example", &registry());
    let kit_config = splits
        .keys()
        .map(|module| module.config().clone())
        .find(|config| config.module_name() == "kit")
        .unwrap()
        .with_parent("example");

    assert_eq!(
        names::<Swift>(&kit_config),
        free(&kit_config, swift::requalify, swift::requalify_format)
    );
    assert_eq!(
        names::<Kotlin>(&kit_config),
        free(&kit_config, kotlin::requalify, kotlin::requalify_format)
    );
    assert_eq!(
        names::<TypeScript>(&kit_config),
        free(
            &kit_config,
            typescript::requalify,
            typescript::requalify_format
        )
    );
    assert_eq!(
        names::<CSharp>(&kit_config),
        free(&kit_config, csharp::requalify, csharp::requalify_format)
    );
}

/// Without mappings, `CSharpConfig::requalify_enums` gives the enum sets of
/// the trait method.
#[test]
fn csharp_config_requalify_enums_without_mappings_matches_the_trait() {
    let splits = module::split("example", &registry());
    let kit_config = splits
        .keys()
        .map(|module| module.config().clone())
        .find(|config| config.module_name() == "kit")
        .unwrap()
        .with_parent("example");

    let mut mapped = kit_config.clone();
    mapped.update_from(&registry());
    CSharpConfig::default().requalify_enums(&mut mapped, &registry());

    let mut by_trait = kit_config;
    by_trait.update_from(&registry());
    CSharp::requalify_enums(&mut by_trait, &registry());

    assert_eq!(mapped.enum_type_names, by_trait.enum_type_names);
    assert_eq!(mapped.unit_variant_enums, by_trait.unit_variant_enums);
}

/// With a mapping, `CSharpConfig::requalify_enums` respells a mapped enum
/// with its CLR namespace, as `CSharpConfig::requalify` does.
#[test]
fn csharp_config_requalify_enums_uses_the_mappings() {
    let csharp_config = CSharpConfig::default().external_namespace("kit", "Company.Kit");
    let mut config = CodeGeneratorConfig::new("Example".to_string());
    let registry = registry();
    config.update_from(&registry);
    csharp_config.requalify_enums(&mut config, &Registry::new());

    let status = csharp_config.requalify(&config, &kit("Status"));
    assert_eq!(
        status,
        QualifiedTypeName::namespaced("global::Company.Kit".to_string(), "Status".to_string())
    );
    assert!(config.is_unit_enum(&status));
}
