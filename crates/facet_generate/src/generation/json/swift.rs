//! `EmitterPlugin<Swift>` implementation for the [`JsonPlugin`].
//!
//! Generated types conform to `Codable` and are encoded with Foundation's
//! `JSONEncoder` / `JSONDecoder`, in the shape `serde_json` gives the same Rust
//! types — so JSON written on either side reads on the other.
//!
//! # What this plugin handles
//!
//! | Extension point | What it provides |
//! |---|---|
//! | `imports` | `import Serde` |
//! | `module_helpers` | the adapter of a `char`, which checks it is one Unicode scalar value |
//! | `type_conformances` | `Codable` |
//! | `has_type_body` | Always `true` |
//! | `type_body` | `CodingKeys`, hand-written `init(from:)` / `encode(to:)` where synthesis would not match, and `jsonSerialize` / `jsonDeserialize` wrappers |
//! | `runtime_files` | `Int128` / `UInt128` / `Indirect` from the Serde runtime, and `JsonCoding.swift` |
//!
//! # Wire format
//!
//! The wire format is `serde_json`'s for the reflected Rust types:
//!
//! | Rust | JSON |
//! |---|---|
//! | struct with named fields | object keyed by the field's (renamed) Rust name |
//! | unit struct, `()` | `null` |
//! | newtype struct | the inner value |
//! | tuple struct, tuple | array |
//! | `Option<T>` | `null` or the value (a missing key reads as `null`) |
//! | `Vec<T>`, `[T; N]`, sets, bytes | array |
//! | map | object, with integer and boolean keys written as strings |
//! | `char`, `Uuid` | string (a `Uuid` hyphenated and lowercase) |
//! | 128-bit integer | number, written and read exactly |
//! | enum | externally tagged — `"Unit"`, `{"NewType": …}`, `{"Tuple": […]}`, `{"Struct": {…}}` — or internally / adjacently tagged per `#[facet(tag, content)]` |
//!
//! # Synthesized and hand-written coding
//!
//! A struct with named fields gets explicit `CodingKeys` mapping each property
//! to its wire name. When every field's Swift type already encodes and
//! decodes the way Rust does, Swift synthesizes `init(from:)` and
//! `encode(to:)` from those keys. Otherwise — an optional field (synthesis
//! omits a `nil` key, Rust writes `null`), a tuple, a fixed-size array (Swift
//! reads an array of any length), `()`, `char`, `Uuid`, a map with non-string
//! keys, or an `@Indirect` field — both are written out. Unit, newtype and
//! tuple structs and every enum always get hand-written coding, since Swift's
//! own shapes for them differ from Rust's.

use std::collections::BTreeMap;
use std::io;

use heck::{ToLowerCamelCase as _, ToUpperCamelCase as _};

use crate::generation::{
    CodeGeneratorConfig, Feature,
    code::{Code, code},
    indent::{self, IndentWrite},
    naming::qualify_helper,
    plugin::{EmitContext, EmitterPlugin, RuntimeFile},
    shape::Shape,
    swift::{Swift, code, field_name, naming, render_type, string_literal},
};
use crate::reflection::format::{ContainerFormat, EnumTagging, Format, Named, VariantFormat};

use super::JsonPlugin;

// ---------------------------------------------------------------------------
// EmitterPlugin implementation
// ---------------------------------------------------------------------------

impl EmitterPlugin<Swift> for JsonPlugin {
    /// The parts of the Serde runtime the generated types use (`Int128`,
    /// `UInt128`, and the `@Indirect` property wrapper), and the JSON helpers.
    fn runtime_files(&self) -> Vec<RuntimeFile> {
        [
            (
                "Indirect.swift",
                &include_bytes!("../../../runtime/swift/Sources/Serde/Indirect.swift")[..],
            ),
            (
                "Int128.swift",
                &include_bytes!("../../../runtime/swift/Sources/Serde/Int128.swift")[..],
            ),
            (
                "UInt128.swift",
                &include_bytes!("../../../runtime/swift/Sources/Serde/UInt128.swift")[..],
            ),
            (
                "JsonCoding.swift",
                &include_bytes!("../../../runtime/swift-json/Sources/Serde/JsonCoding.swift")[..],
            ),
        ]
        .into_iter()
        .map(|(name, contents)| RuntimeFile {
            relative_path: format!("Sources/Serde/{name}"),
            contents: contents.to_vec(),
        })
        .collect()
    }

    fn imports(&self, _config: &CodeGeneratorConfig) -> Vec<String> {
        vec!["Serde".to_string()]
    }

    /// Emits the `char` adapter when `Feature::Char` is active.
    fn module_helpers(
        &self,
        w: &mut dyn IndentWrite,
        config: &CodeGeneratorConfig,
    ) -> io::Result<()> {
        if config.has_feature(Feature::Char) {
            writeln!(w)?;
            write!(
                w,
                "{}",
                qualify_helper(FEATURE_CHAR, naming::QUALIFIED, |name| {
                    naming::shadows(name, config)
                })
            )?;
        }
        Ok(())
    }

    fn type_conformances(&self, ctx: &EmitContext) -> Vec<String> {
        vec![naming::builtin("Codable", ctx.config).into_owned()]
    }

    fn has_type_body(&self, _ctx: &EmitContext) -> bool {
        true
    }

    fn type_body(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        let names = Names::new(ctx.config);
        let coding = match ctx.container.format {
            ContainerFormat::UnitStruct(_) => unit_struct(&names),
            ContainerFormat::NewTypeStruct(format, _) => newtype_struct(format, &names)?,
            ContainerFormat::TupleStruct(formats, _) => tuple_struct(ctx.name(), formats, &names)?,
            ContainerFormat::Struct(fields, _) => struct_(ctx, fields, &names)?,
            ContainerFormat::Enum(variants, tagging, _) => {
                enum_(ctx.name(), variants, tagging, &names)?
            }
        };
        // A blank line comes after the coding members, if there are any.
        let coding = coding.with_suffix("\n");
        let wrappers = wrappers(ctx.name(), &names);

        // The body starts with a blank line, which comes after the initializer
        // or the cases.
        code! {

            $coding
            $wrappers
        }
        .write(w)
    }
}

// ---------------------------------------------------------------------------
// Names
// ---------------------------------------------------------------------------

/// The spellings of the standard-library names the generated code uses,
/// qualified where the module shadows them.
struct Names<'a> {
    config: &'a CodeGeneratorConfig,
    coding_key: Code,
    decoder: Code,
    decoding_error: Code,
    encoder: Code,
    encoding_error: Code,
    string: Code,
}

impl<'a> Names<'a> {
    fn new(config: &'a CodeGeneratorConfig) -> Self {
        let builtin = |name| Code::raw(naming::builtin(name, config));
        Self {
            config,
            coding_key: builtin("CodingKey"),
            decoder: builtin("Decoder"),
            decoding_error: builtin("DecodingError"),
            encoder: builtin("Encoder"),
            encoding_error: builtin("EncodingError"),
            string: builtin("String"),
        }
    }

