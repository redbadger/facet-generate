//! `EmitterPlugin<Swift>` implementation for the [`BincodePlugin`].
//!
//! Provides bincode-specific imports, feature helper snippets, and full
//! type-body generation (serialize / deserialize methods + wrappers) for
//! Swift code generation.
//!
//! # What this plugin handles
//!
//! | Extension point | What it provides |
//! |---|---|
//! | `imports` | `import Serde` |
//! | `module_helpers` | Feature helper snippets (`ListOfT`, `SetOfT`, …) |
//! | `has_type_body` | Always `true` |
//! | `type_body` | `serialize` / `deserialize` methods + `bincodeSerialize` / `bincodeDeserialize` wrappers |
//!
//! # Bincode struct-field tuple serialisation
//!
//! For a struct field `foo: (A, B)`, Bincode calls
//! `write_format_serialize` directly, producing:
//! ```swift
//! try serializer.serialize_a(value: self.foo.0)
//! try serializer.serialize_b(value: self.foo.1)
//! ```
//! (no extra container-depth push/pop for the tuple itself; the struct-level
//! push/pop wraps the whole body).

use std::collections::BTreeMap;
use std::io;

use heck::ToLowerCamelCase as _;

use crate::generation::{
    CodeGeneratorConfig, Feature,
    code::{Code, code},
    indent::{self, IndentWrite},
    naming::qualify_helper,
    plugin::{EmitContext, EmitterPlugin, RuntimeFile},
    swift::{Swift, case_format, code, escape_identifier, field_name, naming},
};
use crate::reflection::format::{ContainerFormat, Format, Named, VariantFormat};

use super::{BincodePlugin, Leaf, leaf, wire_indexes};

/// Rewrite the builtin type names in a module-level helper snippet to their
/// fully qualified form where the generated module shadows them.
fn qualified<'a>(src: &'a str, config: &CodeGeneratorConfig) -> std::borrow::Cow<'a, str> {
    qualify_helper(src, naming::QUALIFIED, |name| naming::shadows(name, config))
}

// ---------------------------------------------------------------------------
// Inlined feature helper snippets
// ---------------------------------------------------------------------------

const FEATURE_LIST_OF_T: &str = r"func serializeArray<T, S: Serializer>(
    value: [T],
    serializer: S,
    serializeElement: (T, S) throws -> Void
) throws {
    try serializer.serialize_len(value: value.count)
    for item in value {
        try serializeElement(item, serializer)
    }
}

func deserializeArray<T, D: Deserializer>(
    deserializer: D,
    deserializeElement: (D) throws -> T
) throws -> [T] {
    let length = try deserializer.deserialize_len()
    var obj: [T] = []
    for _ in 0..<length {
        obj.append(try deserializeElement(deserializer))
    }
    return obj
}
";

const FEATURE_MAP_OF_T: &str = r"func serializeMap<K, V, S: Serializer>(
    value: [K: V],
    serializer: S,
    serializeEntry: (K, V, S) throws -> Void
) throws {
    try serializer.serialize_len(value: value.count)
    for (key, value) in value {
        try serializeEntry(key, value, serializer)
    }
}

func deserializeMap<K: Hashable, V, D: Deserializer>(
    deserializer: D,
    deserializeEntry: (D) throws -> (K, V)
) throws -> [K: V] {
    let length = try deserializer.deserialize_len()
    var obj: [K: V] = [:]
    for _ in 0..<length {
        let (key, value) = try deserializeEntry(deserializer)
        obj[key] = value
    }
    return obj
}
";

const FEATURE_OPTION_OF_T: &str = r"func serializeOption<T, S: Serializer>(
    value: T?,
    serializer: S,
    serializeElement: (T, S) throws -> Void
) throws {
    if let value = value {
        try serializer.serialize_option_tag(value: true)
        try serializeElement(value, serializer)
    } else {
        try serializer.serialize_option_tag(value: false)
    }
}

func deserializeOption<T, D: Deserializer>(
    deserializer: D,
    deserializeElement: (D) throws -> T
) throws -> T? {
    let tag = try deserializer.deserialize_option_tag()
    if tag {
        return try deserializeElement(deserializer)
    } else {
        return nil
    }
}
";

