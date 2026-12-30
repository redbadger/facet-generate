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
    code::{Code, code},
    indent::{self, IndentWrite},
    naming::qualify_helper,
    plugin::{EmitContext, EmitterPlugin, RuntimeFile},
    shape::Shape,
    typescript::{TypeScript, code, naming, param_name, render_type, tag_field_name},
};
use crate::reflection::format::{ContainerFormat, EnumTagging, Format, Named, VariantFormat};

use super::{BincodePlugin, Leaf, leaf, wire_indexes};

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
    /// from `config.external_packages()`.
    fn imports(&self, config: &CodeGeneratorConfig) -> Vec<String> {
        let import_path = config.external_packages().get(SERDE_NAMESPACE).map_or_else(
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
            include_dir::include_dir!("$CARGO_MANIFEST_DIR/runtime/typescript/serde");
        static BINCODE: include_dir::Dir<'static> =
            include_dir::include_dir!("$CARGO_MANIFEST_DIR/runtime/typescript/bincode");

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
        class_methods(ctx.name(), &ctx.fields(), ctx.config)?.write(w)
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
            enum_functions(ctx.name(), variants, tagging, ctx.config)?.write(w)?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Methods of a class
// ---------------------------------------------------------------------------

/// The TypeScript spelling of the builtin type `name`, from
/// [`naming::builtin`].
fn builtin(name: &str, config: &CodeGeneratorConfig) -> Code {
    Code::raw(naming::builtin(name, config))
}

/// The `serialize` and `deserialize` methods of the class `name`.
///
/// They start with a blank line, which comes after the constructor.
fn class_methods(
    name: &str,
    fields: &[Named<Format>],
    config: &CodeGeneratorConfig,
) -> io::Result<Code> {
    let write_fields = Code::from_writer(|w| {
        fields.iter().try_for_each(|field| {
            let property = naming::member("this", &field.name);
            write_serialize(w, &property, &field.value, config)
        })
    })?;
    let read_fields = Code::from_writer(|w| {
        let mut locals = Locals::new(fields.iter().map(|f| param_name(&f.name).into_owned()));
        fields.iter().try_for_each(|field| {
            let local = param_name(&field.name);
            write_deserialize(w, Some(&local), &field.value, &mut locals, config)
        })
    })?;
    let name = Code::raw(name);
    let arguments: Vec<Code> = fields.iter().map(|f| code::param_name(&f.name)).collect();

    Ok(code! {

        public serialize(serializer: Serializer): void {
            $write_fields
        }

        static deserialize(deserializer: Deserializer): $name {
            $read_fields
            return new $name($(arguments ","));
        }
    })
}

// ---------------------------------------------------------------------------
// Functions of an enum
// ---------------------------------------------------------------------------

/// The functions `serialize{Enum}` and `deserialize{Enum}` of the enum `name`.
///
/// They start with a blank line, which comes after the declarations of the
/// enum.
fn enum_functions(
    name: &str,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    tagging: &EnumTagging,
    config: &CodeGeneratorConfig,
) -> io::Result<Code> {
    let serialize = serialize_function(name, variants, tagging, config)?;
    let deserialize = deserialize_function(name, variants, tagging, config)?;

    Ok(code! {

        $serialize

        $deserialize
    })
}

/// The function `serialize{Enum}`.
fn serialize_function(
    name: &str,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    tagging: &EnumTagging,
    config: &CodeGeneratorConfig,
) -> io::Result<Code> {
    let function = Code::raw(naming::enum_function_name(naming::SERIALIZE, name));
    let name = Code::raw(name);
    let tag_field = tag_field_name(tagging);
    let tag = code::member(&code! { value }, tag_field);
    let any_tag = code::member(&code! { (value as any) }, tag_field);
    let error = builtin("Error", config);
    let throw = code! { throw new $error("Unknown variant: " + $any_tag); };

    // An enum with no variants has the type `never`, and `Optional<never>` is
    // `null`. So `serializeOption` gives this function a `null`, and the
    // parameter must accept it. A `never` has no tag to switch on (#383).
    if variants.is_empty() {
        return Ok(code! {
            export function $function(value: unknown, serializer: Serializer): void {
                $throw
            }
        });
    }
    let cases = wire_indexes(variants)
        .map(|(write, _, variant)| serialize_case(write, variant, tagging, config))
        .collect::<io::Result<Vec<Code>>>()?;

    Ok(code! {
        export function $function(value: $name, serializer: Serializer): void {
            switch ($tag) {
                $cases
                default: $throw
            }
        }
    })
}

/// The `case` that writes `variant` with the variant index `index`.
fn serialize_case(
    index: usize,
    variant: &Named<VariantFormat>,
    tagging: &EnumTagging,
    config: &CodeGeneratorConfig,
) -> io::Result<Code> {
    let tag = code::string_literal(&variant.name);
    let index = Code::raw(index.to_string());
    let write_members =
        Code::from_writer(|w| write_serialize_variant_fields(w, tagging, &variant.value, config))?;

    Ok(code! {
        case $tag: {
            serializer.serializeVariantIndex($index);
            $write_members
            break;
        }
    })
}

/// The function `deserialize{Enum}`.
fn deserialize_function(
    name: &str,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    tagging: &EnumTagging,
    config: &CodeGeneratorConfig,
) -> io::Result<Code> {
    let function = Code::raw(naming::enum_function_name(naming::DESERIALIZE, name));
    let name = Code::raw(name);
    let cases = wire_indexes(variants)
        .map(|(_, read, variant)| deserialize_case(read, variant, tagging, config))
        .collect::<io::Result<Vec<Code>>>()?;
    let unknown_index = unknown_index(&name, config);

    Ok(code! {
        export function $function(deserializer: Deserializer): $name {
            const index = deserializer.deserializeVariantIndex();
            switch (index) {
                $cases
                $unknown_index
            }
        }
    })
}

/// The `default` of the `switch` that reads a variant index of the enum `name`.
fn unknown_index(name: &Code, config: &CodeGeneratorConfig) -> Code {
    let error = builtin("Error", config);
    code!(r#"default: throw new «error»("Unknown variant index for «name»: " + index);"#)
}

/// Emit serialize statements for a single variant's payload fields.
fn write_serialize_variant_fields(
    w: &mut dyn IndentWrite,
    tagging: &EnumTagging,
    variant: &VariantFormat,
    config: &CodeGeneratorConfig,
) -> io::Result<()> {
    let shape = Shape::of_variant(variant);
    // The expression for each member of the variant, and its format.
    let members: Vec<(String, &Format)> = match tagging {
        // The content property holds the value of a newtype, the array of a
        // tuple, or the object of a struct.
        EnumTagging::Adjacent { content, .. } => {
            let holder = naming::member("value", content);
            match shape {
                Shape::NewType(format) => vec![(holder, format)],
                Shape::Tuple(formats) => formats
                    .iter()
                    .enumerate()
                    .map(|(i, format)| (format!("{holder}[{i}]"), format))
                    .collect(),
                Shape::Struct(fields) => fields
                    .iter()
                    .map(|field| (naming::member(&holder, &field.name), &field.value))
                    .collect(),
                Shape::Unit | Shape::Enum(_) => vec![],
            }
        }
        // The variant holds its members itself.
        _ => shape
            .member_refs()
            .into_iter()
            .map(|(member, format)| (naming::member("value", &member), format))
            .collect(),
    };
    for (expr, format) in members {
        write_serialize(w, &expr, format, config)?;
    }
    Ok(())
}

/// The object-literal entry for a struct-variant field: shorthand normally,
/// but written out in full when the local binding had to be renamed
/// (`default: default_`, `"with-dash": with_dash`).
fn object_entry(field: &Named<Format>) -> Code {
    let binding = code::param_name(&field.name);
    if binding.as_str() == field.name {
        return binding;
    }
    let key = code::property_key(&field.name);
    code! { $key: $binding }
}

/// The `case` that reads `variant`, which has the variant index `index`.
fn deserialize_case(
    index: u32,
    variant: &Named<VariantFormat>,
    tagging: &EnumTagging,
    config: &CodeGeneratorConfig,
) -> io::Result<Code> {
    let content = match tagging {
        EnumTagging::Adjacent { content, .. } => Some(code::property_key(content)),
        _ => None,
    };
    // The local that holds each member, with its format.
    let locals: Vec<(String, &Format)> = match &variant.value {
        VariantFormat::Unit => vec![],
        VariantFormat::NewType(format) => {
            let local = if content.is_some() { "inner" } else { "value" };
            vec![(local.to_string(), format.as_ref())]
        }
        VariantFormat::Tuple(formats) => (0..).map(|i| format!("field{i}")).zip(formats).collect(),
        VariantFormat::Struct(fields) => fields
            .iter()
            .map(|f| (param_name(&f.name).into_owned(), &f.value))
            .collect(),
    };
    let read_members = Code::from_writer(|w| {
        // Each `case` block is a scope of its own.
        let mut scope = Locals::new(locals.iter().map(|(local, _)| local.clone()));
        locals.iter().try_for_each(|(local, format)| {
            write_deserialize(w, Some(local), format, &mut scope, config)
        })
    })?;

    // The entries of the object that the members make.
    let entries: Vec<Code> = match &variant.value {
        VariantFormat::Struct(fields) => fields.iter().map(object_entry).collect(),
        _ => locals.iter().map(|(local, _)| Code::raw(local)).collect(),
    };
    let tag_key = code::property_key(tag_field_name(tagging));
    let tag = code::string_literal(&variant.name);
    let mut properties = vec![code! { $tag_key: $tag }];
    // The content property holds the value of a newtype, the array of a tuple,
    // or the object of a struct. A unit variant has no content property.
    match (&variant.value, content) {
        (VariantFormat::Unit, _) | (_, None) => properties.extend(entries),
        (VariantFormat::NewType(_), Some(content)) => {
            properties.push(code! { $content: $entries });
        }
        (VariantFormat::Tuple(_), Some(content)) => {
            properties.push(code! { $content: [$(entries ", ")] });
        }
        (VariantFormat::Struct(_), Some(content)) => {
            properties.push(code! { $content: { $(entries ", ") } });
        }
    }

    let index = Code::raw(index.to_string());
    Ok(code! {
        case $index: {
            $read_members
            return { $(properties ", ") };
        }
    })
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
    if let Some(leaf) = leaf(format) {
        return match leaf {
            Leaf::Plain(name) => writeln!(w, "serializer.serialize{name}({value_expr});"),
            Leaf::Char => writeln!(w, "writeChar({value_expr}, serializer);"),
            Leaf::Uuid => writeln!(w, "serializeUuid({value_expr}, serializer);"),
        };
    }
    match format {
        Format::TypeName(qualified_name) => {
            if config.is_enum(qualified_name) {
                let function = naming::enum_function(naming::SERIALIZE, qualified_name);
                writeln!(w, "{function}({value_expr}, serializer);")
            } else {
                writeln!(w, "{value_expr}.serialize(serializer);")
            }
        }
        Format::Option(inner) => {
            write!(
                w,
                "serializeOption({value_expr}, serializer, (value, serializer) => "
            )?;
            indent::expr_block(w, |w| write_serialize(w, "value", inner, config))?;
            writeln!(w, ");")
        }
        Format::Seq(inner) => {
            write!(
                w,
                "serializeArray({value_expr}, serializer, (item, serializer) => "
            )?;
            indent::expr_block(w, |w| write_serialize(w, "item", inner, config))?;
            writeln!(w, ");")
        }
        Format::Set(inner) => {
            write!(
                w,
                "serializeSet({value_expr}, serializer, (item, serializer) => "
            )?;
            indent::expr_block(w, |w| write_serialize(w, "item", inner, config))?;
            writeln!(w, ");")
        }
        Format::Map { key, value } => {
            write!(
                w,
                "serializeMap({value_expr}, serializer, (key, value, serializer) => "
            )?;
            indent::expr_block(w, |w| {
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
            indent::expr_block(w, |w| write_serialize(w, "item[0]", content, config))?;
            writeln!(w, ");")
        }
        _ => unreachable!("leaf formats are handled above"),
    }
}

// ---------------------------------------------------------------------------
// Deserialize helpers
// ---------------------------------------------------------------------------

/// The deserialize expression for a leaf or a named type, or `None` for any
/// other format.
fn deserialize_simple_expr(format: &Format, config: &CodeGeneratorConfig) -> Option<String> {
    if let Some(leaf) = leaf(format) {
        return Some(match leaf {
            Leaf::Plain(name) => format!("deserializer.deserialize{name}()"),
            Leaf::Char => "readChar(deserializer)".to_string(),
            Leaf::Uuid => "deserializeUuid(deserializer)".to_string(),
        });
    }
    let Format::TypeName(qualified_name) = format else {
        return None;
    };
    Some(if config.is_enum(qualified_name) {
        let function = naming::enum_function(naming::DESERIALIZE, qualified_name);
        format!("{function}(deserializer)")
    } else {
        let type_name = qualified_name.format(ToUpperCamelCase::to_upper_camel_case, ".");
        format!("{type_name}.deserialize(deserializer)")
    })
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
fn write_deserialize(
    w: &mut dyn IndentWrite,
    field_name: Option<&str>,
    format: &Format,
    locals: &mut Locals,
    config: &CodeGeneratorConfig,
) -> io::Result<()> {
    // The start of the statement: a binding, or a return.
    let lead = field_name.map_or_else(|| "return ".to_string(), |name| format!("const {name} = "));
    // A leaf or a named type is one expression.
    if let Some(expr) = deserialize_simple_expr(format, config) {
        return writeln!(w, "{lead}{expr};");
    }
    match format {
        Format::Option(inner) => {
            write!(
                w,
                "{lead}deserializeOption(deserializer, (deserializer) => "
            )?;
            indent::expr_block(w, |w| {
                write_deserialize(w, None, inner, &mut Locals::default(), config)
            })?;
            writeln!(w, ");")
        }

        Format::Seq(inner) => {
            write!(w, "{lead}deserializeArray(deserializer, (deserializer) => ")?;
            indent::expr_block(w, |w| {
                write_deserialize(w, None, inner, &mut Locals::default(), config)
            })?;
            writeln!(w, ");")
        }

        Format::Set(inner) => {
            write!(w, "{lead}deserializeSet(deserializer, (deserializer) => ")?;
            indent::expr_block(w, |w| {
                write_deserialize(w, None, inner, &mut Locals::default(), config)
            })?;
            writeln!(w, ");")
        }

        Format::Map { key, value } => {
            write!(w, "{lead}deserializeMap(deserializer, (deserializer) => ")?;
            indent::expr_block(w, |w| {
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
            writeln!(w, "{lead}[{fields_joined}] as [{type_str}];")
        }

        Format::TupleArray { content, size } => {
            write!(
                w,
                "{lead}deserializeTupleArray(deserializer, {size}, (deserializer) => "
            )?;
            // Typed as a one-element tuple, which `[item]` alone is not
            // inferred as.
            let item_type = render_type(content, config);
            indent::expr_block(w, |w| {
                let mut locals = Locals::new(["item".to_string()]);
                write_deserialize(w, Some("item"), content, &mut locals, config)?;
                writeln!(w, "return [item] as [{item_type}];")
            })?;
            writeln!(w, ");")
        }

        _ => unreachable!("leaf and named formats are handled above"),
    }
}

#[cfg(test)]
#[path = "typescript_tests.rs"]
mod tests;
