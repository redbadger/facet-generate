//! `EmitterPlugin<Kotlin>` implementation for the bincode plugin.
//!
//! Provides bincode-specific imports, type-body generation (serialize /
//! deserialize method bodies), and the functions that these methods call, for
//! Kotlin code generation.
//!
//! The JVM package names (`serde_package`, `bincode_package`) needed to
//! generate the correct import statements are computed on-the-fly from the
//! [`CodeGeneratorConfig`] passed to every [`EmitterPlugin`] method.

use std::{borrow::Cow, collections::BTreeMap, io};

use super::{BincodePlugin, Leaf, leaf, wire_indexes};
use crate::generation::{
    BINCODE_NAMESPACE, CodeGeneratorConfig, Feature, PackageLocation, SERDE_NAMESPACE,
    code::{Code, code},
    item::FixedItem,
    kotlin::{Kotlin, code, naming, serde_runtime_files},
    naming::qualify_helper,
    plugin::{EmitContext, EmitterPlugin, Item, ModuleView, RuntimeFile},
    shape::Shape,
};
use crate::reflection::format::{ContainerFormat, EnumFormat, Format, Named, VariantFormat};

/// The name of the key of a map entry in the generated code.
const KEY: Code = code! { key };

/// The name of the value of a map entry in the generated code.
const VALUE: Code = code! { value };

/// Rewrite the builtin type names in the code of a [`FixedItem`] to their
/// fully qualified form where the generated module shadows them.
fn qualified<'a>(src: &'a str, config: &CodeGeneratorConfig) -> Cow<'a, str> {
    qualify_helper(src, naming::QUALIFIED, |name| naming::shadows(name, config))
}

/// Look up the package path for `namespace` in the config's external packages.
/// Falls back to `default` when no override is configured.
fn resolve_package(config: &CodeGeneratorConfig, namespace: &str, default: &str) -> String {
    config
        .external_packages()
        .get(namespace)
        .and_then(|pkg| {
            if let PackageLocation::Path(path) = &pkg.location {
                Some(path.clone())
            } else {
                None
            }
        })
        .unwrap_or_else(|| default.to_string())
}

/// The code that reads a fixed-size array calls `buildList`. The two items have
/// one name because the functions are overloads.
const TUPLE_ARRAY: &[FixedItem] = &[
    FixedItem::function(
        "buildList",
        code! {
            /**
             * Compatibility functions for buildList, ensuring support for Kotlin versions < 1.6.0
             *
             * These functions provide the same functionality as the standard library buildList functions
             * introduced in Kotlin 1.6.0. On Kotlin 1.6+, the compiler will prefer the standard library
             * versions due to better overload resolution, so these serve as fallbacks for older versions.
             *
             * The functions are inline and generate efficient bytecode equivalent to the standard library
             * implementations, so there's no performance penalty when included.
             */
            inline fun <T> buildList(capacity: Int, builderAction: MutableList<T>.() -> Unit): List<T> {
                val list = ArrayList<T>(capacity)
                list.builderAction()
                return list
            }
        },
    ),
    FixedItem::function(
        "buildList",
        code! {
            inline fun <T> buildList(builderAction: MutableList<T>.() -> Unit): List<T> {
                val list = mutableListOf<T>()
                list.builderAction()
                return list
            }
        },
    ),
];

// The functions that write and read the generic containers. Each one extends the
// type that it writes, or `Deserializer`.
const LIST_OF_T: &[FixedItem] = &[
    FixedItem::extension(
        "List",
        code! {
            fun <T> List<T>.serialize(
                serializer: Serializer,
                serializeElement: Serializer.(T) -> Unit,
            ) {
                serializer.serialize_len(size.toLong())
                forEach { element ->
                    serializer.serializeElement(element)
                }
            }
        },
    ),
    FixedItem::extension(
        "Deserializer",
        code! {
            fun <T> Deserializer.deserializeListOf(deserializeElement: (Deserializer) -> T): List<T> {
                val length = deserialize_len()
                val list = mutableListOf<T>()
                repeat(length.toInt()) {
                    list.add(deserializeElement(this))
                }
                return list
            }
        },
    ),
];

