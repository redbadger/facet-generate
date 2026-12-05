//! `EmitterPlugin<TypeScript>` implementation for the [`BincodePlugin`].
//!
//! Provides feature helper snippets and full type-body generation
//! (serialize / deserialize methods) for TypeScript Bincode code generation.
//!
//! # What this plugin handles
//!
//! | Extension point | What it provides |
//! |---|---|
//! | `module_helpers` | Feature helper snippets (`ArrayOfT`, `SetOfT`, …) |
//! | `has_type_body` | Always `true` |
//! | `type_body` | `serialize` / `deserialize` methods for structs and enums |
//! | `after_type` | `serialize{Enum}` / `deserialize{Enum}` beside an enum |
//! | `module_declarations` | those two functions of each enum, which the TypeScript check compares with the other names of the module |
//!
//! # TypeScript serialize/deserialize pattern
//!
//! Each type is written and read through the runtime's `Serializer` /
//! `Deserializer` interfaces, field by field in declaration order and an enum
//! variant by its index, as bincode lays them out.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use heck::ToUpperCamelCase;

use crate::generation::{
    CodeGeneratorConfig, Feature, SERDE_NAMESPACE,
    indent::{IndentWrite, Newlines, with_block},
    naming::qualify_helper,
    plugin::{EmitContext, EmitterPlugin, RuntimeFile},
    typescript::{TypeScript, naming, param_name, render_type, tag_field_name},
};
use crate::reflection::format::{ContainerFormat, EnumTagging, Format, Named, VariantFormat};

use super::{BincodePlugin, wire_indexes};

/// Rewrite the builtin type names in a module-level helper snippet to their
/// `globalThis` form where the generated module shadows them.
fn qualified<'a>(src: &'a str, config: &CodeGeneratorConfig) -> std::borrow::Cow<'a, str> {
    qualify_helper(src, naming::QUALIFIED, |name| naming::shadows(name, config))
}

// ---------------------------------------------------------------------------
// Inlined feature helper snippets
// ---------------------------------------------------------------------------

const FEATURE_LIST_OF_T: &str = r"function serializeArray<T>(
    value: T[],
    serializer: Serializer,
    serializeElement: (item: T, serializer: Serializer) => void,
): void {
    serializer.serializeLen(value.length);
    value.forEach((item) => {
        serializeElement(item, serializer);
    });
}

function deserializeArray<T>(
    deserializer: Deserializer,
    deserializeElement: (deserializer: Deserializer) => T,
): T[] {
    const length = deserializer.deserializeLen();
    const list: T[] = [];
    for (let i = 0; i < length; i++) {
        list.push(deserializeElement(deserializer));
    }
    return list;
}
";

const FEATURE_SET_OF_T: &str = r"function serializeSet<T>(
    value: T[],
    serializer: Serializer,
    serializeElement: (item: T, serializer: Serializer) => void,
): void {
    serializer.serializeLen(value.length);
    value.forEach((item) => {
        serializeElement(item, serializer);
    });
}

function deserializeSet<T>(
    deserializer: Deserializer,
    deserializeElement: (deserializer: Deserializer) => T,
): T[] {
    const length = deserializer.deserializeLen();
    const list: T[] = [];
    for (let i = 0; i < length; i++) {
        list.push(deserializeElement(deserializer));
    }
    return list;
}
";

const FEATURE_MAP_OF_T: &str = r"function serializeMap<K, V>(
    value: Map<K, V>,
    serializer: Serializer,
    serializeEntry: (key: K, value: V, serializer: Serializer) => void,
): void {
    serializer.serializeLen(value.size);
    const offsets: number[] = [];
    for (const [k, v] of value.entries()) {
        offsets.push(serializer.getBufferOffset());
        serializeEntry(k, v, serializer);
    }
    serializer.sortMapEntries(offsets);
}

function deserializeMap<K, V>(
    deserializer: Deserializer,
    deserializeEntry: (deserializer: Deserializer) => [K, V],
): Map<K, V> {
    const length = deserializer.deserializeLen();
    const obj = new Map<K, V>();
    for (let i = 0; i < length; i++) {
        const [key, value] = deserializeEntry(deserializer);
        obj.set(key, value);
    }
    return obj;
}
";

const FEATURE_OPTION_OF_T: &str = r"function serializeOption<T>(
    value: T | null,
    serializer: Serializer,
    serializeElement: (value: T, serializer: Serializer) => void,
): void {
    if (value !== null) {
        serializer.serializeOptionTag(true);
        serializeElement(value, serializer);
    } else {
        serializer.serializeOptionTag(false);
    }
}

function deserializeOption<T>(
    deserializer: Deserializer,
    deserializeElement: (deserializer: Deserializer) => T,
): T | null {
    const tag = deserializer.deserializeOptionTag();
    if (!tag) {
        return null;
    } else {
        return deserializeElement(deserializer);
    }
}
";

const FEATURE_TUPLE_ARRAY: &str = r"function serializeTupleArray<T>(
    value: T[],
    serializer: Serializer,
    serializeElement: (item: T, serializer: Serializer) => void,
): void {
    value.forEach((item) => {
        serializeElement(item, serializer);
    });
}

function deserializeTupleArray<T>(
    deserializer: Deserializer,
    size: number,
    deserializeElement: (deserializer: Deserializer) => T,
): T[] {
    const list: T[] = [];
    for (let i = 0; i < size; i++) {
        list.push(deserializeElement(deserializer));
    }
    return list;
}
";

const FEATURE_UUID: &str = r"const HEX = '0123456789abcdef';

