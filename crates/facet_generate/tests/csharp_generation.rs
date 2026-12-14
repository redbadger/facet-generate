#![cfg(feature = "csharp")]
#![allow(
    clippy::use_self,
    reason = "A fixture names its own type, as user code does."
)]

use std::{path::Path, process::Command};

use facet::Facet;
use facet_generate as fg;
use facet_generate::{
    Registry,
    generation::{
        ExternalPackage, PackageLocation, bincode::BincodePlugin, csharp, indent, json::JsonPlugin,
    },
    reflect,
};
use serde::{Deserialize, Serialize};
use tempfile::{TempDir, tempdir};

pub mod common;

fn dotnet_build(dir: &TempDir) {
    dotnet_build_with(dir, &[]);
}

/// Builds the project in `dir`, passing `args` to `dotnet build`.
///
/// The build makes each nullable warning of the compiler an error. Thus a
/// class property that is not optional must be `required` (CS8618, #386), and
/// a converter must not give a value that can be `null` to a parameter that
/// does not allow `null` (CS8604, #399). The build does not make all warnings
/// errors, because the `NuGet` audit and the SDK analyzers give warnings that
/// change with the date and with the SDK. A `-warnaserror:` switch in `args`
/// adds to this property.
fn dotnet_build_with(dir: impl AsRef<Path>, args: &[&str]) {
    // Turn off MSBuild node reuse and the shared compiler server, so that
    // `dotnet` leaves no processes behind after the test. Leftover processes
    // are a suspect in crashes of concurrent `swift` processes on the Linux runner.
    let status = Command::new("dotnet")
        .arg("build")
        .args(["-nodeReuse:false", "-p:UseSharedCompilation=false"])
        .arg("-p:WarningsAsErrors=nullable")
        .args(args)
        .current_dir(dir)
        .env("DOTNET_SKIP_FIRST_TIME_EXPERIENCE", "1")
        .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
        .env("DOTNET_NOLOGO", "1")
        .env("MSBUILDDISABLENODEREUSE", "1")
        .status()
        .unwrap();
    assert!(status.success(), "dotnet build failed");
}