const MAP_OF_T: &[FixedItem] = &[
    FixedItem::extension(
        "Map",
        code! {
            fun <K, V> Map<K, V>.serialize(
                serializer: Serializer,
                serializeEntry: Serializer.(K, V) -> Unit,
            ) {
                serializer.serialize_len(size.toLong())
                forEach { (key, value) ->
                    serializer.serializeEntry(key, value)
                }
            }
        },
    ),
    FixedItem::extension(
        "Deserializer",
        code! {
            fun <K, V> Deserializer.deserializeMapOf(deserializeEntry: (Deserializer) -> Pair<K, V>): Map<K, V> {
                val length = deserialize_len()
                val map = mutableMapOf<K, V>()
                repeat(length.toInt()) {
                    val (key, value) = deserializeEntry(this)
                    map[key] = value
                }
                return map
            }
        },
    ),
];

const OPTION_OF_T: &[FixedItem] = &[
    FixedItem::function(
        "serializeOptionOf",
        code! {
            fun <T> T?.serializeOptionOf(
                serializer: Serializer,
                serializeElement: Serializer.(T) -> Unit,
            ) {
                if (this != null) {
                    serializer.serialize_option_tag(true)
                    serializer.serializeElement(this)
                } else {
                    serializer.serialize_option_tag(false)
                }
            }
        },
    ),
    FixedItem::extension(
        "Deserializer",
        code! {
            fun <T> Deserializer.deserializeOptionOf(deserializeElement: (Deserializer) -> T): T? {
                val tag = deserialize_option_tag()
                return if (tag) {
                    deserializeElement(this)
                } else {
                    null
                }
            }
        },
    ),
];

const SET_OF_T: &[FixedItem] = &[
    FixedItem::extension(
        "Set",
        code! {
            fun <T> Set<T>.serialize(
                serializer: Serializer,
                serializeElement: Serializer.(T) -> Unit,
            ) {
                serializer.serialize_len(size.toLong())
                forEach { element ->
                    serializer.serializeElement(element)
                }
            }
        },
    ),
    FixedItem::extension(
        "Deserializer",
        code! {
            fun <T> Deserializer.deserializeSetOf(deserializeElement: (Deserializer) -> T): Set<T> {
                val length = deserialize_len()
                val set = mutableSetOf<T>()
                repeat(length.toInt()) {
                    set.add(deserializeElement(this))
                }
                return set
            }
        },
    ),
];

// The runtime holds a 128-bit integer as an `Int128` / `UInt128`, but the
// generated types declare it as a `BigInteger`, which these convert from and
// to. A `BigInteger` out of the Rust type's range is rejected rather than
// truncated.
//
// The name of an extension is the type that it extends, so the names repeat.
const BIG_INT: &[FixedItem] = &[
    FixedItem::extension(
        "Serializer",
        code! {
            private fun Serializer.serializeI128(value: BigInteger) {
                if (value.bitLength() > 127) {
                    throw SerializationError("Value out of range for an i128: $value")
                }
                serialize_i128(Int128(high = value.shiftRight(64).toLong(), low = value.toLong().toULong()))
            }
        },
    ),
    FixedItem::extension(
        "Serializer",
        code! {
            private fun Serializer.serializeU128(value: BigInteger) {
                if (value.signum() < 0 || value.bitLength() > 128) {
                    throw SerializationError("Value out of range for a u128: $value")
                }
                serialize_u128(UInt128(high = value.shiftRight(64).toLong().toULong(), low = value.toLong().toULong()))
            }
        },
    ),
    FixedItem::extension(
        "Deserializer",
        code! {
            private fun Deserializer.deserializeI128(): BigInteger {
                val value = deserialize_i128()
                return BigInteger.valueOf(value.high).shiftLeft(64).or(BigInteger(value.low.toString()))
            }
        },
    ),
    FixedItem::extension(
        "Deserializer",
        code! {
            private fun Deserializer.deserializeU128(): BigInteger {
                val value = deserialize_u128()
                return BigInteger(value.high.toString()).shiftLeft(64).or(BigInteger(value.low.toString()))
            }
        },
    ),
];

