//! Unit tests for [`TypeScriptCodeGenerator`] — import generation and qualified-name
//! resolution.
//!
//! Tests build small [`Registry`](crate::Registry) values by hand (rather than
//! via the `reflect!` macro) so that module and external-package configurations
//! can be controlled precisely.
//!
//! # Coverage
//!
//! | Area | What is tested |
//! |------|----------------|
//! | Same-module stripping | `Named` namespace matching module name → stripped to `Root` (bare name) |
//! | External namespace | `Named` namespace for a different module → preserved as `Namespace.Type` |
//! | Root namespace | Already-`Root` names pass through unchanged |
//! | Root from a namespaced module | `Root` names are qualified with the root package (`parent`) and imported; bare without it |
//! | Nested complex types | `Option<Seq<TypeName>>` — namespace stripping recurses into nested formats |
//! | Enum variants | Variant payloads containing `TypeName` are updated correctly |
//! | Immutability | `requalify_registry` does not mutate the input registry |
//! | Import generation | Relative (`../namespace`), external package paths, `module_name` sub-paths, URL packages |
//! | Priority | External packages override relative imports for the same namespace |
//! | Deserialization | Qualified names appear correctly in `deserialize` call sites |

use std::{collections::BTreeMap, sync::Arc};

use super::*;
use crate::{
    generation::{
        CodeGeneratorConfig,
        bincode::BincodePlugin,
        config::{ExternalPackage, PackageLocation},
        plugin::EmitterPlugin,
        typescript::TypeScript,
    },
    reflection::format::{
        ContainerFormat, Doc, EnumFormat, EnumTagging, Format, Named, Namespace, QualifiedTypeName,
        VariantFormat,
    },
};

/// Rewrites every type reference in `registry` as the generator's `plan` does.
fn requalify_registry(config: &CodeGeneratorConfig, registry: &Registry) -> Registry {
    plugin::requalify_registry(registry, |name| {
        TypeScriptCodeGenerator::requalify(config, name)
    })
}

fn create_test_config(
    module_name: &str,
    external_definitions: BTreeMap<String, Vec<String>>,
) -> CodeGeneratorConfig {
    CodeGeneratorConfig::new(module_name.to_string())
        .with_external_definitions(external_definitions)
}

fn create_test_config_with_external_packages(
    module_name: &str,
    external_packages: BTreeMap<String, ExternalPackage>,
) -> CodeGeneratorConfig {
    CodeGeneratorConfig::new(module_name.to_string()).with_external_packages(external_packages)
}

fn registry_with_struct_field(field_type: Format) -> Registry {
    let mut registry = Registry::new();
    let fields = vec![Named {
        name: "value".to_string(),
        doc: Doc::new(),
        value: field_type,
    }];
    registry.insert(
        QualifiedTypeName::root("Holder".to_string()),
        ContainerFormat::Struct(fields, Doc::new()),
    );
    registry
}

fn first_field_type(registry: &Registry) -> &Format {
    let (_, container) = registry.iter().next().unwrap();
    let ContainerFormat::Struct(fields, _) = container else {
        panic!("expected struct container");
    };
    &fields[0].value
}

fn render_output(
    config: &CodeGeneratorConfig,
    plugins: Vec<Arc<dyn EmitterPlugin<TypeScript>>>,
    registry: &Registry,
) -> String {
    let generator = TypeScriptCodeGenerator::new(config).with_plugins(plugins);
    let mut output = Vec::new();
    generator.output(&mut output, registry).unwrap();
    String::from_utf8(output).unwrap()
}

#[test]
fn requalify_registry_strips_same_module_namespace() {
    let config = CodeGeneratorConfig::new("root".to_string());
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "root".to_string(),
        "Child".to_string(),
    )));

    let updated = requalify_registry(&config, &registry);

    let Format::TypeName(type_name) = first_field_type(&updated) else {
        panic!("expected type name");
    };
    assert_eq!(type_name.namespace, Namespace::Root);
    assert_eq!(type_name.name, "Child");
}

#[test]
fn requalify_registry_keeps_external_namespace() {
    let config = CodeGeneratorConfig::new("root".to_string());
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "other".to_string(),
        "Child".to_string(),
    )));

    let updated = requalify_registry(&config, &registry);

    let Format::TypeName(type_name) = first_field_type(&updated) else {
        panic!("expected type name");
    };
    assert_eq!(type_name.namespace, Namespace::Named("other".to_string()));
    assert_eq!(type_name.name, "Child");
}

