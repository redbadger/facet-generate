# C#

The C# installer writes an SDK-style .NET project: a `.csproj` file, one
file-scoped C# namespace per namespace under the root namespace, and the
runtime under `Facet/Runtime/`. The project builds with `dotnet build` as it is
written.

## Quick start

Reflect the types into a [`Registry`](crate::Registry), then hand it to
[`csharp::Installer`](crate::generation::csharp::Installer):

**Rust**
```rust
use facet::Facet;
use facet_generate as fg;
# #[cfg(feature = "csharp")]
use facet_generate::{
    generation::{bincode::BincodePlugin, csharp, json::JsonPlugin},
    reflection::RegistryBuilder,
};

#[derive(Facet)]
#[facet(fg::namespace = "geometry")]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Facet)]
#[repr(C)]
pub enum Shape {
    Circle { centre: Point, radius: f64 },
    Label(String),
    Empty,
}

#[derive(Facet)]
pub struct Drawing {
    pub name: String,
    pub shapes: Vec<Shape>,
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
# #[cfg(feature = "csharp")]
# {
let registry = RegistryBuilder::new().add_type::<Drawing>()?.build()?;
let out_dir = std::env::temp_dir().join("facet_generate_guide_csharp");

csharp::Installer::new("Example.Drawing", &out_dir)
    .plugin(BincodePlugin)
    .plugin(JsonPlugin)
    .generate(&registry)?;

assert!(out_dir.join("Example.Drawing.csproj").exists());
assert!(out_dir.join("Example/Drawing/geometry/Geometry.cs").exists());
# }
# Ok(())
# }
```

The `fg::` attributes expand to paths in the `facet-generate-attrs` crate, so a
crate that uses them depends on it as well as on `facet` and `facet_generate`:
`cargo add facet facet_generate facet-generate-attrs`.

The installer is a builder. Everything on it is optional apart from the two
arguments to [`new`](crate::generation::csharp::Installer::new):