    fn render(&self, format: &Format) -> String {
        render_type(format, self.config)
    }
}

/// The adapter of a `char`, emitted once per module that has one.
///
/// A Swift `Character` is a grapheme cluster, wider than a Rust `char`, which
/// is one Unicode scalar value, and `serde_json` rejects a string holding
/// anything else. The runtime's `Serde.JsonChar` counts grapheme clusters, so
/// it reads `e` and a combining accent, and writes any `Character`. This one
/// rejects both, and is generated rather than in the runtime so that an
/// external serde package needs nothing new. It's nested in an extension of
/// `Serde.JsonChar`, privately to the file, so no generated type can clash
/// with it.
const FEATURE_CHAR: &str = r#"extension Serde.JsonChar {
    fileprivate struct Scalar: Codable {
        var value: Character

        init(_ value: Character) {
            self.value = value
        }

        init(from decoder: Decoder) throws {
            let container = try decoder.singleValueContainer()
            let string = try container.decode(String.self)
            guard string.unicodeScalars.count == 1, let value = string.first else {
                throw DecodingError.dataCorruptedError(
                    in: container,
                    debugDescription: "Expected a single Unicode scalar value, found \"\(string)\""
                )
            }
            self.value = value
        }

        func encode(to encoder: Encoder) throws {
            guard value.unicodeScalars.count == 1 else {
                throw EncodingError.invalidValue(
                    value,
                    .init(codingPath: encoder.codingPath, debugDescription: "A char must be exactly one Unicode scalar value")
                )
            }
            var container = encoder.singleValueContainer()
            try container.encode(String(value))
        }
    }
}
"#;

/// The key type of objects whose keys are computed at run time.
const JSON_KEY: &str = "Serde.JsonKey";

/// `Serde.JsonKey("…")`, the key spelled `name`.
fn json_key(name: &str) -> Code {
    let name = literal(name);
    code! { Serde.JsonKey($name) }
}

/// The Swift string literal for `text`, from [`string_literal`].
fn literal(text: &str) -> Code {
    Code::raw(string_literal(text))
}

// ---------------------------------------------------------------------------
// Value classification
// ---------------------------------------------------------------------------

/// Whether a value of this format encodes, through its Swift type's own
/// `Codable` conformance, exactly the way `serde_json` encodes the Rust value.
///
/// `serde_json` writes every tuple as an array. Swift declares a one-element
/// tuple `(T,)` as `T`, which encodes as the element alone, so no tuple is
/// native.
fn is_native(format: &Format) -> bool {
    match format {
        Format::Unit | Format::Char | Format::Uuid | Format::Tuple(_) => false,
        Format::Option(inner)
        | Format::Seq(inner)
        | Format::Set(inner)
        | Format::TupleArray { content: inner, .. } => is_native(inner),
        Format::Map { key, value } => matches!(**key, Format::Str) && is_native(value),
        _ => true,
    }
}

/// Whether a value of this format also decodes, through its Swift type's own
/// `Codable` conformance, the way `serde_json` decodes the Rust value. Swift
/// reads a fixed-size array as an array of any length, so a format that holds
/// one does not.
fn decodes_natively(format: &Format) -> bool {
    match format {
        Format::TupleArray { .. } => false,
        Format::Option(inner) | Format::Seq(inner) | Format::Set(inner) => decodes_natively(inner),
        Format::Map { value, .. } => is_native(format) && decodes_natively(value),
        _ => is_native(format),
    }
}

/// The runtime adapter a leaf value Swift cannot encode the Rust way is
/// wrapped in, if the format is one.
const fn adapter(format: &Format) -> Option<&'static str> {
    match format {
        Format::Unit => Some("Serde.JsonUnit"),
        Format::Char => Some("Serde.JsonChar.Scalar"),
        Format::Uuid => Some("Serde.JsonUuid"),
        _ => None,
    }
}

/// `expr` wrapped in its format's adapter.
fn adapt(format: &Format, adapter: &str, expr: &str) -> String {
    if matches!(format, Format::Unit) {
        format!("{adapter}()")
    } else {
        format!("{adapter}({expr})")
    }
}

/// The single element of a one-element tuple, which Swift declares as the
/// element itself. This is for questions about the Swift type only:
/// `serde_json` writes a one-element tuple as an array of one.
fn unwrap_single(format: &Format) -> &Format {
    match format {
        Format::Tuple(formats) if formats.len() == 1 => unwrap_single(&formats[0]),
        format => format,
    }
}

/// How a map key of this format becomes an object key and back.
enum MapKey<'a> {
    /// A string, used as it is.
    Str,
    /// A value whose own coding gives the key (an integer, a boolean, or a
    /// type that encodes as one of those or as a string).
    Coded(String),
    /// A leaf wrapped in a runtime adapter.
    Adapted(&'static str),
    /// A key JSON cannot express.
    Unsupported(&'a Format),
}

fn map_key<'a>(key: &'a Format, names: &Names) -> MapKey<'a> {
    if matches!(key, Format::Str) {
        MapKey::Str
    } else if let Some(adapter) = adapter(key) {
        MapKey::Adapted(adapter)
    } else if is_native(key) {
        MapKey::Coded(names.render(key))
    } else {
        MapKey::Unsupported(key)
    }
}

// ---------------------------------------------------------------------------
// Slots
// ---------------------------------------------------------------------------

/// Where a value is encoded to or decoded from.
#[derive(Clone, Copy)]
enum Slot<'a> {
    /// Under the key `key` of the keyed container `container`.
    Keyed { container: &'a str, key: &'a str },
    /// The next element of the unkeyed container `container`.
    Unkeyed(&'a str),
    /// The whole of the encoder or decoder `coder`.
    Whole(&'a str),
}

impl Slot<'_> {
    /// The expression for an unkeyed container nested in the slot.
    fn nested_unkeyed(self) -> String {
        match self {
            Slot::Keyed { container, key } => {
                format!("{container}.nestedUnkeyedContainer(forKey: {key})")
            }
            Slot::Unkeyed(container) => format!("{container}.nestedUnkeyedContainer()"),
            Slot::Whole(coder) => format!("{coder}.unkeyedContainer()"),
        }
    }

    /// The expression for a container keyed by `keys` nested in the slot.
    fn nested_keyed(self, keys: &str) -> String {
        match self {
            Slot::Keyed { container, key } => {
                format!("{container}.nestedContainer(keyedBy: {keys}.self, forKey: {key})")
            }
            Slot::Unkeyed(container) => {
                format!("{container}.nestedContainer(keyedBy: {keys}.self)")
            }
            Slot::Whole(coder) => format!("{coder}.container(keyedBy: {keys}.self)"),
        }
    }

    /// The coding path at the slot, for error messages.
    fn coding_path(self) -> String {
        match self {
            Slot::Keyed { container, .. } | Slot::Unkeyed(container) => {
                format!("{container}.codingPath")
            }
            Slot::Whole(coder) => format!("{coder}.codingPath"),
        }
    }
}

// ---------------------------------------------------------------------------
// Encoding
// ---------------------------------------------------------------------------

