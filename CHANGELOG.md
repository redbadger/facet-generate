# Changelog

All notable changes to this project will be documented in this file.

## [0.24.0] - unreleased

### 💥 Breaking Changes

- **`ContainerFormat::Enum` holds an `EnumFormat`.** The variant was a tuple of the variants, the tagging and the doc comment. It now holds the public struct `EnumFormat`, with the fields `variants`, `tagging` and `doc`, so code can keep the format of an enum as a value. Replace `ContainerFormat::Enum(variants, tagging, doc)` with `ContainerFormat::Enum(EnumFormat { variants, tagging, doc })`. The serialized form of a registry and the generated code do not change. The `Debug` output of an enum format does [#455](https://github.com/redbadger/facet-generate/issues/455)
- **Kotlin: only the Bincode plugin writes the `buildList` functions.** These functions are a fallback for Kotlin versions before 1.6, and only the code from `BincodePlugin` calls them. Before, they were written into every module with a fixed-size array, and now they are not written with `JsonPlugin` or without a plugin. If your own code calls the generated `buildList`, use the function of the Kotlin standard library. The output with `BincodePlugin` still has them [#435](https://github.com/redbadger/facet-generate/issues/435)
- **Swift: each generated type is `Sendable`.** Each generated struct and enum now declares `Sendable`, after `Hashable` and `Equatable`. So a generated value can cross an isolation boundary in the Swift 6 language mode. If your own code has an extension such as `extension Point: @unchecked Sendable {}`, delete it. It still compiles, but Swift gives a warning about a redundant conformance. A type from an external package is assumed to be `Sendable`, so generate that package again too. This also applies to the output without a plugin (see the next entry) [#120](https://github.com/redbadger/facet-generate/issues/120)
- **Swift: the conformances of a type do not depend on a plugin.** Without a plugin, each generated struct and enum now declares `Hashable` and `Equatable` where it can, and `Sendable`, as it does with a plugin. Where Swift cannot synthesize `==`, for example for a struct with a tuple field, the generated code contains it. So a struct or an enum can be a map key or a set element without a plugin. If your own code declares `Hashable` or `Equatable` for a type that you generate without a plugin, delete that conformance. In the same module, a second conformance does not compile. In another module, Swift gives a warning. Also delete your own `==` for a type if the generated code now contains one. If an external package was generated without a plugin, generate that package again too [#237](https://github.com/redbadger/facet-generate/issues/237)
- **Swift: a recursive struct does not need the runtime.** A struct that holds itself by value, directly or through other structs, needs a member on the heap. Before, such a member had the `@Indirect` property wrapper from the runtime, and only with a plugin. So without a plugin, a recursive struct did not compile. Now the generated struct stores the member in a private `indirect enum`, with and without a plugin, and the public property is computed. Code that reads, changes, compares or hashes the value does not change, and the Bincode and JSON formats do not change. If your own code has an initializer that sets such a property, in an extension or from a custom plugin, call `self.init(...)` with all the members instead. The runtime does not have `Indirect.swift`, so if your own code uses `Serde.Indirect`, copy that type into your code. The installer does not delete the file from an earlier version, so delete `Sources/Serde/Indirect.swift` if it is in your output. If you generate the runtime as a package of its own, generate the packages that use it again too, because their earlier code needs `Indirect`. A type can now have the name `Indirect`. In a custom plugin, `EmitContext::is_indirect` has the same meaning [#237](https://github.com/redbadger/facet-generate/issues/237)
- **Swift: the generated package requires Swift 6.** The `Package.swift` from the installer now declares `swift-tools-version: 6.0`. Before, it declared 5.8. These things are different [#487](https://github.com/redbadger/facet-generate/issues/487):
  - You need Swift 6.0 (Xcode 16) or later to build the package, with or without a plugin. If you use `package_manifest(false)`, you need it too.
  - The generated package builds in the Swift 6 language mode. This applies only to its own targets. An app or a package that depends on it keeps its language mode, which can be Swift 5.
  - If a custom plugin writes Swift code, that code must compile in the Swift 6 language mode. For example, a stored `static var` is now an error.
  - If a type from an external package is not `Sendable`, the generated package does not compile. Declare `Sendable` in that package, or generate it again. The external package can keep a lower tools version
- **Swift: a 128-bit integer is an `Int128` or a `UInt128` of the standard library.** Before, the runtime had its own types with these names, which held only a `high` and a `low` half. Now a generated field supports arithmetic, literals and comparison. The Bincode and JSON formats do not change. These things are different [#487](https://github.com/redbadger/facet-generate/issues/487):
  - If a type has an `i128` or `u128` field, the package needs macOS 15, iOS 18, watchOS 11, tvOS 18 or visionOS 2. Set the versions with `platforms`, for example `.platforms(&[".iOS(.v18)".to_string()])`. Without a plugin this was already necessary. A package without a 128-bit field keeps its deployment targets.
  - Delete `Sources/Serde/Int128.swift` and `Sources/Serde/UInt128.swift` if they are in your output. The installer does not delete them. They hide the types of the standard library, so the runtime does not compile while one of them is there.
  - The types do not have `init(high:low:)`, `high` and `low` any more. Replace `Int128(high: high, low: low)` with `Int128(high) << 64 | Int128(low)`. Replace `value.high` with `Int64(truncatingIfNeeded: value >> 64)`, or with `UInt64(truncatingIfNeeded: value >> 64)` for a `UInt128`. Replace `value.low` with `UInt64(truncatingIfNeeded: value)`. If your own code names `Serde.Int128` or `Serde.UInt128`, delete the `Serde.` part.
  - If you generate the runtime as a package of its own, generate that package and the packages that use it again.
  - A type can now have the name `Int128` or `UInt128`. Before, the generator rejected these names.
  - The JSON decoder now rejects each number that is too large for a `UInt128`. Before, it read `340282366920938463463374607431768211456`, which is the maximum plus 1, as a different number. It also rejects a very large integer that is written with a fraction and an exponent, such as `3.40282366920938463463374607431768211455e38`. `serde_json` does not write or read an integer in that form. As before, `12.0` and `1e3` are read as integers
- **`EmitterPlugin::references` replaces `referenced_types` and `referenced_formats`.** `referenced_formats` could already declare everything that `referenced_types` could. The new hook has the signature and the effect of `referenced_formats`. The generator declares what each format needs, and adds the import and the target dependency of each type. If your plugin implements `referenced_formats`, rename the method. If it implements `referenced_types`, return each type from `references` as a `Format::TypeName`. If it implements both, return the two lists as one [#441](https://github.com/redbadger/facet-generate/issues/441)

  **Rust (before)**
  ```rust
  fn referenced_types(&self, _config: &CodeGeneratorConfig) -> Vec<QualifiedTypeName> {
      vec![presence()]
  }

  fn referenced_formats(&self, _config: &CodeGeneratorConfig) -> Vec<Format> {
      vec![Format::Option(Box::new(Format::U64))]
  }
  ```

  **Rust (after)**
  ```rust
  fn references(&self, _config: &CodeGeneratorConfig) -> Vec<Format> {
      vec![
          Format::TypeName(presence()),
          Format::Option(Box::new(Format::U64)),
      ]
  }
  ```

  As before, a type that is not in the registry is an error. The error now has the same text for a type and for a type in a format: "declares that module `shared` references `ROOT::Missing`". Before, the text for a format was "uses a format that references"
- **`type_body` and `type_body_preamble` of `EmitterPlugin` return a `Code`.** They do not get a writer any more, and they do not return an `io::Result`. Return the code that you wrote before, for example from `code!`. If there is nothing to write, return `Code::default()`. If your code needs a writer, call `Code::from_writer`. These hooks can't fail. If your plugin returned an error to reject a type, return it from the new hook `check`, which is called before anything is written. The code that `BincodePlugin` and `JsonPlugin` generate does not change [#441](https://github.com/redbadger/facet-generate/issues/441)

  **Rust (before)**
  ```rust
  fn type_body(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
      if ctx.is_variant() {
          return Ok(());
      }
      let name = kotlin::code::string_literal(ctx.name());
      code! { fun typeName(): String = $name }.write(w)
  }

  fn type_body_preamble(&self, w: &mut dyn IndentWrite, _ctx: &EmitContext) -> io::Result<()> {
      writeln!(w, "fun typeName(): String")
  }
  ```

  **Rust (after)**
  ```rust
  fn type_body(&self, ctx: &EmitContext) -> Code {
      if ctx.is_variant() {
          return Code::default();
      }
      let name = kotlin::code::string_literal(ctx.name());
      code! { fun typeName(): String = $name }
  }

  fn type_body_preamble(&self, _ctx: &EmitContext) -> Code {
      code! { fun typeName(): String }
  }
  ```

- **`EmitterPlugin::has_type_body` is removed.** The emitter now calls `type_body` on every plugin, and reads what it returns. Delete your `has_type_body`. If it returned `false` for a type, and your `type_body` does not check that type, move the check into `type_body`. These things are different [#239](https://github.com/redbadger/facet-generate/issues/239) [#441](https://github.com/redbadger/facet-generate/issues/441):
  - Kotlin and C#: if a plugin returns a body for a struct, the emitter writes it. Before, a `data class`, a `data object`, a `partial class` and a unit `sealed record` did not get the body if no plugin returned `true` from `has_type_body`.
  - Kotlin and C#: if no plugin returns a body, the emitter does not write an empty `{ }` block for a `data class`, a `data object` or a unit `sealed record`. Before, it wrote one if a plugin returned `true` and wrote nothing.
  - C#: in the `abstract record` of an enum with data, a blank line comes before the output of every plugin. Before, it came only before the output of a plugin that returned `true`. If your plugin starts its output with a blank line for that reason, delete that line.

  **Rust (before)**
  ```rust
  fn has_type_body(&self, ctx: &EmitContext) -> bool {
      !ctx.is_variant()
  }

  fn type_body(&self, w: &mut dyn IndentWrite, _ctx: &EmitContext) -> io::Result<()> {
      writeln!(w, "fun isGenerated(): Boolean = true")
  }
  ```

  **Rust (after)**
  ```rust
  fn type_body(&self, ctx: &EmitContext) -> Code {
      if ctx.is_variant() {
          return Code::default();
      }
      code! { fun isGenerated(): Boolean = true }
  }
  ```

- **The hooks of `EmitterPlugin` for annotations and conformances return `Vec<Code>`.** These are `type_annotations`, `type_conformances`, `field_annotations` and `enum_variant_annotations`. Before, they returned `Vec<String>`. Make each value with `code!`, or change a `String` with `Code::raw`. An empty value is ignored, as before. This now applies to `type_conformances` too. Before, an empty string left an extra comma in the declaration [#441](https://github.com/redbadger/facet-generate/issues/441)

  **Rust (before)**
  ```rust
  fn type_annotations(&self, ctx: &EmitContext) -> Vec<String> {
      vec![format!("@SerialName(\"{}\")", ctx.name())]
  }

  fn type_conformances(&self, _ctx: &EmitContext) -> Vec<String> {
      vec!["Codable".to_string()]
  }

  fn field_annotations(&self, field: &Named<Format>, _ctx: &EmitContext) -> Vec<String> {
      vec![format!("@SerialName(\"{}\")", field.name)]
  }

  fn enum_variant_annotations(&self, ctx: &EmitContext) -> Vec<String> {
      vec![format!("@SerialName(\"{}\")", ctx.name())]
  }
  ```

  **Rust (after)**
  ```rust
  fn type_annotations(&self, ctx: &EmitContext) -> Vec<Code> {
      let name = kotlin::code::string_literal(ctx.name());
      vec![code! { @SerialName($name) }]
  }

  fn type_conformances(&self, _ctx: &EmitContext) -> Vec<Code> {
      vec![code! { Codable }]
  }

  fn field_annotations(&self, field: &Named<Format>, _ctx: &EmitContext) -> Vec<Code> {
      let name = kotlin::code::string_literal(&field.name);
      vec![code! { @SerialName($name) }]
  }

  fn enum_variant_annotations(&self, ctx: &EmitContext) -> Vec<Code> {
      let name = kotlin::code::string_literal(ctx.name());
      vec![code! { @SerialName($name) }]
  }
  ```

- **`EmitterPlugin` has a new method, `name`.** An error message now refers to a plugin by this name, and not by its `Debug` output, which can be long. The default is the last segment of the Rust type without its type arguments, so you do not have to implement it. For `BincodePlugin` and `JsonPlugin` the messages do not change. If a message must tell `Foo<A>` and `Foo<B>` apart, override `name`. If your code calls a method `name` of another trait on a plugin, the call can now be ambiguous. Write `OtherTrait::name(&plugin)` instead [#441](https://github.com/redbadger/facet-generate/issues/441)

  **Rust**
  ```rust
  fn name(&self) -> &str {
      "Foo<A>"
  }
  ```

- **`EmitterPlugin::module_items` replaces `module_footer`.** A plugin now returns each declaration with its name, as an `Item`. The plugins make the items after the registry of every module passes its checks, and before anything is written. So an error from a plugin leaves the output directory as it was, and does not hide an error of the registry. The generator also finds two declarations with the same name. To change your plugin, note these things [#441](https://github.com/redbadger/facet-generate/issues/441):
  - Return one item for each declaration. Delete `module_declarations`, because the generator gets the names from the items.
  - Delete the blank line at the start of the code. The generator writes one before each item.
  - If the code has a statement that declares nothing, put the statement in the item that it uses.
  - The error type is `GenerationError`, and not `io::Error`. To reject the input, return `GenerationError::Invalid` with a message. An installer returns the same error. A `?` still converts an `io::Error`.

  **Rust (before)**
  ```rust
  fn module_footer(&self, w: &mut dyn IndentWrite, _config: &CodeGeneratorConfig) -> io::Result<()> {
      writeln!(w)?;
      writeln!(w, "public protocol CoreBridge {{}}")
  }

  fn module_declarations(&self, _config: &CodeGeneratorConfig) -> Vec<String> {
      vec!["CoreBridge".to_string()]
  }
  ```

  **Rust (after)**
  ```rust
  fn module_items(&self, _module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
      let bridge = code! { public protocol CoreBridge {} };
      Ok(vec![Item::interface("CoreBridge", bridge)])
  }
  ```

- **`EmitterPlugin::type_items` replaces `after_type`.** A plugin now returns each declaration beside a type with its name, as an `Item`. The hook is called for the same types, in the same order and with the same context. It is called after the registry of every module passes its checks, and before anything is written. So an installer's `check` finds an error from it, and the names of the items are checked. An error gives the type to which the item belongs. The error type is `GenerationError`, as for `module_items`. These things are different [#441](https://github.com/redbadger/facet-generate/issues/441) [#438](https://github.com/redbadger/facet-generate/issues/438):
  - Return one item for each declaration. Delete `module_declarations`, because the generator gets the names from the items.
  - Delete the blank line at the start of the code. The generator writes one before each item.
  - If two names in a module are the same, the generator returns an error. To add members to a generated type, for example with a C# `partial class`, use `Item::extension`.
  - Only a generator writes the items. `Container::write`, from the `Emitter` trait, writes only the type. If you call it directly, you do not get the declarations beside the type, such as `serializeColor` in TypeScript or `ColorBincode` in C#. Use the `output` function of a generator.
  - Kotlin: the generator leaves out an import that would hide a class or an interface from `type_items`.

  **Rust (before)**
  ```rust
  fn after_type(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
      let name = csharp::type_name(ctx.name());
      writeln!(w)?;
      writeln!(w, "public static class {name}Codec {{ }}")
  }

  fn module_declarations(&self, config: &CodeGeneratorConfig) -> Vec<String> {
      config
          .registry_type_names()
          .iter()
          .filter(|name| config.generates(name))
          .map(|name| format!("{}Codec", csharp::type_name(&name.name)))
          .collect()
  }
  ```

  **Rust (after)**
  ```rust
  fn type_items(&self, ctx: &EmitContext) -> Result<Vec<Item>, GenerationError> {
      let ty = csharp::code::type_name(ctx.name());
      let codec = code! { $(ty)Codec };
      let code = code! { public static class $codec { } };
      Ok(vec![Item::class(codec.as_str(), code)])
  }
  ```

- **`EmitterPlugin::module_items` also replaces `module_helpers` and `module_declarations`.** A plugin now returns an alias or a function that the code of the types needs as an `Item` too. So the generator has the name of each declaration, and a plugin does not list the names. These things are different [#441](https://github.com/redbadger/facet-generate/issues/441):
  - The items come at the end of the module, after the types. So the functions, classes and aliases from `BincodePlugin` and `JsonPlugin` move from the start of a module to its end. Their content does not change. They are now in the same order in each language, which is the order of the formats in `Feature`.
  - TypeScript: do not read a `const` of a plugin while the module loads, for example in a static property. The constant is now after the classes, so JavaScript throws a `ReferenceError`.
  - The generator now compares the name of each class, interface and alias of a plugin with the types of the module and with the other items. If two are the same, it returns an error. In TypeScript, it compares functions and constants too. In Swift and Kotlin, it compares each constant with the types and with the other constants. It does not compare functions there, because two functions can have the same name. Before, Kotlin and C# compared only the names in `module_declarations`, and Swift did not have the check.
  - For a Kotlin extension function, use `Item::extension` with the name of the type that it extends. For a type alias, use `Item::type_alias`. For a constant, use `Item::constant`.
  - C#: give the name of a generic class without its type parameters, for example `Box` for `Box<T>`. The generator reads their number from the code. So do not write ``Box`1``.
  - Only a generator writes the items. `Module::write`, from the `Emitter` trait, writes only the header of the module.

  **Rust (before)**
  ```rust
  fn module_helpers(&self, w: &mut dyn IndentWrite, config: &CodeGeneratorConfig) -> io::Result<()> {
      if config.has_feature(Feature::Uuid) {
          writeln!(w, "typealias Id = java.util.UUID")?;
          writeln!(w)?;
          writeln!(w, "fun List<Id>.join(): String = joinToString()")?;
      }
      Ok(())
  }

  fn module_declarations(&self, config: &CodeGeneratorConfig) -> Vec<String> {
      if config.has_feature(Feature::Uuid) {
          vec!["Id".to_string()]
      } else {
          vec![]
      }
  }
  ```

  **Rust (after)**
  ```rust
  fn module_items(&self, module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
      if !module.config().has_feature(Feature::Uuid) {
          return Ok(vec![]);
      }
      let alias = code! { typealias Id = java.util.UUID };
      let join = code! { fun List<Id>.join(): String = joinToString() };
      Ok(vec![
          Item::type_alias("Id", alias),
          Item::extension("List", join),
      ])
  }
  ```

- **C# and TypeScript: the error for a name that a plugin declares has a new text.** It is now the same in all four languages. If your tests compare the text, change them [#441](https://github.com/redbadger/facet-generate/issues/441)

  **Error message (before)**
  ```text
  C#: type `ColorBincode` in the root namespace and the class `ColorBincode` that `BincodePlugin` writes for the type `Color` in the root namespace would both be `ColorBincode`; rename one of them with #[facet(rename = "...")]
  ```

  **Error message (after)**
  ```text
  C#: type `ColorBincode` in the root namespace has the same name as `ColorBincode`, which `BincodePlugin` declares for type `Color` in the root namespace. Rename one of the types with `#[facet(rename = "...")]`
  ```

- **`Item::in_own_file` replaces `companion_files` and `CompanionFile`.** The `companion_files` methods of `SwiftCodeGenerator`, `KotlinCodeGenerator` and `CSharpCodeGenerator` are gone too. Only an installer writes the files, and `output` returns an error for an item in its own file. These things are different [#441](https://github.com/redbadger/facet-generate/issues/441):
  - The name of the file is the name of the item. You cannot choose another name. Items with the same name, such as a class and an extension of it, share one file.
  - Two plugins cannot both write a file for the same class. Before, the second file was ignored. Now this is an error, and so is a file with the name of the module's file.
  - Kotlin: give the imports to `in_own_file`. The generator does not read `import` lines from the code any more.
  - TypeScript: an item in its own file is an error. Before, `companion_files` was ignored.

  **Rust (before)**
  ```rust
  fn companion_files(&self, _config: &CodeGeneratorConfig) -> Vec<CompanionFile> {
      vec![CompanionFile::new(
          "FfiBridge.kt",
          vec!["import com.example.shared.CoreFfi".to_string()],
          "class FfiBridge(private val ffi: CoreFfi = CoreFfi())",
      )]
  }
  ```

  **Rust (after)**
  ```rust
  fn module_items(&self, _module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
      let bridge = code! { class FfiBridge(private val ffi: CoreFfi = CoreFfi()) };
      Ok(vec![
          Item::class("FfiBridge", bridge).in_own_file(["import com.example.shared.CoreFfi"]),
      ])
  }
  ```

- **`serialize_value` replaces `write_serialize_value`.** It is a function of `generation::bincode::{swift, kotlin, typescript, csharp}`. It returns the same statements as a `Code`, and a hole of `code!` can insert them. So a plugin does not need `Code::from_writer` for them, and there is no error to handle. The generated code does not change [#481](https://github.com/redbadger/facet-generate/issues/481)

  **Rust (before)**
  ```rust
  let serialize = Code::from_writer(|w| {
      bincode::typescript::write_serialize_value(w, "value", &format, config)
  })?;
  ```

  **Rust (after)**
  ```rust
  let serialize = bincode::typescript::serialize_value(&code! { value }, &format, config);
  ```

- **Each function for names, types and doc comments exists one time, in the `code` module of its language.** Before, most of them existed two times: one that returned a `String` or a `Cow<str>`, and one in the `code` module that returned a `Code`. The first one is removed. The `code` functions return the same text, and the generated code does not change. To get the text of a `Code`, call `as_str()` or `into_string()` [#481](https://github.com/redbadger/facet-generate/issues/481)

  | Language | Before | After |
  |---|---|---|
  | Swift | `swift::case_name` | `swift::code::case_name` |
  | Swift | `swift::escape_identifier` | `swift::code::escape_identifier` |
  | Swift | `swift::field_name` | `swift::code::field_name` |
  | Swift | `swift::render_type` | `swift::code::render_type` |
  | Swift | `swift::write_doc` | `swift::code::doc` |
  | Kotlin | `kotlin::enum_constant_name` | `kotlin::code::enum_constant_name` |
  | Kotlin | `kotlin::escape_identifier` | `kotlin::code::escape_identifier` |
  | Kotlin | `kotlin::field_name` | `kotlin::code::field_name` |
  | Kotlin | `kotlin::nested_variant_class_name` | `kotlin::code::variant_class_name` |
  | Kotlin | `kotlin::variant_class_name` | `kotlin::code::variant_class_name` |
  | Kotlin | `kotlin::render_type` | `kotlin::code::render_type` |
  | Kotlin | `kotlin::write_doc` | `kotlin::code::doc` |
  | C# | `csharp::type_name` | `csharp::code::type_name` |
  | C# | `csharp::namespace_name` | `csharp::code::namespace_name` |
  | C# | `csharp::variant_record_name` | `csharp::code::variant_record_name` |
  | C# | `csharp::variant_property_name` | `csharp::code::variant_property_name` |
  | C# | `csharp::escape_identifier` | `csharp::code::escape_identifier` |
  | C# | `csharp::render_type` | `csharp::code::render_type` |
  | C# | `csharp::write_doc` | `csharp::code::doc` |
  | TypeScript | `typescript::param_name` | `typescript::code::param_name` |
  | TypeScript | `typescript::render_type` | `typescript::code::render_type` |
  | TypeScript | `typescript::write_doc` | `typescript::code::doc` |

  Two functions have a different signature:
  - `doc` does not get a writer. It returns the comment, and a hole of `code!` inserts it. If the doc has no text, the result is empty.
  - `kotlin::code::variant_class_name` gets the name of the enum and the name of the variant, as `kotlin::nested_variant_class_name` did. So if a variant has the name of its enum, the class name gets the underscore that the generated code has. The old `kotlin::variant_class_name` did not add it.

  **Rust (before)**
  ```rust
  let name = kotlin::field_name(&field.name);
  let ty = kotlin::render_type(&field.value, config);
  let code = Code::from_writer(|w| {
      kotlin::write_doc(w, field.doc.comments())?;
      writeln!(w, "val {name}: {ty}")
  })?;
  ```

  **Rust (after)**
  ```rust
  let doc = kotlin::code::doc(field.doc.comments());
  let name = kotlin::code::field_name(&field.name);
  let ty = kotlin::code::render_type(&field.value, config);
  let code = code! {
      $doc
      val $name: $ty
  };
  ```

- **Seven functions of `generation::indent` are removed.** These are `block`, `expr_block`, `lambda`, `indent`, `switch`, `case` and `default_case`. Write the code with `code!` instead. To write the result to an `IndentWrite`, call `Code::write`. `IndentWrite`, `IndentedWriter` and `IndentConfig` do not change [#506](https://github.com/redbadger/facet-generate/pull/506)

  **Rust (before)**
  ```rust
  write!(w, "fun serialize() ")?;
  indent::block(w, |w| writeln!(w, "serializer.serialize_u8(value)"))?;
  ```

  **Rust (after)**
  ```rust
  let function = code! {
      fun serialize() {
          serializer.serialize_u8(value)
      }
  };
  function.write(w)?;
  ```

- **C#: the runtime classes `BincodeHelpers` and `JsonHelpers` have new names.** `JsonHelpers` is now two classes: `JsonConverters` holds the converter for each Rust format, and `JsonSyntax` holds the functions that read and write the structure of JSON. The functions, the Bincode format and the JSON format do not change [#506](https://github.com/redbadger/facet-generate/pull/506)

  | Before | After |
  |---|---|
  | `BincodeHelpers` | `BincodeContainers` |
  | `JsonHelpers.Unit`, `Bool`, `I8` to `I128`, `U8` to `U128`, `F32`, `F64`, `Char`, `Str`, `Bytes`, `Uuid` | the same name in `JsonConverters` |
  | `JsonHelpers.Of`, `Option`, `OptionRef`, `List`, `Set`, `Array`, `Map`, `Tuple` | the same name in `JsonConverters` |
  | `JsonHelpers.Read`, `ReadKey`, `ReadUnit`, `WriteKey`, `WriteField` | the same name in `JsonSyntax` |
  | `JsonHelpers.StartObject`, `NextField`, `Required`, `StartArray`, `Element`, `EndArray` | the same name in `JsonSyntax` |

  - Delete `Facet/Runtime/Json/JsonHelpers.cs` and `Facet/Runtime/Bincode/BincodeHelpers.cs` if they are in your output. The installer does not delete them. `JsonEnum` is now in a file of its own, `JsonEnum.cs`, so the project does not compile while the old `JsonHelpers.cs` is there.
  - If your own code uses one of the old classes, change the name.
  - If you generate the runtime as a package of its own, generate that package and the packages that use it again.
  - A type or a variant can't have the name `BincodeContainers`, because it collides with the runtime class. Change the name with `#[facet(rename = "...")]`. A type can now have the name `BincodeHelpers`

- **The `output` function of each generator returns a `GenerationError`.** These are the `output` functions of `SwiftCodeGenerator`, `KotlinCodeGenerator`, `TypeScriptCodeGenerator` and `CSharpCodeGenerator`. Before, they returned an `io::Error`, so a caller had to read its kind to find an input that can't be generated. Now they return the same errors as an installer: `GenerationError::Invalid` for such an input, and `GenerationError::Io` for an error from the writer. The messages do not change. If your function returns an `io::Result`, change its error type. A `match` on `e.kind()` becomes a `match` on the variant [#507](https://github.com/redbadger/facet-generate/pull/507)

  **Rust (before)**
  ```rust
  match generator.output(&mut out, &registry) {
      Err(e) if e.kind() == io::ErrorKind::InvalidInput => eprintln!("bad input: {e}"),
      Err(e) => eprintln!("write failed: {e}"),
      Ok(()) => {}
  }
  ```

  **Rust (after)**
  ```rust
  match generator.output(&mut out, &registry) {
      Err(GenerationError::Invalid(message)) => eprintln!("bad input: {message}"),
      Err(e) => eprintln!("write failed: {e}"),
      Ok(()) => {}
  }
  ```

### 🚀 Features

- **A plugin can add declarations as items.** Return them from the new hooks `EmitterPlugin::type_items`, for a declaration that belongs to one type, and `EmitterPlugin::module_items`. An `Item` holds the name of a class, an interface, a function or an extension, and its code. The generator compares the name with the names of the types, of the other items and of the imports. If two names are the same, it returns an error before it writes anything. `Item::origin` adds to that error why the plugin declares the item. `module_items` gets a `ModuleView`, which has the config and the types of the module [#441](https://github.com/redbadger/facet-generate/issues/441)
- **A plugin can belong to the module of one type.** Return that type from the new hook `EmitterPlugin::module_of`. The hooks for a module and for a type are then called only in the module that generates the type, so the plugin does not have to call `config.generates`. The hooks for the package (`runtime_files`, `runtime_declarations` and `manifest_dependencies`) are still called. If the type is not in the registry, or if an external package supplies it, the installer returns an error before it writes anything. The default is `None`, so a plugin without this hook works as before. If your code calls a method `module_of` of another trait on a plugin, the call can now be ambiguous. Write `OtherTrait::module_of(&plugin)` instead [#441](https://github.com/redbadger/facet-generate/issues/441)

  **Rust**
  ```rust
  fn module_of(&self) -> Option<&QualifiedTypeName> {
      Some(&self.effect)
  }
  ```

- **A plugin can reject its input.** Implement the new hook `EmitterPlugin::check`, which gets a `ModuleView` and is called one time for each module. It is called after the registry of every module passes the checks of the generator, and before any plugin makes its items. If it returns an error, the installer returns that error and does not write anything. The default accepts every module, so a plugin without this hook works as before. If your code calls a method `check` of another trait on a plugin, the call can now be ambiguous. Write `OtherTrait::check(&plugin)` instead [#433](https://github.com/redbadger/facet-generate/issues/433)

  **Rust**
  ```rust
  fn check(&self, module: &ModuleView) -> Result<(), GenerationError> {
      if module.registry().len() > 255 {
          return Err(GenerationError::Invalid("MyPlugin: a module can have 255 types".to_string()));
      }
      Ok(())
  }
  ```

- **Swift and Kotlin: the manifest has each entry of the plugins one time.** If two plugins return the same entry from `manifest_dependencies`, `Package.swift` and `build.gradle.kts` now have it one time, as the C# project and `package.json` already do. So you can add the same kind of plugin for each of two modules [#441](https://github.com/redbadger/facet-generate/issues/441)
- **Each installer has `check`.** It runs every check that `generate` runs before it writes, and does not write anything. Call it before you delete the output of an earlier run, so that you still have that output if a check fails. It also asks each plugin for its items, so it finds each error of a plugin. It does not find a file operation that fails [#441](https://github.com/redbadger/facet-generate/issues/441)
- **Each installer has `maybe_plugin`.** It takes an `Option`, and adds the plugin if there is one. So a plugin that depends on a condition does not break the chain of calls [#441](https://github.com/redbadger/facet-generate/issues/441)
- **A plugin can write its output with `code!`.** `generation::code` and the `code` module of each language are now in the docs, and they follow semver. The macro `code!` makes a `Code` value from bare code, so the source of a plugin looks like the code that it generates. A hole such as `$name` inserts only a `Code` or a number. Text that is not escaped is thus a compile error. The `code` modules make the names, string literals, types and doc comments of each language. Before, these modules were hidden, and any release could change them. If you already used them, note these changes [#481](https://github.com/redbadger/facet-generate/issues/481):
  - `Code::into_string` is new. It returns the text as a `String`.
  - A block without a hole can be a constant, as in `const SERIALIZER: Code = code! { serializer };`. Its text is made at compile time.
  - `Code` is `#[must_use]`, so Rust gives a warning if you make a block and do not write it.
  - Only `facet_generate` can implement `Insert` and `InsertList`. To insert a type of your own, make a `Code` from it

  **Rust**
  ```rust
  let name = kotlin::code::string_literal(ctx.name());
  let companion = code! {
      companion object {
          const val TYPE_NAME = $name
      }
  };
  ```

### 🐛 Bug Fixes

- **C#: only `JsonPlugin` has the JSON tuple limit.** `JsonPlugin` rejects a tuple of more than twelve elements. Before, the generator applied this limit for each plugin with `Facet.Runtime.Json.JsonConverters` in its `runtime_declarations`. A plugin of another author that declares this class now generates such a tuple. If your plugin calls the hooks of `JsonPlugin`, call its `check` too, or the limit does not apply [#433](https://github.com/redbadger/facet-generate/issues/433)
- **TypeScript: a type with the name `tuple`, `seq`, `optional`, `uuid` or `listTuple` generates.** Before, the generator compared the `UpperCamelCase` name, such as `Tuple`, with the names that the generated code uses, and returned an error. TypeScript types keep the name from the registry, so `tuple` and `Tuple` are different names [#441](https://github.com/redbadger/facet-generate/issues/441)
- **TypeScript: a plugin declaration with the name of an imported namespace is an error.** An example is a class `Kit` from a plugin in a module that has `import * as Kit from "./kit"`. Before, the generator wrote a module that did not type-check. A declaration with the name of an import of a plugin is an error too [#494](https://github.com/redbadger/facet-generate/issues/494)
- **C# and TypeScript: an import that two plugins return is written one time.** Before, the module had it two times. TypeScript rejects the second one, and C# gives a warning [#495](https://github.com/redbadger/facet-generate/issues/495)

## [0.23.5] - 2026-12-30

### 🐛 Bug Fixes

- **TypeScript: a property of an enum with the name `__proto__` keeps its value.** In an object literal, JavaScript reads `__proto__: value` as an instruction to set the prototype, and does not make a property. The generated code used this form for a tag or a content property with the name `__proto__`, and the JSON plugin also used it to read a field of an enum variant, so the value was lost. Now the key is `["__proto__"]`. The type declarations of an enum use the same key, and the type does not change. The output for every other name does not change [#470](https://github.com/redbadger/facet-generate/issues/470)

## [0.23.4] - 2026-12-30

### 🐛 Bug Fixes

- **The emitters treat the output of a plugin hook in the same way in each language.** The code that `BincodePlugin` and `JsonPlugin` generate does not change. These changes apply only to the output of a custom plugin. If the output of `EmitterPlugin::type_body` or `type_body_preamble` does not end with a newline, the emitter adds one. If the output has only whitespace, the emitter ignores it. Before, it could leave blank lines at the end of a type. If `type_body` or `type_body_preamble` returns an error, the emitter does not write any part of the type. Before, it wrote the lines that came before the error. Output of these two hooks that is not UTF-8 is now an error. An empty string from `type_annotations`, `field_annotations` or `enum_variant_annotations` is ignored. Before, it left a blank line or a space [#468](https://github.com/redbadger/facet-generate/pull/468)
- **Kotlin bincode: code that reads an empty tuple ends its line.** The generated code that reads an empty `Format::Tuple` did not end with a newline, so the code after it came on the same line. For a field, for an element of a tuple and for a key or a value of a map, the result did not compile. In an `Option`, a list or a set, it compiled, and only the layout changes. Reflection does not make an empty `Format::Tuple`, so this applies only to a registry that is made by hand [#471](https://github.com/redbadger/facet-generate/pull/471)

### ⚡ Performance

- **C#, Swift and TypeScript: a large module generates faster.** The generators of these languages compare the name of each builtin type that they write with the names of the types of the module. Each comparison read every type name, and C# and TypeScript also changed each one to `UpperCamelCase`. So the time grew with the square of the number of types. Now each comparison is a lookup in a set. The TypeScript check for two values with one name read every enum for each function of a plugin, and now it does a lookup too. For 800 types with the JSON plugin, C# took 3.3 s and now takes 18 ms. The output does not change [#469](https://github.com/redbadger/facet-generate/issues/469)
- **Kotlin, Swift and TypeScript: `render_type` does not clone the configuration.** `render_type` cloned the whole `CodeGeneratorConfig` on each call, and the configuration holds the name of every type in the registry. The JSON plugins and the TypeScript bincode plugin call it for the fields of each type, so the time grew with the square of the number of types. Now `render_type` borrows the configuration, as it already did in C#. This also applies to a plugin outside this crate that calls it. For 800 types with the JSON plugin, Kotlin took 90 ms and now takes 10 ms. The output does not change [#467](https://github.com/redbadger/facet-generate/issues/467)
- **All languages: the installers write a generated module through a buffer.** Each installer wrote each short piece of a generated module to the file with a system call of its own. For a large module, this took much longer than the generation of the code. Now the installer collects the pieces in a buffer. For 1600 types with the JSON plugin, an install took 0.4 s to 1.2 s, and now takes 24 ms to 41 ms. The output does not change [#473](https://github.com/redbadger/facet-generate/issues/473)

### ⚙️ Miscellaneous Tasks

- **`facet_generate` depends on a new crate, `facet-generate-macros`.** The emitters use its macro to write the generated code. The crate is a part of `facet_generate` and has no stable API, so do not use it on its own [#468](https://github.com/redbadger/facet-generate/pull/468)

## [0.23.3] - 2026-12-28

### 🚀 Features

- **An opaque field can have a proxy.** Reflection now generates a field with `#[facet(opaque, proxy = T)]` as `T`, and registers the types that `T` holds. Use it for a field that serde writes, but whose type does not implement `Facet`. Before, reflection ignored the proxy, so such a field was an error. The proxy works in each field position, also on the one field of a newtype struct or of a transparent wrapper. `T` must implement `Facet` and match what serde writes, because serde ignores the proxy. A proxy on a field without `opaque` has no effect, and neither does a proxy on a struct or an enum. The errors for an opaque field, `Error::OpaqueFieldNotSkipped` and the `Error::ReflectionError` for a newtype struct, now name this fix. Related to [#406](https://github.com/redbadger/facet-generate/issues/406) [#457](https://github.com/redbadger/facet-generate/pull/457)

### 🐛 Bug Fixes

- **Kotlin: a variant named like its enum compiles when the enum has data.** In `enum Effect { Effect(u32), Other(String) }`, the variant `Effect` became a class named `Effect` inside the `sealed interface Effect`, and `kotlinc` rejected it. The class now gets a trailing underscore, so it is `Effect.Effect_`, as in C#. The bincode and JSON code use the new name. The bincode variant index and the JSON tag (`"Effect"`) do not change. An enum whose variants are all unit variants does not change. Two variants that become the same class, such as `Effect` and `Effect_` in `enum Effect`, are rejected before anything is written. A plugin can get the name from the new `kotlin::nested_variant_class_name`. The output for every other enum does not change [#303](https://github.com/redbadger/facet-generate/issues/303)

## [0.23.2] - 2026-12-20

### 🚀 Features

- **`RegistryBuilder::pin_type_in` puts a type in a namespace without an attribute.** A pin has the same effect as `#[facet(fg::namespace = "...")]` on the type, so it wins over the namespace of each field or transparent wrapper that holds the type. Use it for a type that you cannot annotate, for example a type from another crate that one of your ROOT types holds in a field. A pin of a type such as `Vec<T>` or `Option<(A, B)>` applies to each struct or enum that it holds, as a field-level `fg::namespace` does. A pin to a different namespace than the type's own `fg::namespace` is `Error::TwoNamespaces`. So are a pin after a reach in a different namespace and two pins of one type to different namespaces. A pin on a type that doesn't hold a struct or an enum at all, such as `u32` or `Option<u32>`, is the new `Error::NothingToPin`. `format_of` names a pinned type in its pinned namespace before the builder reaches it [#456](https://github.com/redbadger/facet-generate/pull/456)

## [0.23.1] - 2026-12-14

### 🚀 Features

- **A plugin can declare the formats that its code uses in a module.** The emitters declare some items only for the formats that the types of a module use. Examples are the TypeScript type aliases (`Optional`, `uint64`), some imports and the `BincodePlugin` helpers (`serializeOption`, `serializeOptionOf`, `CharSerde`). A plugin could write code that used a format that no type of its module used. In that case, these items were missing, and the code did not compile. The new provided hook `EmitterPlugin::referenced_formats` returns such formats. In all four languages, the generator treats each format as if a type of the module had a field of that format. The checks of the generator read each format too. So a format that the language cannot declare gets an error that names the plugin and the module. Each type name in a format is a reference that the module makes, as if `referenced_types` gave it. By default the hook returns no formats, so the output of a plugin that does not use it does not change [#425](https://github.com/redbadger/facet-generate/issues/425)
- **`referenced_formats` replaces `referenced_types`.** A `Format::TypeName` in a format that `EmitterPlugin::referenced_formats` returns has the same effect as that name in the list that `referenced_types` returns. So a plugin can declare all of its references with `referenced_formats` alone. Version 0.24 removes `EmitterPlugin::referenced_types` [#441](https://github.com/redbadger/facet-generate/issues/441)
- **Swift: the library product lists each namespace target.** The library product of the generated `Package.swift` listed only the targets on which no other target depends. So a namespace target on which the root target depends was not in the product. An app could still `import` the module of that target, but only as a transitive dependency of the product. Now the product lists the root target and the target of each namespace, so each module that an app can import is in the product. External packages stay out of the product. The `Serde` target is in the product only when it is the only target, as before. An app gets more modules and loses none [#421](https://github.com/redbadger/facet-generate/issues/421)
- **A plugin can spell a C# or TypeScript name as the generated code does.** A plugin that refers to a generated C# type, or that imports from an external TypeScript package, had to copy the private naming rules of the emitter and the installer. The new free functions `csharp::type_name`, `csharp::namespace_name`, `csharp::variant_record_name` and `csharp::variant_property_name` give the names that the C# emitter declares. The free functions `typescript::import_path` and `typescript::package_name` are now public. They give the path of a TypeScript `import` and the key of the package in `package.json`. Each function takes the names as the registry has them. The output does not change [#302](https://github.com/redbadger/facet-generate/issues/302)

### 🐛 Bug Fixes

- **C#: a line terminator in a doc starts a new `///` line.** C# ends a `///` comment at each of its line terminators: a carriage return (CR), a line feed (LF), CR LF, NEXT LINE (U+0085), LINE SEPARATOR (U+2028) and PARAGRAPH SEPARATOR (U+2029). The C# doc writer wrote CR, U+0085, U+2028 and U+2029 in a line as they were. It also wrote an LF in a fenced code block as it was. So a Rust doc that held one of these characters gave C# that did not build. Now the doc writer starts a new `///` line at each line terminator. This also applies to a doc that a plugin writes with `csharp::write_doc`. The output for a doc without these characters does not change [#296](https://github.com/redbadger/facet-generate/issues/296)
- **Swift: a line terminator in a doc starts a new `///` line.** Swift ends a `///` comment at a carriage return (CR), a line feed (LF) and CR LF. The Swift doc writer wrote a CR in a line as it was. It also wrote an LF or a CR LF in a fenced code block as it was. So a Rust doc that held one of these characters gave Swift that did not build. Now the doc writer starts a new `///` line at each of these line terminators. This also applies to the `- Parameters:` list of an enum case, and to a doc that a plugin writes with `swift::write_doc`. Swift does not end a comment at NEXT LINE (U+0085), LINE SEPARATOR (U+2028) or PARAGRAPH SEPARATOR (U+2029), so these characters stay in the line. The output for a doc without CR or LF does not change [#444](https://github.com/redbadger/facet-generate/issues/444)
- **Swift JSON: an internally tagged newtype variant that holds `()` writes and reads the tag alone.** In an enum with `#[facet(tag = "…")]`, `serde_json` writes a newtype variant whose payload is `()` as the tag alone, for example `{"type":"Bare"}`. It does the same for a payload that is a newtype struct over `()`, directly or through a chain of newtype structs. It reads these variants only from an object that holds the tag alone. The generated Swift threw when it wrote a `()` payload, and when it read either payload. Now Swift writes the tag alone, and reads the variant from an object that holds the tag alone. An object with other fields is an error, as in `serde_json`. The output for other variants does not change [#369](https://github.com/redbadger/facet-generate/issues/369)
- **Kotlin, TypeScript and C# JSON: an internally tagged newtype variant that holds `()` reads the tag alone.** In an enum with `#[facet(tag = "…")]`, `serde_json` writes a newtype variant whose payload is `()` as the tag alone, for example `{"type":"Bare"}`. It does the same for a payload that is a newtype struct over `()`, directly or through a chain of newtype structs. It reads these variants only from an object that holds the tag alone. The generated Kotlin, TypeScript and C# wrote this JSON correctly, but each threw when it read this JSON. Now each language reads the variant from an object that holds the tag alone. An object with other fields is an error, as in `serde_json`. The generated code uses only the runtime calls that 0.23.0 has. The output for other variants does not change [#447](https://github.com/redbadger/facet-generate/issues/447)
- **TypeScript: only the plugins that are attached reserve type names.** The TypeScript table of reserved type names held `Serializer`, `Deserializer`, `BinarySerializer`, `BinaryDeserializer`, `BincodeSerializer` and `BincodeDeserializer`. The generator rejected a type with one of these names, whether or not a plugin used the name. Now the generator reads the reserved names from the `imports` of the attached plugins. So the generator rejects a type named `Serializer` only when a plugin imports `Serializer`, as `BincodePlugin` does. No builtin plugin imports the four `Binary*` and `Bincode*` names, so the generator accepts these names with each plugin. A third-party plugin now gets the same check for each name that it imports. Such a name did not type-check before either. The output for a type that the generator accepted before does not change [#431](https://github.com/redbadger/facet-generate/issues/431)

## [0.23.0] - 2026-12-09

This is a breaking release with three aims. First, the generated code reads and writes the same data as Rust with serde, so some input that 0.22 accepted is now an error that names the type and the field. Second, a later release can add to the public API without a breaking change, so the error types and the plugin types are `#[non_exhaustive]` and `CodeGeneratorConfig` has private fields with builder methods. Third, the items that did nothing are gone. This release needs `facet-generate-attrs` 0.19.0. `facet` stays pinned at `=0.46.5`.

The [migration guide](https://docs.rs/facet_generate/latest/facet_generate/guide/migrating/index.html) describes what to change in your code when you upgrade from 0.22.7.

### 💥 Breaking Changes

- **The registry key of an enum variant is its declaration index.** Reflection numbered only the variants that it kept, from 0. A variant with `#[facet(skip)]` moved the key of each variant after it. Now the key of each variant is its index in the Rust declaration, which counts the skipped variants. So the keys of an enum with a skipped variant can have gaps, for example `0, 2, 3`. A plugin or a tool that reads the keys as the positions `0` to `n - 1` must use the position of the variant in the map. `VariantInfo::index` is still the position. The keys of an enum without a skipped variant do not change [#332](https://github.com/redbadger/facet-generate/issues/332)
- **`error::Error` is `#[non_exhaustive]`.** A `match` on `Error` outside this crate must now have a wildcard arm (`_`). So a new variant in a later release is not a breaking change. The variants and their messages do not change [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`generation::Error` is now `generation::GenerationError`, and it is `#[non_exhaustive]`.** The old name was the same as `error::Error`, so a file that used both had to rename one. A `match` on `GenerationError` outside this crate must now have a wildcard arm (`_`). The `Utf8` variant is gone, because nothing made it. Change `generation::Error` to `generation::GenerationError` in your code [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`GenerationError::Invalid` is the error for an input that can't be generated.** An installer returned such an error as `GenerationError::Io`, with an `io::Error` of kind `InvalidInput` that held only a message. Examples are two types with the same generated name, a namespace that collides with a name in the target language, and an installer setting that is not valid. Now `generate` returns `GenerationError::Invalid`, which holds the message. So a caller can tell these errors from a failed file operation, which is still `GenerationError::Io`. The messages do not change. A code generator still returns an `io::Error` of kind `InvalidInput`, and `?` converts it to `GenerationError::Invalid`. A caller that matched `GenerationError::Io` with kind `InvalidInput` must now match `GenerationError::Invalid` [#313](https://github.com/redbadger/facet-generate/issues/313)
- **Each type has one namespace, and ROOT counts.** A type without its own `fg::namespace` takes the namespace of the type or field that holds it. Reflection registered such a type once for each namespace that reached it, if one of them was ROOT. The namespace of a renamed type also depended on the order of `add_type`. Now reflection records one namespace (the home) for each type. A type that is reached in two namespaces is an error, in each order of `add_type`. To fix the error, give the type its own `#[facet(fg::namespace = "...")]`, pin it to ROOT with `#[facet(fg::namespace)]`, or put the same `fg::namespace` on each field that holds it. `format_of` now also gives the home of a type that the builder reached, not ROOT. A registry without such a type does not change [#306](https://github.com/redbadger/facet-generate/issues/306)
- **`add_type` adds a type as ROOT reaches it.** An unannotated type that `add_type` adds is in ROOT. So `reflect!(Parent, Child)` is now an error if `Parent` is in a named namespace and holds an unannotated `Child`. Remove `Child` from the list, or add it with the new `add_type_in` in the namespace of `Parent` [#306](https://github.com/redbadger/facet-generate/issues/306)
- **`Error::TwoNamespaces` replaces `Error::AmbiguousNamespaceInheritance`.** The new error names the Rust type, its generated name and the two namespaces. The namespaces are in a fixed order (ROOT first, then by name), so the message does not depend on the order of `add_type`. The message also gives the three fixes [#306](https://github.com/redbadger/facet-generate/issues/306)
- **`fg::namespace` on a field applies in every position.** Reflection ignored a field's own `fg::namespace` on a field of a tuple struct, on the field of a newtype struct and on a field of a tuple variant. It also ignored it on a field of a struct if the field type was an `Option`, an anonymous tuple or a transparent wrapper. In those positions, reflection did not read the value. Now the attribute applies on each kind of field, and through each structure in the field type. The output changes for a registry with such a field: the types that the field refers to move to the namespace of the field. A value that is not an identifier is now an error in those positions too. A type or a transparent wrapper with its own `fg::namespace` keeps its own namespace [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`Error::InvalidNamespaceIdentifier` and `Error::InvalidNamespaceFormat` name the type and the value.** The two variants had no data, so the message did not say which type or which namespace was wrong. Now each has the fields `type_name` and `value`. `type_name` is the type that has the `fg::namespace`, `Type.field` for a field, or the type that `add_type_in` adds. For `InvalidNamespaceIdentifier`, `value` is the namespace name. For `InvalidNamespaceFormat`, it is the attribute as facet gives it. The messages now include both, and the identifier message gives the rule for a namespace name. A `match` or a comparison with a unit variant, such as `err == Error::InvalidNamespaceIdentifier`, must now use the fields or `{ .. }` [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`fg::namespace` on a variant is an error.** Reflection ignored the attribute on a variant. Now `add_type` fails with the new `Error::NamespaceOnVariant`, which names the enum and the variant. Put the attribute on a field of the variant, or on the type that the field refers to. Reflection does not read the attributes of a skipped variant [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`fg::namespace` on the field of a transparent wrapper is an error.** Reflection replaces a transparent wrapper with the type it wraps, so it ignored an attribute on the field of the wrapper. Now `add_type` fails with the new `Error::NamespaceOnTransparentField`, which names the wrapper. Put the attribute on the wrapper, or on a field that holds the wrapper [#313](https://github.com/redbadger/facet-generate/issues/313)
- **An opaque field without `#[facet(skip)]` is an error.** Reflection left out a field with `#[facet(opaque)]`, but serde writes the field unless it also has `#[serde(skip)]`. So the generated code and Rust did not agree on the wire. For a newtype variant, the registry held a unit variant, and the generated code did not read the payload that Rust wrote. Now `add_type` fails with the new `Error::OpaqueFieldNotSkipped`, which names the container and the field. Mark the field `#[facet(skip, opaque)]` and `#[serde(skip)]`. The rule applies to a field of a struct or of a tuple struct, to a field of a struct variant or a tuple variant, and to the payload of a newtype variant. A field is also opaque if its type, or a type in it, has `#[facet(opaque)]`. Such a field in an `Option`, a `Vec`, a map or a tuple failed at `build` with `DanglingTypeReference`, and now fails with the new error. The field of a newtype struct keeps its own error, because `skip` has no effect there. Reflection does not read a skipped variant, so an opaque field in a skipped variant is still accepted. `format_of` an opaque type is now a `ReflectionError`. The `UnsupportedFieldType` message now gives only `#[facet(skip)]` as the way to leave a field out [#317](https://github.com/redbadger/facet-generate/issues/317)
- **`fg::bytes` on a field whose type can't be bytes is an error.** Reflection printed a line to stderr, which did not name the container or the field, and ignored the attribute. Now `add_type` fails with the new `Error::InvalidBytesField`, which names the container, the field and the field type, and lists the types that can be bytes. Remove the attribute or change the type of the field. This also applies to `fg::bytes` on the field of a transparent wrapper, and to `fg::bytes` on a field whose type is a transparent wrapper. Reflection does not read the attributes of a skipped field [#305](https://github.com/redbadger/facet-generate/issues/305)
- **`PhantomData<T>` is a unit, as serde writes it.** facet gives `PhantomData` as a unit struct, so reflection registered a unit struct `PhantomData` and referred to it by name. serde writes a `PhantomData` as it writes `()`: `null` in JSON and no bytes in Bincode. Now a `PhantomData<T>` is `Format::Unit` in each position, and the registry has no `PhantomData` container. So the generated code has no `PhantomData` type, and a field or payload of that type is the unit type of the language. Two `PhantomData<T>` with different `T` no longer collide as one name. `format_of::<PhantomData<T>>()` is `Format::Unit`, and `add_type::<PhantomData<T>>()` registers nothing. In Swift, `()` is not `Equatable` or `Hashable`, so a struct with a `PhantomData` field no longer gets these conformances [#336](https://github.com/redbadger/facet-generate/issues/336)
- **A transparent wrapper with a `fg::bytes` field is bytes wherever it is used.** Reflection read the `fg::bytes` on the field of a transparent wrapper only where a field's type was the wrapper itself. In an `Option`, a `Vec`, a map, a tuple, a `Box` or a chain of wrappers, the wrapper was a sequence of `u8`. Now it is `Format::Bytes` (or `Option` of `Format::Bytes`) in each of these positions, and in `format_of`. So the generated type changes from an array of numbers to the bytes type of the language, for example `Bytes` in Kotlin, `Uint8Array` in TypeScript and `byte[]` in C#. Swift uses `[UInt8]` for both, so its types do not change. The wire does not change, in Bincode or in JSON. A wrapper whose field can't be bytes is now `Error::InvalidBytesField` in each position, and also from `add_type` of the wrapper or of an `Option` of it. A field's own `fg::namespace` that is not an identifier is now the error before the bytes field of a wrapper that the field holds. And `fg::namespace` on the field of a bytes wrapper is now `Error::NamespaceOnTransparentField` also when a field's type is the wrapper itself [#341](https://github.com/redbadger/facet-generate/issues/341)
- **Kotlin: `Bytes` compares its content.** `Bytes` was a `@JvmInline value class`, which can't override `equals`. So two `Bytes` with the same content were not equal, because a `ByteArray` compares by reference. A data class that holds `Bytes` was not equal to a copy with the same bytes, and a set or a map key of `Bytes` did not find an equal element. Rust compares a `Vec<u8>` by its content. Now `Bytes` is a regular class. Two `Bytes` with equal content are equal and have equal hash codes, so data classes, sets and map keys compare bytes by content, as Rust does. `toString` does not change. This changes the JVM signature of each method that takes or returns `Bytes`: Java callers see `Bytes`, not a `ByteArray` in a method with a mangled name. The wire does not change [#347](https://github.com/redbadger/facet-generate/issues/347)
- **C#: variant records, and the sets and maps that the runtime reads, compare bytes and collections by content.** C# compares a `byte[]`, an `ObservableCollection<T>`, a `HashSet<T>`, a `Dictionary<K, V>` and a `T[]` by reference, and a `ValueTuple` compares a `byte[]` element by reference too. So two variant records with equal bytes, lists, sets, maps, arrays or tuples were not equal, and a `HashSet` or `Dictionary` that the Bincode or JSON deserializer read did not find a `byte[]`, collection or tuple key of equal content. Rust compares these values by content. Now the record of a variant with such a field has its own `Equals` and `GetHashCode`, which compare the field by content with a comparer from the new runtime class `Facet.Runtime.Serde.StructuralEquality`. The record of any other variant does not change. The deserializers give a `HashSet` or a `Dictionary` with such elements or keys the same comparer. A generated class still compares by reference, so a variant field whose type is a class compares by identity [#350](https://github.com/redbadger/facet-generate/issues/350). A `HashSet<byte[]>` that you make needs `StructuralEquality.Bytes` as its comparer. A package that you configure as the external `serde` runtime must be generated again with 0.23, so that it has `StructuralEquality.cs`. The wire does not change [#347](https://github.com/redbadger/facet-generate/issues/347)
- **Swift and Kotlin JSON write a one-element tuple as an array of one.** Swift and Kotlin declare a one-element tuple such as `(u8,)` as its element. The JSON plugins also wrote it as the element alone, for example `5` for `(5,)` and `{"Wrapped":6}` for a newtype variant that holds `(6,)`. `serde_json`, TypeScript and C# write an array of one, for example `[5]`. So Swift and Kotlin could not read the JSON that Rust wrote. Now they write and read `[5]`, in each position: a field, a list element, a map value, an option, a nested tuple and a variant payload. The declared type does not change. Kotlin uses the new runtime serializer `JsonSingleSerializer`, and each Kotlin JSON module imports it. Kotlin still cannot tell `None` from `Some((None,))` for an `Option<(Option<T>,)>` [#359](https://github.com/redbadger/facet-generate/issues/359). Swift now rejects a map with a one-element tuple key, and an internally tagged variant with a one-element tuple payload, as Rust does. **JSON that the old Swift or Kotlin code wrote for such a value does not read with the new code**, and the reverse is also true [#357](https://github.com/redbadger/facet-generate/issues/357)
- **A struct or a variant with no fields left keeps its kind, and its JSON agrees with serde.** Reflection made a braced struct with no fields (`struct S {}`) or with every field skipped a `UnitStruct`. It made a struct variant with every field skipped, a struct variant with no fields (`S {}`) and a tuple variant with no fields (`T()`) a unit variant. serde writes these as `{}`, `{"V":{}}`, `{"S":{}}` and `{"T":[]}`, not as `null` or `"V"`. So the JSON plugins wrote JSON that Rust did not read. Now the registry has an empty `ContainerFormat::Struct` for such a struct, an empty `VariantFormat::Struct` for such a struct variant, and an empty `VariantFormat::Tuple` for `T()`. Only a real unit struct and a real unit variant stay unit forms. The JSON plugins in all four languages now write and read what `serde_json` does. An empty struct is still declared as a unit struct is, and an empty variant as a unit variant is, so the output with no plugin and with `BincodePlugin` does not change for such a type. But such a variant is not a unit variant. So an enum such as `enum E { A, B, V { #[facet(skip)] a: u8 } }` no longer has unit variants only: Kotlin declares a `sealed interface` in place of an `enum class`, C# an `abstract record` in place of an `enum`, and the TypeScript and Swift code for the enum changes too. With no plugin, the TypeScript type of such a struct variant in an adjacently tagged enum now has `content: {}`, as it has `content: []` for an empty tuple variant. The Bincode bytes do not change. **JSON that the old code wrote for such a type does not read with `serde_json`, and the new code writes different JSON** [#316](https://github.com/redbadger/facet-generate/issues/316)
- **`CodeGeneratorConfig` has a private field, so it can't be made with a struct literal.** The config now records which registry types serde writes as a JSON object, for the Swift JSON plugin. Make a config with `CodeGeneratorConfig::new` and its builder methods [#368](https://github.com/redbadger/facet-generate/issues/368)
- **All fields of `CodeGeneratorConfig` are private.** Methods read the fields, and builder methods set the fields that a caller sets. An installer fills the other fields from the registry, with `module::split` and `update_from`, so no method sets them. The new builder methods are `with_namespace`, `with_external_package` and `with_root_package`. The new read methods are `parent`, `namespace`, `external_definitions`, `external_packages`, `enum_type_names` and `unit_variant_enums`. Change your code as follows. For `config.module_name`, `config.indent`, `config.features`, `config.used_format_types`, `config.referenced_namespaces`, `config.declared_type_names` and `config.registry_type_names`, call the method of the same name, which 0.22.7 added. For `config.parent`, `config.namespace`, `config.external_definitions`, `config.external_packages`, `config.enum_type_names` and `config.unit_variant_enums`, call the new method of the same name. For `config.namespace = ns`, use `.with_namespace(ns)`. For `config.external_packages.insert(name, package)`, use `.with_external_package(name, package)`. For `config.external_packages = packages`, call `.with_external_package(name, package)` for each entry. For `config.external_definitions = definitions`, use `.with_external_definitions(definitions)`. For `config.parent = Some(package)`, use `.with_root_package(package)`. It records the root package and does not change the module name, as the Swift and TypeScript installers do. `with_parent` also changes the module name to `package.module`, as the Kotlin and C# installers do. To ask about one enum, use `is_enum` and `is_unit_enum` [#313](https://github.com/redbadger/facet-generate/issues/313)
- **The indentation of the generated code is four spaces, and you can't change it.** 0.22.7 deprecated the `indent` field of `CodeGeneratorConfig`, and that field was the last way to change the indentation. The field is now private. `CodeGeneratorConfig::indent()` still gives the indentation, which is always `IndentConfig::Space(4)` [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`CodeGeneratorConfig::comments`, `with_comments`, `DocComments`, `CodeGeneratorConfig::package_manifest` and `with_package_manifest` are gone.** 0.22.7 deprecated them, because nothing read them. The generators take each doc comment from the `Doc` of its format. To turn off the package manifest, use the `package_manifest` builder method of the `Installer` of each language [#313](https://github.com/redbadger/facet-generate/issues/313)
- **The features `include_dir` and `indoc` are gone.** Cargo made a feature for each optional dependency, and neither did anything useful by itself. The language features turn on the dependencies that they need. The features are now `generate`, `kotlin`, `swift`, `typescript` and `csharp`. If you turned on `include_dir` or `indoc` by name, turn on a language feature instead [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`IndentWrite::block`, `Block`, `with_block`, `Newlines` and `CodeGeneratorConfig::with_indent` are gone.** The functions of the `indent` module replace them. Each function takes the body as a closure and restores the indentation after the body, also when the body fails. For `Newlines::BOTH`, use `block`. For `Newlines::OPEN`, use `expr_block`. `Newlines::CLOSE` wrote `{<content>}` and a newline, and no function writes this. Write `{`, then the body in `indent`, then `}` and a newline. For `with_block`, use `block`. The functions also take a `&mut dyn IndentWrite`, so a plugin can use them. Nothing in the crate used `with_indent`, and the generated code uses four spaces in each language. The 0.22.7 notes said that `with_indent` stays. This is no longer true. `IndentWrite::indent`, `IndentWrite::unindent`, `IndentConfig` and `IndentedWriter` do not change [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`Format::Variable`, `VariantFormat::Variable` and the `Variable` type are gone.** A `Variable` was a placeholder for a format that was not known yet. Reflection never left one in a registry, so a code generator or a plugin never saw one. These items are gone with them: `Format::unknown`, `VariantFormat::unknown`, `FormatHolder::normalize`, `FormatHolder::reduce`, `FormatHolder::is_unknown` and `Error::UnknownFormat`. `Format` and `VariantFormat` no longer implement `Default`, because the default value was a `Variable`. So `std::mem::take` on a `Format` no longer compiles. Use `std::mem::replace` with a value such as `Format::Unit`. Remove the `Variable` arm from each `match` on `Format` or `VariantFormat` [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`FormatHolder::visit` and `visit_mut` can't fail.** Each one returned `Result<()>`, and its visitor returned `Result<()>` too. Only a `Variable` made an error, and `Variable` is gone. Now the visitor returns nothing, and so do `visit` and `visit_mut`. Remove the `Ok(())` at the end of the visitor, and remove the `let _ =`, `?`, `.unwrap()` or `.expect(..)` on the call. For a visitor that can fail, use the new `FormatHolder::try_visit`. It returns the first error of the visitor, and after that error it calls the visitor no more [#313](https://github.com/redbadger/facet-generate/issues/313)
- **The `registry` field of `RegistryBuilder` is private.** A caller could change the registry between `add_type` and `build`, and so make a registry that reflection can't make. Now only reflection fills the registry. Add types with `add_type` or `add_type_in`, and get the registry from `build`. `RegistryBuilder` still implements `Default`, so `std::mem::take` on a builder still works [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`reflect!` returns `facet_generate::Result<Registry>`, and the `anyhow` dependency is gone.** `reflect!` returned an `anyhow::Result`. It changed each error to text with the prefix "failed to add type X: " or "failed to build registry: ". So a caller could not `match` on the error. Now the macro returns the `facet_generate::Error` from `add_type` or `build` as it is, with no prefix. The error messages give the names of the types. A caller that used `anyhow` methods on the error, such as `root_cause` or `context`, must change to the typed error. In a function that returns `anyhow::Result`, `?` on the result of `reflect!` still works. The hidden re-export `facet_generate::__anyhow` is gone too [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`Error::UnsupportedGenericType` and `Error::LayoutUnsized` name the container and the field.** The two variants held only the name of a type, so the message did not say where the fault was. Now `UnsupportedGenericType` has the fields `container`, `field` and `generic_type`. It names the innermost field that uses the generic type with a second set of type arguments, for example `` field `0` of `Event::Numbers` uses `Page<u32>` ``. `container` and `field` are `None` if no field holds the second use, for example if `add_type` adds the generic type. `LayoutUnsized` has the fields `container`, `field`, `field_type` and `shape`, as `UnsupportedFieldType` has. `format_of` an integer type with no fixed size is now a `ReflectionError`. The messages are new. A `match` on a variant must now use the fields or `{ .. }` [#393](https://github.com/redbadger/facet-generate/issues/393)
- **`RuntimeFile`, `CompanionFile`, `EmitContext` and `VariantInfo` are `#[non_exhaustive]`.** So a new field in a later release is not a breaking change. You can still read each field. You can't make one of these types with a struct literal outside this crate. Make a `RuntimeFile` with the new `RuntimeFile::new(relative_path, contents)`, and a `CompanionFile` with the new `CompanionFile::new(file_name, imports, contents)`. Make an `EmitContext` with `EmitContext::top_level` or `EmitContext::for_variant`. Only the generators make a `VariantInfo` [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`EmitterPlugin::enum_variant_annotations` takes the variant's `EmitContext`, not its name.** The other type and field hooks take an `EmitContext`, so this hook now does too. The context is for the variant: `ctx.variant` is always `Some`, and `ctx.container` is the enum. The `name` of `ctx.variant` is the name that the hook got before, which is the name of the variant in Rust. Change `fn enum_variant_annotations(&self, name: &str)` to `fn enum_variant_annotations(&self, ctx: &EmitContext)`, and read the name from `ctx.variant` [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`collect_from_plugins` and `any_plugin` are private to the crate.** They were small helpers for the generators, and a plugin did not need them. To get the same result, iterate over the plugins with `flat_map` or `any` [#313](https://github.com/redbadger/facet-generate/issues/313)
- **The `CodeGenerator` trait is private to the crate.** Only the tests of this crate used it as a trait. Each generator (`KotlinCodeGenerator`, `SwiftCodeGenerator`, `TypeScriptCodeGenerator` and `CSharpCodeGenerator`) still has its own `new` and `output` methods. Change `CodeGenerator::new(&config)` to the `new` of the generator, and `write_output(&mut writer, &registry)` to `output(&mut writer, &registry)`. Remove `use facet_generate::generation::CodeGenerator` [#313](https://github.com/redbadger/facet-generate/issues/313)
- **The `SourceInstaller` trait is gone.** Nothing used it as a trait. `install_module` and `install_manifest` are now methods of the `Installer` of each language, with the same signatures and the same behaviour. Remove `use facet_generate::generation::SourceInstaller`. A call such as `installer.install_module(&config, &registry)` does not change [#313](https://github.com/redbadger/facet-generate/issues/313)
- **Swift: a struct with an `@Indirect` member gets hand-written JSON coding, and `EmitContext::is_indirect` gives the `@Indirect` members to a plugin.** `JsonPlugin` used its own rule to find the members with `@Indirect`. The rule compared simple names, so it did not find each member on a cycle through a second struct, such as `B { a: A }` with `A { b: Option<Box<B>> }`. Swift then synthesized `Codable` for that struct. `Indirect` is not `Codable`, so the output did not build. Now the Swift emitter puts its own result in the plugin context, and `JsonPlugin` reads it with `ctx.is_indirect(member)`. Give the member name as `ctx.fields()` does. The result is always `false` in Kotlin, TypeScript and C#. The JSON output changes in two cases only. A struct on a cycle that the old rule did not find now gets hand-written `init(from:)` and `encode(to:)`. This output did not build before. A struct with a field whose type has the name of the struct but is in another namespace now synthesizes its coding. Its JSON does not change [#309](https://github.com/redbadger/facet-generate/issues/309)
- **Kotlin: in the context of a `sealed interface` variant, `ctx.variant.name` is the registry name, and `ctx.container` is the enum.** `VariantInfo::name` was the registry name for an `enum class` constant, but the escaped Kotlin class name for a `sealed interface` variant. In a `sealed interface` variant, `ctx.container` was a stand-in struct named after the variant, so `ctx.variants()` was `None`. Now `name` (and `ctx.name()`) is the registry name in both paths, which is also the wire name, for example `on-hold`. The new `VariantInfo::identifier` is the name of the Kotlin declaration, for example `on_hold`, `` `in` `` or `VARIANT1`. `ctx.container` is the parent enum in both paths, so `ctx.variants()` gives all the variants of the enum. To migrate a Kotlin plugin: read `ctx.variant.identifier` where the plugin writes the class or constant name. Check `ctx.is_variant()` before you match on `ctx.container.format`, because the container of a variant context is now an `Enum`. Read the variant from `ctx.variant`, not from `ctx.container.name`. Use `ctx.is_variant()`, not `ctx.variants().is_none()`, to find a variant context. A plugin that wrote `ctx.name()` as a wire name now gets the correct name with no change [#396](https://github.com/redbadger/facet-generate/issues/396)
- **C#: each class field is a `required` partial property.** Each field was a private backing field with `[ObservableProperty]`, and no constructor set it. So a field of a reference type gave CS8618, and a project that treats warnings as errors did not build. Now each field is `[ObservableProperty] public required partial T Name { get; set; }`. An `Option` field is `public partial T? Name { get; set; }`, and it is not `required`. Set each property that is not optional in an object initializer, or the build fails with CS9035. `[JsonPropertyName]` is now on the property. The generated `.csproj` references `CommunityToolkit.Mvvm` 8.4.2. If you build the generated code with your own project, it needs `CommunityToolkit.Mvvm` 8.4.1 or later and C# 14 or later (the default for `net10.0`), because 8.4.0 does not write the partial properties (CS9248). A plugin's C# `field_annotations` now go on a property, so an attribute that is valid only on a field does not compile. The change also removes the `MVVMTK0045` warning on WinRT targets [#386](https://github.com/redbadger/facet-generate/issues/386)
- **C#: the runtime types have the name of their format.** The names had the word `Facet`, which did not say the format. `FacetHelpers` is now `BincodeHelpers`, `IFacetSerializable` is now `IBincodeSerializable`, `IFacetDeserializable<T>` is now `IBincodeDeserializable<T>`, and `FacetJson` is now `JsonHelpers`. The runtime files have the new names too. Change each old name in your code to the new name. A type or a variant named `BincodeHelpers` now collides with the runtime, and the generator rejects it [#351](https://github.com/redbadger/facet-generate/issues/351)
- **Swift rejects every two variants that become one case name.** The check from 0.22.7 accepted two such variants if each had associated values and their labels were different, for example `OnHold { a: u8 }` and a variant renamed to `on_hold` with `{ b: u8 }`. Swift compiles such cases, but the serializers that the Bincode and JSON plugins write do not tell them apart: their code does not build, or it writes the wrong variant. Now generation fails for such an enum, as it does in Kotlin, C# and TypeScript, with an error that names the two variants and the case name. Rename one of the variants with `#[facet(rename = "...")]` [#328](https://github.com/redbadger/facet-generate/issues/328)
- **The `fg::branded`, `fg::public`, `fg::readonly` and `fg::serialized_as` attributes are gone, and `Attr` is `#[non_exhaustive]`.** `facet_generate` re-exports `Attr` from `facet-generate-attrs`, and `facet-generate-attrs` 0.19.0 makes these changes. See [facet-generate-attrs 0.19.0](#facet-generate-attrs-0190---2026-12-09) [#244](https://github.com/redbadger/facet-generate/issues/244)
- **A `Weak` field is rejected.** Reflection treated `std::rc::Weak<T>` and `std::sync::Weak<T>` like `Box<T>`, so a `Weak` field generated as `T`. serde writes a `Weak<T>` as an `Option<T>`, so the generated code did not agree with Rust. Now `add_type` gives `UnsupportedFieldType` for a `Weak` field, also in an `Option`, a `Vec` or a variant. `format_of` gives `ReflectionError`. A type that generated before now fails. Mark the field `#[facet(skip)]` to leave it out, or change its type [#414](https://github.com/redbadger/facet-generate/issues/414)

### 🚀 Features

- **`RegistryBuilder::add_type_in` adds a type in a namespace.** `add_type_in::<T>(namespace)` is `add_type::<T>()`, but an unannotated `T` and the unannotated types that it reaches go in `namespace`, not in ROOT. Use it for a type that only a type in that namespace refers to, such as the operation of a Crux effect in a namespace. A type with its own `fg::namespace` keeps it. The namespace can be a `Namespace` or a string, as in `add_type_in::<Request>("api")`. A name that is not a valid identifier is an error, with the same rule as `fg::namespace`. `format_of` gives the home of each type that the builder reached [#306](https://github.com/redbadger/facet-generate/issues/306)
- **Kotlin: the installer can set the package version.** The Kotlin `Installer` wrote the fixed version `1.0.0` in `build.gradle.kts`, as the project `version` and as the `Implementation-Version` of the JAR. The new builder method `version` sets a different version, for example `.version("2.1.0")`. If the version is empty or has only whitespace, `generate` fails before it writes anything. The default stays `1.0.0`, so the output does not change [#224](https://github.com/redbadger/facet-generate/issues/224)
- **`reflect!` takes any type.** The macro took only a plain name, such as `reflect!(Point)`. Now it takes a path and a generic type too, and a comma can follow the last type, as in `reflect!(shapes::Circle, Labelled<u32>,)` [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`Config` implements `Clone` and `Debug`.** A tool that keeps a `Config` can now copy it and print it [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`facet_generate::Error` is the reflection error.** The crate root now re-exports `error::Error`, next to `facet_generate::Result`. The path `facet_generate::error::Error` still works [#313](https://github.com/redbadger/facet-generate/issues/313)
- **Seven functions in `generation::indent` write indented code.** `block`, `expr_block`, `lambda`, `indent`, `switch`, `case` and `default_case` each take the body as a closure. Each one restores the indentation after the body, also when the body fails, and returns each error. They work with a concrete writer and with a `&mut dyn IndentWrite`, so an emitter and a plugin write a block in the same way [#313](https://github.com/redbadger/facet-generate/issues/313)

### 🐛 Bug Fixes

- **Bincode: the generated code reads a variant after a skipped variant.** serde numbers the variants of an enum with a skipped variant in two ways ([serde#2614](https://github.com/serde-rs/serde/issues/2614)). `Serialize` writes the declaration index, which counts the skipped variants. `Deserialize` reads the position among the variants that are not skipped. The generated code wrote and read the position. So Rust read what the generated code wrote, but the generated code read a different variant from Rust's bytes, or failed with "Unknown variant index". The generated code now mirrors the Rust side: it reads the declaration index and writes the position, in all four languages. For TypeScript, the code that writes changes from the registry key to the position, which gives the same bytes. The generated code still does not read bytes that the generated code wrote for such a variant, so do not send them from one generated language to another. The output changes only for an enum that has a skipped variant before a kept variant. [#332](https://github.com/redbadger/facet-generate/issues/332)
- **A newtype variant with a boxed `()` payload is a newtype variant.** Reflection made a variant such as `A(Box<()>)` a unit variant. serde writes such a variant as a newtype variant, for example `{"A":null}` in JSON, as it writes `A(())`. So the generated code did not agree with Rust. Reflection now makes the variant a newtype of `Format::Unit`, as it does for `A(())`. This also applies to `Arc<()>`, `Rc<()>`, `&()` and a transparent wrapper around `()`. The generated code changes for such a variant. A skipped payload still makes a unit variant [#313](https://github.com/redbadger/facet-generate/issues/313)
- **The package manifests escape the values that the caller gives.** The installers wrote the package name, the version and the values of an external package as they were. A `"`, a `\` or a `$` in such a value made a manifest that did not build, or that Gradle or `MSBuild` read with a different value. Now Kotlin writes each value in `build.gradle.kts` as a string literal that escapes `"`, `\`, `$` and control characters. C# escapes each value in the `.csproj` first for `MSBuild` (`%`, `$`, `@`, `'`, `;`, `?` and `*` become `%xx`) and then for XML (`&`, `<`, `>` and `"`). Swift writes each value in `Package.swift` as a string literal that escapes `"`, `\` and control characters, so a `\(…)` is not an interpolation. A value without these characters does not change [#333](https://github.com/redbadger/facet-generate/issues/333), [#343](https://github.com/redbadger/facet-generate/issues/343)
- **Swift JSON rejects a tuple that is too long.** The generated Swift read a tuple struct, a tuple variant or a tuple field from a JSON array and did not check for more elements. So it read `[1, 2, 3]` as a pair, and lost the third element. `serde_json` and the other three languages reject such input. Now the generated Swift throws `DecodingError.dataCorrupted` ("Too many elements for …") if the array has more elements than the tuple. The output changes for each Swift type that reads a tuple with the JSON plugin [#325](https://github.com/redbadger/facet-generate/issues/325)
- **Swift and Kotlin JSON reject a fixed-size array of the wrong length.** The generated Swift and Kotlin read a fixed-size array such as `[u8; 2]` from a JSON array of any length. So they read `[1]` and `[1, 2, 3]` as a `[u8; 2]`. `serde_json`, TypeScript and C# reject such input. Now the generated Swift reads exactly the right number of elements. It throws `DecodingError.dataCorrupted` ("Too few elements for …" or "Too many elements for …") if the array is too short or too long. Kotlin reads such an array with the new runtime serializer `JsonArraySerializer`, which throws a `SerializationException` if the length is wrong. The output changes for each Swift and Kotlin type that holds a fixed-size array with the JSON plugin. Such a struct no longer uses synthesized coding in Swift, or the compiler plugin's serializer in Kotlin [#356](https://github.com/redbadger/facet-generate/issues/356)
- **TypeScript: the generator rejects two values at module scope with one name, including the functions of a plugin.** A constructor function such as `serializeColor` (enum `Serialize`, variant `Color`) could have the name of a function that a plugin writes for another enum. Examples are `serializeColor` with `BincodePlugin` and `toJsonColor` with `JsonPlugin`. A class could have such a name too, or the name of a match function, such as a struct renamed `matchStatus` beside an enum `Status`. With `BincodePlugin`, an enum `Array`, `Option`, `Set`, `Map` or `TupleArray` got the name of a helper of the plugin. So did a class `HEX` in a module with a `Uuid`. The TypeScript build then failed, for example with "TS2300: Duplicate identifier". Now `generate`, `install_module` and `TypeScriptCodeGenerator::output` fail before they write anything. The error names the two declarations. A plugin name is checked only if the plugin is in use. Only input whose output did not build is rejected, and the output for other input does not change. For plugin authors: TypeScript now reads `EmitterPlugin::module_declarations`. A TypeScript plugin can give the functions, constants and classes that its `after_type` and `module_footer` declare, and the generator checks them. Do not give the names that `module_helpers` declares, because TypeScript reads those names from the code that the helpers write [#327](https://github.com/redbadger/facet-generate/issues/327), [#363](https://github.com/redbadger/facet-generate/issues/363)
- **Swift JSON rejects an internally tagged newtype variant whose payload is not written as an object.** The generated Swift checked only that the payload was a named type, so it accepted a tuple struct and a newtype struct over a primitive. For a tuple struct, the encode crashed. For a newtype struct over a primitive, the encode wrote the tag and lost the payload. `serde_json` refuses to write such a variant. Now the generator looks up the payload type in the registry, through each newtype struct. The generated Swift throws `EncodingError.invalidValue` and `DecodingError.dataCorrupted` for such a variant. A struct, a unit struct, an enum and a map do not change. The output changes only for such a variant [#368](https://github.com/redbadger/facet-generate/issues/368)
- **Swift JSON writes a unit variant of an externally tagged enum in an internally tagged enum as Rust does.** If the payload of an internally tagged newtype variant is an externally tagged enum, `serde_json` writes a unit variant of the payload as `{"type":"V","Plain":null}`. The generated Swift wrote `{"type":"V"}` and lost the variant, so Rust could not read it. Now Swift writes `"Plain":null` in the object of the tag. A data variant of the payload, and the JSON that Swift reads, do not change. The output changes only for such a variant [#368](https://github.com/redbadger/facet-generate/issues/368)
- **Swift JSON reads an internally tagged map payload without the tag.** `serde_json` writes the entries of a map payload into the object of the tag, and leaves the tag out when it reads them. The generated Swift read the tag as an entry of the map. So it returned the map with an extra entry, or threw if the tag was not a valid map value. Now Swift skips the tag key when it reads the entries. The JSON that Swift writes does not change. The output changes only for the decode of such a variant [#368](https://github.com/redbadger/facet-generate/issues/368)
- **TypeScript JSON reads an internally tagged payload of a named type without the tag.** `serde_json` leaves the tag out when it reads the payload of an internally tagged newtype variant. The generated TypeScript gave the whole object, with the tag, to the reader of the payload. So it read the tag as an entry of a newtype struct over a map, or threw if the tag was not a valid map value. It also read the tag as a second variant of an externally tagged enum payload, and threw. Now TypeScript removes the tag with `$json.untag` before it reads such a payload, as Kotlin and C# do. The JSON that TypeScript writes does not change. The output changes only for the decode of such a variant [#370](https://github.com/redbadger/facet-generate/issues/370), [#372](https://github.com/redbadger/facet-generate/issues/372)
- **Swift JSON reads an internally tagged newtype struct over a map without the tag.** `serde_json` writes the entries of a newtype struct over a map into the object of the tag, and leaves the tag out when it reads them. The generated Swift read the tag as an entry of the map. So it returned the map with an extra entry, or threw if the tag was not a valid map value. Now the generated Swift reads each payload of a named type through the new runtime function `Serde.jsonUntagged`, which hides the tag. Kotlin, C# and TypeScript also remove the tag at run time. A struct payload and an enum payload read the same values as before. The JSON that Swift writes does not change. The output changes only for the decode of such a variant [#370](https://github.com/redbadger/facet-generate/issues/370)
- **Kotlin, C# and TypeScript JSON write a unit variant of an externally tagged enum in an internally tagged enum as Rust does.** If the payload of an internally tagged newtype variant is an externally tagged enum, `serde_json` writes a unit variant of the payload as `{"type":"V","Plain":null}`. The generated Kotlin, C# and TypeScript threw "cannot be internally tagged" for such a variant. Kotlin also could not read it if the payload enum has unit variants only. Now the generator marks each payload that is an externally tagged enum with a unit variant. For such a payload, the generated code writes the variant name as `"Plain":null` in the object of the tag, and Kotlin reads it back. The runtimes have the new helpers `externalInTag` and `unitVariantInTag` (Kotlin), `JsonEnum.WriteExternalVariant` (C#) and `$json.writeExternalInTag` (TypeScript). A newtype struct over a string still throws, as in `serde_json`. A data variant of the payload does not change. The output changes only for such a variant [#371](https://github.com/redbadger/facet-generate/issues/371)
- **Swift, Kotlin, C# and TypeScript JSON write a unit variant of an externally tagged enum in a newtype struct payload as Rust does.** If the payload of an internally tagged newtype variant is a newtype struct over such an enum, `serde_json` writes a unit variant as `{"type":"V","Plain":null}`. The generated Swift wrote `{"type":"V"}` and lost the variant. Kotlin, C# and TypeScript threw "cannot be internally tagged". Kotlin also could not read the payload if the enum has unit variants only. Now the generator looks through each newtype struct to the enum, and all four languages write and read the same JSON as Rust. The output changes only for such a variant [#375](https://github.com/redbadger/facet-generate/issues/375)
- **TypeScript quotes a tag or content name that is not an identifier.** The emitter wrote the tag name of an enum, and the content name of an adjacently tagged enum, as they were. A name such as `my-tag` made a union type, a constructor and a match function that did not parse. Now the emitter quotes such a name as a key (`{ "my-tag": "Unit" }`) and reads it with brackets (`value["my-tag"]`). The output changes only for such a name [#379](https://github.com/redbadger/facet-generate/issues/379)
- **TypeScript Bincode quotes a tag or content name that is not an identifier.** The Bincode plugin wrote the tag name of an enum, and the content name of an adjacently tagged enum, as they were. A name such as `my-content` made serialize and deserialize functions that did not parse. The content of a struct variant was already correct. Now the plugin quotes such a name as a key and reads it with brackets, as the emitter does. The output changes only for such a name [#365](https://github.com/redbadger/facet-generate/issues/365)
- **TypeScript: an enum whose variants are all skipped builds.** For such an enum, the emitter wrote `export type Vacant =;`, which did not parse. Now the type is `never`, and the match function returns the value, because no value gets to it. With `BincodePlugin`, the serialize function switched on the tag of a `never`. Now it only throws, and its parameter has the type `unknown`, because `Optional<never>` is `null` and `serializeOption` gives it a `null`. The output changes only for such an enum [#383](https://github.com/redbadger/facet-generate/issues/383)
- **C#: the layout is like hand-written C#.** The `;` after a `switch` expression is on the line of its closing `}`. There is no blank line before the closing `}` of a variant list or a partial record; the blank line between members comes after the `}`. There is one blank line after `namespace` and one after each helper class, such as `UuidSerde`. Only whitespace changes [#385](https://github.com/redbadger/facet-generate/issues/385)
- **C# JSON: a newtype over an `Option` can be a map key, as in `serde_json`.** The `Option` converters of the runtime had no key methods, so such a key threw `NotSupportedException`. The converter of the newtype also gave CS8604 (or CS8607 for a value type). Now a `Some` key is written as the key that it holds, and a key always reads as `Some`. A `None` key throws a `JsonException` with the `serde_json` message "key must be a string". A key type that can only recurse, such as `struct List(Option<Box<List>>)`, throws a `JsonException`, not a stack overflow [#399](https://github.com/redbadger/facet-generate/issues/399)
- **Kotlin JSON: a `None` map key is an error, as in `serde_json`.** This applies to a key that is an `Option`, or a newtype over an `Option`. kotlinx wrote such a key as `null`, which is not valid JSON, or as `"null"`, which reads back as `Some("null")`. Now a `None` key throws a `SerializationException` with the `serde_json` message "key must be a string". A `Some` key is written as the key that it holds, as before. A struct with such a map now gets a `JsonSerializer` [#400](https://github.com/redbadger/facet-generate/issues/400)
- **C#: a type with the name of a class that a plugin writes is rejected before generation.** Examples are a struct `ColorBincode` beside an enum `Color` with unit variants only, with the Bincode plugin, and a struct `FooJsonConverter` beside a type `Foo`, with the JSON plugin. Such input did not compile. Now `generate`, `install_module` and `output` give an error that names the two declarations, and write nothing. The check reads the names that each plugin gives in `module_declarations`. The names `CharSerde`, `JsonCharConverter` and `UuidSerde` are now accepted for a type when no plugin writes a class of that name [#358](https://github.com/redbadger/facet-generate/issues/358)
- **TypeScript escapes a variant name in a string literal.** The emitter wrote the name of a variant into the tag literal of the union type, the constructor and the match function with no escape. The Bincode plugin did the same in its serialize and deserialize functions. The match function also wrote the tag name into a string literal with no escape. So a name with `"` or `\` made code that did not parse. Now each such literal is escaped, as the JSON plugin already did. The output changes only for such a name. In facet 0.46.5, a `rename` value is not unescaped, so `rename = "Green\""` gives the name `Green\`. That part of the fault is still open [#278](https://github.com/redbadger/facet-generate/issues/278)

### 📝 Documentation

- **A guide page describes how to migrate from 0.22 to 0.23.** The new page `guide::migrating` gives the changes to make for each breaking change, with code before and after. A summary at the top gives the changes for each kind of user [#313](https://github.com/redbadger/facet-generate/issues/313)
- **TypeScript: the guide says how map keys compare.** A Rust map becomes a JavaScript `Map`, which compares keys with `SameValueZero`. So `get` and `has` find a `string`, `number`, `bigint`, `boolean` or `Uuid` key by value. They find a `Uint8Array`, struct, enum, tuple or array key only by reference. The new "Equality" section of the TypeScript guide shows how to find such an entry by content. A Rust set becomes an array, so it has no lookup by key. The code does not change [#347](https://github.com/redbadger/facet-generate/issues/347)
- **`install_module` says which checks it does not run.** It checks only the module that it writes. The checks that each `generate` runs before it writes anything, such as the checks that compare modules, do not run. The docs now say this and point to `generate` [#313](https://github.com/redbadger/facet-generate/issues/313)

### ⚙️ Miscellaneous Tasks

- **`facet_generate` no longer depends on `indent`.** A short function in the crate now indents the lines of the Swift and C# manifests. The output does not change. `heck` is now an optional dependency, and each language feature turns it on. `typescript` no longer turns on `indoc`, because TypeScript does not use it. So a build with no language feature, or with only `kotlin` or `typescript`, has no unused dependency [#313](https://github.com/redbadger/facet-generate/issues/313)
- **The fixtures in `src/tests` that came from typeshare now run for all four languages, or are gone.** A new test fails if a fixture does not run, or if it leaves out a language and no `FAULT` comment gives the reason [#227](https://github.com/redbadger/facet-generate/issues/227)

## [facet-generate-attrs 0.19.0] - 2026-12-09

This release removes the four attributes that had no effect. It is released with `facet_generate` 0.23.0. `facet` stays pinned at `=0.46.5`.

### 💥 Breaking Changes

- **The `branded`, `public`, `readonly` and `serialized_as` attributes are gone.** The grammar declared them, but no code in `facet_generate` read them. So `#[facet(fg::readonly)]` compiled and changed nothing in the generated code. Remove these attributes from your types. The generated code does not change. Every generated type is already public. For a type that serde writes as a different type, facet has its own `#[facet(proxy = ...)]` attribute. `facet_generate` does not read it yet [#244](https://github.com/redbadger/facet-generate/issues/244)
- **`Attr` is `#[non_exhaustive]`.** A `match` on `Attr` outside this crate must now have a wildcard arm (`_`). So a new attribute in a later release is not a breaking change [#244](https://github.com/redbadger/facet-generate/issues/244)

## [0.22.7] - 2026-12-04

This release has small fixes from a code review of 0.22.6. A Kotlin module with a type named `Throws` now builds with `BincodePlugin`. A field with `fg::bytes` keeps its doc comment. The C# Bincode `Deserialize` of a data enum counts container depth, as `Serialize` does. The doc tests build with any feature set. A newtype variant with a skipped payload is a unit variant, as in serde. A newtype struct with an opaque field gives a clear error when it is added. `Named` reads back what it writes. The Kotlin and C# installers write nothing when a plugin references a type that is not in the registry. They also do not check a namespace that an external package provides. A Kotlin plugin sees the real format of each variant. A tuple struct or a tuple variant with no fields left now builds in Kotlin and Swift. The Swift and TypeScript installers reject two names that become one identifier, as the Kotlin and C# installers do. With `BincodePlugin`, two Swift structs that hold each other by value now build. `CodeGeneratorConfig` has new methods that read its fields. Some public items are now deprecated, because version 0.23 removes them or makes them private. The generated C# changes for each enum with data, with no change in behaviour. `facet` stays pinned at `=0.46.5`, and this release works with `facet-generate-attrs` 0.18.0 and 0.18.1.

### 🚀 Features

- **`CodeGeneratorConfig` has read accessors for its fields.** The installer and the generator fill some fields of `CodeGeneratorConfig` from the registry, and plugins read them. Plugins also read the fields `indent` and `module_name`. Version 0.23 makes these fields private. The new methods `has_feature`, `features`, `used_format_types`, `referenced_namespaces`, `declared_type_names`, `registry_type_names` and `indent` read them. `is_enum` and `is_unit_enum` already read the two enum sets, and `module_name` already read the module name. A plugin can change to the methods before 0.23. The doc of each field names the method to use. The crate reads the fields only through these methods, and the output does not change [#313](https://github.com/redbadger/facet-generate/issues/313)

### 🐛 Bug Fixes

- **Kotlin: the `deserialize` function of a Bincode enum qualifies `@Throws`.** A type named `Throws` in the module shadows `kotlin.jvm.Throws`. The `bincodeDeserialize` function wrote `@kotlin.jvm.Throws` in this case. The `deserialize` function of an `enum class` or a `sealed interface` wrote `@Throws`, and the Kotlin build failed. This function now writes `@kotlin.jvm.Throws` too. The output for a module without a type named `Throws` does not change [#311](https://github.com/redbadger/facet-generate/issues/311)
- **Reflection keeps the doc comment of a `fg::bytes` field.** For a named struct field with `#[facet(fg::bytes)]`, reflection took the doc comment of the field type, not of the field. The doc comment of such a field was lost, so the generated code did not show it. Reflection now takes the doc comment of the field, as it does for every other field. The doc comment of a field without `fg::bytes` does not change [#304](https://github.com/redbadger/facet-generate/issues/304)
- **C#: the Bincode `Deserialize` of a data enum counts container depth.** The `Serialize` method of each variant record called `IncreaseContainerDepth` and `DecreaseContainerDepth`. The `Deserialize` method of the data enum did not, so the two directions did not agree. `Deserialize` now calls both methods around the read of the variant. The depth budget of the shipped runtime is `long.MaxValue`, so the behaviour with that runtime does not change. An `IDeserializer` with a smaller budget now counts each data enum. The generated C# changes for each enum with data. The `Deserialize{Variant}` methods and the enums with only unit variants do not change [#310](https://github.com/redbadger/facet-generate/issues/310)
- **The doc tests build with any feature set.** The 0.22.6 release made the crate build with one language feature, but the doc tests still needed all the features. Without them, the doc tests did not compile. With no features, 13 failed. With one language feature, 10 or 11 failed. Each example now builds only the code that the enabled features have. `just check-features`, which CI runs, now runs the doc tests with each language feature alone and with no features. The rendered docs and the public API do not change [#291](https://github.com/redbadger/facet-generate/issues/291)
- **A newtype variant with a skipped payload is a unit variant.** Reflection ignored `#[facet(skip)]` on the payload of a newtype variant. The generated code wrote and read the payload. serde writes and reads such a variant as a unit variant, so the JSON and the Bincode did not agree with Rust. Reflection now makes it a unit variant, as serde does. On the one field of a newtype struct, `skip` still has no effect, because serde also writes that field. Other output does not change [#312](https://github.com/redbadger/facet-generate/issues/312)
- **A newtype struct with an opaque field is an error when it is added.** For a newtype struct whose one field is `#[facet(opaque)]`, `build` failed with `problem reflecting type '"ROOT::Op"': incomplete reflection detected`. That message did not name the cause or the fix. Now `add_type` fails with a `ReflectionError` that says the field is opaque and what to do. The type still does not generate, because serde always writes the field of a newtype struct, and no generated type can agree with that. The message of every `ReflectionError` now shows the type name with one set of quotes, as in `'ROOT::Op'` [#307](https://github.com/redbadger/facet-generate/issues/307)
- **`Named` reads back what it writes, with its doc comment.** In a human-readable format such as JSON, `Serialize` writes a field or a variant as `{ name: [value, doc] }`. `Deserialize` read a bare value in place of the pair, so the read failed. In a binary format such as Bincode, `Deserialize` read the doc before the value, but `Serialize` writes the value first, so the read failed too. `Deserialize` now reads what `Serialize` writes, in both kinds of format, and keeps the doc comments. The human-readable form without a doc, `{ name: value }`, still reads, with an empty doc. The output of `Serialize` does not change [#318](https://github.com/redbadger/facet-generate/issues/318)
- **Kotlin and C#: `generate` writes nothing when a plugin references a type that is not in the registry.** The installer wrote the runtime files and created the source file of each module first. Then the generator checked the `referenced_types` of each plugin. When that check failed, `generate` returned an error and left files in the output directory. The installer now plans each module and runs every check before it writes a file. Input that failed still fails. For input with two faults, a different check can report first. The generated output and the public API do not change [#320](https://github.com/redbadger/facet-generate/issues/320)
- **Kotlin and C#: the installer does not check a namespace that an external package provides.** The Kotlin installer checked the tuple sizes and the identifiers of the whole registry. The C# installer checked the whole registry for an `Option<Option<T>>`. The whole registry includes each namespace that an external package provides. The installer does not generate those namespaces, so a fault there stopped `generate` for no reason. These checks now run only on the modules that the installer generates, as the other checks do. Input that generated before still generates, with the same output. The public API does not change [#321](https://github.com/redbadger/facet-generate/issues/321)
- **Kotlin: a plugin sees the real format of each variant.** The Kotlin emitter gives the plugin hooks a `VariantInfo` for each variant of a `sealed interface`. Its `format` was `VariantFormat::Struct` for every variant with data, so a newtype or tuple variant looked like a struct variant. `format` is now the format of the variant: `NewType`, `Tuple` or `Struct`. `fields` does not change: a newtype variant has one field named `value`, and a tuple variant has `field0`, `field1`, and so on. The docs of `VariantInfo` now say this, and say that only the Kotlin emitter gives a `VariantInfo`. The plugins in this crate do not read `format`, so the generated output does not change [#322](https://github.com/redbadger/facet-generate/issues/322)
- **Kotlin and Swift: a tuple struct or a tuple variant with no fields left builds.** A tuple struct with no fields, and a tuple struct or a tuple variant whose fields all have `#[facet(skip)]`, have no members. Kotlin wrote a `data class` with no parameters, and the Kotlin build failed. Swift wrote `case gone()` for such a variant, and the Swift build failed. Kotlin now writes a `data object`, as it does for a unit struct, and Swift writes `case gone`. The JSON is still `[]`, as serde writes it, and the Bincode still agrees with Rust. TypeScript and C# already built and round-tripped such types, so their output does not change. The output for every other type does not change [#315](https://github.com/redbadger/facet-generate/issues/315)
- **Swift and TypeScript: two names that become one identifier are rejected.** Swift writes a variant as a case in `lowerCamelCase`, and a field as a property in `lowerCamelCase`. So a variant `OnHold` and a variant renamed `"on_hold"` both became `case onHold`, and the Swift build failed with "invalid redeclaration of 'onHold'". Two fields of a struct or of a struct variant, such as `on_hold` and one renamed `"onHold"`, failed in the same way. TypeScript writes a constructor function `{enum}{Variant}` for each variant, such as `statusOnHold`. So two variants of one enum could get one function, and so could two enums in one module, such as `Http::RequestError` and `HttpRequest::Error`. A constructor function could also get the name of a match function or of a class, such as `matchStatus`. Two fields such as `default` and `default_` both became the constructor parameter `default_`. The TypeScript build failed with TS2451 or TS2300. The Swift and TypeScript installers and generators now reject such input before they write anything, as the Kotlin and C# installers do. Swift tells two cases with one name apart by their argument labels. So the check accepts two such cases if each has associated values and their labels are different. The serializers that the plugins write for such cases do not tell them apart [#328](https://github.com/redbadger/facet-generate/issues/328). TypeScript does not yet check a constructor function against the functions that a plugin writes, such as `serializeColor` [#327](https://github.com/redbadger/facet-generate/issues/327). The four languages now share this check. C# now reports two variants that become one record before two fields of a struct variant that become one property, as Kotlin does. Input whose generated code built before still generates, with the same output. For input with two faults, a different check can report first [#308](https://github.com/redbadger/facet-generate/issues/308)
- **Swift: a cycle of structs through a second struct builds with `BincodePlugin`.** A Swift struct is a value type. A struct that holds itself by value needs the `@Indirect` property wrapper on a member of the cycle. The emitter wrote `@Indirect` only on a field whose type had the simple name of its own struct. So two structs such as `A { b: Option<Box<B>> }` and `B { a: A }` got no `@Indirect`. The Swift build failed with "value type 'A' cannot have a stored property that recursively contains it". Cycles through three or more structs, newtype structs and tuple structs failed in the same way. The emitter now finds the members that need `@Indirect` one time for each module. A member that holds its own struct gets `@Indirect`, as before, and that breaks each cycle through it. Then each member on a cycle that is left gets `@Indirect`. An enum, an array, a set, a map or a fixed-size array breaks a cycle, as before. A field of type `other::Foo` in the struct `Foo` is not on a cycle, because the two types are in different namespaces. So this field no longer gets `@Indirect`. This changes output that already built, with no change in behaviour. For all other input that built with 0.22.6, the output does not change. With `JsonPlugin`, a cycle that no member holding its own struct breaks can still fail to build, now because `Indirect` is not `Codable`. That part of the issue waits for 0.23 [#309](https://github.com/redbadger/facet-generate/issues/309)

### ⚠️ Deprecations

Version 0.23 removes the items below, or makes them private. Each item with `#[deprecated]` gives a compiler warning from 0.22.7.

- **`CodeGeneratorConfig::comments`, `with_comments` and `DocComments` are deprecated.** Nothing reads them. The generators take each doc comment from the `Doc` of its format [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`CodeGeneratorConfig::package_manifest` and `with_package_manifest` are deprecated.** Nothing reads them. Use the `package_manifest` builder method of the `Installer` of each language [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`Format::unknown()` and `VariantFormat::unknown()` are deprecated.** Each one makes a `Variable` placeholder, and 0.23 removes the `Variable` variants. The `Default` value of each type is still a placeholder until 0.23 [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`FormatHolder::normalize`, `reduce` and `is_unknown` are deprecated.** Nothing in the crate calls `normalize` or `reduce`. `is_unknown` asks about a `Variable` placeholder, and 0.23 removes the `Variable` variants. An implementation of `FormatHolder` gives no warning, but a call does [#313](https://github.com/redbadger/facet-generate/issues/313)
- **0.23 removes `Format::Variable`, `VariantFormat::Variable` and the `Variable` type.** These items have no `#[deprecated]` attribute. Their docs say that 0.23 removes them [#313](https://github.com/redbadger/facet-generate/issues/313)
- **0.23 removes `From<&str> for QualifiedTypeName`.** This conversion splits a name at the first `.` or `_`, so `"my_type"` becomes the type `type` in the namespace `my`. Use `QualifiedTypeName::root` or `QualifiedTypeName::namespaced`. Rust cannot deprecate a trait implementation, so its doc gives this note [#313](https://github.com/redbadger/facet-generate/issues/313)
- **`CodeGeneratorConfig::indent` and `CodeGeneratorConfig::module_name` are deprecated as fields.** Version 0.23 makes these fields private. Read them with the methods `indent()` and `module_name()`. To set them, use `with_indent`, `new` and `with_parent`, as before. These three methods are not deprecated [#313](https://github.com/redbadger/facet-generate/issues/313)
- **0.23 makes the derived fields of `CodeGeneratorConfig` private.** These fields are `features`, `used_format_types`, `referenced_namespaces`, `unit_variant_enums`, `enum_type_names`, `declared_type_names` and `registry_type_names`. Read them with the accessors above. The fields have no `#[deprecated]` attribute [#313](https://github.com/redbadger/facet-generate/issues/313)

### 📝 Documentation

- **The plugin and Bincode docs agree with the code.** The hook table of the `plugin` module now lists `module_declarations`, `runtime_declarations` and `enum_variant_annotations`. The docs of `type_annotations` and `field_annotations` now say that only the Kotlin and C# emitters call them. The docs of `type_conformances` say that only the Swift and C# emitters call it. The `bincode` module docs said that `has_type_body` is always `true`. In C#, `BincodePlugin` returns `false` for an enum whose variants are all unit variants. The docs of `ContainerFormat` and `EnumTagging` were mixed together, and each type now has its own doc. The docs of the installer, the generator and the emitter now give one order: the installer calls the generator, and the generator calls the emitter. The code does not change [#313](https://github.com/redbadger/facet-generate/issues/313)

## [0.22.6] - 2026-12-02

This release lets a caller set the TypeScript version that the installer writes. It also makes the respelling of names public for plugins, through the new `Requalify` trait. Many inputs gave Kotlin, Swift, TypeScript or C# code that did not build. They now give code that builds, or generation fails before the installer writes anything. Reflection now returns an error for some types that caused a panic. The new API items are additions only, and for input that worked before, the output of `generate` does not change. `facet` stays pinned at `=0.46.5`, and this release works with `facet-generate-attrs` 0.18.0 and 0.18.1.

### 🚀 Features

- **TypeScript: the installer can set the TypeScript version.** The TypeScript `Installer` writes `typescript` as the one dev dependency in `package.json`, with the fixed range `^5.8.3`. The new builder method `typescript_version` sets a different range, for example `.typescript_version("^7.0.2")`. If the range is empty or has only whitespace, `generate` fails before it writes anything. A project can then build the generated package with its own TypeScript version, and a TypeScript upgrade needs no new release of facet-generate. The default stays `^5.8.3`, so the output does not change [#273](https://github.com/redbadger/facet-generate/issues/273)
- **Plugins can respell the enum sets, and respell names generically over the language.** To test one plugin hook without the generator, a test must respell the enum sets of the config, as the generator does. The function for this was not public, so Crux had a copy of it. The new trait `plugin::Requalify` has the functions `requalify`, `requalify_format` and `requalify_enums`. The language tags `Swift`, `Kotlin`, `TypeScript` and `CSharp` implement it, so code that is generic over the language can call `L::requalify`. Crux had its own trait for this too. `Swift::requalify_enums` respells the enum sets of a config, and `CSharpConfig::requalify_enums` does the same with the external namespace mappings of the `CSharpConfig`. The free `requalify` and `requalify_format` functions do not change. The docs of `EmitterPlugin::has_type_body`, `type_body` and `type_body_preamble` now tell which declarations each emitter asks `has_type_body` for. Kotlin and C# ask it for some declarations. Swift and TypeScript never ask it. The output does not change [#239](https://github.com/redbadger/facet-generate/issues/239)

### 🐛 Bug Fixes

- **Installers check reserved names before they write anything.** An installer rejects a type, variant or field name that the generated code cannot use, such as a Swift or C# field renamed to `"2nd"`. This check ran only when the installer generated each module, so the runtime files and some modules were already on disk when generation failed. The Kotlin, Swift, TypeScript and C# installers now check each module that they generate before they write anything. The error message does not change [#250](https://github.com/redbadger/facet-generate/issues/250)
- **Swift: a map key or set element that is not `Hashable` is rejected before anything is written.** This check ran while the generator wrote the module, so the runtime files and a partly written module file stayed on disk. The installer and the generator now do the check before they write anything. The error now names the type that holds the map or set. The old message also said that dictionaries are not `Hashable`, which is not correct. A dictionary is `Hashable` when its keys and values are, and the generator accepts it, for example `[[UInt32: UInt32]: UInt32]`. The new message gives the correct rule [#238](https://github.com/redbadger/facet-generate/issues/238)
- **C#: two fields that become the same property are rejected.** In `struct Foo { keys, keys_ }`, both fields become the property `Keys`. In `struct Keys { keys, keys_ }`, both become `Keys_`, because a property named like its struct gets a trailing underscore. Generation succeeded, but the C# build failed with a duplicate member error (CS0102). The installer and the generator now reject such a struct or struct variant before they write anything. The error names the two fields and the property. It also names the struct, or the enum and the struct variant, and the namespace of the type [#272](https://github.com/redbadger/facet-generate/issues/272)
- **C#: a variant named like its enum builds when the enum has data.** In `enum Event { Event(u32), Other }`, the variant `Event` became a record named `Event` inside the record `Event`, and the C# build failed (CS0542). The record for such a variant now gets a trailing underscore, so it is `Event.Event_`. The Bincode methods and the JSON converter use the new name. The Bincode variant index and the JSON tag (`"Event"`) do not change. A property of the record is compared with the new record name, so the field `holder` of the variant `Holder` in `enum Holder` becomes the property `Holder`. An enum whose variants are all unit variants is a C# `enum` and does not change. Any two variants of an enum with data that become the same record are now rejected before anything is written. Before, the C# build failed (CS0102). This includes `Other` and `Other_` in any enum, and `Event` and `Event_` in `enum Event`. The error names the two variants, the enum, the namespace of the enum and the record. The output for every other enum does not change [#270](https://github.com/redbadger/facet-generate/issues/270)
- **Reflection returns an error for some shapes that caused a panic.** A field of a type that reflection does not support, such as a raw pointer (`*const u8`), stopped the build script with a panic. Reflection now returns `Error::UnsupportedFieldType`, as it does for other types that it does not support, such as `Result`. This also applies when the field holds such a type, for example in a `Vec` or as a map key. `RegistryBuilder::format_of` has no field to name, so it returns `Error::ReflectionError` for such a type. A field whose type is a `#[facet(transparent)]` enum also caused a panic. Reflection now reflects that field as it does without the attribute [#225](https://github.com/redbadger/facet-generate/issues/225)
- **JSON: control characters in a wire name are escaped in Kotlin and Swift.** The Kotlin and Swift JSON plugins wrote a control character in a wire name, such as a `rename` that holds the character U+0001, as it was. They escaped only a newline, a carriage return and a tab. Swift does not compile a string literal with such a character. The Kotlin, Swift and C# JSON plugins now use one escaper. It writes a control character as `\u0001` in Kotlin and C#, and as `\u{1}` in Swift. The output for a wire name without control characters does not change [#223](https://github.com/redbadger/facet-generate/issues/223)
- **C#: with the JSON plugin, a tuple of more than twelve elements is rejected.** The JSON converter of a tuple uses `JsonHelpers.Tuple`, which stops at twelve elements. A tuple of thirteen elements from a hand-built registry generated code that did not build. With `JsonPlugin`, the C# installer and generator now reject such a tuple before they write anything, as the Kotlin installer does. Without `JsonPlugin`, a tuple of any length generates as before [#223](https://github.com/redbadger/facet-generate/issues/223)
- **Swift: a plugin without `Serde` does not add a `Serde` dependency.** With any plugin attached, the Swift installer made every target depend on the `Serde` target. Only `BincodePlugin` and `JsonPlugin` write that target, so a package with only a custom plugin did not build (`product 'Serde' required by package … not found`). A target now depends on `Serde` only when a plugin imports `Serde` for its module. The output with `BincodePlugin` or `JsonPlugin` does not change [#231](https://github.com/redbadger/facet-generate/issues/231)
- **TypeScript: the import of a `Url` external package names its `package.json` dependency.** For a `PackageLocation::Url` package, `package.json` names the dependency from the URL, for example `@example/geometry`. The import used the namespace (`"geometry"`), so the two did not agree when the package had a different name. The import now uses the dependency name. The `serde` runtime imports of `BincodePlugin` and `JsonPlugin` use it too. As before, the import does not use the `module_name` of a `Url` package. C# reads that field as the `NuGet` package ID. The dependency name now ignores a `?` query, a `#` fragment, trailing slashes and a `.git` suffix in the URL. When the URL gives the namespace as the package name, the output does not change [#242](https://github.com/redbadger/facet-generate/issues/242)
- **Kotlin: a companion file that imports a name the module imports compiles.** The generator puts the module's imports in front of each companion file. If the contents of a companion file also imported a class, such as `com.novi.serde.Bytes`, the file had two imports of `Bytes`. Kotlin 2 rejects this ("Conflicting import: imported name 'Bytes' is ambiguous"). The `import` lines at the top of the contents now go into the header, where each import occurs once. Only blank lines and `//` comments can come before them. The header writes each import without its trailing `;` and its `//` comment. An import of a class from the companion file replaces a module import of a different class with the same name. Swift and C# companion files do not change [#135](https://github.com/redbadger/facet-generate/issues/135)
- **C#: two unit variants that become the same `enum` member are rejected.** An enum whose variants are all unit variants is a C# `enum`. Each member is the variant name in UpperCamelCase, without a trailing underscore. So in `enum Color { Color, Color_ }`, both variants became the member `Color`. Generation succeeded, but the C# build failed with a duplicate member error (CS0102). The installer and the generator now reject such an enum before they write anything. The error names the two variants, the enum, the namespace of the enum and the member. The output for every other enum does not change [#282](https://github.com/redbadger/facet-generate/issues/282)
- **C#: the Bincode methods of a data enum use the name of its record.** The record of a data enum has the Rust name in UpperCamelCase, for example `MyEvent` for `#[facet(rename = "my_event")]`. The Bincode methods of the record used the Rust name as their return type (`my_event`), so the C# build failed. The methods now return `MyEvent`. The output for an enum whose name is already in UpperCamelCase does not change [#289](https://github.com/redbadger/facet-generate/issues/289)
- **C#: LINE SEPARATOR and PARAGRAPH SEPARATOR in a wire name are escaped.** C# reads U+2028 and U+2029 as new lines, so a string literal that holds one does not build (CS1010). The C# JSON plugin wrote these characters as they were, for example in a `[JsonPropertyName]` attribute. It now writes them as `\u2028` and `\u2029`. Kotlin and Swift string literals can hold both characters, so their output does not change [#290](https://github.com/redbadger/facet-generate/issues/290)
- **TypeScript and Swift: the installer skips a module only when an external package provides its namespace.** The Kotlin and C# installers decide from the namespace of the module. The TypeScript and Swift installers compared the module name with the external namespaces. So a root config named like an external namespace, for example `CodeGeneratorConfig::new("kit")` with an external package for `kit`, was skipped. Such a config can come only from a direct call to `install_module`. The TypeScript and Swift installers now decide from the namespace too, so `install_module` writes such a config. The output of `generate` does not change [#284](https://github.com/redbadger/facet-generate/issues/284)
- **Kotlin: the artifact name of a `Url` external package ignores the suffixes of the URL.** For a `PackageLocation::Url` package, `build.gradle.kts` names the artifact from the last segment of the URL. A trailing `/`, a `.git` suffix, a `?` query or a `#` fragment gave an empty or incorrect name, for example `implementation(":1.0.0")`. The installer now removes them before it reads the name, as the TypeScript installer does for the npm name. If the URL gives no name, the artifact name is the namespace. The output for a URL without these suffixes does not change [#292](https://github.com/redbadger/facet-generate/issues/292)
- **The crate builds without warnings with one language feature.** With only one of the features `kotlin`, `swift`, `typescript` and `csharp`, or with no features, some internal items had no use. A build with `-D warnings` failed, and a build without it gave warnings. Each such item now builds only with the features that use it. CI now runs clippy with each language feature alone and with no features. The public API and the output do not change. The doc tests still need all the features [#291](https://github.com/redbadger/facet-generate/issues/291)
- **Swift: the generator agrees on `Hashable` when the config has a parent.** Without the installer, the generator decided the `Hashable` and `Equatable` conformance of a module twice. The check of map keys and set elements used the registry as it was given. The declarations used the registry after the generator respelled each ROOT reference, for example as `Example.Shared`. That name is not in the registry, so the generator took the type to conform. For example, a ROOT `Shared` holds a native tuple, so it is not `Hashable`. In the `geo` module, `Point { s: Shared }` was only `Equatable`, but `Holder { p: Point }` was `Hashable`, and the Swift build failed ("type 'Holder' does not conform to protocol 'Hashable'"). The generator now decides the conformance once, before it respells the registry, and uses it for the check and the declarations. So `Holder` is now only `Equatable`. The installer gives the generator the conformance of the whole registry, so its output does not change. The output for a config without a parent does not change [#293](https://github.com/redbadger/facet-generate/issues/293)

### 📝 Documentation

- **The plugin docs say when a plugin must requalify a name.** This makes the 0.22.0 highlight about `requalify` exact. The formats in `EmitContext` are already requalified. A name or format that a plugin gets from anywhere else is in registry spelling. Examples are the name of `ctx.container`, a `QualifiedTypeName` that the plugin built and a format from `RegistryBuilder::format_of`. The guide section "Naming references correctly" now says that a plugin must requalify such a name exactly once. The plugin must do this before it writes the name as a type reference or gives it to a helper such as `is_enum`. The container's own name stays bare where it is the name of the declaration. The section also tells what a second `requalify` does in each language. The docs of `EmitterPlugin` and `EmitContext` give a summary and link to the section [#261](https://github.com/redbadger/facet-generate/issues/261)
- **The `runtime_files` docs say what an external `serde` package does.** If the installer has an external package for the `serde` namespace, it writes the runtime files of no plugin, a third-party plugin included. The external package must supply each runtime that the plugins need [#257](https://github.com/redbadger/facet-generate/issues/257)

## [0.22.5] - 2026-11-27

This release lets a caller tell an installer not to write the package manifest. It also lets generated C# use types from the CLR namespace of a different project. C# generation now accepts a struct field named like its struct. The new API items are additions only, and the output for input that worked before does not change. `facet` stays pinned at `=0.46.5`. This release works with `facet-generate-attrs` 0.18.0 and 0.18.1.

### 🚀 Features

- **Installers can leave out the package manifest.** The Kotlin, Swift, TypeScript and C# installers each have a new builder method, `package_manifest`. With `.package_manifest(false)`, `generate` writes the runtime and the sources, but not `build.gradle.kts`, `Package.swift`, `package.json` or the `.csproj` file. The default is `true`, so the installers write the manifest as before. If the project around the generated sources has its own manifest, use this option. For example, Crux adds the Kotlin output directory as a source root of its own Gradle project. Kotlin 2.4 then tried to compile `build.gradle.kts` in that directory as a script, and the build failed. `make_manifest` still returns the manifest text. The installers do not delete files. With `false`, an installer does not delete a manifest that an earlier run wrote, so the caller must delete it. With `false`, the Swift installer also accepts an external package at a `PackageLocation::Url` with no `version`, because only the manifest uses the version. This change does not move the Kotlin sources into `src/main/kotlin` ([#241](https://github.com/redbadger/facet-generate/issues/241))

- **C#: external types can use the CLR namespace of a different project.** The new `Installer::external_namespace` maps a Rust namespace to the full CLR namespace of an external package, for example `Company.Contracts.Geometry`. The mapping does not change the NuGet package ID. The low-level generator takes the same mappings in the new `csharp::CSharpConfig`, through its `external_namespace` method and the new `CSharpCodeGenerator::with_csharp_config`. A custom plugin uses `CSharpConfig::requalify` and `CSharpConfig::requalify_format` to qualify the types that it reflects itself. References in declarations, Bincode helpers and JSON converters keep the casing of the mapped namespace and start with `global::`. Two generated projects can now have different root namespaces and use one external `serde` runtime. The installer and the generator check each mapping before they write files. They reject a CLR namespace that is not a dotted list of plain CLR identifiers, for example one with whitespace, a comment or a source Unicode escape. They also reject a mapping for a namespace that they generate. The installer rejects a mapping that makes an external CLR type name the same as a generated type or namespace. A plugin reports the runtime types that it installs with the new `EmitterPlugin::runtime_declarations` method, so that this check includes them. The default implementation returns no types. A namespace without a mapping keeps its qualification [#240](https://github.com/redbadger/facet-generate/issues/240)

### 🐛 Bug Fixes

- **C#: a struct's property named like the struct is renamed, not rejected.** C# does not allow a member named like the type that contains it (CS0542). A field named like its own struct, such as `keys` in `struct Keys { keys: Vec<String> }`, stopped generation with an error. The same occurred for a newtype struct named `Value` and a tuple struct named `Field0` or `Field1`. Such a property now gets a trailing underscore, as for a variant's property ([#202](https://github.com/redbadger/facet-generate/pull/202)). The backing field is `_keys_`, from which the MVVM toolkit makes the property `Keys_`. The bincode methods and the JSON converter use the new name. The JSON key is still the wire name (`keys`), and the output for every other struct does not change. The generator no longer rejects a field named like its type in C#. A variant named like its own enum, such as `Event` in `enum Event { Event(u32) }`, still does not build (CS0542) when the enum has data [#268](https://github.com/redbadger/facet-generate/issues/268)
- **C#: the errors for forbidden Bincode runtime names give the runtime namespace.** An error for a type named like a Bincode runtime type, such as `BincodeHelpers`, now names `Facet.Runtime.Bincode` [#240](https://github.com/redbadger/facet-generate/issues/240)

## [0.22.4] - 2026-11-17

This release removes rustdoc link syntax from the doc comments in generated Swift, Kotlin, TypeScript and C# code. It is a patch release with no API change. `facet` stays pinned at `=0.46.5`. This release works with `facet-generate-attrs` 0.18.0 and 0.18.1.

### 🐛 Bug Fixes

- **Doc comments in generated code no longer contain rustdoc links.** The generators and each public `write_doc` function wrote rustdoc link syntax to the generated code as it was. A doc then showed text such as ``[`Value::None`](crate::protocol::Value::None)``, and reference definitions such as ``[`Value::None`]: crate::protocol::Value::None``. The Rust items to which these links point do not exist in Swift, Kotlin, TypeScript or C#. A link to a Rust item now becomes its text, for example `` `Value::None` ``. The generators remove each reference definition line. A link to a URL stays a link. In Swift, Kotlin and TypeScript it becomes an inline Markdown link, `[text](url)`. In C# it becomes `text (url)`, because C# doc comments do not use Markdown. Code spans, fenced code blocks and brackets that are not links, such as `[0, 1]`, do not change [#267](https://github.com/redbadger/facet-generate/pull/267)

## [0.22.3] - 2026-11-03

This release fixes a crash in the Swift runtime on 32-bit Apple targets. It also makes the C# installer write the NuGet dependencies of plugins into the generated project file. It is a patch release with no API change. `facet` stays pinned at `=0.46.5`. This release works with `facet-generate-attrs` 0.18.0 and 0.18.1.

### 🐛 Bug Fixes

- **Swift: the bincode length limit no longer crashes on 32-bit targets.** The Swift runtime that facet_generate installs declared `MAX_LENGTH` as `1 << 31 - 1` in `BincodeSerializer` and `BincodeDeserializer`. Swift applies `<<` before `-`, so the value was `(1 << 31) - 1`. On a 32-bit target, `Int` has 32 bits, and `1 << 31` overflows it. The app stopped with "arithmetic overflow" the first time it serialized or deserialized a value. This hit 32-bit Apple targets such as the `arm64_32` Apple Watch Series 4 to 8. 64-bit targets were not affected. `MAX_LENGTH` is now `Int(Int32.max)`, which is the same value and fits in `Int` on 32-bit and 64-bit targets [#264](https://github.com/redbadger/facet-generate/pull/264)
- **C#: the generated project file now includes the NuGet dependencies of plugins.** The Kotlin, Swift and TypeScript installers already write each plugin's `manifest_dependencies()` into the package manifest. The C# installer did not, so a plugin had no way to add a NuGet package to the `.csproj` file. A plugin now returns each entry as a `<PackageReference ... />` element, and the installer writes it into the project file. The installer indents each line of an entry, and writes a `PackageReference` that occurs more than once only one time [#263](https://github.com/redbadger/facet-generate/pull/263)

## [0.22.2] - 2026-10-24

This release fixes the doc comments in generated Kotlin, TypeScript, C# and Swift code, and how the C# installer uses an external `serde` package. It also adds a public `write_doc` function to each language module, for plugins to use. `facet` stays pinned at `=0.46.5`. This release works with `facet-generate-attrs` 0.18.0 and 0.18.1.

### 🚀 Features

- **Plugins can write doc comments in the same form as the generated code.** Each language module now has a public `write_doc` function: `facet_generate::generation::kotlin::write_doc`, `typescript::write_doc`, `csharp::write_doc` and `swift::write_doc`. It takes the `&mut dyn IndentWrite` that a plugin hook gets and the lines of a doc, and writes them at the current indentation. The generators use the same functions, so a plugin's doc comments get the same syntax and escapes as the generated ones. The Swift generator now also removes blank lines at the start and the end of a doc, and the stray `///` line before a `- Parameters:` list that came from them [#259](https://github.com/redbadger/facet-generate/pull/259)

### 🐛 Bug Fixes

- **C#: an external `serde` package supplies the whole runtime.** The C# installer wrote the runtime whatever external packages were configured, unlike the other languages. A project with an external `serde` package now gets no `Facet/Runtime` files, `Unit.cs` included, and uses the runtime of that package. Before, a facet-generated runtime referenced as that package declared each runtime type a second time. A `()` field then bound to the local `Unit`, which the external serializers do not accept, so the project did not compile (CS0436, CS1503, CS0029) [#232](https://github.com/redbadger/facet-generate/issues/232), [#254](https://github.com/redbadger/facet-generate/pull/254)
- **Kotlin and TypeScript doc comments use `/** ... */`, and C# doc comments are XML doc comments.** The Kotlin and TypeScript generators wrote each Rust doc comment as `///` lines. KDoc, TSDoc and JSDoc ignore `///` lines, so Dokka, TypeDoc, IDE hover and `.d.ts` files did not show the text. These generators now write a `/** ... */` block, and a doc of one line becomes `/** Text. */`. Each `*/` in the text becomes `*\/` (and in Kotlin each `/*` becomes `/\*`), so the text cannot end the comment. The C# generator now puts the text in a `<summary>` element and escapes `&`, `<` and `>`. Before, a type such as `Option<String>` in a doc comment caused a CS1570 warning when documentation generation was on [#259](https://github.com/redbadger/facet-generate/pull/259)
- **Generated code keeps the doc comments of fields and variants.** Some generators did not write the doc comment of a field or a variant. The TypeScript generator now writes the doc of each struct field before its property. It writes the doc of each variant on the tag property of its union member, and on its constructor function (for example `colorsGreen`). TypeScript editors show the doc of a property, but they do not show a doc before a union member. The doc of each field of a struct variant goes on the property of that field. The C# generator now writes the docs of the fields of a struct variant as `<param>` elements on the record of the variant. If one field has a doc, each field gets a `<param>` element, so the compiler does not warn (CS1573). The Swift generator now writes the docs of the fields of a struct variant in a `- Parameters:` list on the `case` [#259](https://github.com/redbadger/facet-generate/pull/259)

## [facet-generate-attrs 0.18.1] - 2026-10-24

A patch release of `facet-generate-attrs` (0.18.1). It has no API change. `facet` stays pinned at `=0.46.5`.

### 🚀 Features

- **`facet-generate-attrs` builds for no_std targets.** The crate is now `#![no_std]`. It depends on `facet` without the default features and with `alloc`, so it no longer enables `facet/std` for the whole build. A firmware crate can use `#[facet(fg::...)]` attributes, and it does not have to put each attribute behind a `std` feature. CI checks the crate for `thumbv7em-none-eabihf`

### 📝 Documentation

- **The `facet-generate-attrs` crate docs now say to depend on it directly.** They said that users should depend on `facet_generate` only. The README and the `facet_generate` docs say that a crate that uses the `#[facet(fg::…)]` attributes must depend on `facet-generate-attrs` directly, because the attributes expand to paths in `facet_generate_attrs`. The crate docs now say the same, and also say that the crate is `no_std`

## [0.22.1] - 2026-10-11

This release adds a plugin hook for code that has to come after a module's types. `facet` stays pinned at `=0.46.5`, and `facet-generate-attrs` is unchanged at 0.18.0.

### 🚀 Features

- **`EmitterPlugin::module_footer`** lets a plugin write code at the end of a module, after every type and every `after_type` output. It runs once per module, in the order the plugins were registered, and the default writes nothing. Use it for code that must come after the types it uses, such as a TypeScript class, which can't be used before its declaration has run. It runs for namespaced modules too, so a plugin that wants only one module checks `config.generates(..)` or `config.namespace` [#255](https://github.com/redbadger/facet-generate/pull/255)

### ⚙️ Miscellaneous Tasks

- Fixed the new lints from clippy and rustdoc 1.99: `assert!(x.is_empty())` in tests is now an equality assertion, and intra-doc links no longer repeat a target their label already resolves to [#255](https://github.com/redbadger/facet-generate/pull/255)

## [0.22.0] - 2026-09-27

This release makes generated code compile across namespaces, makes JSON match Rust's `serde_json`, and turns silently wrong output into errors. It comes with a [guide](https://docs.rs/facet_generate/latest/facet_generate/guide/index.html) on docs.rs.

- **References across namespaces compile in every language**: from the root namespace into a named one, from a named namespace back to the root, and between two named namespaces. Reflection names every reference the way its type is registered, whatever wraps it, and rejects a reference to a type that isn't registered.
- **JSON matches Rust.** The `JsonPlugin` in Kotlin, C# and TypeScript reads and writes the JSON that Rust's `serde_json` does, and Swift JSON now builds and does the same.
- **Errors instead of code that doesn't compile.** Generation checks namespaces before writing anything, and rejects one that collides with a type, the root package, another namespace or a builtin. Swift rejects a cycle between targets, which SwiftPM can't build. Reflection rejects a field whose type it can't generate, which it used to leave out, and an `#[facet(untagged)]` enum, which it generated as externally tagged. Generation also rejects a few shapes a language can't express: a rename starting with a digit in Swift and C#, an `Option<Option<T>>` in C#, and a Swift external package at a URL with no version.
- **Plugins** get each generator's `requalify` and `requalify_format`, so they can name a type the way the emitter does, and can declare the types they name, so the module imports them.
- **Kotlin** tuples of four to twelve elements are now the runtime's `Tuple4` to `Tuple12`, and **bincode** writes a `char` as Rust does in C#, Swift and TypeScript.

Some output that already compiled changes:

- Kotlin and C# JSON use the new wire format, so JSON stored in the old one won't decode.
- A C# `char` is now a `string`.
- Builtin shadowing in C# and Swift, and the namespace of a type held by a namespaced transparent wrapper, change slightly.
- A small tidy of the public API removes, renames or hides a few items.

See Breaking Changes for each. The enum fix below is also available for the 0.19 line as [0.19.1](#0191---2026-09-23). `facet` stays pinned at `=0.46.5`, and `facet-generate-attrs` is unchanged at 0.18.0.

Reported downstream as [redbadger/crux#603](https://github.com/redbadger/crux/issues/603).

### 💥 Breaking Changes

- **`CodeGeneratorConfig::enum_type_names` and `unit_variant_enums` are now `BTreeSet<QualifiedTypeName>`** instead of `BTreeSet<String>`. They're keyed by qualified name, and they cover every enum in the registry, not just the current module's. Query them with the new `CodeGeneratorConfig::is_enum(&QualifiedTypeName)` and `is_unit_enum`, passing the name as the emitter sees it (after the generator rewrites references) [#155](https://github.com/redbadger/facet-generate/pull/155)
- **`CodeGeneratorConfig` gained a public `registry_type_names: BTreeSet<QualifiedTypeName>` field**: every container in the registry that the module was split from. A struct literal of `CodeGeneratorConfig` needs the new field [#155](https://github.com/redbadger/facet-generate/pull/155)
- **`CodeGeneratorConfig` gained a public `namespace: Namespace` field**: the namespace whose types the module generates, set when the registry is split into modules. Ask it with the new `CodeGeneratorConfig::generates(&QualifiedTypeName)`, which says whether the module generates a given type, so a plugin can pick its module without copying the language's module-naming rules. `CodeGeneratorConfig::new` sets it to the root namespace. A struct literal of `CodeGeneratorConfig` needs the new field [#173](https://github.com/redbadger/facet-generate/pull/173)
- **The Swift installer rejects a cycle between targets.** If the root target and a namespace reference each other, or two namespaces do, SwiftPM can't build the package, whatever the imports. That's the usual shape when a root `ViewModel` holds namespaced types that refer back to root types. Until now, generation succeeded and wrote a `Package.swift` that SwiftPM rejected. It now fails with an `InvalidInput` error naming the types on each edge, and suggests moving the shared types into a namespace of their own. It doesn't write `Package.swift`. **Code generation that calls the Swift installer now fails for such a registry** [#165](https://github.com/redbadger/facet-generate/pull/165)
- **`Error` gained a `DanglingTypeReference` variant**: `RegistryBuilder::build` now fails if a type reference names no registered container, giving the referring container, the field and the missing name. A dangling reference is always a reflection bug, so please report one. The check turns it into an error at reflection, where it used to become generated code that doesn't compile. It adds a variant to the exhaustive `Error` enum [#169](https://github.com/redbadger/facet-generate/pull/169)
- **Generation rejects a namespace that collides with a type, the root package or another namespace**: each installer now checks, before writing anything, that every module gets its own identifier and file, and that no type in scope hides a namespace's qualifier. Each of these used to produce code that didn't compile, or lost a module's source when two modules were written to one file. They now fail with an `InvalidInput` error naming both sides and suggesting `#[facet(rename = "...")]` or a different namespace. That covers a root `Kv` beside namespace `kv` (Swift, TypeScript, C#); a namespace `Kit` beside a class `Kit` (Kotlin, C#); namespaces that case-convert to the same module or to the root package's (`app` in package `App`, or `kv` and `Kv`), with file names compared case-insensitively on every platform; a type named like the first segment of a qualified reference, such as `Example` in package `Example`; and, in C#, a namespace named after a builtin the generated code writes bare (`unit` becoming `Example.Unit`). A namespace spelled exactly like the root package is still merged into it [#153](https://github.com/redbadger/facet-generate/issues/153), [#184](https://github.com/redbadger/facet-generate/pull/184)
- **TypeScript and Swift also reject a namespace that shadows a builtin**, as C# does for `unit`. In TypeScript, a namespace can't be imported as a global that the plugins' code constructs in that module: `Map` (for a map field), or `Error` or `Uint8Array` (for an enum or a UUID). A module named `serde` is also rejected when a plugin installs the `serde/` runtime, because `./serde` would find the module instead. In Swift, a namespace can't become a module named like a standard-library type, such as `String`, `Error` or `Result`. Swift looks a qualifier up as a type first, so `String.Foo` means `Swift.String.Foo` and the module can't be qualified at all. Swift also rejects a module named `Swift` or `Serde`, or one named after an SDK module that `Foundation` loads (`System`, `Darwin`, `Combine` and others) when the package imports `Foundation`. A target of that name makes a module dependency cycle. Each of these used to produce code that didn't compile. Now generation fails with #153's `InvalidInput` error [#185](https://github.com/redbadger/facet-generate/issues/185), [#187](https://github.com/redbadger/facet-generate/pull/187)
- **Generation rejects a package name that is also an external package's namespace.** A namespace spelled exactly like the root package is merged into the root module. So with package `shared` and an external namespace `shared`, the module would be both generated and provided externally. Until now, TypeScript and Swift silently dropped the ROOT types, and C# and Kotlin wrote the external types a second time. All four installers now fail with an `InvalidInput` error before writing anything [#186](https://github.com/redbadger/facet-generate/issues/186), [#194](https://github.com/redbadger/facet-generate/pull/194)
- **Kotlin JSON now matches the JSON Rust reads and writes.** The Kotlin `JsonPlugin` used kotlinx.serialization's own conventions. Properties were keyed by their camelCase names. Data enums were written as `{"type":"Variant",…}`. Newtypes were `{"value":x}`, and tuples and tuple structs were objects. A null optional field was left out, and bytes were signed. So Kotlin couldn't exchange JSON with a Rust `serde_json` core beyond flat structs. It now writes serde_json's format, as #157 did for Swift. Every property is keyed by the registry's wire name with `@SerialName`, and data enums follow the registry's tagging: external (`{"Variant":…}`), internal (`#[facet(tag)]`) or adjacent (`#[facet(tag, content)]`). Newtype structs are their inner value, and tuples and tuple structs are arrays. Unit structs and `()` are `null`, an optional field is written as `null`, bytes are numbers from 0 to 255, and 64- and 128-bit integers are exact. Types kotlinx can't derive this way get a nested `JsonSerializer`, built on a new runtime file, `com/novi/serde/JsonCoding.kt`. An external serde package must now provide that file too. A variant class is no longer `@Serializable` on its own: encode it through its enum. Structs with an optional field opt in to `ExperimentalSerializationApi` for `@EncodeDefault`. serde ignores unknown keys, so configure your `Json` with `ignoreUnknownKeys = true` to match it. **JSON stored or exchanged in the old format won't decode.** Kotlin plugins now get the real container in `type_annotations` and `type_body`, and Kotlin now calls `field_annotations`. A round trip against serde_json covers every shape [#182](https://github.com/redbadger/facet-generate/issues/182), [#195](https://github.com/redbadger/facet-generate/pull/195)
- **C# JSON now matches the JSON Rust reads and writes.** The C# `JsonPlugin` put `[JsonPropertyName]` on the private backing field, which System.Text.Json ignores, so properties were written in PascalCase. Data enums were written as `{"type":"Variant",…}`. Newtypes were objects, `byte[]` was base64, and renamed unit variants weren't honoured. Every generated type now carries `[JsonConverter(typeof({Type}JsonConverter))]`, and a converter written beside the type writes serde_json's format. Fields are keyed by the registry's wire names, and data enums follow its tagging: external, internal or adjacent. Newtypes are their inner value, and tuples and tuple structs are arrays. Unit structs and `()` are `null`, and an optional field is written as `null`. Bytes are numbers from 0 to 255, 64- and 128-bit integers are exact, and non-finite floats are `null`. Map keys are stringified as serde_json does them, including integer, bool and newtype keys. Unknown keys are ignored, as in serde, and no `JsonSerializerOptions` are needed. The converters ignore naming policies. The runtime gains `JsonHelpers.cs`, with the public types `JsonHelpers`, `JsonEnum` and `JsonVariantReader`. `JsonSerde.Options` no longer registers `JsonStringEnumConverter`. A variant record serialized by its own type bypasses the converter, so serialize it through its enum. **JSON stored or exchanged in the old format won't decode.** C# plugins' `type_annotations` is now called for structs and unit structs as well. A round trip against serde_json covers every shape [#182](https://github.com/redbadger/facet-generate/issues/182), [#196](https://github.com/redbadger/facet-generate/pull/196)
- **TypeScript JSON now works, and matches the JSON Rust reads and writes.** The TypeScript `JsonPlugin` used to generate bincode's positional `serialize(serializer)` calls, and installed no JSON runtime, so its output couldn't produce or read JSON at all. Each class now has static `toJson` and `fromJson`, which convert to and from serde_json's shapes, and `jsonSerialize` and `jsonDeserialize`, which go to and from text. Each enum has the free functions `toJson{E}`, `fromJson{E}`, `jsonSerialize{E}` and `jsonDeserialize{E}`. `JSON.stringify` and `JSON.parse` do the text. Fields are keyed by the registry's wire names, and data enums follow its tagging: external, internal or adjacent. Newtypes are their inner value, and tuples and tuple structs are arrays. Unit structs and `()` are `null`, bytes are numbers from 0 to 255, and map keys are stringified as serde_json does them. Unknown keys are ignored. 64- and 128-bit integers are exact. They're read through the `JSON.parse` reviver's `context.source` and written with `JSON.rawJSON`, **which need Node 21+, Deno 1.37+, Chrome 114+, Safari 18.4+ or Firefox 135+**. On an older engine, only a value beyond 2^53 throws, with an error saying why. The plugin installs a new runtime file, `serde/json.ts`, in place of the bincode serde files. An external serde package must provide `json.ts` too. Separately, a field whose wire name isn't a TypeScript identifier, such as `with-dash`, is now declared as a quoted property, whichever plugin is used. That output didn't compile before, and bincode's code for such a field still doesn't. A round trip against serde_json covers every shape [#175](https://github.com/redbadger/facet-generate/issues/175), [#198](https://github.com/redbadger/facet-generate/pull/198)
- **Swift and TypeScript reject more namespaces that shadow a name in scope**, extending the #185 entry above. In Swift, a module can't be named like a type that Foundation brings into scope, such as `Data`, `Date`, `Locale` or `DispatchQueue`. That applies only in a module that imports `Foundation` itself, which is one with a UUID. The 366 names were generated from the SDK and checked against the compiler. A Swift module also can't be named like a type in the `Serde` runtime that its plugins install, such as `Serializer` with bincode or `JsonKey` with JSON. That list is read from the runtime sources, so it can't drift. The standard-library list now includes `_StringProcessing`, which every Swift file imports, so `regex` is rejected. In TypeScript, a namespace can't be imported under a name the module already imports or declares, such as `Serializer` from the plugin's runtime, the exported `Uuid` alias, or bincode's `HEX` helper. That's checked against what the module actually contains. Each of these used to produce code that didn't compile [#192](https://github.com/redbadger/facet-generate/issues/192), [#203](https://github.com/redbadger/facet-generate/pull/203)
- **Kotlin: tuples of four to twelve elements are the runtime's `Tuple4` to `Tuple12`, and a longer one is rejected.** A tuple of four or more elements was written as an `NTupleN` that nothing declared, so it didn't compile with either plugin. It's now the serde runtime's `TupleN`, which a module imports only when it holds a tuple of that length. The runtime already had `Tuple4` to `Tuple6`, and gains `Tuple7` to `Tuple12`. `JsonCoding.kt` gains `JsonTuple4Serializer` to `JsonTuple12Serializer`, which write a tuple as an array, as serde_json does. An external serde package must now provide the new files and serializers too. Twelve is as far as `facet` reflects a tuple (with its `tuples-12` feature, and four without it), so only a hand-built registry has a longer one. That now fails with an `InvalidInput` error naming the type that holds it, before anything is written. A type named `Tuple4` to `Tuple12`, or `JsonTuple4Serializer` to `JsonTuple12Serializer`, is rejected only in a module that holds a tuple of that length, and `NTuple4` to `NTuple6` are no longer reserved. `Feature` gains `Tuple(usize)`. Runtime round trips against Rust bincode and serde_json cover a 4- and a 12-tuple [#129](https://github.com/redbadger/facet-generate/issues/129), [#209](https://github.com/redbadger/facet-generate/pull/209)
- **C#: a `char` is now declared as a `string`**, under every plugin and with none. A C# `char` is one UTF-16 code unit, so it can't hold a Rust `char` outside the BMP, such as an emoji. A `string` can hold any Unicode scalar value. Bincode and JSON throw if it holds anything but exactly one: bincode throws a `SerializationError` when writing and a `DeserializationError` when reading, and JSON throws a `JsonException` both ways. JSON still writes a `char` as a string holding that one scalar, as `serde_json` does, as a value and as an object key. An `Option<char>` is now a `string?`, a reference type, where it was a `char?`. Code that sets or reads these properties needs strings in place of `char`s, `"a"` for `'a'`. Each module with a `char` declares the helper classes `CharSerde` (bincode) and `JsonCharConverter` (JSON), so generation rejects a type of either name in a registry with a `char` [#213](https://github.com/redbadger/facet-generate/issues/213), [#216](https://github.com/redbadger/facet-generate/pull/216)
- **The public API is tidier before 0.22 ships.** `plugin::write_from_plugins` is removed, since nothing called it; loop over the plugins instead. `swift::normalize_path` is no longer public. `kotlin::property_name` is now `kotlin::field_name`, matching `swift::field_name`: both give the member name the emitter writes for a field. `typescript::param_name` keeps its name, because it isn't the same thing: a TypeScript property keeps the Rust name, and only a parameter or local bound from it is renamed. The Kotlin and C# generators now check each plugin's `referenced_types` too, as Swift and TypeScript already did, so a plugin naming a type that isn't in the registry now fails generation there with an `InvalidInput` error. They still use the names for nothing else, as they write references fully qualified. The installers' `install_serde_runtime` and `install_bincode_runtime` are hidden from the docs. Only the tests call them, and they differ from language to language [#219](https://github.com/redbadger/facet-generate/pull/219)
- **Reflection rejects a field whose type can't be generated.** A field of a type that facet_generate doesn't support was left out of the generated type without a word, however it was wrapped. That includes `Result<T, E>`, `url::Url`, chrono's `NaiveDate`, `NaiveDateTime` and `DateTime<FixedOffset>` (only `DateTime<Utc>` is supported), `std::time::Duration` and `PathBuf`. The generated type then lacked the field, so a bincode round trip broke, and so did JSON with the field required. `RegistryBuilder::add_type` now fails with a new `Error::UnsupportedFieldType`, naming the container (or `Enum::Variant`), the field, its type and the unsupported type within it. Mark such a field `#[facet(skip)]` or `#[facet(opaque)]` to leave it out as before. A newtype struct of one used to fail at `build` with "incomplete reflection detected", and now fails at `add_type` with the new error. It adds a variant to the exhaustive `Error` enum [#235](https://github.com/redbadger/facet-generate/issues/235), [#245](https://github.com/redbadger/facet-generate/pull/245)
- **Reflection rejects an untagged enum.** `#[facet(untagged)]` was ignored, so the enum was generated as externally tagged, which doesn't read or write what serde does for an untagged enum. `RegistryBuilder::add_type` now fails with a new `Error::UntaggedEnum` naming the enum, whether it's added itself or reached through a field. Untagged enums aren't supported, so use an external, internal or adjacent representation. It adds a variant to the exhaustive `Error` enum [#234](https://github.com/redbadger/facet-generate/issues/234), [#245](https://github.com/redbadger/facet-generate/pull/245)
- **A variant or field renamed to a name that isn't an identifier is rejected where it can't be written.** Swift and C# now reject a variant or field whose `#[facet(rename = "...")]` starts with a digit, such as `"2fa"`: casing keeps the digit in front, so `case 2fa` and `record 2fa` didn't compile. Kotlin rewrites such a name instead (see Bug Fixes), and TypeScript already quoted it. Kotlin rejects two variants of one enum, or two fields of one struct or struct variant, that would get the same identifier, such as variants renamed `"on-hold"` and `"on_hold"`, which are both `ON_HOLD`. Each used to generate code that didn't compile. Both now fail with an `InvalidInput` error naming the names and suggesting a rename: Kotlin's before anything is written, and Swift's and C#'s before the module is written, as for the other reserved names [#233](https://github.com/redbadger/facet-generate/issues/233), [#247](https://github.com/redbadger/facet-generate/pull/247)
- **C# rejects an `Option<Option<T>>`.** It was declared `T??`, which C# doesn't accept (CS1519), under every plugin setting. `Nullable<T>` can't nest, and a wrapper type wouldn't round-trip JSON anyway, since `serde_json` writes both `None` and `Some(None)` as `null`. Generation now fails with an `InvalidInput` error before anything is written, naming the type and suggesting a struct or an enum for the inner option. That includes an inner option in a one-element tuple, which is now declared as its element (see Bug Fixes) [#236](https://github.com/redbadger/facet-generate/issues/236), [#247](https://github.com/redbadger/facet-generate/pull/247)
- **Swift: an external package at a URL needs a `version`.** A `PackageLocation::Url` package with no `version` was written as `.package(url: "…", from: "")`, which SwiftPM rejects. There's no requirement to fall back on: `branch:` and `revision:` need information `ExternalPackage` doesn't carry, and a guessed version would pin the wrong release. The installer now fails, before writing anything, with an `InvalidInput` error naming the namespace and URL. Set the `version`, or point at a checkout with `PackageLocation::Path` [#243](https://github.com/redbadger/facet-generate/issues/243), [#246](https://github.com/redbadger/facet-generate/pull/246)

### 🚀 Features

- **`typescript::requalify`, `csharp::requalify`, `kotlin::requalify` and `swift::requalify`**, and a `requalify_format` beside each: the spelling the emitter gives a reference to a registry name from the current module. `requalify` rewrites one name, and `requalify_format` every name in a `Format`, as the generator does to each container before emitting it. A plugin must pass any name it knows in registry spelling, or a format from `RegistryBuilder::format_of`, through one of them exactly once before `render_type`, `write_serialize_value`, `is_enum` or `is_unit_enum`. Apply them once: in C#, Kotlin and TypeScript a second pass qualifies a name with the root package again. Swift's pair happens to be idempotent. Formats that come through `EmitContext` already have it. Without this, the new enum lookups missed for a name such as an app's `Event` in a dotted C# package, and wrote `Event.Serialize(...)` for an all-unit enum [#168](https://github.com/redbadger/facet-generate/pull/168)
- **`EmitterPlugin::referenced_types`**: a plugin can declare, in registry spelling, the types its output names in a module. Each one is treated as a reference the module makes. In Swift, that module gets the `import` and the target dependency, and the edge takes part in the check for cycles between targets. In TypeScript, it gets the `import * as Ns`. Kotlin and C# need nothing, because they write fully qualified names. Without it, a type that only a plugin names, such as an operation's output in crux's generated effect dispatcher, got no import when nothing else in the module referred to its namespace. A declared type that isn't in the registry fails generation. It's a default method, so existing plugins are unaffected (reported as [redbadger/crux#614](https://github.com/redbadger/crux/issues/614)) [#173](https://github.com/redbadger/facet-generate/pull/173)
- **`EmitterPlugin::module_declarations`**: a plugin can name the types its `module_helpers` declares at module scope, such as a `typealias`. The Kotlin emitter leaves out any import of one of these names, from itself or any plugin, since an explicit import would hide the declaration. Kotlin's `JsonPlugin` declares its `Bytes` and `UUID` aliases this way, which lets it share a module with `BincodePlugin` (see Bug Fixes). The other emitters don't call it. It's a default method, so existing plugins are unaffected [#206](https://github.com/redbadger/facet-generate/pull/206)

### 🐛 Bug Fixes

- **Swift: no root target when the root module has no types**: when every type is in a named namespace, the installer still declared a target named after the package, with no sources, and SwiftPM rejected the package. It now declares only the namespace targets, and the library product lists the top-level one [#158](https://github.com/redbadger/facet-generate/issues/158), [#176](https://github.com/redbadger/facet-generate/pull/176)
- **C#: a property named like a type no longer hides it in a static call**: every field is a property, so a field `presence` is a property `Presence`. In a class's static `Deserialize`, a bare `Presence.Deserialize(...)` then meant the property, not the type, and failed with CS0120. That happened whenever the property had any other type, such as `Vec<Presence>`. The same went for an enum's `…Bincode` helper, `BincodeHelpers`, `UuidSerde` and the JSON plugin's `JsonSerde`, on both the serialize and the deserialize side, including in a data enum's variants. Such a call is now written through its `global::` name, but only where a property or variant actually hides it, so output that already compiled is unchanged [#159](https://github.com/redbadger/facet-generate/issues/159), [#177](https://github.com/redbadger/facet-generate/pull/177)
- **C#: a data enum's variant named like a type it holds, or like a sibling's field, now compiles**. Each variant is a record nested in the enum's base record, so inside the enum a variant's name hides any type or property of the same name. In `enum Event { Presence(Presence) }`, `Presence(Presence Value)` meant the variant itself and failed with CS8910. A field of that type in another variant silently bound to the variant record instead of the struct, or failed with CS1503 under bincode. A sibling field named `presence` failed with CS8866, and so did a variant named `Value` or `Field0` beside a newtype or tuple variant. Now a type named like a variant is written through its `global::` name, and a property named like one is declared again with `new`, so it keeps its name. Records with no clash are unchanged. The only existing output that changes had failed with CS8866: a struct variant's field named like a sibling variant, such as `default` beside `Default` [#174](https://github.com/redbadger/facet-generate/issues/174), [#188](https://github.com/redbadger/facet-generate/pull/188)
- **C# and Kotlin: the root module is no longer skipped when the package name ends in an external namespace**. The installers skipped any module whose name ended in a namespace listed in `external_packages`. The root module's name is the package name, so with package `Acme.shared` (C#) or `com.acme.shared` (Kotlin) and an external `shared`, the ROOT types were silently not written. They now skip a module only when its namespace is external [#186](https://github.com/redbadger/facet-generate/issues/186), [#194](https://github.com/redbadger/facet-generate/pull/194)
- **C#: an external NuGet package is named by its package ID, not the last segment of its URL**. `https://www.nuget.org/packages/Acme.Contracts/2.4.1` used to become `<PackageReference Include="2.4.1" …>`, and a URL with a trailing slash was named after the namespace. The installer now reads the ID and version from nuget.org's gallery, v2 API and `.nupkg` URLs. `ExternalPackage::module_name`, if set, names the package explicitly for C#. The version is `ExternalPackage::version`, then the URL's version, then `1.0.0` as before [#186](https://github.com/redbadger/facet-generate/issues/186), [#194](https://github.com/redbadger/facet-generate/pull/194)
- **Kotlin and C#: a root package that ends in a namespace's name no longer loses a segment**: a reference was taken to be the module's own when its namespace matched the last segment of the module's name. So with package `com.kv` and namespace `kv`, the root module wrote `com.kv.Entry` for `com.kv.kv.Entry`, and C# with package `Example.kv` wrote a bare `Entry`. Neither compiled. The generators now decide from the module's `namespace` (see `CodeGeneratorConfig::generates`), and `kotlin::requalify` and `csharp::requalify` follow. A config built by hand with `CodeGeneratorConfig::new` and no parent is now always the root module; give a namespaced module `with_parent`, as the installers do [#164](https://github.com/redbadger/facet-generate/issues/164), [#178](https://github.com/redbadger/facet-generate/pull/178)
- **Swift: `Hashable` and `Equatable` are decided over the whole registry**: each module worked them out from its own types and assumed every type from another module conformed to both. So a root `SwHash` holding a `kit` type with a tuple field was declared `Hashable` and didn't build. The installer now decides conformance once for the whole registry, and every module uses the same answer. Two older bugs within a single module are fixed too: a type in a cycle could be declared `Hashable` depending on which type was checked first, and a holder of `Vec<(u32, u32)>` was declared `Equatable` although the array isn't. Types from external packages are still assumed to conform [#156](https://github.com/redbadger/facet-generate/issues/156), [#179](https://github.com/redbadger/facet-generate/pull/179)
- **Swift JSON builds, and reads and writes the JSON Rust does**: the Swift `JsonPlugin` called a `JsonSerializer` and `JsonDeserializer` that no runtime defined, so its output never built. It also wrote the same positional calls as bincode, with no field or variant names, so no serializer could have produced JSON that Rust reads. Swift types now conform to `Codable`, with `CodingKeys` from the registry's wire names and hand-written coding where Swift's automatic coding differs from `serde_json`. Enums are externally tagged unless `#[facet(tag)]` or `#[facet(tag, content)]` says otherwise, tuples and tuple structs are arrays, newtype structs are transparent, `Option` is `null`, maps with non-string keys use string keys, and `u128`/`i128` are exact numbers. `jsonSerialize()` and `jsonDeserialize(input:)` keep their signatures and wrap `JSONEncoder`/`JSONDecoder`. A new runtime round trip against `serde_json` covers every variant kind, the integer extremes, maps and recursive types. Two gaps remain: an empty braced struct or variant (`S {}`) is written as `null` or `"V"`, where Rust expects `{}`, because the registry doesn't record the braces; and a non-finite float can't be encoded [#157](https://github.com/redbadger/facet-generate/issues/157), [#180](https://github.com/redbadger/facet-generate/pull/180)
- **Two different types with the same name in two namespaces are no longer ambiguous**: the namespace-ambiguity check compared bare names, so a `Child` explicitly in namespace `a` and a different `Child` inherited into `b` failed with `AmbiguousNamespaceInheritance`. It now compares the Rust types, and both generate in their own modules. One type reached under two namespaces still errors [#138](https://github.com/redbadger/facet-generate/issues/138), [#183](https://github.com/redbadger/facet-generate/pull/183)
- **An enum from another namespace is serialized through its own functions (TypeScript, C#)**: each namespace is generated as its own module, and a module only knew its own enums. So a type holding an enum from a different namespace serialized it as if it were a class: `this.presence.serialize(serializer)` / `Kit.Presence.deserialize(deserializer)` in TypeScript (unit and data enums), and `Presence.Serialize(serializer)` in C# (all-unit enums). None of that compiles. TypeScript now calls `Kit.serializePresence(value, serializer)` / `Kit.deserializePresence(deserializer)` in both the bincode and JSON plugins. C# calls the enum's `…Bincode` helper, qualified the same way as the type [#154](https://github.com/redbadger/facet-generate/issues/154), [#155](https://github.com/redbadger/facet-generate/pull/155)
- **Builtin shadowing counts types from other modules that are in scope (C#, Swift)**: a C# namespace also sees the root namespace's types, and a Swift module also sees the types of the modules it imports. So a root `Unit` broke `()` fields in a C# namespace, and a `kit` type called `Set` broke `BTreeSet` fields in the Swift root module. The shadowing check now counts both, and writes the builtin fully qualified [#155](https://github.com/redbadger/facet-generate/pull/155)
- **TypeScript: a namespaced module imports the root types it references**: it wrote a root type's name bare, but only imported named namespaces. It now writes `import * as Example from "./example"` and `Example.Shared`, and enum functions follow as `Example.serializeLevel(...)`. The root module and a namespace now import each other. Generated code evaluates nothing across modules at load time, and a runtime round trip in both import orders confirms that's safe [#150](https://github.com/redbadger/facet-generate/issues/150), [#161](https://github.com/redbadger/facet-generate/pull/161)
- **C#: references to root and sibling types are qualified from the root package**: they were built from the current module's name, so a root type referenced from `Example.Kv` became `Example.Kv.Shared`, and a type in `b` referenced from `Example.A` became `Example.A.B.Status`. Neither namespace exists. They're now `Example.Shared` and `Example.B.Status`, and the `…Bincode` helpers follow [#149](https://github.com/redbadger/facet-generate/issues/149), [#163](https://github.com/redbadger/facet-generate/pull/163)
- **Kotlin: a root type referenced from a namespaced module lives in the root package**: it was written `com.example.kv.Level`, and is now `com.example.Level` [#148](https://github.com/redbadger/facet-generate/issues/148), [#165](https://github.com/redbadger/facet-generate/pull/165)
- **Swift: a namespaced target can reference root types**: it wrote them bare, without depending on or importing the root target. It now writes `import Example` and `Example.Level`, and depends on the root target. A same-named local type can no longer capture the reference. When a namespace references root, the library product lists the top-level target (`["Kv"]`), and consumers can still `import Example` [#151](https://github.com/redbadger/facet-generate/issues/151), [#165](https://github.com/redbadger/facet-generate/pull/165)
- **A reference records the namespace its type is registered under, whatever wraps it**: references were computed in about ten places, each with its own idea of the namespace context. So an `Option<_>` of a type that inherits its namespace was recorded as a `Root` type that doesn't exist ([#167](https://github.com/redbadger/facet-generate/issues/167)), and a ROOT-pinned type nested in a generic took the container's namespace ([#160](https://github.com/redbadger/facet-generate/issues/160)). Once ROOT references from namespaced modules were qualified, such a phantom reference became a Swift target cycle, or a root type that doesn't exist in the other languages. One walker now names every reference, including `Option`, sequences, sets, maps, tuples, arrays and transparent wrappers, with the function that names a type when it's registered [#169](https://github.com/redbadger/facet-generate/pull/169)
- **Four more phantom references, found by the new dangling-reference check**: a type reached through a chain of transparent wrappers was never registered; a newtype variant's tuple payload became the type name `(…)`; an anonymous tuple field never registered its elements; and an array in a tuple position was pushed twice. Also, an enum inside a newtype or tuple struct took its last variant's payload (`struct W(E)` came out as `NewTypeStruct(Seq(…))`) [#169](https://github.com/redbadger/facet-generate/pull/169)
- **A transparent wrapper's `fg::namespace` applies to the type it wraps in every position**: a type is generated as the one its chain of transparent wrappers finally wraps, in the namespace of the innermost wrapper that has one, unless the type pins its own. It used to be registered in the wrapper's namespace but referred to from the root namespace, and a field of the wrapper's type in a `Vec`, an `Option` or a map registered a second copy in the root namespace. So a direct field of the wrapper's type didn't compile, and one that sat beside such a field compiled against the root copy. That case now refers to the wrapper's namespace, and the root copy is gone [#169](https://github.com/redbadger/facet-generate/pull/169)
- **A renamed type under a field's `fg::namespace` keeps its new name**: a `#[facet(rename = "…")]` type used in a field with its own `fg::namespace` was registered under its Rust name and referred to by its new one [#169](https://github.com/redbadger/facet-generate/pull/169)
- **`Range`, `PhantomData` and `Infallible` no longer panic in nested positions**: these are user structs that facet describes as scalars, and they're now reflected as containers everywhere. An unsupported type such as `Result`, anywhere in a field's type, is now handled the same way in every position, where some positions used to panic and an `Option` of one failed reflection. Such a field is now an error (see Breaking Changes); a newtype variant whose payload is `#[facet(opaque)]` becomes a unit variant [#169](https://github.com/redbadger/facet-generate/pull/169)
- **TypeScript bincode: a field whose wire name isn't an identifier now compiles**. With the field declared as a quoted property (see the TypeScript JSON entry), bincode's `serialize` still wrote `this.with-dash`, which reads as `this.with - dash`. A struct variant's `deserialize` returned `{ kind: "Other", with-dash }`, which doesn't parse. Both now write the name through `this["with-dash"]` and `"with-dash": with_dash`. Output for identifier names is unchanged [#197](https://github.com/redbadger/facet-generate/issues/197), [#199](https://github.com/redbadger/facet-generate/pull/199)
- **TypeScript: a `[T; N]` field now compiles in a module with no tuple**. The `ListTuple` alias that such a field is written through was defined through `Tuple`. A module declares `Tuple` only when it holds a real tuple, so without one it failed with TS2304 ("Cannot find name 'Tuple'"), with any plugin or none. `ListTuple<T>` is now `T[]` directly, the same type. Bincode's reader for such a field also failed to type-check (TS2322), because `[item]` is inferred as `number[]`, not `[number]`, and it now writes `[item] as [T]`. The TypeScript type of `[T; N]` is unchanged [#190](https://github.com/redbadger/facet-generate/issues/190), [#200](https://github.com/redbadger/facet-generate/pull/200)
- **A `Uuid` field now compiles without a plugin**. TypeScript declared the `Uuid` alias only in the plugins (TS2304). Swift imported `Foundation` only in the plugins ("cannot find type 'UUID' in scope"). Kotlin imported `java.util.UUID` only in the plugins. Now TypeScript's emitter declares `Uuid`, Swift's emitter imports `Foundation` whenever a module has a UUID, and Kotlin's emitter imports `java.util.UUID` when no plugin provides it. C# already built. TypeScript's Bincode and JSON plugins on one module now build as well: both used to declare `export type Uuid` (TS2300). The Swift plugins no longer add `Foundation` to their imports. Swift's check for a module named like an SDK module now also applies without a plugin. It rejects `foundation` when any module imports `Foundation`, and `system` and the others when that module imports `Foundation` itself, through the runtime, or through a module it imports [#191](https://github.com/redbadger/facet-generate/issues/191), [#201](https://github.com/redbadger/facet-generate/pull/201)
- **C#: a variant's property named like the variant is renamed, not rejected**. A struct variant's field named like its own variant, such as `Presence { presence }` or `Status { status: u8 }`, was rejected at generation. C# doesn't allow a member named like its enclosing type (CS0542), and the variant is a record of that name. The same went for a newtype variant named `Value` and a tuple variant named `Field0`. Such a property now gets a trailing underscore, as in `record Presence(uint Presence_)`. A Rust field can never produce that spelling, so it can't clash with a sibling field. The JSON key is still the wire name (`presence`), and output for every other variant is unchanged. A top-level type's member named like the type is still rejected [#193](https://github.com/redbadger/facet-generate/issues/193), [#202](https://github.com/redbadger/facet-generate/pull/202)
- **Kotlin: Bincode and JSON on one module now build with a `Uuid` or bytes field**. Bincode imported `java.util.UUID` and `com.novi.serde.Bytes`, and JSON declares its own `UUID` and `Bytes` aliases, annotated with its serializers. An explicit import outranks a declaration in the same package, so the `@Serializable` types saw the bare types and failed with "Serializer has not been found for type 'UUID'" (or `'Bytes'`). Kotlin's emitter now imports `java.util.UUID` itself, and leaves out any import of a name that a plugin declares. Plugins declare such names with a new default method, `EmitterPlugin::module_declarations`. Bincode's code uses JSON's aliases, which are the same types. Output with a single plugin, or none, is unchanged [#204](https://github.com/redbadger/facet-generate/issues/204), [#206](https://github.com/redbadger/facet-generate/pull/206)
- **Kotlin bincode: 128-bit integers, `char`s and fixed-size arrays now compile, and write what Rust's `bincode` does**. A `u128` or `i128` is declared as a `BigInteger`, but was serialized as the runtime's `UInt128` / `Int128`. A `char` is declared as a `String`, since a Kotlin `Char` can't hold one outside the BMP such as an emoji, but was serialized as a `Char`, which the runtime doesn't implement. A `[T; N]` was passed to the `List<T>` helper without its element lambda, which would also have written a length that bincode doesn't. Each module now gets private helpers for the formats it holds: a `BigInteger` is converted to and from `Int128` / `UInt128`, and one out of the Rust type's range throws a `SerializationError`. A `char` is written as its UTF-8 bytes with no length, as bincode 1 does, a string that isn't exactly one Unicode scalar value throws a `SerializationError`, and bytes that aren't one throw a `DeserializationError`. A `[T; N]` is written element by element. The serde runtime is unchanged, so an external serde package needs nothing new. `Feature` has a new `Char` variant. Output with the JSON plugin, or none, is unchanged [#127](https://github.com/redbadger/facet-generate/issues/127), [#208](https://github.com/redbadger/facet-generate/pull/208)
- **TypeScript bincode: a nested tuple, or two tuples in one type, now compiles**. `deserialize` read a tuple's elements into `const field0`, `const field1`, … in the enclosing scope. So a tuple inside a tuple, a second tuple field, a tuple map key beside a tuple value, or a tuple inside a tuple variant declared them again (TS2451), and an outer tuple was built from its inner tuple's elements (TS2352). Each tuple element now takes the first `field{n}` that nothing else in its scope uses, so `(u8, (String, bool))` reads into `field0`, then `field2` and `field3` for the inner tuple, which becomes `field1`. A field of the type that is itself named `field0` keeps its name. Output for a type with one flat tuple, and no field named `field{n}`, is unchanged [#211](https://github.com/redbadger/facet-generate/issues/211), [#214](https://github.com/redbadger/facet-generate/pull/214)
- **C# JSON: tuples of eight to twelve elements now compile**. The JSON converters build a tuple's converter with the runtime's `JsonHelpers.Tuple`, whose overloads stopped at seven elements, so a longer tuple failed with CS1501 ("No overload for method 'Tuple' takes 12 arguments"). `JsonHelpers.Tuple` now takes up to twelve, the most facet reflects. C#'s `ValueTuple` nests the elements past the seventh in its `TRest`, but the JSON is still one flat array of every element, as `serde_json` writes it. Bincode already built these tuples and round trips them. An external serde package that ships its own copy of the runtime needs the updated `JsonHelpers.cs`, but only for tuples of eight or more elements [#212](https://github.com/redbadger/facet-generate/issues/212), [#215](https://github.com/redbadger/facet-generate/pull/215)
- **Bincode: C#, Swift and TypeScript now write a `char` as Rust's `bincode` does**. Rust's `bincode` writes a `char` as its UTF-8 bytes, one to four of them, with no length prefix. C#'s runtime wrote a `u32` instead, and Swift's and TypeScript's threw "not implemented", so no `char` but a `None` round-tripped with Rust. Each module with a `char` now gets private helpers that write and read its UTF-8 bytes through the runtime's `u8` methods: C#'s `CharSerde` class, extensions of Swift's `Serializer` and `Deserializer` protocols, and TypeScript's `writeChar` and `readChar` functions. A value that isn't exactly one Unicode scalar value throws on serialize, such as a Swift `Character` of `e` and a combining accent, or a TypeScript string of two. Bytes that aren't the UTF-8 encoding of one throw on deserialize. The serde runtimes are unchanged, so an external serde package needs nothing new, and generated code no longer calls their `char` methods. The TypeScript helpers throw an `Error`, so a namespace imported as `Error` is now rejected in a module with a `char`, as it already was in one with an enum or a UUID. Swift JSON now checks the same thing. `Serde.JsonChar` counted grapheme clusters, so it read `e` and a combining accent, which `serde_json` rejects, and it wrote any `Character`. Swift JSON now goes through a private adapter, generated beside the types, that reads and writes exactly one Unicode scalar value [#213](https://github.com/redbadger/facet-generate/issues/213), [#216](https://github.com/redbadger/facet-generate/pull/216)
- **C# bincode: a tuple nested in a tuple inside a list, an option, a map or an array now generates**. The reader for an element of one of these is a lambda, and for a tuple it read each element with an expression that assumed the element wasn't a tuple itself. So `Vec<(u8, (String, bool))>`, `Option<(u8, (String, bool))>`, a map with such a key or value, or `[(u8, (u8, bool)); 2]` panicked at generation (`entered unreachable code: tuples are handled by callers`). The lambda now binds a nested tuple's elements as the top-level reader does, as `item2_item1`, `item2_item2`, then `item2`. Output for a type without such a tuple is unchanged. The #211 fixture, which now also holds a list of tuples inside a tuple, is compiled and round tripped against Rust bincode in C#, Kotlin and Swift as well as TypeScript. Only C# failed. Swift's copy keys its map by a `u16`, as Swift tuples can't key a `Dictionary`. Found in pre-release review [#218](https://github.com/redbadger/facet-generate/pull/218)
- **`reflect!` no longer needs `anyhow` in the calling crate.** The macro expanded to `anyhow::Result` and `anyhow::anyhow!`, so a crate without its own `anyhow` dependency failed with E0433 ("cannot find module or crate `anyhow`"). It now goes through a hidden re-export, and `anyhow` moves from a dev-dependency to a dependency of `facet_generate` [#230](https://github.com/redbadger/facet-generate/issues/230), [#245](https://github.com/redbadger/facet-generate/pull/245)
- **Kotlin: a variant or field renamed with a character an identifier can't hold now compiles**. A variant was written verbatim as a class, or uppercased as an enum constant, so `#[facet(rename = "on-hold")]` became `ON-HOLD`, which kotlinc rejects, under every plugin setting. A space or a leading digit did the same, and a field renamed to start with a digit became `val 2nd`. Such a character now becomes `_`, a leading digit gets a `_` in front, and a variant's class escapes a hard keyword with backticks: `on-hold` is the constant `ON_HOLD` or the class `on_hold`, and `2nd` is the property `_2nd`. The wire name is still the rename, in `@SerialName` and the generated JSON serializers. Bincode follows. `kotlin::variant_class_name`, `kotlin::enum_constant_name` and `kotlin::field_name` give the new spellings. Output for names that are already identifiers is unchanged. Swift, C# and TypeScript already dropped or quoted a hyphen or a space [#233](https://github.com/redbadger/facet-generate/issues/233), [#247](https://github.com/redbadger/facet-generate/pull/247)
- **One-element tuples now compile in C#, Swift and Kotlin, and C# JSON writes one as Rust does**. C# declared `(u8,)` as `(byte)`, which isn't a tuple (CS8124). It's now declared as its element, as Swift and Kotlin already did: bincode writes it as the element, as Rust does, and JSON as a one-element array `[x]`, as `serde_json` does, through a new one-element `JsonHelpers.Tuple` overload. Swift bincode wrote one as `self.number.0`, which doesn't exist on the element ("value of type 'UInt8' has no member '0'"), and Kotlin bincode read one into a stray local and assigned the property the result of `increase_container_depth()`. Both now write and read the element [#236](https://github.com/redbadger/facet-generate/issues/236), [#247](https://github.com/redbadger/facet-generate/pull/247)
- **Swift: a cycle between targets is rejected before anything is written**. The check from the cycle entry above ran when `Package.swift` was written, after the runtime and every module's sources were already on disk, although `generate` promised to fail before writing anything. The installer now works out every target's dependencies first, so a cycle leaves the output directory untouched. The `Installer` docs also now show how two generated packages can share one `Serde` runtime: each declares a `Serde` target of its own, which SwiftPM refuses in one app, so generate the runtime alone and name it as both packages' external `serde` package [#243](https://github.com/redbadger/facet-generate/issues/243), [#246](https://github.com/redbadger/facet-generate/pull/246)

### 📝 Documentation

- **A guide in the crate docs**, published on docs.rs as the `guide` module: why `facet_generate` exists and how it compares with UniFFI, typeshare, serde-reflection, ts-rs and specta; every supported Rust type and what it becomes in each language, with what reflection and generation reject; the bincode and JSON wire formats and how they match Rust's; a page for each of Swift, Kotlin, C# and TypeScript, covering the installer, the package it writes, runtimes, namespaces, external packages and toolchains; writing a plugin; and how the crate's own tests are organised. Its Rust examples run as doctests, and `just test` now runs the doctests too. The README links each page. Closes [#36](https://github.com/redbadger/facet-generate/issues/36)
- **Getting started names `facet-generate-attrs`.** The `#[facet(fg::…)]` attributes expand to paths in `facet_generate_attrs`, so a crate that uses them must depend on `facet-generate-attrs` directly, and `cargo add facet facet_generate` alone left it failing to compile. The crate docs and the README now say `cargo add facet facet_generate facet-generate-attrs`, and the crate docs' Getting Started examples compile as doctests. The attribute table also now says that `#[facet(opaque)]` leaves the field out [#229](https://github.com/redbadger/facet-generate/issues/229)

### 🧪 Tests

- **Swift builtins shadowed by an imported namespace ([#152](https://github.com/redbadger/facet-generate/issues/152))**: `swift build` tests cover a namespaced `Set` beside a `HashSet` field and a namespaced `String` beside a `String` field, with no plugin, bincode and JSON, checking that the root module writes `Swift.Set` and `Swift.String`. The fix was already in [#155](https://github.com/redbadger/facet-generate/pull/155) [#183](https://github.com/redbadger/facet-generate/pull/183)
- **A new `with_enums_across_namespaces` fixture** covers root → namespace, namespace → namespace, namespace → root and cross-module builtin shadowing, for unit and data enums, in all four languages, with bincode and JSON. Every language now compiles the output (deno, dotnet, gradle, swift build). New runtime round trips against Rust bincode cover root ↔ namespace in TypeScript, C#, Kotlin and Swift.
- **Reference positions:** `reflection/reference_tests.rs` checks a type referenced from 21 positions, whether it inherits its namespace, is pinned to ROOT, or is explicitly namespaced. The #167 shape is compiled by all four installers.
- **Swift: a type named like a JSON runtime type ([#205](https://github.com/redbadger/facet-generate/issues/205))**: a `swift build` test with JSON covers types named `JsonKey`, `JsonUnit`, `JsonChar` and `JsonUuid` beside fields that use each runtime type. The generated code writes those names qualified, as `Serde.JsonKey` and so on, so nothing needed rejecting, and the test guards the qualification [#207](https://github.com/redbadger/facet-generate/pull/207)

## [0.21.1] - 2026-09-22

### 🐛 Bug Fixes

- **A Kotlin variant named after an import its enum never uses is no longer rejected** —
  the reserved-name pre-pass that 0.21.0 introduced ran the import-collision rule on every
  variant of a data-carrying enum, because Kotlin and C# emit each one as a nested class.
  But a nested class only shadows the file's imports inside the enum that declares it, and
  `Bytes`, `UUID`, `BigInteger`, `Int128` and the `NTupleN` helpers are only imported or
  written at all beside a field of that format. `crux_kv`'s `Value::Bytes(Vec<u8>)` — a
  `List<UByte>` payload in an enum with no bytes field — was therefore refused with
  `type Bytes collides with the Bytes import`, which made 0.21.0 unable to generate Kotlin
  for a released crux capability. Such names are now *format-bound*: a top-level type is
  rejected only when the module has a field of that format, and a variant only when its own
  enum has one. `Serializer`, `Deserializer` and the other names every generated type
  mentions are still always rejected, as are the same names in every other position. The
  shared shadowing fixture now carries crux_kv's `Value` enum, so the Kotlin, C#, Swift and
  TypeScript compile tests cover a nested `Bytes` beside a module-level `Bytes` import
  [#147](https://github.com/redbadger/facet-generate/pull/147)

## [0.21.0] - 2026-09-22

Extensibility work for **out-of-tree `EmitterPlugin` implementations**. Everything a
plugin needs to emit code *about* a type — where to hook in, how to name it, how to
render it, how to serialize it — is now part of the public API, so a plugin no longer
has to re-implement (and drift from) the emitters' own naming and rendering rules.
Nothing the in-tree plugins generate changes for input that already produced complete
output: every existing snapshot and expect-file is byte-for-byte identical. Input that
used to lose a type silently is now rejected (see Bug Fixes), and generated code no
longer trips over the target language's reserved words or builtin type names. `facet`
stays pinned at `=0.46.5` (no newer stable release exists), the lockfile is refreshed to
the latest semver-compatible version of every dependency, and `facet-generate-attrs` is
unchanged and stays at 0.18.0.

Motivated by, but not specific to, the effect-handler code generation in
[redbadger/crux#581](https://github.com/redbadger/crux/pull/581).

### 💥 Breaking Changes

- **`CodeGeneratorConfig` gained a public `declared_type_names: BTreeSet<String>` field.**
  As with `parent` in 0.20.0, the struct has all-public fields and is not
  `#[non_exhaustive]`, so a struct literal or exhaustive destructuring no longer compiles;
  use `CodeGeneratorConfig::new()` and the builder methods. The field is filled in by
  `update_from` with every type and data-carrying variant the module declares, and is what
  lets `render_type` decide whether a builtin needs qualifying [#126](https://github.com/redbadger/facet-generate/pull/126)
- **`swift::case_name` now escapes Swift keywords**, so a plugin that used it for a
  variant named `Struct` or `Default` sees `` `struct` `` / `` `default` `` where it
  previously saw the bare (uncompilable) word [#126](https://github.com/redbadger/facet-generate/pull/126)
- **`EmitterPlugin::target_dependencies` now takes the module's `&CodeGeneratorConfig`.**
  The Swift installer asks every plugin for its SPM target edges once per module, but
  gave the plugin nothing to say which module it was being asked about, so an edge meant
  for one target (Crux's `.product(name: "Shared", package: "Shared")` for the app's FFI
  bridge) was written onto every namespaced feature target as well. A plugin whose edge
  belongs to one module compares `CodeGeneratorConfig::module_name` and returns nothing
  for the rest; a plugin whose edge every target needs ignores the argument.
  `manifest_dependencies` keeps its signature, because the manifest's `dependencies:` are
  the package's and are asked for once. Any plugin implementing `target_dependencies`
  (Swift-only) must add the parameter [#136](https://github.com/redbadger/facet-generate/pull/136)

### 🚀 Features

- **`RegistryBuilder::format_of::<T>()`** — the `Format` a struct field of type `T`
  would be given, so a plugin can name and serialize a type it did not receive as the
  container being emitted. Named containers become `TypeName(qualified)` honouring
  `rename` / `fg::namespace` / `transparent`, `()` becomes `Unit`, and `Option`, `Vec`,
  maps, tuples and primitives become the corresponding structural format. `T`'s
  container types should be added with `add_type` first [#123](https://github.com/redbadger/facet-generate/pull/123)
- **Public `write_serialize_value` per language** — `generation::bincode::{swift, kotlin, typescript, csharp}::write_serialize_value(w, value_expr, format, config)` emits exactly the bincode serialization statements the plugin writes for a field of that format. Each documents its precondition: a `serializer` variable of the language's conventional type in scope, and container depth managed by the caller [#123](https://github.com/redbadger/facet-generate/pull/123)
- **Public naming and type-rendering helpers** so plugins reproduce emitter naming exactly: `generation::{swift,kotlin,typescript,csharp}::render_type(format, config)`, plus `swift::case_name`, `kotlin::variant_class_name`, `kotlin::enum_constant_name` and `csharp::escape_identifier` (which was private in `bincode::csharp`) [#123](https://github.com/redbadger/facet-generate/pull/123)
- **Reserved words are escaped in every language.** A field or variant whose generated
  identifier is a keyword (`default`, `in`, `class`, `where`, …) is now written with the
  language's own escape — backticks in Swift and Kotlin, `@` in C#, and in TypeScript a
  `_`-suffixed parameter or local while the property keeps its name — everywhere the
  emitters and the bincode/JSON plugins spell it: declarations, initialiser labels,
  bindings, patterns and property accesses. Escaping is pure quoting, so wire names are
  untouched. New public helpers `swift::field_name`, `swift::escape_identifier`,
  `kotlin::property_name`, `kotlin::escape_identifier`, `typescript::param_name` and
  `typescript::is_reserved_word` let plugins reproduce the emitters' spelling exactly;
  the word lists live in one `naming` module per language with a shared driver [#126](https://github.com/redbadger/facet-generate/pull/126)
- **Builtin type names are qualified when a generated type shadows them.** A Rust type
  called `Set`, `List`, `Map`, `String`, `Dictionary`… is emitted under its own name, and
  every reference to the builtin of the same name in that module is written fully
  qualified instead — `kotlin.collections.Set<T>`, `Swift.Set<T>`,
  `global::System.Collections.Generic.HashSet<T>`, `globalThis.Map<K, V>` — including the
  module-level serialization helpers. Prompted by `crux_kv`'s `Set` operation struct, which
  previously hid `kotlin.collections.Set` for the whole generated package. Nothing changes
  when no name is shadowed [#126](https://github.com/redbadger/facet-generate/pull/126)
- **Names that can be neither escaped nor qualified are rejected before anything is
  written.** A type named after an explicit import the generated code depends on
  (`Serializer`, `Bytes`, `UUID`, the TypeScript `str`/`Seq` aliases…), or a field that
  would become a member the language or the generated code already provides (`toString`,
  `copy`, `hashCode`, `GetHashCode`, a C# property named like its class, `serializer`,
  `deserializer`), now fails generation with an `InvalidInput` error that names the
  language, the offending type or field, why it clashes, and suggests
  `#[facet(rename = "...")]` [#126](https://github.com/redbadger/facet-generate/pull/126)
- **`EmitContext::variants()`** — the container's variants keyed by discriminant, or `None` when it is not an enum [#123](https://github.com/redbadger/facet-generate/pull/123)

### 🐛 Bug Fixes

- **Keyword-named fields and variants generated code that did not compile** — a Rust
  `r#default` field came out as `public var default: String` in Swift and `val in: Int` in
  Kotlin, a `Default` variant as `case default`, and a TypeScript constructor took a
  parameter literally named `class`. All four targets now compile such types; the
  `generate_types_with_keywords` fixture (dormant since the typeshare days) is live again
  for every language, and Swift, Kotlin and TypeScript gained compile tests alongside the
  existing C# one [#126](https://github.com/redbadger/facet-generate/pull/126)
- **fix(kotlin): `#[facet(bytes)]` fields compile under the JSON plugin** — the emitter
  writes such a field as `Bytes`, but the JSON plugin never imported it, and the runtime's
  `com.novi.serde.Bytes` is not `@Serializable` anyway, so `gradle build` failed with
  `Unresolved reference 'Bytes'`. The plugin now emits a `BytesSerializer` and a
  `typealias Bytes` that binds it, on the same pattern as `UUID`, encoding the value as a
  JSON array of bytes [#126](https://github.com/redbadger/facet-generate/pull/126)
- **The Kotlin compile test compiles something now.** The installer writes the package tree
  at the project root while Gradle reads `src/main/kotlin`, so `test_that_kotlin_code_compiles`
  had always ended in `compileKotlin NO-SOURCE` and asserted nothing. All Kotlin compile tests
  now share one setup that moves the sources into the source set, pins the JVM target, and
  fails unless `compileKotlin` genuinely ran. Making it real exposed two generator bugs that
  are recorded in the test rather than fixed here: Kotlin JSON cannot serialise `u128`/`i128`
  because the unconditional `import java.math.BigInteger` outranks the plugin's
  `typealias BigInteger`, and Kotlin bincode output for the main fixture does not compile
  (128-bit integers, `char`, and `Vec<()>` / maps of unit) [#126](https://github.com/redbadger/facet-generate/pull/126)
- **`after_type` now fires for every top-level type, in every language** — it was only called for TypeScript enums and C# all-unit enums, which made it unusable as the "emit something alongside this type" hook it is documented to be. It is now called after every top-level container: Swift structs and enums, Kotlin `data class` / `data object` / `enum class` / `sealed interface`, TypeScript classes (as well as enums), and C# classes, sealed records and `abstract record` variant hierarchies (as well as enums). It is still never called for an individual enum variant, and the context is always a top-level one [#123](https://github.com/redbadger/facet-generate/pull/123)

  **A third-party plugin implementing `after_type` will now be called at call sites it
  never saw before**, and must guard on the container shape (`ctx.container.format`, or
  the new `ctx.variants()`) and return `Ok(())` for the rest — as the in-tree bincode
  and JSON plugins already did. The hook table in the `generation::plugin` module docs
  records exactly where it fires.
- **Two Rust types that generate the same name are now an error** — `RegistryBuilder`
  kept its "already processed" set by generated name alone, so when a second, different
  Rust type reflected to a name already in the registry (an app's `secret::Delete` beside
  `crux_kv`'s `Delete`, say) it was treated as a recursive visit and silently left out.
  The builder now remembers which Rust type claimed each name and returns
  `Error::DuplicateTypeName`, naming both types by their Rust path and the two ways to
  resolve it: `#[facet(rename = "...")]` or `#[facet(fg::namespace = "...")]`. This covers
  types added directly and types reached through fields and variants, in the root and in
  named namespaces, and collisions caused by `rename`, `type_tag` or a field-level
  namespace override. The same identity check fixes two neighbours: a `rename` on one type
  no longer applies to an unrelated type with the same Rust identifier, and the check for
  a generic used with different parameters is keyed by declaration, so `a::Foo<A>` and
  `b::Foo<B>` are reported as a name collision rather than an unsupported generic.
  `Error` gains a variant, so an exhaustive `match` on it needs a new arm. Fixes
  [redbadger/crux#601](https://github.com/redbadger/crux/issues/601) [#137](https://github.com/redbadger/facet-generate/pull/137)

## [0.20.0] - 2026-08-26

Two generated-output fixes, released as a minor bump because one of them widens the
public API. `facet` stays pinned at `=0.46.5`, and `facet-generate-attrs` is unchanged
and stays at 0.18.0.

### 💥 Breaking Changes

- **`CodeGeneratorConfig` gained a public `parent: Option<String>` field.** The struct
  has all-public fields and is not `#[non_exhaustive]`, so any code building one with a
  struct literal (or destructuring it exhaustively) no longer compiles. Use
  `CodeGeneratorConfig::new()` and the `with_*` builder methods, which is what the field
  is populated by. Nothing else in the API moved [#122](https://github.com/redbadger/facet-generate/pull/122)

### 🐛 Bug Fixes

- **fix(kotlin): root a sibling namespace's package at the parent, not the module** — a type in a *different* named namespace was qualified with the current module's full name, so a reference from `feature` to a type in `kit` came out as `com.example.feature.kit.Row` when the type is declared in `com.example.kit`, generating source that does not compile. `CodeGeneratorConfig` now records the `parent` set by `with_parent` and a new `root_package()` accessor returns it (falling back to `module_name`), so a root module and its namespaced children agree on where namespace packages live [#122](https://github.com/redbadger/facet-generate/pull/122)
- **fix(typescript): use type-only imports for runtime interfaces** — generated projects no longer report TS1484 for `Serializer` and `Deserializer` when `verbatimModuleSyntax` is enabled [#119](https://github.com/redbadger/facet-generate/pull/119)

## [0.19.1] - 2026-09-23

A patch release for crux_core 0.20.x. It carries one fix from the 0.22 line, re-implemented for 0.19: there's no public API change, and output only changes for code that didn't compile before. `facet-generate-attrs` is unchanged at 0.18.0.

### 🐛 Bug Fixes

- **An enum from another namespace is serialized through its own functions (TypeScript, C#)**:
  the installers generate each namespace as its own module, and a module only knew about its own
  enums. So a type holding an enum from a different namespace serialized it as if it were a class:
  `this.presence.serialize(serializer)` and `Kit.Presence.deserialize(deserializer)` in TypeScript
  (for unit and data enums), and `Presence.Serialize(serializer)` in C# (for all-unit enums). None of
  that compiles.
  - TypeScript now calls the enum's free functions through the namespace import:
    `Kit.serializePresence(value, serializer)` and `Kit.deserializePresence(deserializer)`.
  - C# now calls the enum's `…Bincode` helper, qualified the same way as the type.
  - Enums in the same namespace, and everything else, generate exactly as in 0.19.0.
  - The fix applies to generation through `Installer::generate`. It was reported downstream as
    [redbadger/crux#603](https://github.com/redbadger/crux/issues/603).
  [#154](https://github.com/redbadger/facet-generate/issues/154)

## [0.19.0] - 2026-08-06

A dependency-only release: `facet` moves from `=0.44` to `=0.46.5`. No generation
behaviour changes — output is byte-for-byte identical to 0.18.0.

`facet-generate-attrs` is released alongside as **0.18.0** for the same reason.

### 💥 Breaking Changes

- **Requires `facet` 0.46.5** (was 0.44). `facet` is a public dependency of both crates
  — `facet_generate` takes `Shape`, `Field` and `Variant` in its API, and
  `facet-generate-attrs` builds its attribute grammar with `facet::define_attr_grammar!`
  — so a consumer pinning `facet =0.44` cannot use this version, and vice versa. Both
  crates need to move together with whatever pins `facet` downstream.

### ⚙️ Miscellaneous Tasks

- No source changes were required for the upgrade. The facet 0.44 → 0.46 delta is
  additive and confined to parts of facet this crate does not use: `facet-core` gained
  list `pop`/`swap` operations, `char` and `()` now advertise `Clone` in their
  `TypeOps`, `Result`'s hand-written drop glue moved, and `facet-reflect` grew its
  `poke` module (map, set, option, result, tuple, pointer, ndarray, list_like,
  dynamic_value). `facet-macros` and `facet-macro-parse` are byte-identical, so there
  are no new derive attributes. The `Shape`/`Field`/`Variant` surface this crate reads
  is unchanged, which is why no snapshots or expect-files moved.

## [0.18.0] - 2026-08-03

TypeScript enums are now generated as **discriminated union types** instead of abstract class hierarchies. This is a breaking change for any code that was constructing or matching TypeScript enum values, but the new output is far more idiomatic and integrates naturally with TypeScript's type narrowing.

### 💥 Breaking Changes

- **TypeScript enums are no longer emitted as abstract classes.** Each enum is now a `type` alias over a union of object literals. Code that used `new FooVariant(...)` or `instanceof` checks must be updated to use the generated constructor functions and `matchX` helpers described below. [#106](https://github.com/redbadger/facet-generate/pull/106)

### 🚀 Features

- **feat(typescript): discriminated union types for enums** — Rust enums now generate a `type` alias, a typed constructor arrow function per variant, and an exhaustive `matchX<R>(...)` helper [#106](https://github.com/redbadger/facet-generate/pull/106)
- **feat(typescript): `EnumTagging` in format AST** — `#[facet(tag = "...")]` and `#[facet(tag = "...", content = "...")]` are now reflected into the format as `EnumTagging::Internal` and `EnumTagging::Adjacent`, controlling the shape of each variant's object literal [#106](https://github.com/redbadger/facet-generate/pull/106)
- **feat(typescript): standalone serialize/deserialize for enums** — the Bincode and JSON plugins now emit `serializeX(value, serializer)` / `deserializeX(deserializer)` functions alongside each enum type rather than expecting a `.serialize()` method on the value [#106](https://github.com/redbadger/facet-generate/pull/106)

### 🐛 Bug Fixes

- **fix(typescript): quote non-identifier property keys in match function** — variant names that are not valid JavaScript identifiers (e.g. `"number-array"` from `rename_all = "kebab-case"`) are now correctly quoted as string keys in the `matchX` cases object type [#106](https://github.com/redbadger/facet-generate/pull/106)
- **fix(typescript): correct `i64`/`i128` deserialization when the low limb has its high bit set** — the previous BigInt `|` of signed halves sign-extended the low limb and dropped the upper one, so any `i64` at or above `2^31` (including every current epoch-millis timestamp) decoded incorrectly [#110](https://github.com/redbadger/facet-generate/pull/110)
- **fix(csharp): escape reserved C# identifiers in bincode output** — generated local variable names that collide with C# keywords (e.g. a field named `event` or `string`) are now prefixed with `@`, so the emitted bincode serializers compile [#109](https://github.com/redbadger/facet-generate/pull/109)
- **fix(typescript): reject truncated input instead of decoding a short value** — the binary deserializer's `read()` returned however many bytes were left in the buffer, so a length-prefixed field (`String`, `Vec<u8>`) whose payload was cut short silently deserialized as a shorter value, while a truncated fixed-width field surfaced as an opaque `RangeError` from `DataView`. Both now throw an error naming the offset and the shortfall [#112](https://github.com/redbadger/facet-generate/pull/112)

### 🧪 Tests

- Enabled TypeScript output for 21 previously-disabled or untested expect-file test cases covering structs, unit enums, externally/internally/adjacently tagged enums, skipped variants, readonly fields, deprecation notices, and anonymous struct variants [#106](https://github.com/redbadger/facet-generate/pull/106)
- Added edge-case round-trip coverage for every multi-limb integer in the TypeScript runtime (`i64`, `u64`, `i128`, `u128` at zero, ±1, the type extremes, and the 32-/64-bit limb boundaries), checked against bincode's encoding rather than against the runtime itself [#111](https://github.com/redbadger/facet-generate/pull/111)

### ⚙️ Miscellaneous Tasks

- chore(typescript): The `serde` runtime now reads and writes 64-bit integers with the native `DataView` `BigInt64`/`BigUint64` accessors instead of splitting them into 32-bit limbs, making `U64`/`U128` consistent with the `I64`/`I128` fix and retiring the now-unused `BIG_32` constants [#111](https://github.com/redbadger/facet-generate/pull/111)

---

#### Usage examples

Given this Rust enum:

```rust
#[derive(Facet)]
#[repr(C)]
pub enum Shape {
    Circle { radius: f64 },
    Rectangle { width: f64, height: f64 },
    Point,
}
```

The generated TypeScript is:

```typescript
export type Shape =
    | { kind: "Circle"; radius: float64 }
    | { kind: "Rectangle"; width: float64; height: float64 }
    | { kind: "Point" };

export const shapeCircle = (radius: float64): Shape => ({ kind: "Circle", radius });
export const shapeRectangle = (width: float64, height: float64): Shape => ({ kind: "Rectangle", width, height });
export const shapePoint = (): Shape => ({ kind: "Point" });

export function matchShape<R>(value: Shape, cases: {
    Circle: (v: Extract<Shape, { kind: "Circle" }>) => R;
    Rectangle: (v: Extract<Shape, { kind: "Rectangle" }>) => R;
    Point: (v: Extract<Shape, { kind: "Point" }>) => R;
}): R {
    return cases[value.kind as Shape["kind"]](value as never);
}
```

**Constructing values:**

```typescript
const circle = shapeCircle(3.14);
const rect = shapeRectangle(10, 20);
const point = shapePoint();
```

**Exhaustive pattern matching:**

```typescript
const area = matchShape(shape, {
    Circle: ({ radius }) => Math.PI * radius ** 2,
    Rectangle: ({ width, height }) => width * height,
    Point: () => 0,
});
```

**Type narrowing without `matchShape`** — TypeScript's built-in narrowing works directly on the `kind` field:

```typescript
if (shape.kind === "Circle") {
    console.log(shape.radius); // TypeScript knows this is a Circle
}
```

**Internally tagged enums** (`#[facet(tag = "type")]`) inline the tag alongside the payload fields:

```rust
#[facet(tag = "type")]
pub enum Event {
    Click { x: i32, y: i32 },
    KeyPress { key: String },
}
```

```typescript
export type Event =
    | { type: "Click"; x: int32; y: int32 }
    | { type: "KeyPress"; key: str };
```

**Adjacently tagged enums** (`#[facet(tag = "type", content = "data")]`) wrap the payload under a content field:

```rust
#[facet(tag = "type", content = "data")]
pub enum Message {
    Text(String),
    Image { url: String, alt: String },
}
```

```typescript
export type Message =
    | { type: "Text"; data: str }
    | { type: "Image"; data: { url: str; alt: str; } };
```

## [0.17.2] - 2026-06-25

### 🐛 Bug Fixes

- fix(swift): Types containing a map field are now only marked as `Hashable` when both the map key and value are `Hashable`; previously a non-hashable value type was not checked, causing the containing type to be incorrectly marked as conformant [#105](https://github.com/redbadger/facet-generate/pull/105)
- fix(swift): Types in named namespaces are now correctly recognised as `Hashable` [#105](https://github.com/redbadger/facet-generate/pull/105)

### ⚙️ Miscellaneous Tasks

- chore: Update Rust dependencies

## [0.17.1] - 2026-06-19

### 🚀 Features

- feat(uuid): Add native UUID support for Kotlin, Swift, TypeScript, and C# [#100](https://github.com/redbadger/facet-generate/pull/100)

### 🐛 Bug Fixes

- fix(typescript): Fix import path when using `fg::namespace="other"` [#99](https://github.com/redbadger/facet-generate/pull/99)
- fix(swift): `Map` is `Hashable` when its key is `Hashable` and its value is `Hashable` [#102](https://github.com/redbadger/facet-generate/pull/102)
- fix(swift): Generate both `Hashable` and `Equatable` conformances when possible [#102](https://github.com/redbadger/facet-generate/pull/102)
- fix(swift): Check all `TypeName` fields for `Hashable`/`Equatable` regardless of declaration order [#102](https://github.com/redbadger/facet-generate/pull/102)

### ⚙️ Miscellaneous Tasks

- chore: Mark `Format` and `Feature` as `#[non_exhaustive]` so future variants are not breaking changes

### 📝 Documentation

- Updated README output snippets to reflect current generated code [#103](https://github.com/redbadger/facet-generate/pull/103)

## [0.17.0] - 2026-04-19

This is a major release that introduces a new **plugin-based emitter architecture**, removes Java code generation entirely, drops Deno support for TypeScript, and brings significant improvements to Swift native type generation.

### 💥 Breaking Changes

- **New plugin-based emitter architecture** — emitters are now built around an `EmitterPlugin<Lang>` trait, enabling modular and composable code generation per language [#88](https://github.com/redbadger/facet-generate/pull/88)
- **Removed Java code generation** — Java support has been fully removed as it had diverged too far; use Kotlin instead
- **Dropped Deno support for TypeScript** — modern Deno works with Node packages, so dedicated Deno support is no longer needed [#89](https://github.com/redbadger/facet-generate/pull/89)
- **Removed `Encoding` from plugins** — encoding is no longer part of the plugin configuration
- **Renamed `CodeGen` to `CodeGenerator`** — and associated implementors [#86](https://github.com/redbadger/facet-generate/pull/86)

### 🚀 Features

- feat(plugins): Introduce `EmitterPlugin<Lang>` trait with plugin store for modular emitter composition [#88](https://github.com/redbadger/facet-generate/pull/88)
- feat(plugins): Migrate Kotlin, Swift, TypeScript, and C# emitters to plugin-based architecture
- feat(plugins): Plugin-based configuration system replacing the previous encoding-based approach
- feat(writer): Child `IndentedWriter` support for nested code generation
- feat(swift): Detect `Hashable`, `Equatable`, and `Indirect` conformance automatically [#91](https://github.com/redbadger/facet-generate/pull/91)
- feat(swift): Remove remaining wrapper types (`Slice`, `Int128`, `UInt128`) in favour of native Swift types [#91](https://github.com/redbadger/facet-generate/pull/91)
- feat(swift): Add compilation conformance tests
- feat(swift): Use automatic test discovery on Linux with Swift 6

### 🐛 Bug Fixes

- fix(swift): Handling of 128-bit integers (`Int128`, `UInt128`) [#97](https://github.com/redbadger/facet-generate/pull/97)
- fix(swift): Problem with Tuple handling in JSON serialization [#90](https://github.com/redbadger/facet-generate/pull/90)
- fix(csharp): Conform C-style enum discovery to new `Language` model
- fix: Don't strip comments for Bincode
- fix: Error on bad namespace attribute [#82](https://github.com/redbadger/facet-generate/pull/82)

### ⚙️ Miscellaneous Tasks

- chore(ci): Run swift tests on Unix only [#97](https://github.com/redbadger/facet-generate/pull/97)
- chore: Rename `CodeGen` to `CodeGenerator` and associated implementors [#86](https://github.com/redbadger/facet-generate/pull/86)
- chore: Pass `Language` by reference throughout emitters
- chore: Inline Kotlin feature-based code into relevant plugins
- chore: Improve docs and fix warnings [#82](https://github.com/redbadger/facet-generate/pull/82)

## [0.16.0] - 2026-03-13

This is a major release with several breaking changes, including a new simplified public API, and an upgrade to facet v0.44. It also introduces C# code generation (still experimental), deprecates Java in favor of Kotlin and removes BCS support.

### 💥 Breaking Changes

- **Upgraded to facet v0.44** — this changes the underlying reflection framework
- **New simplified public API** — the API surface has been streamlined for ease of use
- **Removed BCS (Binary Canonical Serialization) support**

### 🚀 Features

- feat(csharp): Support experimental C# type generation [#73](https://github.com/redbadger/facet-generate/pull/73)
- feat(typescript): Refactor TypeScript generator to multi-target architecture with `Module::write` [#67](https://github.com/redbadger/facet-generate/pull/67)
- feat: Support `rename` and `rename_all` attributes for containers and fields
- feat(java): Deprecated Java code generation now that Kotlin is available [#69](https://github.com/redbadger/facet-generate/pull/69)
- feat: Crates moved into a workspace structure (`crates/facet_generate`, `crates/facet-generate-attrs`)

### 🐛 Bug Fixes

- fix: Use absolute paths with `include_dir!` for Bazel compatibility
- fix: Respect `external_packages` when emitting serde runtime
- fix: Build and test on Windows (#62, #63)

### ⚙️ Miscellaneous Tasks

- chore: Refactored emitters to use `crate::emit` macro
- chore: Refactored tests for new API
- chore: Updated README and documentation

## [0.15.0] - 2026-03-02

This is a potential breaking change.

Updates the Swift code generation, as a second implementation of the Emitter pattern that is used for Kotlin generation. The generated code is slightly different, but is more idiomatic Swift and should be a drop in replacement (except for code generated when serialization support is not needed, which is simpler and fully Swift native).

### 🚀 Features

- feat(swift): Complete rewrite of the Swift emitter, following the architecture pattern used for Kotlin (`Emitter<Language>` trait with phantom type parameter)
- feat(swift): Introduce `Module` abstraction for writing preamble and organizing output
- feat(swift): RAII block guards for cleaner code generation
- feat(swift): Move encoding configuration to the `Language` struct
- feat(swift): Improved Bincode support implementation in new Swift emitter
- feat(swift): Use native Swift types when not serializing, removing unnecessary serde runtime dependency

### 🐛 Bug Fixes

- fix(swift): Don't qualify types that are in the same module
- fix(swift): Correct namespacing in deserialize expressions
- fix(swift): Don't call `.init()` explicitly
- fix(swift): Fix self-imports and add newline after imports
- fix(swift): Move serialization helpers to features in emitter
- fix: Streamlined build processes

### 🧪 Tests

- test(swift): Enable 20 previously ignored Swift JSON tests
- test(swift): All insta and expect_file snapshots updated to match new emitter output

### ⚙️ Miscellaneous Tasks

- chore: Update Rust dependencies

## [0.14.0] - 2026-02-02

### 🚀 Features

- feat(kotlin): Kotlin codegen now uses the native runtime that was added in v0.13.2
- feat(kotlin): Use ByteArray instead of Bytes for better native type support
- feat(kotlin): Add value class Bytes to implement equals and hashCode
- feat(kotlin): Only emit import for Bytes if needed

### 🐛 Bug Fixes

- fix(ci): Remove if condition

## [0.13.2] - 2026-01-30

### 🚀 Features

- feat: Allow type with same name in ROOT and other namespace
- Add runtime for Kotlin native (note it is not yet used in Kotlin codegen, which will be fixed in the next release v0.14)

### 🐛 Bug Fixes

- fix(swift): Fix external type always used regardless of namespace
- fix(typescript): Fix external type always used regardless of namespace
- fix(kotlin): resolve Kotlin generation issues
- fix(kotlin): fmt, tweaks and tests
- fix(kotlin): revert native type changes for serde compatibility

## [0.13.1] - 2026-01-17

### 🐛 Bug Fixes

- fix(kotlin): fully qualify type references
- fix(kotlin): respect external packages
- fix(kotlin): fully qualify types when calling deserialize
- fix(kotlin): use property accessor instead of get method

## [0.13.0] - 2025-12-17

#### -  `#[facet(transparent)]` being ignored on multiple cases

Transparent NewTypes over scalar values would generate some named type without a definition. In typescript it would generate `MyType: any`. Now something like

```rust
#[facet(transparent)]
struct Wrapper(String);
```

will correctly be considered a `String` in generation

#### - More support for byte types 

- `bytes::Bytes` (requires `#[facet(bytes)]`)
- `Option<bytes::Bytes>` (requires `#[facet(bytes)]`)
- `Option<Vec<u8>>`
- `Option<&[u8]>`
- `[u8; N]`

#### - Support for `#[facet(bytes)]` and `#[facet(transparent)]` in enum variants

#### - Fixed transparent newtypes with `#[facet(bytes)]` not triggering the bytes generation

#### - Bumped `facet`

Many thanks to [Jeremy](https://github.com/o0Ignition0o) and [Felix](https://github.com/ManevilleF) for this contribution.

## [0.12.1] - 2025-11-16

Support for `#[facet(opaque)]` on struct fields. This attribute can be used to indicate that a field should be treated as opaque, meaning that it should not be reflected or serialized. You can use this when a struct field references another type that does not implement the `Facet` trait.

The intermediate representation will describe a struct without opaque fields. If this results in a struct with no fields, it will be represented as a unit struct. This applies to both structs and struct variants of enums.

Example, in a struct:

```rust
struct WithoutFacet;
#[derive(Facet)]
struct WithFacet {
    #[facet(opaque)]
    ignore: WithoutFacet,
}
```

Example, in an enum struct variant:

```rust
struct WithoutFacet;
#[derive(Facet)]
#[repr(C)]
enum WithFacet {
    WithNonFacetType {
        #[facet(opaque)]
        ignore: WithoutFacet,
    },
}
```

Example, in a tuple struct variant:

```rust
struct WithoutFacet;
#[derive(Facet)]
#[repr(C)]
enum WithFacet {
    WithNonFacetType(String, #[facet(opaque)] WithoutFacet),
}
```

## [0.12.0] - 2025-10-20

### Breaking changes!!

1. Namespaces are now propagated (inherited by child types) regardless of whether they are specified at the type level or the field level (call site). Explicit annotation overrides any namespace inheritance. When overriding a namespace, the new namespace can be the root (use `#[facet(namespace = None)]`) or named (use `#[facet(namespace = "new_namespace")]`). The new namespace will then continue to be propagated to subsequent types. If there is ambiguity (e.g. a type would be in multiple namespaces), the type generation will produce an error indicating the conflicting namespaces.

2. Type reflection no longer panics and instead returns an error if:
   * there is a problem building the registry,
   * non-special generic types are used with different type parameters,
   * there is an unsupported layout,
   * namespaces are conflicting,
   * namespaces have invalid names, or
   * attributes are malformed.

## [0.11.7] - 2025-10-15

Introduces namespace propagation (currently only when using call-site annotations). See https://github.com/redbadger/facet-generate/pull/40.

Propagation of type-level annotations is a breaking change, so will be introduced in 0.12.0.

## [0.11.6] - 2025-10-12

Adds support for specifying namespaces at the call-site. This allows you to specify that the type (struct or enum) that a field points to is in another (possibly external) namespace. See https://github.com/redbadger/facet-generate/pull/39

## [0.11.5] - 2025-10-06

### 🐛 Bug Fixes

* fixes a bug where a target's dependencies sometimes were not in UpperCamelCase.
* fixes a bug where there were extraneous imports in a module's preamble

see https://github.com/redbadger/facet-generate/pull/38

## [0.11.4] - 2025-10-03

### 🐛 Bug Fixes

[Fixes a bug](https://github.com/redbadger/facet-generate/pull/35) when generating function names in Swift for serialization.

## [0.11.3] - 2025-10-02

### 🐛 Bug Fixes

[Fixes a bug](https://github.com/redbadger/facet-generate/pull/34) with module splitting by namespace.

## [0.11.2] - 2025-09-08

### 🐛 Bug Fixes

There was a problem reflecting enums inside struct variants, which is now fixed.

Also changed the handling of generic types, which are supported if:
- `Arc`, `Rc`, `Box`, which are reflected as the inner type
- `Option`, which is reflected as `OPTION`
- `Vec`, `HashSet`, `BTreeSet`, reflected as `SEQ`
- `HashMap`, `BTreeMap`, reflected as `MAP`
- `DateTime`, reflected as `STR`, for serialization as RFC3339 (using the serde feature of DateTime)
- other generic types are reflected as `TYPENAME`, with the type parameters currently removed. This means that if the type is used more than once with different parameters, the reflection will panic.

## [0.11.1] - 2025-09-03

### 🐛 Bug Fixes

- fixes a bug when generating typescript, and the serde runtime is not an external package, the import should be relative to the current directory

## [0.11.0] - 2025-08-29

### 🚀 Features

- adds support for generating code in Kotlin. The generated code is idiomatic and clean (and passes `ktlint` checks). Using Kotlin instead of Java can be more ergonomic with, for example, exhaustive when statements for enums.

## [0.10.4] - 2025-09-03

### 🐛 Bug Fixes

- fixes a bug when generating typescript, and the serde runtime is not an external package, the import should be relative to the current directory

## [0.10.3] - 2025-08-15

### 🐛 Bug Fixes

- fixes a bug when reflecting over enums that have tuple variants with more than one value _and_ are user structs nested within option or sequence types.

## [0.10.2] - 2025-08-06

### 🚀 Features

- support for sets (e.g. HashSet, BTreeSet, as sequences, following serde, for now) https://github.com/redbadger/facet-generate/pull/24

## [0.10.1] - 2025-07-31

### 🚀 Features

- removes some unneeded dependencies, adds some doc comments, and tidies up a bit

## [0.10.0] - 2025-07-30

### 🚀 Features

- fixes typescript and java generation to generate code that handles external dependencies better

## [0.9.0] - 2025-07-28

### 🚀 Features

Improves TypeScript generation to include support for namespaces (internal and external dependencies) and package.json generation.

## [0.8.0] - 2025-07-25

### 🚀 Features

Updates to `facet` v0.28.0 and allows installer methods to take parameters by reference

## [0.7.2] - 2025-07-21

### 🚀 Features

Adds a new Config object with associated builder for clients to use when configuring the generation process.

## [0.7.1] - 2025-07-19

### 🐛 Bug Fixes

- fix handling of disjoint namespaces, which could be orphaned and are now referenced as top level library targets.

## [0.7.0] - 2025-07-15

### 🚀 Features

- Support (Swift-only for now) for emitting namespaces as separate SPM packages with relevant dependencies, including Serde

### 🐛 Bug Fixes

- Always import Serde for now (in order to support `Indirect` attribute)

### ⚙️ Miscellaneous Tasks

- Test to show Serde as separate package

## [0.6.0] - 2025-07-07

### 🚀 Features

- Add namespace support for reflection
- Split registry on namespace
- Swift module generation
- Qualified typenames are now strongly typed
- Support self-referencing types
- UpperCamelCase for swift namespaces and types
- Tree_with_mutual_recursion
- Enum struct variants with single field
- Java package from namespaces
- Remove namespace inheritance
- QualifiedTypename to Typename
- Registry key is a QualifiedTypeName
- Generation::Module and cleanup
- Registry builder
- Ability to reflect over multiple types

### 🐛 Bug Fixes

- *(facet_generate)* Use "name = " instead of "rename = "
- Swift import UpperCamelCase
- Fix capitalisation of TypeScript and Swift namespaces
- Bug in qualifying typenames in Swift generation

### ⚙️ Miscellaneous Tasks

- *(facet_generate)* Add CI
- *(facet_generate)* Tidy
- *(facet_generate)* 0.2.0 and readme
- *(facet_generate)* Deps and v0.2.1
- Vendor serde crates
- 0.3.0, + mit license
- Add swift and deno to build.yaml
- Update readme
- Refactor
- Extra namespace tests
- Update to facet 0.27.15
- Update heck to latest version
- Refactor
- Reflection and generation modules
- 0.4.2
- 0.4.0
- Facet 0.27.16
- Move integration tests and remove mutexes

<!-- generated by git-cliff -->