// A Rust `char` is one Unicode scalar value, which a Kotlin `Char` cannot hold
// outside the BMP, so the generated types declare it as a `String`. Rust's
// `bincode` writes it as its UTF-8 bytes with no length prefix, the first byte
// giving the length, which these write and read a byte at a time.
const CHAR: &[FixedItem] = &[
    FixedItem::extension(
        "Serializer",
        code! {
            private fun Serializer.serializeChar(value: String) {
                val isScalar = when (value.length) {
                    1 -> !value[0].isSurrogate()
                    2 -> value[0].isHighSurrogate() && value[1].isLowSurrogate()
                    else -> false
                }
                if (!isScalar) {
                    throw SerializationError("A char must be exactly one Unicode scalar value")
                }
                for (byte in value.encodeToByteArray()) {
                    serialize_u8(byte.toUByte())
                }
            }
        },
    ),
    FixedItem::extension(
        "Deserializer",
        code! {
            private fun Deserializer.deserializeChar(): String {
                val first = deserialize_u8()
                val width = when (first.toInt()) {
                    in 0x00..0x7f -> 1
                    in 0xc2..0xdf -> 2
                    in 0xe0..0xef -> 3
                    in 0xf0..0xf4 -> 4
                    else -> throw DeserializationError("Invalid char encoding")
                }
                val bytes = ByteArray(width)
                bytes[0] = first.toByte()
                for (i in 1 until width) {
                    bytes[i] = deserialize_u8().toByte()
                }
                return try {
                    bytes.decodeToString(throwOnInvalidSequence = true)
                } catch (e: kotlin.text.CharacterCodingException) {
                    throw DeserializationError("Invalid char encoding")
                }
            }
        },
    ),
];

const UUID: &[FixedItem] = &[
    FixedItem::extension(
        "UUID",
        code! {
            fun UUID.serialize(serializer: Serializer) {
                val bytes = ByteArray(16)
                val msb = mostSignificantBits
                val lsb = leastSignificantBits
                for (i in 0..7) {
                    bytes[i]     = (msb ushr (56 - i * 8) and 0xff).toByte()
                    bytes[8 + i] = (lsb ushr (56 - i * 8) and 0xff).toByte()
                }
                serializer.serialize_bytes(Bytes(bytes))
            }
        },
    ),
    FixedItem::extension(
        "Deserializer",
        code! {
            fun Deserializer.deserializeUuid(): UUID {
                val bytes = deserialize_bytes().content
                if (bytes.size != 16) {
                    throw DeserializationError("UUID must be 16 bytes, got ${bytes.size}")
                }
                var msb = 0L
                var lsb = 0L
                for (i in 0..7) {
                    msb = (msb shl 8) or (bytes[i].toLong() and 0xff)
                    lsb = (lsb shl 8) or (bytes[8 + i].toLong() and 0xff)
                }
                return UUID(msb, lsb)
            }
        },
    ),
];

/// The Kotlin spelling of the builtin type `name`, from [`naming::builtin`].
fn builtin(name: &str, cfg: &CodeGeneratorConfig) -> Code {
    Code::raw(naming::builtin(name, cfg))
}

fn bincode_serialize(cfg: &CodeGeneratorConfig) -> Code {
    let byte_array = builtin("ByteArray", cfg);

    code! {
        fun bincodeSerialize(): $byte_array {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }
    }
}

fn bincode_deserialize(name: &Code, cfg: &CodeGeneratorConfig) -> Code {
    let byte_array = builtin("ByteArray", cfg);
    let throws = builtin("Throws", cfg);

    code! {
        @$throws(DeserializationError::class)
        fun bincodeDeserialize(input: $byte_array?): $name {
            if (input == null) {
                throw DeserializationError("Cannot deserialize null array")
            }
            val deserializer = BincodeDeserializer(input)
            val value = deserialize(deserializer)
            if (deserializer.get_buffer_offset() < input.size) {
                throw DeserializationError("Some input bytes were not read")
            }
            return value
        }
    }
}