#[test]
fn requalify_registry_root_namespace_is_unchanged() {
    let config = CodeGeneratorConfig::new("root".to_string());
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::root(
        "Child".to_string(),
    )));

    let updated = requalify_registry(&config, &registry);

    let Format::TypeName(type_name) = first_field_type(&updated) else {
        panic!("expected type name");
    };
    assert_eq!(type_name.namespace, Namespace::Root);
    assert_eq!(type_name.name, "Child");
}

#[test]
fn requalify_registry_qualifies_root_type_with_root_package_from_namespaced_module() {
    let config = CodeGeneratorConfig::new("kv".to_string()).with_root_package("example");
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::root(
        "Shared".to_string(),
    )));

    let updated = requalify_registry(&config, &registry);

    let Format::TypeName(type_name) = first_field_type(&updated) else {
        panic!("expected type name");
    };
    assert_eq!(type_name.namespace, Namespace::Named("example".to_string()));
    assert_eq!(type_name.name, "Shared");
}

#[test]
fn requalify_registry_leaves_root_type_bare_in_root_module() {
    // `with_parent` of the root package itself leaves `parent` unset, but a
    // root module that has it set to its own name must not qualify its types.
    let config = CodeGeneratorConfig::new("example".to_string()).with_own_name_as_parent();
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::root(
        "Shared".to_string(),
    )));

    let updated = requalify_registry(&config, &registry);

    let Format::TypeName(type_name) = first_field_type(&updated) else {
        panic!("expected type name");
    };
    assert_eq!(type_name.namespace, Namespace::Root);
}

fn unit_enum(variant: &str) -> ContainerFormat {
    let mut variants = BTreeMap::new();
    variants.insert(
        0,
        Named {
            name: variant.to_string(),
            doc: Doc::new(),
            value: VariantFormat::Unit,
        },
    );
    ContainerFormat::Enum(EnumFormat {
        variants,
        tagging: EnumTagging::External,
        doc: Doc::new(),
    })
}

/// A `kv` struct holding the ROOT enums `Level` and `Presence`, and the `kv`
/// struct `Presence`, with the config the installer gives the `kv` module
/// (the ROOT enums indexed, and `parent` set if `parent` is given).
fn namespace_to_root(parent: Option<&str>) -> (CodeGeneratorConfig, Registry) {
    let field = |name: &str, type_name: QualifiedTypeName| Named {
        name: name.to_string(),
        doc: Doc::new(),
        value: Format::TypeName(type_name),
    };
    let kv = |name: &str| QualifiedTypeName::namespaced("kv".to_string(), name.to_string());

    let mut registry = Registry::new();
    registry.insert(
        kv("Entry"),
        ContainerFormat::Struct(
            vec![
                field("level", QualifiedTypeName::root("Level".to_string())),
                field("presence", QualifiedTypeName::root("Presence".to_string())),
                field("local", kv("Presence")),
            ],
            Doc::new(),
        ),
    );
    registry.insert(
        kv("Presence"),
        ContainerFormat::Struct(
            vec![Named {
                name: "since".to_string(),
                doc: Doc::new(),
                value: Format::U64,
            }],
            Doc::new(),
        ),
    );

    let mut config = CodeGeneratorConfig::new("kv".to_string());
    if let Some(parent) = parent {
        config = config.with_root_package(parent);
    }
    config.index_types(&Registry::from([
        (
            QualifiedTypeName::root("Level".to_string()),
            unit_enum("Low"),
        ),
        (
            QualifiedTypeName::root("Presence".to_string()),
            unit_enum("Online"),
        ),
    ]));
    (config, registry)
}

#[test]
fn output_reaches_root_types_through_the_root_package_import() {
    let (config, registry) = namespace_to_root(Some("example"));

    let output = render_output(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(output.contains(r#"import * as Example from "./example";"#));
    assert!(output.contains(
        "constructor (public level: Example.Level, public presence: Example.Presence, public local: Presence)"
    ));
    // ROOT enums go through the functions the root module exports
    assert!(output.contains("Example.serializeLevel(this.level, serializer);"));
    assert!(output.contains("Example.serializePresence(this.presence, serializer);"));
    assert!(output.contains("const level = Example.deserializeLevel(deserializer);"));
    // and the local struct of the same name is still a class
    assert!(output.contains("this.local.serialize(serializer);"));
    assert!(output.contains("const local = Presence.deserialize(deserializer);"));
}

#[test]
fn output_leaves_root_types_bare_without_the_root_package() {
    let (config, registry) = namespace_to_root(None);

    let output = render_output(&config, vec![Arc::new(BincodePlugin)], &registry);

    assert!(!output.contains("import * as"));
    assert!(output.contains("public level: Level,"));
    assert!(output.contains("serializeLevel(this.level, serializer);"));
    // The bare `Presence` means the local struct.
    assert!(output.contains("this.presence.serialize(serializer);"));
}

#[test]
fn requalify_registry_non_external_named_namespace_is_preserved() {
    let config = create_test_config("root", BTreeMap::new());
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "legacy".to_string(),
        "OldType".to_string(),
    )));

    let updated = requalify_registry(&config, &registry);

    let Format::TypeName(type_name) = first_field_type(&updated) else {
        panic!("expected type name");
    };
    assert_eq!(type_name.namespace, Namespace::Named("legacy".to_string()));
    assert_eq!(type_name.name, "OldType");
}