const FEATURE_SET_OF_T: &str = r"func serializeSet<T: Hashable, S: Serializer>(
    value: Set<T>,
    serializer: S,
    serializeElement: (T, S) throws -> Void
) throws {
    try serializer.serialize_len(value: value.count)
    for item in value {
        try serializeElement(item, serializer)
    }
}

func deserializeSet<T: Hashable, D: Deserializer>(
    deserializer: D,
    deserializeElement: (D) throws -> T
) throws -> Set<T> {
    let length = try deserializer.deserialize_len()
    var obj: Set<T> = []
    for _ in 0..<length {
        obj.insert(try deserializeElement(deserializer))
    }
    return obj
}
";

const FEATURE_UUID: &str = r#"func serializeUuid<S: Serializer>(
    value: UUID,
    serializer: S
) throws {
    let u = value.uuid
    let bytes: [UInt8] = [
        u.0,  u.1,  u.2,  u.3,  u.4,  u.5,  u.6,  u.7,
        u.8,  u.9,  u.10, u.11, u.12, u.13, u.14, u.15,
    ]
    try serializer.serialize_bytes(value: bytes)
}

func deserializeUuid<D: Deserializer>(
    deserializer: D
) throws -> UUID {
    let bytes = try deserializer.deserialize_bytes()
    guard bytes.count == 16 else {
        throw DeserializationError.invalidInput(issue: "UUID must be 16 bytes, got \(bytes.count)")
    }
    return UUID(uuid: (
        bytes[0],  bytes[1],  bytes[2],  bytes[3],
        bytes[4],  bytes[5],  bytes[6],  bytes[7],
        bytes[8],  bytes[9],  bytes[10], bytes[11],
        bytes[12], bytes[13], bytes[14], bytes[15]
    ))
}
"#;

// Rust's `bincode` writes a `char` as its UTF-8 bytes with no length prefix,
// the first byte giving the length, which these write and read a byte at a
// time through the runtime's `u8` methods, so that an external serde package
// needs nothing new. A Swift `Character` is a grapheme cluster, wider than a
// Rust `char`, so one that isn't exactly one Unicode scalar value is
// rejected. They extend the runtime's protocols, privately to the file, so
// no generated type or property can hide them.
const FEATURE_CHAR: &str = r#"private extension Serializer {
    func serializeChar(value: Character) throws {
        guard value.unicodeScalars.count == 1 else {
            throw SerializationError.invalidValue(issue: "A char must be exactly one Unicode scalar value")
        }
        for byte in value.utf8 {
            try serialize_u8(value: byte)
        }
    }
}

private extension Deserializer {
    func deserializeChar() throws -> Character {
        let first = try deserialize_u8()
        let width: Int
        var code: UInt32
        switch first {
        case 0x00...0x7f:
            width = 1
            code = UInt32(first)
        case 0xc2...0xdf:
            width = 2
            code = UInt32(first & 0x1f)
        case 0xe0...0xef:
            width = 3
            code = UInt32(first & 0x0f)
        case 0xf0...0xf4:
            width = 4
            code = UInt32(first & 0x07)
        default:
            throw DeserializationError.invalidInput(issue: "Invalid char encoding")
        }
        for _ in 1..<width {
            let byte = try deserialize_u8()
            guard byte & 0xc0 == 0x80 else {
                throw DeserializationError.invalidInput(issue: "Invalid char encoding")
            }
            code = code << 6 | UInt32(byte & 0x3f)
        }
        let shortest: UInt32 = [0, 0, 0x80, 0x800, 0x10000][width]
        // `Unicode.Scalar` rejects a surrogate and a code point past U+10FFFF.
        guard code >= shortest, let scalar = Swift.Unicode.Scalar(code) else {
            throw DeserializationError.invalidInput(issue: "Invalid char encoding")
        }
        return Character(scalar)
    }
}
"#;

const FEATURE_TUPLE_ARRAY: &str = r"func serializeTupleArray<T, S: Serializer>(
    value: [T],
    serializer: S,
    serializeElement: (T, S) throws -> Void
) throws {
    for item in value {
        try serializeElement(item, serializer)
    }
}