/// Returns the bincode serialization statements for `value`, a Kotlin
/// expression of the type that `format` describes.
///
/// This is the same code that the plugin emits for a `data class` property.
/// Use it in a plugin that serializes a value of a type from
/// [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of).
/// Insert the result in a block with [`code!`](crate::generation::code::code).
///
/// The type names in `format` must be in the emitter's spelling. A format from
/// [`EmitContext`] already is. A format from `format_of` is in registry
/// spelling, so requalify it first with
/// [`kotlin::requalify_format`](crate::generation::kotlin::requalify_format).
///
/// # Preconditions
///
/// A variable named `serializer`, of type `Serializer`, must be in scope at
/// the point of the emitted code.
///
/// The code does not manage the container depth. The caller must do that, as
/// the generated `serialize` methods do.
///
/// `config` is accepted for symmetry with the other languages. Kotlin's
/// serialization does not vary with the configuration.
pub fn serialize_value(value: &Code, format: &Format, _config: &CodeGeneratorConfig) -> Code {
    serialize_statements(value, format, 0)
}

/// The name of the runtime method for the plain leaf `name`, where `prefix` is
/// `serialize` or `deserialize`.
fn plain_method(prefix: &str, name: &str) -> Code {
    Code::raw(match name {
        // A 128-bit integer goes through a function of the module. These functions
        // have camelCase names.
        "I128" | "U128" => format!("{prefix}{name}"),
        _ => format!("{prefix}_{}", name.to_lowercase()),
    })
}

/// The statements that write `expr`, a value of `format`. `level` is the
/// number of lambdas around them.
fn serialize_statements(expr: &Code, format: &Format, level: usize) -> Code {
    if let Some(leaf) = leaf(format) {
        return match leaf {
            Leaf::Plain(name) => {
                let method = plain_method("serialize", name);
                code! { serializer.$method($expr) }
            }
            Leaf::Char => code! { serializer.serializeChar($expr) },
            Leaf::Uuid => code! { $expr.serialize(serializer) },
        };
    }
    match format {
        Format::TypeName(..) => code! { $expr.serialize(serializer) },
        Format::Option(inner) => {
            let lambda = serialize_lambda(inner, level);
            code! { $expr.serializeOptionOf(serializer) $lambda }
        }
        Format::Seq(inner) | Format::Set(inner) => {
            let lambda = serialize_lambda(inner, level);
            code! { $expr.serialize(serializer) $lambda }
        }
        Format::Map { key, value } => {
            let write_key = serialize_statements(&KEY, key, level + 1);
            let write_value = serialize_statements(&VALUE, value, level + 1);
            code! {
                $expr.serialize(serializer) { key, value ->
                    $write_key
                    $write_value
                }
            }
        }
        // A fixed-size array is a tuple to bincode: its elements with no
        // length prefix, so not the function `List<T>.serialize`.
        Format::TupleArray { content, .. } => {
            let lambda = serialize_lambda(content, level);
            code! { $expr.forEach $lambda }
        }
        Format::Tuple(formats) => match formats.as_slice() {
            [] => code! { serializer.serialize_unit($expr) },
            // A one-element tuple is declared, and written, as its element.
            [format] => serialize_statements(expr, format, level),
            _ => {
                let (_, elements) = tuple_names(formats.len());
                let write_elements: Vec<Code> = elements
                    .iter()
                    .zip(formats)
                    .map(|((property, _), format)| {
                        serialize_statements(&code! { $expr.$property }, format, level)
                    })
                    .collect();
                code! { $write_elements }
            }
        },
        _ => unreachable!("leaf formats are handled above"),
    }
}