#[test]
fn test_that_csharp_code_compiles_with_bincode() {
    let registry = common::get_registry();
    let dir = tempdir().unwrap();

    csharp::Installer::new("Example.Testing", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();

    dotnet_build(&dir);
}

#[test]
fn test_that_csharp_code_with_keyword_fields_compiles_with_bincode() {
    #[derive(Facet)]
    #[allow(clippy::struct_excessive_bools)]
    struct KeywordFields {
        event: bool,
        lock: bool,
        class: bool,
        namespace: bool,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum KeywordVariant {
        Values { event: bool, lock: bool },
    }

    let registry = reflect!(KeywordFields, KeywordVariant).unwrap();
    let dir = tempdir().unwrap();

    csharp::Installer::new("Example.Testing", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();

    dotnet_build(&dir);
}

#[test]
fn test_that_csharp_code_compiles_with_optional_c_style_enums() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum ContactGroup {
        Align,
        Partner,
    }

    #[derive(Facet)]
    struct ContactFilter {
        group: Option<ContactGroup>,
        groups: Vec<Option<ContactGroup>>,
    }

    let registry = reflect!(ContactFilter).unwrap();
    let dir = tempdir().unwrap();

    csharp::Installer::new("Example.Testing", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();

    dotnet_build(&dir);
}

#[test]
fn test_that_csharp_code_compiles_with_json() {
    let registry = common::get_registry();
    let dir = tempdir().unwrap();

    csharp::Installer::new("Example.Testing", &dir)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();

    dotnet_build(&dir);
}

#[test]
fn test_that_csharp_code_compiles_without_serialization() {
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
    let dir = tempdir().unwrap();

    csharp::Installer::new("Example.Testing", &dir)
        .generate(&registry)
        .unwrap();

    dotnet_build(&dir);
}

#[test]
fn test_that_csharp_code_compiles_with_primitive_types() {
    type Test = common::PrimitiveTypes;

    let registry = reflect!(Test).unwrap();
    let dir = tempdir().unwrap();

    csharp::Installer::new("Example.Testing", &dir)
        .generate(&registry)
        .unwrap();

    dotnet_build(&dir);
}

#[test]
fn test_csharp_code_with_external_definitions() {
    #[derive(Facet, Debug, Serialize, Deserialize, PartialEq)]
    #[repr(C)]
    pub enum TestData {
        Tree(#[facet(fg::namespace = "foo")] common::Tree<Box<common::SerdeData>>),
        // The tree holds `SerdeData` in `foo`, so this field must also put it in `foo`.
        SerdeData(#[facet(fg::namespace = "foo")] common::SerdeData),
    }

    let registry = reflect!(TestData).unwrap();
    let dir = tempdir().unwrap();
    let source_dir = dir.path().to_path_buf().join("testing");

    let generator = csharp::Installer::new("Example.Testing", &source_dir);

    // Just verify code generation succeeds with external namespaces.
    // We can't compile because the external types don't have real implementations,
    // but we can verify the generated source references them correctly.
    generator.generate(&registry).unwrap();

    let generated = std::fs::read_to_string(source_dir.join("Example/Testing/Testing.cs")).unwrap();
    assert!(
        generated.contains("Example.Testing.Foo"),
        "Generated code should reference external namespace: {generated}"
    );
}

/// A type named `Set` must not break the generated namespace, and the
/// `using`-imported collection types must stay reachable.
#[test]
fn test_that_csharp_code_shadowing_builtin_names_compiles_with_bincode() {
    let registry = common::get_shadowing_registry();
    let dir = tempdir().unwrap();

    csharp::Installer::new("Example.Testing", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();

    dotnet_build(&dir);
}

/// The JSON converters of types shadowing builtins still reach them.
#[test]
fn test_that_csharp_code_shadowing_builtin_names_compiles_with_json() {
    let registry = common::get_shadowing_registry();
    let dir = tempdir().unwrap();

    csharp::Installer::new("Example.Testing", &dir)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();

    dotnet_build(&dir);
}

/// Types named like the `System.Text.Json` and runtime types a JSON converter
/// names, or like the members it inherits from `JsonConverter<T>`, which the
/// converter reaches through their qualified names.
#[test]
fn test_that_csharp_code_shadowing_json_converter_names_compiles_with_json() {
    #[derive(Facet)]
    #[allow(dead_code)]
    struct Utf8JsonReader {
        r#type: Type,
        options: Option<JsonSerializerOptions>,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Type {
        A,
        B,
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    struct Utf8JsonWriter(u8);

    #[derive(Facet)]
    struct JsonSerializerOptions;

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Read {
        Write(Write),
        Other { writer: Utf8JsonWriter },
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    struct Write {
        reader: Vec<Utf8JsonReader>,
        json_enum: Option<JsonEnum>,
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    struct JsonEnum {
        json_helpers: JsonHelpers,
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    struct JsonHelpers(u8, Type);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&reflect!(Read).unwrap())
        .unwrap();

    dotnet_build(&dir);
}

/// A unit-only enum from another namespace goes through its helper class,
/// qualified like the type (`Example.Kit.PresenceBincode`), and the ROOT
/// `Unit` struct, which shadows the runtime's `Unit` in the `Kit` namespace
/// too, makes that namespace qualify it.
///
/// A reference out of a namespaced module, to a sibling namespace
/// (`Example.B.Status` from `Example.A`) or to a ROOT type (`Example.Shared`
/// from `Example.Kv`), is rooted at the root package rather than at the
/// referring module, with an undotted root package and with a dotted one.
#[test]
fn test_that_csharp_code_with_types_from_other_namespaces_compiles() {
    for registry in [
        common::across_namespaces::get_registry(),
        common::across_namespaces::get_sibling_registry(),
        common::across_namespaces::to_root::get_registry(),
        common::across_namespaces::inherited::get_registry(),
    ] {
        let dir = tempdir().unwrap();
        csharp::Installer::new("Example", &dir)
            .plugin(BincodePlugin)
            .generate(&registry)
            .unwrap();
        dotnet_build(&dir);

        let dir = tempdir().unwrap();
        csharp::Installer::new("Example", &dir)
            .plugin(JsonPlugin)
            .generate(&registry)
            .unwrap();
        dotnet_build(&dir);
    }

    for registry in [
        common::across_namespaces::get_sibling_registry(),
        common::across_namespaces::to_root::get_registry(),
    ] {
        let dir = tempdir().unwrap();
        csharp::Installer::new("Company.Models", &dir)
            .plugin(BincodePlugin)
            .generate(&registry)
            .unwrap();
        dotnet_build(&dir);
    }
}

/// A root package whose last segment is also a namespace, spelled the same
/// (`Example.kv` and `kv`): the root module's references into `kv` are to
/// `Example.Kv.Kv`, not bare names in the root module's own namespace, while
/// `kv`'s own references and its references to ROOT stay where they were
/// (#164).
#[test]
fn test_that_csharp_code_compiles_when_the_package_ends_in_a_namespace() {
    let registry = common::across_namespaces::to_root::get_registry();

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example.kv", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example.kv", &dir)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);
}

/// Types whose properties share a name with a type the generated code calls a
/// static member of (redbadger/facet-generate#159).
///
/// A simple name in a C# member binds to a property or nested type of the
/// enclosing class before it reaches a type of the namespace, so each of these
/// hid the type (or helper class) a static call was made on, unless the call
/// is written through a name a property can't hide.
#[allow(dead_code)]
mod named_like_types {
    use facet::Facet;

    #[derive(Facet)]
    pub struct Presence {
        pub x: u32,
    }

    #[derive(Facet)]
    #[repr(C)]
    pub enum Mood {
        Happy,
        Sad,
    }

    /// `Presence.Deserialize(d)` in the static `Deserialize`, beside a
    /// property `Presence` of another type (CS0120).
    #[derive(Facet)]
    pub struct Card {
        pub presence: Vec<Presence>,
    }

    /// The same, where the property `Presence` sits beside the field that
    /// holds a `Presence`.
    #[derive(Facet)]
    pub struct Badge {
        pub presence: u32,
        pub other: Presence,
    }

    /// The helper classes: `MoodBincode`, `BincodeHelpers`, `UuidSerde` and
    /// `CharSerde`.
    #[derive(Facet)]
    pub struct Tally {
        pub mood_bincode: u32,
        pub mood: Mood,
        pub bincode_helpers: Vec<u32>,
        pub uuid_serde: u32,
        pub id: uuid::Uuid,
        pub char_serde: u32,
        pub letter: char,
    }

    /// A property of a variant's nested record hides a helper class in the
    /// variant's `Serialize` override.
    #[derive(Facet)]
    #[repr(C)]
    pub enum Event {
        Seen { presence: u32, other: Presence },
        Moody { mood_bincode: u32, mood: Mood },
    }

    /// A property of the very type it's named after doesn't hide the type
    /// (C#'s "Color Color" rule), so these stay bare, as they always were.
    #[derive(Facet)]
    pub struct Own {
        pub presence: Presence,
    }

    #[derive(Facet)]
    pub struct MaybeOwn {
        pub presence: Option<Presence>,
    }

    /// A property `JsonSerde` hides the JSON runtime class.
    #[derive(Facet)]
    pub struct Wire {
        pub json_serde: u32,
    }
}

#[test]
fn test_that_csharp_code_with_properties_named_like_types_compiles() {
    use named_like_types::{Badge, Card, Event, MaybeOwn, Own, Tally, Wire};

    let registry = reflect!(Card, Badge, Tally, Event, Own, MaybeOwn, Wire).unwrap();

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);
}

/// Types named like a class that a plugin declares, which do not collide with
/// it (#358). The generator accepts each one, and the code builds.
#[allow(dead_code)]
mod near_plugin_classes {
    use facet::Facet;

    use facet_generate as fg;

    #[derive(Facet)]
    #[repr(C)]
    pub enum Color {
        Red,
        Green,
    }

    #[derive(Facet)]
    pub struct Foo {
        pub value: u8,
    }

    /// A variant record is nested in the record of its enum, so it is not at
    /// namespace scope with the classes of the plugins.
    #[derive(Facet)]
    #[repr(C)]
    pub enum Shape {
        ColorBincode(u8),
        FooJsonConverter(u8),
        UuidSerde(u8),
        CharSerde(u8),
        JsonCharConverter(u8),
        Paint(Color),
        Thing(Foo),
        Id(uuid::Uuid),
        Letter(char),
    }

    /// The Bincode plugin writes `ToneBincode` only for an enum with unit
    /// variants only.
    #[derive(Facet)]
    #[repr(C)]
    pub enum Tone {
        Plain,
        Rich(u8),
    }

    #[derive(Facet)]
    pub struct ToneBincode {
        pub value: u8,
    }

    /// The class `ColorBincode` is in the root namespace, not in "kit".
    pub mod kit {
        use facet::Facet;

        use super::fg;

        #[derive(Facet)]
        #[facet(fg::namespace = "kit")]
        pub struct ColorBincode {
            pub value: u8,
        }
    }

    #[derive(Facet)]
    pub struct Near {
        pub shape: Shape,
        pub tone: Tone,
        pub tone_bincode: ToneBincode,
        pub color_bincode: kit::ColorBincode,
    }

    /// Named like a class of a plugin, beside the type or the format that the
    /// plugin writes the class for.
    #[derive(Facet)]
    pub struct ColorBincode {
        pub color: Color,
    }

    #[derive(Facet)]
    pub struct FooJsonConverter {
        pub foo: Foo,
    }

    #[derive(Facet)]
    pub struct CharSerde {
        pub letter: char,
    }

    #[derive(Facet)]
    pub struct JsonCharConverter {
        pub letter: char,
    }

    #[derive(Facet)]
    pub struct UuidSerde {
        pub id: uuid::Uuid,
    }
}

/// Each registry of near misses builds with the plugins that do not declare
/// the class of the same name (#358).
#[test]
fn test_that_csharp_code_with_types_named_near_plugin_classes_compiles() {
    use near_plugin_classes::{
        CharSerde, ColorBincode, FooJsonConverter, JsonCharConverter, Near, UuidSerde,
    };

    let all = reflect!(
        ColorBincode,
        FooJsonConverter,
        CharSerde,
        JsonCharConverter,
        UuidSerde
    )
    .unwrap();
    let not_bincode = reflect!(ColorBincode, CharSerde, UuidSerde).unwrap();
    let not_json = reflect!(FooJsonConverter, JsonCharConverter).unwrap();
    for (registry, bincode, json) in [
        (reflect!(Near).unwrap(), true, true),
        (all, false, false),
        (not_bincode, false, true),
        (not_json, true, false),
    ] {
        let dir = tempdir().unwrap();
        let mut installer = csharp::Installer::new("Example", &dir);
        if bincode {
            installer = installer.plugin(BincodePlugin);
        }
        if json {
            installer = installer.plugin(JsonPlugin);
        }
        installer.generate(&registry).unwrap();
        dotnet_build(&dir);
    }
}

/// A property named `JsonHelpers` or `BincodeHelpers`, or a variant record
/// named `JsonHelpers`, hides the runtime class of that name inside its type.
/// The generated code reaches each class through its qualified name (#351).
///
/// A variant record is a type, so a variant named `BincodeHelpers` collides
/// with the runtime type, as a struct of that name does, and the generator
/// rejects it. `JsonHelpers` is not a forbidden type name, because the JSON
/// converters always qualify the class.
#[test]
fn test_that_csharp_code_with_members_named_like_the_runtime_helpers_compiles() {
    #[derive(Facet)]
    #[allow(dead_code)]
    struct Holder {
        json_helpers: u32,
        bincode_helpers: Vec<u32>,
        maybe: Option<String>,
        pair: (u8, Vec<u8>),
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum HelperEvent {
        JsonHelpers {
            list: Vec<Option<u32>>,
        },
        Other(Vec<Option<String>>),
        Both {
            json_helpers: Vec<u32>,
            bincode_helpers: Option<Vec<u8>>,
        },
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Clash {
        BincodeHelpers(u32),
    }

    let registry = reflect!(Holder, HelperEvent).unwrap();
    for (bincode, json) in [(true, false), (false, true), (true, true)] {
        let dir = tempdir().unwrap();
        let mut installer = csharp::Installer::new("Example", &dir);
        if bincode {
            installer = installer.plugin(BincodePlugin);
        }
        if json {
            installer = installer.plugin(JsonPlugin);
        }
        installer.generate(&registry).unwrap();
        dotnet_build(&dir);
    }

    let dir = tempdir().unwrap();
    let error = csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&reflect!(Clash).unwrap())
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("collides with the runtime type `Facet.Runtime.Bincode.BincodeHelpers`"),
        "{error}"
    );
}

/// Enums whose variants share a name with a type a variant holds, or with a
/// property of a sibling variant (redbadger/facet-generate#174).
///
/// Each variant is a record nested in the enum's base record, so inside the
/// hierarchy a variant's name hides the type of the same name, and a
/// positional property named like a variant collides with the nested record
/// it inherits.
#[allow(dead_code)]
mod named_like_variants {
    use facet::Facet;

    #[derive(Facet)]
    pub struct Presence {
        pub x: u32,
    }

    /// The issue's repro. Before the fix, with either plugin:
    ///
    /// ```text
    /// error CS8910: The primary constructor conflicts with the synthesized copy constructor.
    /// error CS8866: Record member 'Example.Event.Presence' must be a readable instance property or field of type 'uint' to match positional parameter 'Presence'.
    /// ```
    #[derive(Facet)]
    #[repr(C)]
    pub enum Event {
        Presence(Presence),
        Seen { presence: u32, other: Presence },
    }

    /// `Presence` in `Seen` meant the variant `Sighting.Presence`. With JSON
    /// that compiled, to the wrong type; with bincode:
    ///
    /// ```text
    /// error CS1503: Argument 1: cannot convert from 'Example.Presence' to 'Example.Sighting.Presence'
    /// error CS1503: Argument 2: cannot convert from 'System.Collections.ObjectModel.ObservableCollection<Example.Presence>' to 'System.Collections.ObjectModel.ObservableCollection<Example.Sighting.Presence?>'
    /// ```
    #[derive(Facet)]
    #[repr(C)]
    pub enum Sighting {
        Presence {
            x: u32,
        },
        Seen {
            other: Presence,
            others: Vec<Option<Presence>>,
        },
    }

    /// The properties a newtype and a tuple variant name themselves. Before
    /// the fix, with either plugin:
    ///
    /// ```text
    /// error CS8866: Record member 'Example.Shape.Value' must be a readable instance property or field of type 'uint' to match positional parameter 'Value'.
    /// error CS8866: Record member 'Example.Shape.Field0' must be a readable instance property or field of type 'uint' to match positional parameter 'Field0'.
    /// ```
    #[derive(Facet)]
    #[repr(C)]
    pub enum Shape {
        Value { x: u32 },
        Wrap(u32),
        Pair(u32, u32),
        Field0,
    }
}

#[test]
fn test_that_csharp_code_with_variants_named_like_types_or_properties_compiles() {
    use named_like_variants::{Event, Shape, Sighting};

    let registry = reflect!(Event, Sighting, Shape).unwrap();

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);
}

/// A plugin that serializes, in the root module, a value of each format of
/// [`common::plugin_formats::formats`], and declares the formats with
/// `referenced_formats` (#425).
#[derive(Debug)]
struct UsesFormatsPlugin;

impl fg::generation::plugin::EmitterPlugin<csharp::CSharp> for UsesFormatsPlugin {
    fn referenced_formats(
        &self,
        config: &fg::generation::CodeGeneratorConfig,
    ) -> Vec<fg::reflection::format::Format> {
        if config.generates(&common::plugin_formats::app()) {
            common::plugin_formats::formats()
        } else {
            vec![]
        }
    }

    fn module_declarations(&self, config: &fg::generation::CodeGeneratorConfig) -> Vec<String> {
        if config.generates(&common::plugin_formats::app()) {
            vec!["DeclaredFormats".to_string()]
        } else {
            vec![]
        }
    }

    fn module_footer(
        &self,
        w: &mut dyn fg::generation::indent::IndentWrite,
        config: &fg::generation::CodeGeneratorConfig,
    ) -> std::io::Result<()> {
        if !config.generates(&common::plugin_formats::app()) {
            return Ok(());
        }
        writeln!(w)?;
        write!(w, "public static class DeclaredFormats ")?;
        indent::block(w, |w| {
            for (index, mut format) in common::plugin_formats::formats().into_iter().enumerate() {
                csharp::requalify_format(config, &mut format);
                let ty = csharp::render_type(&format, config);
                write!(
                    w,
                    "public static void Serialize{index}({ty} value, ISerializer serializer) "
                )?;
                indent::block(w, |w| {
                    fg::generation::bincode::csharp::write_serialize_value(
                        w, "value", &format, config,
                    )
                })?;
            }
            Ok(())
        })
    }
}

/// The code of a plugin that uses formats that no type of its module uses
/// builds, if the plugin declares the formats (#425).
#[test]
fn test_that_csharp_code_using_a_plugin_s_referenced_formats_compiles() {
    let registry = common::plugin_formats::get_registry();

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .plugin(UsesFormatsPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);
}

/// A `Uuid` field builds with no plugin, as a `System.Guid` (#191).
#[test]
fn test_that_csharp_code_with_a_uuid_compiles_without_serialization() {
    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .generate(&common::get_uuid_registry())
        .unwrap();
    dotnet_build(&dir);
}

/// Variants with a property named like the variant itself
/// (redbadger/facet-generate#193).
///
/// C# forbids a member named like its enclosing type (CS0542), so each such
/// property is renamed with a trailing underscore.
#[allow(dead_code)]
mod named_like_their_own_properties {
    use facet::Facet;

    /// The issue's repro, with a field named like a sibling beside it.
    #[derive(Facet)]
    #[repr(C)]
    pub enum Event {
        Presence { presence: u32, status: u8 },
        Status { status: u8 },
    }

    /// The properties a newtype and a tuple variant name themselves, where
    /// `Field1`'s `Field0` is also named like a sibling.
    #[derive(Facet)]
    #[repr(C)]
    pub enum Shape {
        Value(u32),
        Field0(u32, u32),
        Field1(u32, u32),
    }
}

#[test]
fn test_that_csharp_code_with_variants_named_like_their_own_properties_compiles() {
    use named_like_their_own_properties::{Event, Shape};

    let registry = reflect!(Event, Shape).unwrap();

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);
}

/// Structs with a property named like the struct itself
/// (redbadger/facet-generate#268).
///
/// C# forbids a member named like its enclosing type (CS0542), so each such
/// property is renamed with a trailing underscore.
#[allow(dead_code)]
mod structs_named_like_their_own_properties {
    use facet::Facet;

    /// The issue's repro.
    #[derive(Facet)]
    pub struct Keys {
        pub keys: Vec<String>,
        pub next_cursor: u64,
    }

    /// A newtype struct's property is `Value`.
    #[derive(Facet)]
    pub struct Value(pub u32);

    /// A tuple struct's properties are `Field0`, `Field1` and so on.
    #[derive(Facet)]
    pub struct Field1(pub u32, pub u32);
}

#[test]
fn test_that_csharp_code_with_structs_named_like_their_own_properties_compiles() {
    use structs_named_like_their_own_properties::{Field1, Keys, Value};

    let registry = reflect!(Keys, Value, Field1).unwrap();

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);
}

/// Data enums with a variant named like the enum (redbadger/facet-generate#270).
///
/// C# forbids a nested type named like its enclosing type (CS0542), so each
/// such variant record takes a trailing underscore: `Event.Event_`.
#[allow(dead_code)]
mod variants_named_like_their_data_enum {
    use facet::Facet;

    /// The issue's repro: a newtype variant.
    #[derive(Facet)]
    #[repr(C)]
    pub enum Event {
        Event(u32),
        Other,
    }

    /// A struct variant with a field named like the enum, which holds the
    /// enum itself.
    #[derive(Facet)]
    #[repr(C)]
    pub enum Holder {
        Holder {
            holder: u32,
            next: Option<Box<Holder>>,
        },
        Empty,
    }

    /// A unit variant and a tuple variant.
    #[derive(Facet)]
    #[repr(C)]
    pub enum Signal {
        Signal,
        Pair(Box<Signal>, u8),
    }

    /// A unit enum is a plain C# enum, whose member can have the enum's name.
    #[derive(Facet)]
    #[repr(C)]
    pub enum Color {
        Color,
        Red,
    }
}

#[test]
fn test_that_csharp_code_with_variants_named_like_their_data_enum_compiles() {
    use variants_named_like_their_data_enum::{Color, Event, Holder, Signal};

    let registry = reflect!(Event, Holder, Signal, Color).unwrap();

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);
}

/// A tuple nested in a tuple, two tuples in one type, and a tuple inside a
/// list, an option, a map, a `[T; N]` and an enum variant, compile with each
/// plugin and with both. Bincode read a tuple inside a list, an option, a map
/// or an array in a lambda that expected its elements not to be tuples
/// themselves, and panicked at generation on one that was.
#[test]
fn test_that_csharp_code_with_nested_tuples_compiles() {
    let registry = common::tuples::get_registry();

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);
}

/// Tuples of eight to twelve elements, bare and nested in tuples, lists,
/// options, maps and enum variants, compile with each plugin and with both
/// (#212). The JSON converters named a `JsonHelpers.Tuple` overload the runtime
/// stopped at seven elements for:
/// `error CS1501: No overload for method 'Tuple' takes 12 arguments`.
#[test]
fn test_that_csharp_code_with_long_tuples_compiles() {
    let registry = common::long_tuples::get_registry();

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);
}

/// Variants and fields renamed with a hyphen or a space compile with each
/// plugin and with both (#233): the casing drops the hyphen and the space.
#[test]
fn test_that_csharp_code_with_renames_that_are_not_identifiers_compiles() {
    let registry = common::renames::get_registry();

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);
}

