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
//! | `type_conformances` | `IBincodeSerializable`, `IBincodeDeserializable<T>` (non-unit enums/structs) |
//! | `has_type_body` | `false` for all-unit enums, `true` for everything else |
//! | `type_body` | `Serialize`/`Deserialize`/`BincodeSerialize`/`BincodeDeserialize` methods |
//! | `after_type` | `{EnumName}Bincode` static helper class for all-unit enums |

use std::collections::BTreeMap;
use std::io;

use super::{BincodePlugin, Leaf, leaf, wire_indexes};

use heck::{ToLowerCamelCase, ToUpperCamelCase};

use crate::generation::{
    CodeGeneratorConfig, Feature,
    code::{Code, code},
    csharp::{
        CSharp, code, escape_identifier, naming, needs_deep_equality, render_comparer,
        serde_runtime_files, unwrap_single,
    },
    indent::IndentWrite,
    naming::qualify_helper,
    plugin::{EmitContext, EmitterPlugin, RuntimeFile},
    shape::Shape,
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
                "Facet.Runtime.Bincode.BincodeHelpers",
                "Facet.Runtime.Bincode.IBincodeDeserializable`1",
                "Facet.Runtime.Bincode.IBincodeSerializable",
            ])
            .map(str::to_string)
            .collect()
    }

    /// Returns the core, serde, and bincode C# runtime sources to be written
    /// into the output directory alongside the generated code.
    fn runtime_files(&self) -> Vec<RuntimeFile> {
        let mut files = serde_runtime_files();
        files.extend([
            RuntimeFile {
                relative_path: "Facet/Runtime/Bincode/BincodeSerializer.cs".to_string(),
                contents: include_bytes!("../../../runtime/csharp/bincode/BincodeSerializer.cs")
                    .to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Bincode/BincodeDeserializer.cs".to_string(),
                contents: include_bytes!("../../../runtime/csharp/bincode/BincodeDeserializer.cs")
                    .to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Bincode/IBincodeSerializable.cs".to_string(),
                contents: include_bytes!("../../../runtime/csharp/bincode/IBincodeSerializable.cs")
                    .to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Bincode/IBincodeDeserializable.cs".to_string(),
                contents: include_bytes!(
                    "../../../runtime/csharp/bincode/IBincodeDeserializable.cs"
                )
                .to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Bincode/BincodeHelpers.cs".to_string(),
                contents: include_bytes!("../../../runtime/csharp/bincode/BincodeHelpers.cs")
                    .to_vec(),
            },
        ]);
        files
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
    /// C# puts collection-type helpers (`BincodeHelpers`) into a shared runtime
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
            .map(|name| {
                format!(
                    "{}{}",
                    name.name.to_upper_camel_case(),
                    naming::BINCODE_SUFFIX
                )
            })
            .collect();
        for (feature, name) in [(Feature::Uuid, "UuidSerde"), (Feature::Char, "CharSerde")] {
            if config.has_feature(feature) {
                names.push(name.to_string());
            }
        }
        names
    }

    /// Injects `IBincodeSerializable` and `IBincodeDeserializable<T>` conformances.
    ///
    /// All-unit enums are plain C# `enum` types that cannot implement interfaces, so
    /// they return an empty list here; their bincode helpers are emitted in
    /// [`after_type`](Self::after_type) instead.
    fn type_conformances(&self, ctx: &EmitContext) -> Vec<String> {
        if Shape::of_container(ctx.container.format).all_unit() {
            vec![]
        } else {
            let name = ctx.name().to_upper_camel_case();
            vec![
                "IBincodeSerializable".to_string(),
                format!("IBincodeDeserializable<{name}>"),
            ]
        }
    }

    /// Returns `false` for all-unit enums (their helpers live outside the type in
    /// [`after_type`](Self::after_type)); `true` for everything else.
    fn has_type_body(&self, ctx: &EmitContext) -> bool {
        !Shape::of_container(ctx.container.format).all_unit()
    }

    /// Emits bincode methods inside the type body.
    ///
    /// - All-unit enum → nothing (helpers go in `after_type`)
    /// - Non-unit enum → abstract `Serialize`, per-variant helpers, static `Deserialize`
    /// - Everything else → `Serialize`, `Deserialize`, `BincodeSerialize`, `BincodeDeserialize`
    fn type_body(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        if let ContainerFormat::Enum(variants_map, _, _) = ctx.container.format {
            if Shape::of_container(ctx.container.format).all_unit() {
                return Ok(());
            }
            let scope = Scope::new(ctx.config).with_members(
                variants_map
                    .values()
                    .map(|v| (naming::variant_record_name(ctx.name(), &v.name), None)),
            );
            record_bincode_helpers(ctx.name(), variants_map, &scope)?.write(w)
        } else {
            let fields = ctx.fields();
            let properties = naming::struct_properties(ctx.name(), &fields);
            let scope = Scope::new(ctx.config).with_members(
                properties
                    .iter()
                    .zip(&fields)
                    .map(|(property, f)| (property.clone(), Some(&f.value))),
            );
            class_bincode_methods(&code::type_name(ctx.name()), &fields, &properties, &scope)?
                .write(w)
        }
    }

    /// Emits the `{EnumName}Bincode` static helper class after all-unit enum declarations.
    fn after_type(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        if let ContainerFormat::Enum(variants_map, _, _) = ctx.container.format
            && Shape::of_container(ctx.container.format).all_unit()
        {
            writeln!(w)?;
            return enum_bincode_helpers(&code::type_name(ctx.name()), variants_map).write(w);
        }
        Ok(())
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
/// the instance property (CS0120), and a property `BincodeHelpers` does the same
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

    fn bincode_helpers(&self) -> String {
        self.helper_target("BincodeHelpers", "Facet.Runtime.Bincode")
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

/// The `Serialize`, `Deserialize`, `BincodeSerialize`, and `BincodeDeserialize`
/// methods for the body of a `class` or `sealed record` type, whose
/// `properties` are the C# names of `fields`.
fn class_bincode_methods(
    class_name: &Code,
    fields: &[Named<Format>],
    properties: &[String],
    scope: &Scope<'_>,
) -> io::Result<Code> {
    let write_fields = Code::from_writer(|w| {
        fields
            .iter()
            .zip(properties)
            .try_for_each(|(field, property)| {
                write_serialize_statement(w, property, &field.value, scope)
            })
    })?;
    let locals: Vec<Code> = fields.iter().map(|f| local_name(&f.name)).collect();
    let read_fields = Code::from_writer(|w| {
        fields.iter().zip(&locals).try_for_each(|(field, local)| {
            write_deserialize_binding(w, local.as_str(), &field.value, scope)
        })
    })?;
    let return_value = if fields.is_empty() {
        code! { return new $class_name(); }
    } else {
        let assignments: Vec<Code> = properties
            .iter()
            .zip(&locals)
            .map(|(property, local)| {
                let property = Code::raw(property);
                code! { $property = $local, }
            })
            .collect();
        code! {
            return new $class_name {
                $assignments
            };
        }
    };
    let bincode_serialize = bincode_serialize();
    let bincode_deserialize = bincode_deserialize(class_name);

    Ok(code! {
        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            $write_fields
            serializer.DecreaseContainerDepth();
        }

        public static $class_name Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            $read_fields
            deserializer.DecreaseContainerDepth();
            $return_value
        }

        $bincode_serialize

        $bincode_deserialize
    })
}

