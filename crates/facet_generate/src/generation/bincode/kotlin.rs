//! `EmitterPlugin<Kotlin>` implementation for the bincode plugin.
//!
//! Provides bincode-specific imports, feature helper snippets, and type-body
//! generation (serialize / deserialize method bodies) for Kotlin code
//! generation.
//!
//! The JVM package names (`serde_package`, `bincode_package`) needed to
//! generate the correct import statements are computed on-the-fly from the
//! [`CodeGeneratorConfig`] passed to every [`EmitterPlugin`] method.

use std::{
    collections::BTreeMap,
    io::{self, Result},
};

use super::{BincodePlugin, Leaf, leaf, wire_indexes};
use crate::generation::{
    BINCODE_NAMESPACE, CodeGeneratorConfig, Feature, PackageLocation, SERDE_NAMESPACE,
    code::{Code, code},
    indent::{self, IndentWrite, IndentedWriter},
    kotlin::{Kotlin, code, enum_constant_name, field_name, naming, serde_runtime_files},
    naming::qualify_helper,
    plugin::{EmitContext, EmitterPlugin, RuntimeFile},
    shape::Shape,
};
use crate::reflection::format::{ContainerFormat, Format, Named, VariantFormat};

/// Rewrite the builtin type names in a module-level helper snippet to their
/// fully qualified form where the generated module shadows them.
fn qualified<'a>(src: &'a str, config: &CodeGeneratorConfig) -> std::borrow::Cow<'a, str> {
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

// Bincode container helper snippets — inlined Kotlin source fragments
// (extension functions on `Serializer` / `Deserializer`) that teach the serde
// runtime how to handle generic containers.  Written into the module header
// when the corresponding [`Feature`] flag is active.
const FEATURE_LIST_OF_T: &str = r"fun <T> List<T>.serialize(
    serializer: Serializer,
    serializeElement: Serializer.(T) -> Unit,
) {
    serializer.serialize_len(size.toLong())
    forEach { element ->
        serializer.serializeElement(element)
    }
}

fun <T> Deserializer.deserializeListOf(deserializeElement: (Deserializer) -> T): List<T> {
    val length = deserialize_len()
    val list = mutableListOf<T>()
    repeat(length.toInt()) {
        list.add(deserializeElement(this))
    }
    return list
}
";

const FEATURE_MAP_OF_T: &str = r"fun <K, V> Map<K, V>.serialize(
    serializer: Serializer,
    serializeEntry: Serializer.(K, V) -> Unit,
) {
    serializer.serialize_len(size.toLong())
    forEach { (key, value) ->
        serializer.serializeEntry(key, value)
    }
}

fun <K, V> Deserializer.deserializeMapOf(deserializeEntry: (Deserializer) -> Pair<K, V>): Map<K, V> {
    val length = deserialize_len()
    val map = mutableMapOf<K, V>()
    repeat(length.toInt()) {
        val (key, value) = deserializeEntry(this)
        map[key] = value
    }
    return map
}
";

const FEATURE_OPTION_OF_T: &str = r"fun <T> T?.serializeOptionOf(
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

fun <T> Deserializer.deserializeOptionOf(deserializeElement: (Deserializer) -> T): T? {
    val tag = deserialize_option_tag()
    return if (tag) {
        deserializeElement(this)
    } else {
        null
    }
}
";

const FEATURE_SET_OF_T: &str = r"fun <T> Set<T>.serialize(
    serializer: Serializer,
    serializeElement: Serializer.(T) -> Unit,
) {
    serializer.serialize_len(size.toLong())
    forEach { element ->
        serializer.serializeElement(element)
    }
}

fun <T> Deserializer.deserializeSetOf(deserializeElement: (Deserializer) -> T): Set<T> {
    val length = deserialize_len()
    val set = mutableSetOf<T>()
    repeat(length.toInt()) {
        set.add(deserializeElement(this))
    }
    return set
}
";

