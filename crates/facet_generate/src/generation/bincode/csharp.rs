//! C#-specific bincode plugin for the `facet-generate` code generation pipeline.
//!
//! This module implements [`EmitterPlugin<CSharp>`](crate::generation::plugin::EmitterPlugin)
//! for [`BincodePlugin`], injecting bincode serialization and
//! deserialization methods into generated C# types.
//!
//! The plugin asks [`EmitContext::config`](crate::generation::plugin::EmitContext)
//! whether a type is an all-unit-variant enum
//! ([`is_unit_enum`](crate::generation::CodeGeneratorConfig::is_unit_enum)) at
//! call time.  C-style enums (all-unit-variant enums) are
//! emitted as plain C# `enum` types and must be serialized via a static
//! `{EnumName}Bincode` helper class rather than instance methods.
//!
//! # Extension points implemented
//!
//! | Method | What it provides |
//! |---|---|
//! | `imports` | `using Facet.Runtime.Bincode;` |
//! | `type_conformances` | `IFacetSerializable`, `IFacetDeserializable<T>` (non-unit enums/structs) |
//! | `has_type_body` | `false` for all-unit enums, `true` for everything else |
//! | `type_body` | `Serialize`/`Deserialize`/`BincodeSerialize`/`BincodeDeserialize` methods |
//! | `after_type` | `{EnumName}Bincode` static helper class for all-unit enums |

use std::collections::BTreeMap;
use std::io;

use super::{BincodePlugin, wire_indexes};

use heck::{ToLowerCamelCase, ToUpperCamelCase};

use crate::generation::{
    CodeGeneratorConfig, Feature,
    csharp::{
        CSharp, escape_identifier, naming, needs_deep_equality, render_comparer, unwrap_single,
    },
    indent::{IndentWrite, Newlines, with_block},
    naming::qualify_helper,
    plugin::{EmitContext, EmitterPlugin, RuntimeFile},
};
use crate::reflection::format::{ContainerFormat, Format, Named, QualifiedTypeName, VariantFormat};

// ---------------------------------------------------------------------------
// Feature helper snippets
// ---------------------------------------------------------------------------

/// C# UUID serialization helper class.
///
/// Emitted once per module (via `module_helpers`) when `Feature::Uuid` is
/// active.  Uses the .NET 5+ `bigEndian: true` overloads of
/// `Guid.TryWriteBytes` / `new Guid(bytes, bigEndian: true)` to produce
/// RFC 4122 byte order, matching Rust's `uuid::Uuid::as_bytes()` wire
/// format.
const FEATURE_UUID: &str = r#"internal static class UuidSerde
{
    public static void Serialize(Guid value, ISerializer serializer)
    {
        // .NET 5+: bigEndian: true produces RFC 4122 byte order,
        // matching Rust's uuid::Uuid::as_bytes() wire format.
        Span<byte> bytes = stackalloc byte[16];
        value.TryWriteBytes(bytes, bigEndian: true, out _);
        serializer.SerializeBytes(bytes.ToArray());
    }

    public static Guid Deserialize(IDeserializer deserializer)
    {
        var bytes = deserializer.DeserializeBytes();
        if (bytes.Length != 16)
        {
            throw new DeserializationError($"UUID must be 16 bytes, got {bytes.Length}");
        }
        return new Guid(bytes, bigEndian: true);
    }
}
"#;

/// C# `char` serialization helper class.
///
/// Emitted once per module (via `module_helpers`) when `Feature::Char` is
/// active. A Rust `char` is one Unicode scalar value, which a C# `char` (one
/// UTF-16 code unit) cannot hold outside the BMP, so the generated types
/// declare it as a `string`. Rust's `bincode` writes it as its UTF-8 bytes
/// with no length prefix, the first byte giving the length, which these write
/// and read a byte at a time through the runtime's `u8` methods.
const FEATURE_CHAR: &str = r#"internal static class CharSerde
{
    public static void Serialize(string value, ISerializer serializer)
    {
        if (value is null
            || global::System.Text.Rune.DecodeFromUtf16(value, out var rune, out var length) != global::System.Buffers.OperationStatus.Done
            || length != value.Length)
        {
            throw new SerializationError("A char must be exactly one Unicode scalar value");
        }
        var bytes = new byte[4];
        var count = rune.EncodeToUtf8(bytes);
        for (var i = 0; i < count; i++)
        {
            serializer.SerializeU8(bytes[i]);
        }
    }

    public static string Deserialize(IDeserializer deserializer)
    {
        var first = deserializer.DeserializeU8();
        var width = first switch
        {
            <= 0x7f => 1,
            >= 0xc2 and <= 0xdf => 2,
            >= 0xe0 and <= 0xef => 3,
            >= 0xf0 and <= 0xf4 => 4,
            _ => throw new DeserializationError("Invalid char encoding"),
        };
        var bytes = new byte[width];
        bytes[0] = first;
        for (var i = 1; i < width; i++)
        {
            bytes[i] = deserializer.DeserializeU8();
        }
        if (global::System.Text.Rune.DecodeFromUtf8(bytes, out var rune, out var length) != global::System.Buffers.OperationStatus.Done
            || length != width)
        {
            throw new DeserializationError("Invalid char encoding");
        }
        return rune.ToString();
    }
}
"#;

impl EmitterPlugin<CSharp> for BincodePlugin {
    fn runtime_declarations(&self) -> Vec<String> {
        naming::SERDE_RUNTIME_TYPES
            .iter()
            .copied()
            .chain([
                "Facet.Runtime.Bincode.BincodeDeserializer",
                "Facet.Runtime.Bincode.BincodeSerializer",
                "Facet.Runtime.Bincode.FacetHelpers",
                "Facet.Runtime.Bincode.IFacetDeserializable`1",
                "Facet.Runtime.Bincode.IFacetSerializable",
            ])
            .map(str::to_string)
            .collect()
    }

    /// Returns the core, serde, and bincode C# runtime sources to be written
    /// into the output directory alongside the generated code.
    fn runtime_files(&self) -> Vec<RuntimeFile> {
        vec![
            RuntimeFile {
                relative_path: "Facet/Runtime/Serde/Unit.cs".to_string(),
                contents: include_bytes!("../csharp/installer/runtime/core/Unit.cs").to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Serde/ISerializer.cs".to_string(),
                contents: include_bytes!("../csharp/installer/runtime/serde/ISerializer.cs")
                    .to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Serde/IDeserializer.cs".to_string(),
                contents: include_bytes!("../csharp/installer/runtime/serde/IDeserializer.cs")
                    .to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Serde/DeserializationError.cs".to_string(),
                contents: include_bytes!(
                    "../csharp/installer/runtime/serde/DeserializationError.cs"
                )
                .to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Serde/SerializationError.cs".to_string(),
                contents: include_bytes!("../csharp/installer/runtime/serde/SerializationError.cs")
                    .to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Bincode/BincodeSerializer.cs".to_string(),
                contents: include_bytes!(
                    "../csharp/installer/runtime/bincode/BincodeSerializer.cs"
                )
                .to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Bincode/BincodeDeserializer.cs".to_string(),
                contents: include_bytes!(
                    "../csharp/installer/runtime/bincode/BincodeDeserializer.cs"
                )
                .to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Bincode/IFacetSerializable.cs".to_string(),
                contents: include_bytes!(
                    "../csharp/installer/runtime/bincode/IFacetSerializable.cs"
                )
                .to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Bincode/IFacetDeserializable.cs".to_string(),
                contents: include_bytes!(
                    "../csharp/installer/runtime/bincode/IFacetDeserializable.cs"
                )
                .to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Bincode/FacetHelpers.cs".to_string(),
                contents: include_bytes!("../csharp/installer/runtime/bincode/FacetHelpers.cs")
                    .to_vec(),
            },
        ]
    }