/// The bincode helpers for an `abstract record` type hierarchy:
///
/// - `public abstract void Serialize(ISerializer serializer);`
/// - The [`variant_bincode_helpers`] of each variant
/// - `public static {Base} Deserialize(IDeserializer deserializer)` dispatch
/// - `BincodeSerialize` / `BincodeDeserialize` wrappers
fn record_bincode_helpers(
    enum_name: &str,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    scope: &Scope<'_>,
) -> io::Result<Code> {
    // The record is declared with this name. `enum_name` stays the Rust name,
    // because the `naming` functions take Rust names.
    let base = code::type_name(enum_name);
    let variant_helpers = wire_indexes(variants)
        .map(|(write, _, variant)| variant_bincode_helpers(&base, enum_name, variant, write, scope))
        .collect::<io::Result<Vec<_>>>()?;
    let arms: Vec<Code> = wire_indexes(variants)
        .map(|(_, read, variant)| {
            let read = Code::raw(read.to_string());
            let record = Code::raw(naming::variant_record_name(enum_name, &variant.name));
            code! { $read => Deserialize$record(deserializer), }
        })
        .collect();
    let unknown_index = unknown_index(&base);
    let bincode_serialize = bincode_serialize();
    let bincode_deserialize = bincode_deserialize(&base);

    Ok(code! {
        public abstract void Serialize(ISerializer serializer);

        $(variant_helpers "\n\n")

        public static $base Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            $base value = index switch
            {
                $arms
                $unknown_index
            };
            deserializer.DecreaseContainerDepth();
            return value;
        }

        $bincode_serialize

        $bincode_deserialize
    })
}

