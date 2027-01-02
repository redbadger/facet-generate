# Writing a plugin

A plugin adds code to what `facet_generate` writes: extra methods on a type, declarations
beside it, declarations for a whole module, imports, source files of its own, runtime files
and manifest entries. The serialization support is built this way —
[`BincodePlugin`](crate::generation::bincode::BincodePlugin) and
[`JsonPlugin`](crate::generation::json::JsonPlugin) are plugins like any other — and so is
everything [Crux](https://github.com/redbadger/crux) generates on top of the shared types.

This page covers how plugins fit into generation, what each hook does and which languages call
it, how to name types the way the emitter does, and how to test a plugin. Along the way it
builds a small plugin that gives every struct a constant holding its type name, for TypeScript
and Kotlin.

## How plugins fit

Generation has three layers:

- The **installer** (for example [`typescript::Installer`](crate::generation::typescript::Installer))
  splits the registry into one module per namespace, writes runtime files, generates each
  module and writes the package manifest.
- The **generator** (for example
  [`TypeScriptCodeGenerator`](crate::generation::typescript::TypeScriptCodeGenerator)) writes
  one module: its header (package or namespace declaration, imports), then each type, and then the
  [items](#items) of the plugins.
- The **emitter** writes each type, and calls the plugins at fixed points while it does.

A plugin is a type that implements
[`EmitterPlugin<L>`](crate::generation::plugin::EmitterPlugin) once for each language it
supports, where `L` is the language tag:
[`Swift`](crate::generation::swift::Swift),
[`Kotlin`](crate::generation::kotlin::Kotlin),
[`CSharp`](crate::generation::csharp::CSharp) or
[`TypeScript`](crate::generation::typescript::TypeScript). Every hook has a default that does
nothing, so an implementation overrides only the hooks it needs. The trait requires `Debug`.

An error message refers to a plugin by its
[`name`](crate::generation::plugin::EmitterPlugin::name). The default is the last segment of the
Rust type, without its type arguments: `Foo` for `a::Foo<b::Bar>`. To tell `Foo<A>` and `Foo<B>`
apart in a message, override `name`.

Attach a plugin to an installer with its `plugin` method, for example
[`typescript::Installer::plugin`](crate::generation::typescript::Installer::plugin). Plugins
are called in the order they were added, and a plugin can sit beside `BincodePlugin` or
`JsonPlugin`:

**Rust**
```rust,no_run
# #[cfg(feature = "typescript")]
# use facet_generate::generation::{bincode::BincodePlugin, plugin::EmitterPlugin, typescript::{self, TypeScript}};
# #[derive(Debug)]
# struct MyPlugin;
# #[cfg(feature = "typescript")]
# impl EmitterPlugin<TypeScript> for MyPlugin {}
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# #[cfg(feature = "typescript")]
# {
# let registry = facet_generate::Registry::new();
typescript::Installer::new("shared", "generated/typescript")
    .plugin(BincodePlugin)
    .plugin(MyPlugin)
    .generate(&registry)?;
# }
# Ok(())
# }
```

To add a plugin that depends on a condition, pass an `Option` to `maybe_plugin`, for example
[`typescript::Installer::maybe_plugin`](crate::generation::typescript::Installer::maybe_plugin).

If your program deletes the output of an earlier run, call the installer's `check` first, for
example [`typescript::Installer::check`](crate::generation::typescript::Installer::check). It runs
the checks that `generate` runs before it writes, and does not write anything. It asks each plugin
to [check](#rejecting-the-input) each module and to make its [items](#items), so it finds each error
of a plugin.

To generate one module without an installer, pass the plugins to the generator's
`with_plugins`, as the [worked example](#a-worked-example) does. The generator's `output` calls
the module and type hooks. `runtime_files`, `manifest_dependencies` and `target_dependencies`
are called only by the installer. `output` writes one file, so it returns an error for an item
[in its own file](#an-item-in-its-own-file). The generator calls a plugin with a [`module_of`](#choosing-the-module) type only if its
registry has that type. It does not return an error for a missing type, because the type can be in
another module.

A hook can be called more than once for the same module. For example, the TypeScript installer calls
`imports` to check for two names that are the same, and again to write the module. So a hook must
return the same answer every time and must not have side effects.

## The hooks

| Hook | Called | For | Swift | Kotlin | C# | TS |
|---|---|---|:-:|:-:|:-:|:-:|
| `check` | after the checks of the registry, before `type_items` | module | ✓ | ✓ | ✓ | ✓ |
| `imports` | module header | module | ✓ | ✓ | ✓ | ✓ |
| `runtime_declarations` | C# external mapping preflight | package | | | ✓ | |
| `references` | once per module, before the header | module | ✓ | ✓ | ✓ | ✓ |
| `type_annotations` | above a type | type | | ✓ | ✓ | |
| `type_conformances` | after the type name | type | ✓ | | ✓ | |
| `type_body_preamble` | start of a sealed interface | type | | ✓ | | |
| `type_body` | end of a type body | type | ✓ | ✓ | ✓ | ✓ |
| `type_items` | after `check` of every plugin, before anything is written; the items come directly after the type | type | ✓ | ✓ | ✓ | ✓ |
| `module_items` | after `type_items`; the items come after every type and its items | module | ✓ | ✓ | ✓ | ✓ |
| `field_annotations` | above a field | type | | ✓ | ✓ | |
| `enum_variant_annotations` | before an `enum class` constant | type | | ✓ | | |
| `runtime_files` | installer | package | ✓ | ✓ | ✓ | ✓ |
| `manifest_dependencies` | installer | package | ✓ | ✓ | ✓ | ✓ |
| `target_dependencies` | installer | module | ✓ | | | |

A hook a language does not call is simply ignored there, so a plugin can implement the same
hooks for every language and leave the unused ones in place.

The column "For" gives the group of each hook. The hooks for a module are called for each
module, and the hooks for a type are called for each type of a module. The hooks for the
package do not depend on a module. Two methods are not in the table, because they describe the
plugin: [`name`](crate::generation::plugin::EmitterPlugin::name) and
[`module_of`](#choosing-the-module).

### Choosing the module

A plugin belongs to every module, unless it returns a type from
[`module_of`](crate::generation::plugin::EmitterPlugin::module_of). Then its hooks for a module
and for a type are called only in the module that generates that type. The hooks for the package
are still called. So the plugin does not have to check in which module it is:

**Rust**
```rust
# #[cfg(feature = "typescript")]
# {
use facet_generate::{
    generation::{plugin::EmitterPlugin, typescript::TypeScript},
    reflection::format::QualifiedTypeName,
};

/// Writes the code for one effect type into the module of that type.
#[derive(Debug)]
struct HandlerPlugin {
    effect: QualifiedTypeName,
}

impl EmitterPlugin<TypeScript> for HandlerPlugin {
    fn module_of(&self) -> Option<&QualifiedTypeName> {
        Some(&self.effect)
    }
}
# }
```

Return the registry name of the type. An installer fails before it writes anything if the type is
not in the registry, or if an external package supplies it:

**Error message**
```text
TypeScript: plugin `HandlerPlugin` belongs to the module of type `Effect` in the root namespace, which is not in the registry
```

To write into two modules, add the plugin two times, each time with a type of one module. If a
plugin writes different code in each module, don't implement `module_of`. Each hook for a module
gets the config of the module, so ask
[`CodeGeneratorConfig::generates`](crate::generation::CodeGeneratorConfig::generates) whether
this module generates a type that you know. Do not compare `module_name()`, which is different
in each language (`kit` in Swift and TypeScript, `com.example.kit` in Kotlin).

### The context a type hook receives

The type, field and variant hooks receive an [`EmitContext`](crate::generation::plugin::EmitContext):

- `ctx.container` is the type being emitted: its registry name and its
  [`ContainerFormat`](crate::reflection::format::ContainerFormat).
- `ctx.config` is the module's
  [`CodeGeneratorConfig`](crate::generation::CodeGeneratorConfig), with everything derived from
  the module's registry.
- `ctx.name()` is the name of the type (or variant) being emitted, in registry spelling.
  `ctx.fields()` is its fields normalised to a list (a newtype's single field is `value`, a
  tuple's are `field0`, `field1`, …). `ctx.variants()` is the variants when the type is an
  enum, and in a variant context it is all the variants of the enum.
- `ctx.is_indirect(member)` tells whether the Swift emitter stores a member of the struct in a
  box, because the struct is recursive. Give the member name as `ctx.fields()` does. In the
  other languages, and in a variant context, the result is always `false`. See
  [Swift members in a box](#swift-members-in-a-box).
- `ctx.variant` is `Some` inside an enum variant. Only the Kotlin emitter builds such a
  context. It builds one for the `data class` or `data object` of each variant of a
  `sealed interface`. It also builds one for each constant of an `enum class`, for
  `enum_variant_annotations`. In both, `ctx.container` is the enum. So a hook that reads
  `ctx.container.format` must check `ctx.is_variant()` first. In every other language, and
  for every `type_items` call, `ctx.is_variant()` is `false`.
- In a variant context, `ctx.variant.name` (and `ctx.name()`) is the variant's name in
  registry spelling, which is also its wire name. `ctx.variant.identifier` is the name of
  the Kotlin declaration: the constant, such as `VARIANT1`, or the class, such as `` `in` ``.
  Use the identifier where the code names the class or the constant.

#### Swift members in a box

The public property of a member in a box is computed, and a plugin can read it and write it as
it does any other property. Two things are different:

- Swift rejects an initializer that sets a computed property before all the storage has a
  value. So in an initializer that your plugin writes, read each value into a local. Then call
  the memberwise initializer, which each generated struct has.
- The box is not `Codable`. So if your plugin adds `Codable`, it must write `init(from:)` and
  `encode(to:)` for such a struct.

For example, a plugin can write this initializer for a struct with the members `id` and `next`:

**Swift**
```swift
public init(from decoder: Decoder) throws {
    let container = try decoder.container(keyedBy: CodingKeys.self)
    let id = try container.decode(Int32.self, forKey: .id)
    let next = try container.decode(Node?.self, forKey: .next)
    self.init(id: id, next: next)
}
```

`swiftc -typecheck` does not report an initializer that sets the computed property. Use
`swift build` to test the output of your plugin.

#### The code that a hook returns

These hooks return a [`Code`](crate::generation::code::Code), and we recommend that you
[make it with `code!`](#writing-code-with-code):

| Hooks | Return |
|---|---|
| `type_body`, `type_body_preamble` | `Code`, a block of code |
| `type_annotations`, `type_conformances`, `field_annotations`, `enum_variant_annotations` | `Vec<Code>`, one value for each annotation or conformance |

An empty `Code` means nothing. So if your plugin does not write into a type, return
`Code::default()`. The emitter ignores an empty value in a list too.

The emitter treats the output of `type_body` and `type_body_preamble` in the same way in each
language:

- The output of each plugin starts on a new line.
- If the output has only whitespace, the emitter ignores it.
- The emitter puts the indentation of the type body before every line that is not empty, so start
  at the left margin. It does not change the rest of the line. This includes a line that has only
  spaces, because it can be in a multi-line string literal.

These hooks can't fail. To reject a type, [return an error from `check`](#rejecting-the-input).

`type_items` and `module_items` return a `Result` with a `Vec` of [items](#items). An `Item` holds the
`Code` of one declaration and its name.

A hook does not get a writer. If you have code that writes to one, collect its output with
[`Code::from_writer`](crate::generation::code::Code::from_writer). To write a `{ }` block or an
indented body, use [`code!`](#writing-code-with-code).

Each level of indentation is four spaces in each language, and you can't change it. If you call
an [`Emitter`](crate::generation::Emitter) with a writer that has another indentation, each four
spaces at the start of a line become one level of that writer.

### Module hooks

[`imports`](crate::generation::plugin::EmitterPlugin::imports) returns the imports to merge into
the module header; duplicates are removed. Each string takes the shape of the language's import:
a bare module name in Swift (`"Serde"`), a whole line in Kotlin
(`"import kotlinx.serialization.Serializable"`), a whole `using` directive in C#
(`"using System.Text.Json;"`), and a whole statement in TypeScript
(`r#"import * as $json from "./serde/json";"#`). Two imports are duplicates only if the whole strings
are the same. So in TypeScript, import each name with a statement of its own.

[`module_items`](crate::generation::plugin::EmitterPlugin::module_items) returns the
[items](#items) that do not belong to one type: functions, type aliases and other declarations that
the code of the types shares. The config of the module has the enum names as the generated code
writes them. So in C#, call `config.is_unit_enum(csharp::requalify(config, name))` to decide
which items to return.

[`runtime_declarations`](crate::generation::plugin::EmitterPlugin::runtime_declarations)
reports full CLR names of types provided by a C# plugin's `runtime_files`,
including multiple types sharing one file. Generic types use metadata arity,
for example ``Vendor.Runtime.Reader`1``. The installer checks these names only
when the runtime files are installed; an external `serde` package suppresses
both the runtime files and their local declarations.

[`references`](crate::generation::plugin::EmitterPlugin::references) lists the
[types](#declaring-the-types-you-reference) and the [formats](#declaring-the-formats-you-use) that
your code uses and that no type of the module uses. Each of these has its own section.

### Rejecting the input

If your plugin can't generate code for the input, return
[`GenerationError::Invalid`](crate::generation::GenerationError::Invalid) from
[`check`](crate::generation::plugin::EmitterPlugin::check). Write in the message what is wrong,
because the error does not add the name of your plugin. This plugin rejects an enum:

**Rust**
```rust
# #[cfg(feature = "swift")]
# {
use facet_generate::{
    generation::{
        GenerationError,
        plugin::{EmitterPlugin, ModuleView},
        swift::Swift,
    },
    reflection::format::ContainerFormat,
};

/// Adds code to structs only.
#[derive(Debug)]
struct StructPlugin;

impl EmitterPlugin<Swift> for StructPlugin {
    fn check(&self, module: &ModuleView) -> Result<(), GenerationError> {
        for (name, format) in module.registry() {
            if matches!(format, ContainerFormat::Enum(_)) {
                return Err(GenerationError::Invalid(format!(
                    "StructPlugin: `{}` is an enum",
                    name.name
                )));
            }
        }
        Ok(())
    }
}
# }
```

`check` is called one time for each module. An installer calls it only after the registry of every
module passes the checks of the generator, so an error from your plugin does not hide an error of the
registry. If your plugin has a [`module_of`](#choosing-the-module) type, it checks only the module of
that type.

Only `check` and the two hooks for [items](#items) can fail. They are called before anything is
written, so the output directory stays as it was. An installer's `check` and `generate` return the
same error, and so does the `output` of a generator.

### Items

An item is one declaration that your plugin adds to a module, such as a class, an interface or a
function. Return an item that belongs to one type of the registry from
[`type_items`](crate::generation::plugin::EmitterPlugin::type_items). Return each other item from
[`module_items`](crate::generation::plugin::EmitterPlugin::module_items).

Each [`Item`](crate::generation::plugin::Item) holds the name of the declaration and its code:

**Rust**
```rust
# #[cfg(feature = "kotlin")]
# {
use facet_generate::generation::{
    GenerationError,
    code::code,
    kotlin::Kotlin,
    plugin::{EmitterPlugin, Item, ModuleView},
};

/// Adds an interface to log with, and an implementation that prints.
#[derive(Debug)]
struct LoggerPlugin;

impl EmitterPlugin<Kotlin> for LoggerPlugin {
    fn module_items(&self, _module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        let logger = code! {
            interface Logger {
                fun log(message: String)
            }
        };
        let printer = code! {
            class PrintLogger : Logger {
                override fun log(message: String) = println(message)
            }
        };
        Ok(vec![
            Item::interface("Logger", logger),
            Item::class("PrintLogger", printer),
        ])
    }
}
# }
```

The items are made before anything is written, in this order:

1. The generator runs every check that does not need the items, for example the check for reserved
   names. An installer does this for every module.
2. Each plugin [checks the module](#rejecting-the-input), for every module.
3. Each plugin makes its items, for every module.
4. The generator checks the items.

So your hook gets only a registry that the generator and every plugin accept. The hook gets a
[`ModuleView`](crate::generation::plugin::ModuleView), which has the config of the module and the
types that the module generates.

For a declaration that belongs to one type, implement
[`type_items`](crate::generation::plugin::EmitterPlugin::type_items). It gets
[the context of a type](#the-context-a-type-hook-receives). This plugin adds a static class beside
each type:

**Rust**
```rust
# #[cfg(feature = "csharp")]
# {
use facet_generate::generation::{
    GenerationError,
    code::code,
    csharp::{self, CSharp},
    plugin::{EmitContext, EmitterPlugin, Item},
};

/// Adds a static class `{Type}Codec` beside each type.
#[derive(Debug)]
struct CodecPlugin;

impl EmitterPlugin<CSharp> for CodecPlugin {
    fn type_items(&self, ctx: &EmitContext) -> Result<Vec<Item>, GenerationError> {
        let ty = csharp::code::type_name(ctx.name());
        let codec = code! { $(ty)Codec };
        let class = code! {
            public static class $codec {
                public static string Name($ty value) => nameof($ty);
            }
        };
        Ok(vec![Item::class(codec.as_str(), class)])
    }
}
# }
```

The items of a type are written directly after the type, and the items of the module after every
type and its items. Items from more than one plugin are in the order of the plugins. The generator
writes one blank line before each item, so do not put a blank line at the start of the code.

Only a generator writes items. If you call an [`Emitter`](crate::generation::Emitter) directly, it
writes the type without its items.

The generator compares the name of an item with the other names of the module. If two names are
the same, the installer returns an error and does not write anything. So the name must be the one
that the code declares. If the code does not contain the name, that is an error too. Kotlin leaves
out an import that would hide an item.

The error gives the two declarations, the plugin and the fix. For an item from `type_items`, it also
gives the type to which the item belongs:

**Error message**
```text
C#: type `ColorCodec` in the root namespace has the same name as `ColorCodec`, which `CodecPlugin` declares for type `Color` in the root namespace. Rename one of the types with `#[facet(rename = "...")]`
```

Two names can be the same where the language permits it. In Swift and Kotlin, two functions can have
one name. Two constants cannot, and a constant cannot have the name of a type. In TypeScript, a
function can have the name of an interface or a type alias. In C#, `Box` and `Box<T>` are different
types. Give the name without the type parameters. The generator reads their number from the code.

The constructor says what the name declares:

| Constructor | Use it for |
|---|---|
| [`Item::class`](crate::generation::plugin::Item::class) | each type that is not an interface or an alias, whatever its keyword: `class`, `struct`, `enum`, `record`, `object` or `actor` |
| [`Item::interface`](crate::generation::plugin::Item::interface) | an interface or a protocol |
| [`Item::type_alias`](crate::generation::plugin::Item::type_alias) | a Swift or Kotlin `typealias`, or a TypeScript `type` |
| [`Item::function`](crate::generation::plugin::Item::function) | a function |
| [`Item::constant`](crate::generation::plugin::Item::constant) | a Swift `let`, a Kotlin `val` or a TypeScript `const` |
| [`Item::extension`](crate::generation::plugin::Item::extension) | a Swift extension, a Kotlin extension function or property, a C# `partial class` of a generated class, or a TypeScript `interface` that merges with a generated class |

The name of an extension is the type that it extends. So `List` is the name of the item for the Kotlin
function `fun <T> List<T>.serialize()`. A function can also extend a type parameter, as in
`fun <T> T?.serializeOptionOf()`. Then use `Item::function` with the name of the function.

If a user of your plugin chooses the name of an item, for example through the name of a group, call
[`origin`](crate::generation::plugin::Item::origin). The error then says where the name is from. An
item from `type_items` doesn't need an origin. Without one, the error gives the type.

#### An error from an item hook

`type_items` and `module_items` can return an error too. Do this only if your plugin finds the fault
while it makes the items, for example if it cannot read a template. The `?` operator changes an
`io::Error` into a `GenerationError`. So if a hook reads a file that is missing, the error is a
[`GenerationError::Io`](crate::generation::GenerationError::Io).

#### An item in its own file

Call [`in_own_file`](crate::generation::plugin::Item::in_own_file) to put an item in a file beside
the file of the module. Do this if the code needs an import that the rest of the module must not
have. The name of the file is the name of the item:

**Rust**
```rust
use facet_generate::generation::{code::code, plugin::Item};

let bridge = code! { class FfiBridge(private val ffi: CoreFfi = CoreFfi()) };
let item = Item::class("FfiBridge", bridge).in_own_file(["import com.example.shared.CoreFfi"]);
```

The file has the header of the module, and the imports of the item.
Items with the same name share one file, for example a class and an extension of it. Unlike runtime
files, this file is also written when the serde runtime is external. A TypeScript module is one file,
so this is an error in TypeScript.

In Kotlin, an import of a class from the item replaces a module import of a class with the same
name, because Kotlin rejects two imports of one class name ([#135](https://github.com/redbadger/facet-generate/issues/135)).
The generator takes a name that starts with an upper-case letter as the name of a class.
So an upper-case function, such as Compose's `androidx.compose.material.Text`, also replaces
a module import of a class `Text`. To keep the module import, import the function with an alias:
`import androidx.compose.material.Text as MaterialText`.

#### Which hook to use for a declaration

| The code | Hook |
|---|---|
| a declaration that does not belong to one type, such as a function that the code of many types calls | `module_items` |
| a member of a type | `type_body` |
| a declaration for a type, such as an extension or a function beside it | `type_items` |

If only some modules need the declaration, return it only for those modules. For example,
`BincodePlugin` reads `config.features()`, and returns the function `serializeOption` only if the
module uses an option.

The items come after the types. In TypeScript, do not read a `const` from an item while the module
loads, for example in a static property. JavaScript throws a `ReferenceError`. A function can read
the constant, because it runs later.

An item can hold a statement too, for example a call that registers a class in TypeScript. Put the
statement in the code of the item for that class. If your code declares two names, return two items.

### Type hooks

[`type_annotations`](crate::generation::plugin::EmitterPlugin::type_annotations) returns lines
written above a type declaration (`@Serializable` in Kotlin, `[JsonConverter(…)]` in C#).
[`type_conformances`](crate::generation::plugin::EmitterPlugin::type_conformances) returns
protocols or interfaces appended to the declaration; the emitter supplies the separator. Swift
has no annotation hook, and Kotlin and TypeScript no conformance hook. In Swift, they come after
`Hashable`, `Equatable` and `Sendable`, and the emitter does not write a name twice.

[`type_body`](crate::generation::plugin::EmitterPlugin::type_body) returns members for the end of
a type's body, after its fields or variants. The emitter calls it on every plugin for these
declarations:

| Language | `type_body` is called for |
|---|---|
| Swift | every `struct` and `enum` |
| Kotlin | every `data class` and `data object` (including a sealed interface's variants), `enum class` and `sealed interface` |
| C# | every `partial class` and unit `sealed record`, and the `abstract record` of an enum with data |
| TypeScript | every `class` (not the union type of an enum) |

A Kotlin `data class` or `data object` and a C# unit record have a `{ }` block only if a plugin
returns a body for them. So if your plugin must not write into a type, check the type in
`type_body` and return `Code::default()`, as the [worked example](#a-worked-example) does.

The C# emitter writes a blank line before the output of each plugin in a class that has fields,
and in the `abstract record` of an enum that has variants. If a plugin's output has only
whitespace, the emitter doesn't write a blank line for it.

[`type_body_preamble`](crate::generation::plugin::EmitterPlugin::type_body_preamble) returns code for the
start of a Kotlin `sealed interface`, before the variant classes — the Bincode plugin declares
the abstract `serialize` method there.

[`type_items`](crate::generation::plugin::EmitterPlugin::type_items) returns the
[items](#items) that belong to a type: extensions, functions and other declarations beside it. It
is called once for every top-level type in all four languages, and not for a variant. If your
plugin adds items to some types only, check `ctx.container.format`, and return `Ok(vec![])` for the
other types.

### Field and variant hooks

[`field_annotations`](crate::generation::plugin::EmitterPlugin::field_annotations) returns lines
written above a field: in Kotlin, the properties of a `data class` (struct or variant); in C#,
the properties of a `partial class`.
[`enum_variant_annotations`](crate::generation::plugin::EmitterPlugin::enum_variant_annotations)
is Kotlin only: annotations written on the same line as an `enum class` constant
(`@SerialName("Variant1") VARIANT1`). It receives the context of the variant:
`ctx.variant` is always `Some`, and its `name` is the variant's name in Rust, not the
upper-case constant.

### Installation hooks

These are for the package around the modules. The ones that take a config are asked once per
module, with that module's config.

[`runtime_files`](crate::generation::plugin::EmitterPlugin::runtime_files) returns
[`RuntimeFile`](crate::generation::plugin::RuntimeFile)s — paths relative to the output
directory, with their contents — that the generated code depends on. The first plugin to claim
a path wins. If the serde runtime comes from an external package (an
[`ExternalPackage`](crate::generation::ExternalPackage) for the `serde` namespace), the
installers of all four languages write the runtime files of no plugin. The external package
must then supply each runtime that the plugins need. Make one with [`RuntimeFile::new`](crate::generation::plugin::RuntimeFile::new).

[`manifest_dependencies`](crate::generation::plugin::EmitterPlugin::manifest_dependencies)
returns entries for the package manifest, each in the manifest's own syntax: a Gradle
dependency line for Kotlin, an SPM `.package(...)` entry for Swift, a `<PackageReference ... />`
element for the C# `.csproj` file, a `"name": "version"` pair for `package.json`.
[`target_dependencies`](crate::generation::plugin::EmitterPlugin::target_dependencies) is Swift
only: entries for the generated module's SPM target `dependencies:` array, such as
`.product(name: "Shared", package: "Shared")`.

The Swift installer makes a generated target depend on the `Serde` target only when a plugin
imports `Serde` for that module, as `BincodePlugin` and `JsonPlugin` do. The installer reads only
[`imports`](crate::generation::plugin::EmitterPlugin::imports). If the code of your plugin uses a
`Serde` type, in `type_body`, in an item or anywhere else, return `"Serde"` from
`imports`. A `"Serde"` in the imports of an item's own file alone does not add the dependency. If your
plugin is the only plugin, it does not need runtime files.

The Swift emitter declares `Hashable` and `Equatable` where it can, and `Sendable` on every type.
These conformances do not depend on a plugin.

The generated Swift package builds in the Swift 6 language mode, so the Swift code of your
plugin must compile in that mode. For example, Swift gives an error for a stored `static var`,
and for a `static let` whose type is not `Sendable`, such as a class with a `var` or a closure
that is not marked `@Sendable`. A computed `static var` compiles.

## Naming references correctly

The emitter does not write a type reference the way the registry spells it. Before it emits a
module, the generator rewrites every type name in the module's registry into its *emitter
spelling*: the qualified name the reference needs from that module. In Kotlin, a ROOT type
`Event` referenced from the namespaced module `com.example.kv` becomes `com.example.Event`; in
TypeScript it becomes `Example.Event`, reached through a namespace import; in C# and Kotlin a
type of another namespace is rooted at the package. The rules are on each language's
`requalify`.

The formats in [`EmitContext`](crate::generation::plugin::EmitContext) (field types and variant
payloads) are already in emitter spelling. Do not respell them again. A name or format that the
plugin gets from anywhere else is in registry spelling. Examples are:

- the name of the container, `ctx.container.name`
- a [`QualifiedTypeName`](crate::reflection::format::QualifiedTypeName) that the plugin built
- a format from [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of)

Respell such a name with the language's `requalify`, and a whole format with
`requalify_format`. Do this before the plugin writes the name or format as a type reference.
Also do it before the plugin gives the name or format to a function that expects the emitter's
spelling, such as `render_type`, `is_enum`, `is_unit_enum` or a `serialize_value`
function. If the plugin does not respell it, the generated code can be wrong, and no error
occurs.

The container's own name is an exception. In the code that the plugin writes for the
container, write that name bare where it is the name of the declaration, as the emitter does.
This also applies to a name made from it, such as the name of a converter. Do not respell the
name of the declaration. In Kotlin, the respelled name of `Foo` in the module `com.example.kv`
is `com.example.kv.Foo`, and `class com.example.kv.Foo` does not compile.

A reference to the type from its own code can also be bare, because it is in the same module.
An example is the return type of a TypeScript `deserialize` method. The built-in plugins write
the container's name bare in these places.

These are the functions of each language:

| Language | Respell | Render |
|---|---|---|
| Swift | [`swift::requalify`](crate::generation::swift::requalify), [`requalify_format`](crate::generation::swift::requalify_format) | [`swift::code::render_type`](crate::generation::swift::code::render_type) |
| Kotlin | [`kotlin::requalify`](crate::generation::kotlin::requalify), [`requalify_format`](crate::generation::kotlin::requalify_format) | [`kotlin::code::render_type`](crate::generation::kotlin::code::render_type) |
| C# | [`csharp::requalify`](crate::generation::csharp::requalify), [`requalify_format`](crate::generation::csharp::requalify_format) | [`csharp::code::render_type`](crate::generation::csharp::code::render_type) |
| TypeScript | [`typescript::requalify`](crate::generation::typescript::requalify), [`requalify_format`](crate::generation::typescript::requalify_format) | [`typescript::code::render_type`](crate::generation::typescript::code::render_type) |

`render_type` returns a format as the type expression the emitter would use for a property of
that type (`Optional<Example.Event>`, `com.example.Event?`). The same applies to
[`CodeGeneratorConfig::is_enum`](crate::generation::CodeGeneratorConfig::is_enum) and
[`is_unit_enum`](crate::generation::CodeGeneratorConfig::is_unit_enum), whose sets are keyed in
emitter spelling: a lookup with a registry-spelled name can miss, and the plugin then treats an
enum as a class.

If a C# installer or generator has external namespace mappings, give the plugin a
[`CSharpConfig`](crate::generation::csharp::CSharpConfig) with the same mappings. For types
that the plugin reflects itself, use the `requalify` and `requalify_format` methods of that
`CSharpConfig`. The free C# functions use the default root-package rules. The shared
`CodeGeneratorConfig` has no C# settings.

Code that is generic over the language can use the
[`Requalify`](crate::generation::plugin::Requalify) trait instead. Its functions are the free
functions of each language, on the language tag: `L::requalify(config, name)` for
`L: Requalify`.

Respell a name exactly once. Do not respell a format that came from `EmitContext`. The result
of a second pass is different in each language:

- Kotlin: a second pass roots an already-qualified name at the root package again
  (`com.example.com.example.Event`).
- C#: a second pass roots an already-rooted name at the root package again
  (`Example.Shared.Example.Shared.Event`).
- TypeScript: in a namespaced module, a second pass qualifies the module's own types with the
  root package. The first pass left these types bare. In a root module, a second pass changes
  nothing.
- Swift: a second pass changes nothing. Apply `requalify` only once, as in the other
  languages.

**Rust**
```rust
# #[cfg(feature = "kotlin")]
# {
use facet_generate::{
    generation::{CodeGeneratorConfig, kotlin},
    reflection::format::{Format, QualifiedTypeName},
};

// The module of namespace `kv`, nested under the root package, as the installer makes it.
let config = CodeGeneratorConfig::new("kv".to_string()).with_parent("com.example");

let event = QualifiedTypeName::root("Event".to_string());
let mut format = Format::Seq(Box::new(Format::TypeName(event)));
kotlin::requalify_format(&config, &mut format);

let ty = kotlin::code::render_type(&format, &config);
assert_eq!(ty.as_str(), "List<com.example.Event>");
# }
```

The languages also export the rules the emitter uses to turn Rust names into identifiers, so a
plugin that refers to a field, a variant or a parameter spells it the same way. These functions
are in the `code` module of each language, and return a `Code` for a
[`code!` block](#writing-code-with-code). If you need the text, call
[`Code::as_str`](crate::generation::code::Code::as_str) or
[`Code::into_string`](crate::generation::code::Code::into_string). One function is not in a `code`
module: `typescript::is_reserved_word` returns a `bool`.

| Language | Functions |
|---|---|
| Swift | [`case_name`](crate::generation::swift::code::case_name) (`NotFound` → `notFound`), [`field_name`](crate::generation::swift::code::field_name), [`escape_identifier`](crate::generation::swift::code::escape_identifier) |
| Kotlin | [`variant_class_name`](crate::generation::kotlin::code::variant_class_name), [`enum_constant_name`](crate::generation::kotlin::code::enum_constant_name) (`Active` → `ACTIVE`), [`field_name`](crate::generation::kotlin::code::field_name), [`escape_identifier`](crate::generation::kotlin::code::escape_identifier) |
| C# | [`type_name`](crate::generation::csharp::code::type_name) (`my_effect` → `MyEffect`), [`namespace_name`](crate::generation::csharp::code::namespace_name), [`variant_record_name`](crate::generation::csharp::code::variant_record_name), [`variant_property_name`](crate::generation::csharp::code::variant_property_name), [`escape_identifier`](crate::generation::csharp::code::escape_identifier) (`class` → `@class`) |
| TypeScript | [`param_name`](crate::generation::typescript::code::param_name) (`default` → `default_`), [`is_reserved_word`](crate::generation::typescript::is_reserved_word) |

## Writing code with `code!`

[`code!`](crate::generation::code::code) makes a block of generated code from bare code, so the
Rust source looks like its output. The result is a [`Code`](crate::generation::code::Code), and
[many hooks return one](#the-code-that-a-hook-returns). The emitter writes it with the indentation
of the place where it goes. So your hook doesn't change the indentation itself.

**Rust**
```rust
# #[cfg(feature = "kotlin")]
# {
use facet_generate::generation::{code::code, kotlin};

let key = kotlin::code::string_literal("in");
let field = kotlin::code::field_name("in");
let function = code! {
    /** Puts the field in `fields`. */
    fun write(fields: Fields) {
        fields.put($key, $field)
    }
};

assert_eq!(
    function.as_str(),
    r#"/** Puts the field in `fields`. */
fun write(fields: Fields) {
    fields.put("in", `in`)
}"#
);
# }
```

A hole such as `$field` inserts a variable. In a comment, write the hole as `«field»`. A `Vec` of
`Code` values puts each item on its own line, and `$(items ", ")` puts a separator between them. If the value
of a hole that is alone on its line is empty, the line is removed. So a part can be optional.
The docs of [`code!`](crate::generation::code::code) have all the rules, and say what happens to
the blank lines beside an empty part.

A hole accepts a `Code` or a number. It doesn't accept a string, because a string can hold text
that is not escaped. Make the `Code` with one of these:

| For | Use |
|---|---|
| a name, a string literal, a type or a doc comment | the `code` module of the language: [`swift::code`](crate::generation::swift::code), [`kotlin::code`](crate::generation::kotlin::code), [`csharp::code`](crate::generation::csharp::code) or [`typescript::code`](crate::generation::typescript::code) |
| the output of a function that needs a writer | [`Code::from_writer`](crate::generation::code::Code::from_writer) |
| text that you wrote, which is already valid code | [`Code::raw`](crate::generation::code::Code::raw) |

## Declaring the types you reference

A module imports what its own types reference: in Swift, the module (and target) of each type
from another namespace; in TypeScript, `import * as Ns from "./ns"`. A name that appears only
in a plugin's output is invisible to that analysis, so the import is missing and the code does
not compile. Return each such type as a `Format::TypeName` from
[`references`](crate::generation::plugin::EmitterPlugin::references), and the generator treats
it as a reference that the module makes:

| Language | What a reference into another module adds |
|---|---|
| Swift | the `import` of that module, and a dependency on its target in `Package.swift`, included in the check that the targets form no cycle |
| TypeScript | `import * as Ns from "<path>"` |
| Kotlin, C# | nothing — they write fully qualified names |

Return the type names in registry spelling, and do not requalify them. Do not also return the
import or the target dependency from `imports` or `target_dependencies`. A reference to
a type of the module itself adds nothing.

Every name must be a type in the registry, in all four languages. Otherwise generation fails
with a [`GenerationError::Invalid`](crate::generation::GenerationError::Invalid) that gives the
plugin, the module and the type. The error refers to the plugin by its [`name`](crate::generation::plugin::EmitterPlugin::name):

**Error message**
```text
plugin Bad declares that module `shared` references `ROOT::Missing`, which is not a type in the registry
```

This plugin adds a TypeScript alias for a type of namespace `kit` to the root module, which
does not otherwise reference it, and gets the import it needs by declaring the reference:

**Rust**
```rust
use facet::Facet;
# #[cfg(feature = "typescript")]
use facet_generate::{
    self as fg,
    generation::{
        CodeGeneratorConfig, GenerationError,
        code::code,
        plugin::{EmitterPlugin, Item, ModuleView},
        typescript::{self, TypeScript},
    },
    reflection::{
        RegistryBuilder,
        format::{Format, QualifiedTypeName},
    },
};

# #[cfg(feature = "typescript")]
#[derive(Facet)]
#[facet(fg::namespace = "kit")]
struct Presence {
    online: bool,
}

#[derive(Facet)]
struct App {
    id: u32,
}

# #[cfg(feature = "typescript")]
fn presence() -> QualifiedTypeName {
    QualifiedTypeName::namespaced("kit".to_string(), "Presence".to_string())
}

# #[cfg(feature = "typescript")]
#[derive(Debug)]
struct CurrentPresence {
    app: QualifiedTypeName,
}

# #[cfg(feature = "typescript")]
impl EmitterPlugin<TypeScript> for CurrentPresence {
    // Only the module that generates `App` refers to `Presence`.
    fn module_of(&self) -> Option<&QualifiedTypeName> {
        Some(&self.app)
    }

    fn references(&self, _config: &CodeGeneratorConfig) -> Vec<Format> {
        vec![Format::TypeName(presence())]
    }

    fn module_items(&self, module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        let mut format = Format::TypeName(presence());
        typescript::requalify_format(module.config(), &mut format);
        let presence = typescript::code::render_type(&format, module.config());
        let alias = code! { export type CurrentPresence = $presence; };
        Ok(vec![Item::type_alias("CurrentPresence", alias)])
    }
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
# #[cfg(feature = "typescript")]
# {
let registry = RegistryBuilder::new()
    .add_type::<App>()?
    .add_type::<Presence>()?
    .build()?;

let dir = std::env::temp_dir().join("facet_generate_guide_plugins_references");
# let _ = std::fs::remove_dir_all(&dir);
typescript::Installer::new("shared", &dir)
    .plugin(CurrentPresence {
        app: QualifiedTypeName::root("App".to_string()),
    })
    .generate(&registry)?;

let root = std::fs::read_to_string(dir.join("shared.ts"))?;
assert!(root.contains(r#"import * as Kit from "./kit";"#));
assert!(root.contains("export type CurrentPresence = Kit.Presence;"));
# std::fs::remove_dir_all(&dir)?;
# }
# Ok(())
# }
```

## Declaring the formats you use

The generators declare some items in a module only for the formats that the types of the
module use:

| Language | Items for a format |
|---|---|
| TypeScript | the type aliases (`type uint64 = bigint;`, `type Optional<T> = T \| null;`) and the `BincodePlugin` functions (`serializeOption`) |
| Kotlin | the `BigInteger` and `UUID` imports, the `BincodePlugin` imports and items (`Tuple4`, `serializeOptionOf`), and the `JsonPlugin` imports and serializers (`ListSerializer`, the `UUID` serializer) |
| Swift | the `Foundation` import for a `UUID`, the `BincodePlugin` functions (`serializeOption`) and the `JsonPlugin` adapter for a `char` |
| C# | the `BincodePlugin` static classes for a `char` and a `Uuid` (`CharSerde`, `UuidSerde`) |

If your code uses a format that no type of the module uses, these items are missing. Then the
code does not compile. For example, a plugin can serialize an `Option<u64>` with
[`bincode::typescript::serialize_value`](crate::generation::bincode::typescript::serialize_value).
That code needs `Optional`, `uint64` and `serializeOption`. Return such formats from
[`references`](crate::generation::plugin::EmitterPlugin::references). The
generator then treats each format as if a type of the module had a field of that format.

The checks of the generator also read each format as the format of a field of the module. So
the items that the format adds take part in the checks for two names that are the same. If the
target language cannot declare a format, generation fails with an error that names the plugin
and the module. Examples are a Kotlin tuple with more elements than the serde runtime has, a C#
`Option<Option<T>>`, and a Swift set whose element type is not `Hashable`.

Return each format in registry spelling, as `format_of` gives it. Each type name in a format is
a reference that the module makes, as in
[Declaring the types you reference](#declaring-the-types-you-reference). So the name must be a
type in the registry.

Before your code renders or serializes a format, requalify a copy of the format. Use the
`requalify_format` function of the target language, for example
[`typescript::requalify_format`](crate::generation::typescript::requalify_format) (see
[Naming references correctly](#naming-references-correctly)).

We recommend that one function gives the formats to both the hook and the code that uses them.
Then the two lists cannot differ. In the example below, `output()` is that function.

This plugin serializes an `Option<u64>` in the module that generates `App`. No type of that
module uses an option:

**Rust**
```rust
use facet::Facet;
# #[cfg(feature = "typescript")]
use facet_generate::{
    generation::{
        CodeGeneratorConfig, GenerationError,
        bincode::{self, BincodePlugin},
        code::{Code, code},
        plugin::{EmitterPlugin, Item, ModuleView},
        typescript::{self, TypeScript},
    },
    reflection::{
        RegistryBuilder,
        format::{Format, QualifiedTypeName},
    },
};

#[derive(Facet)]
struct App {
    flag: bool,
}

# #[cfg(feature = "typescript")]
fn output() -> Format {
    Format::Option(Box::new(Format::U64))
}

# #[cfg(feature = "typescript")]
#[derive(Debug)]
struct WritesOutput {
    app: QualifiedTypeName,
}

# #[cfg(feature = "typescript")]
impl EmitterPlugin<TypeScript> for WritesOutput {
    fn module_of(&self) -> Option<&QualifiedTypeName> {
        Some(&self.app)
    }

    fn references(&self, _config: &CodeGeneratorConfig) -> Vec<Format> {
        vec![output()]
    }

    fn module_items(&self, module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        let config = module.config();
        let mut format = output();
        typescript::requalify_format(config, &mut format);
        let ty = typescript::code::render_type(&format, config);
        let serialize = bincode::typescript::serialize_value(&code! { value }, &format, config);
        let function = code! {
            export function serializeOutput(value: $ty, serializer: Serializer): void {
                $serialize
            }
        };
        Ok(vec![Item::function("serializeOutput", function)])
    }
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
# #[cfg(feature = "typescript")]
# {
let registry = RegistryBuilder::new().add_type::<App>()?.build()?;

let dir = std::env::temp_dir().join("facet_generate_guide_plugins_formats");
# let _ = std::fs::remove_dir_all(&dir);
typescript::Installer::new("shared", &dir)
    .plugin(BincodePlugin)
    .plugin(WritesOutput {
        app: QualifiedTypeName::root("App".to_string()),
    })
    .generate(&registry)?;

let root = std::fs::read_to_string(dir.join("shared.ts"))?;
assert!(root.contains("type Optional<T> = T | null;"));
assert!(root.contains("type uint64 = bigint;"));
assert!(root.contains("function serializeOption<T>("));
# std::fs::remove_dir_all(&dir)?;
# }
# Ok(())
# }
```

## A worked example

This plugin gives every struct a constant holding its type name — `static readonly typeName`
in TypeScript, `const val TYPE_NAME` in a companion object in Kotlin — using only the public API.
It makes the body in `type_body` with [`code!`](#writing-code-with-code). It returns an empty `Code`
for an enum and, in Kotlin, for the class of an enum's variant. So the Kotlin emitter does not
write a `{ }` block for that class.

**Rust**
```rust
use std::sync::Arc;

use facet::Facet;
# #[cfg(all(feature = "kotlin", feature = "typescript"))]
use facet_generate::{
    generation::{
        CodeGeneratorConfig,
        code::{Code, code},
        kotlin::{self, Kotlin, KotlinCodeGenerator},
        plugin::{EmitContext, EmitterPlugin},
        typescript::{self, TypeScript, TypeScriptCodeGenerator},
    },
    reflection::{RegistryBuilder, format::ContainerFormat},
};

/// Gives every struct a constant holding its type name.
#[derive(Debug)]
struct TypeNamePlugin;

# #[cfg(all(feature = "kotlin", feature = "typescript"))]
impl TypeNamePlugin {
    /// A top-level struct: not an enum, and not the class of an enum's variant (Kotlin).
    fn applies(ctx: &EmitContext) -> bool {
        !ctx.is_variant() && matches!(ctx.container.format, ContainerFormat::Struct(..))
    }
}

# #[cfg(all(feature = "kotlin", feature = "typescript"))]
impl EmitterPlugin<TypeScript> for TypeNamePlugin {
    fn type_body(&self, ctx: &EmitContext) -> Code {
        if !Self::applies(ctx) {
            return Code::default();
        }
        let name = typescript::code::string_literal(ctx.name());
        // The blank line comes after the constructor.
        code! {

            static readonly typeName = $name;
        }
    }
}

# #[cfg(all(feature = "kotlin", feature = "typescript"))]
impl EmitterPlugin<Kotlin> for TypeNamePlugin {
    fn type_body(&self, ctx: &EmitContext) -> Code {
        if !Self::applies(ctx) {
            return Code::default();
        }
        let name = kotlin::code::string_literal(ctx.name());
        code! {
            companion object {
                const val TYPE_NAME = $name
            }
        }
    }
}

#[derive(Facet)]
struct Point {
    x: i32,
    y: i32,
}

#[derive(Facet)]
#[repr(C)]
#[allow(dead_code)]
enum Shape {
    Dot(Point),
    Empty,
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
# #[cfg(all(feature = "kotlin", feature = "typescript"))]
# {
let registry = RegistryBuilder::new().add_type::<Shape>()?.build()?;

let config = CodeGeneratorConfig::new("shapes".to_string());
let mut out = Vec::new();
TypeScriptCodeGenerator::new(&config)
    .with_plugins(vec![Arc::new(TypeNamePlugin)])
    .output(&mut out, &registry)?;
let typescript = String::from_utf8(out)?;

assert!(typescript.contains(
    r#"export class Point {
    constructor (public x: int32, public y: int32) {
    }

    static readonly typeName = "Point";
}"#
));

let config = CodeGeneratorConfig::new("com.example.shapes".to_string());
let mut out = Vec::new();
KotlinCodeGenerator::new(&config)
    .with_plugins(vec![Arc::new(TypeNamePlugin)])
    .output(&mut out, &registry)?;
let kotlin = String::from_utf8(out)?;

assert!(kotlin.contains(
    r#"data class Point(
    val x: Int,
    val y: Int,
) {
    companion object {
        const val TYPE_NAME = "Point"
    }
}"#
));
// The enum and its variant classes are left alone.
assert_eq!(kotlin.matches("TYPE_NAME").count(), 1);
# }
# Ok(())
# }
```

For Swift the implementation is the TypeScript one with `public static let typeName = "…"`. For C#
it is the Kotlin one with a `public const string TypeName = "…";`. To attach the plugin to a whole
package, pass it to each language's installer
with `.plugin(TypeNamePlugin)`.

## Testing a plugin

Two checks catch most mistakes: a snapshot of what the plugin writes, and a build of the
generated code with the real compiler.

- **Snapshot the generated module.** Run the generator into a buffer, as the worked example
  does, and compare the result with [`insta`](https://docs.rs/insta) or
  [`expect_test`](https://docs.rs/expect_test). Going through the generator means the formats in
  `EmitContext` are respelled exactly as in real use. To snapshot one hook on its own, build an
  `EmitContext` with [`EmitContext::top_level`](crate::generation::plugin::EmitContext::top_level)
  and call the hook directly. To read the text of a `Code`, call
  [`Code::as_str`](crate::generation::code::Code::as_str). First respell the config and the registry as the generator does: the
  config's enum sets with
  [`Requalify::requalify_enums`](crate::generation::plugin::Requalify::requalify_enums)
  (for example `Swift::requalify_enums`), and each type
  reference in the registry with `requalify`. The
  [`Requalify`](crate::generation::plugin::Requalify) trait has an example that does both,
  generically over the language.
- **Build what you generate.** Install into a temporary directory with the language's
  installer, then run the compiler over it: `swift build`, `gradle build`, `dotnet build` or
  `deno check`. This crate's own compilation tests do it, in `tests/swift_generation.rs`,
  `tests/kotlin_generation.rs`, `tests/csharp_generation.rs` and
  `tests/typescript_generation.rs`; `test_that_swift_code_naming_a_plugin_s_referenced_type_compiles`
  in the first is a test of a plugin's `references` and `module_items` in exactly this
  shape.

The [contributing guide](crate::guide::contributing) describes how the crate's own tests are
layered.

## Examples to read

- The in-tree plugins, one file per language:
  [`bincode`](crate::generation::bincode) (`src/generation/bincode/*.rs`) and
  [`json`](crate::generation::json) (`src/generation/json/*.rs`). Between them they use nearly
  every hook, including `runtime_files`, `manifest_dependencies`, `field_annotations` and
  `enum_variant_annotations`.
- Crux's
  [plugins](https://github.com/redbadger/crux/tree/master/crux_core/src/type_generation/facet/plugins),
  which generate the shell side of a Crux app in all four languages. They write mostly
  through `module_items` (C# uses `type_body` for a property that has to be inside a record), use
  `references` and `target_dependencies`, and respell names generically over the language.
