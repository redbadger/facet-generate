//! Tests of how an error message refers to a plugin.
//!
//! A message has the short name of the plugin's type. It does not have the
//! `Debug` output of the plugin, which can hold a large amount of data.

use std::{fmt::Debug, io, marker::PhantomData};

use facet::Facet;

use super::{
    CodeGeneratorConfig, bincode::BincodePlugin, csharp, indent::IndentWrite, json::JsonPlugin,
    kotlin, plugin::EmitterPlugin, swift, typescript,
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
    fn references(&self, _config: &CodeGeneratorConfig) -> Vec<Format> {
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
fn a_format_with_an_unknown_type() {
    let plugin = Verbose {
        formats: vec![missing()],
        ..Verbose::default()
    };
    assert_eq!(
        swift_error(plugin, &reflect!(App).unwrap()),
        "plugin Verbose declares that module `Example` references `ROOT::Missing`, \
         which is not a type in the registry"
    );
}

#[test]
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
fn a_plugin_with_type_arguments() {
    let error = swift_error(Generic::<Verbose>(PhantomData), &reflect!(App).unwrap());
    assert!(
        error.starts_with("plugin Generic declares that module `Example`"),
        "{error}"
    );
}

#[derive(Debug)]
struct Generic<T>(PhantomData<T>);

impl<L, T: Debug> EmitterPlugin<L> for Generic<T> {
    fn references(&self, _config: &CodeGeneratorConfig) -> Vec<Format> {
        vec![missing()]
    }
}

/// The name that an error message uses, from a plugin behind a trait object.
fn name_of(plugin: &dyn EmitterPlugin<swift::Swift>) -> String {
    plugin.name().to_string()
}

#[test]
fn the_default_name_is_the_last_segment_of_the_type() {
    #[derive(Debug)]
    struct Array<const N: usize>;
    impl<L, const N: usize> EmitterPlugin<L> for Array<N> {}

    assert_eq!(name_of(&BincodePlugin), "BincodePlugin");
    assert_eq!(name_of(&JsonPlugin), "JsonPlugin");
    assert_eq!(name_of(&Verbose::default()), "Verbose");
    assert_eq!(name_of(&Array::<3>), "Array");
    assert_eq!(name_of(&Generic::<Verbose>(PhantomData)), "Generic");
    assert_eq!(
        name_of(&Generic::<Generic<Verbose>>(PhantomData)),
        "Generic"
    );
    assert_eq!(
        name_of(&Generic::<(Verbose, [Verbose; 2])>(PhantomData)),
        "Generic"
    );
    assert_eq!(
        name_of(&Generic::<fn(Verbose) -> Verbose>(PhantomData)),
        "Generic"
    );
}

/// The path of a type that a method declares can start with a bracket.
#[test]
fn the_default_name_of_a_plugin_that_a_method_declares() {
    trait Make {
        fn name(&self) -> String;
    }

    impl<T> Make for Option<T> {
        fn name(&self) -> String {
            #[derive(Debug)]
            struct Local;
            impl<L> EmitterPlugin<L> for Local {}

            name_of(&Local)
        }
    }

    assert_eq!(Some(1).name(), "Local");
}

/// A plugin can tell two instantiations apart.
#[test]
fn a_plugin_can_give_its_own_name() {
    #[derive(Debug)]
    struct Renamed;

    impl<L> EmitterPlugin<L> for Renamed {
        fn name(&self) -> &'static str {
            "Generic<Verbose>"
        }

        fn references(&self, _config: &CodeGeneratorConfig) -> Vec<Format> {
            vec![missing()]
        }
    }

    let error = swift_error(Renamed, &reflect!(App).unwrap());
    assert!(
        error.starts_with("plugin Generic<Verbose> declares that module `Example`"),
        "{error}"
    );
}