/// The lambda that writes one item of `format`. The item of a leaf is `it`. Any
/// other item has a name with the level of the lambda, because its statements
/// can hold a lambda with an item of its own.
fn serialize_lambda(format: &Format, level: usize) -> Code {
    let level = level + 1;
    if format.is_leaf() {
        let write_item = serialize_statements(&code! { it }, format, level);
        return code! {
            {
                $write_item
            }
        };
    }
    let item = code! { level$level };
    let write_item = serialize_statements(&item, format, level);
    code! {
        { $item ->
            $write_item
        }
    }
}

/// The Kotlin type of a tuple of `len` elements, where `len` is 2 or more, and
/// the property and the local name of each element.
///
/// A `Pair` or a `Triple` has the properties `first`, `second` and `third`,
/// and its locals have the same names. A runtime `Tuple{len}` has the
/// properties `component1()`, `component2()` and so on, and the locals `v0`,
/// `v1` and so on.
fn tuple_names(len: usize) -> (Code, Vec<(Code, Code)>) {
    const NAMES: [&str; 3] = ["first", "second", "third"];
    let type_name = match len {
        2 => code! { Pair },
        3 => code! { Triple },
        _ => code! { Tuple$len },
    };
    let elements = (0..len)
        .map(|i| {
            if len <= NAMES.len() {
                (Code::raw(NAMES[i]), Code::raw(NAMES[i]))
            } else {
                let number = i + 1;
                (code! { component$number() }, code! { v$i })
            }
        })
        .collect();
    (type_name, elements)
}

/// The statement that reads a value of `format` into the local `name`.
fn deserialize_field(name: &Code, format: &Format) -> Code {
    let on_own_line = matches!(
        format,
        Format::Seq(..) | Format::Option(..) | Format::Set(..) | Format::Map { .. }
    );
    binding(name, &deserialize_expr(format), on_own_line)
}

/// The declaration of the local `name` with the value `value`, which starts on
/// a line of its own if `on_own_line`.
fn binding(name: &Code, value: &Code, on_own_line: bool) -> Code {
    if on_own_line {
        code! {
            val $name =
                $value
        }
    } else {
        code! { val $name = $value }
    }
}

/// The expression that reads a value of `format`.
fn deserialize_expr(format: &Format) -> Code {
    if let Some(leaf) = leaf(format) {
        return match leaf {
            Leaf::Plain(name) => {
                let method = plain_method("deserialize", name);
                code! { deserializer.$method() }
            }
            Leaf::Char => code! { deserializer.deserializeChar() },
            Leaf::Uuid => code! { deserializer.deserializeUuid() },
        };
    }
    match format {
        Format::TypeName(name) => {
            let class = Code::raw(name.format(ToString::to_string, "."));
            code! { $class.deserialize(deserializer) }
        }
        Format::Option(inner) | Format::Seq(inner) | Format::Set(inner) => {
            let method = Code::raw(match format {
                Format::Option(_) => "deserializeOptionOf",
                Format::Seq(_) => "deserializeListOf",
                _ => "deserializeSetOf",
            });
            let read_item = deserialize_expr(inner);
            code! {
                deserializer.$method {
                    $read_item
                }
            }
        }
        Format::Map { key, value } => {
            let read_key = binding(&KEY, &deserialize_expr(key), !key.is_leaf());
            let read_value = binding(&VALUE, &deserialize_expr(value), !value.is_leaf());
            code! {
                deserializer.deserializeMapOf {
                    $read_key
                    $read_value
                    Pair(key, value)
                }
            }
        }
        Format::Tuple(formats) => match formats.as_slice() {
            [] => code! { deserializer.deserialize_unit() },
            // A one-element tuple is declared, and written, as its element.
            [format] => deserialize_expr(format),
            _ => {
                let (type_name, elements) = tuple_names(formats.len());
                let read_elements: Vec<Code> = elements
                    .iter()
                    .zip(formats)
                    .map(|((_, local), format)| binding(local, &deserialize_expr(format), false))
                    .collect();
                let locals: Vec<Code> = elements.into_iter().map(|(_, local)| local).collect();
                code! {
                    run {
                        $read_elements
                        $type_name($(locals ", "))
                    }
                }
            }
        },
        Format::TupleArray { content, size } => {
            let mut item = deserialize_expr(content);
            // The `)` comes on the line after a block.
            if ends_with_block(content) {
                item = item.with_suffix("\n");
            }
            code! { buildList($size) { repeat($size) { add($item) } } }
        }
        _ => unreachable!("leaf formats are handled above"),
    }
}