/// Writes statements encoding `expr`, a value of `format`, into `slot`.
///
/// `depth` numbers the locals, so that nested values don't shadow each other.
fn write_encode(
    w: &mut dyn IndentWrite,
    format: &Format,
    expr: &str,
    slot: Slot,
    depth: usize,
    names: &Names,
) -> io::Result<()> {
    if is_native(format) {
        return write_encode_value(w, expr, slot, depth);
    }
    if let Some(adapter) = adapter(format) {
        return write_encode_value(w, &adapt(format, adapter, expr), slot, depth);
    }
    match format {
        Format::Option(inner) => {
            let value = format!("value{depth}");
            // `()` is written without its value, so don't bind it.
            if matches!(unwrap_single(inner), Format::Unit) {
                write!(w, "if case .some = {expr} ")?;
            } else {
                write!(w, "if let {value} = {expr} ")?;
            }
            indent::expr_block(w, |w| {
                write_encode(w, inner, &value, slot, depth + 1, names)
            })?;
            write!(w, " else ")?;
            indent::block(w, |w| write_encode_nil(w, slot, depth))
        }
        Format::Seq(inner) | Format::Set(inner) | Format::TupleArray { content: inner, .. } => {
            let nested = format!("nested{depth}");
            let item = if matches!(unwrap_single(inner), Format::Unit) {
                "_".to_string()
            } else {
                format!("item{depth}")
            };
            write!(w, "do ")?;
            indent::block(w, |w| {
                writeln!(w, "var {nested} = {}", slot.nested_unkeyed())?;
                write!(w, "for {item} in {expr} ")?;
                indent::block(w, |w| {
                    write_encode(w, inner, &item, Slot::Unkeyed(&nested), depth + 1, names)
                })
            })
        }
        Format::Tuple(formats) => {
            let nested = format!("nested{depth}");
            write!(w, "do ")?;
            indent::block(w, |w| {
                writeln!(w, "var {nested} = {}", slot.nested_unkeyed())?;
                for (i, format) in formats.iter().enumerate() {
                    // Swift declares a one-element tuple as its element.
                    let element = if formats.len() == 1 {
                        expr.to_string()
                    } else {
                        format!("{expr}.{i}")
                    };
                    write_encode(
                        w,
                        format,
                        &element,
                        Slot::Unkeyed(&nested),
                        depth + 1,
                        names,
                    )?;
                }
                Ok(())
            })
        }
        Format::Map { .. } => write_map_encode(w, format, expr, slot, depth, names),
        _ => unreachable!("native and adapted formats are handled above"),
    }
}

/// Writes statements encoding `expr`, a value of the map `format`, into
/// `slot` as an object.
fn write_map_encode(
    w: &mut dyn IndentWrite,
    format: &Format,
    expr: &str,
    slot: Slot,
    depth: usize,
    names: &Names,
) -> io::Result<()> {
    let Format::Map { key, value } = format else {
        unreachable!("only a map is encoded as a map")
    };
    let map_key = map_key(key, names);
    if let MapKey::Unsupported(key) = map_key {
        return writeln!(
            w,
            "throw {}.invalidValue({expr}, .init(codingPath: {}, debugDescription: {}))",
            names.encoding_error.as_str(),
            slot.coding_path(),
            string_literal(&format!(
                "A JSON object key cannot be a {}",
                names.render(key)
            )),
        );
    }
    let nested = format!("nested{depth}");
    let key_var = format!("key{depth}");
    let value_var = if matches!(unwrap_single(value), Format::Unit) {
        "_".to_string()
    } else {
        format!("value{depth}")
    };
    write!(w, "do ")?;
    indent::block(w, |w| {
        writeln!(w, "var {nested} = {}", slot.nested_keyed(JSON_KEY))?;
        write!(w, "for ({key_var}, {value_var}) in {expr} ")?;
        indent::block(w, |w| {
            let key_expr = match map_key {
                MapKey::Str => format!("{JSON_KEY}({key_var})"),
                MapKey::Coded(_) => {
                    format!("{JSON_KEY}(try Serde.jsonMapKey({key_var}))")
                }
                MapKey::Adapted(adapter) => format!(
                    "{JSON_KEY}(try Serde.jsonMapKey({}))",
                    adapt(key, adapter, &key_var)
                ),
                MapKey::Unsupported(_) => unreachable!("handled above"),
            };
            let object_key = format!("objectKey{depth}");
            writeln!(w, "let {object_key} = {key_expr}")?;
            write_encode(
                w,
                value,
                &value_var,
                Slot::Keyed {
                    container: &nested,
                    key: &object_key,
                },
                depth + 1,
                names,
            )
        })
    })
}

/// Writes a statement encoding the `Encodable` value `expr` into `slot`.
fn write_encode_value(
    w: &mut dyn IndentWrite,
    expr: &str,
    slot: Slot,
    depth: usize,
) -> io::Result<()> {
    match slot {
        Slot::Keyed { container, key } => {
            writeln!(w, "try {container}.encode({expr}, forKey: {key})")
        }
        Slot::Unkeyed(container) => writeln!(w, "try {container}.encode({expr})"),
        Slot::Whole(coder) => {
            writeln!(w, "var single{depth} = {coder}.singleValueContainer()")?;
            writeln!(w, "try single{depth}.encode({expr})")
        }
    }
}

/// Writes a statement encoding `null` into `slot`.
fn write_encode_nil(w: &mut dyn IndentWrite, slot: Slot, depth: usize) -> io::Result<()> {
    match slot {
        Slot::Keyed { container, key } => writeln!(w, "try {container}.encodeNil(forKey: {key})"),
        Slot::Unkeyed(container) => writeln!(w, "try {container}.encodeNil()"),
        Slot::Whole(coder) => {
            writeln!(w, "var single{depth} = {coder}.singleValueContainer()")?;
            writeln!(w, "try single{depth}.encodeNil()")
        }
    }
}

// ---------------------------------------------------------------------------
// Decoding
// ---------------------------------------------------------------------------

