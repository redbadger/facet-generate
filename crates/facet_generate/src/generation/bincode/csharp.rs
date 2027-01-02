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
//! | `type_body` | `Serialize`/`Deserialize`/`BincodeSerialize`/`BincodeDeserialize` methods (non-unit enums/structs) |
//! | `type_items` | `{EnumName}Bincode` static helper class for all-unit enums |
//! | `module_items` | the static classes `UuidSerde` and `CharSerde` |

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io;

use super::{BincodePlugin, Leaf, leaf, wire_indexes};

use heck::ToLowerCamelCase;

use crate::generation::{
    CodeGeneratorConfig, Feature,
    code::{Code, code},
    csharp::{
        CSharp, code, naming, needs_deep_equality, render_comparer, serde_runtime_files,
        unwrap_single,
    },
    item::FixedItem,
    naming::qualify_helper,
    plugin::{EmitContext, EmitterPlugin, Item, ModuleView, RuntimeFile},
    shape::Shape,
};
use crate::reflection::format::{
    ContainerFormat, EnumFormat, Format, Named, QualifiedTypeName, VariantFormat,
};

/// The parameter of the generated methods that write a value.
const SERIALIZER: Code = code! { serializer };

/// The parameter of the generated methods that read a value.
const DESERIALIZER: Code = code! { deserializer };

/// Rewrite the builtin type names in the code of a [`FixedItem`] to their
/// fully qualified form where the generated module shadows them.
fn qualified<'a>(src: &'a str, config: &CodeGeneratorConfig) -> Cow<'a, str> {
    qualify_helper(src, naming::QUALIFIED, |name| naming::shadows(name, config))
}

// ---------------------------------------------------------------------------
// The fixed items of each feature
// ---------------------------------------------------------------------------

/// The C# class that writes and reads a UUID.
///
/// It uses the .NET 5+ `bigEndian: true` overloads of
/// `Guid.TryWriteBytes` / `new Guid(bytes, bigEndian: true)` to produce
/// RFC 4122 byte order, matching Rust's `uuid::Uuid::as_bytes()` wire
/// format.
const UUID: &[FixedItem] = &[FixedItem::class(
    "UuidSerde",
    code! {
        internal static class UuidSerde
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
    },
)];

/// The C# class that writes and reads a `char`.
///
/// A Rust `char` is one Unicode scalar value, which a C# `char` (one
/// UTF-16 code unit) cannot hold outside the BMP, so the generated types
/// declare it as a `string`. Rust's `bincode` writes it as its UTF-8 bytes
/// with no length prefix, the first byte giving the length, which these write
/// and read a byte at a time through the runtime's `u8` methods.
const CHAR: &[FixedItem] = &[FixedItem::class(
    "CharSerde",
    code! {
        internal static class CharSerde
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
    },
)];