    /// Returns `using` directives needed for bincode support.
    ///
    /// Always includes `Facet.Runtime.Bincode`.  When `Feature::Uuid` is
    /// active, also adds `System` so that `Guid` resolves.
    fn imports(&self, config: &CodeGeneratorConfig) -> Vec<String> {
        let mut imports = vec!["using Facet.Runtime.Bincode;".to_string()];
        if config.has_feature(Feature::Uuid) {
            imports.push("using System;".to_string());
        }
        imports
    }

    /// Emits the `UuidSerde` helper class when `Feature::Uuid` is active, and
    /// the `CharSerde` helper class when `Feature::Char` is.
    ///
    /// C# puts collection-type helpers (`FacetHelpers`) into a shared runtime
    /// file, so only UUID and `char` need a per-module snippet. The `char`
    /// helper is generated rather than in the runtime so that an external
    /// serde package needs nothing new.
    fn module_helpers(
        &self,
        w: &mut dyn IndentWrite,
        config: &CodeGeneratorConfig,
    ) -> io::Result<()> {
        for (feature, helper) in [(Feature::Uuid, FEATURE_UUID), (Feature::Char, FEATURE_CHAR)] {
            if config.has_feature(feature) {
                write!(
                    w,
                    "{}",
                    qualify_helper(helper, naming::QUALIFIED, |name| naming::shadows(
                        name, config
                    ))
                )?;
                writeln!(w)?;
            }
        }
        Ok(())
    }

    fn module_declarations(&self, config: &CodeGeneratorConfig) -> Vec<String> {
        let mut names: Vec<_> = config
            .registry_type_names()
            .iter()
            .filter(|name| config.generates(name))
            .filter(|name| {
                config.is_unit_enum(name)
                    || config.is_unit_enum(&crate::generation::csharp::requalify(config, name))
            })
            .map(|name| format!("{}Bincode", name.name.to_upper_camel_case()))
            .collect();
        for (feature, name) in [(Feature::Uuid, "UuidSerde"), (Feature::Char, "CharSerde")] {
            if config.has_feature(feature) {
                names.push(name.to_string());
            }
        }
        names
    }

    /// Injects `IFacetSerializable` and `IFacetDeserializable<T>` conformances.
    ///
    /// All-unit enums are plain C# `enum` types that cannot implement interfaces, so
    /// they return an empty list here; their bincode helpers are emitted in
    /// [`after_type`](Self::after_type) instead.
    fn type_conformances(&self, ctx: &EmitContext) -> Vec<String> {
        if is_all_unit_enum(ctx.container.format) {
            vec![]
        } else {
            let name = ctx.name().to_upper_camel_case();
            vec![
                "IFacetSerializable".to_string(),
                format!("IFacetDeserializable<{name}>"),
            ]
        }
    }

    /// Returns `false` for all-unit enums (their helpers live outside the type in
    /// [`after_type`](Self::after_type)); `true` for everything else.
    fn has_type_body(&self, ctx: &EmitContext) -> bool {
        !is_all_unit_enum(ctx.container.format)
    }

    /// Emits bincode methods inside the type body.
    ///
    /// - All-unit enum → nothing (helpers go in `after_type`)
    /// - Non-unit enum → abstract `Serialize`, per-variant helpers, static `Deserialize`
    /// - Everything else → `Serialize`, `Deserialize`, `BincodeSerialize`, `BincodeDeserialize`
    fn type_body(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        if let ContainerFormat::Enum(variants_map, _, _) = ctx.container.format {
            if is_all_unit_enum(ctx.container.format) {
                return Ok(());
            }
            let scope = Scope::new(ctx.config).with_members(
                variants_map
                    .values()
                    .map(|v| (naming::variant_record_name(ctx.name(), &v.name), None)),
            );
            write_record_bincode_helpers(w, ctx.name(), variants_map, &scope)
        } else {
            let fields = ctx.fields();
            let properties = naming::struct_properties(ctx.name(), &fields);
            let scope = Scope::new(ctx.config).with_members(
                properties
                    .iter()
                    .zip(&fields)
                    .map(|(property, f)| (property.clone(), Some(&f.value))),
            );
            write_class_bincode_methods(
                w,
                &ctx.name().to_upper_camel_case(),
                &fields,
                &properties,
                &scope,
            )
        }
    }