/// One-element tuples, bare and inside a list, an option, a tuple, a map and
/// enum variants, compile with each plugin and with both (#236). `(u8,)` was
/// declared `(byte)`, which is not a tuple: "CS8124: Tuple must contain at
/// least two elements." It is now declared as its element, as in Swift and
/// Kotlin.
#[test]
fn test_that_csharp_code_with_one_element_tuples_compiles() {
    let registry = common::single_tuples::get_registry();

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);
}

/// A project whose `serde` package is external takes the whole runtime from
/// that package, so a `()` field binds to the external `Unit`, which the
/// external serializers expect. A local `Unit.cs` would conflict with it
/// (CS0436), and the generated code would pass the local `Unit` to
/// `SerializeUnit` (#232).
#[test]
fn test_that_csharp_code_with_an_external_serde_package_compiles() {
    #[derive(Facet)]
    struct Order {
        id: u32,
        nothing: (),
    }

    let dir = tempdir().unwrap();
    let root = dir.path();

    csharp::Installer::new("Serde", root.join("Serde"))
        .plugin(BincodePlugin)
        .plugin(JsonPlugin)
        .generate(&Registry::new())
        .unwrap();

    let serde = ExternalPackage {
        for_namespace: "serde".to_string(),
        module_name: None,
        location: PackageLocation::Path("../Serde/Serde.csproj".to_string()),
        version: None,
    };
    let registry = reflect!(Order).unwrap();

    csharp::Installer::new("Orders", root.join("Bincode"))
        .plugin(BincodePlugin)
        .external_packages(std::slice::from_ref(&serde))
        .generate(&registry)
        .unwrap();
    dotnet_build_with(root.join("Bincode"), &["-warnaserror:CS0436"]);

    csharp::Installer::new("Orders", root.join("Json"))
        .plugin(JsonPlugin)
        .external_packages(&[serde])
        .generate(&registry)
        .unwrap();
    dotnet_build_with(root.join("Json"), &["-warnaserror:CS0436"]);
}

