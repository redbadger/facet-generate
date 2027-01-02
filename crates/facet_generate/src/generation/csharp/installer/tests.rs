//! Snapshot tests for the C# [`Installer`] — **project scaffolding**.
//!
//! # Coverage
//!
//! - Basic `.csproj` manifest generation
//! - External `NuGet` URL dependencies (`PackageReference`)
//! - External path dependencies (`ProjectReference`)
//! - Plugin `NuGet` dependencies (`PackageReference`), multi-line entries
//!   indented on every line, duplicate entries written once
//! - Bincode runtime file installation (serde interfaces, serializer,
//!   deserializer, error types)
//! - JSON runtime installation (`JsonSerde.cs`)
//! - No plugins skips serde/bincode runtimes
//! - Core `Unit.cs` and `StructuralEquality.cs` always present regardless of
//!   plugins
//! - External serde skips the whole runtime, `Unit.cs` and
//!   `StructuralEquality.cs` included, but keeps the files of items
//! - Files of plugin items written into the module's namespace directory
//! - The full list of files for two modules, with and without an external serde

use facet::Facet;

use crate::{
    Registry,
    generation::{
        CodeGeneratorConfig, ExternalPackage, GenerationError, PackageLocation,
        bincode::BincodePlugin,
        code::code,
        csharp::{CSharp, Installer},
        json::JsonPlugin,
        plugin::{EmitterPlugin, Item, ModuleView},
    },
    reflect,
    reflection::format::{Format, QualifiedTypeName},
};

#[test]
fn test_new_installer() {
    let _installer = Installer::new("Example.Types", "/tmp");
}

