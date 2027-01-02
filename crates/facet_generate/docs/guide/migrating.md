# Migrating from 0.22 to 0.23

This page describes the changes to make in your code when you upgrade `facet_generate` from
0.22.7 to 0.23.0, and `facet-generate-attrs` from 0.18 to 0.19. The
[changelog](https://github.com/redbadger/facet-generate/blob/main/CHANGELOG.md) gives the full
list of changes. The release has three aims:

1. **The generated code reads and writes the same data as Rust with serde.** 0.22 accepted some
   input that it could not generate correctly, for example an opaque field that serde writes, or
   a type in two namespaces. 0.23 rejects such input with an error that names the type and the
   field, and gives the fix.
2. **A later release can add to the public API without a breaking change.** So the error types
   and the plugin types are `#[non_exhaustive]`, and `CodeGeneratorConfig` has private fields
   with builder methods.
3. **The items that did nothing are gone.** For example, four attributes that no code read, and
   the config items that 0.22.7 deprecated.

## Summary

**Everyone.** Upgrade the two crates together. If you turned on the feature `include_dir` or
`indoc`, turn on a language feature instead. See
[Upgrade the dependencies](#upgrade-the-dependencies).

**If you annotate your types.** Reflection is stricter. Give each type one namespace: a type that
two holders put in two namespaces is now an error. Do not put `fg::namespace` on a variant or on
the field of a transparent wrapper. Mark each opaque field `#[facet(skip, opaque)]` and
`#[serde(skip)]`. Remove `fg::bytes` from a field that can't be bytes, and skip each `Weak` field
or change its type. Remove the attributes `fg::branded`, `fg::public`, `fg::readonly` and
`fg::serialized_as`. For Swift, rename one of two variants that become the same case name. See
[Reflection errors that you can now see](#reflection-errors-that-you-can-now-see).

**If you call the API.** `reflect!` returns `facet_generate::Result`, not `anyhow::Result`.
Change `generation::Error` to `GenerationError`, and add a wildcard arm to each `match` on an
error. Make a `CodeGeneratorConfig` with `new` and its builder methods, and read it with its
methods. Call each generator and installer directly, not through the `CodeGenerator` or
`SourceInstaller` trait. See [Calling the API](#calling-the-api).

**If you use the generated code.** In C#, set each required property in an object initializer,
and change the names of the runtime types, for example `FacetHelpers` to `BincodeHelpers`. Swift
and Kotlin JSON write a one-element tuple as an array, so JSON that the old code stored does not
read. An enum with an empty struct or tuple variant is no longer a plain enum in Kotlin and C#.
Java callers of Kotlin methods that take `Bytes` see a new signature. See
[Changes to the generated code](#changes-to-the-generated-code).

**If you write a plugin or read the registry.** `enum_variant_annotations` takes an
`EmitContext`, not a name. Make a `RuntimeFile` or a `CompanionFile` with `new`. (0.24
removes `CompanionFile`.) Use the
functions of the `indent` module in place of `block` and `Newlines`. Remove the `?` after `visit`
and `visit_mut`, and the arms for `Format::Variable`. Use the position of a variant, not its key,
as its index. See [Plugin and tool authors](#plugin-and-tool-authors).

The [list at the end](#behaviour-changes-no-code-change-needed) gives the breaking changes that
need no code change.

## Upgrade the dependencies

Change the two versions together. `facet_generate` 0.23 re-exports the attributes of
`facet-generate-attrs` 0.19. If your crate names `facet-generate-attrs` directly, it must use
0.19.

**TOML** (`Cargo.toml`, before)
```toml
[dependencies]
facet_generate = { version = "0.22", default-features = false, features = ["indoc"] }
facet-generate-attrs = "0.18"
```

**TOML** (`Cargo.toml`, after)
```toml
[dependencies]
facet_generate = { version = "0.23", default-features = false, features = ["kotlin"] }
facet-generate-attrs = "0.19"
```

The features `include_dir` and `indoc` are gone ([#313](https://github.com/redbadger/facet-generate/issues/313)).
They were the names of optional dependencies, and they did nothing useful alone. The features are
now `generate`, `kotlin`, `swift`, `typescript` and `csharp`. If you turned on `include_dir` or
`indoc`, turn on the language feature that you use. `generate` is the default and turns on all
four languages.

## Reflection errors that you can now see

Reflection now rejects some input that 0.22 accepted. For that input, the generated code and Rust
did not agree. Each section below gives the error, the reason and the fix.

### One namespace for each type

Reflection now records one namespace (the home) for each type
([#306](https://github.com/redbadger/facet-generate/issues/306)). A type without its own
`fg::namespace` takes the namespace of the type or field that holds it. If two holders put the
type in two namespaces, `add_type` or `build` fails with
[`Error::TwoNamespaces`](crate::Error::TwoNamespaces). This error replaces
`Error::AmbiguousNamespaceInheritance`.

**Output**
```text
`example::Body` generates as "Body" in two namespaces, "ROOT" and "api". A type can be in only one namespace. ...
```

`add_type` also adds a type as ROOT reaches it. So `reflect!(Parent, Child)` is an error if
`Parent` is in a named namespace and holds an unannotated `Child`. `reflect!` adds `Child` once
in ROOT and once in the namespace of `Parent`.

**Rust** (before)
```rust,ignore
#[derive(Facet)]
#[facet(fg::namespace = "api")]
pub struct Request {
    pub body: Body,
}

#[derive(Facet)]
pub struct Body {
    pub text: String,
}

let registry = reflect!(Request, Body)?; // 0.23: Error::TwoNamespaces
```

To fix the error, do one of these steps:

- Remove `Body` from the list. `Request` reaches it, so `Body` goes in `api`.
- Add `Body` with [`RegistryBuilder::add_type_in`](crate::reflection::RegistryBuilder::add_type_in)
  in the namespace of `Request`.
- Give `Body` its own `#[facet(fg::namespace = "...")]`, or put it in ROOT with
  `#[facet(fg::namespace)]`.
- Put the same `#[facet(fg::namespace = "...")]` on each field that holds `Body`.

**Rust** (after)
```rust
use facet::Facet;
use facet_generate::{self as fg, reflect, reflection::RegistryBuilder};

#[derive(Facet)]
#[facet(fg::namespace = "api")]
pub struct Request {
    pub body: Body,
}

#[derive(Facet)]
pub struct Body {
    pub text: String,
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
# assert!(matches!(reflect!(Request, Body), Err(fg::Error::TwoNamespaces { .. })));
# assert!(matches!(reflect!(Body, Request), Err(fg::Error::TwoNamespaces { .. })));
// Request reaches Body, so Body is in "api".
let registry = reflect!(Request)?;

// Or add Body in the namespace of Request.
let registry = RegistryBuilder::new()
    .add_type::<Request>()?
    .add_type_in::<Body>("api")? // a no-op here: Request already reaches Body in "api"
    .build()?;
# Ok(())
# }
```

#### A namespace on a field applies in every position

Reflection ignored the `fg::namespace` of a field in some positions
([#313](https://github.com/redbadger/facet-generate/issues/313)). These positions were a field of a
tuple struct, the field of a newtype struct, and a field of a tuple variant. They were also a field
whose type is an `Option`, a tuple or a transparent wrapper. Now the attribute applies in each
position. You do not change code, but the output changes: the types that such a field refers to
move to the namespace of the field. Examine the generated modules after you upgrade. A value
that is not an identifier is now an error in these positions too.

#### A namespace on a variant or on the field of a transparent wrapper

These two places now give an error. 0.22 ignored the attribute in both places
([#313](https://github.com/redbadger/facet-generate/issues/313)).

- `fg::namespace` on a variant gives [`Error::NamespaceOnVariant`](crate::Error::NamespaceOnVariant).
  Put the attribute on a field of the variant, or on the type that the field refers to.
- `fg::namespace` on the field of a `#[facet(transparent)]` wrapper gives
  [`Error::NamespaceOnTransparentField`](crate::Error::NamespaceOnTransparentField). Put the
  attribute on the wrapper, or on a field that holds the wrapper.

**Rust** (before)
```rust,ignore
#[derive(Facet)]
#[repr(C)]
pub enum Event {
    #[facet(fg::namespace = "api")]
    Call(Request),
}

#[derive(Facet)]
#[facet(transparent)]
pub struct Wrapper(#[facet(fg::namespace = "api")] Body);
```

**Rust** (after)
```rust
use facet::Facet;
use facet_generate::{self as fg, reflect};

#[derive(Facet)]
pub struct Request {
    pub id: u32,
}

#[derive(Facet)]
pub struct Body {
    pub text: String,
}

#[derive(Facet)]
#[repr(C)]
pub enum Event {
    Call(#[facet(fg::namespace = "api")] Request),
}

#[derive(Facet)]
#[facet(transparent, fg::namespace = "api")]
pub struct Wrapper(Body);

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let registry = reflect!(Event, Wrapper)?;
# Ok(())
# }
```

### Opaque fields

A field with `#[facet(opaque)]` must now also have `#[facet(skip)]` and `#[serde(skip)]`
([#317](https://github.com/redbadger/facet-generate/issues/317)). Reflection left out an opaque
field, but serde writes the field. So the generated code and Rust did not agree on the wire. Now
`add_type` fails with [`Error::OpaqueFieldNotSkipped`](crate::Error::OpaqueFieldNotSkipped). The
rule also applies to a field whose type, or a type in it, has `#[facet(opaque)]`. The field of
a newtype struct is different, because `skip` has no effect there. For that field, reflection
gives a `ReflectionError`. Give the field a type that is not opaque.

Later 0.23 releases also accept `#[facet(opaque, proxy = T)]`, which generates the field as `T`.
Use a proxy for a field that serde must write, and for the field of a newtype struct.

**Rust** (before)
```rust,ignore
#[derive(Facet, Serialize)]
pub struct Session {
    pub id: u32,
    #[facet(opaque)]
    pub handle: Handle,
}
```

**Rust** (after)
```rust
use facet::Facet;
use facet_generate::reflect;
use serde::Serialize;

pub struct Handle;

#[derive(Facet, Serialize)]
pub struct Session {
    pub id: u32,
    #[facet(skip, opaque)]
    #[serde(skip)]
    pub handle: Handle,
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let registry = reflect!(Session)?;
# Ok(())
# }
```

### The bytes attribute on a field that is not bytes

`#[facet(fg::bytes)]` on a field whose type can't be bytes is now
[`Error::InvalidBytesField`](crate::Error::InvalidBytesField)
([#305](https://github.com/redbadger/facet-generate/issues/305)). 0.22 printed a line to stderr
and ignored the attribute. The attribute applies to `Vec<u8>`, `&[u8]`, `[u8; N]`, `Bytes` and an
`Option` of one of them. Remove the attribute, or change the type of the field.

**Rust** (before)
```rust,ignore
#[derive(Facet)]
pub struct Frame {
    #[facet(fg::bytes)]
    pub samples: Vec<u16>,
}
```

**Rust** (after)
```rust
use facet::Facet;
use facet_generate::reflect;

#[derive(Facet)]
pub struct Frame {
    pub samples: Vec<u16>,
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let registry = reflect!(Frame)?;
# Ok(())
# }
```

### Weak fields

A field of type `std::rc::Weak<T>` or `std::sync::Weak<T>` is now
[`Error::UnsupportedFieldType`](crate::Error::UnsupportedFieldType)
([#414](https://github.com/redbadger/facet-generate/issues/414)). 0.22 generated such a field as
`T`, but serde writes it as an `Option<T>`. Mark the field `#[facet(skip)]`, or change its type.

**Rust** (before)
```rust,ignore
#[derive(Facet)]
pub struct Node {
    pub name: String,
    pub parent: std::rc::Weak<Node>,
}
```

**Rust** (after)
```rust
use facet::Facet;
use facet_generate::reflect;

#[derive(Facet)]
pub struct Node {
    pub name: String,
    #[facet(skip)]
    pub parent: std::rc::Weak<Node>,
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let registry = reflect!(Node)?;
# Ok(())
# }
```

If serde writes the field, mark it `#[serde(skip)]` too.

### Swift case names

Swift generation now fails for two variants that become one case name
([#328](https://github.com/redbadger/facet-generate/issues/328)). 0.22 accepted such a pair if
each variant had associated values with different labels. The code of the Bincode and JSON plugins
for such an enum did not build, or it wrote the wrong variant. Kotlin, C# and TypeScript already
rejected such an enum.

**Rust** (before)
```rust,ignore
#[derive(Facet)]
#[repr(C)]
pub enum Status {
    OnHold { a: u8 },
    #[facet(rename = "on_hold")]
    Other { b: u8 },
}
```

**Output**
```text
Swift: variants `OnHold` and `on_hold` of `Status` would both become `onHold`; rename one of them with #[facet(rename = "...")]
```

Give one of the two variants a different name with `#[facet(rename = "...")]`.

**Rust** (after)
```rust
use facet::Facet;
use facet_generate::reflect;

#[derive(Facet)]
#[repr(C)]
pub enum Status {
    OnHold { a: u8 },
    #[facet(rename = "on_hold_other")]
    Other { b: u8 },
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let registry = reflect!(Status)?;
# Ok(())
# }
```

### Removed attributes

The attributes `fg::branded`, `fg::public`, `fg::readonly` and `fg::serialized_as` are gone
([#244](https://github.com/redbadger/facet-generate/issues/244)). No code read them, so they
changed nothing in the generated code. Remove them from your types. The generated code does not
change.

**Rust** (before)
```rust,ignore
#[derive(Facet)]
#[facet(fg::readonly)]
pub struct Point {
    pub x: f64,
}
```

**Rust** (after)
```rust
use facet::Facet;

#[derive(Facet)]
pub struct Point {
    pub x: f64,
}
```

[`Attr`](crate::Attr) is now `#[non_exhaustive]`. If your code does a `match` on `Attr`, add a
wildcard arm (`_`).

## Calling the API

### The result of reflect

[`reflect!`](crate::reflect) now returns [`facet_generate::Result<Registry>`](crate::Result), not
an `anyhow::Result` ([#313](https://github.com/redbadger/facet-generate/issues/313)). The error is
the [`facet_generate::Error`](crate::Error) from `add_type` or `build`, with no prefix. So you can
`match` on it. The crate no longer depends on `anyhow`, and the hidden re-export
`facet_generate::__anyhow` is gone.

In a function that returns `anyhow::Result`, `?` on the result of `reflect!` still works. If you
call `anyhow` methods on the error, such as `root_cause` or `context`, use the typed error.

**Rust** (before)
```rust,ignore
let registry = match reflect!(Request) {
    Ok(registry) => registry,
    Err(e) => panic!("{}", e.root_cause()),
};
```

**Rust** (after)
```rust
use facet::Facet;
use facet_generate::{Error, Registry, reflect};

#[derive(Facet)]
pub struct Request {
    pub id: u32,
}

fn registry() -> facet_generate::Result<Registry> {
    reflect!(Request)
}

# fn main() {
match registry() {
    Ok(registry) => println!("{} types", registry.len()),
    Err(Error::TwoNamespaces { type_name, .. }) => eprintln!("move {type_name}"),
    Err(e) => eprintln!("{e}"),
}
# }
```

### Errors

[`Error`](crate::Error) and [`GenerationError`](crate::generation::GenerationError) are
`#[non_exhaustive]` ([#313](https://github.com/redbadger/facet-generate/issues/313)). A `match` on
one of them must have a wildcard arm (`_`). Then a new variant in a later release does not break
your code.

`generation::Error` is now [`generation::GenerationError`](crate::generation::GenerationError).
The old name was the same as `error::Error`. Change the name in your code. The `Utf8` variant is
gone, because nothing made it.

**Rust** (before)
```rust,ignore
impl From<facet_generate::generation::Error> for TypeGenError {
    fn from(e: facet_generate::generation::Error) -> Self {
        Self::Generation(e.to_string())
    }
}
```

**Rust** (after)
```rust
# enum TypeGenError { Generation(String) }
impl From<facet_generate::generation::GenerationError> for TypeGenError {
    fn from(e: facet_generate::generation::GenerationError) -> Self {
        Self::Generation(e.to_string())
    }
}
```

An installer gave an input that can't be generated as `GenerationError::Io`, with an `io::Error`
of kind `InvalidInput`. Examples are two types with the same generated name, and an installer
setting that is not valid. Now `generate` gives
[`GenerationError::Invalid`](crate::generation::GenerationError::Invalid), which holds the
message. A failed file operation is still `GenerationError::Io`. An `io::Error` that a plugin
hook returns is also still `GenerationError::Io`, whatever its kind.

**Rust** (before)
```rust,ignore
match result {
    Err(generation::Error::Io(e)) if e.kind() == io::ErrorKind::InvalidInput => bad_input(e),
    Err(e) => other(e),
    Ok(()) => {}
}
```

**Rust** (after)
```rust
use facet_generate::generation::GenerationError;

fn report(result: Result<(), GenerationError>) {
    match result {
        Err(GenerationError::Invalid(message)) => eprintln!("bad input: {message}"),
        Err(e) => eprintln!("{e}"),
        Ok(()) => {}
    }
}
```

Some variants of [`Error`](crate::Error) now have fields, so the message names the type and the
place of the fault. A `match` or a comparison with the old form does not compile. Use the fields,
or `{ .. }`.

| 0.22 | 0.23 | Issue |
| --- | --- | --- |
| `InvalidNamespaceIdentifier` | `InvalidNamespaceIdentifier { type_name, value }` | [#313](https://github.com/redbadger/facet-generate/issues/313) |
| `InvalidNamespaceFormat` | `InvalidNamespaceFormat { type_name, value }` | [#313](https://github.com/redbadger/facet-generate/issues/313) |
| `UnsupportedGenericType(String)` | `UnsupportedGenericType { container, field, generic_type }` | [#393](https://github.com/redbadger/facet-generate/issues/393) |
| `LayoutUnsized(String)` | `LayoutUnsized { container, field, field_type, shape }` | [#393](https://github.com/redbadger/facet-generate/issues/393) |
| `AmbiguousNamespaceInheritance { .. }` | `TwoNamespaces { type_name, rust_path, first, second }` | [#306](https://github.com/redbadger/facet-generate/issues/306) |
| `UnknownFormat` | Gone | [#313](https://github.com/redbadger/facet-generate/issues/313) |

**Rust** (before)
```rust,ignore
assert_eq!(err, Error::InvalidNamespaceIdentifier);
```

**Rust** (after)
```rust
# use facet::Facet;
# use facet_generate::{self as fg, reflect};
use facet_generate::Error;

# #[derive(Facet)]
# #[facet(fg::namespace = "not-valid")]
# pub struct Request { pub id: u32 }
# let err = reflect!(Request).unwrap_err();
assert!(matches!(err, Error::InvalidNamespaceIdentifier { .. }));
```

### The code generator config

All fields of [`CodeGeneratorConfig`](crate::generation::CodeGeneratorConfig) are private
([#313](https://github.com/redbadger/facet-generate/issues/313),
[#368](https://github.com/redbadger/facet-generate/issues/368)). So you can't make a config with a
struct literal. Make it with `CodeGeneratorConfig::new` and the builder methods. Read a field
with the method of the same name.

| 0.22 | 0.23 |
| --- | --- |
| `config.module_name`, `config.indent`, `config.features`, `config.used_format_types`, `config.referenced_namespaces`, `config.declared_type_names`, `config.registry_type_names` | The method of the same name, for example `config.module_name()`. 0.22.7 has these methods too. |
| `config.parent`, `config.namespace`, `config.external_definitions`, `config.external_packages`, `config.enum_type_names`, `config.unit_variant_enums` | The new method of the same name, for example `config.external_packages()` |
| `config.namespace = ns` | `.with_namespace(ns)` |
| `config.external_packages.insert(name, package)` | `.with_external_package(name, package)` |
| `config.external_packages = packages` | `.with_external_package(name, package)` for each entry |
| `config.external_definitions = definitions` | `.with_external_definitions(definitions)` |
| `config.parent = Some(package)` | `.with_root_package(package)` |
| `config.enum_type_names.contains(name)` | `config.is_enum(name)` |
| `config.unit_variant_enums.contains(name)` | `config.is_unit_enum(name)` |

`with_root_package` records the root package and does not change the module name. The Swift and
TypeScript installers do this. `with_parent` also changes the module name to `package.module`, as
the Kotlin and C# installers do.

**Rust** (before)
```rust,ignore
let mut config = CodeGeneratorConfig::new("Feature".to_string()).with_parent("Shared");
config.namespace = Namespace::Named("Feature".to_string());
config.external_packages.insert("bincode".to_string(), package);
```

**Rust** (after)
```rust
use facet_generate::{
    generation::{CodeGeneratorConfig, ExternalPackage, PackageLocation},
    reflection::format::Namespace,
};

let package = ExternalPackage {
    for_namespace: "bincode".to_string(),
    location: PackageLocation::Path("../bincode".to_string()),
    module_name: None,
    version: None,
};
let config = CodeGeneratorConfig::new("Feature".to_string())
    .with_parent("Shared")
    .with_namespace(Namespace::Named("Feature".to_string()))
    .with_external_package("bincode", package);

assert!(config.external_packages().contains_key("bincode"));
```

### Removed config items

These items are gone ([#313](https://github.com/redbadger/facet-generate/issues/313)). 0.22.7
deprecated most of them.

- `CodeGeneratorConfig::comments`, `with_comments` and `DocComments`. Remove them. The generators
  take each doc comment from the `Doc` of its format.
- `CodeGeneratorConfig::package_manifest` and `with_package_manifest`. To turn off the package
  manifest, use the `package_manifest` builder method of the `Installer` of each language, for
  example [`kotlin::Installer::package_manifest`](crate::generation::kotlin::Installer::package_manifest).
- `CodeGeneratorConfig::with_indent` and the `indent` field. The generated code always uses four
  spaces. [`CodeGeneratorConfig::indent`](crate::generation::CodeGeneratorConfig::indent) still
  gives the indentation, which is always `IndentConfig::Space(4)`. The 0.22.7 notes said that
  `with_indent` stays. This is not true.

### The CodeGenerator and SourceInstaller traits

The `CodeGenerator` trait is private, and the `SourceInstaller` trait is gone
([#313](https://github.com/redbadger/facet-generate/issues/313)). Each generator
(`KotlinCodeGenerator`, `SwiftCodeGenerator`, `TypeScriptCodeGenerator` and
`CSharpCodeGenerator`) has its own `new` and `output` methods. Each `Installer` has its own
`install_module` and `install_manifest` methods, with the same signatures. Remove
`use facet_generate::generation::CodeGenerator` and `use facet_generate::generation::SourceInstaller`.
A call such as `installer.install_module(&config, &registry)` does not change.

**Rust** (before)
```rust,ignore
use facet_generate::generation::{CodeGenerator, kotlin::KotlinCodeGenerator};

let mut generator = <KotlinCodeGenerator as CodeGenerator>::new(&config);
generator.write_output(&mut out, &registry)?;
```

**Rust** (after)
```rust
# use facet::Facet;
# #[derive(Facet)]
# pub struct Request { pub id: u32 }
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# #[cfg(feature = "kotlin")]
# {
use facet_generate::{generation::{CodeGeneratorConfig, kotlin::KotlinCodeGenerator}, reflect};

let registry = reflect!(Request)?;
let mut config = CodeGeneratorConfig::new("com.example".to_string());
config.update_from(&registry);
let mut out = Vec::new();
KotlinCodeGenerator::new(&config).output(&mut out, &registry)?;
# }
# Ok(())
# }
```

### The registry of a RegistryBuilder

The `registry` field of [`RegistryBuilder`](crate::reflection::RegistryBuilder) is private
([#313](https://github.com/redbadger/facet-generate/issues/313)). A change to the registry between
`add_type` and `build` could make a registry that reflection can't make. Add types with `add_type`
or `add_type_in`, and get the registry from `build`.

## Changes to the generated code

These changes affect the code that uses the generated types. Most of them make the generated
code agree with serde. Some JSON changes are not compatible with data that the old code wrote.

### Changes for all languages

- **`PhantomData<T>` is the unit type**
  ([#336](https://github.com/redbadger/facet-generate/issues/336)). serde writes a `PhantomData`
  as it writes `()`. The generated code has no `PhantomData` type now. A field of that type has
  the unit type of the language. In Swift, `()` is not `Equatable` or `Hashable`. So a struct with
  a `PhantomData` field no longer gets these conformances.
- **A struct or a variant with no fields keeps its kind**
  ([#316](https://github.com/redbadger/facet-generate/issues/316)). This applies to
  `struct S {}`, a struct with all fields skipped, `V {}` and `T()`. 0.22 made them unit forms.
  serde writes them as `{}` or `[]`, so the JSON plugins now do too. An enum with such a variant
  no longer has unit variants only. So Kotlin declares a `sealed interface` in place of an
  `enum class`, and C# an `abstract record` in place of an `enum`. The TypeScript and Swift code
  changes too. Change the code that uses such an enum. JSON that the old code wrote for such a
  type does not read with `serde_json`.
- **A transparent wrapper with a `fg::bytes` field is bytes in each position**
  ([#341](https://github.com/redbadger/facet-generate/issues/341)). In an `Option`, a `Vec`, a
  map, a tuple or a `Box`, 0.22 made the wrapper an array of numbers. Now it is the bytes type
  of the language: `Bytes` in Kotlin, `Uint8Array` in TypeScript and `byte[]` in C#. Swift does
  not change. The wire does not change. Change the code that reads or makes such a value.

### Swift and Kotlin JSON tuples of one element

The Swift and Kotlin JSON plugins now write a one-element tuple such as `(u8,)` as an array of
one ([#357](https://github.com/redbadger/facet-generate/issues/357)). `serde_json`, TypeScript and
C# do this too. The declared type does not change.

**Output** (JSON of `(5,)`, before)
```json
5
```

**Output** (JSON of `(5,)`, after)
```json
[5]
```

JSON that the old Swift or Kotlin code wrote for such a value does not read with the new code.
The reverse is also true. If you stored such JSON, convert it or write it again. Swift now also
rejects a map with a one-element tuple key, and an internally tagged variant with a one-element
tuple payload, as Rust does.

### Kotlin Bytes

The Kotlin runtime type `Bytes` is now a regular class, not a `@JvmInline value class`
([#347](https://github.com/redbadger/facet-generate/issues/347)). Two `Bytes` with equal content
are now equal, as in Rust. Kotlin code does not change. Java callers now see `Bytes` in each
method that takes or returns `Bytes`, not a `ByteArray` in a method with a mangled name. Change
such Java calls.

### C# classes, runtime and equality

#### Required properties

Each field of a class is now `[ObservableProperty] public required partial T Name { get; set; }`
([#386](https://github.com/redbadger/facet-generate/issues/386)). An `Option` field is
`public partial T? Name { get; set; }`, which is not `required`.

**C#** (before)
```csharp
public partial class NewType : ObservableObject {
    [ObservableProperty]
    private string _value;
}
```

**C#** (after)
```csharp
public partial class NewType : ObservableObject {
    [ObservableProperty]
    public required partial string Value { get; set; }
}
```

Set each property that is not optional in an object initializer. If you do not, the build fails
with CS9035.

**C#** (before)
```csharp
var point = new Point();
point.X = 0;
point.Y = 0;
```

**C#** (after)
```csharp
var point = new Point { X = 0, Y = 0 };
```

The generated `.csproj` references `CommunityToolkit.Mvvm` 8.4.2. If you build the generated code
with your own project, it needs `CommunityToolkit.Mvvm` 8.4.1 or later and C# 14 or later. C# 14
is the default for `net10.0`. `[JsonPropertyName]` is now on the property. This change also
removes the `MVVMTK0045` warning on WinRT targets. If you write a plugin that adds C# field
annotations, read [C# field annotations](#c-field-annotations).

#### Runtime names

The C# runtime types now have the name of their format
([#351](https://github.com/redbadger/facet-generate/issues/351)). Change each old name in your
code. The runtime files have the new names too.

| 0.22 | 0.23 |
| --- | --- |
| `FacetHelpers` | `BincodeHelpers` |
| `IFacetSerializable` | `IBincodeSerializable` |
| `IFacetDeserializable<T>` | `IBincodeDeserializable<T>` |
| `FacetJson` | `JsonHelpers` |

A type or a variant named `BincodeHelpers` now collides with the runtime, and the generator
rejects it. Rename it with `#[facet(rename = "...")]`.

#### Equality

Variant records, and the sets and maps that the runtime reads, now compare bytes and collections
by content, as Rust does ([#350](https://github.com/redbadger/facet-generate/issues/350),
[#347](https://github.com/redbadger/facet-generate/issues/347)). The comparers are in the new
runtime class `Facet.Runtime.Serde.StructuralEquality`. Two changes need action:

- If you make a `HashSet<byte[]>`, give it `StructuralEquality.Bytes` as its comparer.
- If you configure a package as the external `serde` runtime, generate that package again with
  0.23, so that it has `StructuralEquality.cs`.

**C#**
```csharp
var keys = new HashSet<byte[]>(StructuralEquality.Bytes);
```

## Plugin and tool authors

This part is for code that implements
[`EmitterPlugin`](crate::generation::plugin::EmitterPlugin), or that reads the registry.

### The variant annotations hook

[`EmitterPlugin::enum_variant_annotations`](crate::generation::plugin::EmitterPlugin::enum_variant_annotations)
now takes the `EmitContext` of the variant, not its name
([#313](https://github.com/redbadger/facet-generate/issues/313)). `ctx.variant` is always `Some`,
and its `name` is the name that the hook got in 0.22. `ctx.container` is the enum. In 0.23 the hook
returns a `Vec<String>`. In 0.24 it returns a `Vec<Code>`, as in the second example.

**Rust** (before)
```rust,ignore
fn enum_variant_annotations(&self, name: &str) -> Vec<String> {
    vec![format!("@SerialName({})", literal(name))]
}
```

**Rust** (after)
```rust
# #[cfg(feature = "kotlin")]
# mod example {
use facet_generate::generation::{
    code::{Code, code},
    kotlin::{self, Kotlin},
    plugin::{EmitContext, EmitterPlugin},
};

#[derive(Debug)]
struct SerialNames;

impl EmitterPlugin<Kotlin> for SerialNames {
    fn enum_variant_annotations(&self, ctx: &EmitContext) -> Vec<Code> {
        let Some(variant) = &ctx.variant else {
            return vec![];
        };
        let name = kotlin::code::string_literal(variant.name);
        vec![code! { @SerialName($name) }]
    }
}
# }
```

### Plugin types with private construction

[`RuntimeFile`](crate::generation::plugin::RuntimeFile),
`CompanionFile`,
[`EmitContext`](crate::generation::plugin::EmitContext) and
[`VariantInfo`](crate::generation::plugin::VariantInfo) are `#[non_exhaustive]`
([#313](https://github.com/redbadger/facet-generate/issues/313)). You can read each field, but you
can't make one with a struct literal. Use the constructors:

- [`RuntimeFile::new(relative_path, contents)`](crate::generation::plugin::RuntimeFile::new)
- `CompanionFile::new(file_name, imports, contents)`
- [`EmitContext::top_level`](crate::generation::plugin::EmitContext::top_level) and
  [`EmitContext::for_variant`](crate::generation::plugin::EmitContext::for_variant)

Only the generators make a `VariantInfo`. In 0.24, an
[`Item`](crate::generation::plugin::Item) replaces a `CompanionFile`. The
[changelog](https://github.com/redbadger/facet-generate/blob/main/CHANGELOG.md) for 0.24 has an
example.

**Rust** (before)
```rust,ignore
vec![CompanionFile {
    file_name: format!("{FFI_BRIDGE_FILE}.swift"),
    imports: vec!["Foundation".to_string()],
    contents,
}]
```

**Rust** (after)
```rust,ignore
use facet_generate::generation::plugin::{CompanionFile, RuntimeFile};

let contents = String::from("// bridge");
let companion = vec![CompanionFile::new(
    "FfiBridge.swift",
    vec!["Foundation".to_string()],
    contents,
)];
let runtime = RuntimeFile::new("Sources/Serde/Extra.swift", "// extra");
```

### Indirect members in Swift

A Swift plugin can now ask which members of a struct the emitter writes with `@Indirect`
([#309](https://github.com/redbadger/facet-generate/issues/309)). Call
[`ctx.is_indirect(member)`](crate::generation::plugin::EmitContext::is_indirect), with the member
name as `ctx.fields()` gives it. `Indirect` is not `Codable`. So a plugin that adds `Codable` must
write the coding of such a struct itself. If your plugin has its own rule to find these members,
use `ctx.is_indirect` in its place. In Kotlin, TypeScript and C#, the result is always `false`.

### C# field annotations

The C# emitter now writes the
[`field_annotations`](crate::generation::plugin::EmitterPlugin::field_annotations) of a plugin
above a partial property, not above a field
([#386](https://github.com/redbadger/facet-generate/issues/386)). An attribute that is valid only
on a field does not compile there. Change such an attribute to one that is valid on a property.

### Kotlin variant names

In the context of a Kotlin `sealed interface` variant, `ctx.variant.name` is now the registry
name, and `ctx.container` is the enum
([#396](https://github.com/redbadger/facet-generate/issues/396)). 0.22 gave the escaped Kotlin
class name in `name`, and a stand-in struct as the container. The registry name is also the wire
name, for example `on-hold`. The new field
[`VariantInfo::identifier`](crate::generation::plugin::VariantInfo::identifier) is the name of the
Kotlin declaration, for example `on_hold`, `` `in` `` or `VARIANT1`. To migrate a Kotlin plugin:

- Read `ctx.variant.identifier` where the plugin writes the class name or the constant name.
- Check `ctx.is_variant()` before you match on `ctx.container.format`. The container of a variant
  context is now an `Enum`.
- Read the variant from `ctx.variant`, not from `ctx.container.name`.
- Use `ctx.is_variant()`, not `ctx.variants().is_none()`, to find a variant context.

A plugin that wrote `ctx.name()` as a wire name now gets the correct name with no change.

### Variant keys are declaration indices

The key of an enum variant in the registry is now its index in the Rust declaration
([#332](https://github.com/redbadger/facet-generate/issues/332)). The index counts the skipped
variants. So the keys of an enum with a skipped variant can have gaps, for example `0, 2, 3`. If
your code reads the keys as the positions `0` to `n - 1`, use the position of the variant in the
map. [`VariantInfo::index`](crate::generation::plugin::VariantInfo::index) is still the position.
The keys of an enum without a skipped variant do not change.

### Indentation helpers

`IndentWrite::block`, `Block`, `with_block` and `Newlines` are gone
([#313](https://github.com/redbadger/facet-generate/issues/313)). Use the functions of the
[`indent`](crate::generation::indent) module. Each function takes the body as a closure. It
restores the indentation after the body, also when the body fails. The functions take a
`&mut dyn IndentWrite` too, so a plugin can use them.

| 0.22 | 0.23 |
| --- | --- |
| `w.block(Newlines::BOTH)` or `with_block(w, Newlines::BOTH, f)` | [`indent::block(w, f)`](crate::generation::indent::block) |
| `Newlines::OPEN` | [`indent::expr_block(w, f)`](crate::generation::indent::expr_block) |
| `Newlines::CLOSE` | No function writes `{<content>}` and a newline. Write `{`, then the body inside [`indent::indent(w, f)`](crate::generation::indent::indent), then `}` and a newline |

**Rust** (before)
```rust,ignore
write!(w, "fun serialize() ")?;
with_block(w, Newlines::BOTH, |w| {
    writeln!(w, "serializer.serialize_u8(value)")
})?;
```

**Rust** (after)
```rust
use std::io::Write as _;
use facet_generate::generation::indent::{self, IndentConfig, IndentedWriter};

let mut out = Vec::new();
let mut w = IndentedWriter::new(&mut out, IndentConfig::Space(4));
write!(w, "fun serialize() ")?;
indent::block(&mut w, |w| writeln!(w, "serializer.serialize_u8(value)"))?;
# Ok::<(), std::io::Error>(())
```

### Format::Variable is gone

`Format::Variable`, `VariantFormat::Variable` and the `Variable` type are gone
([#313](https://github.com/redbadger/facet-generate/issues/313)). Reflection never left a
`Variable` in a registry. These items are gone too: `Format::unknown`, `VariantFormat::unknown`,
`FormatHolder::normalize`, `FormatHolder::reduce`, `FormatHolder::is_unknown` and
`Error::UnknownFormat`. Remove the `Variable` arm from each `match` on `Format` or
`VariantFormat`.

`Format` and `VariantFormat` no longer implement `Default`. So `std::mem::take` on a `Format` does
not compile. Use `std::mem::replace` with a value such as `Format::Unit`.

**Rust** (before)
```rust,ignore
let old = std::mem::take(&mut format);
```

**Rust** (after)
```rust
use facet_generate::reflection::format::Format;

let mut format = Format::Str;
let old = std::mem::replace(&mut format, Format::Unit);
```

### Visitors that can't fail

[`FormatHolder::visit`](crate::reflection::format::FormatHolder::visit) and
[`visit_mut`](crate::reflection::format::FormatHolder::visit_mut) no longer return a `Result`, and
their visitor returns nothing ([#313](https://github.com/redbadger/facet-generate/issues/313)).
Only a `Variable` made an error. Remove the `Ok(())` at the end of the visitor. Remove the
`let _ =`, `?`, `.unwrap()` or `.expect(..)` on the call. For a visitor that can fail, use the new
[`FormatHolder::try_visit`](crate::reflection::format::FormatHolder::try_visit).

**Rust** (before)
```rust,ignore
let _ = format.visit(&mut |format| {
    if let Format::TypeName(name) = format {
        names.push(name.clone());
    }
    Ok(())
});
```

**Rust** (after)
```rust
use facet_generate::reflection::format::{Format, FormatHolder};

let format = Format::Seq(Box::new(Format::Str));
let mut names = Vec::new();
format.visit(&mut |format| {
    if let Format::TypeName(name) = format {
        names.push(name.clone());
    }
});
```

### Plugin helpers

`collect_from_plugins` and `any_plugin` are private
([#313](https://github.com/redbadger/facet-generate/issues/313)). Iterate over the plugins with
`flat_map` or `any`.

**Rust** (before)
```rust,ignore
let imports = collect_from_plugins(&plugins, |p| p.imports(config));
```

**Rust** (after)
```rust
use std::sync::Arc;
use facet_generate::generation::{CodeGeneratorConfig, plugin::EmitterPlugin};

fn imports<L>(plugins: &[Arc<dyn EmitterPlugin<L>>], config: &CodeGeneratorConfig) -> Vec<String> {
    plugins.iter().flat_map(|p| p.imports(config)).collect()
}
```

## Behaviour changes, no code change needed

These changes are breaking in the changelog, but they need no change to your code.

- `format_of` gives the home namespace of a type that the builder reached, not ROOT
  ([#306](https://github.com/redbadger/facet-generate/issues/306)).
- `format_of` an opaque type, or an integer type with no fixed size, is now a `ReflectionError`
  ([#317](https://github.com/redbadger/facet-generate/issues/317),
  [#393](https://github.com/redbadger/facet-generate/issues/393)).
- The `UnsupportedFieldType` message gives only `#[facet(skip)]` as the way to leave a field out
  ([#317](https://github.com/redbadger/facet-generate/issues/317)).
- Swift: a struct with an `@Indirect` member on a cycle through a second struct now gets
  hand-written JSON coding ([#309](https://github.com/redbadger/facet-generate/issues/309)). This
  output did not build before. The JSON does not change.
- C#: a variant record with a field of bytes, a collection or a tuple now has its own `Equals` and
  `GetHashCode`, which compare by content
  ([#350](https://github.com/redbadger/facet-generate/issues/350)). A generated class still
  compares by reference. The wire does not change.
- Kotlin: two `Bytes` with equal content are now equal and have equal hash codes, so data
  classes, sets and map keys compare bytes by content
  ([#347](https://github.com/redbadger/facet-generate/issues/347)).