#[test]
fn requalify_registry_does_not_mutate_input_registry() {
    let config = CodeGeneratorConfig::new("root".to_string());
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "root".to_string(),
        "Child".to_string(),
    )));
    let original = registry.clone();

    let _updated = requalify_registry(&config, &registry);
    assert_eq!(registry, original);
}

#[test]
fn requalify_registry_nested_complex_types() {
    let config = CodeGeneratorConfig::new("root".to_string());
    let field_type = Format::Option(Box::new(Format::Seq(Box::new(Format::TypeName(
        QualifiedTypeName::namespaced("root".to_string(), "Child".to_string()),
    )))));
    let registry = registry_with_struct_field(field_type);

    let updated = requalify_registry(&config, &registry);

    let Format::Option(inner) = first_field_type(&updated) else {
        panic!("expected option");
    };
    let Format::Seq(inner) = inner.as_ref() else {
        panic!("expected seq");
    };
    let Format::TypeName(type_name) = inner.as_ref() else {
        panic!("expected type name");
    };
    assert_eq!(type_name.namespace, Namespace::Root);
    assert_eq!(type_name.name, "Child");
}

#[test]
fn requalify_registry_enum_variants() {
    let config = CodeGeneratorConfig::new("root".to_string());
    let mut registry = Registry::new();
    let variant = Named {
        name: "Child".to_string(),
        doc: Doc::new(),
        value: VariantFormat::NewType(Box::new(Format::TypeName(QualifiedTypeName::namespaced(
            "root".to_string(),
            "Child".to_string(),
        )))),
    };
    let mut variants = BTreeMap::new();
    variants.insert(0, variant);
    registry.insert(
        QualifiedTypeName::root("Event".to_string()),
        ContainerFormat::Enum(EnumFormat {
            variants,
            tagging: EnumTagging::External,
            doc: Doc::new(),
        }),
    );

    let updated = requalify_registry(&config, &registry);
    let (_, container) = updated.iter().next().unwrap();
    let ContainerFormat::Enum(EnumFormat { variants, .. }) = container else {
        panic!("expected enum");
    };
    let variant = variants.get(&0).unwrap();
    let VariantFormat::NewType(field) = &variant.value else {
        panic!("expected newtype variant");
    };
    let Format::TypeName(type_name) = field.as_ref() else {
        panic!("expected type name");
    };
    assert_eq!(type_name.namespace, Namespace::Root);
    assert_eq!(type_name.name, "Child");
}