#[test]
fn test_make_manifest_basic() {
    let installer = Installer::new("Example.Types", "/tmp");
    let manifest = installer.make_manifest("Example.Types");

    insta::assert_snapshot!(manifest, @r#"
    <Project Sdk="Microsoft.NET.Sdk">
      <PropertyGroup>
        <TargetFramework>net10.0</TargetFramework>
        <ImplicitUsings>enable</ImplicitUsings>
        <Nullable>enable</Nullable>
        <RootNamespace>Example.Types</RootNamespace>
      </PropertyGroup>

      <ItemGroup>
        <PackageReference Include="CommunityToolkit.Mvvm" Version="8.4.2" />
      </ItemGroup>
    </Project>
    "#);
}

#[derive(Debug)]
struct NuGetDependencyPlugin;

impl EmitterPlugin<CSharp> for NuGetDependencyPlugin {
    fn manifest_dependencies(&self) -> Vec<String> {
        vec![r#"<PackageReference Include="Example.Package" Version="1.2.3" />"#.into()]
    }
}

#[test]
fn plugin_nuget_dependency_is_included_in_csproj() {
    let installer = Installer::new("Example.Types", "/tmp").plugin(NuGetDependencyPlugin);
    let manifest = installer.make_manifest("Example.Types");

    assert!(
        manifest.contains(r#"<PackageReference Include="Example.Package" Version="1.2.3" />"#),
        "generated manifest did not contain the plugin package reference:\n{manifest}"
    );
}

#[derive(Debug)]
struct MultiLineNuGetDependencyPlugin;

impl EmitterPlugin<CSharp> for MultiLineNuGetDependencyPlugin {
    fn manifest_dependencies(&self) -> Vec<String> {
        vec![
            "<PackageReference Include=\"Example.Analyzers\" Version=\"2.0.0\">\n  <PrivateAssets>all</PrivateAssets>\n</PackageReference>"
                .into(),
        ]
    }
}

#[test]
fn plugin_multi_line_nuget_dependency_is_indented_in_csproj() {
    let installer = Installer::new("Example.Types", "/tmp").plugin(MultiLineNuGetDependencyPlugin);
    let manifest = installer.make_manifest("Example.Types");

    insta::assert_snapshot!(manifest, @r#"
    <Project Sdk="Microsoft.NET.Sdk">
      <PropertyGroup>
        <TargetFramework>net10.0</TargetFramework>
        <ImplicitUsings>enable</ImplicitUsings>
        <Nullable>enable</Nullable>
        <RootNamespace>Example.Types</RootNamespace>
      </PropertyGroup>

      <ItemGroup>
        <PackageReference Include="CommunityToolkit.Mvvm" Version="8.4.2" />
        <PackageReference Include="Example.Analyzers" Version="2.0.0">
          <PrivateAssets>all</PrivateAssets>
        </PackageReference>
      </ItemGroup>
    </Project>
    "#);
}

#[test]
fn duplicate_plugin_nuget_dependency_is_written_once() {
    let installer = Installer::new("Example.Types", "/tmp")
        .plugin(NuGetDependencyPlugin)
        .plugin(NuGetDependencyPlugin);
    let manifest = installer.make_manifest("Example.Types");

    assert_eq!(
        manifest
            .matches(r#"<PackageReference Include="Example.Package" Version="1.2.3" />"#)
            .count(),
        1,
        "generated manifest did not contain the plugin package reference once:\n{manifest}"
    );
}

#[test]
fn test_make_manifest_with_external_packages() {
    let external_packages = vec![
        ExternalPackage {
            for_namespace: "internal.shared".to_string(),
            module_name: None,
            location: PackageLocation::Path(
                "../internal.shared/internal.shared.csproj".to_string(),
            ),
            version: None,
        },
        ExternalPackage {
            for_namespace: "acme.types".to_string(),
            module_name: None,
            location: PackageLocation::Url("https://nuget.org/packages/Acme.Contracts".to_string()),
            version: Some("2.4.1".to_string()),
        },
    ];

    let installer = Installer::new("Example.Types", "/tmp").external_packages(&external_packages);
    let manifest = installer.make_manifest("Example.Types");

    insta::assert_snapshot!(manifest, @r#"
    <Project Sdk="Microsoft.NET.Sdk">
      <PropertyGroup>
        <TargetFramework>net10.0</TargetFramework>
        <ImplicitUsings>enable</ImplicitUsings>
        <Nullable>enable</Nullable>
        <RootNamespace>Example.Types</RootNamespace>
      </PropertyGroup>

      <ItemGroup>
        <PackageReference Include="CommunityToolkit.Mvvm" Version="8.4.2" />
        <PackageReference Include="Acme.Contracts" Version="2.4.1" />
      </ItemGroup>

      <ItemGroup>
        <ProjectReference Include="../internal.shared/internal.shared.csproj" />
      </ItemGroup>
    </Project>
    "#);
}

/// The trimmed lines of `manifest`.
fn trimmed_lines(manifest: &str) -> Vec<&str> {
    manifest.lines().map(str::trim).collect()
}

/// The manifest escapes the root namespace for `MSBuild` and then for XML
/// (#333). The `MSBuild` escape changes `%`, `$`, `@`, `'`, `;`, `?` and `*`
/// to `%xx`. The XML escape changes `&`, `<`, `>` and `"`. `MSBuild`
/// evaluates the text of a property, so the XML escape alone is not
/// sufficient.
#[test]
fn root_namespace_is_escaped() {
    let installer = Installer::new("Example.Types", "/tmp");
    let raw_namespace = "A&B<C>D$(x)@(y);%z'?*";
    let manifest = installer.make_manifest(raw_namespace);
    let lines = trimmed_lines(&manifest);

    let expected = "<RootNamespace>A&amp;B&lt;C&gt;D%24(x)%40(y)%3B%25z%27%3F%2A</RootNamespace>";
    assert!(lines.contains(&expected), "no `{expected}` in {manifest}");
    let raw = format!("<RootNamespace>{raw_namespace}</RootNamespace>");
    assert!(
        !lines.contains(&raw.as_str()),
        "unescaped `{raw}` in {manifest}"
    );
}

/// The manifest escapes each value of an external package for `MSBuild` and
/// then for XML: the path of a `Path` package, and the package ID and the
/// version of a `Url` package. The package ID comes from the module name or
/// from the URL (#333).
#[test]
fn external_package_values_are_escaped() {
    let installer = Installer::new("Example.Types", "/tmp").external_packages(&[
        ExternalPackage {
            for_namespace: "local".to_string(),
            module_name: None,
            location: PackageLocation::Path(r#"../a&b/"x'<y>$(p)@(q);%r*.csproj"#.to_string()),
            version: None,
        },
        ExternalPackage {
            for_namespace: "named".to_string(),
            module_name: Some(r#"Acme&"Co'<>$(n);%?*"#.to_string()),
            location: PackageLocation::Url("https://nuget.org/packages/Ignored".to_string()),
            version: Some(r#"1.0"&'<>@(v)"#.to_string()),
        },
        ExternalPackage {
            for_namespace: "unnamed".to_string(),
            module_name: None,
            location: PackageLocation::Url(
                r#"https://nuget.org/packages/B&"C'<>$(i);%"#.to_string(),
            ),
            version: Some("2.0.0".to_string()),
        },
    ]);
    let manifest = installer.make_manifest("Example.Types");
    let lines = trimmed_lines(&manifest);

    for expected in [
        r#"<ProjectReference Include="../a&amp;b/&quot;x%27&lt;y&gt;%24(p)%40(q)%3B%25r%2A.csproj" />"#,
        r#"<PackageReference Include="Acme&amp;&quot;Co%27&lt;&gt;%24(n)%3B%25%3F%2A" Version="1.0&quot;&amp;%27&lt;&gt;%40(v)" />"#,
        r#"<PackageReference Include="B&amp;&quot;C%27&lt;&gt;%24(i)%3B%25" Version="2.0.0" />"#,
    ] {
        assert!(lines.contains(&expected), "no `{expected}` in {manifest}");
    }
    for raw in [
        r#"<ProjectReference Include="../a&b/"x'<y>$(p)@(q);%r*.csproj" />"#,
        r#"<PackageReference Include="Acme&"Co'<>$(n);%?*" Version="1.0"&'<>@(v)" />"#,
        r#"<PackageReference Include="B&"C'<>$(i);%" Version="2.0.0" />"#,
    ] {
        assert!(!lines.contains(&raw), "unescaped `{raw}` in {manifest}");
    }
}

/// Letters, digits, `.`, `-`, `/` and `+` do not change in the manifest.
#[test]
fn plain_values_are_not_escaped() {
    let installer = Installer::new("Example.Types", "/tmp").external_packages(&[
        ExternalPackage {
            for_namespace: "local".to_string(),
            module_name: None,
            location: PackageLocation::Path("../Lib-2/Lib.Core-2.csproj".to_string()),
            version: None,
        },
        ExternalPackage {
            for_namespace: "remote".to_string(),
            module_name: Some("Acme.Contracts-X".to_string()),
            location: PackageLocation::Url("https://nuget.org/packages/Ignored".to_string()),
            version: Some("1.0.0-beta.1+build.5".to_string()),
        },
    ]);
    let manifest = installer.make_manifest("Example.Types2");
    let lines = trimmed_lines(&manifest);

    for expected in [
        "<RootNamespace>Example.Types2</RootNamespace>",
        r#"<ProjectReference Include="../Lib-2/Lib.Core-2.csproj" />"#,
        r#"<PackageReference Include="Acme.Contracts-X" Version="1.0.0-beta.1+build.5" />"#,
    ] {
        assert!(lines.contains(&expected), "no `{expected}` in {manifest}");
    }
}

#[test]
fn test_generate_bincode_installs_runtime_files() {
    let install_dir = tempfile::tempdir().unwrap();
    let installer = Installer::new("Example.Types", install_dir.path()).plugin(BincodePlugin);
    let registry = Registry::new();

    installer.generate(&registry).unwrap();

    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Serde/ISerializer.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Serde/IDeserializer.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Serde/DeserializationError.cs")
            .exists()
    );
    assert!(
        !install_dir
            .path()
            .join("Facet/Runtime/Json/JsonSerde.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Serde/Unit.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Serde/StructuralEquality.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Bincode/BincodeSerializer.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Bincode/BincodeDeserializer.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Bincode/IBincodeSerializable.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Bincode/IBincodeDeserializable.cs")
            .exists()
    );

    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Serde/SerializationError.cs")
            .exists()
    );

    let serializer = std::fs::read_to_string(
        install_dir
            .path()
            .join("Facet/Runtime/Bincode/BincodeSerializer.cs"),
    )
    .unwrap();
    assert!(serializer.contains("new BincodeSerializer()"));
    assert!(serializer.contains("IBincodeSerializable"));
}

#[test]
fn test_generate_no_encoding_skips_runtime_files() {
    let install_dir = tempfile::tempdir().unwrap();
    let installer = Installer::new("Example.Types", install_dir.path());
    let registry = Registry::new();

    installer.generate(&registry).unwrap();

    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Serde/Unit.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Serde/StructuralEquality.cs")
            .exists()
    );
    assert!(
        !install_dir
            .path()
            .join("Facet/Runtime/Serde/ISerializer.cs")
            .exists()
    );
    assert!(!install_dir.path().join("Facet/Runtime/Bincode").exists());
    assert!(!install_dir.path().join("Facet/Runtime/Json").exists());
    assert!(install_dir.path().join("Example.Types.csproj").exists());
}

#[test]
fn test_generate_json_encoding_installs_serde_but_not_bincode() {
    let install_dir = tempfile::tempdir().unwrap();
    let installer = Installer::new("Example.Types", install_dir.path()).plugin(JsonPlugin);
    let registry = Registry::new();

    installer.generate(&registry).unwrap();

    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Serde/ISerializer.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Serde/IDeserializer.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Serde/SerializationError.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Serde/DeserializationError.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Serde/Unit.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Serde/StructuralEquality.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Json/JsonSerde.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Json/JsonConverters.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Json/JsonSyntax.cs")
            .exists()
    );
    assert!(
        install_dir
            .path()
            .join("Facet/Runtime/Json/JsonEnum.cs")
            .exists()
    );
    assert!(!install_dir.path().join("Facet/Runtime/Bincode").exists());
}

/// A plugin standing in for one that bridges to an FFI package: it contributes
/// an item in its own file that needs a `using` of its own.
#[derive(Debug)]
struct FfiPlugin;

impl EmitterPlugin<CSharp> for FfiPlugin {
    fn module_items(&self, _module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        let bridge = code! { public sealed class FfiBridge; };
        Ok(vec![
            Item::class("FfiBridge", bridge).in_own_file(["using Example.Shared;"]),
        ])
    }
}

#[test]
fn item_file_is_written_in_the_namespace_directory() {
    #[derive(Facet)]
    struct MyStruct {
        id: u32,
    }

    let registry = reflect!(MyStruct).unwrap();

    let install_dir = tempfile::tempdir().unwrap();

    Installer::new("Example.Types", install_dir.path())
        .plugin(BincodePlugin)
        .plugin(FfiPlugin)
        .generate(&registry)
        .unwrap();

    let file =
        std::fs::read_to_string(install_dir.path().join("Example/Types/FfiBridge.cs")).unwrap();

    // The module's usings and namespace, merged with those of the item, and none
    // of the other items.
    insta::assert_snapshot!(file, @r"
    using CommunityToolkit.Mvvm.ComponentModel;
    using Facet.Runtime.Serde;
    using System.Collections.Generic;
    using System.Collections.ObjectModel;
    using Facet.Runtime.Bincode;
    using Example.Shared;

    namespace Example.Types;

    public sealed class FfiBridge;
    ");
}

#[test]
fn external_serde_skips_the_runtime_but_keeps_item_files() {
    #[derive(Facet)]
    struct MyStruct {
        id: u32,
    }

    let registry = reflect!(MyStruct).unwrap();
    let install_dir = tempfile::tempdir().unwrap();
    Installer::new("Example.Types", install_dir.path())
        .plugin(BincodePlugin)
        .plugin(JsonPlugin)
        .plugin(FfiPlugin)
        .external_packages(&[ExternalPackage {
            for_namespace: "serde".to_string(),
            module_name: None,
            location: PackageLocation::Path("../Serde/Serde.csproj".to_string()),
            version: None,
        }])
        .generate(&registry)
        .unwrap();

    // The external package supplies the whole runtime, `Unit.cs` and
    // `StructuralEquality.cs` included.
    assert!(
        !install_dir
            .path()
            .join("Facet/Runtime/Serde/Unit.cs")
            .exists()
    );
    assert!(
        !install_dir
            .path()
            .join("Facet/Runtime/Serde/StructuralEquality.cs")
            .exists()
    );
    assert!(!install_dir.path().join("Facet").exists());

    assert!(install_dir.path().join("Example/Types/Types.cs").exists());
    let file =
        std::fs::read_to_string(install_dir.path().join("Example/Types/FfiBridge.cs")).unwrap();
    assert!(file.contains("namespace Example.Types;"));
    assert!(file.contains("public sealed class FfiBridge;"));

    let manifest =
        std::fs::read_to_string(install_dir.path().join("Example.Types.csproj")).unwrap();
    assert!(manifest.contains(r#"<ProjectReference Include="../Serde/Serde.csproj" />"#));
}

/// Generates `App`, which holds `Ext` of namespace `shared`, as package
/// `package` with `shared` provided by an external project, and returns the
/// install directory.
fn generate_with_external_shared(package: &str) -> tempfile::TempDir {
    use crate as fg;

    #[derive(Facet)]
    #[facet(fg::namespace = "shared")]
    struct Ext {
        x: u32,
    }

    #[derive(Facet)]
    struct App {
        e: Ext,
    }

    let registry = reflect!(App).unwrap();
    let install_dir = tempfile::tempdir().unwrap();
    Installer::new(package, install_dir.path())
        .plugin(BincodePlugin)
        .external_packages(&[ExternalPackage {
            for_namespace: "shared".to_string(),
            module_name: None,
            location: PackageLocation::Path("../Shared/Shared.csproj".to_string()),
            version: None,
        }])
        .generate(&registry)
        .unwrap();
    install_dir
}

fn files_in(dir: &std::path::Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in std::fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.push(
                    path.strip_prefix(dir)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    files.retain(|f| !f.starts_with("Facet/"));
    files.sort();
    files
}

/// The root module is named after the package, whose last segment `shared`
/// is spelled like the external namespace: it is still written (#186).
#[test]
fn root_module_is_written_when_the_package_ends_in_an_external_namespace() {
    let install_dir = generate_with_external_shared("Acme.shared");

    assert_eq!(
        files_in(install_dir.path()),
        ["Acme.shared.csproj", "Acme/shared/Shared.cs"]
    );
    let root = std::fs::read_to_string(install_dir.path().join("Acme/shared/Shared.cs")).unwrap();
    assert!(root.contains("namespace Acme.Shared;"), "{root}");
    assert!(root.contains("partial class App"), "{root}");
    assert!(!root.contains("class Ext"), "{root}");

    let manifest = std::fs::read_to_string(install_dir.path().join("Acme.shared.csproj")).unwrap();
    assert!(
        manifest.contains(r#"<ProjectReference Include="../Shared/Shared.csproj" />"#),
        "{manifest}"
    );
}

/// A namespace provided by an external package is not generated, and the
/// manifest references the package instead.
#[test]
fn external_namespace_module_is_skipped() {
    use crate as fg;

    #[derive(Facet)]
    #[facet(fg::namespace = "shared")]
    struct Ext {
        x: u32,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "internal")]
    struct Inner {
        y: u32,
    }

    #[derive(Facet)]
    struct App {
        e: Ext,
        i: Inner,
    }

    let registry = reflect!(App).unwrap();
    let install_dir = tempfile::tempdir().unwrap();
    Installer::new("Acme", install_dir.path())
        .plugin(BincodePlugin)
        .external_packages(&[
            ExternalPackage {
                for_namespace: "shared".to_string(),
                module_name: None,
                location: PackageLocation::Path("../Shared/Shared.csproj".to_string()),
                version: None,
            },
            ExternalPackage {
                for_namespace: "internal".to_string(),
                module_name: Some("Internal.Shared".to_string()),
                location: PackageLocation::Url(
                    "https://www.nuget.org/packages/Internal.Shared/1.2.3".to_string(),
                ),
                version: None,
            },
        ])
        .generate(&registry)
        .unwrap();

    assert_eq!(
        files_in(install_dir.path()),
        ["Acme.csproj", "Acme/Acme.cs"]
    );
    let manifest = std::fs::read_to_string(install_dir.path().join("Acme.csproj")).unwrap();
    assert!(
        manifest.contains(r#"<ProjectReference Include="../Shared/Shared.csproj" />"#),
        "{manifest}"
    );
    assert!(
        manifest.contains(r#"<PackageReference Include="Internal.Shared" Version="1.2.3" />"#),
        "{manifest}"
    );
}

/// The package ID and version read from each form of `NuGet` URL.
#[test]
fn nuget_url_names_the_package() {
    use super::NuGetUrl;

    for (url, id, version) in [
        (
            "https://www.nuget.org/packages/Acme.Contracts",
            Some("Acme.Contracts"),
            None,
        ),
        (
            "https://www.nuget.org/packages/Acme.Contracts/",
            Some("Acme.Contracts"),
            None,
        ),
        (
            "https://www.nuget.org/packages/Acme.Contracts/2.4.1",
            Some("Acme.Contracts"),
            Some("2.4.1"),
        ),
        (
            "https://www.nuget.org/packages/Acme.Contracts/2.4.1/",
            Some("Acme.Contracts"),
            Some("2.4.1"),
        ),
        (
            "https://www.nuget.org/packages/Acme.Contracts/2.4.1-beta.2?tab=readme#top",
            Some("Acme.Contracts"),
            Some("2.4.1-beta.2"),
        ),
        (
            "https://www.nuget.org/api/v2/package/Acme.Contracts/2.4.1",
            Some("Acme.Contracts"),
            Some("2.4.1"),
        ),
        (
            "https://www.nuget.org/api/v2/package/Acme.Contracts",
            Some("Acme.Contracts"),
            None,
        ),
        (
            "https://api.nuget.org/v3-flatcontainer/acme.contracts/2.4.1/acme.contracts.2.4.1.nupkg",
            Some("acme.contracts"),
            Some("2.4.1"),
        ),
        (
            "https://example.com/feed/Acme.Contracts.2.4.1.1-rc.1.nupkg",
            Some("Acme.Contracts"),
            Some("2.4.1.1-rc.1"),
        ),
        (
            "https://example.com/feed/Acme.Contracts.nupkg",
            Some("Acme.Contracts"),
            None,
        ),
        (
            "https://example.com/feed/Acme.Contracts/3.0.0",
            Some("Acme.Contracts"),
            Some("3.0.0"),
        ),
        (
            "https://example.com/feed/Acme.Contracts",
            Some("Acme.Contracts"),
            None,
        ),
        ("https://example.com/2.4.1", None, Some("2.4.1")),
        ("https://example.com/", None, None),
        ("https://example.com", None, None),
        ("Acme.Contracts", Some("Acme.Contracts"), None),
    ] {
        assert_eq!(NuGetUrl::parse(url), NuGetUrl { id, version }, "{url}");
    }
}

/// The `PackageReference` a URL package becomes: named by its `module_name`
/// first, then by its URL, then by its namespace; versioned by its `version`
/// first, then by its URL, then `1.0.0`.
#[test]
fn url_package_reference_name_and_version() {
    let reference = |url: &str, module_name: Option<&str>, version: Option<&str>| {
        let installer = Installer::new("Example", "/tmp").external_packages(&[ExternalPackage {
            for_namespace: "acme".to_string(),
            module_name: module_name.map(ToString::to_string),
            location: PackageLocation::Url(url.to_string()),
            version: version.map(ToString::to_string),
        }]);
        installer
            .make_manifest("Example")
            .lines()
            .find(|line| line.contains("PackageReference") && !line.contains("CommunityToolkit"))
            .unwrap()
            .trim()
            .to_string()
    };

    for (url, module_name, version, expected) in [
        (
            "https://www.nuget.org/packages/Acme.Contracts",
            None,
            Some("2.4.1"),
            r#"<PackageReference Include="Acme.Contracts" Version="2.4.1" />"#,
        ),
        (
            "https://www.nuget.org/packages/Acme.Contracts/2.4.1",
            None,
            None,
            r#"<PackageReference Include="Acme.Contracts" Version="2.4.1" />"#,
        ),
        (
            "https://www.nuget.org/api/v2/package/Acme.Contracts/2.4.1",
            None,
            Some("3.0.0"),
            r#"<PackageReference Include="Acme.Contracts" Version="3.0.0" />"#,
        ),
        (
            "https://www.nuget.org/packages/Acme.Contracts/",
            None,
            None,
            r#"<PackageReference Include="Acme.Contracts" Version="1.0.0" />"#,
        ),
        (
            "https://www.nuget.org/packages/Acme.Contracts/2.4.1",
            Some("Acme.Other"),
            None,
            r#"<PackageReference Include="Acme.Other" Version="2.4.1" />"#,
        ),
        (
            "https://example.com/feed/",
            Some("Acme.Other"),
            Some("1.1.0"),
            r#"<PackageReference Include="Acme.Other" Version="1.1.0" />"#,
        ),
        (
            "https://example.com/",
            None,
            None,
            r#"<PackageReference Include="acme" Version="1.0.0" />"#,
        ),
    ] {
        assert_eq!(reference(url, module_name, version), expected, "{url}");
    }
}

/// A plugin whose output, in the module `module`, names `types`.
#[derive(Debug)]
struct ReferencesPlugin {
    module: &'static str,
    types: Vec<QualifiedTypeName>,
}

impl EmitterPlugin<CSharp> for ReferencesPlugin {
    fn references(&self, config: &CodeGeneratorConfig) -> Vec<Format> {
        if config.module_name() == self.module {
            self.types.iter().cloned().map(Format::TypeName).collect()
        } else {
            vec![]
        }
    }
}

/// A plugin naming a type the registry does not have is a bug in the plugin,
/// though C# writes the reference fully qualified and needs nothing from it.
#[test]
fn a_plugin_s_reference_to_an_unregistered_type_is_rejected() {
    #[derive(Facet)]
    struct App {
        id: u32,
    }

    let registry = reflect!(App).unwrap();
    let error = Installer::new("Example.Types", tempfile::tempdir().unwrap().path())
        .plugin(ReferencesPlugin {
            module: "Example.Types",
            types: vec![QualifiedTypeName::namespaced(
                "kit".to_string(),
                "Presence".to_string(),
            )],
        })
        .generate(&registry)
        .unwrap_err();

    let crate::generation::GenerationError::Invalid(error) = error else {
        panic!("expected an invalid-input error, got {error:?}");
    };
    assert!(
        error.ends_with(
            "declares that module `Example.Types` references `kit::Presence`, which is not a \
             type in the registry"
        ),
        "{error}"
    );
}

/// An `Option<Option<T>>` would be declared `T??`, which C# rejects (CS1519),
/// so it is rejected before anything is written, including one whose inner
/// option is in a one-element tuple, which C# declares as its element (#236).
#[test]
fn rejects_an_option_of_an_option() {
    use crate::generation::{GenerationError, csharp::CSharpCodeGenerator};

    #[derive(Facet)]
    #[allow(dead_code, clippy::option_option)]
    struct Nested {
        value: Option<Option<u32>>,
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    struct InTuple {
        list: Vec<Option<(Option<String>,)>>,
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    struct Fine {
        value: Option<(u32,)>,
    }

    for (registry, name) in [
        (reflect!(Nested).unwrap(), "Nested"),
        (reflect!(InTuple).unwrap(), "InTuple"),
    ] {
        let message = format!(
            "C#: type `{name}` in the root namespace holds an `Option<Option<T>>`, which C# \
             cannot declare (`T??`); wrap the inner option in a struct or an enum"
        );

        let dir = tempfile::tempdir().unwrap();
        let installer = Installer::new("Example", dir.path())
            .plugin(BincodePlugin)
            .plugin(JsonPlugin);
        let GenerationError::Invalid(error) = installer.generate(&registry).unwrap_err() else {
            panic!("expected an invalid-input error");
        };
        assert_eq!(error, message);
        assert!(
            std::fs::read_dir(dir.path()).unwrap().next().is_none(),
            "nothing is written"
        );

        let config = CodeGeneratorConfig::new("Example".to_string());
        let mut out = Vec::new();
        let error = CSharpCodeGenerator::new(&config)
            .output(&mut out, &registry)
            .unwrap_err();
        assert_eq!(error.to_string(), message);
        assert!(out.is_empty(), "nothing is written");
    }

    // An option of a one-element tuple of anything else is fine.
    let dir = tempfile::tempdir().unwrap();
    Installer::new("Example", dir.path())
        .generate(&reflect!(Fine).unwrap())
        .unwrap();
}

/// The relative paths of the files under `dir`, sorted.
fn written_files(dir: &std::path::Path) -> Vec<String> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, files: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, files);
            } else {
                let relative = path.strip_prefix(root).unwrap();
                files.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files);
    files.sort();
    files
}

/// By default the installer writes `Example.Types.csproj`. With
/// `package_manifest(false)` it writes the same runtime and sources, and no
/// manifest.
#[test]
fn package_manifest_can_be_left_out() {
    #[derive(Facet)]
    struct MyStruct {
        id: u32,
    }

    let registry = reflect!(MyStruct).unwrap();

    let with_manifest = tempfile::tempdir().unwrap();
    Installer::new("Example.Types", with_manifest.path())
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();

    let without_manifest = tempfile::tempdir().unwrap();
    Installer::new("Example.Types", without_manifest.path())
        .plugin(BincodePlugin)
        .package_manifest(false)
        .generate(&registry)
        .unwrap();

    let with_manifest = written_files(with_manifest.path());
    let without_manifest = written_files(without_manifest.path());

    assert!(
        with_manifest
            .iter()
            .any(|file| file == "Example.Types.csproj")
    );
    assert!(without_manifest.iter().any(|file| {
        std::path::Path::new(file)
            .extension()
            .is_some_and(|extension| extension == "cs")
    }));

    let expected: Vec<String> = with_manifest
        .into_iter()
        .filter(|file| file != "Example.Types.csproj")
        .collect();
    assert_eq!(without_manifest, expected);
}

/// A field renamed to a name that starts with a digit is rejected before
/// anything is written, not even the runtime, in the root module or in a
/// namespace (#250). A module that an external package supplies is not
/// generated, so its names are not checked.
#[test]
fn rename_starting_with_a_digit_is_rejected_before_writing() {
    use crate as fg;
    use crate::generation::GenerationError;

    #[derive(Facet)]
    #[allow(dead_code)]
    struct Probe {
        #[facet(rename = "2nd")]
        second: u8,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    #[allow(dead_code)]
    struct Kit {
        #[facet(rename = "2nd")]
        second: u8,
    }

    for registry in [reflect!(Probe).unwrap(), reflect!(Kit).unwrap()] {
        let owner = registry.keys().next().unwrap().name.clone();
        let dir = tempfile::tempdir().unwrap();
        let GenerationError::Invalid(error) = Installer::new("Example", dir.path())
            .plugin(BincodePlugin)
            .generate(&registry)
            .unwrap_err()
        else {
            panic!("expected an invalid-input error");
        };

        assert_eq!(
            error,
            format!(
                "C#: field `2nd` of `{owner}` would become `2nd`, which is not a valid \
                 identifier because it starts with a digit; rename it with \
                 #[facet(rename = \"...\")] to a name that starts with a letter"
            )
        );
        assert!(
            std::fs::read_dir(dir.path()).unwrap().next().is_none(),
            "nothing is written"
        );
    }

    let dir = tempfile::tempdir().unwrap();
    Installer::new("Example", dir.path())
        .external_packages(&[ExternalPackage {
            for_namespace: "kit".to_string(),
            location: PackageLocation::Path("../Kit".to_string()),
            module_name: None,
            version: None,
        }])
        .plugin(BincodePlugin)
        .generate(&reflect!(Kit).unwrap())
        .unwrap();
}

/// Two fields of a struct or of a struct variant whose names become the same
/// C# property would be declared twice (CS0102), so they are rejected before
/// anything is written (#272). A module that an external package supplies is
/// not generated, so its names are not checked.
#[test]
fn rejects_two_fields_with_the_same_property() {
    use crate as fg;
    use crate::generation::{GenerationError, csharp::CSharpCodeGenerator};

    #[derive(Facet)]
    #[allow(dead_code)]
    struct Foo {
        keys: u32,
        keys_: u32,
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    struct Keys {
        keys: u32,
        keys_: u32,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Event {
        Moved { keys: u32, keys_: u32 },
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    #[allow(dead_code)]
    struct Kit {
        keys: u32,
        keys_: u32,
    }

    for (registry, owner, property) in [
        (
            reflect!(Foo).unwrap(),
            "type `Foo` in the root namespace",
            "Keys",
        ),
        (
            reflect!(Keys).unwrap(),
            "type `Keys` in the root namespace",
            "Keys_",
        ),
        (
            reflect!(Event).unwrap(),
            "variant `Event::Moved` in the root namespace",
            "Keys",
        ),
        (
            reflect!(Kit).unwrap(),
            "type `Kit` in namespace \"kit\"",
            "Keys",
        ),
    ] {
        let message = format!(
            "C#: fields `keys` and `keys_` of {owner} would both become the property \
             `{property}`; rename one of them with #[facet(rename = \"...\")]"
        );

        let dir = tempfile::tempdir().unwrap();
        let GenerationError::Invalid(error) = Installer::new("Example", dir.path())
            .plugin(BincodePlugin)
            .plugin(JsonPlugin)
            .generate(&registry)
            .unwrap_err()
        else {
            panic!("expected an invalid-input error");
        };
        assert_eq!(error, message);
        assert!(
            std::fs::read_dir(dir.path()).unwrap().next().is_none(),
            "nothing is written"
        );

        let config = CodeGeneratorConfig::new("Example".to_string());
        let mut out = Vec::new();
        let error = CSharpCodeGenerator::new(&config)
            .output(&mut out, &registry)
            .unwrap_err();
        assert_eq!(error.to_string(), message);
        assert!(out.is_empty(), "nothing is written");
    }

    let dir = tempfile::tempdir().unwrap();
    Installer::new("Example", dir.path())
        .external_packages(&[ExternalPackage {
            for_namespace: "kit".to_string(),
            location: PackageLocation::Path("../Kit".to_string()),
            module_name: None,
            version: None,
        }])
        .plugin(BincodePlugin)
        .generate(&reflect!(Kit).unwrap())
        .unwrap();
}

/// Two variants of a data enum whose names become the same C# record would be
/// declared twice (CS0102), so they are rejected before anything is written.
/// The variant `Event` of `enum Event` becomes the record `Event_` (#270), so
/// it collides with a variant `Event_`.
#[test]
fn rejects_two_variants_with_the_same_record() {
    use crate as fg;
    use crate::generation::{GenerationError, csharp::CSharpCodeGenerator};

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code, non_camel_case_types)]
    enum Event {
        Event(u32),
        Event_(u32),
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code, non_camel_case_types)]
    enum Shape {
        Other(u32),
        Other_ { x: u32 },
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    #[repr(C)]
    #[allow(dead_code, non_camel_case_types)]
    enum Signal {
        Signal(u32),
        Signal_(u32),
    }

    for (registry, owner, first, second, record) in [
        (
            reflect!(Event).unwrap(),
            "type `Event` in the root namespace",
            "Event",
            "Event_",
            "Event_",
        ),
        (
            reflect!(Shape).unwrap(),
            "type `Shape` in the root namespace",
            "Other",
            "Other_",
            "Other",
        ),
        (
            reflect!(Signal).unwrap(),
            "type `Signal` in namespace \"kit\"",
            "Signal",
            "Signal_",
            "Signal_",
        ),
    ] {
        let message = format!(
            "C#: variants `{first}` and `{second}` of {owner} would both become the record \
             `{record}`; rename one of them with #[facet(rename = \"...\")]"
        );

        let dir = tempfile::tempdir().unwrap();
        let GenerationError::Invalid(error) = Installer::new("Example", dir.path())
            .plugin(BincodePlugin)
            .plugin(JsonPlugin)
            .generate(&registry)
            .unwrap_err()
        else {
            panic!("expected an invalid-input error");
        };
        assert_eq!(error, message);
        assert!(
            std::fs::read_dir(dir.path()).unwrap().next().is_none(),
            "nothing is written"
        );

        let config = CodeGeneratorConfig::new("Example".to_string());
        let mut out = Vec::new();
        let error = CSharpCodeGenerator::new(&config)
            .output(&mut out, &registry)
            .unwrap_err();
        assert_eq!(error.to_string(), message);
        assert!(out.is_empty(), "nothing is written");
    }
}

/// For an enum, the check looks at all the variants before the fields of a
/// struct variant, as the Kotlin check does. So two variants that become one
/// record are reported before two fields of an earlier struct variant that
/// become one property.
#[test]
fn reports_two_variants_with_the_same_record_before_two_fields_of_a_variant() {
    use crate::generation::{GenerationError, csharp::CSharpCodeGenerator};

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Change {
        Edit {
            #[facet(rename = "first-name")]
            first: String,
            first_name: String,
        },
        OnHold(u32),
        #[facet(rename = "on_hold")]
        Other(u32),
    }

    let registry = reflect!(Change).unwrap();
    let message = "C#: variants `OnHold` and `on_hold` of type `Change` in the root namespace \
                   would both become the record `OnHold`; rename one of them with \
                   #[facet(rename = \"...\")]";

    let dir = tempfile::tempdir().unwrap();
    let GenerationError::Invalid(error) = Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap_err()
    else {
        panic!("expected an invalid-input error");
    };
    assert_eq!(error, message);
    assert!(
        std::fs::read_dir(dir.path()).unwrap().next().is_none(),
        "nothing is written"
    );

    let config = CodeGeneratorConfig::new("Example".to_string());
    let error = CSharpCodeGenerator::new(&config)
        .output(&mut Vec::new(), &registry)
        .unwrap_err();
    assert_eq!(error.to_string(), message);
}

/// An enum whose variants are all unit variants is a C# `enum`. Two variants
/// whose names become the same member would be declared twice (CS0102), so
/// they are rejected before anything is written (#282). A member can have the
/// name of its enum, so in `enum Color`, the variants `Color` and `Color_`
/// both become the member `Color`.
#[test]
fn rejects_two_unit_variants_with_the_same_member() {
    use crate as fg;
    use crate::generation::{GenerationError, csharp::CSharpCodeGenerator};

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code, non_camel_case_types)]
    enum Color {
        Color,
        Color_,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code, non_camel_case_types)]
    enum E {
        Foo,
        Bar,
        Foo_,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    #[repr(C)]
    #[allow(dead_code, non_camel_case_types)]
    enum Level {
        High,
        high,
    }

    for (registry, owner, first, second, member) in [
        (
            reflect!(Color).unwrap(),
            "type `Color` in the root namespace",
            "Color",
            "Color_",
            "Color",
        ),
        (
            reflect!(E).unwrap(),
            "type `E` in the root namespace",
            "Foo",
            "Foo_",
            "Foo",
        ),
        (
            reflect!(Level).unwrap(),
            "type `Level` in namespace \"kit\"",
            "High",
            "high",
            "High",
        ),
    ] {
        let message = format!(
            "C#: variants `{first}` and `{second}` of {owner} would both become the enum \
             member `{member}`; rename one of them with #[facet(rename = \"...\")]"
        );

        let dir = tempfile::tempdir().unwrap();
        let GenerationError::Invalid(error) = Installer::new("Example", dir.path())
            .plugin(BincodePlugin)
            .plugin(JsonPlugin)
            .generate(&registry)
            .unwrap_err()
        else {
            panic!("expected an invalid-input error");
        };
        assert_eq!(error, message);
        assert!(
            std::fs::read_dir(dir.path()).unwrap().next().is_none(),
            "nothing is written"
        );

        let config = CodeGeneratorConfig::new("Example".to_string());
        let mut out = Vec::new();
        let error = CSharpCodeGenerator::new(&config)
            .output(&mut out, &registry)
            .unwrap_err();
        assert_eq!(error.to_string(), message);
        assert!(out.is_empty(), "nothing is written");
    }
}

/// The JSON runtime's `JsonConverters.Tuple` converters stop at twelve elements, so with the JSON
/// plugin a longer tuple is rejected before anything is written (#223). Bincode and the type
/// declarations have no limit, so without the JSON plugin such a tuple generates.
#[test]
fn rejects_a_tuple_of_more_than_twelve_elements_with_json() {
    use std::sync::Arc;

    use crate::{
        generation::{GenerationError, csharp::CSharpCodeGenerator},
        reflection::format::{ContainerFormat, Doc, Format, Named},
    };

    fn registry(len: usize) -> Registry {
        let tuple = Format::Tuple(vec![Format::U8; len]);
        Registry::from([
            (
                QualifiedTypeName::root("Wide".to_string()),
                ContainerFormat::Struct(
                    vec![Named {
                        name: "list".to_string(),
                        doc: Doc::new(),
                        value: Format::Seq(Box::new(tuple)),
                    }],
                    Doc::new(),
                ),
            ),
            (
                QualifiedTypeName::root("Long".to_string()),
                ContainerFormat::TupleStruct(vec![Format::U8; 13], Doc::new()),
            ),
        ])
    }

    /// A plugin that imports the JSON runtime's namespace, but is not the JSON plugin.
    #[derive(Debug)]
    struct ImportsJsonRuntime;

    impl EmitterPlugin<CSharp> for ImportsJsonRuntime {
        fn imports(&self, _config: &CodeGeneratorConfig) -> Vec<String> {
            vec!["using Facet.Runtime.Json;".to_string()]
        }
    }

    let message = "C#: type `Wide` in the root namespace holds a tuple of 13 elements, but the \
                   JSON runtime's `JsonConverters.Tuple` converters stop at 12 elements; group some \
                   of its elements into a struct or a nested tuple";

    for plugins in [
        vec![Arc::new(JsonPlugin) as Arc<dyn EmitterPlugin<CSharp>>],
        vec![Arc::new(BincodePlugin), Arc::new(JsonPlugin)],
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut installer = Installer::new("Example", dir.path());
        installer.plugins.clone_from(&plugins);
        let GenerationError::Invalid(error) = installer.generate(&registry(13)).unwrap_err() else {
            panic!("expected an invalid-input error");
        };
        assert_eq!(error, message);
        assert!(
            std::fs::read_dir(dir.path()).unwrap().next().is_none(),
            "nothing is written"
        );

        // The generator on its own rejects it too, having written nothing.
        let config = CodeGeneratorConfig::new("Example".to_string());
        let mut out = Vec::new();
        let error = CSharpCodeGenerator::new(&config)
            .with_plugins(plugins.clone())
            .output(&mut out, &registry(13))
            .unwrap_err();
        assert_eq!(error.to_string(), message);
        assert!(out.is_empty(), "nothing is written");

        // Twelve is the most there is a `JsonConverters.Tuple` for.
        let dir = tempfile::tempdir().unwrap();
        let mut installer = Installer::new("Example", dir.path());
        installer.plugins = plugins;
        installer.generate(&registry(12)).unwrap();
    }

    // Without the JSON plugin, a tuple of any length generates. A plugin that only imports the
    // JSON runtime's namespace is not the JSON plugin.
    for plugins in [
        vec![Arc::new(BincodePlugin) as Arc<dyn EmitterPlugin<CSharp>>],
        vec![Arc::new(BincodePlugin), Arc::new(ImportsJsonRuntime)],
        vec![],
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut installer = Installer::new("Example", dir.path());
        installer.plugins.clone_from(&plugins);
        installer.generate(&registry(13)).unwrap();

        let config = CodeGeneratorConfig::new("Example".to_string());
        let mut out = Vec::new();
        CSharpCodeGenerator::new(&config)
            .with_plugins(plugins)
            .output(&mut out, &registry(13))
            .unwrap();
    }
}

/// A plugin that references a type that is not in the registry makes
/// `generate` fail. The installer writes no file, not even `Unit.cs`, the
/// runtime or an empty source file (#320).
#[test]
fn a_plugin_s_reference_to_an_unregistered_type_writes_nothing() {
    use crate::generation::GenerationError;

    #[derive(Facet)]
    struct App {
        id: u32,
    }

    let registry = reflect!(App).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let GenerationError::Invalid(error) = Installer::new("Example.Types", dir.path())
        .plugin(BincodePlugin)
        .plugin(ReferencesPlugin {
            module: "Example.Types",
            types: vec![QualifiedTypeName::namespaced(
                "kit".to_string(),
                "Presence".to_string(),
            )],
        })
        .generate(&registry)
        .unwrap_err()
    else {
        panic!("expected an invalid-input error");
    };

    assert!(
        error.ends_with("references `kit::Presence`, which is not a type in the registry"),
        "{error}"
    );
    assert_eq!(written_files(dir.path()), Vec::<String>::new());
}

/// The installer does not generate a namespace that an external package
/// provides, so it does not check that namespace. An `Option<Option<T>>`
/// there does not stop `generate`. The same field in a generated namespace
/// fails (#321).
#[test]
fn an_option_of_an_option_in_an_external_namespace_is_not_checked() {
    use crate as fg;
    use crate::generation::GenerationError;

    #[derive(Facet)]
    #[facet(fg::namespace = "shared")]
    #[allow(dead_code, clippy::option_option)]
    struct Ext {
        value: Option<Option<u32>>,
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    struct App {
        e: Ext,
    }

    let registry = reflect!(App).unwrap();

    let dir = tempfile::tempdir().unwrap();
    Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .external_packages(&[ExternalPackage {
            for_namespace: "shared".to_string(),
            module_name: None,
            location: PackageLocation::Path("../Shared/Shared.csproj".to_string()),
            version: None,
        }])
        .generate(&registry)
        .unwrap();
    assert_eq!(
        files_in(dir.path()),
        ["Example.csproj", "Example/Example.cs"]
    );

    let dir = tempfile::tempdir().unwrap();
    let GenerationError::Invalid(error) = Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap_err()
    else {
        panic!("expected an invalid-input error");
    };
    assert!(
        error.starts_with("C#: type `Ext` in namespace \"shared\" holds an `Option<Option<T>>`"),
        "{error}"
    );
    assert_eq!(written_files(dir.path()), Vec::<String>::new());
}

/// Generates `Root`, which holds `Child` of namespace `child`, as package
/// `Example.Types` with `BincodePlugin` and `FfiPlugin`, and returns the
/// install directory.
fn generate_two_modules(external_packages: &[ExternalPackage]) -> tempfile::TempDir {
    use crate as fg;

    #[derive(Facet)]
    #[facet(fg::namespace = "child")]
    struct Child {
        id: u32,
    }

    #[derive(Facet)]
    struct Root {
        child: Child,
    }

    let registry = reflect!(Root).unwrap();
    let dir = tempfile::tempdir().unwrap();
    Installer::new("Example.Types", dir.path())
        .plugin(BincodePlugin)
        .plugin(FfiPlugin)
        .external_packages(external_packages)
        .generate(&registry)
        .unwrap();
    dir
}

/// The installer writes each runtime file, the source of both modules, the
/// item file of both modules and the `.csproj`. A file that the
/// installer stops writing fails this test.
#[test]
fn installer_writes_every_file() {
    let dir = generate_two_modules(&[]);

    assert_eq!(
        written_files(dir.path()),
        [
            "Example.Types.csproj",
            "Example/Types/FfiBridge.cs",
            "Example/Types/Types.cs",
            "Example/Types/child/Child.cs",
            "Example/Types/child/FfiBridge.cs",
            "Facet/Runtime/Bincode/BincodeContainers.cs",
            "Facet/Runtime/Bincode/BincodeDeserializer.cs",
            "Facet/Runtime/Bincode/BincodeSerializer.cs",
            "Facet/Runtime/Bincode/IBincodeDeserializable.cs",
            "Facet/Runtime/Bincode/IBincodeSerializable.cs",
            "Facet/Runtime/Serde/DeserializationError.cs",
            "Facet/Runtime/Serde/IDeserializer.cs",
            "Facet/Runtime/Serde/ISerializer.cs",
            "Facet/Runtime/Serde/SerializationError.cs",
            "Facet/Runtime/Serde/StructuralEquality.cs",
            "Facet/Runtime/Serde/Unit.cs",
        ]
    );
}

/// With an external `serde` package, the installer writes no runtime file.
/// It still writes the source of both modules, the item file of both
/// modules and the `.csproj`. A file that the installer stops writing fails
/// this test.
#[test]
fn installer_writes_every_file_with_external_serde() {
    let dir = generate_two_modules(&[ExternalPackage {
        for_namespace: "serde".to_string(),
        module_name: None,
        location: PackageLocation::Path("../Serde/Serde.csproj".to_string()),
        version: None,
    }]);

    assert_eq!(
        written_files(dir.path()),
        [
            "Example.Types.csproj",
            "Example/Types/FfiBridge.cs",
            "Example/Types/Types.cs",
            "Example/Types/child/Child.cs",
            "Example/Types/child/FfiBridge.cs",
        ]
    );
}

/// A plugin that declares, in each module, that its code uses `formats`.
#[derive(Debug)]
struct FormatsPlugin {
    formats: Vec<Format>,
}

impl EmitterPlugin<CSharp> for FormatsPlugin {
    fn references(&self, _config: &CodeGeneratorConfig) -> Vec<Format> {
        self.formats.clone()
    }
}

/// A format that a plugin declares gives the module the same imports and the
/// same classes of the Bincode plugin as a field of that format (#425).
#[test]
fn a_plugin_s_referenced_format_is_declared_as_a_field_of_that_format_is() {
    mod declared {
        use facet::Facet;

        #[derive(Facet)]
        pub struct App {
            pub flag: bool,
        }
    }

    mod field {
        use facet::Facet;

        #[derive(Facet)]
        pub struct App {
            pub flag: bool,
            pub value: Option<char>,
        }
    }

    let generate = |registry: &crate::Registry, formats: Vec<Format>| {
        let install_dir = tempfile::tempdir().unwrap();
        Installer::new("Example", install_dir.path())
            .plugin(BincodePlugin)
            .plugin(FormatsPlugin { formats })
            .generate(registry)
            .unwrap();
        let root = std::fs::read_to_string(install_dir.path().join("Example/Example.cs")).unwrap();
        let (header, rest) = root.split_once("App").unwrap();
        let (_, items) = rest.split_once("\n}\n").unwrap();
        format!("{header}{items}")
    };

    let declared = generate(
        &reflect!(declared::App).unwrap(),
        vec![Format::Option(Box::new(Format::Char))],
    );
    let field = generate(&reflect!(field::App).unwrap(), vec![]);
    assert_eq!(declared, field);
    assert!(
        declared.contains("internal static class CharSerde"),
        "{declared}"
    );
}

/// A class that a plugin's referenced format adds takes part in the check for a
/// type with the name of an item (#425).
#[test]
fn an_item_for_a_plugin_s_referenced_format_collides_with_a_type() {
    #[derive(Facet)]
    struct CharSerde {
        flag: bool,
    }

    let registry = reflect!(CharSerde).unwrap();
    let error = Installer::new("Example", tempfile::tempdir().unwrap().path())
        .plugin(BincodePlugin)
        .plugin(FormatsPlugin {
            formats: vec![Format::Char],
        })
        .generate(&registry)
        .unwrap_err();

    let crate::generation::GenerationError::Invalid(error) = error else {
        panic!("expected an invalid-input error, got {error:?}");
    };
    assert!(error.contains("CharSerde"), "{error}");

    // Without the declared format, the module does not have the class `CharSerde`.
    Installer::new("Example", tempfile::tempdir().unwrap().path())
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();
}

/// Only the JSON plugin has the limit of `JsonConverters.Tuple`. A plugin of
/// another author that declares the same runtime class does not get it (#433).
#[test]
fn a_plugin_that_declares_the_json_runtime_class_does_not_get_the_json_tuple_limit() {
    use crate::{
        generation::csharp::CSharpCodeGenerator,
        reflection::format::{ContainerFormat, Doc},
    };

    /// Has its own class `JsonConverters`, which has no limit.
    #[derive(Debug)]
    struct OtherJsonPlugin;

    impl EmitterPlugin<CSharp> for OtherJsonPlugin {
        fn runtime_declarations(&self) -> Vec<String> {
            vec!["Facet.Runtime.Json.JsonConverters".to_string()]
        }
    }

    let registry = Registry::from([(
        QualifiedTypeName::root("Wide".to_string()),
        ContainerFormat::NewTypeStruct(Box::new(Format::Tuple(vec![Format::U8; 13])), Doc::new()),
    )]);

    Installer::new("Example", tempfile::tempdir().unwrap().path())
        .plugin(OtherJsonPlugin)
        .generate(&registry)
        .unwrap();

    let config = CodeGeneratorConfig::new("Example".to_string());
    let mut out = Vec::new();
    CSharpCodeGenerator::new(&config)
        .with_plugins(vec![std::sync::Arc::new(OtherJsonPlugin)])
        .output(&mut out, &registry)
        .unwrap();
    assert!(String::from_utf8(out).unwrap().contains("class Wide"));
}

/// With the JSON plugin, a tuple of more than twelve elements that a plugin
/// declares is accepted. The JSON plugin writes a converter only for each
/// field of a type of the module, so it does not use `JsonConverters.Tuple` for
/// a declared tuple. C# can declare a tuple of any length.
#[test]
fn a_plugin_s_referenced_tuple_of_more_than_twelve_elements_is_accepted_with_json() {
    #[derive(Facet)]
    struct App {
        flag: bool,
    }

    Installer::new("Example", tempfile::tempdir().unwrap().path())
        .plugin(JsonPlugin)
        .plugin(FormatsPlugin {
            formats: vec![Format::Tuple(vec![Format::U8; 13])],
        })
        .generate(&reflect!(App).unwrap())
        .unwrap();
}

/// An `Option<Option<T>>` that a plugin declares is rejected, as a field of
/// that format is, also when the inner option is in a one-element tuple. No
/// type holds the format, so the error names the plugin and the module
/// (#428).
#[test]
fn a_plugin_s_referenced_option_of_an_option_is_rejected() {
    #[derive(Facet)]
    struct App {
        flag: bool,
    }

    let option = |format: Format| Format::Option(Box::new(format));
    for format in [
        option(option(Format::U32)),
        Format::Seq(Box::new(option(Format::Tuple(vec![option(Format::Str)])))),
    ] {
        let plugin = FormatsPlugin {
            formats: vec![format],
        };
        let name = EmitterPlugin::name(&plugin).to_string();
        let error = Installer::new("Example", tempfile::tempdir().unwrap().path())
            .plugin(BincodePlugin)
            .plugin(plugin)
            .generate(&reflect!(App).unwrap())
            .unwrap_err();

        let crate::generation::GenerationError::Invalid(error) = error else {
            panic!("expected an invalid-input error, got {error:?}");
        };
        assert!(error.starts_with("C#: "), "{error}");
        assert!(error.contains(&name), "{error}");
        assert!(error.contains("module `Example`"), "{error}");
        assert!(error.contains("`Option<Option<T>>`"), "{error}");
    }

    // A one-element tuple of a plain value is fine.
    Installer::new("Example", tempfile::tempdir().unwrap().path())
        .plugin(BincodePlugin)
        .plugin(FormatsPlugin {
            formats: vec![option(Format::Tuple(vec![Format::U32]))],
        })
        .generate(&reflect!(App).unwrap())
        .unwrap();
}