/// Writes an expression decoding a value of `format` from `slot`.
///
/// The expression may span several lines (a closure called in place), and has
/// no trailing newline.
fn write_decode(
    w: &mut dyn IndentWrite,
    format: &Format,
    slot: Slot,
    depth: usize,
    names: &Names,
) -> io::Result<()> {
    if decodes_natively(format) {
        return match (slot, format) {
            (Slot::Keyed { container, key }, Format::Option(inner)) => write!(
                w,
                "try {container}.decodeIfPresent({}.self, forKey: {key})",
                names.render(inner)
            ),
            _ => write_decode_value(w, &names.render(format), slot),
        };
    }
    if let Some(adapter) = adapter(format) {
        write_decode_value(w, adapter, slot)?;
        return write!(w, ".value");
    }

    let ty = names.render(format);
    write_closure(w, &ty, |w| match format {
        Format::Option(inner) => {
            write_decode_nil_guard(w, slot)?;
            write!(w, "return ")?;
            write_decode(w, inner, slot, depth + 1, names)?;
            writeln!(w)
        }
        Format::TupleArray {
            content: inner,
            size,
        } => {
            // Read exactly `size` elements, as Rust does.
            let nested = format!("nested{depth}");
            let result = format!("result{depth}");
            let label = format!("[{}; {size}]", names.render(inner));
            writeln!(w, "var {nested} = try {}", slot.nested_unkeyed())?;
            writeln!(w, "var {result}: {ty} = []")?;
            write!(w, "for _ in 0..<{size} ")?;
            indent::block(w, |w| {
                write_length_check(
                    w,
                    &nested,
                    false,
                    &format!("Too few elements for {label}"),
                    names,
                )?;
                write!(w, "{result}.append(")?;
                write_decode(w, inner, Slot::Unkeyed(&nested), depth + 1, names)?;
                writeln!(w, ")")
            })?;
            write_end_check(w, &nested, &label, names)?;
            writeln!(w, "return {result}")
        }
        Format::Seq(inner) | Format::Set(inner) => {
            let nested = format!("nested{depth}");
            let result = format!("result{depth}");
            let add = if matches!(format, Format::Set(_)) {
                "insert"
            } else {
                "append"
            };
            writeln!(w, "var {nested} = try {}", slot.nested_unkeyed())?;
            writeln!(w, "var {result}: {ty} = []")?;
            write!(w, "while !{nested}.isAtEnd ")?;
            indent::block(w, |w| {
                write!(w, "{result}.{add}(")?;
                write_decode(w, inner, Slot::Unkeyed(&nested), depth + 1, names)?;
                writeln!(w, ")")
            })?;
            writeln!(w, "return {result}")
        }
        Format::Tuple(formats) => {
            let nested = format!("nested{depth}");
            let result = format!("result{depth}");
            writeln!(w, "var {nested} = try {}", slot.nested_unkeyed())?;
            let label = if let [format] = formats.as_slice() {
                // Swift declares a one-element tuple as its element.
                write!(w, "let {result}: {ty} = ")?;
                write_decode(w, format, Slot::Unkeyed(&nested), depth + 1, names)?;
                writeln!(w)?;
                format!("({},)", names.render(format))
            } else {
                writeln!(w, "let {result}: {ty} = (")?;
                indent::indent(w, |w| {
                    for (i, format) in formats.iter().enumerate() {
                        write_decode(w, format, Slot::Unkeyed(&nested), depth + 1, names)?;
                        writeln!(w, "{}", if i + 1 < formats.len() { "," } else { "" })?;
                    }
                    Ok(())
                })?;
                writeln!(w, ")")?;
                ty.clone()
            };
            write_end_check(w, &nested, &label, names)?;
            writeln!(w, "return {result}")
        }
        Format::Map { .. } => write_map_decode(w, format, slot, depth, None, names),
        _ => unreachable!("native and adapted formats are handled above"),
    })
}

/// Writes the statements of a closure that decodes the map `format` from the
/// object at `slot`, and returns it. The entry with the key `skip`, if given,
/// is not read: it is the tag of an internally tagged enum.
fn write_map_decode(
    w: &mut dyn IndentWrite,
    format: &Format,
    slot: Slot,
    depth: usize,
    skip: Option<&str>,
    names: &Names,
) -> io::Result<()> {
    let Format::Map { key, value } = format else {
        unreachable!("only a map is decoded as a map")
    };
    let ty = names.render(format);
    let map_key = map_key(key, names);
    if let MapKey::Unsupported(key) = map_key {
        return writeln!(
            w,
            "throw {}.dataCorrupted(.init(codingPath: {}, debugDescription: {}))",
            names.decoding_error.as_str(),
            slot.coding_path(),
            string_literal(&format!(
                "A JSON object key cannot be a {}",
                names.render(key)
            )),
        );
    }
    let nested = format!("nested{depth}");
    let result = format!("result{depth}");
    let key_var = format!("key{depth}");
    writeln!(w, "let {nested} = try {}", slot.nested_keyed(JSON_KEY))?;
    writeln!(w, "var {result}: {ty} = [:]")?;
    match skip {
        Some(skip) => write!(
            w,
            "for {key_var} in {nested}.allKeys where {key_var}.stringValue != {} ",
            string_literal(skip)
        )?,
        None => write!(w, "for {key_var} in {nested}.allKeys ")?,
    }
    indent::block(w, |w| {
        let map_key_expr = match map_key {
            MapKey::Str => format!("{key_var}.stringValue"),
            MapKey::Coded(ty) => {
                format!("try Serde.jsonMapKey({key_var}.stringValue, as: {ty}.self)")
            }
            MapKey::Adapted(adapter) => {
                format!("try Serde.jsonMapKey({key_var}.stringValue, as: {adapter}.self).value")
            }
            MapKey::Unsupported(_) => unreachable!("handled above"),
        };
        let map_key_var = format!("mapKey{depth}");
        writeln!(w, "let {map_key_var} = {map_key_expr}")?;
        write!(w, "{result}.updateValue(")?;
        write_decode(
            w,
            value,
            Slot::Keyed {
                container: &nested,
                key: &key_var,
            },
            depth + 1,
            names,
        )?;
        writeln!(w, ", forKey: {map_key_var})")
    })?;
    writeln!(w, "return {result}")
}

/// Writes a statement that returns `nil` from the closure when `slot` holds
/// `null`. A keyed slot also returns `nil` when its key is missing.
fn write_decode_nil_guard(w: &mut dyn IndentWrite, slot: Slot) -> io::Result<()> {
    match slot {
        Slot::Keyed { container, key } => writeln!(
            w,
            "guard {container}.contains({key}), try !{container}.decodeNil(forKey: {key}) else {{ return nil }}"
        ),
        Slot::Unkeyed(container) => writeln!(
            w,
            "guard try !{container}.decodeNil() else {{ return nil }}"
        ),
        Slot::Whole(coder) => writeln!(
            w,
            "guard try !{coder}.singleValueContainer().decodeNil() else {{ return nil }}"
        ),
    }
}

/// Writes an expression decoding a `Decodable` value of type `ty` from `slot`.
fn write_decode_value(w: &mut dyn IndentWrite, ty: &str, slot: Slot) -> io::Result<()> {
    match slot {
        Slot::Keyed { container, key } => {
            write!(w, "try {container}.decode({ty}.self, forKey: {key})")
        }
        Slot::Unkeyed(container) => write!(w, "try {container}.decode({ty}.self)"),
        Slot::Whole(coder) => write!(w, "try {coder}.singleValueContainer().decode({ty}.self)"),
    }
}

/// Writes a guard that the unkeyed container `container` has no more
/// elements. Rust rejects an array that is too long for `label`.
fn write_end_check(
    w: &mut dyn IndentWrite,
    container: &str,
    label: &str,
    names: &Names,
) -> io::Result<()> {
    write_length_check(
        w,
        container,
        true,
        &format!("Too many elements for {label}"),
        names,
    )
}