// The runtime holds a 128-bit integer as an `Int128` / `UInt128`, but the
// generated types declare it as a `BigInteger`, which these convert from and
// to. A `BigInteger` out of the Rust type's range is rejected rather than
// truncated.
const FEATURE_BIG_INT: &str = r#"private fun Serializer.serializeI128(value: BigInteger) {
    if (value.bitLength() > 127) {
        throw SerializationError("Value out of range for an i128: $value")
    }
    serialize_i128(Int128(high = value.shiftRight(64).toLong(), low = value.toLong().toULong()))
}

private fun Serializer.serializeU128(value: BigInteger) {
    if (value.signum() < 0 || value.bitLength() > 128) {
        throw SerializationError("Value out of range for a u128: $value")
    }
    serialize_u128(UInt128(high = value.shiftRight(64).toLong().toULong(), low = value.toLong().toULong()))
}

private fun Deserializer.deserializeI128(): BigInteger {
    val value = deserialize_i128()
    return BigInteger.valueOf(value.high).shiftLeft(64).or(BigInteger(value.low.toString()))
}

private fun Deserializer.deserializeU128(): BigInteger {
    val value = deserialize_u128()
    return BigInteger(value.high.toString()).shiftLeft(64).or(BigInteger(value.low.toString()))
}
"#;

// A Rust `char` is one Unicode scalar value, which a Kotlin `Char` cannot hold
// outside the BMP, so the generated types declare it as a `String`. Rust's
// `bincode` writes it as its UTF-8 bytes with no length prefix, the first byte
// giving the length, which these write and read a byte at a time.
const FEATURE_CHAR: &str = r#"private fun Serializer.serializeChar(value: String) {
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
"#;

const FEATURE_UUID: &str = r#"fun UUID.serialize(serializer: Serializer) {
    val bytes = ByteArray(16)
    val msb = mostSignificantBits
    val lsb = leastSignificantBits
    for (i in 0..7) {
        bytes[i]     = (msb ushr (56 - i * 8) and 0xff).toByte()
        bytes[8 + i] = (lsb ushr (56 - i * 8) and 0xff).toByte()
    }
    serializer.serialize_bytes(Bytes(bytes))
}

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
"#;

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

/// Write the bincode serialization statement(s) for `value_expr`, a Kotlin
/// expression of the type described by `format`.
///
/// This is the same code the plugin emits for a `data class` property,
/// exposed for plugins that need to serialize a value of a type they looked
/// up with
/// [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of).
///
/// The type names in `format` must be in the emitter's spelling. A format from
/// [`EmitContext`] already is, but one from `format_of` is in registry
/// spelling, so requalify it with
/// [`kotlin::requalify_format`](crate::generation::kotlin::requalify_format) first.
///
/// # Preconditions
///
/// A variable named `serializer`, of type `Serializer`, must be in scope at
/// the point of the emitted code. Container depth is *not* managed here —
/// that is the caller's job, exactly as it is for the generated `serialize`
/// methods.
///
/// `config` is accepted for symmetry with the other languages; Kotlin's
/// serialization does not vary with the configuration.
///
/// # Errors
///
/// Returns an error if writing to `w` fails.
pub fn write_serialize_value(
    w: &mut dyn IndentWrite,
    value_expr: &str,
    format: &Format,
    _config: &CodeGeneratorConfig,
) -> Result<()> {
    // `write_serialize` needs a sized writer (it opens `{ }` blocks for
    // lambdas). Nesting level starts at 0.
    write_serialize(&mut indented(w), value_expr, format, 0)
}

/// A sized writer that writes through `w`. The indentation of `w` stays the
/// base of what it writes.
fn indented(w: &mut dyn IndentWrite) -> IndentedWriter<&mut dyn IndentWrite> {
    let config = w.config();
    IndentedWriter::new(w, config)
}

/// The name of the runtime method for the plain leaf `name`, where `prefix` is
/// `serialize` or `deserialize`.
fn plain_method(prefix: &str, name: &str) -> String {
    match name {
        // A 128-bit integer goes through a module helper. The helpers have
        // camelCase names.
        "I128" | "U128" => format!("{prefix}{name}"),
        _ => format!("{prefix}_{}", name.to_lowercase()),
    }
}

