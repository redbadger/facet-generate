use super::*;
use crate as fg;
use crate::reflection::format::Format;
use crate::{
    generation::{
        bincode::BincodePlugin,
        code::{Code, code},
        plugin::{Item, ModuleView},
    },
    reflect,
};
use facet::Facet;

#[rstest::rstest]
#[case::missing_package(false, "Vendor.Models", "requires an external package entry")]
#[case::empty_namespace(true, "", "requires a nonempty dotted CLR namespace")]
#[case::empty_segment(true, "Vendor..Models", "requires a nonempty dotted CLR namespace")]
#[case::alias_qualifier(true, "global::Vendor.Models", "without an alias qualifier")]
#[case::formatting_character(true, "Exa\u{200D}mple.App", "requires plain CLR identifiers")]
#[case::unicode_escape(true, r"Ex\u0061mple.App", "requires plain CLR identifiers")]
#[case::whitespace(true, "Example .App", "requires plain CLR identifiers")]
#[case::comment(true, "Example/*comment*/.App", "requires plain CLR identifiers")]
#[case::newline(true, "Example.\nApp", "requires plain CLR identifiers")]
#[case::leading_digit(true, "Example.2Models", "requires plain CLR identifiers")]
fn invalid_external_namespace_mappings_fail_before_writing(
    #[case] with_package: bool,
    #[case] namespace: &str,
    #[case] message: &str,
) {
    let dir = tempfile::tempdir().unwrap();
    let mut installer =
        Installer::new("Example.App", dir.path()).external_namespace("geometry", namespace);
    if with_package {
        installer = installer.external_packages(&[ExternalPackage {
            for_namespace: "geometry".to_string(),
            location: PackageLocation::Path("../Contracts/Contracts.csproj".to_string()),
            module_name: None,
            version: None,
        }]);
    }
    let error = installer.generate(&Registry::new()).unwrap_err();
    assert!(error.to_string().contains(message), "{error}");
    assert!(dir.path().read_dir().unwrap().next().is_none());
}

#[rstest::rstest]
#[case::chinese("例.模型")]
#[case::greek("Δοκιμή.Μοντέλα")]
#[case::underscore_and_digit("_Vendor.Models2")]
#[case::letter_number("Ⅳ.Models")]
#[case::escaped_keyword("Vendor.@event")]
fn plain_unicode_clr_namespaces_are_supported(#[case] namespace: &str) {
    let dir = tempfile::tempdir().unwrap();
    external_geometry(dir.path(), namespace)
        .generate(&collision_registry(None, "Local", "Point"))
        .unwrap();
}

#[test]
fn namespace_mapping_keeps_the_nuget_package_id_and_skips_external_types() {
    #[derive(Facet)]
    #[facet(fg::namespace = "geometry")]
    struct Point {
        x: u32,
    }

    #[derive(Facet)]
    struct Envelope {
        point: Point,
    }

    let dir = tempfile::tempdir().unwrap();
    Installer::new("Example.App", dir.path())
        .external_namespace("geometry", "Vendor.API.Models")
        .external_packages(&[ExternalPackage {
            for_namespace: "geometry".to_string(),
            location: PackageLocation::Url("https://www.nuget.org/packages/Other.Id".to_string()),
            module_name: Some("Vendor.PackageId".to_string()),
            version: Some("1.2.3".to_string()),
        }])
        .plugin(BincodePlugin)
        .generate(&reflect!(Envelope).unwrap())
        .unwrap();

    let manifest = std::fs::read_to_string(dir.path().join("Example.App.csproj")).unwrap();
    assert!(
        manifest.contains(r#"<PackageReference Include="Vendor.PackageId" Version="1.2.3" />"#)
    );
    let source = std::fs::read_to_string(dir.path().join("Example/App/App.cs")).unwrap();
    assert!(source.contains("global::Vendor.API.Models.Point"));
    assert!(!dir.path().join("Example/App/geometry/Geometry.cs").exists());
}

fn collision_registry(local_namespace: Option<&str>, local: &str, external: &str) -> Registry {
    use crate::reflection::format::{ContainerFormat, Doc, Format, Named};

    let mut registry = Registry::new();
    let external = QualifiedTypeName::namespaced("geometry".to_string(), external.to_string());
    registry.insert(external.clone(), ContainerFormat::UnitStruct(Doc::new()));
    let local = match local_namespace {
        Some(namespace) => QualifiedTypeName::namespaced(namespace.to_string(), local.to_string()),
        None => QualifiedTypeName::root(local.to_string()),
    };
    registry.insert(local, ContainerFormat::UnitStruct(Doc::new()));
    registry.insert(
        QualifiedTypeName::root("Envelope".to_string()),
        ContainerFormat::Struct(
            vec![Named::new(&Format::TypeName(external), "point".to_string())],
            Doc::new(),
        ),
    );
    registry
}

fn external_geometry(dir: &Path, mapped: &str) -> Installer {
    Installer::new("Example.App", dir)
        .external_packages(&[ExternalPackage {
            for_namespace: "geometry".to_string(),
            location: PackageLocation::Path("../Contracts/Contracts.csproj".to_string()),
            module_name: None,
            version: None,
        }])
        .external_namespace("geometry", mapped)
}

#[rstest::rstest]
#[case::root_type(
    None,
    "Point",
    "Point",
    "Example.App",
    "conflicts with generated type `Point`"
)]
#[case::child_type(
    Some("views"),
    "Point",
    "Point",
    "Example.App.Views",
    "Example.App.Views.Point"
)]
#[case::verbatim_identifiers(None, "Point", "Point", "@Example.@App", "Example.App.Point")]
#[case::type_namespace_prefix(
    None,
    "Point",
    "Row",
    "Example.App.Point.Child",
    "conflicts with generated type `Point`"
)]
#[case::generated_namespace(
    Some("point"),
    "Row",
    "Point",
    "Example.App",
    "is a generated namespace"
)]
#[case::implicit_parent_namespace(
    Some("deep.child"),
    "Row",
    "Deep",
    "Example.App",
    "is a generated namespace"
)]
fn mapped_clr_collisions_fail_before_writing(
    #[case] namespace: Option<&str>,
    #[case] local: &str,
    #[case] external: &str,
    #[case] mapped: &str,
    #[case] diagnostic: &str,
) {
    let dir = tempfile::tempdir().unwrap();
    let registry = collision_registry(namespace, local, external);
    let error = external_geometry(dir.path(), mapped)
        .generate(&registry)
        .unwrap_err();
    let GenerationError::Invalid(error) = error else {
        panic!("expected an invalid-input error")
    };
    assert!(error.contains(diagnostic), "{mapped}: {error}");
    assert!(
        dir.path().read_dir().unwrap().next().is_none(),
        "{mapped}: output was written"
    );
}