/// Whether the expression that reads a value of `format` is a call with a
/// block, such as `deserializer.deserializeListOf { … }` or `run { … }`.
fn ends_with_block(format: &Format) -> bool {
    match format {
        Format::Option(_) | Format::Seq(_) | Format::Set(_) | Format::Map { .. } => true,
        Format::Tuple(formats) => match formats.as_slice() {
            [format] => ends_with_block(format),
            formats => !formats.is_empty(),
        },
        _ => false,
    }
}

/// The `serialize` method: an `override` with the variant index for a variant,
/// and a plain method for a top-level type.
///
/// A top-level type with no fields has an empty body.
fn serialize_method(fields: &[Named<Format>], variant_index: Option<usize>) -> Code {
    if fields.is_empty() && variant_index.is_none() {
        return code! { fun serialize(serializer: Serializer) {} };
    }
    let modifier = variant_index.map(|_| Code::raw("override "));
    let write_index =
        variant_index.map(|index| code! { serializer.serialize_variant_index($index) });
    let write_fields: Vec<Code> = fields
        .iter()
        .map(|field| serialize_statements(&code::field_name(&field.name), &field.value, 0))
        .collect();

    code! {
        $(modifier)fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            $write_index
            $write_fields
            serializer.decrease_container_depth()
        }
    }
}

/// The `deserialize` method, which reads `fields` and builds a `name`.
///
/// A type with no fields is a `data object`, which returns itself.
fn deserialize_method(name: &Code, fields: &[Named<Format>]) -> Code {
    if fields.is_empty() {
        return code! {
            fun deserialize(deserializer: Deserializer): $name {
                return $name
            }
        };
    }
    let names: Vec<Code> = fields.iter().map(|f| code::field_name(&f.name)).collect();
    let read_fields: Vec<Code> = names
        .iter()
        .zip(fields)
        .map(|(name, field)| deserialize_field(name, &field.value))
        .collect();

    code! {
        fun deserialize(deserializer: Deserializer): $name {
            deserializer.increase_container_depth()
            $read_fields
            deserializer.decrease_container_depth()
            return $name($(names ", "))
        }
    }
}

/// The bincode type body for a top-level `data class`, or for a `data object`
/// (a unit struct or an empty struct) when `fields` is empty.
///
/// A `data object` declares `deserialize` itself. A `data class` declares it
/// in its `companion object`.
fn top_level_body(name: &Code, fields: &[Named<Format>], cfg: &CodeGeneratorConfig) -> Code {
    let serialize = serialize_method(fields, None);
    let bincode_serialize = bincode_serialize(cfg);
    let deserialize = deserialize_method(name, fields);
    let bincode_deserialize = bincode_deserialize(name, cfg);

    if fields.is_empty() {
        code! {
            $serialize

            $bincode_serialize

            $deserialize

            $bincode_deserialize
        }
    } else {
        code! {
            $serialize

            $bincode_serialize

            companion object {
                $deserialize

                $bincode_deserialize
            }
        }
    }
}

/// The bincode type body for a variant inside a sealed interface: a
/// `data class`, or a `data object` when `fields` is empty.
///
/// A variant has no `bincodeDeserialize`. The sealed interface has it.
fn variant_body(name: &Code, fields: &[Named<Format>], variant_index: usize) -> Code {
    let serialize = serialize_method(fields, Some(variant_index));
    let deserialize = deserialize_method(name, fields);

    if fields.is_empty() {
        code! {
            $serialize

            $deserialize
        }
    } else {
        code! {
            $serialize

            companion object {
                $deserialize
            }
        }
    }
}