    /// Emits the `{EnumName}Bincode` static helper class after all-unit enum declarations.
    fn after_type(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        if let ContainerFormat::Enum(variants_map, _, _) = ctx.container.format
            && is_all_unit_enum(ctx.container.format)
        {
            writeln!(w)?;
            return write_enum_bincode_helpers(w, &ctx.name().to_upper_camel_case(), variants_map);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Internal predicate
// ---------------------------------------------------------------------------

/// Returns `true` when every variant of the given `ContainerFormat::Enum` is
/// [`VariantFormat::Unit`] (i.e. this is a C-style enum).
fn is_all_unit_enum(format: &ContainerFormat) -> bool {
    if let ContainerFormat::Enum(variants, _, _) = format {
        variants
            .values()
            .all(|v| matches!(v.value, VariantFormat::Unit))
    } else {
        false
    }
}

// ---------------------------------------------------------------------------
// Member scope
// ---------------------------------------------------------------------------

/// What a simple name means inside the generated member being written.
///
/// C# looks a simple name up among the members of the enclosing types before
/// it looks at the namespace, so a property or nested type of the same name
/// hides a type: a class with a property `Presence` of any type but `Presence`
/// turns `Presence.Deserialize(d)` in its static `Deserialize` into a call on
/// the instance property (CS0120), and a property `FacetHelpers` does the same
/// to a runtime helper. `members` holds the names of every property and nested
/// type in scope, and a static call on a type whose first name segment is one
/// of them is written through its `global::` qualified name instead.
///
/// C#'s "Color Color" rule lets a property of the very type it's named after
/// stand for the type too, so `Card { presence: Presence }` already compiles
/// and its call stays bare. Only a reference that doesn't compile is
/// qualified, so the output for everything that already compiled is unchanged.
struct Scope<'a> {
    cfg: &'a CodeGeneratorConfig,
    members: Vec<Member>,
}

/// A property or nested type in scope.
#[derive(Clone)]
struct Member {
    name: String,
    /// The type a property holds, when it's a named type (or an optional one:
    /// every named type but a C-style enum is a C# reference type, for which
    /// `T?` is `T`). `None` for any other property, and for a nested type.
    type_name: Option<QualifiedTypeName>,
}

impl Member {
    fn new(name: String, format: Option<&Format>) -> Self {
        let type_name = match format {
            Some(Format::TypeName(qtn)) => Some(qtn.clone()),
            Some(Format::Option(inner)) => match inner.as_ref() {
                Format::TypeName(qtn) => Some(qtn.clone()),
                _ => None,
            },
            _ => None,
        };
        Self { name, type_name }
    }
}

impl<'a> Scope<'a> {
    /// A scope with no members that could hide a type — what a plugin calling
    /// [`write_serialize_value`] gets, since its members are its own.
    const fn new(cfg: &'a CodeGeneratorConfig) -> Self {
        Self {
            cfg,
            members: Vec::new(),
        }
    }

    /// This scope, with `members` added: each a property's name and format,
    /// or a nested type's name and `None`.
    fn with_members<'f>(
        &self,
        members: impl IntoIterator<Item = (String, Option<&'f Format>)>,
    ) -> Self {
        let members = self
            .members
            .iter()
            .cloned()
            .chain(
                members
                    .into_iter()
                    .map(|(name, format)| Member::new(name, format)),
            )
            .collect();
        Self {
            cfg: self.cfg,
            members,
        }
    }

    /// Whether a member hides the first segment of `name`, a reference to
    /// `type_name` if it names a type rather than a helper class.
    fn hides(&self, name: &str, type_name: Option<&QualifiedTypeName>) -> bool {
        let first = name.split('.').next().unwrap_or(name);
        self.members.iter().any(|member| {
            member.name == first
                // "Color Color": a property of the very type it names.
                && !(first == name && type_name.is_some() && member.type_name.as_ref() == type_name)
        })
    }

    /// The name to call a static member of `qualified_type_name` (with
    /// `suffix` appended, as in `{Enum}Bincode`) through.
    fn type_target(&self, qualified_type_name: &QualifiedTypeName, suffix: &str) -> String {
        let name = format!(
            "{}{suffix}",
            naming::format_qualified_type_name(qualified_type_name)
        );
        let type_name = suffix.is_empty().then_some(qualified_type_name);
        if self.hides(&name, type_name) {
            naming::global_name(&name, &qualified_type_name.namespace, self.cfg)
        } else {
            name
        }
    }

    /// The name to call the static class `name`, declared in `namespace`,
    /// through.
    fn helper_target(&self, name: &'static str, namespace: &str) -> String {
        if self.hides(name, None) {
            format!("global::{namespace}.{name}")
        } else {
            name.to_string()
        }
    }

    fn facet_helpers(&self) -> String {
        self.helper_target("FacetHelpers", "Facet.Runtime.Bincode")
    }

    /// `UuidSerde` is emitted into every module's own namespace.
    fn uuid_serde(&self) -> String {
        self.helper_target("UuidSerde", &naming::namespace_name(self.cfg.module_name()))
    }

    /// `CharSerde` is emitted into every module's own namespace.
    fn char_serde(&self) -> String {
        self.helper_target("CharSerde", &naming::namespace_name(self.cfg.module_name()))
    }
}

// ---------------------------------------------------------------------------
// Main code-generation functions
// ---------------------------------------------------------------------------

/// Writes `Serialize`, `Deserialize`, `BincodeSerialize`, and `BincodeDeserialize`
/// methods into the body of a `class` or `sealed record` type, whose
/// `properties` are the C# names of `fields`.
fn write_class_bincode_methods(
    w: &mut dyn IndentWrite,
    class_name: &str,
    fields: &[Named<Format>],
    properties: &[String],
    scope: &Scope<'_>,
) -> io::Result<()> {
    writeln!(w, "public void Serialize(ISerializer serializer)")?;
    with_block(w, Newlines::BOTH, |w| {
        writeln!(w, "serializer.IncreaseContainerDepth();")?;
        for (field, property) in fields.iter().zip(properties) {
            write_serialize_statement(w, property, &field.value, scope)?;
        }
        writeln!(w, "serializer.DecreaseContainerDepth();")?;
        Ok(())
    })?;

    writeln!(w)?;
    writeln!(
        w,
        "public static {class_name} Deserialize(IDeserializer deserializer)"
    )?;
    with_block(w, Newlines::BOTH, |w| {
        writeln!(w, "deserializer.IncreaseContainerDepth();")?;
        for field in fields {
            let lower_camel_name = field.name.to_lower_camel_case();
            let local_name = escape_identifier(&lower_camel_name);
            write_deserialize_binding(w, &local_name, &field.value, scope)?;
        }
        writeln!(w, "deserializer.DecreaseContainerDepth();")?;
        if fields.is_empty() {
            writeln!(w, "return new {class_name}();")?;
        } else {
            write!(w, "return new {class_name} ")?;
            with_block(w, Newlines::OPEN, |w| {
                for (field, prop_name) in fields.iter().zip(properties) {
                    let lower_camel_name = field.name.to_lower_camel_case();
                    let local_name = escape_identifier(&lower_camel_name);
                    writeln!(w, "{prop_name} = {local_name},")?;
                }
                Ok(())
            })?;
            writeln!(w, ";")?;
        }
        Ok(())
    })?;

    writeln!(w)?;
    writeln!(w, "public byte[] BincodeSerialize()")?;
    with_block(w, Newlines::BOTH, |w| {
        writeln!(w, "var serializer = new BincodeSerializer();")?;
        writeln!(w, "Serialize(serializer);")?;
        writeln!(w, "return serializer.GetBytes();")?;
        Ok(())
    })?;

    writeln!(w)?;
    writeln!(
        w,
        "public static {class_name} BincodeDeserialize(byte[] input)"
    )?;
    with_block(w, Newlines::BOTH, |w| {
        writeln!(w, "if (input is null)")?;
        with_block(w, Newlines::BOTH, |w| {
            writeln!(
                w,
                "throw new DeserializationError(\"Cannot deserialize null array\");"
            )?;
            Ok(())
        })?;
        writeln!(w, "var deserializer = new BincodeDeserializer(input);")?;
        writeln!(w, "var value = Deserialize(deserializer);")?;
        writeln!(w, "if (deserializer.GetBufferOffset() < input.Length)")?;
        with_block(w, Newlines::BOTH, |w| {
            writeln!(
                w,
                "throw new DeserializationError(\"Some input bytes were not read\");"
            )?;
            Ok(())
        })?;
        writeln!(w, "return value;")?;
        Ok(())
    })?;

    Ok(())
}

/// Writes the bincode helpers for an `abstract record` type hierarchy:
///
/// - `public abstract void Serialize(ISerializer serializer);`
/// - Per-variant `private static Deserialize{Variant}` methods
/// - Per-variant `public sealed partial record {Variant}` with `Serialize` override
/// - `public static {Base} Deserialize(IDeserializer deserializer)` dispatch
/// - `BincodeSerialize` / `BincodeDeserialize` wrappers
fn write_record_bincode_helpers(
    w: &mut dyn IndentWrite,
    enum_name: &str,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    scope: &Scope<'_>,
) -> io::Result<()> {
    // The record is declared with this name. `enum_name` stays the Rust name,
    // because the `naming` functions take Rust names.
    let base_name = enum_name.to_upper_camel_case();
    writeln!(w, "public abstract void Serialize(ISerializer serializer);")?;
    writeln!(w)?;

    for (write, _, variant) in wire_indexes(variants) {
        let variant_name = naming::variant_record_name(enum_name, &variant.name);

        writeln!(
            w,
            "private static {base_name} Deserialize{variant_name}(IDeserializer deserializer)"
        )?;
        with_block(w, Newlines::BOTH, |w| {
            deserializer_variant_body(w, &variant_name, variant, scope)
        })?;
        writeln!(w)?;

        writeln!(w, "public sealed partial record {variant_name}")?;
        with_block(w, Newlines::BOTH, |w| {
            writeln!(w, "public override void Serialize(ISerializer serializer)")?;
            with_block(w, Newlines::BOTH, |w| {
                writeln!(w, "serializer.IncreaseContainerDepth();")?;
                writeln!(w, "serializer.SerializeVariantIndex({write});")?;
                serializer_variant_body_write(
                    w,
                    enum_name,
                    variant,
                    &variant_scope(scope, enum_name, variant),
                )?;
                writeln!(w, "serializer.DecreaseContainerDepth();")?;
                Ok(())
            })?;
            writeln!(w)?;
            Ok(())
        })?;
    }

    writeln!(
        w,
        "public static {base_name} Deserialize(IDeserializer deserializer)"
    )?;
    with_block(w, Newlines::BOTH, |w| {
        writeln!(w, "deserializer.IncreaseContainerDepth();")?;
        writeln!(w, "var index = deserializer.DeserializeVariantIndex();")?;
        writeln!(w, "{base_name} value = index switch")?;
        with_block(w, Newlines::BOTH, |w| {
            for (_, read, variant) in wire_indexes(variants) {
                let variant_name = naming::variant_record_name(enum_name, &variant.name);
                writeln!(w, "{read} => Deserialize{variant_name}(deserializer),")?;
            }
            writeln!(
                w,
                "_ => throw new DeserializationError(\"Unknown variant index for {base_name}: \" + index),"
            )?;
            Ok(())
        })?;
        writeln!(w, ";")?;
        writeln!(w, "deserializer.DecreaseContainerDepth();")?;
        writeln!(w, "return value;")?;
        Ok(())
    })?;

    writeln!(w)?;
    writeln!(w, "public byte[] BincodeSerialize()")?;
    with_block(w, Newlines::BOTH, |w| {
        writeln!(w, "var serializer = new BincodeSerializer();")?;
        writeln!(w, "Serialize(serializer);")?;
        writeln!(w, "return serializer.GetBytes();")?;
        Ok(())
    })?;

    writeln!(w)?;
    writeln!(
        w,
        "public static {base_name} BincodeDeserialize(byte[] input)"
    )?;
    with_block(w, Newlines::BOTH, |w| {
        writeln!(w, "if (input is null)")?;
        with_block(w, Newlines::BOTH, |w| {
            writeln!(
                w,
                "throw new DeserializationError(\"Cannot deserialize null array\");"
            )?;
            Ok(())
        })?;
        writeln!(w, "var deserializer = new BincodeDeserializer(input);")?;
        writeln!(w, "var value = Deserialize(deserializer);")?;
        writeln!(w, "if (deserializer.GetBufferOffset() < input.Length)")?;
        with_block(w, Newlines::BOTH, |w| {
            writeln!(
                w,
                "throw new DeserializationError(\"Some input bytes were not read\");"
            )?;
            Ok(())
        })?;
        writeln!(w, "return value;")?;
        Ok(())
    })?;

    Ok(())
}

/// Writes the static `{EnumName}Bincode` helper class for a C-style (all-unit-variant) enum.
///
/// Because plain C# `enum` types cannot implement interfaces, all bincode serialization
/// logic is placed in a separate static class with `Serialize`, `Deserialize`,
/// `BincodeSerialize`, and `BincodeDeserialize` static methods.
fn write_enum_bincode_helpers(
    w: &mut dyn IndentWrite,
    enum_name: &str,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
) -> io::Result<()> {
    writeln!(w, "/// <summary>")?;
    writeln!(
        w,
        "/// Bincode serialization helpers for <see cref=\"{enum_name}\"/>."
    )?;
    writeln!(w, "/// </summary>")?;
    write!(w, "public static class {enum_name}Bincode ")?;
    with_block(w, Newlines::BOTH, |w| {
        writeln!(
            w,
            "public static void Serialize({enum_name} value, ISerializer serializer)"
        )?;
        with_block(w, Newlines::BOTH, |w| {
            writeln!(w, "serializer.IncreaseContainerDepth();")?;
            writeln!(w, "serializer.SerializeVariantIndex((uint)value);")?;
            writeln!(w, "serializer.DecreaseContainerDepth();")?;
            Ok(())
        })?;

        writeln!(w)?;
        writeln!(
            w,
            "public static {enum_name} Deserialize(IDeserializer deserializer)"
        )?;
        with_block(w, Newlines::BOTH, |w| {
            writeln!(w, "deserializer.IncreaseContainerDepth();")?;
            writeln!(w, "var index = deserializer.DeserializeVariantIndex();")?;
            writeln!(w, "deserializer.DecreaseContainerDepth();")?;
            writeln!(w, "return index switch")?;
            with_block(w, Newlines::BOTH, |w| {
                for (_, read, variant) in wire_indexes(variants) {
                    writeln!(
                        w,
                        "{} => {}.{},",
                        read,
                        enum_name,
                        variant.name.to_upper_camel_case()
                    )?;
                }
                writeln!(
                    w,
                    "_ => throw new DeserializationError(\"Unknown variant index for {enum_name}: \" + index),"
                )?;
                Ok(())
            })?;
            writeln!(w, ";")?;
            Ok(())
        })?;

        writeln!(w)?;
        writeln!(
            w,
            "public static byte[] BincodeSerialize({enum_name} value)"
        )?;
        with_block(w, Newlines::BOTH, |w| {
            writeln!(w, "var serializer = new BincodeSerializer();")?;
            writeln!(w, "Serialize(value, serializer);")?;
            writeln!(w, "return serializer.GetBytes();")?;
            Ok(())
        })?;

        writeln!(w)?;
        writeln!(
            w,
            "public static {enum_name} BincodeDeserialize(byte[] input)"
        )?;
        with_block(w, Newlines::BOTH, |w| {
            writeln!(w, "if (input is null)")?;
            with_block(w, Newlines::BOTH, |w| {
                writeln!(
                    w,
                    "throw new DeserializationError(\"Cannot deserialize null array\");"
                )?;
                Ok(())
            })?;
            writeln!(w, "var deserializer = new BincodeDeserializer(input);")?;
            writeln!(w, "var value = Deserialize(deserializer);")?;
            writeln!(w, "if (deserializer.GetBufferOffset() < input.Length)")?;
            with_block(w, Newlines::BOTH, |w| {
                writeln!(
                    w,
                    "throw new DeserializationError(\"Some input bytes were not read\");"
                )?;
                Ok(())
            })?;
            writeln!(w, "return value;")?;
            Ok(())
        })?;

        Ok(())
    })?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Variant body helpers
// ---------------------------------------------------------------------------

/// The scope inside a variant's nested record: its own properties, on top of
/// the base record's members (every variant's record).
fn variant_scope<'a>(
    scope: &Scope<'a>,
    enum_name: &str,
    variant: &Named<VariantFormat>,
) -> Scope<'a> {
    let properties = naming::variant_properties(enum_name, variant)
        .into_iter()
        .map(|(name, format)| (name, Some(format)));
    scope.with_members(properties)
}

/// Dispatches on the variant format to write the serialization body statements inside
/// a variant's `Serialize` override (after `IncreaseContainerDepth` /
/// `SerializeVariantIndex` have already been written).
fn serializer_variant_body_write(
    w: &mut dyn IndentWrite,
    enum_name: &str,
    variant: &Named<VariantFormat>,
    scope: &Scope<'_>,
) -> io::Result<()> {
    for (name, format) in naming::variant_properties(enum_name, variant) {
        write_serialize_statement(w, &name, format, scope)?;
    }
    Ok(())
}

/// Dispatches on the variant format to write the full body of a
/// `private static Deserialize{Variant}` method (including the `return` statement),
/// where `record` is the C# name of the variant's record.
fn deserializer_variant_body(
    w: &mut dyn IndentWrite,
    record: &str,
    variant: &Named<VariantFormat>,
    scope: &Scope<'_>,
) -> io::Result<()> {
    match &variant.value {
        VariantFormat::Unit => writeln!(w, "return new {record}();"),
        VariantFormat::NewType(format) => {
            write_deserialize_binding(w, "value", format, scope)?;
            writeln!(w, "return new {record}(value);")
        }
        VariantFormat::Tuple(formats) => {
            for (index, format) in formats.iter().enumerate() {
                write_deserialize_binding(w, &format!("field{index}"), format, scope)?;
            }
            let args = (0..formats.len())
                .map(|i| format!("field{i}"))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(w, "return new {record}({args});")
        }
        VariantFormat::Struct(fields) => {
            for field in fields {
                let lower_camel_name = field.name.to_lower_camel_case();
                let local_name = escape_identifier(&lower_camel_name);
                write_deserialize_binding(w, &local_name, &field.value, scope)?;
            }
            let args = fields
                .iter()
                .map(|field| escape_identifier(&field.name.to_lower_camel_case()).into_owned())
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(w, "return new {record}({args});")
        }
        VariantFormat::Variable(_) => unreachable!("placeholders should not get this far"),
    }
}

// ---------------------------------------------------------------------------
// Serialize / deserialize expression writers
// ---------------------------------------------------------------------------

/// Writes a bare serialize expression (no semicolons, no trailing newline).
///
/// # Examples
///
/// - `I32` with val=`"x"`, ser=`"serializer"` → `serializer.SerializeI32(x)`
/// - `Seq(I32)` with val=`"items"` → `FacetHelpers.SerializeCollection(items, serializer, (item, s) => s.SerializeI32(item))`
/// - C-style enum field → `ColorBincode.Serialize(color, serializer)`
///
/// `Tuple` is not handled here — callers must expand tuples before calling this function.
fn write_serialize_expr(
    w: &mut dyn IndentWrite,
    val: &str,
    ser: &str,
    format: &Format,
    scope: &Scope<'_>,
) -> io::Result<()> {
    let format = unwrap_single(format);
    let helpers = scope.facet_helpers();
    match format {
        Format::Variable(_) => unreachable!("placeholders should not get this far"),
        Format::TypeName(qtn) if scope.cfg.is_unit_enum(qtn) => {
            let helper = scope.type_target(qtn, "Bincode");
            write!(w, "{helper}.Serialize({val}, {ser})")
        }
        Format::TypeName(_) => write!(w, "{val}.Serialize({ser})"),
        Format::Unit => write!(w, "{ser}.SerializeUnit({val})"),
        Format::Bool => write!(w, "{ser}.SerializeBool({val})"),
        Format::I8 => write!(w, "{ser}.SerializeI8({val})"),
        Format::I16 => write!(w, "{ser}.SerializeI16({val})"),
        Format::I32 => write!(w, "{ser}.SerializeI32({val})"),
        Format::I64 => write!(w, "{ser}.SerializeI64({val})"),
        Format::I128 => write!(w, "{ser}.SerializeI128({val})"),
        Format::U8 => write!(w, "{ser}.SerializeU8({val})"),
        Format::U16 => write!(w, "{ser}.SerializeU16({val})"),
        Format::U32 => write!(w, "{ser}.SerializeU32({val})"),
        Format::U64 => write!(w, "{ser}.SerializeU64({val})"),
        Format::U128 => write!(w, "{ser}.SerializeU128({val})"),
        Format::F32 => write!(w, "{ser}.SerializeF32({val})"),
        Format::F64 => write!(w, "{ser}.SerializeF64({val})"),
        Format::Char => write!(w, "{}.Serialize({val}, {ser})", scope.char_serde()),
        Format::Str => write!(w, "{ser}.SerializeStr({val})"),
        Format::Bytes => write!(w, "{ser}.SerializeBytes({val})"),
        Format::Uuid => write!(w, "{}.Serialize({val}, {ser})", scope.uuid_serde()),
        Format::Option(inner) => {
            let helper = option_serialize_helper(inner, scope.cfg);
            write!(w, "{helpers}.{helper}({val}, {ser}, ")?;
            write_serialize_lambda(w, inner, scope)?;
            write!(w, ")")
        }
        Format::Seq(inner) | Format::Set(inner) => {
            write!(w, "{helpers}.SerializeCollection({val}, {ser}, ")?;
            write_serialize_lambda(w, inner, scope)?;
            write!(w, ")")
        }
        Format::Map { key, value } => {
            write!(w, "{helpers}.SerializeMap({val}, {ser}, ")?;
            write_serialize_lambda(w, key, scope)?;
            write!(w, ", ")?;
            write_serialize_lambda(w, value, scope)?;
            write!(w, ")")
        }
        Format::Tuple(_) => unreachable!("tuples are handled by callers"),
        Format::TupleArray { content, .. } => {
            write!(w, "{helpers}.SerializeArray({val}, {ser}, ")?;
            write_serialize_lambda(w, content, scope)?;
            write!(w, ")")
        }
    }
}

/// Writes a bare deserialize expression (no semicolons, no trailing newline).
///
/// # Examples
///
/// - `I32` with de=`"deserializer"` → `deserializer.DeserializeI32()`
/// - `Seq(I32)` → `FacetHelpers.DeserializeList(deserializer, d => d.DeserializeI32())`
/// - C-style enum field → `ColorBincode.Deserialize(deserializer)`
///
/// `Tuple` is not handled here — callers must expand tuples before calling this function.
fn write_deserialize_expr(
    w: &mut dyn IndentWrite,
    de: &str,
    format: &Format,
    scope: &Scope<'_>,
) -> io::Result<()> {
    let format = unwrap_single(format);
    let helpers = scope.facet_helpers();
    match format {
        Format::Variable(_) => unreachable!("placeholders should not get this far"),
        Format::TypeName(qtn) if scope.cfg.is_unit_enum(qtn) => {
            let helper = scope.type_target(qtn, "Bincode");
            write!(w, "{helper}.Deserialize({de})")
        }
        Format::TypeName(qtn) => {
            let type_name = scope.type_target(qtn, "");
            write!(w, "{type_name}.Deserialize({de})")
        }
        Format::Unit => write!(w, "{de}.DeserializeUnit()"),
        Format::Bool => write!(w, "{de}.DeserializeBool()"),
        Format::I8 => write!(w, "{de}.DeserializeI8()"),
        Format::I16 => write!(w, "{de}.DeserializeI16()"),
        Format::I32 => write!(w, "{de}.DeserializeI32()"),
        Format::I64 => write!(w, "{de}.DeserializeI64()"),
        Format::I128 => write!(w, "{de}.DeserializeI128()"),
        Format::U8 => write!(w, "{de}.DeserializeU8()"),
        Format::U16 => write!(w, "{de}.DeserializeU16()"),
        Format::U32 => write!(w, "{de}.DeserializeU32()"),
        Format::U64 => write!(w, "{de}.DeserializeU64()"),
        Format::U128 => write!(w, "{de}.DeserializeU128()"),
        Format::F32 => write!(w, "{de}.DeserializeF32()"),
        Format::F64 => write!(w, "{de}.DeserializeF64()"),
        Format::Char => write!(w, "{}.Deserialize({de})", scope.char_serde()),
        Format::Str => write!(w, "{de}.DeserializeStr()"),
        Format::Bytes => write!(w, "{de}.DeserializeBytes()"),
        Format::Uuid => write!(w, "{}.Deserialize({de})", scope.uuid_serde()),
        Format::Option(inner) => {
            let helper = option_deserialize_helper(inner, scope.cfg);
            write!(w, "{helpers}.{helper}({de}, ")?;
            write_deserialize_lambda(w, inner, scope)?;
            write!(w, ")")
        }
        Format::Seq(inner) => {
            write!(w, "{helpers}.DeserializeList({de}, ")?;
            write_deserialize_lambda(w, inner, scope)?;
            write!(w, ")")
        }
        Format::Set(inner) => {
            write!(w, "{helpers}.DeserializeSet({de}, ")?;
            write_deserialize_lambda(w, inner, scope)?;
            write_key_comparer(w, inner, scope)?;
            write!(w, ")")
        }
        Format::Map { key, value } => {
            write!(w, "{helpers}.DeserializeMap({de}, ")?;
            write_deserialize_lambda(w, key, scope)?;
            write!(w, ", ")?;
            write_deserialize_lambda(w, value, scope)?;
            write_key_comparer(w, key, scope)?;
            write!(w, ")")
        }
        Format::Tuple(_) => unreachable!("tuples are handled by callers"),
        Format::TupleArray { content, size } => {
            write!(w, "{helpers}.DeserializeArray({de}, {size}, ")?;
            write_deserialize_lambda(w, content, scope)?;
            write!(w, ")")
        }
    }
}

/// Write the bincode serialization statement(s) for `value_expr`, a C#
/// expression of the type described by `format`.
///
/// This is the same code the plugin emits for a property, exposed for plugins
/// that need to serialize a value of a type they looked up with
/// [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of).
///
/// The type names in `format` must be in the emitter's spelling. A format from
/// [`EmitContext`] already is, but one from `format_of` is in registry
/// spelling, so requalify it with
/// [`csharp::requalify_format`](crate::generation::csharp::requalify_format) first.
///
/// # Preconditions
///
/// A variable named `serializer`, of type `ISerializer`, must be in scope at
/// the point of the emitted code. Container depth is *not* managed here —
/// that is the caller's job, exactly as it is for the generated `Serialize`
/// methods. `config` decides how a named type is serialized: C-style enums
/// (all-unit-variant enums) become plain C# `enum`s and go through their
/// static `{Enum}Bincode` helper, and the emitter recognises them through
/// [`CodeGeneratorConfig::is_unit_enum`], so pass the config for the module
/// being generated.
///
/// # Errors
///
/// Returns an error if writing to `w` fails.
pub fn write_serialize_value(
    w: &mut dyn IndentWrite,
    value_expr: &str,
    format: &Format,
    config: &CodeGeneratorConfig,
) -> io::Result<()> {
    write_serialize_statement(w, value_expr, format, &Scope::new(config))
}

/// Writes a top-level serialize statement: `expr;\n`.
///
/// Tuples are expanded inline — each element becomes its own statement, accessing
/// `.Item1`, `.Item2`, etc. on the value expression.
fn write_serialize_statement(
    w: &mut dyn IndentWrite,
    value_expr: &str,
    format: &Format,
    scope: &Scope<'_>,
) -> io::Result<()> {
    let format = unwrap_single(format);
    if let Format::Tuple(formats) = format {
        for (index, inner) in formats.iter().enumerate() {
            write_serialize_statement(w, &format!("{value_expr}.Item{}", index + 1), inner, scope)?;
        }
        Ok(())
    } else {
        write_serialize_expr(w, value_expr, "serializer", format, scope)?;
        writeln!(w, ";")
    }
}

/// Writes a top-level deserialize binding: `var {name} = expr;\n`.
///
/// Tuples are expanded — each element is bound to `{name}_item1`, `{name}_item2`, etc.,
/// then combined into a C# value tuple literal.
fn write_deserialize_binding(
    w: &mut dyn IndentWrite,
    var_name: &str,
    format: &Format,
    scope: &Scope<'_>,
) -> io::Result<()> {
    write_deserialize_locals(w, var_name, "deserializer", "\n", format, scope)
}

/// Writes `var {name} = expr;` followed by `end`, reading from `de`.
///
/// Tuples are expanded as in [`write_deserialize_binding`], at any depth, so a
/// statement lambda can bind a tuple nested in its tuple under unique names.
fn write_deserialize_locals(
    w: &mut dyn IndentWrite,
    var_name: &str,
    de: &str,
    end: &str,
    format: &Format,
    scope: &Scope<'_>,
) -> io::Result<()> {
    let format = unwrap_single(format);
    if let Format::Tuple(formats) = format {
        for (index, inner) in formats.iter().enumerate() {
            let name = format!("{var_name}_item{}", index + 1);
            write_deserialize_locals(w, &name, de, end, inner, scope)?;
        }
        if formats.is_empty() {
            let unit = naming::builtin("Unit", scope.cfg);
            write!(w, "var {var_name} = new {unit}();{end}")
        } else {
            let values = (0..formats.len())
                .map(|i| format!("{var_name}_item{}", i + 1))
                .collect::<Vec<_>>()
                .join(", ");
            write!(w, "var {var_name} = ({values});{end}")
        }
    } else {
        write!(w, "var {var_name} = ")?;
        write_deserialize_expr(w, de, format, scope)?;
        write!(w, ";{end}")
    }
}

/// Writes a C# serialize lambda: `(item, s) => expr`.
///
/// For tuples, emits a statement lambda:
/// `(item, s) => { s.SerializeI32(item.Item1); s.SerializeBool(item.Item2); }`
fn write_serialize_lambda(
    w: &mut dyn IndentWrite,
    format: &Format,
    scope: &Scope<'_>,
) -> io::Result<()> {
    let format = unwrap_single(format);
    match format {
        Format::Tuple(formats) if formats.is_empty() => {
            write!(w, "(item, s) => s.SerializeUnit(item)")
        }
        Format::Tuple(formats) => {
            write!(w, "(item, s) => {{ ")?;
            for (index, inner) in formats.iter().enumerate() {
                write_serialize_tuple_stmts(
                    w,
                    &format!("item.Item{}", index + 1),
                    "s",
                    inner,
                    scope,
                )?;
            }
            write!(w, "}}")
        }
        _ => {
            write!(w, "(item, s) => ")?;
            write_serialize_expr(w, "item", "s", format, scope)
        }
    }
}

/// Writes `, comparer` after the arguments of `DeserializeSet` or
/// `DeserializeMap`, when an element or key of `format` needs a comparer to
/// compare by content (redbadger/facet-generate#347). Without it, the set or
/// dictionary finds a `byte[]` or collection key by reference.
///
/// The expression makes the comparer each time the set or map is read. This
/// is a small allocation beside the set or map itself.
fn write_key_comparer(
    w: &mut dyn IndentWrite,
    format: &Format,
    scope: &Scope<'_>,
) -> io::Result<()> {
    if needs_deep_equality(format) {
        let hidden: Vec<String> = scope
            .members
            .iter()
            .map(|member| member.name.clone())
            .collect();
        write!(w, ", {}", render_comparer(format, scope.cfg, &hidden))?;
    }
    Ok(())
}

/// Writes a C# deserialize lambda: `d => expr`.
///
/// For tuples, emits a statement lambda:
/// `d => { var item1 = d.DeserializeI32(); var item2 = ...; return (item1, item2); }`
///
/// A tuple nested in the tuple is bound element by element, as
/// `var item2_item1 = ...; var item2 = (item2_item1, ...);`.
fn write_deserialize_lambda(
    w: &mut dyn IndentWrite,
    format: &Format,
    scope: &Scope<'_>,
) -> io::Result<()> {
    let format = unwrap_single(format);
    match format {
        Format::Tuple(formats) if formats.is_empty() => {
            write!(w, "d => d.DeserializeUnit()")
        }
        Format::Tuple(formats) => {
            write!(w, "d => {{ ")?;
            for (index, inner) in formats.iter().enumerate() {
                let name = format!("item{}", index + 1);
                write_deserialize_locals(w, &name, "d", " ", inner, scope)?;
            }
            let values = (0..formats.len())
                .map(|i| format!("item{}", i + 1))
                .collect::<Vec<_>>()
                .join(", ");
            write!(w, "return ({values}); }}")
        }
        _ => {
            write!(w, "d => ")?;
            write_deserialize_expr(w, "d", format, scope)
        }
    }
}

/// Writes inline serialize statements for tuple elements inside a statement lambda,
/// flattening nested tuples into their constituent parts.
///
/// Each non-tuple element becomes `expr; `. Nested tuples are recursively decomposed
/// via `.ItemN` access.
fn write_serialize_tuple_stmts(
    w: &mut dyn IndentWrite,
    val: &str,
    ser: &str,
    format: &Format,
    scope: &Scope<'_>,
) -> io::Result<()> {
    let format = unwrap_single(format);
    if let Format::Tuple(formats) = format {
        for (index, inner) in formats.iter().enumerate() {
            write_serialize_tuple_stmts(w, &format!("{val}.Item{}", index + 1), ser, inner, scope)?;
        }
        Ok(())
    } else {
        write_serialize_expr(w, val, ser, format, scope)?;
        write!(w, "; ")
    }
}

// ---------------------------------------------------------------------------
// Option helpers
// ---------------------------------------------------------------------------

/// Returns the `FacetHelpers` method name for serializing an `Option<T>`.
///
/// Value types (including C-style enums) use `SerializeOption`; reference types
/// use `SerializeOptionRef`.
fn option_serialize_helper(inner: &Format, cfg: &CodeGeneratorConfig) -> &'static str {
    if is_csharp_value_type(inner, cfg) {
        "SerializeOption"
    } else {
        "SerializeOptionRef"
    }
}