fn write_serialize<W: IndentWrite>(
    w: &mut W,
    field_name: &str,
    format: &Format,
    level: usize,
) -> Result<()> {
    if let Some(leaf) = leaf(format) {
        return match leaf {
            Leaf::Plain(name) => writeln!(
                w,
                "serializer.{}({field_name})",
                plain_method("serialize", name)
            ),
            Leaf::Char => writeln!(w, "serializer.serializeChar({field_name})"),
            Leaf::Uuid => writeln!(w, "{field_name}.serialize(serializer)"),
        };
    }
    match format {
        Format::TypeName(..) => writeln!(w, "{field_name}.serialize(serializer)"),

        Format::Option(inner_format) => {
            write!(w, "{field_name}.serializeOptionOf(serializer) ")?;
            write_serialize_lambda(w, inner_format, level)?;
            Ok(())
        }

        Format::Seq(inner_format) | Format::Set(inner_format) => {
            write!(w, "{field_name}.serialize(serializer) ")?;
            write_serialize_lambda(w, inner_format, level)?;
            Ok(())
        }

        Format::Map { key, value } => {
            write!(w, "{field_name}.serialize(serializer) ")?;
            write_map_serialize_lambda(w, key, value, level)?;
            Ok(())
        }

        // A fixed-size array is a tuple to bincode: its elements with no
        // length prefix, so not the `List<T>.serialize` helper.
        Format::TupleArray { content, .. } => {
            write!(w, "{field_name}.forEach ")?;
            write_serialize_lambda(w, content, level)?;
            Ok(())
        }

        Format::Tuple(formats) => {
            let len = formats.len();
            match len {
                0 => writeln!(w, "serializer.serialize_unit({field_name})"),
                1 => write_serialize(w, field_name, &formats[0], level),
                _ => {
                    let (_, elements) = tuple_names(len);
                    for ((property, _), format) in elements.iter().zip(formats) {
                        write_serialize(w, &format!("{field_name}.{property}"), format, level)?;
                    }
                    Ok(())
                }
            }
        }
        _ => unreachable!("leaf formats are handled above"),
    }
}

/// The Kotlin type of a tuple of `len` elements, where `len` is 2 or more, and
/// the property and the local name of each element.
///
/// A `Pair` or a `Triple` has the properties `first`, `second` and `third`,
/// and its locals have the same names. A runtime `Tuple{len}` has the
/// properties `component1()`, `component2()` and so on, and the locals `v0`,
/// `v1` and so on.
fn tuple_names(len: usize) -> (String, Vec<(String, String)>) {
    const NAMES: [&str; 3] = ["first", "second", "third"];
    let type_name = match len {
        2 => "Pair".to_string(),
        3 => "Triple".to_string(),
        _ => format!("Tuple{len}"),
    };
    let elements = (0..len)
        .map(|i| {
            if len <= NAMES.len() {
                (NAMES[i].to_string(), NAMES[i].to_string())
            } else {
                (format!("component{}()", i + 1), format!("v{i}"))
            }
        })
        .collect();
    (type_name, elements)
}

fn write_serialize_lambda<W: IndentWrite>(w: &mut W, format: &Format, level: usize) -> Result<()> {
    if format.is_leaf() {
        indent::block(w, |w| write_serialize(w, "it", format, level + 1))
    } else {
        let param_name = format!("level{}", level + 1);
        indent::lambda(w, &format!("{param_name} ->"), |w| {
            write_serialize(w, &param_name, format, level + 1)
        })?;
        writeln!(w)
    }
}

fn write_map_serialize_lambda<W: IndentWrite>(
    w: &mut W,
    key_format: &Format,
    value_format: &Format,
    level: usize,
) -> Result<()> {
    indent::lambda(w, "key, value ->", |w| {
        write_serialize(w, "key", key_format, level + 1)?;
        write_serialize(w, "value", value_format, level + 1)
    })?;
    writeln!(w)
}