#[test]
fn output_adds_import_for_external_namespace() {
    let config = CodeGeneratorConfig::new("root".to_string());
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "other".to_string(),
        "Child".to_string(),
    )));

    let output = render_output(&config, vec![], &registry);
    assert!(output.contains(r#"import * as Other from "./other";"#));
}

#[test]
fn output_does_not_import_current_module() {
    let config = CodeGeneratorConfig::new("root".to_string());
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "root".to_string(),
        "Child".to_string(),
    )));

    let output = render_output(&config, vec![], &registry);
    assert!(!output.contains(r#"import * as Root from "./root";"#));
}

#[test]
fn output_uses_external_package_path_for_namespace() {
    let mut external_packages = BTreeMap::new();
    external_packages.insert(
        "other".to_string(),
        ExternalPackage {
            for_namespace: "shared-types".to_string(),
            location: PackageLocation::Path("../shared-types".to_string()),
            module_name: None,
            version: None,
        },
    );
    let config = create_test_config_with_external_packages("root", external_packages);
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "other".to_string(),
        "Child".to_string(),
    )));

    let output = render_output(&config, vec![], &registry);
    assert!(output.contains(r#"import * as Other from "shared-types";"#));
    assert!(!output.contains(r#"import * as Other from "./other";"#));
}

#[test]
fn output_uses_external_package_module_name_when_present() {
    let mut external_packages = BTreeMap::new();
    external_packages.insert(
        "other".to_string(),
        ExternalPackage {
            for_namespace: "shared-types".to_string(),
            location: PackageLocation::Path("../shared-types".to_string()),
            module_name: Some("models".to_string()),
            version: None,
        },
    );
    let config = create_test_config_with_external_packages("root", external_packages);
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "other".to_string(),
        "Child".to_string(),
    )));

    let output = render_output(&config, vec![], &registry);
    assert!(output.contains(r#"import * as Other from "shared-types/models";"#));
}

#[test]
fn output_uses_for_namespace_for_url_packages() {
    let mut external_packages = BTreeMap::new();
    external_packages.insert(
        "remote".to_string(),
        ExternalPackage {
            for_namespace: "@org/remote".to_string(),
            location: PackageLocation::Url("https://registry.npmjs.org/@org/remote".to_string()),
            module_name: None,
            version: Some("^1.0.0".to_string()),
        },
    );
    let config = create_test_config_with_external_packages("root", external_packages);
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "remote".to_string(),
        "RemoteType".to_string(),
    )));

    // The import names the package that `package.json` depends on, which the
    // URL gives.
    let output = render_output(&config, vec![], &registry);
    assert!(output.contains(r#"import * as Remote from "@org/remote";"#));
}

/// The import of a `Url` package names the package from the URL, which is
/// the `package.json` dependency, not the namespace (#242).
#[test]
fn output_uses_the_url_package_name_when_the_namespace_differs() {
    let mut external_packages = BTreeMap::new();
    external_packages.insert(
        "geometry".to_string(),
        ExternalPackage {
            for_namespace: "geometry".to_string(),
            location: PackageLocation::Url(
                "https://registry.npmjs.org/@example/geometry-types".to_string(),
            ),
            module_name: None,
            version: Some("^1.0.0".to_string()),
        },
    );
    let config = create_test_config_with_external_packages("root", external_packages);
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "geometry".to_string(),
        "Point".to_string(),
    )));

    let output = render_output(&config, vec![], &registry);
    assert!(
        output.contains(r#"import * as Geometry from "@example/geometry-types";"#),
        "{output}"
    );
}

/// The import of a `Url` package does not use its `module_name`, because C#
/// reads that field as the `NuGet` package ID of a `Url` package (#242).
#[test]
fn output_ignores_external_package_module_name_for_url_packages() {
    let mut external_packages = BTreeMap::new();
    external_packages.insert(
        "geometry".to_string(),
        ExternalPackage {
            for_namespace: "geometry".to_string(),
            location: PackageLocation::Url("https://registry.npmjs.org/shapes".to_string()),
            module_name: Some("Example.Geometry".to_string()),
            version: Some("^1.0.0".to_string()),
        },
    );
    let config = create_test_config_with_external_packages("root", external_packages);
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "geometry".to_string(),
        "Point".to_string(),
    )));

    let output = render_output(&config, vec![], &registry);
    assert!(
        output.contains(r#"import * as Geometry from "shapes";"#),
        "{output}"
    );
}