/// Returns the `FacetHelpers` method name for deserializing an `Option<T>`.
///
/// Value types (including C-style enums) use `DeserializeOption`; reference
/// types use `DeserializeOptionRef`.
fn option_deserialize_helper(inner: &Format, cfg: &CodeGeneratorConfig) -> &'static str {
    if is_csharp_value_type(inner, cfg) {
        "DeserializeOption"
    } else {
        "DeserializeOptionRef"
    }
}

// ---------------------------------------------------------------------------
// Type rendering helpers
// ---------------------------------------------------------------------------

/// Returns `true` for C# value types (structs, primitives, tuples, and C-style
/// enums) that use `SerializeOption` / `DeserializeOption` rather than the
/// `…Ref` variants.
fn is_csharp_value_type(format: &Format, cfg: &CodeGeneratorConfig) -> bool {
    crate::generation::csharp::is_value_type(format, cfg)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generation::{
        CodeGeneratorConfig, Container,
        bincode::BincodePlugin,
        indent::{IndentConfig, IndentedWriter},
        plugin::EmitContext,
    };
    use crate::reflection::format::{ContainerFormat, Doc, EnumTagging, QualifiedTypeName};

    fn render(f: impl FnOnce(&mut dyn IndentWrite) -> io::Result<()>) -> String {
        let mut buf = Vec::new();
        let mut w = IndentedWriter::new(&mut buf, IndentConfig::Space(4));
        f(&mut w).unwrap();
        String::from_utf8(buf).unwrap()
    }

    // -------------------------------------------------------------------------
    // imports
    // -------------------------------------------------------------------------

    #[test]
    fn imports_returns_bincode() {
        let plugin = &BincodePlugin as &dyn EmitterPlugin<CSharp>;
        let cfg = CodeGeneratorConfig::new("test".to_string());
        let imports: Vec<String> = plugin.imports(&cfg);
        assert_eq!(imports, vec!["using Facet.Runtime.Bincode;"]);
    }

    // -------------------------------------------------------------------------
    // type_conformances
    // -------------------------------------------------------------------------

    #[test]
    fn type_conformances_struct() {
        let plugin = &BincodePlugin as &dyn EmitterPlugin<CSharp>;
        let config = CodeGeneratorConfig::new("test".to_string());
        let name = QualifiedTypeName::root("MyStruct".to_string());
        let format = ContainerFormat::Struct(vec![], Doc::default());
        let container = Container {
            name: &name,
            format: &format,
        };
        let ctx = EmitContext::top_level(&container, &config);

        let conformances = plugin.type_conformances(&ctx);
        assert!(
            conformances.iter().any(|c| c == "IFacetSerializable"),
            "{conformances:?}"
        );
        assert!(
            conformances
                .iter()
                .any(|c| c.contains("IFacetDeserializable")),
            "{conformances:?}"
        );
    }

    #[test]
    fn type_conformances_unit_enum_returns_empty() {
        let plugin = &BincodePlugin as &dyn EmitterPlugin<CSharp>;
        let config = CodeGeneratorConfig::new("test".to_string());
        let mut variants = std::collections::BTreeMap::new();
        variants.insert(0u32, Named::new(&VariantFormat::Unit, "A".to_string()));

        let name = QualifiedTypeName::root("MyEnum".to_string());
        let format = ContainerFormat::Enum(variants, EnumTagging::External, Doc::default());
        let container = Container {
            name: &name,
            format: &format,
        };
        let ctx = EmitContext::top_level(&container, &config);

        assert_eq!(plugin.type_conformances(&ctx), Vec::<String>::new());
    }

    // -------------------------------------------------------------------------
    // has_type_body
    // -------------------------------------------------------------------------

    #[test]
    fn has_type_body_true_for_struct() {
        let plugin = &BincodePlugin as &dyn EmitterPlugin<CSharp>;
        let config = CodeGeneratorConfig::new("test".to_string());
        let name = QualifiedTypeName::root("Foo".to_string());
        let format = ContainerFormat::UnitStruct(Doc::default());
        let container = Container {
            name: &name,
            format: &format,
        };
        let ctx = EmitContext::top_level(&container, &config);

        assert!(plugin.has_type_body(&ctx));
    }

    #[test]
    fn has_type_body_false_for_unit_enum() {
        let plugin = &BincodePlugin as &dyn EmitterPlugin<CSharp>;
        let config = CodeGeneratorConfig::new("test".to_string());
        let mut variants = std::collections::BTreeMap::new();
        variants.insert(0u32, Named::new(&VariantFormat::Unit, "A".to_string()));

        let name = QualifiedTypeName::root("MyEnum".to_string());
        let format = ContainerFormat::Enum(variants, EnumTagging::External, Doc::default());
        let container = Container {
            name: &name,
            format: &format,
        };
        let ctx = EmitContext::top_level(&container, &config);

        assert!(!plugin.has_type_body(&ctx));
    }

    // -------------------------------------------------------------------------
    // type_body — struct
    // -------------------------------------------------------------------------

    #[test]
    fn type_body_unit_struct_emits_serialize_deserialize() {
        let plugin = &BincodePlugin as &dyn EmitterPlugin<CSharp>;
        let config = CodeGeneratorConfig::new("test".to_string());
        let name = QualifiedTypeName::root("UnitStruct".to_string());
        let format = ContainerFormat::UnitStruct(Doc::default());
        let container = Container {
            name: &name,
            format: &format,
        };
        let ctx = EmitContext::top_level(&container, &config);

        let out = render(|w| plugin.type_body(w, &ctx));
        assert!(
            out.contains("public void Serialize(ISerializer serializer)"),
            "{out}"
        );
        assert!(
            out.contains("public static UnitStruct Deserialize(IDeserializer deserializer)"),
            "{out}"
        );
        assert!(out.contains("return new UnitStruct();"), "{out}");
        assert!(out.contains("public byte[] BincodeSerialize()"), "{out}");
        assert!(
            out.contains("public static UnitStruct BincodeDeserialize(byte[] input)"),
            "{out}"
        );
    }

    // -------------------------------------------------------------------------
    // after_type — unit enum
    // -------------------------------------------------------------------------

    #[test]
    fn after_type_unit_enum_emits_static_helper() {
        let plugin = &BincodePlugin as &dyn EmitterPlugin<CSharp>;
        let config = CodeGeneratorConfig::new("test".to_string());
        let mut variants = std::collections::BTreeMap::new();
        variants.insert(0u32, Named::new(&VariantFormat::Unit, "Alpha".to_string()));
        variants.insert(1u32, Named::new(&VariantFormat::Unit, "Beta".to_string()));

        let name = QualifiedTypeName::root("MyEnum".to_string());
        let format = ContainerFormat::Enum(variants, EnumTagging::External, Doc::default());
        let container = Container {
            name: &name,
            format: &format,
        };
        let ctx = EmitContext::top_level(&container, &config);

        let out = render(|w| plugin.after_type(w, &ctx));
        assert!(out.contains("public static class MyEnumBincode"), "{out}");
        assert!(
            out.contains("public static void Serialize(MyEnum value, ISerializer serializer)"),
            "{out}"
        );
        assert!(
            out.contains("public static MyEnum Deserialize(IDeserializer deserializer)"),
            "{out}"
        );
    }

    #[test]
    fn after_type_struct_emits_nothing() {
        let plugin = &BincodePlugin as &dyn EmitterPlugin<CSharp>;
        let config = CodeGeneratorConfig::new("test".to_string());
        let name = QualifiedTypeName::root("Foo".to_string());
        let format = ContainerFormat::Struct(vec![], Doc::default());
        let container = Container {
            name: &name,
            format: &format,
        };
        let ctx = EmitContext::top_level(&container, &config);

        let out = render(|w| plugin.after_type(w, &ctx));
        assert!(out.is_empty(), "expected empty output, got:\n{out}");
    }

    // -------------------------------------------------------------------------
    // write_serialize_value — public helper for plugin authors
    // -------------------------------------------------------------------------

    #[test]
    fn write_serialize_value_emits_a_primitive_call() {
        let cfg = CodeGeneratorConfig::new("test".to_string());
        let out = render(|w| write_serialize_value(w, "output", &Format::Str, &cfg));
        insta::assert_snapshot!(out, @"serializer.SerializeStr(output);");
    }

    #[test]
    fn write_serialize_value_emits_a_method_call_for_a_named_type() {
        let cfg = CodeGeneratorConfig::new("test".to_string());
        let format = Format::TypeName(QualifiedTypeName::root("HttpResult".to_string()));
        let out = render(|w| write_serialize_value(w, "output", &format, &cfg));
        insta::assert_snapshot!(out, @"output.Serialize(serializer);");
    }

    #[test]
    fn write_serialize_value_routes_c_style_enums_through_their_helper() {
        let mut cfg = CodeGeneratorConfig::new("test".to_string());
        cfg.unit_variant_enums
            .insert(QualifiedTypeName::root("Flag".to_string()));
        let format = Format::TypeName(QualifiedTypeName::root("Flag".to_string()));
        let out = render(|w| write_serialize_value(w, "output", &format, &cfg));
        insta::assert_snapshot!(out, @"FlagBincode.Serialize(output, serializer);");
    }

    #[test]
    fn write_serialize_value_qualifies_the_helper_of_an_enum_in_another_namespace() {
        let mut cfg = CodeGeneratorConfig::new("test".to_string());
        let name = QualifiedTypeName::namespaced("Example.kit".to_string(), "Flag".to_string());
        cfg.unit_variant_enums.insert(name.clone());
        let format = Format::TypeName(name);
        let out = render(|w| write_serialize_value(w, "output", &format, &cfg));
        insta::assert_snapshot!(out, @"Example.Kit.FlagBincode.Serialize(output, serializer);");
    }

    // -------------------------------------------------------------------------
    // Scope — a member named like a type (#159)
    // -------------------------------------------------------------------------

    #[test]
    fn a_property_named_like_a_root_type_qualifies_it_with_the_module() {
        let cfg = CodeGeneratorConfig::new("Example.Shared".to_string());
        let scope = Scope::new(&cfg).with_members([("Presence".to_string(), Some(&Format::U32))]);
        let format = Format::TypeName(QualifiedTypeName::root("Presence".to_string()));
        let out = render(|w| write_deserialize_expr(w, "d", &format, &scope));
        insta::assert_snapshot!(out, @"global::Example.Shared.Presence.Deserialize(d)");
    }

    #[test]
    fn a_property_named_like_a_namespace_qualifies_the_type_from_global() {
        let cfg = CodeGeneratorConfig::new("Example".to_string());
        let scope = Scope::new(&cfg).with_members([("Example".to_string(), Some(&Format::U32))]);
        let format = Format::TypeName(QualifiedTypeName::namespaced(
            "Example.kit".to_string(),
            "Presence".to_string(),
        ));
        let out = render(|w| write_deserialize_expr(w, "d", &format, &scope));
        insta::assert_snapshot!(out, @"global::Example.Kit.Presence.Deserialize(d)");
    }

    #[test]
    fn a_property_of_the_type_it_is_named_after_leaves_the_type_bare() {
        let cfg = CodeGeneratorConfig::new("Example".to_string());
        let format = Format::TypeName(QualifiedTypeName::root("Presence".to_string()));
        let scope = Scope::new(&cfg).with_members([("Presence".to_string(), Some(&format))]);
        let out = render(|w| write_deserialize_expr(w, "d", &format, &scope));
        insta::assert_snapshot!(out, @"Presence.Deserialize(d)");
    }

    #[test]
    fn a_nested_type_named_like_a_type_qualifies_it() {
        let cfg = CodeGeneratorConfig::new("Example".to_string());
        let format = Format::TypeName(QualifiedTypeName::root("Presence".to_string()));
        let scope = Scope::new(&cfg).with_members([("Presence".to_string(), None)]);
        let out = render(|w| write_deserialize_expr(w, "d", &format, &scope));
        insta::assert_snapshot!(out, @"global::Example.Presence.Deserialize(d)");
    }
}