fn write_deserialize<W: IndentWrite>(
    w: &mut W,
    field_name: Option<&str>,
    format: &Format,
    newline: bool,
) -> Result<()> {
    let mut indented = false;
    if let Some(field_name) = field_name {
        write!(w, "val {field_name} =")?;
        if matches!(
            format,
            Format::Seq(..) | Format::Option(..) | Format::Set(..) | Format::Map { .. }
        ) {
            writeln!(w)?;
            w.indent();
            indented = true;
        } else {
            write!(w, " ")?;
        }
    }
    if let Some(leaf) = leaf(format) {
        match leaf {
            Leaf::Plain(name) => write!(w, "deserializer.{}()", plain_method("deserialize", name)),
            Leaf::Char => write!(w, "deserializer.deserializeChar()"),
            Leaf::Uuid => write!(w, "deserializer.deserializeUuid()"),
        }?;
    } else {
        match format {
            Format::TypeName(qualified_name) => {
                let fully_qualified_name = qualified_name.format(ToString::to_string, ".");
                write!(w, "{fully_qualified_name}.deserialize(deserializer)")
            }
            Format::Seq(format) => {
                write!(w, "deserializer.deserializeListOf ")?;
                write_deserialize_lambda(w, format)
            }
            Format::Option(format) => {
                write!(w, "deserializer.deserializeOptionOf ")?;
                write_deserialize_lambda(w, format)
            }
            Format::Set(format) => {
                write!(w, "deserializer.deserializeSetOf ")?;
                write_deserialize_lambda(w, format)
            }
            Format::Map { key, value } => {
                write!(w, "deserializer.deserializeMapOf ")?;
                write_map_deserialize_lambda(w, key, value)
            }
            Format::Tuple(formats) => {
                let len = formats.len();
                match len {
                    0 => {
                        write!(w, "deserializer.deserialize_unit()")?;
                        return Ok(());
                    }
                    // A one-element tuple is declared, and written, as its
                    // element.
                    1 => return write_deserialize(w, None, &formats[0], newline),
                    _ => {
                        let (type_name, elements) = tuple_names(len);
                        write!(w, "run ")?;
                        indent::block(w, |w| {
                            for ((_, local), format) in elements.iter().zip(formats) {
                                write!(w, "val {local} = ")?;
                                write_deserialize(w, None, format, true)?;
                            }
                            let locals: Vec<&str> =
                                elements.iter().map(|(_, local)| local.as_str()).collect();
                            writeln!(w, "{type_name}({})", locals.join(", "))
                        })?;
                    }
                }
                Ok(())
            }
            Format::TupleArray { content, size } => {
                write!(w, "buildList({size}) {{ repeat({size}) {{ add(")?;
                write_deserialize(w, None, content, false)?;
                write!(w, ") }} }}")
            }
            _ => unreachable!("leaf formats are handled above"),
        }?;
    }

    if newline
        && !matches!(
            format,
            Format::Seq(..)
                | Format::Option(..)
                | Format::Set(..)
                | Format::Map { .. }
                | Format::Tuple(..)
        )
    {
        writeln!(w)?;
    }

    if indented {
        w.unindent();
    }

    Ok(())
}

fn write_deserialize_lambda<W: IndentWrite>(w: &mut W, format: &Format) -> Result<()> {
    indent::block(w, |w| write_deserialize(w, None, format, true))
}

fn write_map_deserialize_lambda<W: IndentWrite>(
    w: &mut W,
    key_format: &Format,
    value_format: &Format,
) -> Result<()> {
    indent::block(w, |w| {
        write!(w, "val key =")?;
        if key_format.is_leaf() {
            write!(w, " ")?;
            write_deserialize(w, None, key_format, true)?;
        } else {
            writeln!(w)?;
            indent::indent(w, |w| write_deserialize(w, None, key_format, true))?;
        }
        write!(w, "val value =")?;
        if value_format.is_leaf() {
            write!(w, " ")?;
            write_deserialize(w, None, value_format, true)?;
        } else {
            writeln!(w)?;
            indent::indent(w, |w| write_deserialize(w, None, value_format, true))?;
        }
        writeln!(w, "Pair(key, value)")
    })
}