| Method | What it does |
|---|---|
| [`new(package_name, dir)`](crate::generation::csharp::Installer::new) | Names the root namespace, dot-separated (`Example.Drawing`), which also names the `.csproj` file, and the directory the project is written to. |
| [`plugin`](crate::generation::csharp::Installer::plugin) | Adds an [`EmitterPlugin`](crate::generation::plugin::EmitterPlugin), such as [`BincodePlugin`](crate::generation::bincode::BincodePlugin) or [`JsonPlugin`](crate::generation::json::JsonPlugin). Call it once per plugin. Without one, only the type declarations are written. |
| [`external_packages`](crate::generation::csharp::Installer::external_packages) | Takes namespaces from projects or NuGet packages generated separately; see [External packages](#external-packages). |
| [`package_manifest`](crate::generation::csharp::Installer::package_manifest) | If the project around the sources has its own manifest, pass `false` to leave out the `.csproj` file. The default is `true`. The installer does not delete the `.csproj` file that an earlier run wrote, so the caller must delete it. |
| [`external_namespace`](crate::generation::csharp::Installer::external_namespace) | Maps a Rust namespace to the full CLR namespace supplied by an external package. |
| [`generate`](crate::generation::csharp::Installer::generate) | Checks the namespaces, then writes the runtime, the sources and the project file. |

[`make_manifest`](crate::generation::csharp::Installer::make_manifest) returns
the text of the `.csproj` file without writing anything.

## What gets written

The example above, with only `BincodePlugin`, writes:

**Directory tree**
```text
Drawing/
├── Example.Drawing.csproj
├── Example/Drawing/
│   ├── Drawing.cs               Drawing, Shape (the root namespace)
│   └── geometry/
│       └── Geometry.cs          Point (namespace "geometry")
└── Facet/Runtime/               the runtime
    ├── Bincode/
    │   ├── BincodeContainers.cs
    │   ├── BincodeDeserializer.cs
    │   ├── BincodeSerializer.cs
    │   ├── IBincodeDeserializable.cs
    │   └── IBincodeSerializable.cs
    └── Serde/
        ├── DeserializationError.cs
        ├── IDeserializer.cs
        ├── ISerializer.cs
        ├── SerializationError.cs
        ├── StructuralEquality.cs
        └── Unit.cs
```

and this project file:

**XML** (`Example.Drawing.csproj`)
```xml
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <TargetFramework>net10.0</TargetFramework>
    <ImplicitUsings>enable</ImplicitUsings>
    <Nullable>enable</Nullable>
    <RootNamespace>Example.Drawing</RootNamespace>
  </PropertyGroup>

  <ItemGroup>
    <PackageReference Include="CommunityToolkit.Mvvm" Version="8.4.2" />
  </ItemGroup>
</Project>
```

The project targets `net10.0` with implicit usings and nullable reference
types enabled, and sets `RootNamespace` to the package name. Its one package
reference, `CommunityToolkit.Mvvm` 8.4.2, provides the `ObservableObject` base
class and the `[ObservableProperty]` source generator that the generated
classes use. System.Text.Json, which `JsonPlugin`'s code uses, comes with .NET.
External packages and plugins add references of their own.

If you build the generated code with your own `.csproj`, it must reference
`CommunityToolkit.Mvvm` 8.4.1 or later and use C# 14 or later. C# 14 is the
default for `net10.0`. The generated classes declare partial properties, and
toolkit 8.4.0 does not write their implementation at C# 14 (CS9248).

## Runtimes

The runtime is written under `Facet/Runtime/`, in the namespaces
`Facet.Runtime.Serde`, `Facet.Runtime.Bincode` and `Facet.Runtime.Json`.

| Plugins | Runtime files |
|---|---|
| none | `Serde/Unit.cs`, `Serde/StructuralEquality.cs` |
| [`BincodePlugin`](crate::generation::bincode::BincodePlugin) | `Serde/` (`Unit`, `StructuralEquality`, `ISerializer`, `IDeserializer`, the errors) and `Bincode/` (`BincodeSerializer`, `BincodeDeserializer`, `IBincodeSerializable`, `IBincodeDeserializable`, `BincodeContainers`) |
| [`JsonPlugin`](crate::generation::json::JsonPlugin) | `Serde/` and `Json/` (`JsonSerde`, `JsonConverters`, `JsonSyntax`, `JsonEnum`) |
| both | the union of the two |

`Unit.cs` is written even without a plugin, because Rust's `()` becomes the
`Unit` type that it declares. `StructuralEquality.cs` is written too, because
the variant records use its comparers (see [Equality](#equality)).

When an external package provides the namespace `serde`, no runtime is
written. The external package supplies the whole runtime (`Serde/`, `Bincode/`
and `Json/`, `Unit.cs` and `StructuralEquality.cs` included), and the
`.csproj` references it with the
entry's [`PackageLocation`](crate::generation::PackageLocation). The generated
code uses the same `Facet.Runtime` namespaces, so a runtime generated on its
own by the C# installer, as a project with no types, can be that package.

## Namespaces

Each namespace set with `#[facet(fg::namespace = "...")]` becomes the C#
namespace `<RootNamespace>.<Namespace>`, each segment in `UpperCamelCase`,
declared file-scoped in `<package path>/<namespace>/<Namespace>.cs`: namespace
`geometry` under `Example.Drawing` becomes `Example.Drawing.Geometry`, in
`Example/Drawing/geometry/Geometry.cs`. The directory keeps the namespace's
spelling; the file is named in `UpperCamelCase`. Types in the root namespace go
in the root namespace, in a file named after its last segment.

Type references to other modules and to the root namespace are written fully
qualified, so no `using` directives are needed between modules:

**C#** (`Example/Drawing/Drawing.cs`)
```csharp
namespace Example.Drawing;

public abstract record Shape : IBincodeSerializable, IBincodeDeserializable<Shape> {
    public sealed partial record Circle(Example.Drawing.Geometry.Point Centre, double Radius) : Shape;
    public sealed partial record Label(string Value) : Shape;
    public sealed partial record Empty() : Shape;
    // …
}
```

Every generated namespace is nested in the root namespace, so before writing
anything the installer rejects namespaces that would not compile or would
overwrite each other. Each error names both sides and says what to change:

- a namespace that becomes the name of a root type, which the root namespace
  cannot hold both of (CS0101):

  **Error message**
  ```text
  C#: namespace "kv" becomes `Example.Kv`, the same as type `Kv` in the root namespace. Rename the type with `#[facet(rename = "...")]` or choose a different namespace
  ```

- a namespace that becomes the name of a builtin the generated code writes
  unqualified, when the registry uses it:

  **Error message**
  ```text
  C#: namespace "unit" becomes `Example.Unit`, the same as the builtin `Unit`, which the generated code writes unqualified, so every module in `Example` would find the namespace instead. Choose a different namespace
  ```

- two namespaces whose files differ only in case (`kv` and `Kv`), which are one
  file on a case-insensitive file system;
- a qualified reference whose first segment names a type or namespace in scope,
  which C# would look the rest of the reference up in:

  **Error message**
  ```text
  C#: `App` refers to type `Inner` in namespace "app" as `App.App.Inner`, whose first segment is `App`, the same as namespace "app", which becomes `App.App`. Choose a different namespace or package name
  ```

A type named like one the generated code declares or uses (`Enum`, `Facet`,
`BincodeSerializer`, `ISerializer`, …) is rejected too. So is a type with the
name of a class that a plugin declares in the same namespace. Examples are a
struct `ColorBincode` beside an enum `Color` with unit variants only, with the
Bincode plugin, and a struct `FooJsonConverter` beside a type `Foo`, with the
JSON plugin:

**Error message**
```text
C#: type `ColorBincode` in the root namespace has the same name as `ColorBincode`, which `BincodePlugin` declares for type `Color` in the root namespace. Rename one of the types with `#[facet(rename = "...")]`
```

## External packages

An [`ExternalPackage`](crate::generation::ExternalPackage) says that a
namespace's types come from another project, generated separately. The
installer skips that namespace's module and adds a reference to the project
file. Use [`external_namespace`](crate::generation::csharp::Installer::external_namespace)
to give its types their full CLR namespace, including the other project's root.
The mapping preserves casing and writes references through `global::`, so a
local type cannot hide the namespace. Without a mapping, references retain the
earlier `<RootNamespace>.<Namespace>.Type` qualification.
Mapping segments must be plain CLR identifiers. Unicode letters are supported;
source Unicode escapes, invisible formatting characters, whitespace and comments
are rejected. Keywords may use an `@` prefix or are escaped automatically.

| [`PackageLocation`](crate::generation::PackageLocation) | Project file entry |
|---|---|
| `Path("../Geometry/Geometry.csproj")` | `<ProjectReference Include="../Geometry/Geometry.csproj" />` |
| `Url("https://www.nuget.org/packages/Example.Geometry/1.4.0")` | `<PackageReference Include="Example.Geometry" Version="1.4.0" />` |

For a `Url`, the NuGet package ID is
[`module_name`](crate::generation::ExternalPackage::module_name) when it is
set, and otherwise read from the URL: a `.nupkg` file name, the segment after
`packages/` or `package/` (as on nuget.org and in the v2 API), or the last
segment. The version is [`version`](crate::generation::ExternalPackage::version)
when set, then the version in the URL, then `1.0.0`.

For example, map Rust namespace `geometry` to the CLR namespace
`Example.Contracts.Geometry` in a separately generated Contracts project:

```rust,no_run
# #[cfg(feature = "csharp")]
# {
use facet_generate::{
    Registry,
    generation::{ExternalPackage, PackageLocation, bincode::BincodePlugin, csharp},
};
# let registry = Registry::new();
# let out_dir = std::env::temp_dir().join("facet_generate_external_csharp");

csharp::Installer::new("Example.App", &out_dir)
    .plugin(BincodePlugin)
    .external_packages(&[
        ExternalPackage {
            for_namespace: "geometry".into(),
            location: PackageLocation::Path("../Contracts/Example.Contracts.csproj".into()),
            module_name: None,
            version: None,
        },
        ExternalPackage {
            for_namespace: "serde".into(),
            location: PackageLocation::Path("../Runtime/Runtime.csproj".into()),
            module_name: None,
            version: None,
        },
    ])
    .external_namespace("geometry", "Example.Contracts.Geometry")
    .generate(&registry)?;
# }
# Ok::<(), Box<dyn std::error::Error>>(())
```

A Rust reference to `geometry::Point` is then written as
`global::Example.Contracts.Geometry.Point`. The app project is named
`Example.App.csproj`, so its name is distinct from `Example.Contracts.csproj`.
The mapping changes type qualification; the project reference and NuGet package
ID remain those of the `ExternalPackage` entry.

Call `external_namespace` once for each mapping. The installer has no other
way to set mappings.

The low-level generator takes its mappings in a
[`CSharpConfig`](crate::generation::csharp::CSharpConfig), separate from the
shared `CodeGeneratorConfig`:

**Rust**
```rust
# #[cfg(feature = "csharp")]
# {
use facet_generate::generation::csharp::CSharpConfig;

let csharp_config = CSharpConfig::default()
    .external_namespace("geometry", "Example.Contracts.Geometry");
# }
```

Give it to `CSharpCodeGenerator::with_csharp_config`. A custom plugin that
reflects its own formats needs a `CSharpConfig` with the same mappings as the
installer or the generator. The plugin then calls
`csharp_config.requalify(config, name)` or
`csharp_config.requalify_format(config, format)`. The formats in emission
contexts are already qualified, and enum metadata uses the same qualified names.

The installer and the generator check each mapping before they write files.
Each segment of the CLR namespace must be a plain CLR identifier. The
generator also rejects a mapping for a namespace that its registry declares,
because references to those types would go to the external namespace.

The installer rejects mappings whose full CLR type names conflict with local
types or namespaces before writing any files. `global::` prevents lexical
shadowing, but cannot choose between two assemblies defining the same full
type name. Choose a different app root or external mapping when those names
would collide.
These checks also read the names of the [items](crate::guide::plugins#items) of each
plugin. If the code of an item has type parameters, they are part of the CLR name: an
item `Box<T>` does not conflict with an external type `Box`. A custom plugin gives
the type names of its runtime files with
[`runtime_declarations`](crate::generation::plugin::EmitterPlugin::runtime_declarations).

When projects use serialization plugins, configure them to take `serde` from
one external runtime project as described in [Runtimes](#runtimes). This keeps
their serializer and `Unit` types in the same assembly and avoids duplicate
runtime type errors such as CS1503. Generate the runtime project with an empty
registry and all plugins the projects need. Namespace mappings apply to reflected
types; they do not relocate the built-in `Facet.Runtime` namespaces.

If you keep the same root namespace in both projects, their generated `.csproj`
names also match. Rename the external manifest before referencing it, or use
distinct roots and an explicit namespace mapping, so a consuming application's
NuGet restore has unique project names
([#240](https://github.com/redbadger/facet-generate/issues/240)).

## Using the generated code

With both plugins, a value round-trips through bincode and through the JSON
that `serde_json` writes:

**C#**
```csharp
using System.Collections.ObjectModel;
using Example.Drawing;
using Example.Drawing.Geometry;

var drawing = new Drawing {
    Name = "sketch",
    Shapes = new ObservableCollection<Shape> {
        new Shape.Circle(new Point { X = 0, Y = 0 }, 1.5),
        new Shape.Label("hello"),
        new Shape.Empty(),
    },
};

// bincode
byte[] bytes = drawing.BincodeSerialize();
Drawing decoded = Drawing.BincodeDeserialize(bytes);

// JSON, through System.Text.Json
string json = drawing.JsonSerialize();
Drawing parsed = Drawing.JsonDeserialize(json);
```

Each property of a class is `required`, unless its field is an `Option`. Set
each required property in the object initializer, as for `Drawing` and `Point`
above. If you do not set one, the code does not compile (CS9035).

`BincodeDeserialize` throws `DeserializationError` when bytes are left over
after the value. Each type also has a `[JsonConverter]`, so
`JsonSerializer.Serialize` and `JsonSerializer.Deserialize<T>` write and read
the same JSON. The variants of an enum are records, with value equality; the
classes are `ObservableObject`s, which compare by reference (see
[Equality](#equality)). [Serialization:
bincode and JSON](crate::guide::serialization) covers what the two formats look
like on the wire.

## Naming

Type names are kept as they are in the registry, after any
`#[facet(rename = "...")]`. A field becomes a public `UpperCamelCase` partial
property marked `[ObservableProperty]`, and the MVVM toolkit writes its
implementation: `hex_code` becomes `HexCode`. The
positional parameters of a variant's record are `UpperCamelCase` (`Centre`,
`Value`), and the members of an enum whose variants are all unit variants keep
the variant names (`DarkRed`). With `JsonPlugin`, `[JsonPropertyName]` and the
converters keep the Rust names on the wire.

C# does not allow a member named like the type that contains it (CS0542), so a
property named like its class or variant record gets a trailing underscore. The
field `keys` of `struct Keys` becomes the property `Keys_`. The
newtype `struct Value(u32)` has the property `Value_`, and the field `presence`
of the variant `Presence` becomes `Presence_`. No other property changes, and
the JSON keys keep the Rust names.

Two fields of one struct or struct variant cannot become the same property,
and generation fails before the installer writes anything. Both `keys` and
`keys_` become `Keys`. In `struct Keys`, both become `Keys_`:

**Error message**
```text
C#: fields `keys` and `keys_` of type `Keys` in the root namespace would both become the property `Keys_`; rename one of them with #[facet(rename = "...")]
```

For the same reason, when an enum has data, a variant named like the enum
gets a trailing underscore. The variant `Event` of
`enum Event { Event(u32), Other }` becomes the record `Event.Event_`. The
Bincode variant index does not change, and the JSON tag is still `"Event"`. A
property of the record is compared with the new name of the record. Thus the
field `holder` of the variant `Holder` in `enum Holder` becomes the property
`Holder` of the record `Holder.Holder_`. An enum whose variants are all unit
variants is a C# `enum`, which can have a member named like the enum, so
`Color` in `enum Color { Color, Red }` keeps its name.

Two variants of one enum with data cannot become the same record, and
generation fails before the installer writes anything. In `enum Event`, both
`Event` and `Event_` become `Event_`:

**Error message**
```text
C#: variants `Event` and `Event_` of type `Event` in the root namespace would both become the record `Event_`; rename one of them with #[facet(rename = "...")]
```

A variant or field renamed to a name that starts with a digit, such as
`#[facet(rename = "2fa")]`, cannot be written as a C# identifier, and
generation fails:

**Error message**
```text
C#: field `2nd` of `Person` would become `2nd`, which is not a valid identifier because it starts with a digit; rename it with #[facet(rename = "...")] to a name that starts with a letter
```

The installer does this check before it writes anything. A hyphen or a space
in a rename is dropped by the casing: `on-hold` becomes the record `OnHold`,
and `first-name` the property `FirstName`.

A local or parameter named like a C# keyword is escaped as a verbatim
identifier: the deserializer's local for a field `class` is `var @class`.
Contextual keywords are valid there and left alone.

A type named like a builtin the generated code writes through a `using`
directive (`HashSet`, `Dictionary`, `ObservableCollection`, `Guid`, `Int128`,
`UInt128`, `Unit`) shadows it in its namespace, so the generated code writes the
builtin through its `global::` name, such as
`global::System.Collections.Generic.HashSet`. Lower-case keyword types (`int`,
`string`) cannot be shadowed.

[Plugins](crate::guide::plugins) that write C# should escape names the same way, through
[`csharp::code::escape_identifier`](crate::generation::csharp::code::escape_identifier).

## Language-specific behaviour

- **Classes.** A struct becomes a `public partial class` deriving from
  `ObservableObject`, with an `[ObservableProperty]` partial property per Rust
  field, so it raises `PropertyChanged` for MVVM data binding. A property is
  `public required partial T Name { get; set; }`, or
  `public partial T? Name { get; set; }` for an `Option` field. Thus the
  compiler knows that a property that is not optional is not `null`. A
  `Vec<T>` becomes an `ObservableCollection<T>`. The classes are `partial`
  for the toolkit's source generator.
- **Enums.** An enum whose variants are all unit variants becomes a
  `public enum`. Any other enum becomes a `public abstract record` with a
  `public sealed partial record` nested inside it for each variant. A unit
  struct becomes a sealed record too.
- **Bincode.** `BincodePlugin` implements `IBincodeSerializable` and
  `IBincodeDeserializable<T>`, with `Serialize` / `Deserialize` and the
  `BincodeSerialize` / `BincodeDeserialize` wrappers. The functions for
  collections, maps and options live once, in `BincodeContainers.cs`, rather than in
  each module.
- **JSON.** `JsonPlugin` writes a `JsonConverter` for each type, attaches it
  with `[JsonConverter]`, and adds `JsonSerialize` / `JsonDeserialize`.
- **Tuples.** A tuple becomes a `ValueTuple`, `(A, B)`, and a one-element
  tuple is declared as its element. With `JsonPlugin` a one-element tuple is
  still written as a one-element array, `[x]`, as `serde_json` writes it. The
  JSON converters of the runtime (`JsonConverters.Tuple`) stop at twelve elements.
  With `JsonPlugin`, a type that holds a longer tuple is rejected before
  anything is written. Only a hand-built registry can hold such a tuple.
- **Nested options.** C# cannot declare an `Option<Option<T>>`: `T??` is not a
  type, and `Nullable<T>` cannot nest. Generation fails before anything is
  written:

  **Error message**
  ```text
  C#: type `Nested` in the root namespace holds an `Option<Option<T>>`, which C# cannot declare (`T??`); wrap the inner option in a struct or an enum
  ```

- **Bytes.** A field marked `#[facet(fg::bytes)]` becomes `byte[]`.

## Equality

Rust compares a `Vec<u8>`, a `Vec<T>`, a set, a map, an array and a tuple by
content. C# compares a `byte[]`, an `ObservableCollection<T>`, a `HashSet<T>`,
a `Dictionary<K, V>` and a `T[]` by reference. A `ValueTuple` compares its
elements with their default comparers, so it compares a `byte[]` element by
reference too.

- **Variant records.** The record of a variant that has such a field gets its
  own `Equals` and `GetHashCode`. They compare that field by content, with a
  comparer from `Facet.Runtime.Serde.StructuralEquality`, and each other field
  as C# does. So two variants with equal bytes, lists, sets, maps, arrays and
  tuples are equal and have equal hashes. The record of any other variant uses
  the equality that C# generates.
- **Sets and maps that the runtime reads.** The Bincode and JSON
  deserializers give a `HashSet` or a `Dictionary` whose elements or keys are
  bytes, collections or tuples that hold them a comparer from
  `StructuralEquality`. So `Contains`, `ContainsKey` and `TryGetValue` find an
  element or a key by content.
- **Classes.** A generated class compares by reference, as an
  `ObservableObject` does. So a variant field whose type is a class compares by
  identity, also in a list or a tuple
  ([#350](https://github.com/redbadger/facet-generate/issues/350)).
- **Sets and maps that you make.** A `HashSet<byte[]>` or a
  `Dictionary<byte[], V>` that you make uses the default comparer, which finds
  a `byte[]` by reference. Give it a comparer from `StructuralEquality`, as in
  `new HashSet<byte[]>(StructuralEquality.Bytes)`.

**C#**
```csharp
using Facet.Runtime.Serde;

var blobs = new HashSet<byte[]>(StructuralEquality.Bytes) { new byte[] { 1, 2 } };
bool found = blobs.Contains(new byte[] { 1, 2 }); // true

// Compare two sets that use the default comparer, by content.
var sets = StructuralEquality.Set(StructuralEquality.Bytes);
bool equal = sets.Equals(
    new HashSet<byte[]> { new byte[] { 1 } },
    new HashSet<byte[]> { new byte[] { 1 } }); // true
```

The [supported types](crate::guide::supported_types) page lists what every
Rust type becomes.

## Toolchain requirements

- The .NET 10 SDK, for `net10.0`.
- `CommunityToolkit.Mvvm` 8.4.2, restored from NuGet on the first build. A
  project of your own needs 8.4.1 or later (see
  [What gets written](#what-gets-written)).
- The examples on this page were built with the .NET SDK 10.0.401.
- This crate's tests build installer output with `dotnet build`
  (`tests/csharp_generation.rs`), and run generated code against Rust's bytes
  and JSON with `dotnet run`, after adding `<OutputType>Exe</OutputType>` to
  the project (`tests/csharp_runtime.rs`).