/// Writes a guard that the unkeyed container `container` is at its end, if
/// `at_end`, or is not at its end. It throws with `message` if not.
fn write_length_check(
    w: &mut dyn IndentWrite,
    container: &str,
    at_end: bool,
    message: &str,
    names: &Names,
) -> io::Result<()> {
    let not = if at_end { "" } else { "!" };
    write!(w, "guard {not}{container}.isAtEnd else ")?;
    indent::block(w, |w| {
        writeln!(
            w,
            "throw {}.dataCorruptedError(in: {container}, debugDescription: {})",
            names.decoding_error.as_str(),
            string_literal(message),
        )
    })
}

/// Writes a closure returning `ty`, called in place, whose body `body` writes.
fn write_closure(
    w: &mut dyn IndentWrite,
    ty: &str,
    body: impl FnOnce(&mut dyn IndentWrite) -> io::Result<()>,
) -> io::Result<()> {
    write!(w, "try ")?;
    indent::lambda(w, &format!("() throws -> {ty} in"), |w| body(w))?;
    write!(w, "()")
}

// ---------------------------------------------------------------------------
// Structs
// ---------------------------------------------------------------------------

/// Rust writes a unit struct as `null`. The reader also accepts `{}`.
///
/// A braced struct with no fields left is an empty `Struct` in the registry,
/// not a unit struct, and is written as `{}`.
fn unit_struct(names: &Names) -> Code {
    code! {
        public init(from decoder: $(names.decoder)) throws {
            if try decoder.singleValueContainer().decodeNil() {
                return
            }
            _ = try decoder.container(keyedBy: Serde.JsonKey.self)
        }

        public func encode(to encoder: $(names.encoder)) throws {
            var container = encoder.singleValueContainer()
            try container.encodeNil()
        }
    }
}

/// Rust writes a newtype struct as the value it wraps.
fn newtype_struct(format: &Format, names: &Names) -> io::Result<Code> {
    let value = Code::from_writer(|w| write_decode(w, format, Slot::Whole("decoder"), 0, names))?;
    let write_value = Code::from_writer(|w| {
        write_encode(w, format, "self.value", Slot::Whole("encoder"), 0, names)
    })?;

    Ok(code! {
        public init(from decoder: $(names.decoder)) throws {
            self.value = $value
        }

        public func encode(to encoder: $(names.encoder)) throws {
            $write_value
        }
    })
}

/// Rust writes a tuple struct as an array.
fn tuple_struct(name: &str, formats: &[Format], names: &Names) -> io::Result<Code> {
    let members = Shape::Tuple(formats).member_refs();
    // With no elements to read or write, the container is never mutated.
    let (read_container, write_container) = if formats.is_empty() {
        (Code::raw("let container"), Code::raw("_"))
    } else {
        (Code::raw("var container"), Code::raw("var container"))
    };
    let read_members = members
        .iter()
        .map(|(member, format)| {
            let property = code::field_name(member);
            let value = Code::from_writer(|w| {
                write_decode(w, format, Slot::Unkeyed("container"), 0, names)
            })?;
            Ok(code! { self.$property = $value })
        })
        .collect::<io::Result<Vec<_>>>()?;
    let end_check = Code::from_writer(|w| write_end_check(w, "container", name, names))?;
    let write_members = Code::from_writer(|w| {
        members.iter().try_for_each(|(member, format)| {
            let value = format!("self.{}", field_name(member));
            write_encode(w, format, &value, Slot::Unkeyed("container"), 0, names)
        })
    })?;

    Ok(code! {
        public init(from decoder: $(names.decoder)) throws {
            $read_container = try decoder.unkeyedContainer()
            $read_members
            $end_check
        }

        public func encode(to encoder: $(names.encoder)) throws {
            $write_container = encoder.unkeyedContainer()
            $write_members
        }
    })
}

/// The `CodingKey` enum `keys`, with a case per field, each raw value the
/// field's wire name.
fn coding_keys(keys: &Code, fields: &[Named<Format>], names: &Names) -> Code {
    let cases: Vec<Code> = fields
        .iter()
        .map(|field| coding_key_case(&code::field_name(&field.name), &field.name))
        .collect();

    code! {
        enum $keys: $(names.string), $(names.coding_key) {
            $cases
        }
    }
}

fn coding_key_case(case: &Code, wire: &str) -> Code {
    if case.as_str().trim_matches('`') == wire {
        code! { case $case }
    } else {
        let wire = literal(wire);
        code! { case $case = $wire }
    }
}

/// A struct with named fields is a JSON object keyed by the fields' wire
/// names.
///
/// `Indirect` is not `Codable`. So if the emitter writes a field with
/// `@Indirect` (see [`EmitContext::is_indirect`]), the struct gets
/// hand-written coding.
fn struct_(ctx: &EmitContext, fields: &[Named<Format>], names: &Names) -> io::Result<Code> {
    if fields.is_empty() {
        // Synthesized coding writes and reads `{}`, as Rust does.
        return Ok(Code::default());
    }
    let coding_keys = coding_keys(&Code::raw("CodingKeys"), fields, names);

    let synthesized = fields.iter().all(|field| {
        decodes_natively(&field.value)
            && !matches!(field.value, Format::Option(_))
            && !ctx.is_indirect(&field.name)
    });
    if synthesized {
        return Ok(coding_keys);
    }

    let read_fields = fields
        .iter()
        .map(|field| {
            let property = code::field_name(&field.name);
            let value = decode_field(field, "container", names)?;
            Ok(code! { self.$property = $value })
        })
        .collect::<io::Result<Vec<_>>>()?;
    let write_fields = encode_fields(fields, "container", names, |i| {
        format!("self.{}", field_name(&fields[i].name))
    })?;

    Ok(code! {
        $coding_keys

        public init(from decoder: $(names.decoder)) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            $read_fields
        }

        public func encode(to encoder: $(names.encoder)) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            $write_fields
        }
    })
}

/// The expression that decodes `field` from the keyed container `container`.
fn decode_field(field: &Named<Format>, container: &str, names: &Names) -> io::Result<Code> {
    let key = &format!(".{}", field_name(&field.name));
    Code::from_writer(|w| write_decode(w, &field.value, Slot::Keyed { container, key }, 0, names))
}

/// The statements that encode `fields` into the keyed container `container`.
/// `value` gives the Swift expression for the field at an index.
fn encode_fields(
    fields: &[Named<Format>],
    container: &str,
    names: &Names,
    value: impl Fn(usize) -> String,
) -> io::Result<Code> {
    Code::from_writer(|w| {
        fields.iter().enumerate().try_for_each(|(i, field)| {
            let key = &format!(".{}", field_name(&field.name));
            let slot = Slot::Keyed { container, key };
            write_encode(w, &field.value, &value(i), slot, 0, names)
        })
    })
}

// ---------------------------------------------------------------------------
// Enums
// ---------------------------------------------------------------------------

/// The name of the `CodingKey` enum holding a struct variant's field keys.
fn variant_keys(variant: &Named<VariantFormat>) -> Code {
    Code::raw(format!("{}CodingKeys", variant.name.to_upper_camel_case()))
}