/// The `serialize` method: an `override` with the variant index for a variant,
/// and a plain method for a top-level type.
///
/// A top-level type with no fields has an empty body.
fn serialize_method(fields: &[Named<Format>], variant_index: Option<usize>) -> Result<Code> {
    if fields.is_empty() && variant_index.is_none() {
        return Ok(code! { fun serialize(serializer: Serializer) {} });
    }
    let modifier = variant_index.map(|_| Code::raw("override "));
    let write_index = variant_index.map(|index| {
        let index = Code::raw(index.to_string());
        code! { serializer.serialize_variant_index($index) }
    });
    let write_fields = Code::from_writer(|w| {
        let w = &mut indented(w);
        fields
            .iter()
            .try_for_each(|field| write_serialize(w, &field_name(&field.name), &field.value, 0))
    })?;

    Ok(code! {
        $(modifier)fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            $write_index
            $write_fields
            serializer.decrease_container_depth()
        }
    })
}

/// The `deserialize` method, which reads `fields` and builds a `name`.
///
/// A type with no fields is a `data object`, which returns itself.
fn deserialize_method(name: &Code, fields: &[Named<Format>]) -> Result<Code> {
    if fields.is_empty() {
        return Ok(code! {
            fun deserialize(deserializer: Deserializer): $name {
                return $name
            }
        });
    }
    let read_fields = Code::from_writer(|w| {
        let w = &mut indented(w);
        fields.iter().try_for_each(|field| {
            write_deserialize(w, Some(&field_name(&field.name)), &field.value, true)
        })
    })?;
    let names: Vec<Code> = fields.iter().map(|f| code::field_name(&f.name)).collect();

    Ok(code! {
        fun deserialize(deserializer: Deserializer): $name {
            deserializer.increase_container_depth()
            $read_fields
            deserializer.decrease_container_depth()
            return $name($(names ", "))
        }
    })
}

/// The bincode type body for a top-level `data class`, or for a `data object`
/// (a unit struct or an empty struct) when `fields` is empty.
///
/// A `data object` declares `deserialize` itself. A `data class` declares it
/// in its `companion object`.
fn top_level_body(
    name: &Code,
    fields: &[Named<Format>],
    cfg: &CodeGeneratorConfig,
) -> Result<Code> {
    let serialize = serialize_method(fields, None)?;
    let bincode_serialize = bincode_serialize(cfg);
    let deserialize = deserialize_method(name, fields)?;
    let bincode_deserialize = bincode_deserialize(name, cfg);

    Ok(if fields.is_empty() {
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
    })
}