/// The items that the code for `feature` needs.
const fn items_for(feature: Feature) -> &'static [FixedItem] {
    match feature {
        Feature::Char => CHAR,
        Feature::Uuid => UUID,
        _ => &[],
    }
}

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

    /// The class `UuidSerde` if the module has a UUID, and the class `CharSerde`
    /// if it has a `char`.
    ///
    /// The helpers for collections (`BincodeHelpers`) are in a shared runtime
    /// file, so only these two are in the module. `CharSerde` is generated, and
    /// not in the runtime, so that an external serde package needs nothing new.
    fn module_items(&self, module: &ModuleView) -> io::Result<Vec<Item>> {
        let config = module.config();
        Ok(config
            .features()
            .iter()
            .flat_map(|feature| items_for(*feature))
            .map(|fixed| fixed.item(|source| qualified(source, config)))
            .collect())
    }

    /// Injects `IBincodeSerializable` and `IBincodeDeserializable<T>` conformances.
    ///
    /// All-unit enums are plain C# `enum` types that cannot implement interfaces, so
    /// they return an empty list here. Their bincode helpers come from
    /// [`type_items`](Self::type_items).
    fn type_conformances(&self, ctx: &EmitContext) -> Vec<Code> {
        if Shape::of_container(ctx.container.format).all_unit() {
            vec![]
        } else {
            let name = code::type_name(ctx.name());
            vec![
                code! { IBincodeSerializable },
                code! { IBincodeDeserializable<$name> },
            ]
        }
    }

    /// Returns the bincode methods for the type body.
    ///
    /// - All-unit enum → nothing (the helpers are an item, from `type_items`)
    /// - Non-unit enum → abstract `Serialize`, per-variant helpers, static `Deserialize`
    /// - Everything else → `Serialize`, `Deserialize`, `BincodeSerialize`, `BincodeDeserialize`
    fn type_body(&self, ctx: &EmitContext) -> io::Result<Code> {
        let body = if let ContainerFormat::Enum(EnumFormat {
            variants: variants_map,
            ..
        }) = ctx.container.format
        {
            if Shape::of_container(ctx.container.format).all_unit() {
                return Ok(Code::default());
            }
            let scope = Scope::new(ctx.config).with_members(
                variants_map
                    .values()
                    .map(|v| (naming::variant_record_name(ctx.name(), &v.name), None)),
            );
            record_bincode_helpers(ctx.name(), variants_map, &scope)
        } else {
            let fields = ctx.fields();
            let properties = naming::struct_properties(ctx.name(), &fields);
            let scope = Scope::new(ctx.config).with_members(
                properties
                    .iter()
                    .zip(&fields)
                    .map(|(property, f)| (property.clone(), Some(&f.value))),
            );
            class_bincode_methods(&code::type_name(ctx.name()), &fields, &properties, &scope)
        };
        Ok(body)
    }

    /// Returns the `{EnumName}Bincode` static helper class of an all-unit enum.
    fn type_items(&self, ctx: &EmitContext) -> io::Result<Vec<Item>> {
        let (ContainerFormat::Enum(EnumFormat { variants, .. }), true) = (
            ctx.container.format,
            Shape::of_container(ctx.container.format).all_unit(),
        ) else {
            return Ok(vec![]);
        };
        let enum_name = naming::type_case(ctx.name());
        Ok(vec![Item::class(
            format!("{enum_name}{}", naming::BINCODE_SUFFIX),
            enum_bincode_helpers(&Code::raw(enum_name), variants),
        )])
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
    /// A scope with no members that could hide a type. [`serialize_value`] uses
    /// it, because the members of a plugin's own code are not known here.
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
) -> Code {
    let write_fields: Vec<Code> = fields
        .iter()
        .zip(properties)
        .flat_map(|(field, property)| {
            let property = Code::raw(property);
            serialize_statements(&property, &SERIALIZER, &field.value, scope)
        })
        .collect();
    let locals: Vec<Code> = fields.iter().map(|f| local_name(&f.name)).collect();
    let read_fields: Vec<Code> = fields
        .iter()
        .zip(&locals)
        .flat_map(|(field, local)| {
            deserialize_statements(local, &DESERIALIZER, &field.value, scope)
        })
        .collect();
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

    code! {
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
    }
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
) -> Code {
    // The record is declared with this name. `enum_name` stays the Rust name,
    // because the `naming` functions take Rust names.
    let base = code::type_name(enum_name);
    let variant_helpers: Vec<Code> = wire_indexes(variants)
        .map(|(write, _, variant)| variant_bincode_helpers(&base, enum_name, variant, write, scope))
        .collect();
    let arms: Vec<Code> = wire_indexes(variants)
        .map(|(_, read, variant)| {
            let record = code::variant_record_name(enum_name, &variant.name);
            code! { $read => Deserialize$record(deserializer), }
        })
        .collect();
    let unknown_index = unknown_index(&base);
    let bincode_serialize = bincode_serialize();
    let bincode_deserialize = bincode_deserialize(&base);

    code! {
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
    }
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
) -> Code {
    let record = code::variant_record_name(enum_name, &variant.name);

    // Each member is read into a local with the lower camel case name of the
    // member, and the locals are passed to the record in order.
    let shape = Shape::of_variant(&variant.value);
    let members = shape.member_refs();
    let locals: Vec<Code> = members.iter().map(|(name, _)| local_name(name)).collect();
    let read_members: Vec<Code> = members
        .iter()
        .zip(&locals)
        .flat_map(|((_, format), local)| {
            deserialize_statements(local, &DESERIALIZER, format, scope)
        })
        .collect();

    let properties = naming::variant_properties(enum_name, variant);
    // Inside the record, its own properties are in scope too, on top of the
    // members of the base record (the record of each variant).
    let record_scope = scope.with_members(
        properties
            .iter()
            .map(|(name, format)| (name.clone(), Some(*format))),
    );
    let write_properties: Vec<Code> = properties
        .iter()
        .flat_map(|(name, format)| {
            let property = Code::raw(name);
            serialize_statements(&property, &SERIALIZER, format, &record_scope)
        })
        .collect();

    code! {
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
    }
}