func deserializeTupleArray<T, D: Deserializer>(
    deserializer: D,
    size: Int,
    deserializeElement: (D) throws -> T
) throws -> [T] {
    var obj: [T] = []
    for _ in 0..<size {
        obj.append(try deserializeElement(deserializer))
    }
    return obj
}
";

// ---------------------------------------------------------------------------
// EmitterPlugin implementation
// ---------------------------------------------------------------------------

impl EmitterPlugin<Swift> for BincodePlugin {
    /// Returns the Serde Swift runtime sources to be written into the output
    /// directory. Swift's bincode runtime is bundled inside the Serde target
    /// (see `runtime/swift/Sources/Serde/`), so there are no separate bincode
    /// files to install.
    fn runtime_files(&self) -> Vec<RuntimeFile> {
        static SERDE: include_dir::Dir<'static> =
            include_dir::include_dir!("$CARGO_MANIFEST_DIR/runtime/swift/Sources/Serde");
        SERDE
            .files()
            .map(|f| RuntimeFile {
                relative_path: format!("Sources/Serde/{}", f.path().display()),
                contents: f.contents().to_vec(),
            })
            .collect()
    }

    fn imports(&self, _config: &CodeGeneratorConfig) -> Vec<String> {
        vec!["Serde".to_string()]
    }