/// The bincode type body for a variant inside a sealed interface: a
/// `data class`, or a `data object` when `fields` is empty.
///
/// A variant has no `bincodeDeserialize`. The sealed interface has it.
fn variant_body(name: &Code, fields: &[Named<Format>], variant_index: usize) -> Result<Code> {
    let serialize = serialize_method(fields, Some(variant_index))?;
    let deserialize = deserialize_method(name, fields)?;

    Ok(if fields.is_empty() {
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
    })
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
            let read = Code::raw(read.to_string());
            let constant = Code::raw(enum_constant_name(&variant.name));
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
            let read = Code::raw(read.to_string());
            let class = naming::RULES.variant_identifier(name.as_str(), &variant.name, false);
            let class = Code::raw(class);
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
                    // The helpers reject a value out of the Rust type's range.
                    imports.push(format!("import {sp}.SerializationError"));
                }
                Feature::Char => {
                    // The helper rejects a string that is not one scalar value.
                    imports.push(format!("import {sp}.SerializationError"));
                }
                Feature::Tuple(len) => {
                    imports.push(format!("import {sp}.Tuple{len}"));
                }
                // Other features add helper *code* (via module_helpers),
                // not imports.
                _ => {}
            }
        }

        imports
    }

    /// Bincode feature helper snippets for a Kotlin module.
    ///
    /// These are small Kotlin source fragments (extension functions on
    /// `Serializer` / `Deserializer`) that teach the serde runtime how to
    /// handle generic containers (`List<T>`, `Set<T>`, `Map<K,V>`,
    /// `Optional<T>`), and how to write the `BigInteger` of a 128-bit
    /// integer and the `String` of a `char`.  They are written into the
    /// module header, after imports but before any type declarations.
    fn module_helpers(
        &self,
        w: &mut dyn IndentWrite,
        config: &CodeGeneratorConfig,
    ) -> io::Result<()> {
        for feature in config.features() {
            match feature {
                Feature::ListOfT => {
                    write!(w, "{}", qualified(FEATURE_LIST_OF_T, config))?;
                    writeln!(w)?;
                }
                Feature::OptionOfT => {
                    write!(w, "{}", qualified(FEATURE_OPTION_OF_T, config))?;
                    writeln!(w)?;
                }
                Feature::SetOfT => {
                    write!(w, "{}", qualified(FEATURE_SET_OF_T, config))?;
                    writeln!(w)?;
                }
                Feature::MapOfT => {
                    write!(w, "{}", qualified(FEATURE_MAP_OF_T, config))?;
                    writeln!(w)?;
                }
                Feature::Uuid => {
                    write!(w, "{}", qualified(FEATURE_UUID, config))?;
                    writeln!(w)?;
                }
                Feature::BigInt => {
                    write!(w, "{}", qualified(FEATURE_BIG_INT, config))?;
                    writeln!(w)?;
                }
                Feature::Char => {
                    write!(w, "{}", qualified(FEATURE_CHAR, config))?;
                    writeln!(w)?;
                }
                // Bytes adds an import (handled above); TupleArray is
                // encoding-independent and stays in the emitter.
                _ => {}
            }
        }
        Ok(())
    }

    /// Bincode always contributes a type body (serialize/deserialize methods).
    fn has_type_body(&self, _ctx: &EmitContext) -> bool {
        true
    }

    /// Preamble for sealed interfaces: abstract `serialize` declaration and
    /// `bincodeSerialize()` convenience wrapper.
    ///
    /// Only emits code for non-all-unit `Enum` containers at top level (i.e.
    /// sealed interfaces). All other entity types get their serialize
    /// declarations from [`type_body`](Self::type_body).
    fn type_body_preamble(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        if ctx.is_variant() {
            return Ok(());
        }

        let shape = Shape::of_container(ctx.container.format);
        if matches!(shape, Shape::Enum(_)) && !shape.all_unit() {
            // Sealed interface preamble. It ends with a blank line, which comes
            // before the first variant.
            let bincode_serialize = bincode_serialize(ctx.config);
            code! {
                fun serialize(serializer: Serializer)

                $bincode_serialize

            }
            .write(w)?;
        }

        Ok(())
    }

    /// Main type-body generation for bincode.
    ///
    /// Produces serialize / deserialize methods (and companion objects) for
    /// every kind of Kotlin entity: `data object`, `data class`,
    /// `enum class`, and `sealed interface`.
    fn type_body(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        let name = &Code::raw(ctx.name());
        let fields = ctx.fields();

        let body = if let Some(variant_info) = &ctx.variant {
            // ---- Variant inside a sealed interface ----
            //
            // Check variant first, because the container of a variant context
            // is the enum. The class of the variant has the Kotlin identifier,
            // not the registry name.
            let name = &Code::raw(variant_info.identifier);
            variant_body(name, &fields, variant_info.index)?
        } else if let ContainerFormat::Enum(variants, _, _) = ctx.container.format {
            // ---- Top-level enum (enum class / sealed interface) ----
            if Shape::of_container(ctx.container.format).all_unit() {
                enum_class_body(name, variants, ctx.config)
            } else {
                sealed_interface_body(name, variants, ctx.config)
            }
        } else {
            // ---- Non-enum containers (data object / data class) ----
            top_level_body(name, &fields, ctx.config)?
        };
        body.write(w)
    }
}

#[cfg(test)]
#[path = "kotlin_tests.rs"]
mod tests;