/// The bincode type body for an all-unit `enum class`.
///
/// It starts with a blank line, which comes after the constants.
fn enum_class_body(
    name: &Code,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    cfg: &CodeGeneratorConfig,
) -> Code {
    let bincode_serialize = bincode_serialize(cfg);
    let throws = builtin("Throws", cfg);
    let branches: Vec<Code> = wire_indexes(variants)
        .map(|(_, read, variant)| {
            let constant = code::enum_constant_name(&variant.name);
            code! { $read -> $constant }
        })
        .collect();
    let unknown_index = unknown_index(name);
    let bincode_deserialize = bincode_deserialize(name, cfg);

    code! {

        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_variant_index(ordinal)
            serializer.decrease_container_depth()
        }

        $bincode_serialize

        companion object {
            @$throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): $name {
                deserializer.increase_container_depth()
                val index = deserializer.deserialize_variant_index()
                deserializer.decrease_container_depth()
                return when (index) {
                    $branches
                    $unknown_index
                }
            }

            $bincode_deserialize
        }
    }
}

/// The bincode type body (companion object) for a `sealed interface`, emitted
/// after all variants.
///
/// It starts with a blank line, which comes after the last variant.
fn sealed_interface_body(
    name: &Code,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    cfg: &CodeGeneratorConfig,
) -> Code {
    let throws = builtin("Throws", cfg);
    let branches: Vec<Code> = wire_indexes(variants)
        .map(|(_, read, variant)| {
            let class = code::nested_variant_class_name(name.as_str(), &variant.name);
            code! { $read -> $class.deserialize(deserializer) }
        })
        .collect();
    let unknown_index = unknown_index(name);
    let bincode_deserialize = bincode_deserialize(name, cfg);

    code! {

        companion object {
            @$throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): $name {
                val index = deserializer.deserialize_variant_index()
                return when (index) {
                    $branches
                    $unknown_index
                }
            }

            $bincode_deserialize
        }
    }
}

/// The `else` branch of the `when` that reads a variant index of the enum
/// `name`. Kotlin replaces the `$index` in the message.
fn unknown_index(name: &Code) -> Code {
    code!(r#"else -> throw DeserializationError("Unknown variant index for «name»: $index")"#)
}

/// The items that the code for `feature` needs.
const fn items_for(feature: Feature) -> &'static [FixedItem] {
    match feature {
        Feature::BigInt => BIG_INT,
        Feature::ListOfT => LIST_OF_T,
        Feature::MapOfT => MAP_OF_T,
        Feature::OptionOfT => OPTION_OF_T,
        Feature::SetOfT => SET_OF_T,
        Feature::TupleArray => TUPLE_ARRAY,
        Feature::Char => CHAR,
        Feature::Uuid => UUID,
        Feature::Bytes | Feature::Tuple(_) => &[],
    }
}

// ---------------------------------------------------------------------------
// EmitterPlugin implementation
// ---------------------------------------------------------------------------

impl EmitterPlugin<Kotlin> for BincodePlugin {
    /// Returns the serde and bincode Kotlin runtime sources to be written
    /// into the output directory alongside the generated code.
    fn runtime_files(&self) -> Vec<RuntimeFile> {
        static BINCODE: include_dir::Dir<'static> =
            include_dir::include_dir!("$CARGO_MANIFEST_DIR/runtime/kotlin/com/novi/bincode");

        let mut files = serde_runtime_files();
        files.extend(BINCODE.files().map(|f| RuntimeFile {
            relative_path: format!("com/novi/bincode/{}", f.path().display()),
            contents: f.contents().to_vec(),
        }));
        files
    }

