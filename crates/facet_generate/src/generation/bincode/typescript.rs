//! `EmitterPlugin<TypeScript>` implementation for the [`BincodePlugin`].
//!
//! Provides full type-body generation (serialize / deserialize methods), and
//! the functions that these methods call, for TypeScript Bincode code generation.
//!
//! # What this plugin handles
//!
//! | Extension point | What it provides |
//! |---|---|
//! | `type_body` | `serialize` / `deserialize` methods for structs and enums |
//! | `type_items` | the functions `serialize{Enum}` and `deserialize{Enum}` of an enum |
//! | `module_items` | the functions that the methods call (`serializeArray`, `deserializeArray`, …), and the constant `HEX` |
//!
//! # TypeScript serialize/deserialize pattern
//!
//! Each type is written and read through the runtime's `Serializer` /
//! `Deserializer` interfaces, field by field in declaration order and an enum
//! variant by its index, as bincode lays them out.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use heck::ToUpperCamelCase;

use crate::generation::{
    CodeGeneratorConfig, Feature, GenerationError, SERDE_NAMESPACE,
    code::{Code, code},
    item::FixedItem,
    naming::qualify_builtins,
    plugin::{EmitContext, EmitterPlugin, Item, ModuleView, RuntimeFile},
    shape::Shape,
    typescript::{TypeScript, code, naming, tag_field_name},
};
use crate::reflection::format::{
    ContainerFormat, EnumFormat, EnumTagging, Format, Named, VariantFormat,
};

use super::{BincodePlugin, Leaf, leaf, wire_indexes};

/// The name of the enum or the map value that the generated code writes.
const VALUE: Code = code! { value };

/// Rewrite the builtin type names in the code of a [`FixedItem`] to their
/// `globalThis` form where the generated module shadows them.
fn qualified<'a>(src: &'a str, config: &CodeGeneratorConfig) -> Cow<'a, str> {
    qualify_builtins(src, naming::QUALIFIED, |name| naming::shadows(name, config))
}

// ---------------------------------------------------------------------------
// The fixed items of each feature
// ---------------------------------------------------------------------------

const LIST_OF_T: &[FixedItem] = &[
    FixedItem::function(
        "serializeArray",
        code! {
            function serializeArray<T>(
                value: T[],
                serializer: Serializer,
                serializeElement: (item: T, serializer: Serializer) => void,
            ): void {
                serializer.serializeLen(value.length);
                value.forEach((item) => {
                    serializeElement(item, serializer);
                });
            }
        },
    ),
    FixedItem::function(
        "deserializeArray",
        code! {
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
        },
    ),
];

const SET_OF_T: &[FixedItem] = &[
    FixedItem::function(
        "serializeSet",
        code! {
            function serializeSet<T>(
                value: T[],
                serializer: Serializer,
                serializeElement: (item: T, serializer: Serializer) => void,
            ): void {
                serializer.serializeLen(value.length);
                value.forEach((item) => {
                    serializeElement(item, serializer);
                });
            }
        },
    ),
    FixedItem::function(
        "deserializeSet",
        code! {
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
        },
    ),
];

