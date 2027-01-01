//! Tests of how an error message refers to a plugin.
//!
//! A message has the short name of the plugin's type. It does not have the
//! `Debug` output of the plugin, which can hold a large amount of data.

use std::{fmt::Debug, io, marker::PhantomData};

use facet::Facet;

use super::{
    CodeGeneratorConfig, csharp, indent::IndentWrite, kotlin, plugin::EmitterPlugin, swift,
    typescript,
};
use crate::{
    Registry, reflect,
    reflection::format::{Format, QualifiedTypeName},
};

/// A plugin with a long `Debug` output.
#[derive(Debug, Default)]
struct Verbose {
    formats: Vec<Format>,
    declarations: Vec<&'static str>,
    helpers: &'static str,
}

impl<L> EmitterPlugin<L> for Verbose {
    fn referenced_formats(&self, _config: &CodeGeneratorConfig) -> Vec<Format> {
        self.formats.clone()
    }

    fn module_declarations(&self, _config: &CodeGeneratorConfig) -> Vec<String> {
        self.declarations.iter().map(ToString::to_string).collect()
    }

    fn module_helpers(
        &self,
        w: &mut dyn IndentWrite,
        _config: &CodeGeneratorConfig,
    ) -> io::Result<()> {
        w.write_all(self.helpers.as_bytes())
    }
}

#[derive(Facet)]
struct App {
    id: u32,
}

#[derive(Facet)]
struct AppBincode {
    id: u32,
}

#[derive(Facet)]
#[repr(C)]
#[expect(dead_code, reason = "the variants only have to exist for reflection")]
enum Color {
    Red,
}

fn missing() -> Format {
    Format::TypeName(QualifiedTypeName::root("Missing".to_string()))
}

fn swift_error(plugin: impl EmitterPlugin<swift::Swift> + 'static, registry: &Registry) -> String {
    swift::Installer::new("Example", tempfile::tempdir().unwrap().path())
        .plugin(plugin)
        .generate(registry)
        .unwrap_err()
        .to_string()
}

fn typescript_error(
    plugin: impl EmitterPlugin<typescript::TypeScript> + 'static,
    registry: &Registry,
) -> String {
    typescript::Installer::new("example", tempfile::tempdir().unwrap().path())
        .plugin(plugin)
        .generate(registry)
        .unwrap_err()
        .to_string()
}

fn kotlin_error(
    plugin: impl EmitterPlugin<kotlin::Kotlin> + 'static,
    registry: &Registry,
) -> String {
    kotlin::Installer::new("com.example", tempfile::tempdir().unwrap().path())
        .plugin(plugin)
        .generate(registry)
        .unwrap_err()
        .to_string()
}

fn csharp_error(
    plugin: impl EmitterPlugin<csharp::CSharp> + 'static,
    registry: &Registry,
) -> String {
    csharp::Installer::new("Example", tempfile::tempdir().unwrap().path())
        .plugin(plugin)
        .generate(registry)
        .unwrap_err()
        .to_string()
}

#[test]
#[ignore = "#441"]
fn a_format_with_an_unknown_type() {
    let plugin = Verbose {
        formats: vec![missing()],
        ..Verbose::default()
    };
    assert_eq!(
        swift_error(plugin, &reflect!(App).unwrap()),
        "plugin Verbose declares that module `Example` uses a format that references `ROOT::Missing`, \
         which is not a type in the registry"
    );
}

#[test]
#[ignore = "#441"]
fn a_format_that_the_language_cannot_declare() {
    let registry = reflect!(App).unwrap();
    let plugin = |format| Verbose {
        formats: vec![format],
        ..Verbose::default()
    };
    let option = |format| Format::Option(Box::new(format));

    let errors = [
        swift_error(plugin(Format::Set(Box::new(Format::Unit))), &registry),
        kotlin_error(plugin(Format::Tuple(vec![Format::U8; 13])), &registry),
        csharp_error(plugin(option(option(Format::U8))), &registry),
    ];
    let starts = [
        "Swift: plugin Verbose declares that module `Example` uses a set",
        "Kotlin: plugin Verbose declares that module `com.example` uses a tuple",
        "C#: plugin Verbose declares that module `Example` uses an `Option<Option<T>>`",
    ];
    for (error, start) in errors.iter().zip(starts) {
        assert!(error.starts_with(start), "{error}");
    }
}

#[test]
#[ignore = "#441"]
fn a_csharp_class() {
    let declares = |name| Verbose {
        declarations: vec![name],
        ..Verbose::default()
    };
    assert_eq!(
        csharp_error(declares("App"), &reflect!(App).unwrap()),
        "C#: type `App` in the root namespace and the class `App` that `Verbose` declares \
         would both be `App`; rename one of them with #[facet(rename = \"...\")]"
    );
    assert_eq!(
        csharp_error(declares("AppBincode"), &reflect!(App, AppBincode).unwrap()),
        "C#: type `AppBincode` in the root namespace and the class `AppBincode` that `Verbose` \
         writes for the type `App` in the root namespace would both be `AppBincode`; rename one of \
         them with #[facet(rename = \"...\")]"
    );
}

#[test]
#[ignore = "#441"]
fn a_typescript_value() {
    let registry = reflect!(Color).unwrap();
    assert_eq!(
        typescript_error(
            Verbose {
                declarations: vec!["paint", "paint"],
                ..Verbose::default()
            },
            &registry
        ),
        "TypeScript: `paint`, which `Verbose` declares and `paint`, which `Verbose` declares \
         would both be `paint`; rename a type with #[facet(rename = \"...\")]"
    );
    assert_eq!(
        typescript_error(
            Verbose {
                declarations: vec!["serializeColor"],
                helpers: "function serializeColor() {}\n",
                ..Verbose::default()
            },
            &registry
        ),
        "TypeScript: the function `serializeColor` that `Verbose` writes for the enum `Color` \
         and the module helper `serializeColor` of `Verbose` would both be `serializeColor`; \
         rename a type with #[facet(rename = \"...\")]"
    );
}

/// The type arguments are not a part of the name.
#[test]
#[ignore = "#441"]
fn a_plugin_with_type_arguments() {
    #[derive(Debug)]
    struct Generic<T>(PhantomData<T>);

    impl<L, T: Debug> EmitterPlugin<L> for Generic<T> {
        fn referenced_formats(&self, _config: &CodeGeneratorConfig) -> Vec<Format> {
            vec![missing()]
        }
    }

    let error = swift_error(Generic::<Verbose>(PhantomData), &reflect!(App).unwrap());
    assert!(
        error.starts_with("plugin Generic declares that module `Example`"),
        "{error}"
    );
}