function uuidStringToBytes(value: Uuid): Uint8Array {
    const hex = (value as string).replace(/-/g, '');
    if (hex.length !== 32) {
        throw new Error(`Invalid UUID: ${value}`);
    }
    const bytes = new Uint8Array(16);
    for (let i = 0; i < 16; i++) {
        const hi = HEX.indexOf(hex[i * 2].toLowerCase());
        const lo = HEX.indexOf(hex[i * 2 + 1].toLowerCase());
        if (hi < 0 || lo < 0) {
            throw new Error(`Invalid UUID: ${value}`);
        }
        bytes[i] = (hi << 4) | lo;
    }
    return bytes;
}

function bytesToUuidString(bytes: Uint8Array): Uuid {
    if (bytes.length !== 16) {
        throw new Error(`UUID must be 16 bytes, got ${bytes.length}`);
    }
    let s = '';
    for (let i = 0; i < 16; i++) {
        s += HEX[(bytes[i] >> 4) & 0xf] + HEX[bytes[i] & 0xf];
        if (i === 3 || i === 5 || i === 7 || i === 9) {
            s += '-';
        }
    }
    return s as Uuid;
}

function serializeUuid(value: Uuid, serializer: Serializer): void {
    serializer.serializeBytes(uuidStringToBytes(value));
}

function deserializeUuid(deserializer: Deserializer): Uuid {
    return bytesToUuidString(deserializer.deserializeBytes());
}
";

// Rust's `bincode` writes a `char` as its UTF-8 bytes with no length prefix,
// the first byte giving the length, which these write and read a byte at a
// time through the runtime's `u8` methods, so that an external serde package
// needs nothing new. A string that isn't exactly one Unicode scalar value is
// rejected. No enum's `serialize{Name}` function can be named like them, and
// `globalThis.String` is the global whatever the module declares or imports.
const FEATURE_CHAR: &str = r#"function writeChar(value: string, serializer: Serializer): void {
    const code = value.codePointAt(0);
    if (
        code === undefined ||
        value.length !== (code > 0xffff ? 2 : 1) ||
        (code >= 0xd800 && code <= 0xdfff)
    ) {
        throw new Error("A char must be exactly one Unicode scalar value");
    }
    if (code < 0x80) {
        serializer.serializeU8(code);
    } else if (code < 0x800) {
        serializer.serializeU8(0xc0 | (code >> 6));
        serializer.serializeU8(0x80 | (code & 0x3f));
    } else if (code < 0x10000) {
        serializer.serializeU8(0xe0 | (code >> 12));
        serializer.serializeU8(0x80 | ((code >> 6) & 0x3f));
        serializer.serializeU8(0x80 | (code & 0x3f));
    } else {
        serializer.serializeU8(0xf0 | (code >> 18));
        serializer.serializeU8(0x80 | ((code >> 12) & 0x3f));
        serializer.serializeU8(0x80 | ((code >> 6) & 0x3f));
        serializer.serializeU8(0x80 | (code & 0x3f));
    }
}

function readChar(deserializer: Deserializer): string {
    const first = deserializer.deserializeU8();
    let width: number;
    let code: number;
    if (first <= 0x7f) {
        width = 1;
        code = first;
    } else if (first >= 0xc2 && first <= 0xdf) {
        width = 2;
        code = first & 0x1f;
    } else if (first >= 0xe0 && first <= 0xef) {
        width = 3;
        code = first & 0x0f;
    } else if (first >= 0xf0 && first <= 0xf4) {
        width = 4;
        code = first & 0x07;
    } else {
        throw new Error("Invalid char encoding");
    }
    for (let i = 1; i < width; i++) {
        const byte = deserializer.deserializeU8();
        if ((byte & 0xc0) !== 0x80) {
            throw new Error("Invalid char encoding");
        }
        code = (code << 6) | (byte & 0x3f);
    }
    const shortest = [0, 0, 0x80, 0x800, 0x10000][width];
    if (code < shortest || code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff)) {
        throw new Error("Invalid char encoding");
    }
    return globalThis.String.fromCodePoint(code);
}
"#;

// ---------------------------------------------------------------------------
// EmitterPlugin implementation
// ---------------------------------------------------------------------------

impl EmitterPlugin<TypeScript> for BincodePlugin {
    /// Returns the `import type { Serializer, Deserializer }` statement needed by
    /// the generated serialize/deserialize methods. The import path is resolved
    /// from `config.external_packages`.
    fn imports(&self, config: &CodeGeneratorConfig) -> Vec<String> {
        let import_path = config.external_packages.get(SERDE_NAMESPACE).map_or_else(
            || "./serde".to_string(),
            crate::generation::typescript::import_path,
        );
        vec![format!(
            r#"import type {{ Serializer, Deserializer }} from "{import_path}";"#
        )]
    }

    /// Returns the serde and bincode TypeScript runtime sources to be written
    /// into the output directory alongside the generated code.
    fn runtime_files(&self) -> Vec<RuntimeFile> {
        static SERDE: include_dir::Dir<'static> =
            include_dir::include_dir!("$CARGO_MANIFEST_DIR/runtime/typescript-node/serde");
        static BINCODE: include_dir::Dir<'static> =
            include_dir::include_dir!("$CARGO_MANIFEST_DIR/runtime/typescript-node/bincode");

        let mut files: Vec<RuntimeFile> = SERDE
            .files()
            .map(|f| RuntimeFile {
                relative_path: format!("serde/{}", f.path().display()),
                contents: f.contents().to_vec(),
            })
            .collect();
        files.extend(BINCODE.files().map(|f| RuntimeFile {
            relative_path: format!("bincode/{}", f.path().display()),
            contents: f.contents().to_vec(),
        }));
        files
    }