#[rstest::rstest]
#[case::case_sensitive_namespace("example.App", "Point")]
#[case::distinct_segment("Example.App.Points", "Point")]
#[case::same_namespace_distinct_type("Example.App", "Other")]
fn mapped_clr_names_keep_case_and_segment_boundaries(#[case] mapped: &str, #[case] external: &str) {
    let dir = tempfile::tempdir().unwrap();
    external_geometry(dir.path(), mapped)
        .generate(&collision_registry(None, "Point", external))
        .unwrap();
}

#[rstest::rstest]
#[case::enum_bincode_class("LocalBincode", None, RuntimeCodec::Bincode)]
#[case::enum_json_converter("LocalJsonConverter", None, RuntimeCodec::Json)]
#[case::char_bincode_class("CharSerde", Some(Format::Char), RuntimeCodec::Bincode)]
#[case::uuid_bincode_class("UuidSerde", Some(Format::Uuid), RuntimeCodec::Bincode)]
#[case::char_json_converter("JsonCharConverter", Some(Format::Char), RuntimeCodec::Json)]
fn mapped_types_cannot_bind_to_builtin_plugin_items(
    #[case] external: &str,
    #[case] field: Option<Format>,
    #[case] codec: RuntimeCodec,
) {
    use crate::generation::json::JsonPlugin;
    use crate::reflection::format::{
        ContainerFormat, Doc, EnumFormat, EnumTagging, Named, VariantFormat,
    };

    let mut registry = collision_registry(None, "Local", external);
    let local = match field {
        Some(field) => {
            ContainerFormat::Struct(vec![Named::new(&field, "value".to_string())], Doc::new())
        }
        None => ContainerFormat::Enum(EnumFormat {
            variants: BTreeMap::from([(0, Named::new(&VariantFormat::Unit, "Value".to_string()))]),
            tagging: EnumTagging::External,
            doc: Doc::new(),
        }),
    };
    registry.insert(QualifiedTypeName::root("Local".to_string()), local);
    let dir = tempfile::tempdir().unwrap();
    let installer = external_geometry(dir.path(), "Example.App");
    let installer = match codec {
        RuntimeCodec::Json => installer.plugin(JsonPlugin),
        RuntimeCodec::Bincode => installer.plugin(BincodePlugin),
        RuntimeCodec::Core => installer,
    };
    let error = installer.generate(&registry).unwrap_err();
    assert!(error.to_string().contains("plugin declaration"), "{error}");
    assert!(error.to_string().contains(external), "{error}");
    assert!(dir.path().read_dir().unwrap().next().is_none());
}