    /// Bincode / serde imports for a Kotlin module.
    ///
    /// Returns the base set of imports that every bincode-enabled module
    /// needs, plus feature-specific imports (e.g. `Bytes`, `Int128`).
    fn imports(&self, config: &CodeGeneratorConfig) -> Vec<String> {
        let bp = resolve_package(config, BINCODE_NAMESPACE, "com.novi.bincode");
        let sp = resolve_package(config, SERDE_NAMESPACE, "com.novi.serde");

        let mut imports = vec![
            format!("import {bp}.BincodeDeserializer"),
            format!("import {bp}.BincodeSerializer"),
            format!("import {sp}.DeserializationError"),
            format!("import {sp}.Deserializer"),
            format!("import {sp}.Serializer"),
        ];

        // Feature-driven imports
        for feature in config.features() {
            match feature {
                // A UUID is written through `Bytes`; `import java.util.UUID`
                // is the emitter's.
                Feature::Bytes | Feature::Uuid => {
                    imports.push(format!("import {sp}.Bytes"));
                }
                Feature::BigInt => {
                    // BigInteger is JVM-only; kept for backward compat.
                    imports.push("import java.math.BigInteger".to_string());
                    imports.push(format!("import {sp}.Int128"));
                    imports.push(format!("import {sp}.UInt128"));
                    // The functions reject a value out of the Rust type's range.
                    imports.push(format!("import {sp}.SerializationError"));
                }
                Feature::Char => {
                    // The function rejects a string that is not one scalar value.
                    imports.push(format!("import {sp}.SerializationError"));
                }
                Feature::Tuple(len) => {
                    imports.push(format!("import {sp}.Tuple{len}"));
                }
                // The other features add items (see `module_items`), not
                // imports.
                _ => {}
            }
        }

        imports
    }

    /// The functions that read and write the generic containers, the 128-bit
    /// integers, the UUIDs and the `char`s of the module. Most of them extend
    /// `Serializer`, `Deserializer` or the type that they write.
    fn module_items(&self, module: &ModuleView) -> io::Result<Vec<Item>> {
        let config = module.config();
        Ok(config
            .features()
            .iter()
            .flat_map(|feature| items_for(*feature))
            .map(|fixed| fixed.item(|source| qualified(source, config)))
            .collect())
    }

    /// Preamble for sealed interfaces: abstract `serialize` declaration and
    /// `bincodeSerialize()` convenience wrapper.
    ///
    /// Only returns code for non-all-unit `Enum` containers at top level (i.e.
    /// sealed interfaces). All other entity types get their serialize
    /// declarations from [`type_body`](Self::type_body).
    fn type_body_preamble(&self, ctx: &EmitContext) -> io::Result<Code> {
        let shape = Shape::of_container(ctx.container.format);
        if ctx.is_variant() || !matches!(shape, Shape::Enum(_)) || shape.all_unit() {
            return Ok(Code::default());
        }

        // Sealed interface preamble. It ends with a blank line, which comes
        // before the first variant.
        let bincode_serialize = bincode_serialize(ctx.config);
        Ok(code! {
            fun serialize(serializer: Serializer)

            $bincode_serialize

        })
    }

    /// Main type-body generation for bincode.
    ///
    /// Produces serialize / deserialize methods (and companion objects) for
    /// every kind of Kotlin entity: `data object`, `data class`,
    /// `enum class`, and `sealed interface`.
    fn type_body(&self, ctx: &EmitContext) -> io::Result<Code> {
        let name = &code::type_name(ctx.name());
        let fields = ctx.fields();

        let body = if let Some(variant_info) = &ctx.variant {
            // ---- Variant inside a sealed interface ----
            //
            // Check variant first, because the container of a variant context
            // is the enum. The class of the variant has the Kotlin identifier,
            // not the registry name.
            let name = &Code::raw(variant_info.identifier);
            variant_body(name, &fields, variant_info.index)
        } else if let ContainerFormat::Enum(EnumFormat { variants, .. }) = ctx.container.format {
            // ---- Top-level enum (enum class / sealed interface) ----
            if Shape::of_container(ctx.container.format).all_unit() {
                enum_class_body(name, variants, ctx.config)
            } else {
                sealed_interface_body(name, variants, ctx.config)
            }
        } else {
            // ---- Non-enum containers (data object / data class) ----
            top_level_body(name, &fields, ctx.config)
        };
        Ok(body)
    }
}

#[cfg(test)]
#[path = "kotlin_tests.rs"]
mod tests;