#[test]
fn output_external_package_takes_priority_over_relative_import() {
    let mut external_definitions = BTreeMap::new();
    external_definitions.insert("other".to_string(), vec!["Child".to_string()]);

    let mut external_packages = BTreeMap::new();
    external_packages.insert(
        "other".to_string(),
        ExternalPackage {
            for_namespace: "shared-types".to_string(),
            location: PackageLocation::Path("../shared-types".to_string()),
            module_name: None,
            version: None,
        },
    );

    let config =
        create_test_config("root", external_definitions).with_external_packages(external_packages);
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "other".to_string(),
        "Child".to_string(),
    )));

    let output = render_output(&config, vec![], &registry);
    assert!(output.contains(r#"import * as Other from "shared-types";"#));
    assert!(!output.contains(r#"import * as Other from "./other";"#));
}

#[test]
fn output_falls_back_to_relative_import_without_external_package() {
    let config = create_test_config("root", BTreeMap::new());
    let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
        "legacy".to_string(),
        "OldType".to_string(),
    )));

    let output = render_output(&config, vec![], &registry);
    assert!(output.contains(r#"import * as Legacy from "./legacy";"#));
}

#[test]
fn output_handles_multiple_external_packages() {
    let mut external_packages = BTreeMap::new();
    external_packages.insert(
        "auth".to_string(),
        ExternalPackage {
            for_namespace: "@org/auth".to_string(),
            location: PackageLocation::Url("https://registry.npmjs.org/@org/auth".to_string()),
            module_name: None,
            version: Some("^2.0.0".to_string()),
        },
    );
    external_packages.insert(
        "billing".to_string(),
        ExternalPackage {
            for_namespace: "billing-types".to_string(),
            location: PackageLocation::Path("../billing-types".to_string()),
            module_name: Some("v1".to_string()),
            version: None,
        },
    );
    let config = create_test_config_with_external_packages("root", external_packages);
    let mut registry = Registry::new();
    registry.insert(
        QualifiedTypeName::root("Holder".to_string()),
        ContainerFormat::Struct(
            vec![
                Named {
                    name: "user".to_string(),
                    doc: Doc::new(),
                    value: Format::TypeName(QualifiedTypeName::namespaced(
                        "auth".to_string(),
                        "User".to_string(),
                    )),
                },
                Named {
                    name: "invoice".to_string(),
                    doc: Doc::new(),
                    value: Format::TypeName(QualifiedTypeName::namespaced(
                        "billing".to_string(),
                        "Invoice".to_string(),
                    )),
                },
            ],
            Doc::new(),
        ),
    );

    let output = render_output(&config, vec![], &registry);
    assert!(output.contains(r#"import * as Auth from "@org/auth";"#));
    assert!(output.contains(r#"import * as Billing from "billing-types/v1";"#));
}

#[test]
fn output_deserialization_uses_local_and_external_qualification() {
    let config = CodeGeneratorConfig::new("root".to_string());
    let mut external_packages = BTreeMap::new();
    external_packages.insert(
        "other".to_string(),
        ExternalPackage {
            for_namespace: "shared-types".to_string(),
            location: PackageLocation::Path("../shared-types".to_string()),
            module_name: None,
            version: None,
        },
    );
    let config = config.with_external_packages(external_packages);

    let mut registry = Registry::new();
    registry.insert(
        QualifiedTypeName::root("Holder".to_string()),
        ContainerFormat::Struct(
            vec![
                Named {
                    name: "local".to_string(),
                    doc: Doc::new(),
                    value: Format::TypeName(QualifiedTypeName::namespaced(
                        "root".to_string(),
                        "LocalType".to_string(),
                    )),
                },
                Named {
                    name: "external".to_string(),
                    doc: Doc::new(),
                    value: Format::TypeName(QualifiedTypeName::namespaced(
                        "other".to_string(),
                        "ExternalType".to_string(),
                    )),
                },
            ],
            Doc::new(),
        ),
    );

    let output = render_output(&config, vec![Arc::new(BincodePlugin)], &registry);
    assert!(output.contains("const local = LocalType.deserialize(deserializer);"));
    assert!(output.contains("const external = Other.ExternalType.deserialize(deserializer);"));
}

#[test]
fn output_mixed_external_and_local_references() {
    let mut external_packages = BTreeMap::new();
    external_packages.insert(
        "other".to_string(),
        ExternalPackage {
            for_namespace: "shared-types".to_string(),
            location: PackageLocation::Path("../shared-types".to_string()),
            module_name: None,
            version: None,
        },
    );
    let config = create_test_config_with_external_packages("root", external_packages);
    let mut registry = Registry::new();
    registry.insert(
        QualifiedTypeName::root("Holder".to_string()),
        ContainerFormat::Struct(
            vec![
                Named {
                    name: "local_root".to_string(),
                    doc: Doc::new(),
                    value: Format::TypeName(QualifiedTypeName::root("LocalRoot".to_string())),
                },
                Named {
                    name: "local_namespaced".to_string(),
                    doc: Doc::new(),
                    value: Format::TypeName(QualifiedTypeName::namespaced(
                        "root".to_string(),
                        "LocalNamespaced".to_string(),
                    )),
                },
                Named {
                    name: "external".to_string(),
                    doc: Doc::new(),
                    value: Format::TypeName(QualifiedTypeName::namespaced(
                        "other".to_string(),
                        "Child".to_string(),
                    )),
                },
            ],
            Doc::new(),
        ),
    );

    let output = render_output(&config, vec![], &registry);
    assert!(output.contains(r#"import * as Other from "shared-types";"#));
    assert!(!output.contains(r#"import * as Root from "./root";"#));
    assert!(output.contains("public local_root: LocalRoot"));
    assert!(output.contains("public local_namespaced: LocalNamespaced"));
    assert!(output.contains("public external: Other.Child"));
}

#[test]
fn output_user_example_multiple_external_references() {
    let mut external_packages = BTreeMap::new();
    external_packages.insert(
        "other".to_string(),
        ExternalPackage {
            for_namespace: "other-package".to_string(),
            location: PackageLocation::Path("../other-package".to_string()),
            module_name: Some("models".to_string()),
            version: None,
        },
    );
    let config = create_test_config_with_external_packages("app", external_packages);

    let mut registry = Registry::new();
    registry.insert(
        QualifiedTypeName::root("ViewModel".to_string()),
        ContainerFormat::Struct(
            vec![
                Named {
                    name: "fact".to_string(),
                    doc: Doc::new(),
                    value: Format::Str,
                },
                Named {
                    name: "image".to_string(),
                    doc: Doc::new(),
                    value: Format::Option(Box::new(Format::TypeName(
                        QualifiedTypeName::namespaced("app".to_string(), "CatImage".to_string()),
                    ))),
                },
                Named {
                    name: "other".to_string(),
                    doc: Doc::new(),
                    value: Format::TypeName(QualifiedTypeName::namespaced(
                        "other".to_string(),
                        "Other".to_string(),
                    )),
                },
                Named {
                    name: "another".to_string(),
                    doc: Doc::new(),
                    value: Format::TypeName(QualifiedTypeName::namespaced(
                        "other".to_string(),
                        "Other".to_string(),
                    )),
                },
            ],
            Doc::new(),
        ),
    );

    let output = render_output(&config, vec![Arc::new(BincodePlugin)], &registry);
    assert!(output.contains(r#"import * as Other from "other-package/models";"#));
    assert_eq!(output.matches("Other.Other").count(), 4);
    assert!(output.contains("public image: Optional<CatImage>"));
    assert!(output.contains("const image = deserializeOption(deserializer, (deserializer) => {"));
}

// ---------------------------------------------------------------------------
// Reserved-name pre-pass
// ---------------------------------------------------------------------------

/// The Bincode plugin imports `Serializer`, so a type of that name is
/// rejected when the plugin is attached (#431).
#[test]
fn type_named_serializer_is_rejected_with_the_bincode_plugin() {
    #[derive(facet::Facet)]
    #[facet(rename = "Serializer")]
    struct Renamed {
        name: String,
    }

    let registry = crate::reflect!(Renamed).unwrap();
    let cfg = CodeGeneratorConfig::new("testing".to_string());
    let err = TypeScriptCodeGenerator::new(&cfg)
        .with_plugins(vec![Arc::new(BincodePlugin)])
        .output(&mut Vec::new(), &registry)
        .unwrap_err();

    assert!(matches!(err, GenerationError::Invalid(_)), "{err:?}");
    assert_eq!(
        err.to_string(),
        "TypeScript: type `Serializer` collides with the `Serializer` import used by the generated code; rename it with #[facet(rename = \"...\")]"
    );
}

/// TypeScript writes the name of a type verbatim, so a type `tuple` does not
/// collide with the alias `Tuple`.
#[test]
fn a_type_named_like_a_reserved_name_in_another_case_is_accepted() {
    #[derive(facet::Facet)]
    #[facet(rename = "tuple")]
    struct Lower {
        name: String,
    }

    #[derive(facet::Facet)]
    #[facet(rename = "Tuple")]
    struct Upper {
        name: String,
    }

    let cfg = CodeGeneratorConfig::new("testing".to_string());
    let output = render_output(&cfg, vec![], &crate::reflect!(Lower).unwrap());
    assert!(output.contains("export class tuple {"), "{output}");

    let err = TypeScriptCodeGenerator::new(&cfg)
        .output(&mut Vec::new(), &crate::reflect!(Upper).unwrap())
        .unwrap_err();
    assert!(err.to_string().contains("type `Tuple` collides"), "{err}");
}

/// The name of a plugin that is not attached is not reserved, so a type named
/// `Serializer` is accepted with no plugin (#431).
#[test]
fn type_named_serializer_is_accepted_with_no_plugin() {
    #[derive(facet::Facet)]
    #[facet(rename = "Serializer")]
    struct Renamed {
        name: String,
    }

    let registry = crate::reflect!(Renamed).unwrap();
    let cfg = CodeGeneratorConfig::new("testing".to_string());
    let output = render_output(&cfg, vec![], &registry);
    assert!(output.contains("export class Serializer {"), "{output}");
}

/// A plugin that imports `BincodeSerializer` and a namespace `codec`, as a
/// third-party plugin can.
#[derive(Debug)]
struct ImportsNamesPlugin;

impl EmitterPlugin<TypeScript> for ImportsNamesPlugin {
    fn imports(&self, _config: &CodeGeneratorConfig) -> Vec<String> {
        vec![
            r#"import { BincodeSerializer } from "./bincode";"#.to_string(),
            r#"import * as codec from "./codec";"#.to_string(),
        ]
    }
}

/// A type is rejected if its name, verbatim or in `UpperCamelCase`, is a name
/// that an attached plugin imports. The plugin can be a third-party plugin
/// (#431).
#[test]
fn type_named_like_an_import_of_a_plugin_is_rejected() {
    #[derive(facet::Facet)]
    struct BincodeSerializer {
        name: String,
    }

    #[derive(facet::Facet)]
    #[facet(rename = "bincode_serializer")]
    struct Snake {
        name: String,
    }

    #[derive(facet::Facet)]
    #[facet(rename = "codec")]
    #[repr(C)]
    #[allow(dead_code)]
    enum Codec {
        A,
        B { name: String },
    }

    let cfg = CodeGeneratorConfig::new("testing".to_string());
    let generator =
        TypeScriptCodeGenerator::new(&cfg).with_plugins(vec![Arc::new(ImportsNamesPlugin)]);
    let reject = |registry: &Registry| {
        let err = generator.output(&mut Vec::new(), registry).unwrap_err();
        assert!(matches!(err, GenerationError::Invalid(_)), "{err:?}");
        err.to_string()
    };

    assert_eq!(
        reject(&crate::reflect!(BincodeSerializer).unwrap()),
        "TypeScript: type `BincodeSerializer` collides with the `BincodeSerializer` import used by the generated code; rename it with #[facet(rename = \"...\")]"
    );
    assert_eq!(
        reject(&crate::reflect!(Snake).unwrap()),
        "TypeScript: type `bincode_serializer` collides with the `BincodeSerializer` import used by the generated code; rename it with #[facet(rename = \"...\")]"
    );
    assert_eq!(
        reject(&crate::reflect!(Codec).unwrap()),
        "TypeScript: type `codec` collides with the `codec` import used by the generated code; rename it with #[facet(rename = \"...\")]"
    );
}

#[test]
fn field_named_serializer_is_rejected() {
    #[derive(facet::Facet)]
    struct Foo {
        serializer: String,
    }

    let registry = crate::reflect!(Foo).unwrap();
    let cfg = CodeGeneratorConfig::new("testing".to_string());
    let err = TypeScriptCodeGenerator::new(&cfg)
        .output(&mut Vec::new(), &registry)
        .unwrap_err();

    assert!(matches!(err, GenerationError::Invalid(_)), "{err:?}");
    assert_eq!(
        err.to_string(),
        "TypeScript: field `serializer` of `Foo` would become `serializer`, which shadows the `serializer` parameter in the generated serialize method; rename it with #[facet(rename = \"...\")]"
    );
}

// ---------------------------------------------------------------------------
// Plugin `module_items` hook
// ---------------------------------------------------------------------------

/// A plugin that adds an item to each type and an item to the module, to make
/// sure that the item of the module comes one time, after every type and its
/// item.
#[derive(Debug)]
struct ItemProbe;

impl crate::generation::plugin::EmitterPlugin<TypeScript> for ItemProbe {
    fn type_items(
        &self,
        ctx: &crate::generation::plugin::EmitContext,
    ) -> std::result::Result<Vec<crate::generation::plugin::Item>, crate::generation::GenerationError>
    {
        Ok(vec![crate::generation::plugin::Item::extension(
            ctx.name(),
            crate::generation::code::Code::raw(format!("// type item: {}", ctx.name())),
        )])
    }

    fn module_items(
        &self,
        module: &crate::generation::plugin::ModuleView,
    ) -> std::result::Result<Vec<crate::generation::plugin::Item>, crate::generation::GenerationError>
    {
        let code = format!("// item: {}", module.config().module_name());
        Ok(vec![crate::generation::plugin::Item::class(
            "item",
            crate::generation::code::Code::raw(code),
        )])
    }
}

/// A plugin that overrides nothing.
#[derive(Debug)]
struct NoItems;

impl crate::generation::plugin::EmitterPlugin<TypeScript> for NoItems {}

fn two_struct_registry() -> Registry {
    let mut registry = Registry::new();
    for name in ["First", "Second"] {
        registry.insert(
            QualifiedTypeName::root(name.to_string()),
            ContainerFormat::Struct(
                vec![Named {
                    name: "id".to_string(),
                    doc: Doc::new(),
                    value: Format::U32,
                }],
                Doc::new(),
            ),
        );
    }
    registry
}

#[test]
fn a_module_item_comes_once_after_every_type_and_its_items() {
    let config = CodeGeneratorConfig::new("root".to_string());
    let registry = two_struct_registry();
    let output = render_output(&config, vec![Arc::new(ItemProbe)], &registry);

    assert_eq!(output.matches("// item: root").count(), 1, "{output}");
    let item = output.find("// item: ").unwrap();
    let last_type_item = output.find("// type item: Second").unwrap();
    assert!(
        output.find("// type item: First").unwrap() < last_type_item,
        "{output}"
    );
    assert!(last_type_item < item, "{output}");
    assert!(output[..item].ends_with("\n\n"), "{output}");
    assert!(output.trim_end().ends_with("// item: root"), "{output}");
}

/// Like [`ItemProbe`], with a tag so two of them can be told apart.
#[derive(Debug)]
struct TaggedProbe(&'static str);

impl crate::generation::plugin::EmitterPlugin<TypeScript> for TaggedProbe {
    fn type_items(
        &self,
        ctx: &crate::generation::plugin::EmitContext,
    ) -> std::result::Result<Vec<crate::generation::plugin::Item>, crate::generation::GenerationError>
    {
        let code = format!("// type item {}: {}", self.0, ctx.name());
        Ok(vec![crate::generation::plugin::Item::extension(
            ctx.name(),
            crate::generation::code::Code::raw(code),
        )])
    }

    fn module_items(
        &self,
        _module: &crate::generation::plugin::ModuleView,
    ) -> std::result::Result<Vec<crate::generation::plugin::Item>, crate::generation::GenerationError>
    {
        Ok(vec![crate::generation::plugin::Item::interface(
            self.0,
            crate::generation::code::Code::raw(format!("// item {}", self.0)),
        )])
    }
}

#[test]
fn module_items_follow_every_type_item_in_registration_order() {
    let config = CodeGeneratorConfig::new("root".to_string());
    let registry = two_struct_registry();
    let output = render_output(
        &config,
        vec![Arc::new(TaggedProbe("a")), Arc::new(TaggedProbe("b"))],
        &registry,
    );

    let last_type_item = output.find("// type item b: Second").unwrap();
    let item_a = output.find("// item a").unwrap();
    let item_b = output.find("// item b").unwrap();
    assert!(last_type_item < item_a, "{output}");
    assert!(item_a < item_b, "{output}");

    // Each item starts after a blank line, at column 0.
    for item in [item_a, item_b] {
        assert!(output[..item].ends_with("\n\n"), "{output}");
    }
    assert_eq!(output.matches("// item").count(), 2, "{output}");
}

#[test]
fn a_plugin_without_items_changes_nothing() {
    let config = CodeGeneratorConfig::new("root".to_string());
    let registry = two_struct_registry();
    assert_eq!(
        render_output(&config, vec![Arc::new(NoItems)], &registry),
        render_output(&config, vec![], &registry),
    );
}

/// `typescript::import_path` gives the path in the `import` that the emitter
/// writes for an external package (#302).
#[test]
fn import_path_is_the_path_in_the_output() {
    use crate::generation::typescript::import_path;

    let url = ExternalPackage {
        for_namespace: "geometry".to_string(),
        location: PackageLocation::Url(
            "https://registry.npmjs.org/@example/geometry-types.git".to_string(),
        ),
        module_name: Some("Example.Geometry".to_string()),
        version: Some("^1.0.0".to_string()),
    };
    let path = ExternalPackage {
        for_namespace: "geometry".to_string(),
        location: PackageLocation::Path("../geometry".to_string()),
        module_name: Some("shapes".to_string()),
        version: None,
    };
    assert_eq!(import_path(&url), "@example/geometry-types");
    assert_eq!(import_path(&path), "geometry/shapes");

    for package in [url, path] {
        let external_packages = BTreeMap::from([("geometry".to_string(), package.clone())]);
        let config = create_test_config_with_external_packages("root", external_packages);
        let registry = registry_with_struct_field(Format::TypeName(QualifiedTypeName::namespaced(
            "geometry".to_string(),
            "Point".to_string(),
        )));
        let output = render_output(&config, vec![], &registry);
        let import = format!(r#"import * as Geometry from "{}";"#, import_path(&package));
        assert!(output.contains(&import), "{output}");
    }
}