/// The bincode helpers for one variant of the record `base`:
///
/// - The `private static Deserialize{Variant}` method, which `Deserialize` of
///   the base record calls
/// - The `sealed partial record {Variant}` with the `Serialize` override, which
///   writes `index`
fn variant_bincode_helpers(
    base: &Code,
    enum_name: &str,
    variant: &Named<VariantFormat>,
    index: usize,
    scope: &Scope<'_>,
) -> io::Result<Code> {
    let record = Code::raw(naming::variant_record_name(enum_name, &variant.name));
    let index = Code::raw(index.to_string());

    // Each member is read into a local with the lower camel case name of the
    // member, and the locals are passed to the record in order.
    let shape = Shape::of_variant(&variant.value);
    let members = shape.member_refs();
    let locals: Vec<Code> = members.iter().map(|(name, _)| local_name(name)).collect();
    let read_members = Code::from_writer(|w| {
        members
            .iter()
            .zip(&locals)
            .try_for_each(|((_, format), local)| {
                write_deserialize_binding(w, local.as_str(), format, scope)
            })
    })?;

    let properties = naming::variant_properties(enum_name, variant);
    // Inside the record, its own properties are in scope too, on top of the
    // members of the base record (the record of each variant).
    let record_scope = scope.with_members(
        properties
            .iter()
            .map(|(name, format)| (name.clone(), Some(*format))),
    );
    let write_properties = Code::from_writer(|w| {
        properties.iter().try_for_each(|(name, format)| {
            write_serialize_statement(w, name, format, &record_scope)
        })
    })?;

    Ok(code! {
        private static $base Deserialize$record(IDeserializer deserializer)
        {
            $read_members
            return new $record($(locals ", "));
        }

        public sealed partial record $record
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex($index);
                $write_properties
                serializer.DecreaseContainerDepth();
            }
        }
    })
}

/// The static `{EnumName}Bincode` helper class for a C-style (all-unit-variant) enum.
///
/// Because plain C# `enum` types cannot implement interfaces, all bincode serialization
/// logic is placed in a separate static class with `Serialize`, `Deserialize`,
/// `BincodeSerialize`, and `BincodeDeserialize` static methods.
fn enum_bincode_helpers(enum_name: &Code, variants: &BTreeMap<u32, Named<VariantFormat>>) -> Code {
    let arms: Vec<Code> = wire_indexes(variants)
        .map(|(_, read, variant)| {
            let read = Code::raw(read.to_string());
            let member = Code::raw(variant.name.to_upper_camel_case());
            code! { $read => $enum_name.$member, }
        })
        .collect();
    let unknown_index = unknown_index(enum_name);
    let bincode_deserialize = bincode_deserialize(enum_name);

    code! {
        /// <summary>
        /// Bincode serialization helpers for <see cref="«enum_name»"/>.
        /// </summary>
        public static class $(enum_name)Bincode {
            public static void Serialize($enum_name value, ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex((uint)value);
                serializer.DecreaseContainerDepth();
            }

            public static $enum_name Deserialize(IDeserializer deserializer)
            {
                deserializer.IncreaseContainerDepth();
                var index = deserializer.DeserializeVariantIndex();
                deserializer.DecreaseContainerDepth();
                return index switch
                {
                    $arms
                    $unknown_index
                };
            }

            public static byte[] BincodeSerialize($enum_name value)
            {
                var serializer = new BincodeSerializer();
                Serialize(value, serializer);
                return serializer.GetBytes();
            }

            $bincode_deserialize
        }
    }
}