    fn module_helpers(
        &self,
        w: &mut dyn IndentWrite,
        config: &CodeGeneratorConfig,
    ) -> io::Result<()> {
        for feature in config.features() {
            match feature {
                Feature::ListOfT => {
                    writeln!(w)?;
                    write!(w, "{}", qualified(FEATURE_LIST_OF_T, config))?;
                }
                Feature::OptionOfT => {
                    writeln!(w)?;
                    write!(w, "{}", qualified(FEATURE_OPTION_OF_T, config))?;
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
                Feature::BigInt | Feature::Bytes | Feature::Tuple(_) => {}
            }
        }
        Ok(())
    }

    fn has_type_body(&self, _ctx: &EmitContext) -> bool {
        true
    }

    fn type_body(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        if matches!(ctx.container.format, ContainerFormat::Enum(_, _, _)) {
            // Enums are union types; serialize/deserialize are emitted via after_type
            return Ok(());
        }
        write_struct_type_body(w, ctx.name(), &ctx.fields(), ctx.config)
    }

    /// `serialize{Enum}` and `deserialize{Enum}` for each enum of the module,
    /// which [`after_type`](Self::after_type) writes. The module helpers are
    /// not listed: the TypeScript check reads them from
    /// [`module_helpers`](Self::module_helpers).
    fn module_declarations(&self, config: &CodeGeneratorConfig) -> Vec<String> {
        naming::enum_functions(config, naming::BINCODE_ENUM_FUNCTIONS)
    }

    fn after_type(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        if let ContainerFormat::Enum(variants, tagging, _) = ctx.container.format {
            write_enum_standalone_functions(w, ctx.name(), variants, tagging, ctx.config)?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Type body writers
// ---------------------------------------------------------------------------

/// Emit `serialize` / `deserialize` for a plain struct or newtype.
fn write_struct_type_body(
    w: &mut dyn IndentWrite,
    name: &str,
    fields: &[Named<Format>],
    config: &CodeGeneratorConfig,
) -> io::Result<()> {
    writeln!(w)?;
    write!(w, "public serialize(serializer: Serializer): void ")?;
    with_block(w, Newlines::BOTH, |w| {
        for field in fields {
            let expr = naming::member("this", &field.name);
            write_serialize(w, &expr, &field.value, config)?;
        }
        Ok(())
    })?;
    writeln!(w)?;
    write!(w, "static deserialize(deserializer: Deserializer): {name} ")?;
    with_block(w, Newlines::BOTH, |w| {
        let mut locals = Locals::new(fields.iter().map(|f| param_name(&f.name).into_owned()));
        for field in fields {
            write_deserialize(
                w,
                Some(&param_name(&field.name)),
                &field.value,
                &mut locals,
                config,
            )?;
        }
        writeln!(
            w,
            "return new {name}({args});",
            args = fields
                .iter()
                .map(|f| param_name(&f.name).into_owned())
                .collect::<Vec<_>>()
                .join(",")
        )
    })?;
    Ok(())
}

/// Emit standalone `export function serialize{Name}` and `export function deserialize{Name}`.
fn write_enum_standalone_functions(
    w: &mut dyn IndentWrite,
    name: &str,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    tagging: &EnumTagging,
    config: &CodeGeneratorConfig,
) -> io::Result<()> {
    let tag_field = tag_field_name(tagging);

    writeln!(w)?;
    write!(
        w,
        "export function {function}(value: {name}, serializer: Serializer): void ",
        function = naming::enum_function_name(naming::SERIALIZE, name),
    )?;
    with_block(w, Newlines::BOTH, |w| {
        write!(w, "switch (value.{tag_field}) ")?;
        with_block(w, Newlines::BOTH, |w| {
            for (write, _, variant) in wire_indexes(variants) {
                let vname = &variant.name;
                write!(w, r#"case "{vname}": "#)?;
                with_block(w, Newlines::BOTH, |w| {
                    writeln!(w, "serializer.serializeVariantIndex({write});")?;
                    write_serialize_variant_fields(w, tagging, &variant.value, config)?;
                    writeln!(w, "break;")
                })?;
            }
            writeln!(
                w,
                r#"default: throw new {error}("Unknown variant: " + (value as any).{tag_field});"#,
                error = naming::builtin("Error", config),
            )
        })
    })?;

    writeln!(w)?;
    write!(
        w,
        "export function {function}(deserializer: Deserializer): {name} ",
        function = naming::enum_function_name(naming::DESERIALIZE, name),
    )?;
    with_block(w, Newlines::BOTH, |w| {
        writeln!(w, "const index = deserializer.deserializeVariantIndex();")?;
        write!(w, "switch (index) ")?;
        with_block(w, Newlines::BOTH, |w| {
            for (_, read, variant) in wire_indexes(variants) {
                write!(w, "case {read}: ")?;
                with_block(w, Newlines::BOTH, |w| {
                    write_deserialize_variant_return(
                        w,
                        &variant.name,
                        tagging,
                        &variant.value,
                        config,
                    )
                })?;
            }
            writeln!(
                w,
                r#"default: throw new {error}("Unknown variant index for {name}: " + index);"#,
                error = naming::builtin("Error", config),
            )
        })
    })?;

    Ok(())
}

/// Emit serialize statements for a single variant's payload fields.
fn write_serialize_variant_fields(
    w: &mut dyn IndentWrite,
    tagging: &EnumTagging,
    variant: &VariantFormat,
    config: &CodeGeneratorConfig,
) -> io::Result<()> {
    match (tagging, variant) {
        (_, VariantFormat::Unit) => Ok(()),
        (EnumTagging::Adjacent { content, .. }, VariantFormat::NewType(format)) => {
            write_serialize(w, &format!("value.{content}"), format, config)
        }
        (_, VariantFormat::NewType(format)) => write_serialize(w, "value.value", format, config),
        (EnumTagging::Adjacent { content, .. }, VariantFormat::Tuple(formats)) => {
            for (i, f) in formats.iter().enumerate() {
                write_serialize(w, &format!("value.{content}[{i}]"), f, config)?;
            }
            Ok(())
        }
        (_, VariantFormat::Tuple(formats)) => {
            for (i, f) in formats.iter().enumerate() {
                write_serialize(w, &format!("value.field{i}"), f, config)?;
            }
            Ok(())
        }
        (EnumTagging::Adjacent { content, .. }, VariantFormat::Struct(fields)) => {
            for field in fields {
                let owner = naming::member("value", content);
                write_serialize(
                    w,
                    &naming::member(&owner, &field.name),
                    &field.value,
                    config,
                )?;
            }
            Ok(())
        }
        (_, VariantFormat::Struct(fields)) => {
            for field in fields {
                let expr = naming::member("value", &field.name);
                write_serialize(w, &expr, &field.value, config)?;
            }
            Ok(())
        }
        (_, VariantFormat::Variable(_)) => panic!("unexpected variable in variant fields"),
    }
}

/// The object-literal entry for a struct-variant field: shorthand normally,
/// but written out in full when the local binding had to be renamed
/// (`default: default_`, `"with-dash": with_dash`).
fn object_entry(field: &Named<Format>) -> String {
    let binding = param_name(&field.name);
    if binding == field.name {
        field.name.clone()
    } else {
        format!("{}: {binding}", naming::property_key(&field.name))
    }
}

/// Emit deserialize statements and a `return { ... }` for a single variant.
fn write_deserialize_variant_return(
    w: &mut dyn IndentWrite,
    variant_name: &str,
    tagging: &EnumTagging,
    variant: &VariantFormat,
    config: &CodeGeneratorConfig,
) -> io::Result<()> {
    let tag_field = tag_field_name(tagging);

    // Each variant is read in its own `case` block, with its own locals.
    let mut locals = Locals::new(match variant {
        VariantFormat::NewType(_) => vec!["inner".to_string(), "value".to_string()],
        VariantFormat::Tuple(formats) => (0..formats.len()).map(|i| format!("field{i}")).collect(),
        VariantFormat::Struct(fields) => fields
            .iter()
            .map(|f| param_name(&f.name).into_owned())
            .collect(),
        VariantFormat::Unit | VariantFormat::Variable(_) => vec![],
    });

    match (tagging, variant) {
        (_, VariantFormat::Unit) => {
            writeln!(w, r#"return {{ {tag_field}: "{variant_name}" }};"#)
        }
        (EnumTagging::Adjacent { content, .. }, VariantFormat::NewType(format)) => {
            write_deserialize(w, Some("inner"), format, &mut locals, config)?;
            writeln!(
                w,
                r#"return {{ {tag_field}: "{variant_name}", {content}: inner }};"#
            )
        }
        (_, VariantFormat::NewType(format)) => {
            write_deserialize(w, Some("value"), format, &mut locals, config)?;
            writeln!(w, r#"return {{ {tag_field}: "{variant_name}", value }};"#)
        }
        (EnumTagging::Adjacent { content, .. }, VariantFormat::Tuple(formats)) => {
            for (i, f) in formats.iter().enumerate() {
                write_deserialize(w, Some(&format!("field{i}")), f, &mut locals, config)?;
            }
            let fields_joined = (0..formats.len())
                .map(|i| format!("field{i}"))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(
                w,
                r#"return {{ {tag_field}: "{variant_name}", {content}: [{fields_joined}] }};"#
            )
        }
        (_, VariantFormat::Tuple(formats)) => {
            for (i, f) in formats.iter().enumerate() {
                write_deserialize(w, Some(&format!("field{i}")), f, &mut locals, config)?;
            }
            let field_names: Vec<String> =
                (0..formats.len()).map(|i| format!("field{i}")).collect();
            let all_parts: Vec<String> =
                std::iter::once(format!(r#"{tag_field}: "{variant_name}""#))
                    .chain(field_names)
                    .collect();
            writeln!(w, "return {{ {} }};", all_parts.join(", "))
        }
        (EnumTagging::Adjacent { content, .. }, VariantFormat::Struct(fields)) => {
            for field in fields {
                write_deserialize(
                    w,
                    Some(&param_name(&field.name)),
                    &field.value,
                    &mut locals,
                    config,
                )?;
            }
            let struct_fields = fields
                .iter()
                .map(object_entry)
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(
                w,
                r#"return {{ {tag_field}: "{variant_name}", {content}: {{ {struct_fields} }} }};"#
            )
        }
        (_, VariantFormat::Struct(fields)) => {
            for field in fields {
                write_deserialize(
                    w,
                    Some(&param_name(&field.name)),
                    &field.value,
                    &mut locals,
                    config,
                )?;
            }
            let field_names: Vec<String> = fields.iter().map(object_entry).collect();
            let all_parts: Vec<String> =
                std::iter::once(format!(r#"{tag_field}: "{variant_name}""#))
                    .chain(field_names)
                    .collect();
            writeln!(w, "return {{ {} }};", all_parts.join(", "))
        }
        (_, VariantFormat::Variable(_)) => panic!("unexpected variable in variant return"),
    }
}

// ---------------------------------------------------------------------------
// Serialize helpers
// ---------------------------------------------------------------------------

/// Write the bincode serialization statement(s) for `value_expr`, a
/// TypeScript expression of the type described by `format`.
///
/// This is the same code the plugin emits for a class property, exposed for
/// plugins that need to serialize a value of a type they looked up with
/// [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of).
///
/// The type names in `format` must be in the emitter's spelling. A format from
/// [`EmitContext`] already is, but one from `format_of` is in registry
/// spelling, so requalify it with
/// [`typescript::requalify_format`](crate::generation::typescript::requalify_format) first.
///
/// # Preconditions
///
/// A variable named `serializer`, of type `Serializer`, must be in scope at
/// the point of the emitted code. `config` decides how a named type is
/// serialized: enums are unions with standalone `serialize{Name}` functions,
/// everything else has a `serialize` method, and the emitter tells the two
/// apart with [`CodeGeneratorConfig::is_enum`], so pass the config for the
/// module being generated.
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
    write_serialize(w, value_expr, format, config)
}

fn write_serialize(
    w: &mut dyn IndentWrite,
    value_expr: &str,
    format: &Format,
    config: &CodeGeneratorConfig,
) -> io::Result<()> {
    match format {
        Format::TypeName(qualified_name) => {
            if config.is_enum(qualified_name) {
                let function = naming::enum_function(naming::SERIALIZE, qualified_name);
                writeln!(w, "{function}({value_expr}, serializer);")
            } else {
                writeln!(w, "{value_expr}.serialize(serializer);")
            }
        }
        Format::Unit => writeln!(w, "serializer.serializeUnit({value_expr});"),
        Format::Bool => writeln!(w, "serializer.serializeBool({value_expr});"),
        Format::I8 => writeln!(w, "serializer.serializeI8({value_expr});"),
        Format::I16 => writeln!(w, "serializer.serializeI16({value_expr});"),
        Format::I32 => writeln!(w, "serializer.serializeI32({value_expr});"),
        Format::I64 => writeln!(w, "serializer.serializeI64({value_expr});"),
        Format::I128 => writeln!(w, "serializer.serializeI128({value_expr});"),
        Format::U8 => writeln!(w, "serializer.serializeU8({value_expr});"),
        Format::U16 => writeln!(w, "serializer.serializeU16({value_expr});"),
        Format::U32 => writeln!(w, "serializer.serializeU32({value_expr});"),
        Format::U64 => writeln!(w, "serializer.serializeU64({value_expr});"),
        Format::U128 => writeln!(w, "serializer.serializeU128({value_expr});"),
        Format::F32 => writeln!(w, "serializer.serializeF32({value_expr});"),
        Format::F64 => writeln!(w, "serializer.serializeF64({value_expr});"),
        Format::Char => writeln!(w, "writeChar({value_expr}, serializer);"),
        Format::Str => writeln!(w, "serializer.serializeStr({value_expr});"),
        Format::Bytes => writeln!(w, "serializer.serializeBytes({value_expr});"),
        Format::Uuid => writeln!(w, "serializeUuid({value_expr}, serializer);"),
        Format::Option(inner) => {
            write!(
                w,
                "serializeOption({value_expr}, serializer, (value, serializer) => "
            )?;
            with_block(w, Newlines::OPEN, |w| {
                write_serialize(w, "value", inner, config)
            })?;
            writeln!(w, ");")
        }
        Format::Seq(inner) => {
            write!(
                w,
                "serializeArray({value_expr}, serializer, (item, serializer) => "
            )?;
            with_block(w, Newlines::OPEN, |w| {
                write_serialize(w, "item", inner, config)
            })?;
            writeln!(w, ");")
        }
        Format::Set(inner) => {
            write!(
                w,
                "serializeSet({value_expr}, serializer, (item, serializer) => "
            )?;
            with_block(w, Newlines::OPEN, |w| {
                write_serialize(w, "item", inner, config)
            })?;
            writeln!(w, ");")
        }
        Format::Map { key, value } => {
            write!(
                w,
                "serializeMap({value_expr}, serializer, (key, value, serializer) => "
            )?;
            with_block(w, Newlines::OPEN, |w| {
                write_serialize(w, "key", key, config)?;
                write_serialize(w, "value", value, config)
            })?;
            writeln!(w, ");")
        }
        Format::Tuple(formats) => {
            for (i, fmt) in formats.iter().enumerate() {
                write_serialize(w, &format!("{value_expr}[{i}]"), fmt, config)?;
            }
            Ok(())
        }
        Format::TupleArray { content, .. } => {
            write!(
                w,
                "serializeTupleArray({value_expr}, serializer, (item, serializer) => "
            )?;
            with_block(w, Newlines::OPEN, |w| {
                write_serialize(w, "item[0]", content, config)
            })?;
            writeln!(w, ");")
        }
        Format::Variable(_) => panic!("unexpected variable in write_serialize"),
    }
}

// ---------------------------------------------------------------------------
// Deserialize helpers
// ---------------------------------------------------------------------------

/// Returns the deserialize expression for a primitive or named type.
fn deserialize_primitive_expr(format: &Format, config: &CodeGeneratorConfig) -> String {
    match format {
        Format::TypeName(qualified_name) => {
            if config.is_enum(qualified_name) {
                let function = naming::enum_function(naming::DESERIALIZE, qualified_name);
                format!("{function}(deserializer)")
            } else {
                let type_name = qualified_name.format(ToUpperCamelCase::to_upper_camel_case, ".");
                format!("{type_name}.deserialize(deserializer)")
            }
        }
        Format::Unit => "deserializer.deserializeUnit()".to_string(),
        Format::Bool => "deserializer.deserializeBool()".to_string(),
        Format::I8 => "deserializer.deserializeI8()".to_string(),
        Format::I16 => "deserializer.deserializeI16()".to_string(),
        Format::I32 => "deserializer.deserializeI32()".to_string(),
        Format::I64 => "deserializer.deserializeI64()".to_string(),
        Format::I128 => "deserializer.deserializeI128()".to_string(),
        Format::U8 => "deserializer.deserializeU8()".to_string(),
        Format::U16 => "deserializer.deserializeU16()".to_string(),
        Format::U32 => "deserializer.deserializeU32()".to_string(),
        Format::U64 => "deserializer.deserializeU64()".to_string(),
        Format::U128 => "deserializer.deserializeU128()".to_string(),
        Format::F32 => "deserializer.deserializeF32()".to_string(),
        Format::F64 => "deserializer.deserializeF64()".to_string(),
        Format::Char => "readChar(deserializer)".to_string(),
        Format::Str => "deserializer.deserializeStr()".to_string(),
        Format::Bytes => "deserializer.deserializeBytes()".to_string(),
        Format::Uuid => "deserializeUuid(deserializer)".to_string(),
        _ => panic!("deserialize_primitive_expr called with non-primitive format"),
    }
}

/// Returns `true` for primitive types and named (user-defined) type references.
const fn is_primitive_or_named(format: &Format) -> bool {
    matches!(
        format,
        Format::TypeName(_)
            | Format::Unit
            | Format::Bool
            | Format::I8
            | Format::I16
            | Format::I32
            | Format::I64
            | Format::I128
            | Format::U8
            | Format::U16
            | Format::U32
            | Format::U64
            | Format::U128
            | Format::F32
            | Format::F64
            | Format::Char
            | Format::Str
            | Format::Bytes
            | Format::Uuid
    )
}

/// The names bound by `const` in one scope of a generated `deserialize`, so
/// that the locals holding a tuple's elements never collide with each other,
/// with another tuple's, or with a field's.
///
/// A struct body, an enum variant's `case` block and each callback passed to
/// a runtime helper is a scope of its own.
#[derive(Default)]
struct Locals {
    taken: BTreeSet<String>,
    next: usize,
}

impl Locals {
    /// A scope in which the caller binds `names` itself.
    fn new(names: impl IntoIterator<Item = String>) -> Self {
        Self {
            taken: names.into_iter().collect(),
            next: 0,
        }
    }

    /// The first `field{n}` not yet bound in this scope, for a tuple element.
    fn element(&mut self) -> String {
        loop {
            let name = format!("field{}", self.next);
            self.next += 1;
            if self.taken.insert(name.clone()) {
                return name;
            }
        }
    }
}

/// Write a deserialize statement for `format`.
///
/// When `field_name` is `Some`, emits `const <name> = <expr>;`.
/// When `field_name` is `None`, emits `return <expr>;`.
///
/// `locals` holds the names already bound in the current scope, `field_name`
/// among them. A tuple's elements are bound as fresh locals in that scope.
#[expect(clippy::too_many_lines)]
fn write_deserialize(
    w: &mut dyn IndentWrite,
    field_name: Option<&str>,
    format: &Format,
    locals: &mut Locals,
    config: &CodeGeneratorConfig,
) -> io::Result<()> {
    match format {
        // Primitive and named types — simple single-expression form.
        f if is_primitive_or_named(f) => {
            let expr = deserialize_primitive_expr(f, config);
            if let Some(name) = field_name {
                writeln!(w, "const {name} = {expr};")
            } else {
                writeln!(w, "return {expr};")
            }
        }

        Format::Option(inner) => {
            if let Some(name) = field_name {
                write!(
                    w,
                    "const {name} = deserializeOption(deserializer, (deserializer) => "
                )?;
            } else {
                write!(
                    w,
                    "return deserializeOption(deserializer, (deserializer) => "
                )?;
            }
            with_block(w, Newlines::OPEN, |w| {
                write_deserialize(w, None, inner, &mut Locals::default(), config)
            })?;
            writeln!(w, ");")
        }

        Format::Seq(inner) => {
            if let Some(name) = field_name {
                write!(
                    w,
                    "const {name} = deserializeArray(deserializer, (deserializer) => "
                )?;
            } else {
                write!(
                    w,
                    "return deserializeArray(deserializer, (deserializer) => "
                )?;
            }
            with_block(w, Newlines::OPEN, |w| {
                write_deserialize(w, None, inner, &mut Locals::default(), config)
            })?;
            writeln!(w, ");")
        }

        Format::Set(inner) => {
            if let Some(name) = field_name {
                write!(
                    w,
                    "const {name} = deserializeSet(deserializer, (deserializer) => "
                )?;
            } else {
                write!(w, "return deserializeSet(deserializer, (deserializer) => ")?;
            }
            with_block(w, Newlines::OPEN, |w| {
                write_deserialize(w, None, inner, &mut Locals::default(), config)
            })?;
            writeln!(w, ");")
        }

        Format::Map { key, value } => {
            if let Some(name) = field_name {
                write!(
                    w,
                    "const {name} = deserializeMap(deserializer, (deserializer) => "
                )?;
            } else {
                write!(w, "return deserializeMap(deserializer, (deserializer) => ")?;
            }
            with_block(w, Newlines::OPEN, |w| {
                let mut locals = Locals::new(["key".to_string(), "value".to_string()]);
                write_deserialize(w, Some("key"), key, &mut locals, config)?;
                write_deserialize(w, Some("value"), value, &mut locals, config)?;
                writeln!(w, "return [key, value];")
            })?;
            writeln!(w, ");")
        }

        Format::Tuple(formats) => {
            // Every element is named before any is read, so a nested tuple's
            // elements take the names after them.
            let elements: Vec<String> = formats.iter().map(|_| locals.element()).collect();
            for (element, f) in elements.iter().zip(formats) {
                write_deserialize(w, Some(element), f, locals, config)?;
            }
            let fields_joined = elements.join(", ");
            let type_str = formats
                .iter()
                .map(|f| render_type(f, config))
                .collect::<Vec<_>>()
                .join(", ");
            if let Some(name) = field_name {
                writeln!(w, "const {name} = [{fields_joined}] as [{type_str}];")
            } else {
                writeln!(w, "return [{fields_joined}] as [{type_str}];")
            }
        }

        Format::TupleArray { content, size } => {
            if let Some(name) = field_name {
                write!(
                    w,
                    "const {name} = deserializeTupleArray(deserializer, {size}, (deserializer) => "
                )?;
            } else {
                write!(
                    w,
                    "return deserializeTupleArray(deserializer, {size}, (deserializer) => "
                )?;
            }
            // Typed as a one-element tuple, which `[item]` alone is not
            // inferred as.
            let item_type = render_type(content, config);
            with_block(w, Newlines::OPEN, |w| {
                let mut locals = Locals::new(["item".to_string()]);
                write_deserialize(w, Some("item"), content, &mut locals, config)?;
                writeln!(w, "return [item] as [{item_type}];")
            })?;
            writeln!(w, ");")
        }

        Format::Variable(_) => panic!("unexpected variable in write_deserialize"),
        _ => unreachable!(),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::generation::{
        CodeGeneratorConfig, Container, Feature,
        indent::{IndentConfig, IndentedWriter},
        plugin::EmitContext,
    };
    use crate::reflection::format::{ContainerFormat, Doc, EnumTagging, QualifiedTypeName};

    fn make_config(features: &[Feature]) -> CodeGeneratorConfig {
        let mut cfg = CodeGeneratorConfig::new("test".to_string());
        cfg.features = features.iter().copied().collect::<BTreeSet<_>>();
        cfg
    }

    fn render(f: impl FnOnce(&mut dyn IndentWrite) -> io::Result<()>) -> String {
        let mut buf = Vec::new();
        let mut w = IndentedWriter::new(&mut buf, IndentConfig::Space(4));
        f(&mut w).unwrap();
        String::from_utf8(buf).unwrap()
    }

    // -------------------------------------------------------------------------
    // module_helpers
    // -------------------------------------------------------------------------

    #[test]
    fn module_helpers_emit_list_of_t() {
        let cfg = make_config(&[Feature::ListOfT]);
        let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;
        let out = render(|w| plugin.module_helpers(w, &cfg));
        assert!(
            out.contains("serializeArray"),
            "missing serializeArray:\n{out}"
        );
        assert!(
            out.contains("deserializeArray"),
            "missing deserializeArray:\n{out}"
        );
    }

    #[test]
    fn module_helpers_emit_option_of_t() {
        let cfg = make_config(&[Feature::OptionOfT]);
        let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;
        let out = render(|w| plugin.module_helpers(w, &cfg));
        assert!(
            out.contains("serializeOption"),
            "missing serializeOption:\n{out}"
        );
        assert!(
            out.contains("deserializeOption"),
            "missing deserializeOption:\n{out}"
        );
    }

    #[test]
    fn module_helpers_emit_only_requested_features() {
        let cfg = make_config(&[Feature::ListOfT]);
        let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;
        let out = render(|w| plugin.module_helpers(w, &cfg));
        assert!(
            !out.contains("serializeSet"),
            "unexpected serializeSet:\n{out}"
        );
        assert!(
            !out.contains("serializeMap"),
            "unexpected serializeMap:\n{out}"
        );
        assert!(
            !out.contains("serializeOption"),
            "unexpected serializeOption:\n{out}"
        );
        assert!(
            !out.contains("serializeTupleArray"),
            "unexpected serializeTupleArray:\n{out}"
        );
    }

    #[test]
    fn module_helpers_no_features_emits_nothing() {
        let cfg = make_config(&[]);
        let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;
        let out = render(|w| plugin.module_helpers(w, &cfg));
        assert!(out.is_empty(), "expected empty output, got:\n{out}");
    }

    // -------------------------------------------------------------------------
    // has_type_body
    // -------------------------------------------------------------------------

    #[test]
    fn has_type_body_always_true() {
        let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;

        let name = QualifiedTypeName::root("Foo".to_string());
        let format = ContainerFormat::Struct(vec![], Doc::default());
        let container = Container {
            name: &name,
            format: &format,
        };
        let config = CodeGeneratorConfig::new("test".to_string());
        let ctx = EmitContext::top_level(&container, &config);

        assert!(plugin.has_type_body(&ctx));
    }

    // -------------------------------------------------------------------------
    // type_body — struct shapes
    // -------------------------------------------------------------------------

    #[test]
    fn type_body_unit_struct() {
        let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;

        let name = QualifiedTypeName::root("Foo".to_string());
        let format = ContainerFormat::UnitStruct(Doc::default());
        let container = Container {
            name: &name,
            format: &format,
        };
        let config = CodeGeneratorConfig::new("test".to_string());
        let ctx = EmitContext::top_level(&container, &config);

        let out = render(|w| plugin.type_body(w, &ctx));
        assert!(
            out.contains("public serialize(serializer: Serializer): void"),
            "{out}"
        );
        assert!(
            out.contains("static deserialize(deserializer: Deserializer): Foo"),
            "{out}"
        );
        assert!(out.contains("return new Foo();"), "{out}");
    }

    #[test]
    fn type_body_struct_with_fields() {
        use crate::reflection::format::Format;
        let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;

        let name = QualifiedTypeName::root("MyStruct".to_string());
        let fields = vec![
            Named::new(&Format::Str, "label".to_string()),
            Named::new(&Format::I32, "count".to_string()),
        ];
        let format = ContainerFormat::Struct(fields, Doc::default());
        let container = Container {
            name: &name,
            format: &format,
        };
        let config = CodeGeneratorConfig::new("test".to_string());
        let ctx = EmitContext::top_level(&container, &config);

        let out = render(|w| plugin.type_body(w, &ctx));
        assert!(
            out.contains("serializer.serializeStr(this.label);"),
            "{out}"
        );
        assert!(
            out.contains("serializer.serializeI32(this.count);"),
            "{out}"
        );
        assert!(
            out.contains("const label = deserializer.deserializeStr();"),
            "{out}"
        );
        assert!(
            out.contains("const count = deserializer.deserializeI32();"),
            "{out}"
        );
        assert!(out.contains("return new MyStruct(label,count);"), "{out}");
    }

    // -------------------------------------------------------------------------
    // type_body + after_type — enum shapes
    // -------------------------------------------------------------------------

    #[test]
    fn type_body_enum_emits_nothing() {
        use crate::reflection::format::VariantFormat;
        let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;

        let mut variants = BTreeMap::new();
        variants.insert(0u32, Named::new(&VariantFormat::Unit, "Alpha".to_string()));
        variants.insert(1u32, Named::new(&VariantFormat::Unit, "Beta".to_string()));

        let name = QualifiedTypeName::root("MyEnum".to_string());
        let format = ContainerFormat::Enum(variants, EnumTagging::External, Doc::default());
        let container = Container {
            name: &name,
            format: &format,
        };
        let config = CodeGeneratorConfig::new("test".to_string());
        let ctx = EmitContext::top_level(&container, &config);

        let out = render(|w| plugin.type_body(w, &ctx));
        assert!(
            out.is_empty(),
            "type_body for enum should emit nothing, got:\n{out}"
        );
    }

    #[test]
    fn after_type_enum_emits_standalone_functions() {
        use crate::reflection::format::VariantFormat;
        let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;

        let mut variants = BTreeMap::new();
        variants.insert(0u32, Named::new(&VariantFormat::Unit, "Alpha".to_string()));
        variants.insert(1u32, Named::new(&VariantFormat::Unit, "Beta".to_string()));

        let name = QualifiedTypeName::root("MyEnum".to_string());
        let format = ContainerFormat::Enum(variants, EnumTagging::External, Doc::default());
        let container = Container {
            name: &name,
            format: &format,
        };
        let config = CodeGeneratorConfig::new("test".to_string());
        let ctx = EmitContext::top_level(&container, &config);

        let out = render(|w| plugin.after_type(w, &ctx));
        assert!(
            out.contains(
                "export function serializeMyEnum(value: MyEnum, serializer: Serializer): void"
            ),
            "{out}"
        );
        assert!(
            out.contains("export function deserializeMyEnum(deserializer: Deserializer): MyEnum"),
            "{out}"
        );
        assert!(out.contains(r#"case "Alpha":"#), "{out}");
        assert!(out.contains(r#"case "Beta":"#), "{out}");
        assert!(
            out.contains("deserializer.deserializeVariantIndex()"),
            "{out}"
        );
        assert!(out.contains("case 0:"), "{out}");
        assert!(out.contains("case 1:"), "{out}");
    }

    #[test]
    fn after_type_struct_emits_nothing() {
        let plugin = &BincodePlugin as &dyn EmitterPlugin<TypeScript>;

        let name = QualifiedTypeName::root("Foo".to_string());
        let format = ContainerFormat::Struct(vec![], Doc::default());
        let container = Container {
            name: &name,
            format: &format,
        };
        let config = CodeGeneratorConfig::new("test".to_string());
        let ctx = EmitContext::top_level(&container, &config);

        let out = render(|w| plugin.after_type(w, &ctx));
        assert!(
            out.is_empty(),
            "after_type for struct should emit nothing, got:\n{out}"
        );
    }

    // -------------------------------------------------------------------------
    // write_serialize_value — public helper for plugin authors
    // -------------------------------------------------------------------------

    #[test]
    fn write_serialize_value_emits_a_primitive_call() {
        let cfg = make_config(&[]);
        let out = render(|w| write_serialize_value(w, "output", &Format::Str, &cfg));
        insta::assert_snapshot!(out, @"serializer.serializeStr(output);");
    }

    #[test]
    fn write_serialize_value_emits_a_method_call_for_a_named_type() {
        let cfg = make_config(&[]);
        let format = Format::TypeName(QualifiedTypeName::root("HttpResult".to_string()));
        let out = render(|w| write_serialize_value(w, "output", &format, &cfg));
        insta::assert_snapshot!(out, @"output.serialize(serializer);");
    }

    #[test]
    fn write_serialize_value_routes_enums_through_the_standalone_function() {
        let mut cfg = make_config(&[]);
        cfg.enum_type_names
            .insert(QualifiedTypeName::root("HttpResult".to_string()));
        let format = Format::TypeName(QualifiedTypeName::root("HttpResult".to_string()));
        let out = render(|w| write_serialize_value(w, "output", &format, &cfg));
        insta::assert_snapshot!(out, @"serializeHttpResult(output, serializer);");
    }

    #[test]
    fn write_serialize_value_reaches_an_enum_in_another_namespace_through_its_import() {
        let mut cfg = make_config(&[]);
        let name = QualifiedTypeName::namespaced("kit".to_string(), "HttpResult".to_string());
        cfg.enum_type_names.insert(name.clone());
        let format = Format::TypeName(name);
        let out = render(|w| write_serialize_value(w, "output", &format, &cfg));
        insta::assert_snapshot!(out, @"Kit.serializeHttpResult(output, serializer);");
    }

    #[test]
    fn a_same_named_enum_in_another_namespace_does_not_make_a_struct_an_enum() {
        let mut cfg = make_config(&[]);
        cfg.enum_type_names.insert(QualifiedTypeName::namespaced(
            "kit".to_string(),
            "HttpResult".to_string(),
        ));
        let format = Format::TypeName(QualifiedTypeName::root("HttpResult".to_string()));
        let out = render(|w| write_serialize_value(w, "output", &format, &cfg));
        insta::assert_snapshot!(out, @"output.serialize(serializer);");
    }
}