/// The keys type a struct variant's fields are coded with: its own
/// `CodingKey` enum, or `Serde.JsonKey` when it has no fields (an enum with
/// no cases cannot have a raw type).
fn variant_keys_type(variant: &Named<VariantFormat>, fields: &[Named<Format>]) -> Code {
    if fields.is_empty() {
        Code::raw(JSON_KEY)
    } else {
        variant_keys(variant)
    }
}

/// The local that a variant's `case` pattern binds to the payload at `index`:
/// `payload0`, ….
fn payload(index: usize) -> String {
    format!("payload{index}")
}

/// `.name(let payload0, …)`, the pattern of a `case` that binds every payload
/// (but `()`, which is written without its value).
fn case_pattern(variant: &Named<VariantFormat>) -> Code {
    let name = code::case_name(&variant.name);
    let formats: Vec<&Format> = match &variant.value {
        VariantFormat::Unit => vec![],
        VariantFormat::NewType(format) => vec![format.as_ref()],
        VariantFormat::Tuple(formats) => formats.iter().collect(),
        VariantFormat::Struct(fields) => fields.iter().map(|f| &f.value).collect(),
    };
    let bindings: Vec<Code> = formats
        .iter()
        .enumerate()
        .map(|(i, format)| {
            if matches!(unwrap_single(format), Format::Unit) {
                return Code::raw("_");
            }
            let payload = Code::raw(payload(i));
            code! { let $payload }
        })
        .collect();
    let bindings = code! { $(bindings ", ") }.with_prefix("(").with_suffix(")");

    code! { .$name$bindings }
}

/// The statement `self = .name(…)`, with one of `values` for each payload of
/// `variant`.
fn construct(variant: &Named<VariantFormat>, values: Vec<Code>) -> Code {
    let name = code::case_name(&variant.name);
    // A variant with no members, such as an empty tuple, is a case without
    // associated values.
    if values.is_empty() {
        return code! { self = .$name };
    }
    let arguments = if let VariantFormat::Struct(fields) = &variant.value {
        fields
            .iter()
            .zip(&values)
            .map(|(field, value)| {
                // The argument label is the bare name: Swift warns that a
                // keyword does not need escaping in an argument list.
                let label = Code::raw(field.name.to_lower_camel_case());
                code! { $label: $value }
            })
            .collect()
    } else {
        values
    };

    code! {
        self = .$name(
            $(arguments ",\n")
        )
    }
}

fn enum_(
    name: &str,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    tagging: &EnumTagging,
    names: &Names,
) -> io::Result<Code> {
    let variants: Vec<&Named<VariantFormat>> = variants.values().collect();

    if variants.is_empty() {
        return Ok(empty_enum(name, names));
    }

    let mut keys = vec![];
    // The keys of the variants' names, for externally tagged enums.
    if matches!(tagging, EnumTagging::External) {
        let cases: Vec<Code> = variants
            .iter()
            .map(|variant| coding_key_case(&code::case_name(&variant.name), &variant.name))
            .collect();
        keys.push(code! {
            enum CodingKeys: $(names.string), $(names.coding_key) {
                $cases
            }
        });
    }
    for variant in &variants {
        if let VariantFormat::Struct(fields) = &variant.value
            && !fields.is_empty()
        {
            keys.push(coding_keys(&variant_keys(variant), fields, names));
        }
    }
    // A blank line comes after each enum of keys.
    let keys = code! { $(keys "\n\n") }.with_suffix("\n");
    let coding = match tagging {
        EnumTagging::External => external_enum(name, &variants, names)?,
        EnumTagging::Internal { tag } => internal_enum(name, &variants, tag, names)?,
        EnumTagging::Adjacent { tag, content } => {
            adjacent_enum(name, &variants, tag, content, names)?
        }
    };

    Ok(code! {
        $keys
        $coding
    })
}

/// An enum with no variants has no values to write, and nothing to read.
fn empty_enum(name: &str, names: &Names) -> Code {
    let no_variants = literal(&format!("{name} has no variants"));

    code! {
        public init(from decoder: $(names.decoder)) throws {
            throw $(names.decoding_error).dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: $no_variants))
        }

        public func encode(to encoder: $(names.encoder)) throws {
            switch self {}
        }
    }
}

/// `"Unit"`, `{"NewType": …}`, `{"Tuple": […]}`, `{"Struct": {…}}`.
fn external_enum(
    name: &str,
    variants: &[&Named<VariantFormat>],
    names: &Names,
) -> io::Result<Code> {
    let read_unit = read_external_unit(name, variants, names);
    let expected_one = literal(&format!("Expected exactly one variant of {name}"));
    let (mut decode_cases, mut encode_cases) = (vec![], vec![]);
    for variant in variants {
        let case_name = code::case_name(&variant.name);
        let key = code! { .$case_name };
        let decode = payload_decode(name, variant, &key, names)?;
        decode_cases.push(code! {
            case $key:
                $decode
        });

        let pattern = case_pattern(variant);
        encode_cases.push(if variant.value == VariantFormat::Unit {
            let wire = literal(&variant.name);
            code! {
                case $pattern:
                    var container = encoder.singleValueContainer()
                    try container.encode($wire)
            }
        } else {
            let encode = payload_encode(variant, &key, names)?;
            code! {
                case $pattern:
                    var container = encoder.container(keyedBy: CodingKeys.self)
                    $encode
            }
        });
    }

    Ok(code! {
        public init(from decoder: $(names.decoder)) throws {
            $read_unit
            let container = try decoder.container(keyedBy: CodingKeys.self)
            guard container.allKeys.count == 1, let key = container.allKeys.first else {
                throw $(names.decoding_error).dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: $expected_one))
            }
            switch key {
            $decode_cases
            }
        }

        public func encode(to encoder: $(names.encoder)) throws {
            switch self {
            $encode_cases
            }
        }
    })
}

/// The statement that reads a unit variant of an externally tagged enum, which
/// is written as its name alone. It is empty if the enum has no unit variant.
fn read_external_unit(name: &str, variants: &[&Named<VariantFormat>], names: &Names) -> Code {
    let cases: Vec<Code> = variants
        .iter()
        .filter(|variant| matches!(variant.value, VariantFormat::Unit))
        .map(|variant| {
            let wire = literal(&variant.name);
            let name = code::case_name(&variant.name);
            code! {
                case $wire:
                    self = .$name
            }
        })
        .collect();
    if cases.is_empty() {
        return Code::default();
    }
    let name = Code::raw(name);
    // Swift replaces the `\(name)` in the message.
    let unknown_name = code!(
        r#"throw «names.decoding_error».dataCorruptedError(in: container, debugDescription: "Unknown variant \(name) for «name»")"#
    );

    code! {
        if let container = try? decoder.singleValueContainer(), let name = try? container.decode($(names.string).self) {
            switch name {
            $cases
            default:
                $unknown_name
            }
            return
        }
    }
}