    fn module_helpers(
        &self,
        w: &mut dyn IndentWrite,
        config: &CodeGeneratorConfig,
    ) -> io::Result<()> {
        for feature in config.features() {
            match feature {
                Feature::OptionOfT => {
                    writeln!(w)?;
                    write!(w, "{}", qualified(FEATURE_OPTION_OF_T, config))?;
                }
                Feature::ListOfT => {
                    writeln!(w)?;
                    write!(w, "{}", qualified(FEATURE_LIST_OF_T, config))?;
                }
                Feature::SetOfT => {
                    writeln!(w)?;
                    write!(w, "{}", qualified(FEATURE_SET_OF_T, config))?;
                }
                Feature::MapOfT => {
                    writeln!(w)?;
                    write!(w, "{}", qualified(FEATURE_MAP_OF_T, config))?;
                }
                Feature::TupleArray => {
                    writeln!(w)?;
                    write!(w, "{}", qualified(FEATURE_TUPLE_ARRAY, config))?;
                }
                Feature::Uuid => {
                    writeln!(w)?;
                    write!(w, "{}", qualified(FEATURE_UUID, config))?;
                }
                Feature::Char => {
                    writeln!(w)?;
                    write!(w, "{}", qualified(FEATURE_CHAR, config))?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn has_type_body(&self, _ctx: &EmitContext) -> bool {
        true
    }

    fn type_body(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        let name = &Code::raw(ctx.name());
        let body = if let ContainerFormat::Enum(variants, _, _) = ctx.container.format {
            enum_body(name, variants, ctx.config)?
        } else {
            struct_body(name, &ctx.fields(), ctx.config)?
        };
        body.write(w)
    }
}

// ---------------------------------------------------------------------------
// Struct type body
// ---------------------------------------------------------------------------

/// The bincode type body for a struct.
///
/// It starts with a blank line, which comes after the initializer.
fn struct_body(
    name: &Code,
    fields: &[Named<Format>],
    cfg: &CodeGeneratorConfig,
) -> io::Result<Code> {
    let write_fields = Code::from_writer(|w| {
        fields.iter().try_for_each(|field| {
            let property = format!("self.{}", field_name(&field.name));
            write_format_serialize(w, &field.value, &property)
        })
    })?;
    let bincode_serialize = bincode_serialize(cfg);
    let read_fields = Code::from_writer(|w| {
        fields.iter().try_for_each(|field| {
            write_format_deserialize(w, &field.value, &field.name.to_lower_camel_case())
        })
    })?;
    let arguments = labelled_arguments(fields);
    let bincode_deserialize = bincode_deserialize(name, cfg);

    Ok(code! {

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            $write_fields
            try serializer.decrease_container_depth()
        }

        $bincode_serialize

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> $name {
            try deserializer.increase_container_depth()
            $read_fields
            try deserializer.decrease_container_depth()
            return $name($(arguments ", "))
        }

        $bincode_deserialize
    })
}

/// The `label: local` of each field, for a call that makes a struct or a case
/// from the locals that hold its fields.
fn labelled_arguments(fields: &[Named<Format>]) -> Vec<Code> {
    fields
        .iter()
        .map(|field| {
            // The argument *label* is the bare name: Swift warns that a
            // keyword does not need escaping in an argument list.
            let label = Code::raw(field.name.to_lower_camel_case());
            let local = code::field_name(&field.name);
            code! { $label: $local }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Enum type body
// ---------------------------------------------------------------------------

/// The bincode type body for an enum.
///
/// It starts with a blank line, which comes after the cases.
fn enum_body(
    name: &Code,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    cfg: &CodeGeneratorConfig,
) -> io::Result<Code> {
    let serialize_cases = wire_indexes(variants)
        .map(|(write, _, variant)| serialize_case(variant, write))
        .collect::<io::Result<Vec<_>>>()?;
    let bincode_serialize = bincode_serialize(cfg);
    let deserialize_cases = wire_indexes(variants)
        .map(|(_, read, variant)| deserialize_case(variant, read))
        .collect::<io::Result<Vec<_>>>()?;
    let unknown_index = unknown_index(name);
    let bincode_deserialize = bincode_deserialize(name, cfg);

    Ok(code! {

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            $serialize_cases
            }
            try serializer.decrease_container_depth()
        }

        $bincode_serialize

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> $name {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            $deserialize_cases
            $unknown_index
            }
        }

        $bincode_deserialize
    })
}

/// The `default` case of the `switch` that reads a variant index of the enum
/// `name`. Swift replaces the `\(index)` in the message.
fn unknown_index(name: &Code) -> Code {
    code!(
        r#"default: throw DeserializationError.invalidInput(issue: "Unknown variant index for «name»: \(index)")"#
    )
}

// ---------------------------------------------------------------------------
// Variant helpers
// ---------------------------------------------------------------------------

/// The name of the local that holds each associated value of a variant, not
/// escaped, and the format of the value.
fn associated_values(format: &VariantFormat) -> Vec<(String, &Format)> {
    match case_format(format) {
        VariantFormat::Unit => vec![],
        VariantFormat::NewType(format) => vec![("x".to_string(), format)],
        VariantFormat::Tuple(formats) => formats
            .iter()
            .enumerate()
            .map(|(i, format)| (format!("x{i}"), format))
            .collect(),
        VariantFormat::Struct(fields) => fields
            .iter()
            .map(|field| (field.name.to_lower_camel_case(), &field.value))
            .collect(),
    }
}

/// The case of the `switch` in `serialize` that writes `variant`.
fn serialize_case(variant: &Named<VariantFormat>, index: usize) -> io::Result<Code> {
    let name = code::case_name(&variant.name);
    let index = Code::raw(index.to_string());
    let values = associated_values(&variant.value);
    let bindings: Vec<Code> = values
        .iter()
        .map(|(local, _)| {
            let local = Code::raw(escape_identifier(local));
            code! { let $local }
        })
        .collect();
    // A case without associated values has no list of bindings.
    let bindings = code! { $(bindings ", ") }.with_prefix("(").with_suffix(")");
    let write_values = Code::from_writer(|w| {
        values.iter().try_for_each(|(local, format)| {
            write_format_serialize(w, format, &escape_identifier(local))
        })
    })?;

    Ok(code! {
        case .$name$bindings:
            try serializer.serialize_variant_index(value: $index)
            $write_values
    })
}

/// The case of the `switch` in `deserialize` that reads `variant`.
fn deserialize_case(variant: &Named<VariantFormat>, index: u32) -> io::Result<Code> {
    let index = Code::raw(index.to_string());
    let name = code::case_name(&variant.name);
    let values = associated_values(&variant.value);
    let read_values = Code::from_writer(|w| {
        values
            .iter()
            .try_for_each(|(local, format)| write_format_deserialize(w, format, local))
    })?;
    let arguments = if let VariantFormat::Struct(fields) = &variant.value {
        labelled_arguments(fields)
    } else {
        values
            .into_iter()
            .map(|(local, _)| Code::raw(local))
            .collect()
    };
    let arguments = code! { $(arguments ", ") }
        .with_prefix("(")
        .with_suffix(")");

    Ok(code! {
        case $index:
            $read_values
            try deserializer.decrease_container_depth()
            return .$name$arguments
    })
}

// ---------------------------------------------------------------------------
// Serialization wrappers
// ---------------------------------------------------------------------------

fn bincode_serialize(cfg: &CodeGeneratorConfig) -> Code {
    let byte = Code::raw(naming::builtin("UInt8", cfg));

    code! {
        public func bincodeSerialize() throws -> [$byte] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }
    }
}

fn bincode_deserialize(name: &Code, cfg: &CodeGeneratorConfig) -> Code {
    let byte = Code::raw(naming::builtin("UInt8", cfg));

    code! {
        public static func bincodeDeserialize(input: [$byte]) throws -> $name {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
}

// ---------------------------------------------------------------------------
// Format serialisation helpers
// ---------------------------------------------------------------------------

/// Write the bincode serialization statement(s) for `value_expr`, a Swift
/// expression of the type described by `format`.
///
/// This is the same code the plugin emits for a struct field, exposed for
/// plugins that need to serialize a value of a type they looked up with
/// [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of).
///
/// The type names in `format` must be in the emitter's spelling. A format from
/// [`EmitContext`] already is, but one from `format_of` is in registry
/// spelling, so requalify it with
/// [`swift::requalify_format`](crate::generation::swift::requalify_format) first.
///
/// # Preconditions
///
/// A variable named `serializer`, conforming to `Serializer`, must be in
/// scope at the point of the emitted code, and the code must be inside a
/// `throws` context (every statement is written with `try`). Container depth
/// is *not* managed here — that is the caller's job, exactly as it is for the
/// generated `serialize` methods.
///
/// `config` is accepted for symmetry with the other languages; Swift's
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
) -> io::Result<()> {
    write_format_serialize(w, format, value_expr)
}

fn write_format_serialize(
    w: &mut dyn IndentWrite,
    format: &Format,
    value_expr: &str,
) -> io::Result<()> {
    if let Some(leaf) = leaf(format) {
        return match leaf {
            Leaf::Plain(name) => writeln!(
                w,
                "try serializer.serialize_{}(value: {value_expr})",
                name.to_lowercase()
            ),
            Leaf::Char => writeln!(w, "try serializer.serializeChar(value: {value_expr})"),
            Leaf::Uuid => writeln!(
                w,
                "try serializeUuid(value: {value_expr}, serializer: serializer)"
            ),
        };
    }
    match format {
        Format::TypeName(_) => writeln!(w, "try {value_expr}.serialize(serializer: serializer)"),
        Format::Option(inner) => {
            write!(
                w,
                "try serializeOption(value: {value_expr}, serializer: serializer) "
            )?;
            indent::lambda(w, "value, serializer in", |w| {
                write_format_serialize(w, inner, "value")
            })?;
            writeln!(w)
        }
        Format::Seq(inner) => {
            write!(
                w,
                "try serializeArray(value: {value_expr}, serializer: serializer) "
            )?;
            indent::lambda(w, "item, serializer in", |w| {
                write_format_serialize(w, inner, "item")
            })?;
            writeln!(w)
        }
        Format::Set(inner) => {
            write!(
                w,
                "try serializeSet(value: {value_expr}, serializer: serializer) "
            )?;
            indent::lambda(w, "item, serializer in", |w| {
                write_format_serialize(w, inner, "item")
            })?;
            writeln!(w)
        }
        Format::Map { key, value } => {
            write!(
                w,
                "try serializeMap(value: {value_expr}, serializer: serializer) "
            )?;
            indent::lambda(w, "key, value, serializer in", |w| {
                write_format_serialize(w, key, "key")?;
                write_format_serialize(w, value, "value")
            })?;
            writeln!(w)
        }
        // A one-element tuple is declared as its element.
        Format::Tuple(formats) if formats.len() == 1 => {
            write_format_serialize(w, &formats[0], value_expr)
        }
        Format::Tuple(formats) => {
            for (i, fmt) in formats.iter().enumerate() {
                write_format_serialize(w, fmt, &format!("{value_expr}.{i}"))?;
            }
            Ok(())
        }
        Format::TupleArray { content, .. } => {
            write!(
                w,
                "try serializeTupleArray(value: {value_expr}, serializer: serializer) "
            )?;
            indent::lambda(w, "item, serializer in", |w| {
                write_format_serialize(w, content, "item")
            })?;
            writeln!(w)
        }
        _ => unreachable!("leaf formats are handled above"),
    }
}

fn write_format_deserialize(w: &mut dyn IndentWrite, format: &Format, var: &str) -> io::Result<()> {
    match format {
        Format::Tuple(formats) if formats.len() > 1 => {
            for (i, fmt) in formats.iter().enumerate() {
                write_format_deserialize(w, fmt, &format!("{var}Field{i}"))?;
            }
            write!(w, "let {} = (", escape_identifier(var))?;
            for i in 0..formats.len() {
                if i > 0 {
                    write!(w, ", ")?;
                }
                write!(w, "{var}Field{i}")?;
            }
            writeln!(w, ")")
        }
        _ => {
            write!(w, "let {} = ", escape_identifier(var))?;
            write_deserialize_expr(w, format)?;
            writeln!(w)
        }
    }
}

fn write_deserialize_expr(w: &mut dyn IndentWrite, format: &Format) -> io::Result<()> {
    if let Some(leaf) = leaf(format) {
        return match leaf {
            Leaf::Plain(name) => {
                write!(w, "try deserializer.deserialize_{}()", name.to_lowercase())
            }
            Leaf::Char => write!(w, "try deserializer.deserializeChar()"),
            Leaf::Uuid => write!(w, "try deserializeUuid(deserializer: deserializer)"),
        };
    }
    match format {
        Format::TypeName(qtn) => {
            let type_name = qtn.format(|ns| heck::AsUpperCamelCase(ns).to_string(), ".");
            write!(w, "try {type_name}.deserialize(deserializer: deserializer)")
        }
        Format::Option(inner) => {
            write!(w, "try deserializeOption(deserializer: deserializer) ")?;
            indent::lambda(w, "deserializer in", |w| {
                write_deserialize_expr(w, inner)?;
                writeln!(w)
            })
        }
        Format::Seq(inner) => {
            write!(w, "try deserializeArray(deserializer: deserializer) ")?;
            indent::lambda(w, "deserializer in", |w| {
                write_deserialize_expr(w, inner)?;
                writeln!(w)
            })
        }
        Format::Set(inner) => {
            write!(w, "try deserializeSet(deserializer: deserializer) ")?;
            indent::lambda(w, "deserializer in", |w| {
                write_deserialize_expr(w, inner)?;
                writeln!(w)
            })
        }
        Format::Map { key, value } => {
            write!(w, "try deserializeMap(deserializer: deserializer) ")?;
            indent::lambda(w, "deserializer in", |w| {
                write_format_deserialize(w, key, "key")?;
                write_format_deserialize(w, value, "value")?;
                writeln!(w, "return (key, value)")
            })
        }
        Format::Tuple(formats) if formats.len() == 1 => write_deserialize_expr(w, &formats[0]),
        Format::Tuple(formats) => {
            for (i, fmt) in formats.iter().enumerate() {
                write_format_deserialize(w, fmt, &format!("field{i}"))?;
            }
            write!(w, "return (")?;
            for i in 0..formats.len() {
                if i > 0 {
                    write!(w, ", ")?;
                }
                write!(w, "field{i}")?;
            }
            write!(w, ")")
        }
        Format::TupleArray { content, size } => {
            write!(
                w,
                "try deserializeTupleArray(deserializer: deserializer, size: {size}) "
            )?;
            indent::lambda(w, "deserializer in", |w| {
                write_deserialize_expr(w, content)?;
                writeln!(w)
            })
        }
        _ => unreachable!("leaf formats are handled above"),
    }
}

#[cfg(test)]
#[path = "swift_tests.rs"]
mod tests;