/// The last arm of the `switch` that reads a variant index of the enum `name`.
fn unknown_index(name: &Code) -> Code {
    code!(r#"_ => throw new DeserializationError("Unknown variant index for «name»: " + index),"#)
}

/// The `BincodeSerialize` instance method, which wraps `Serialize`.
fn bincode_serialize() -> Code {
    code! {
        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }
    }
}

/// The static `BincodeDeserialize` method, which wraps the `Deserialize` that
/// returns a `type_name`.
fn bincode_deserialize(type_name: &Code) -> Code {
    code! {
        public static $type_name BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }
}

/// The name of the local that a `Deserialize` method reads the member `name`
/// into.
fn local_name(name: &str) -> Code {
    Code::raw(escape_identifier(&name.to_lower_camel_case()))
}

// ---------------------------------------------------------------------------
// Serialize / deserialize expression writers
// ---------------------------------------------------------------------------

/// Writes a bare serialize expression (no semicolons, no trailing newline).
///
/// # Examples
///
/// - `I32` with val=`"x"`, ser=`"serializer"` → `serializer.SerializeI32(x)`
/// - `Seq(I32)` with val=`"items"` → `BincodeHelpers.SerializeCollection(items, serializer, (item, s) => s.SerializeI32(item))`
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
    if let Some(leaf) = leaf(format) {
        return match leaf {
            Leaf::Plain(name) => write!(w, "{ser}.Serialize{name}({val})"),
            Leaf::Char => write!(w, "{}.Serialize({val}, {ser})", scope.char_serde()),
            Leaf::Uuid => write!(w, "{}.Serialize({val}, {ser})", scope.uuid_serde()),
        };
    }
    let helpers = scope.bincode_helpers();
    match format {
        Format::TypeName(qtn) if scope.cfg.is_unit_enum(qtn) => {
            let helper = scope.type_target(qtn, "Bincode");
            write!(w, "{helper}.Serialize({val}, {ser})")
        }
        Format::TypeName(_) => write!(w, "{val}.Serialize({ser})"),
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
        _ => unreachable!("leaf formats are handled above"),
    }
}

/// Writes a bare deserialize expression (no semicolons, no trailing newline).
///
/// # Examples
///
/// - `I32` with de=`"deserializer"` → `deserializer.DeserializeI32()`
/// - `Seq(I32)` → `BincodeHelpers.DeserializeList(deserializer, d => d.DeserializeI32())`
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
    if let Some(leaf) = leaf(format) {
        return match leaf {
            Leaf::Plain(name) => write!(w, "{de}.Deserialize{name}()"),
            Leaf::Char => write!(w, "{}.Deserialize({de})", scope.char_serde()),
            Leaf::Uuid => write!(w, "{}.Deserialize({de})", scope.uuid_serde()),
        };
    }
    let helpers = scope.bincode_helpers();
    match format {
        Format::TypeName(qtn) if scope.cfg.is_unit_enum(qtn) => {
            let helper = scope.type_target(qtn, "Bincode");
            write!(w, "{helper}.Deserialize({de})")
        }
        Format::TypeName(qtn) => {
            let type_name = scope.type_target(qtn, "");
            write!(w, "{type_name}.Deserialize({de})")
        }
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
        _ => unreachable!("leaf formats are handled above"),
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

/// Returns the `BincodeHelpers` method name for serializing an `Option<T>`.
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

/// Returns the `BincodeHelpers` method name for deserializing an `Option<T>`.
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

#[cfg(test)]
#[path = "csharp_tests.rs"]
mod tests;