/// The statements that decode a variant's payload from under `key` in the keyed
/// container `container`, and assign the variant to `self`.
/// `name` is the name of the enum, for error messages.
fn payload_decode(
    name: &str,
    variant: &Named<VariantFormat>,
    key: &Code,
    names: &Names,
) -> io::Result<Code> {
    match &variant.value {
        VariantFormat::Unit => Ok(construct(variant, vec![])),
        VariantFormat::NewType(format) => {
            let slot = Slot::Keyed {
                container: "container",
                key: key.as_str(),
            };
            let value = Code::from_writer(|w| write_decode(w, format, slot, 0, names))?;
            Ok(construct(variant, vec![value]))
        }
        VariantFormat::Tuple(formats) => {
            // With no elements to read, the container is never mutated.
            let keyword = Code::raw(if formats.is_empty() { "let" } else { "var" });
            let values = formats
                .iter()
                .map(|format| {
                    Code::from_writer(|w| {
                        write_decode(w, format, Slot::Unkeyed("nested"), 0, names)
                    })
                })
                .collect::<io::Result<_>>()?;
            let construct = construct(variant, values);
            let label = format!("{name}.{}", variant.name);
            let end_check = Code::from_writer(|w| write_end_check(w, "nested", &label, names))?;

            Ok(code! {
                $keyword nested = try container.nestedUnkeyedContainer(forKey: $key)
                $construct
                $end_check
            })
        }
        VariantFormat::Struct(fields) => {
            let keys = variant_keys_type(variant, fields);
            let nested = if fields.is_empty() { "_" } else { "let nested" };
            let nested = Code::raw(nested);
            let construct = construct_struct_variant(variant, fields, names)?;

            Ok(code! {
                $nested = try container.nestedContainer(keyedBy: $keys.self, forKey: $key)
                $construct
            })
        }
    }
}

/// The statement `self = .name(field: …, …)`, with each field decoded from the
/// keyed container `nested`.
fn construct_struct_variant(
    variant: &Named<VariantFormat>,
    fields: &[Named<Format>],
    names: &Names,
) -> io::Result<Code> {
    let values = fields
        .iter()
        .map(|field| decode_field(field, "nested", names))
        .collect::<io::Result<_>>()?;
    Ok(construct(variant, values))
}

/// The statements that encode a (non-unit) variant's bound payloads under `key`
/// in the keyed container `container`. It is empty for a unit variant.
fn payload_encode(variant: &Named<VariantFormat>, key: &Code, names: &Names) -> io::Result<Code> {
    match &variant.value {
        VariantFormat::Unit => Ok(Code::default()),
        VariantFormat::NewType(format) => {
            let slot = Slot::Keyed {
                container: "container",
                key: key.as_str(),
            };
            Code::from_writer(|w| write_encode(w, format, &payload(0), slot, 0, names))
        }
        VariantFormat::Tuple(formats) => {
            let nested = if formats.is_empty() {
                "_"
            } else {
                "var nested"
            };
            let nested = Code::raw(nested);
            let encode = Code::from_writer(|w| {
                formats.iter().enumerate().try_for_each(|(i, format)| {
                    write_encode(w, format, &payload(i), Slot::Unkeyed("nested"), 0, names)
                })
            })?;

            Ok(code! {
                $nested = container.nestedUnkeyedContainer(forKey: $key)
                $encode
            })
        }
        VariantFormat::Struct(fields) => {
            let keys = variant_keys_type(variant, fields);
            let nested = if fields.is_empty() { "_" } else { "var nested" };
            let nested = Code::raw(nested);
            let encode = encode_fields(fields, "nested", names, payload)?;

            Ok(code! {
                $nested = container.nestedContainer(keyedBy: $keys.self, forKey: $key)
                $encode
            })
        }
    }
}

/// The statement that throws for a decoded tag that is not a variant of the
/// enum `name`. The tag is read from `container` under `tag_key`. Swift
/// replaces the `\(tag)` in the message.
fn unknown_tag(name: &str, tag_key: &Code, container: &str, names: &Names) -> Code {
    let name = Code::raw(name);
    let container = Code::raw(container);
    code!(
        r#"throw «names.decoding_error».dataCorruptedError(forKey: «tag_key», in: «container», debugDescription: "Unknown variant \(tag) for «name»")"#
    )
}

/// Whether a newtype variant's payload can share an internally tagged object
/// with the tag: Rust accepts only a payload written as an object, or `()`,
/// which it writes as nothing in the object. The config tells which named
/// types are written as objects.
fn is_object_like(format: &Format, names: &Names) -> bool {
    match format {
        Format::Map { .. } | Format::Unit => true,
        Format::TypeName(name) => names.config.is_written_as_object(name),
        _ => false,
    }
}

/// The number of newtype structs in the chain from `format` to `()`: 0 for
/// `()` itself. `None` if `format` is not `()` or a newtype struct that wraps
/// `()` directly or through a chain of newtype structs.
fn unit_newtypes(format: &Format, names: &Names) -> Option<usize> {
    match format {
        Format::Unit => Some(0),
        Format::TypeName(name) => names.config.unit_newtypes(name),
        _ => None,
    }
}

/// `{"tag": "Name", …fields}` — `#[facet(tag = "…")]`.
fn internal_enum(
    name: &str,
    variants: &[&Named<VariantFormat>],
    tag: &str,
    names: &Names,
) -> io::Result<Code> {
    let tag_key = json_key(tag);
    let (mut decode_cases, mut encode_cases) = (vec![], vec![]);
    for variant in variants {
        let wire = literal(&variant.name);
        let decode = internal_variant_decode(name, variant, tag, &tag_key, names)?;
        decode_cases.push(code! {
            case $wire:
                $decode
        });

        let encode_case = if is_unsupported_internal(variant, names) {
            let case_name = code::case_name(&variant.name);
            let message = literal(&unsupported_internal(name, &variant.name));
            code! {
                case .$case_name:
                    throw $(names.encoding_error).invalidValue(self, .init(codingPath: encoder.codingPath, debugDescription: $message))
            }
        } else {
            let pattern = case_pattern(variant);
            let encode = internal_payload_encode(variant, names)?;
            code! {
                case $pattern:
                    var tagContainer = encoder.container(keyedBy: Serde.JsonKey.self)
                    try tagContainer.encode($wire, forKey: $tag_key)
                    $encode
            }
        };
        encode_cases.push(encode_case);
    }
    let unknown_tag = unknown_tag(name, &tag_key, "tagContainer", names);

    Ok(code! {
        public init(from decoder: $(names.decoder)) throws {
            let tagContainer = try decoder.container(keyedBy: Serde.JsonKey.self)
            let tag = try tagContainer.decode($(names.string).self, forKey: $tag_key)
            switch tag {
            $decode_cases
            default:
                $unknown_tag
            }
        }

        public func encode(to encoder: $(names.encoder)) throws {
            switch self {
            $encode_cases
            }
        }
    })
}

/// Whether Rust can't write `variant` with an internal tag, because its payload
/// is not written as an object. The generated code throws for such a variant.
fn is_unsupported_internal(variant: &Named<VariantFormat>, names: &Names) -> bool {
    match &variant.value {
        VariantFormat::NewType(format) => !is_object_like(format, names),
        VariantFormat::Tuple(_) => true,
        VariantFormat::Unit | VariantFormat::Struct(_) => false,
    }
}

