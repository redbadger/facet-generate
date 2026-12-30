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
    indent::IndentWrite,
    naming::qualify_helper,
    plugin::{EmitContext, EmitterPlugin, RuntimeFile},
    swift::{Swift, case_format, code, escape_identifier, naming},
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
            enum_body(name, variants, ctx.config)
        } else {
            struct_body(name, &ctx.fields(), ctx.config)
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
fn struct_body(name: &Code, fields: &[Named<Format>], cfg: &CodeGeneratorConfig) -> Code {
    let write_fields: Vec<Code> = fields
        .iter()
        .map(|field| {
            let property = code::field_name(&field.name);
            serialize_statements(&code! { self.$property }, &field.value)
        })
        .collect();
    let bincode_serialize = bincode_serialize(cfg);
    let read_fields: Vec<Code> = fields
        .iter()
        .map(|field| deserialize_statements(&field.name.to_lower_camel_case(), &field.value))
        .collect();
    let arguments = labelled_arguments(fields);
    let bincode_deserialize = bincode_deserialize(name, cfg);

    code! {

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
    }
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
) -> Code {
    let serialize_cases: Vec<Code> = wire_indexes(variants)
        .map(|(write, _, variant)| serialize_case(variant, write))
        .collect();
    let bincode_serialize = bincode_serialize(cfg);
    let deserialize_cases: Vec<Code> = wire_indexes(variants)
        .map(|(_, read, variant)| deserialize_case(variant, read))
        .collect();
    let unknown_index = unknown_index(name);
    let bincode_deserialize = bincode_deserialize(name, cfg);

    code! {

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
    }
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
fn serialize_case(variant: &Named<VariantFormat>, index: usize) -> Code {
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
    let write_values: Vec<Code> = values
        .iter()
        .map(|(local, format)| serialize_statements(&Code::raw(escape_identifier(local)), format))
        .collect();

    code! {
        case .$name$bindings:
            try serializer.serialize_variant_index(value: $index)
            $write_values
    }
}

/// The case of the `switch` in `deserialize` that reads `variant`.
fn deserialize_case(variant: &Named<VariantFormat>, index: u32) -> Code {
    let index = Code::raw(index.to_string());
    let name = code::case_name(&variant.name);
    let values = associated_values(&variant.value);
    let read_values: Vec<Code> = values
        .iter()
        .map(|(local, format)| deserialize_statements(local, format))
        .collect();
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

    code! {
        case $index:
            $read_values
            try deserializer.decrease_container_depth()
            return .$name$arguments
    }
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
    serialize_statements(&Code::raw(value_expr), format).write(w)
}

/// The statements that write `expr`, a value of `format`.
fn serialize_statements(expr: &Code, format: &Format) -> Code {
    if let Some(leaf) = leaf(format) {
        return match leaf {
            Leaf::Plain(name) => {
                let method = Code::raw(format!("serialize_{}", name.to_lowercase()));
                code! { try serializer.$method(value: $expr) }
            }
            Leaf::Char => code! { try serializer.serializeChar(value: $expr) },
            Leaf::Uuid => code! { try serializeUuid(value: $expr, serializer: serializer) },
        };
    }
    match format {
        Format::TypeName(_) => code! { try $expr.serialize(serializer: serializer) },
        Format::Option(inner)
        | Format::Seq(inner)
        | Format::Set(inner)
        | Format::TupleArray { content: inner, .. } => {
            let (function, item) = match format {
                Format::Option(_) => ("serializeOption", "value"),
                Format::Seq(_) => ("serializeArray", "item"),
                Format::Set(_) => ("serializeSet", "item"),
                _ => ("serializeTupleArray", "item"),
            };
            let (function, item) = (Code::raw(function), Code::raw(item));
            let write_item = serialize_statements(&item, inner);
            code! {
                try $function(value: $expr, serializer: serializer) { $item, serializer in
                    $write_item
                }
            }
        }
        Format::Map { key, value } => {
            let write_key = serialize_statements(&code! { key }, key);
            let write_value = serialize_statements(&code! { value }, value);
            code! {
                try serializeMap(value: $expr, serializer: serializer) { key, value, serializer in
                    $write_key
                    $write_value
                }
            }
        }
        // A one-element tuple is declared as its element.
        Format::Tuple(formats) if formats.len() == 1 => serialize_statements(expr, &formats[0]),
        Format::Tuple(formats) => {
            let write_elements: Vec<Code> = formats
                .iter()
                .enumerate()
                .map(|(i, format)| {
                    let index = Code::raw(i.to_string());
                    serialize_statements(&code! { $expr.$index }, format)
                })
                .collect();
            code! { $write_elements }
        }
        _ => unreachable!("leaf formats are handled above"),
    }
}

/// The statements that read a value of `format` into the local `name`, which is
/// not escaped.
///
/// Each element of a tuple is read into a local of its own first.
fn deserialize_statements(name: &str, format: &Format) -> Code {
    let local = Code::raw(escape_identifier(name));
    match format {
        Format::Tuple(formats) if formats.len() > 1 => {
            let (read_elements, elements) = deserialize_elements(&format!("{name}Field"), formats);
            code! {
                $read_elements
                let $local = ($(elements ", "))
            }
        }
        _ => {
            let value = deserialize_expr(format);
            code! { let $local = $value }
        }
    }
}

/// The statements that read each element of a tuple into a local, and the names
/// of these locals: `prefix` and the index of the element.
fn deserialize_elements(prefix: &str, formats: &[Format]) -> (Vec<Code>, Vec<Code>) {
    formats
        .iter()
        .enumerate()
        .map(|(i, format)| {
            let name = format!("{prefix}{i}");
            (deserialize_statements(&name, format), Code::raw(name))
        })
        .unzip()
}

/// The expression that reads a value of `format`.
///
/// For a tuple, it is the body of a closure: the statements that read the
/// elements, and a `return`.
fn deserialize_expr(format: &Format) -> Code {
    if let Some(leaf) = leaf(format) {
        return match leaf {
            Leaf::Plain(name) => {
                let method = Code::raw(format!("deserialize_{}", name.to_lowercase()));
                code! { try deserializer.$method() }
            }
            Leaf::Char => code! { try deserializer.deserializeChar() },
            Leaf::Uuid => code! { try deserializeUuid(deserializer: deserializer) },
        };
    }
    match format {
        Format::TypeName(name) => {
            let ty = Code::raw(name.format(|ns| heck::AsUpperCamelCase(ns).to_string(), "."));
            code! { try $ty.deserialize(deserializer: deserializer) }
        }
        Format::Option(inner) | Format::Seq(inner) | Format::Set(inner) => {
            let function = Code::raw(match format {
                Format::Option(_) => "deserializeOption",
                Format::Seq(_) => "deserializeArray",
                _ => "deserializeSet",
            });
            let read_item = deserialize_expr(inner);
            code! {
                try $function(deserializer: deserializer) { deserializer in
                    $read_item
                }
            }
        }
        Format::Map { key, value } => {
            let read_key = deserialize_statements("key", key);
            let read_value = deserialize_statements("value", value);
            code! {
                try deserializeMap(deserializer: deserializer) { deserializer in
                    $read_key
                    $read_value
                    return (key, value)
                }
            }
        }
        Format::Tuple(formats) if formats.len() == 1 => deserialize_expr(&formats[0]),
        Format::Tuple(formats) => {
            let (read_elements, elements) = deserialize_elements("field", formats);
            code! {
                $read_elements
                return ($(elements ", "))
            }
        }
        Format::TupleArray { content, size } => {
            let size = Code::raw(size.to_string());
            let read_item = deserialize_expr(content);
            code! {
                try deserializeTupleArray(deserializer: deserializer, size: $size) { deserializer in
                    $read_item
                }
            }
        }
        _ => unreachable!("leaf formats are handled above"),
    }
}

#[cfg(test)]
#[path = "swift_tests.rs"]
mod tests;