/// A `Path` package in a directory whose name has `&`, `'`, `$(x)` and `;`
/// builds: the `.csproj` escapes its path for `MSBuild` and then for XML
/// (#333). With the XML escape alone, `MSBuild` expands `$(x)`, splits the
/// path at `;` and only warns that the project does not exist (MSB9008).
/// Thus the build makes this warning an error.
#[test]
fn test_that_a_project_reference_with_special_characters_builds() {
    #[derive(Facet)]
    struct Order {
        id: u32,
    }

    let dir = tempdir().unwrap();
    let root = dir.path();

    let library = root.join("Lib &'$(x);");
    std::fs::create_dir_all(&library).unwrap();
    std::fs::write(
        library.join("Lib.csproj"),
        r#"<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <TargetFramework>net10.0</TargetFramework>
  </PropertyGroup>
</Project>
"#,
    )
    .unwrap();

    let registry = reflect!(Order).unwrap();
    csharp::Installer::new("Orders", root.join("Orders"))
        .plugin(BincodePlugin)
        .external_packages(&[ExternalPackage {
            for_namespace: "lib".to_string(),
            module_name: None,
            location: PackageLocation::Path("../Lib &'$(x);/Lib.csproj".to_string()),
            version: None,
        }])
        .generate(&registry)
        .unwrap();

    dotnet_build_with(root.join("Orders"), &["-warnaserror:MSB9008"]);
}