const MAP_OF_T: &[FixedItem] = &[
    FixedItem::function(
        "serializeMap",
        code! {
            function serializeMap<K, V>(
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
        },
    ),
    FixedItem::function(
        "deserializeMap",
        code! {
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
        },
    ),
];

const OPTION_OF_T: &[FixedItem] = &[
    FixedItem::function(
        "serializeOption",
        code! {
            function serializeOption<T>(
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
        },
    ),
    FixedItem::function(
        "deserializeOption",
        code! {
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
        },
    ),
];

const TUPLE_ARRAY: &[FixedItem] = &[
    FixedItem::function(
        "serializeTupleArray",
        code! {
            function serializeTupleArray<T>(
                value: T[],
                serializer: Serializer,
                serializeElement: (item: T, serializer: Serializer) => void,
            ): void {
                value.forEach((item) => {
                    serializeElement(item, serializer);
                });
            }
        },
    ),
    FixedItem::function(
        "deserializeTupleArray",
        code! {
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
        },
    ),
];

const UUID: &[FixedItem] = &[
    FixedItem::constant("HEX", code!(r"const HEX = '0123456789abcdef';")),
    FixedItem::function(
        "uuidStringToBytes",
        code! {r"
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
        "},
    ),
    FixedItem::function(
        "bytesToUuidString",
        code! {r"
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
        "},
    ),
    FixedItem::function(
        "serializeUuid",
        code! {
            function serializeUuid(value: Uuid, serializer: Serializer): void {
                serializer.serializeBytes(uuidStringToBytes(value));
            }
        },
    ),
    FixedItem::function(
        "deserializeUuid",
        code! {
            function deserializeUuid(deserializer: Deserializer): Uuid {
                return bytesToUuidString(deserializer.deserializeBytes());
            }
        },
    ),
];

// Rust's `bincode` writes a `char` as its UTF-8 bytes with no length prefix,
// the first byte giving the length, which these write and read a byte at a
// time through the runtime's `u8` methods, so that an external serde package
// needs nothing new. A string that isn't exactly one Unicode scalar value is
// rejected. No enum's `serialize{Name}` function can be named like them, and
// `globalThis.String` is the global whatever the module declares or imports.
const CHAR: &[FixedItem] = &[
    FixedItem::function(
        "writeChar",
        code! {
            function writeChar(value: string, serializer: Serializer): void {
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
        },
    ),
    FixedItem::function(
        "readChar",
        code! {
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
        },
    ),
];

/// The items that the code for `feature` needs.
const fn items_for(feature: Feature) -> &'static [FixedItem] {
    match feature {
        Feature::ListOfT => LIST_OF_T,
        Feature::MapOfT => MAP_OF_T,
        Feature::OptionOfT => OPTION_OF_T,
        Feature::SetOfT => SET_OF_T,
        Feature::TupleArray => TUPLE_ARRAY,
        Feature::Char => CHAR,
        Feature::Uuid => UUID,
        Feature::BigInt | Feature::Bytes | Feature::Tuple(_) => &[],
    }
}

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

    /// The functions that read and write the generic containers, the UUIDs and
    /// the `char`s of the module, and the constant `HEX` that they use.
    fn module_items(&self, module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        let config = module.config();
        Ok(config
            .features()
            .iter()
            .flat_map(|feature| items_for(*feature))
            .map(|fixed| fixed.item(|source| qualified(source, config)))
            .collect())
    }

    fn type_body(&self, ctx: &EmitContext) -> Code {
        if matches!(ctx.container.format, ContainerFormat::Enum(_)) {
            // An enum is a union type, so its functions are items (see `type_items`).
            return Code::default();
        }
        class_methods(ctx.name(), &ctx.fields(), ctx.config)
    }

    /// Returns the functions `serialize{Enum}` and `deserialize{Enum}` of an
    /// enum.
    fn type_items(&self, ctx: &EmitContext) -> Result<Vec<Item>, GenerationError> {
        let ContainerFormat::Enum(EnumFormat {
            variants, tagging, ..
        }) = ctx.container.format
        else {
            return Ok(vec![]);
        };
        let name = ctx.name();
        Ok(vec![
            Item::function(
                naming::enum_function_name(naming::SERIALIZE, name),
                serialize_function(name, variants, tagging, ctx.config),
            ),
            Item::function(
                naming::enum_function_name(naming::DESERIALIZE, name),
                deserialize_function(name, variants, tagging, ctx.config),
            ),
        ])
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
fn class_methods(name: &str, fields: &[Named<Format>], config: &CodeGeneratorConfig) -> Code {
    let this = code! { this };
    let write_fields: Vec<Code> = fields
        .iter()
        .map(|field| {
            let property = code::member(&this, &field.name);
            serialize_statements(&property, &field.value, config)
        })
        .collect();
    let mut locals = Locals::new(fields.iter().map(|f| naming::binding(&f.name).into_owned()));
    let read_fields: Vec<Code> = fields
        .iter()
        .map(|field| {
            let local = naming::binding(&field.name);
            deserialize_statements(Some(&local), &field.value, &mut locals, config)
        })
        .collect();
    let name = code::type_name(name);
    let arguments: Vec<Code> = fields.iter().map(|f| code::param_name(&f.name)).collect();

    code! {

        public serialize(serializer: Serializer): void {
            $write_fields
        }

        static deserialize(deserializer: Deserializer): $name {
            $read_fields
            return new $name($(arguments ","));
        }
    }
}

// ---------------------------------------------------------------------------
// Functions of an enum
// ---------------------------------------------------------------------------

/// The function `serialize{Enum}`.
fn serialize_function(
    name: &str,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    tagging: &EnumTagging,
    config: &CodeGeneratorConfig,
) -> Code {
    let function = Code::raw(naming::enum_function_name(naming::SERIALIZE, name));
    let name = code::type_name(name);
    let tag_field = tag_field_name(tagging);
    let tag = code::member(&VALUE, tag_field);
    let any_tag = code::member(&code! { (value as any) }, tag_field);
    let error = builtin("Error", config);
    let throw = code! { throw new $error("Unknown variant: " + $any_tag); };

    // An enum with no variants has the type `never`, and `Optional<never>` is
    // `null`. So `serializeOption` gives this function a `null`, and the
    // parameter must accept it. A `never` has no tag to switch on (#383).
    if variants.is_empty() {
        return code! {
            export function $function(value: unknown, serializer: Serializer): void {
                $throw
            }
        };
    }
    let cases: Vec<Code> = wire_indexes(variants)
        .map(|(write, _, variant)| serialize_case(write, variant, tagging, config))
        .collect();

    code! {
        export function $function(value: $name, serializer: Serializer): void {
            switch ($tag) {
                $cases
                default: $throw
            }
        }
    }
}

/// The `case` that writes `variant` with the variant index `index`.
fn serialize_case(
    index: usize,
    variant: &Named<VariantFormat>,
    tagging: &EnumTagging,
    config: &CodeGeneratorConfig,
) -> Code {
    let tag = code::string_literal(&variant.name);
    let write_members = serialize_members(tagging, &variant.value, config);

    code! {
        case $tag: {
            serializer.serializeVariantIndex($index);
            $write_members
            break;
        }
    }
}

/// The function `deserialize{Enum}`.
fn deserialize_function(
    name: &str,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    tagging: &EnumTagging,
    config: &CodeGeneratorConfig,
) -> Code {
    let function = Code::raw(naming::enum_function_name(naming::DESERIALIZE, name));
    let name = code::type_name(name);
    let cases: Vec<Code> = wire_indexes(variants)
        .map(|(_, read, variant)| deserialize_case(read, variant, tagging, config))
        .collect();
    let unknown_index = unknown_index(&name, config);

    code! {
        export function $function(deserializer: Deserializer): $name {
            const index = deserializer.deserializeVariantIndex();
            switch (index) {
                $cases
                $unknown_index
            }
        }
    }
}

/// The `default` of the `switch` that reads a variant index of the enum `name`.
fn unknown_index(name: &Code, config: &CodeGeneratorConfig) -> Code {
    let error = builtin("Error", config);
    code!(r#"default: throw new «error»("Unknown variant index for «name»: " + index);"#)
}

/// The statements that write each member of a variant.
fn serialize_members(
    tagging: &EnumTagging,
    variant: &VariantFormat,
    config: &CodeGeneratorConfig,
) -> Vec<Code> {
    let shape = Shape::of_variant(variant);
    // The expression for each member of the variant, and its format.
    let members: Vec<(Code, &Format)> = match tagging {
        // The content property holds the value of a newtype, the array of a
        // tuple, or the object of a struct.
        EnumTagging::Adjacent { content, .. } => {
            let holder = code::member(&VALUE, content);
            match shape {
                Shape::NewType(format) => vec![(holder, format)],
                Shape::Tuple(formats) => formats
                    .iter()
                    .enumerate()
                    .map(|(i, format)| (code! { $holder[$i] }, format))
                    .collect(),
                Shape::Struct(fields) => fields
                    .iter()
                    .map(|field| (code::member(&holder, &field.name), &field.value))
                    .collect(),
                Shape::Unit | Shape::Enum(_) => vec![],
            }
        }
        // The variant holds its members itself.
        _ => shape
            .member_refs()
            .into_iter()
            .map(|(member, format)| (code::member(&VALUE, &member), format))
            .collect(),
    };
    members
        .iter()
        .map(|(expr, format)| serialize_statements(expr, format, config))
        .collect()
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
) -> Code {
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
            .map(|f| (naming::binding(&f.name).into_owned(), &f.value))
            .collect(),
    };
    // Each `case` block is a scope of its own.
    let mut scope = Locals::new(locals.iter().map(|(local, _)| local.clone()));
    let read_members: Vec<Code> = locals
        .iter()
        .map(|(local, format)| deserialize_statements(Some(local), format, &mut scope, config))
        .collect();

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

    code! {
        case $index: {
            $read_members
            return { $(properties ", ") };
        }
    }
}

// ---------------------------------------------------------------------------
// Serialize expressions and statements
// ---------------------------------------------------------------------------

/// Returns the bincode serialization statements for `value`, a TypeScript
/// expression of the type that `format` describes.
///
/// This is the same code that the plugin emits for a class property. Use it in
/// a plugin that serializes a value of a type from
/// [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of).
/// Insert the result in a block with [`code!`](crate::generation::code::code).
///
/// The type names in `format` must be in the emitter's spelling. A format from
/// [`EmitContext`] already is. A format from `format_of` is in registry
/// spelling, so requalify it first with
/// [`typescript::requalify_format`](crate::generation::typescript::requalify_format).
///
/// # Preconditions
///
/// A variable named `serializer`, of type `Serializer`, must be in scope at
/// the point of the emitted code.
///
/// The code does not manage the container depth. The caller must do that, as
/// the generated `serialize` methods do.
///
/// `config` must be the config of the module that is generated, because it
/// decides how a named type is serialized. An enum is a union, and goes through
/// its standalone `serialize{Name}` function. Every other type has a
/// `serialize` method. [`CodeGeneratorConfig::is_enum`] tells the two apart.
pub fn serialize_value(value: &Code, format: &Format, config: &CodeGeneratorConfig) -> Code {
    serialize_statements(value, format, config)
}

/// The statements that write `expr`, a value of `format`.
fn serialize_statements(expr: &Code, format: &Format, config: &CodeGeneratorConfig) -> Code {
    if let Some(leaf) = leaf(format) {
        return match leaf {
            Leaf::Plain(name) => {
                let name = Code::raw(name);
                code! { serializer.serialize$name($expr); }
            }
            Leaf::Char => code! { writeChar($expr, serializer); },
            Leaf::Uuid => code! { serializeUuid($expr, serializer); },
        };
    }
    match format {
        Format::TypeName(name) if config.is_enum(name) => {
            let function = Code::raw(naming::enum_function(naming::SERIALIZE, name));
            code! { $function($expr, serializer); }
        }
        Format::TypeName(_) => code! { $expr.serialize(serializer); },
        Format::Option(inner)
        | Format::Seq(inner)
        | Format::Set(inner)
        | Format::TupleArray { content: inner, .. } => {
            // The runtime function, the parameter of its callback, and the
            // value in that parameter.
            let (function, item, value) = match format {
                Format::Option(_) => ("serializeOption", "value", "value"),
                Format::Seq(_) => ("serializeArray", "item", "item"),
                Format::Set(_) => ("serializeSet", "item", "item"),
                _ => ("serializeTupleArray", "item", "item[0]"),
            };
            let (function, item) = (Code::raw(function), Code::raw(item));
            let write_item = serialize_statements(&Code::raw(value), inner, config);
            code! {
                $function($expr, serializer, ($item, serializer) => {
                    $write_item
                });
            }
        }
        Format::Map { key, value } => {
            let write_key = serialize_statements(&code! { key }, key, config);
            let write_value = serialize_statements(&VALUE, value, config);
            code! {
                serializeMap($expr, serializer, (key, value, serializer) => {
                    $write_key
                    $write_value
                });
            }
        }
        Format::Tuple(formats) => {
            let write_elements: Vec<Code> = formats
                .iter()
                .enumerate()
                .map(|(i, format)| serialize_statements(&code! { $expr[$i] }, format, config))
                .collect();
            code! { $write_elements }
        }
        _ => unreachable!("leaf formats are handled above"),
    }
}

// ---------------------------------------------------------------------------
// Deserialize expressions and statements
// ---------------------------------------------------------------------------

/// The expression that reads a leaf or a named type.
fn deserialize_simple_expr(format: &Format, config: &CodeGeneratorConfig) -> Code {
    if let Some(leaf) = leaf(format) {
        return match leaf {
            Leaf::Plain(name) => {
                let name = Code::raw(name);
                code! { deserializer.deserialize$name() }
            }
            Leaf::Char => code! { readChar(deserializer) },
            Leaf::Uuid => code! { deserializeUuid(deserializer) },
        };
    }
    let Format::TypeName(name) = format else {
        unreachable!("the caller handles each container")
    };
    if config.is_enum(name) {
        let function = Code::raw(naming::enum_function(naming::DESERIALIZE, name));
        code! { $function(deserializer) }
    } else {
        let class = Code::raw(name.format(ToUpperCamelCase::to_upper_camel_case, "."));
        code! { $class.deserialize(deserializer) }
    }
}

/// The names bound by `const` in one scope of a generated `deserialize`, so
/// that the locals holding a tuple's elements never collide with each other,
/// with another tuple's, or with a field's.
///
/// A struct body, an enum variant's `case` block and each callback passed to
/// a function such as `deserializeArray` is a scope of its own.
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

/// The statements that read a value of `format`: `const <name> = <expr>;`, or
/// `return <expr>;` if `name` is `None`.
///
/// `locals` holds the names already bound in the current scope, `name` among
/// them. A tuple's elements are bound as fresh locals in that scope.
fn deserialize_statements(
    name: Option<&str>,
    format: &Format,
    locals: &mut Locals,
    config: &CodeGeneratorConfig,
) -> Code {
    // The elements of a tuple are read before the statement.
    let mut read_elements = vec![];
    let value = match format {
        Format::Option(inner) | Format::Seq(inner) | Format::Set(inner) => {
            let function = Code::raw(match format {
                Format::Option(_) => "deserializeOption",
                Format::Seq(_) => "deserializeArray",
                _ => "deserializeSet",
            });
            let read_item = deserialize_statements(None, inner, &mut Locals::default(), config);
            code! {
                $function(deserializer, (deserializer) => {
                    $read_item
                })
            }
        }
        Format::Map { key, value } => {
            let mut locals = Locals::new(["key".to_string(), "value".to_string()]);
            let read_key = deserialize_statements(Some("key"), key, &mut locals, config);
            let read_value = deserialize_statements(Some("value"), value, &mut locals, config);
            code! {
                deserializeMap(deserializer, (deserializer) => {
                    $read_key
                    $read_value
                    return [key, value];
                })
            }
        }
        Format::Tuple(formats) => {
            // Every element is named before any is read, so a nested tuple's
            // elements take the names after them.
            let elements: Vec<String> = formats.iter().map(|_| locals.element()).collect();
            read_elements = elements
                .iter()
                .zip(formats)
                .map(|(element, format)| {
                    deserialize_statements(Some(element), format, locals, config)
                })
                .collect();
            let elements: Vec<Code> = elements.into_iter().map(Code::raw).collect();
            let types: Vec<Code> = formats
                .iter()
                .map(|format| code::render_type(format, config))
                .collect();
            code! { [$(elements ", ")] as [$(types ", ")] }
        }
        Format::TupleArray { content, size } => {
            let mut locals = Locals::new(["item".to_string()]);
            let read_item = deserialize_statements(Some("item"), content, &mut locals, config);
            // Typed as a one-element tuple, which `[item]` alone is not
            // inferred as.
            let item_type = code::render_type(content, config);
            code! {
                deserializeTupleArray(deserializer, $size, (deserializer) => {
                    $read_item
                    return [item] as [$item_type];
                })
            }
        }
        _ => deserialize_simple_expr(format, config),
    };
    let statement = if let Some(name) = name {
        let name = Code::raw(name);
        code! { const $name = $value; }
    } else {
        code! { return $value; }
    };
    // Most formats have no elements, so don't copy the statement for them.
    if read_elements.is_empty() {
        return statement;
    }
    code! {
        $read_elements
        $statement
    }
}

#[cfg(test)]
#[path = "typescript_tests.rs"]
mod tests;