fn unsupported_internal(name: &str, variant: &str) -> String {
    format!("{name}.{variant} cannot be internally tagged: its payload is not written as an object")
}

/// The statements that decode an internally tagged variant from `decoder`, and
/// assign the variant to `self`. The tag `tag` is already read from
/// `tagContainer` under `tag_key`. `name` is the name of the enum, for error
/// messages.
fn internal_variant_decode(
    name: &str,
    variant: &Named<VariantFormat>,
    tag: &str,
    tag_key: &Code,
    names: &Names,
) -> io::Result<Code> {
    Ok(match &variant.value {
        VariantFormat::Unit => construct(variant, vec![]),
        // Rust writes `()`, and a newtype struct over `()`, as nothing in the
        // object, and reads it only from an object that holds the tag alone.
        VariantFormat::NewType(format) if unit_newtypes(format, names).is_some() => {
            let newtypes = unit_newtypes(format, names).unwrap_or_default();
            let message = literal(&format!(
                "{name}.{} holds (): its object must hold only the tag",
                variant.name
            ));
            let value = Code::raw(format!(
                "{}(){}",
                ".init(value: ".repeat(newtypes),
                ")".repeat(newtypes)
            ));
            let construct = construct(variant, vec![value]);
            code! {
                guard tagContainer.allKeys.count == 1 else {
                    throw $(names.decoding_error).dataCorruptedError(forKey: $tag_key, in: tagContainer, debugDescription: $message)
                }
                $construct
            }
        }
        // The tag is not an entry of a map payload.
        VariantFormat::NewType(format) if matches!(**format, Format::Map { .. }) => {
            let value = Code::from_writer(|w| {
                write_closure(w, &names.render(format), |w| {
                    write_map_decode(w, format, Slot::Whole("decoder"), 0, Some(tag), names)
                })
            })?;
            construct(variant, vec![value])
        }
        // The tag is not a field or an entry of a named payload.
        VariantFormat::NewType(format) if is_object_like(format, names) => {
            let ty = Code::raw(names.render(format));
            let tag = literal(tag);
            let value = code! { try $ty(from: Serde.jsonUntagged(decoder, tag: $tag)) };
            construct(variant, vec![value])
        }
        VariantFormat::NewType(_) | VariantFormat::Tuple(_) => {
            let message = literal(&unsupported_internal(name, &variant.name));
            code! {
                throw $(names.decoding_error).dataCorruptedError(forKey: $tag_key, in: tagContainer, debugDescription: $message)
            }
        }
        VariantFormat::Struct(fields) if fields.is_empty() => construct(variant, vec![]),
        VariantFormat::Struct(fields) => {
            let keys = variant_keys(variant);
            let construct = construct_struct_variant(variant, fields, names)?;
            code! {
                let nested = try decoder.container(keyedBy: $keys.self)
                $construct
            }
        }
    })
}

/// The statements that encode the bound payloads of an internally tagged
/// variant into `encoder`, in the object that holds the tag. It is empty for a
/// variant that has no payload.
fn internal_payload_encode(variant: &Named<VariantFormat>, names: &Names) -> io::Result<Code> {
    match &variant.value {
        VariantFormat::NewType(format) => internal_newtype_encode(format, names),
        VariantFormat::Struct(fields) if !fields.is_empty() => {
            let keys = variant_keys(variant);
            let encode = encode_fields(fields, "nested", names, payload)?;
            Ok(code! {
                var nested = encoder.container(keyedBy: $keys.self)
                $encode
            })
        }
        _ => Ok(Code::default()),
    }
}

/// The statements that encode the payload `payload0` of an internally tagged
/// newtype variant into the object that holds the tag, in `tagContainer`. The
/// payload's fields join the tag in its object.
///
/// An externally tagged enum writes a unit variant as its name alone, which
/// cannot join the object. So in the object, `serde` writes the unit variant as
/// `{"Name":null}`, and the code here writes that key itself. The code does the
/// same for a newtype struct that wraps such an enum.
fn internal_newtype_encode(format: &Format, names: &Names) -> io::Result<Code> {
    // Rust writes `()` as nothing in the object.
    if matches!(format, Format::Unit) {
        return Ok(Code::default());
    }
    let units = match format {
        Format::TypeName(name) => names.config.external_unit_variants(name),
        _ => None,
    };
    if let Some(units) = units {
        // A newtype struct holds the enum in its `value` property.
        let value = Code::raw(format!("payload0{}", ".value".repeat(units.newtypes)));
        let cases: Vec<Code> = units
            .names
            .iter()
            .map(|unit| {
                let name = code::case_name(unit);
                let key = json_key(unit);
                code! {
                    case .$name:
                        try tagContainer.encodeNil(forKey: $key)
                }
            })
            .collect();
        let default = (!units.all_unit).then(|| {
            code! {
                default:
                    try payload0.encode(to: encoder)
            }
        });
        return Ok(code! {
            switch $value {
            $cases
            $default
            }
        });
    }
    if is_native(format) {
        return Ok(code! { try payload0.encode(to: encoder) });
    }
    Code::from_writer(|w| write_encode(w, format, &payload(0), Slot::Whole("encoder"), 0, names))
}

/// `{"tag": "Name", "content": …}` — `#[facet(tag = "…", content = "…")]`.
fn adjacent_enum(
    name: &str,
    variants: &[&Named<VariantFormat>],
    tag: &str,
    content: &str,
    names: &Names,
) -> io::Result<Code> {
    let tag_key = json_key(tag);
    let content_key = json_key(content);
    let (mut decode_cases, mut encode_cases) = (vec![], vec![]);
    for variant in variants {
        let wire = literal(&variant.name);
        let decode = payload_decode(name, variant, &content_key, names)?;
        decode_cases.push(code! {
            case $wire:
                $decode
        });

        let pattern = case_pattern(variant);
        let encode = payload_encode(variant, &content_key, names)?;
        encode_cases.push(code! {
            case $pattern:
                var container = encoder.container(keyedBy: Serde.JsonKey.self)
                try container.encode($wire, forKey: $tag_key)
                $encode
        });
    }
    let unknown_tag = unknown_tag(name, &tag_key, "container", names);

    Ok(code! {
        public init(from decoder: $(names.decoder)) throws {
            let container = try decoder.container(keyedBy: Serde.JsonKey.self)
            let tag = try container.decode($(names.string).self, forKey: $tag_key)
            switch tag {
            $decode_cases
            default:
                $unknown_tag
            }
        }

        public func encode(to encoder: $(names.encoder)) throws {
            switch self {
            $encode_cases
            }
        }
    })
}

// ---------------------------------------------------------------------------
// Serialization wrappers
// ---------------------------------------------------------------------------

fn wrappers(name: &str, names: &Names) -> Code {
    let name = Code::raw(name);
    let byte = Code::raw(naming::builtin("UInt8", names.config));

    code! {
        public func jsonSerialize() throws -> [$byte] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [$byte]) throws -> $name {
            return try Serde.jsonDeserialize($name.self, from: input)
        }
    }
}

#[cfg(test)]
#[path = "swift_tests.rs"]
mod tests;