/// The static `{EnumName}Bincode` helper class for a C-style (all-unit-variant) enum.
///
/// Because plain C# `enum` types cannot implement interfaces, all bincode serialization
/// logic is placed in a separate static class with `Serialize`, `Deserialize`,
/// `BincodeSerialize`, and `BincodeDeserialize` static methods.
fn enum_bincode_helpers(enum_name: &Code, variants: &BTreeMap<u32, Named<VariantFormat>>) -> Code {
    let arms: Vec<Code> = wire_indexes(variants)
        .map(|(_, read, variant)| {
            let member = code::enum_member_name(&variant.name);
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
const fn bincode_serialize() -> Code {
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
    code::escape_identifier(&name.to_lower_camel_case())
}

// ---------------------------------------------------------------------------
// Serialize / deserialize expressions
// ---------------------------------------------------------------------------

/// The expression that writes `value`, a value of `format`, to `serializer`. It
/// doesn't have a semicolon.
///
/// # Examples
///
/// - `I32` with value `x` and serializer `s` → `s.SerializeI32(x)`
/// - `Seq(I32)` with value `items` → `BincodeHelpers.SerializeCollection(items, serializer, (item, s) => s.SerializeI32(item))`
/// - C-style enum with value `color` → `ColorBincode.Serialize(color, serializer)`
///
/// A `Tuple` has one statement for each element, so it is not handled here. Use
/// [`serialize_statements`] for it.
fn serialize_expr(value: &Code, serializer: &Code, format: &Format, scope: &Scope<'_>) -> Code {
    let format = unwrap_single(format);
    if let Some(leaf) = leaf(format) {
        let serde = match leaf {
            Leaf::Plain(name) => {
                let name = Code::raw(name);
                return code! { $serializer.Serialize$name($value) };
            }
            Leaf::Char => scope.char_serde(),
            Leaf::Uuid => scope.uuid_serde(),
        };
        let serde = Code::raw(serde);
        return code! { $serde.Serialize($value, $serializer) };
    }
    let helpers = Code::raw(scope.bincode_helpers());
    match format {
        Format::TypeName(qtn) if scope.cfg.is_unit_enum(qtn) => {
            let helper = Code::raw(scope.type_target(qtn, "Bincode"));
            code! { $helper.Serialize($value, $serializer) }
        }
        Format::TypeName(_) => code! { $value.Serialize($serializer) },
        Format::Option(inner)
        | Format::Seq(inner)
        | Format::Set(inner)
        | Format::TupleArray { content: inner, .. } => {
            let method = Code::raw(match format {
                Format::Option(_) => option_serialize_helper(inner, scope.cfg),
                Format::TupleArray { .. } => "SerializeArray",
                _ => "SerializeCollection",
            });
            let write_item = serialize_lambda(inner, scope);
            code! { $helpers.$method($value, $serializer, $write_item) }
        }
        Format::Map { key, value: item } => {
            let write_key = serialize_lambda(key, scope);
            let write_value = serialize_lambda(item, scope);
            code! { $helpers.SerializeMap($value, $serializer, $write_key, $write_value) }
        }
        Format::Tuple(_) => unreachable!("tuples are handled by callers"),
        _ => unreachable!("leaf formats are handled above"),
    }
}

/// The expression that reads a value of `format` from `deserializer`. It
/// doesn't have a semicolon.
///
/// # Examples
///
/// - `I32` with deserializer `deserializer` → `deserializer.DeserializeI32()`
/// - `Seq(I32)` → `BincodeHelpers.DeserializeList(deserializer, d => d.DeserializeI32())`
/// - C-style enum → `ColorBincode.Deserialize(deserializer)`
///
/// A `Tuple` has one statement for each element, so it is not handled here. Use
/// [`deserialize_statements`] for it.
fn deserialize_expr(deserializer: &Code, format: &Format, scope: &Scope<'_>) -> Code {
    let format = unwrap_single(format);
    if let Some(leaf) = leaf(format) {
        let serde = match leaf {
            Leaf::Plain(name) => {
                let name = Code::raw(name);
                return code! { $deserializer.Deserialize$name() };
            }
            Leaf::Char => scope.char_serde(),
            Leaf::Uuid => scope.uuid_serde(),
        };
        let serde = Code::raw(serde);
        return code! { $serde.Deserialize($deserializer) };
    }
    let helpers = Code::raw(scope.bincode_helpers());
    match format {
        Format::TypeName(qtn) => {
            let suffix = if scope.cfg.is_unit_enum(qtn) {
                "Bincode"
            } else {
                ""
            };
            let target = Code::raw(scope.type_target(qtn, suffix));
            code! { $target.Deserialize($deserializer) }
        }
        Format::Option(inner) => {
            let method = Code::raw(option_deserialize_helper(inner, scope.cfg));
            let read_item = deserialize_lambda(inner, scope);
            code! { $helpers.$method($deserializer, $read_item) }
        }
        Format::Seq(inner) => {
            let read_item = deserialize_lambda(inner, scope);
            code! { $helpers.DeserializeList($deserializer, $read_item) }
        }
        Format::Set(inner) => {
            let read_item = deserialize_lambda(inner, scope);
            let comparer = key_comparer(inner, scope).with_prefix(", ");
            code! { $helpers.DeserializeSet($deserializer, $read_item$comparer) }
        }
        Format::Map { key, value } => {
            let read_key = deserialize_lambda(key, scope);
            let read_value = deserialize_lambda(value, scope);
            let comparer = key_comparer(key, scope).with_prefix(", ");
            code! { $helpers.DeserializeMap($deserializer, $read_key, $read_value$comparer) }
        }
        Format::TupleArray { content, size } => {
            let read_item = deserialize_lambda(content, scope);
            code! { $helpers.DeserializeArray($deserializer, $size, $read_item) }
        }
        Format::Tuple(_) => unreachable!("tuples are handled by callers"),
        _ => unreachable!("leaf formats are handled above"),
    }
}

/// Returns the bincode serialization statements for `value`, a C#
/// expression of the type that `format` describes.
///
/// This is the same code that the plugin emits for a property. Use it in
/// a plugin that serializes a value of a type from
/// [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of).
/// Insert the result in a block with [`code!`](crate::generation::code::code).
///
/// The type names in `format` must be in the emitter's spelling. A format from
/// [`EmitContext`] already is. A format from `format_of` is in registry
/// spelling, so requalify it first with
/// [`csharp::requalify_format`](crate::generation::csharp::requalify_format).
///
/// # Preconditions
///
/// A variable named `serializer`, of type `ISerializer`, must be in scope at
/// the point of the emitted code.
///
/// The code does not manage the container depth. The caller must do that, as
/// the generated `Serialize` methods do.
///
/// `config` must be the config of the module that is generated, because it
/// decides how a named type is serialized. A C-style enum (an enum with only
/// unit variants) is a plain C# `enum`, and goes through its static
/// `{Enum}Bincode` helper. Every other type has a `Serialize` method.
/// [`CodeGeneratorConfig::is_unit_enum`] tells the two apart.
pub fn serialize_value(value: &Code, format: &Format, config: &CodeGeneratorConfig) -> Code {
    let statements = serialize_statements(value, &SERIALIZER, format, &Scope::new(config));
    code! { $statements }
}

/// The statements that write `value`, a value of `format`, to `serializer`.
///
/// A tuple has one statement for each element, which it reads with `.Item1`,
/// `.Item2` and so on. This applies to a tuple in a tuple too.
fn serialize_statements(
    value: &Code,
    serializer: &Code,
    format: &Format,
    scope: &Scope<'_>,
) -> Vec<Code> {
    let format = unwrap_single(format);
    if let Format::Tuple(formats) = format {
        (1_usize..)
            .zip(formats)
            .flat_map(|(number, inner)| {
                let element = code! { $value.Item$number };
                serialize_statements(&element, serializer, inner, scope)
            })
            .collect()
    } else {
        let write_value = serialize_expr(value, serializer, format, scope);
        vec![code! { $write_value; }]
    }
}

/// The statements that read a value of `format` from `deserializer` into the
/// local `name`: `var {name} = expr;`.
///
/// A tuple has one local for each element, `{name}_item1`, `{name}_item2` and so
/// on, and then `name` holds the tuple of them. This applies to a tuple in a
/// tuple too, so each local has a unique name.
fn deserialize_statements(
    name: &Code,
    deserializer: &Code,
    format: &Format,
    scope: &Scope<'_>,
) -> Vec<Code> {
    let format = unwrap_single(format);
    let Format::Tuple(formats) = format else {
        let read_value = deserialize_expr(deserializer, format, scope);
        return vec![code! { var $name = $read_value; }];
    };
    if formats.is_empty() {
        let unit = Code::raw(naming::builtin("Unit", scope.cfg));
        return vec![code! { var $name = new $unit(); }];
    }
    let elements: Vec<Code> = (1..=formats.len())
        .map(|number| code! { $(name)_item$number })
        .collect();
    let mut statements: Vec<Code> = elements
        .iter()
        .zip(formats)
        .flat_map(|(element, inner)| deserialize_statements(element, deserializer, inner, scope))
        .collect();
    statements.push(code! { var $name = ($(elements ", ")); });
    statements
}

/// The lambda that writes an item of `format`: `(item, s) => expr`.
///
/// For a tuple, it is a statement lambda:
/// `(item, s) => { s.SerializeI32(item.Item1); s.SerializeBool(item.Item2); }`
fn serialize_lambda(format: &Format, scope: &Scope<'_>) -> Code {
    let format = unwrap_single(format);
    let (item, serializer) = (code! { item }, code! { s });
    match format {
        Format::Tuple(formats) if formats.is_empty() => {
            code! { (item, s) => s.SerializeUnit(item) }
        }
        Format::Tuple(_) => {
            let statements = serialize_statements(&item, &serializer, format, scope);
            let statements = code! { $(statements " ") }.with_suffix(" ");
            code! { (item, s) => { $(statements)} }
        }
        _ => {
            let write_item = serialize_expr(&item, &serializer, format, scope);
            code! { (item, s) => $write_item }
        }
    }
}

/// The last argument of `DeserializeSet` or `DeserializeMap`: a comparer, when an
/// element or key of `format` needs one to compare by content
/// (redbadger/facet-generate#347), or an empty value. Without it, the set or
/// dictionary finds a `byte[]` or collection key by reference.
///
/// The expression makes the comparer each time the set or map is read. This
/// is a small allocation beside the set or map itself.
fn key_comparer(format: &Format, scope: &Scope<'_>) -> Code {
    if !needs_deep_equality(format) {
        return Code::default();
    }
    let hidden: Vec<String> = scope
        .members
        .iter()
        .map(|member| member.name.clone())
        .collect();
    Code::raw(render_comparer(format, scope.cfg, &hidden))
}

/// The lambda that reads an item of `format`: `d => expr`.
///
/// For a tuple, it is a statement lambda:
/// `d => { var item1 = d.DeserializeI32(); var item2 = ...; return (item1, item2); }`
///
/// A tuple in the tuple has one local for each of its elements, as in
/// [`deserialize_statements`].
fn deserialize_lambda(format: &Format, scope: &Scope<'_>) -> Code {
    let format = unwrap_single(format);
    let deserializer = code! { d };
    match format {
        Format::Tuple(formats) if formats.is_empty() => code! { d => d.DeserializeUnit() },
        Format::Tuple(formats) => {
            let items: Vec<Code> = (1..=formats.len())
                .map(|number| code! { item$number })
                .collect();
            let statements: Vec<Code> = items
                .iter()
                .zip(formats)
                .flat_map(|(item, inner)| deserialize_statements(item, &deserializer, inner, scope))
                .collect();
            code! { d => { $(statements " ") return ($(items ", ")); } }
        }
        _ => {
            let read_item = deserialize_expr(&deserializer, format, scope);
            code! { d => $read_item }
        }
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