/// Adds one item to each module.
#[derive(Debug)]
struct ItemHelper(Item);

impl EmitterPlugin<CSharp> for ItemHelper {
    fn module_items(&self, _module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        Ok(vec![self.0.clone()])
    }
}

/// An item can have the name in the file of the module or in its own file. A
/// verbatim identifier (`@Name`) has the same CLR name as `Name`.
#[rstest::rstest]
#[case::in_the_module(Item::class("CustomHelper", code! { public class CustomHelper {} }))]
#[case::in_its_own_file(
    Item::class("CustomHelper", code! { public class CustomHelper {} }).in_own_file(None::<&str>)
)]
#[case::verbatim(Item::class("@CustomHelper", code! { public class @CustomHelper {} }))]
#[case::delegate(Item::class("CustomHelper", code! { public delegate T CustomHelper(int x); }))]
fn mapped_types_cannot_bind_to_items(#[case] item: Item) {
    let dir = tempfile::tempdir().unwrap();
    let expected = format!("plugin declaration `{}`", item.name());
    let error = external_geometry(dir.path(), "Example.App")
        .plugin(ItemHelper(item))
        .generate(&collision_registry(None, "Local", "CustomHelper"))
        .unwrap_err();
    assert!(error.to_string().contains(&expected), "{error}");
    assert!(dir.path().read_dir().unwrap().next().is_none());
}

/// The CLR name of a generic class has its number of type parameters, so
/// `CustomHelper<T>` and `CustomHelper` are different types.
#[rstest::rstest]
#[case::class(code! { public class CustomHelper<T> where T : class {} })]
#[case::with_a_base(code! { public record struct CustomHelper<TKey, TValue>(TKey Key); })]
#[case::after_a_comment(code! {
    /// <summary>A class CustomHelper.</summary>
    public interface CustomHelper<in T> {}
})]
fn a_generic_item_does_not_conflict_with_a_mapped_type(#[case] code: Code) {
    let dir = tempfile::tempdir().unwrap();
    external_geometry(dir.path(), "Example.App")
        .plugin(ItemHelper(Item::class("CustomHelper", code)))
        .generate(&collision_registry(None, "Local", "CustomHelper"))
        .unwrap();
}

#[derive(Debug)]
struct EnumConditionalItem;

impl EmitterPlugin<CSharp> for EnumConditionalItem {
    fn module_items(&self, module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        let local = QualifiedTypeName::root("Local".to_string());
        let rendered = crate::generation::csharp::requalify(module.config(), &local);
        if !module.config().is_unit_enum(&rendered) {
            return Ok(vec![]);
        }
        let class = code! { public class CustomHelper {} };
        Ok(vec![Item::class("CustomHelper", class)])
    }
}

#[test]
fn declaration_metadata_uses_the_emission_enum_config() {
    use crate::reflection::format::{
        ContainerFormat, Doc, EnumFormat, EnumTagging, Named, VariantFormat,
    };

    let mut registry = collision_registry(None, "Local", "CustomHelper");
    registry.insert(
        QualifiedTypeName::root("Local".to_string()),
        ContainerFormat::Enum(EnumFormat {
            variants: BTreeMap::from([(0, Named::new(&VariantFormat::Unit, "Value".to_string()))]),
            tagging: EnumTagging::External,
            doc: Doc::new(),
        }),
    );
    let dir = tempfile::tempdir().unwrap();
    let error = external_geometry(dir.path(), "Example.App")
        .plugin(EnumConditionalItem)
        .generate(&registry)
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("plugin declaration `CustomHelper`"),
        "{error}"
    );
    assert!(dir.path().read_dir().unwrap().next().is_none());
}

#[derive(Debug, Clone, Copy)]
enum RuntimeCodec {
    Core,
    Bincode,
    Json,
}