/// The mark that [`put_separator`] replaces in the docs of
/// [`docs_with_separator_build`].
const SEPARATOR_MARK: char = '~';

/// Puts the lines of a doc in a fenced code block if `fenced` is true.
fn fence(lines: Vec<String>, fenced: bool) -> Vec<String> {
    if fenced {
        std::iter::once("```".to_string())
            .chain(lines)
            .chain(std::iter::once("```".to_string()))
            .collect()
    } else {
        lines
    }
}

/// Replaces each [`SEPARATOR_MARK`] in the docs of `registry` with
/// `separator`, and returns the number of docs that it changed. If `fenced`
/// is true, it also puts each doc that it changed in a fenced code block.
fn put_separator(registry: &mut Registry, separator: &str, fenced: bool) -> usize {
    use fg::reflection::format::{ContainerFormat, Doc, Format, Named, VariantFormat};

    fn replace(doc: &mut Doc, separator: &str, fenced: bool) -> usize {
        if !doc
            .comments()
            .iter()
            .any(|line| line.contains(SEPARATOR_MARK))
        {
            return 0;
        }
        let lines = doc
            .comments()
            .iter()
            .map(|line| line.replace(SEPARATOR_MARK, separator))
            .collect();
        let mut changed = Doc::new();
        for line in fence(lines, fenced) {
            changed.push(line);
        }
        *doc = changed;
        1
    }

    fn replace_fields(fields: &mut [Named<Format>], separator: &str, fenced: bool) -> usize {
        fields
            .iter_mut()
            .map(|field| replace(&mut field.doc, separator, fenced))
            .sum()
    }

    let mut count = 0;
    for container in registry.values_mut() {
        count += match container {
            ContainerFormat::UnitStruct(doc)
            | ContainerFormat::NewTypeStruct(_, doc)
            | ContainerFormat::TupleStruct(_, doc) => replace(doc, separator, fenced),
            ContainerFormat::Struct(fields, doc) => {
                replace(doc, separator, fenced) + replace_fields(fields, separator, fenced)
            }
            ContainerFormat::Enum(variants, _, doc) => {
                let mut count = replace(doc, separator, fenced);
                for variant in variants.values_mut() {
                    count += replace(&mut variant.doc, separator, fenced);
                    if let VariantFormat::Struct(fields) = &mut variant.value {
                        count += replace_fields(fields, separator, fenced);
                    }
                }
                count
            }
        };
    }
    count
}

/// A plugin that writes a doc with a separator through
/// [`csharp::write_doc`], as a plugin hook can do. If `fenced` is true, the
/// doc is a fenced code block.
#[derive(Debug)]
struct SeparatorDocPlugin {
    separator: &'static str,
    fenced: bool,
}

impl fg::generation::plugin::EmitterPlugin<csharp::CSharp> for SeparatorDocPlugin {
    fn module_footer(
        &self,
        w: &mut dyn fg::generation::indent::IndentWrite,
        _config: &fg::generation::CodeGeneratorConfig,
    ) -> std::io::Result<()> {
        let separator = self.separator;
        let lines = vec![
            format!("{separator}A doc that a plugin writes,"),
            format!("with a separator{separator}in it."),
        ];
        writeln!(w)?;
        csharp::write_doc(w, &fence(lines, self.fenced))?;
        writeln!(w, "public static class PluginDoc {{ }}")
    }
}

/// Builds code whose docs hold `separator`, in each place where the C#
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
        Rectangle {
            /// A parameter on two lines,
            /// with a separator~in it.
            width: f64,
            height: f64,
        },
        Other {
            /// A property that hides a variant,~with a separator.
            unit: bool,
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

    let dir = tempdir().unwrap();
    csharp::Installer::new("Example", &dir)
        .plugin(SeparatorDocPlugin { separator, fenced })
        .generate(&registry)
        .unwrap();
    dotnet_build(&dir);
}