#[rstest::rstest]
#[case::core_unit("Facet.Runtime.Serde", "Unit", RuntimeCodec::Core)]
#[case::serde_interface("Facet.Runtime.Serde", "IDeserializer", RuntimeCodec::Bincode)]
#[case::bincode_serializer("Facet.Runtime.Bincode", "BincodeSerializer", RuntimeCodec::Bincode)]
#[case::json_serde("Facet.Runtime.Json", "JsonSerde", RuntimeCodec::Json)]
#[case::json_enum("Facet.Runtime.Json", "JsonEnum", RuntimeCodec::Json)]
#[case::json_converters("Facet.Runtime.Json", "JsonConverters", RuntimeCodec::Json)]
#[case::json_syntax("Facet.Runtime.Json", "JsonSyntax", RuntimeCodec::Json)]
#[case::runtime_namespace("Facet.Runtime", "Serde", RuntimeCodec::Core)]
fn installed_runtime_types_participate_in_collision_checks(
    #[case] namespace: &str,
    #[case] name: &str,
    #[case] codec: RuntimeCodec,
    #[values(false, true)] external_serde: bool,
) {
    use crate::generation::json::JsonPlugin;

    let registry = collision_registry(None, "Local", name);
    let dir = tempfile::tempdir().unwrap();
    let mut packages = vec![ExternalPackage {
        for_namespace: "geometry".to_string(),
        location: PackageLocation::Path("../Contracts/Contracts.csproj".to_string()),
        module_name: None,
        version: None,
    }];
    if external_serde {
        packages.push(ExternalPackage {
            for_namespace: "serde".to_string(),
            location: PackageLocation::Path("../Runtime/Runtime.csproj".to_string()),
            module_name: None,
            version: None,
        });
    }
    let installer = external_geometry(dir.path(), namespace).external_packages(&packages);
    let installer = match codec {
        RuntimeCodec::Bincode => installer.plugin(BincodePlugin),
        RuntimeCodec::Json => installer.plugin(JsonPlugin),
        RuntimeCodec::Core => installer,
    };
    let result = installer.generate(&registry);
    if external_serde {
        result.unwrap();
        assert!(!dir.path().join("Facet").exists());
    } else {
        let error = result.unwrap_err();
        assert!(
            error.to_string().contains("runtime declaration")
                || error.to_string().contains("generated namespace"),
            "{error}"
        );
        assert!(dir.path().read_dir().unwrap().next().is_none());
    }
}

#[test]
fn generic_runtime_declarations_do_not_conflict_with_nongeneric_types() {
    let dir = tempfile::tempdir().unwrap();
    external_geometry(dir.path(), "Facet.Runtime.Bincode")
        .plugin(BincodePlugin)
        .generate(&collision_registry(None, "Local", "IBincodeDeserializable"))
        .unwrap();
}

#[derive(Debug)]
struct CustomRuntime;

impl EmitterPlugin<CSharp> for CustomRuntime {
    fn runtime_declarations(&self) -> Vec<String> {
        vec!["Vendor.Runtime.Helper".to_string()]
    }

    fn runtime_files(&self) -> Vec<crate::generation::plugin::RuntimeFile> {
        vec![crate::generation::plugin::RuntimeFile {
            relative_path: "Vendor/Helper.cs".to_string(),
            contents: b"namespace Vendor.Runtime; public class Helper {}".to_vec(),
        }]
    }
}

#[test]
fn custom_runtime_metadata_is_included() {
    let dir = tempfile::tempdir().unwrap();
    let error = external_geometry(dir.path(), "Vendor.Runtime")
        .plugin(CustomRuntime)
        .generate(&collision_registry(None, "Local", "Helper"))
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("runtime declaration `Vendor.Runtime.Helper`"),
        "{error}"
    );
    assert!(dir.path().read_dir().unwrap().next().is_none());
}

#[derive(Debug)]
struct SourceSpellingPlugin {
    name: &'static str,
    runtime: bool,
}

impl EmitterPlugin<CSharp> for SourceSpellingPlugin {
    fn module_items(&self, _module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        if self.runtime {
            return Ok(vec![]);
        }
        let code = Code::raw(format!("public class {} {{}}", self.name));
        Ok(vec![Item::class(self.name, code)])
    }

    fn runtime_declarations(&self) -> Vec<String> {
        if self.runtime {
            vec![format!("Vendor.Runtime.{}", self.name)]
        } else {
            vec![]
        }
    }

    fn runtime_files(&self) -> Vec<crate::generation::plugin::RuntimeFile> {
        if !self.runtime {
            return vec![];
        }
        vec![crate::generation::plugin::RuntimeFile {
            relative_path: "Vendor/Helper.cs".to_string(),
            contents: format!("namespace Vendor.Runtime; public class {} {{}}", self.name)
                .into_bytes(),
        }]
    }
}

#[rstest::rstest]
#[case::formatting_character("Cust\u{200D}omHelper")]
#[case::unicode_escape(r"Cust\u006FmHelper")]
fn declaration_metadata_rejects_source_spelling_aliases(
    #[case] name: &'static str,
    #[values(false, true)] runtime: bool,
) {
    let dir = tempfile::tempdir().unwrap();
    let namespace = if runtime {
        "Vendor.Runtime"
    } else {
        "Example.App"
    };
    let error = external_geometry(dir.path(), namespace)
        .plugin(SourceSpellingPlugin { name, runtime })
        .generate(&collision_registry(None, "Local", "CustomHelper"))
        .unwrap_err();
    assert!(
        error.to_string().contains("requires a plain CLR type"),
        "{error}"
    );
    assert!(dir.path().read_dir().unwrap().next().is_none());
}