/// C# ends a `///` comment at LINE SEPARATOR (U+2028), as at a new line. Thus
/// the generator must not write this character in a doc (#296).
#[test]
#[ignore = "#296"]
fn test_that_csharp_docs_with_a_line_separator_compile() {
    docs_with_separator_build("\u{2028}", false);
}

/// C# ends a `///` comment at PARAGRAPH SEPARATOR (U+2029), as at a new
/// line. Thus the generator must not write this character in a doc (#296).
#[test]
#[ignore = "#296"]
fn test_that_csharp_docs_with_a_paragraph_separator_compile() {
    docs_with_separator_build("\u{2029}", false);
}

/// C# ends a `///` comment at NEXT LINE (U+0085), as at a new line. Thus the
/// generator must not write this character in a doc (#296).
#[test]
#[ignore = "#296"]
fn test_that_csharp_docs_with_a_next_line_character_compile() {
    docs_with_separator_build("\u{85}", false);
}

/// C# ends a `///` comment at a carriage return (CR) that has no line feed
/// after it. Thus the generator must not write this character in a doc
/// (#296).
#[test]
#[ignore = "#296"]
fn test_that_csharp_docs_with_a_carriage_return_compile() {
    docs_with_separator_build("\r", false);
}

/// The generator writes each line of a paragraph on its own `///` line, but
/// it writes a line of a fenced code block as it is. Thus a line feed (LF)
/// in a line of a code block must not end the `///` comment (#296).
#[test]
#[ignore = "#296"]
fn test_that_csharp_docs_with_a_line_feed_in_a_code_block_compile() {
    docs_with_separator_build("\n", true);
}
