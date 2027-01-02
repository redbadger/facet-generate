//! `EmitterPlugin<TypeScript>` implementation for the [`JsonPlugin`].
//!
//! Every generated type converts to and from the plain JSON value
//! `serde_json` gives the same Rust type, and `JSON.stringify` /
//! `JSON.parse` do the text — so JSON written on either side reads on the
//! other.
//!
//! # What this plugin handles
//!
//! | Extension point | What it provides |
//! |---|---|
//! | `imports` | `import * as $json from "./serde/json";` |
//! | `type_body` | static `toJson` / `fromJson` and `jsonSerialize` / `jsonDeserialize` on a class |
//! | `type_items` | the functions `toJson{Enum}`, `fromJson{Enum}`, `jsonSerialize{Enum}` and `jsonDeserialize{Enum}` of an enum |
//! | `runtime_files` | `serde/json.ts` |
//!
//! A class's methods are static, so that the plain object an internally
//! tagged variant spreads a struct into (`{ type: "V", ...point }`) is
//! written the same way as the struct itself.
//!
//! # Wire format
//!
//! | Rust | JSON |
//! |---|---|
//! | struct with named fields | object keyed by the field's (renamed) Rust name |
//! | unit struct, `()` | `null` |
//! | newtype struct | the inner value |
//! | tuple struct, tuple | array |
//! | `Option<T>` | `null` or the value (a missing key reads as `null`) |
//! | `Vec<T>`, `[T; N]`, sets, bytes | array |
//! | map | object, with integer, boolean and newtype keys written as strings |
//! | `char`, `Uuid` | string |
//! | 64- and 128-bit integer | number, written and read exactly |
//! | float | number, always with a fraction or an exponent; `null` when not finite |
//! | enum | externally tagged — `"Unit"`, `{"NewType": …}`, `{"Tuple": […]}`, `{"Struct": {…}}` — or internally / adjacently tagged per `#[facet(tag, content)]` |
//!
//! The generated code reaches the runtime only through the `$json` import,
//! which no generated name can shadow, and names no global itself.

use heck::ToUpperCamelCase;

use crate::generation::{
    CodeGeneratorConfig, GenerationError, SERDE_NAMESPACE,
    code::{Code, code},
    plugin::{EmitContext, EmitterPlugin, Item, RuntimeFile},
    shape::Shape,
    typescript::{TypeScript, code, naming, tag_field_name},
};
use crate::reflection::format::{
    ContainerFormat, EnumFormat, EnumTagging, Format, Named, QualifiedTypeName, VariantFormat,
};

use super::JsonPlugin;

/// The binding the generated code imports the runtime under.
const JSON: &str = "$json";

/// The parameter or the local of the generated functions that write a value.
const VALUE: Code = code! { value };

/// The value that a newtype struct or a newtype variant holds.
const NEWTYPE_VALUE: Code = code! { value.value };

/// The parameter of the generated functions that read a value.
const SOURCE: Code = code! { json };

/// The local that holds the content of an enum variant.
const CONTENT: Code = code! { content };

/// The local that holds an object whose fields the generated code reads.
const OBJ: Code = code! { obj };

/// The JSON of a value that holds nothing.
const NULL: Code = code! { null };

// ---------------------------------------------------------------------------
// EmitterPlugin implementation
// ---------------------------------------------------------------------------

impl EmitterPlugin<TypeScript> for JsonPlugin {
    fn imports(&self, config: &CodeGeneratorConfig) -> Vec<String> {
        let serde = config.external_packages().get(SERDE_NAMESPACE).map_or_else(
            || "./serde".to_string(),
            crate::generation::typescript::import_path,
        );
        vec![format!(r#"import * as {JSON} from "{serde}/json";"#)]
    }

    fn runtime_files(&self) -> Vec<RuntimeFile> {
        vec![RuntimeFile {
            relative_path: "serde/json.ts".to_string(),
            contents: include_bytes!("../../../runtime/typescript-json/serde/json.ts").to_vec(),
        }]
    }

    fn type_body(&self, ctx: &EmitContext) -> Code {
        let codec = Codec { config: ctx.config };
        match ctx.container.format {
            ContainerFormat::Enum(..) => Code::default(),
            format => codec.class_methods(ctx.name(), format),
        }
    }

    /// Returns the functions `toJson{Enum}`, `fromJson{Enum}`,
    /// `jsonSerialize{Enum}` and `jsonDeserialize{Enum}` of an enum.
    fn type_items(&self, ctx: &EmitContext) -> Result<Vec<Item>, GenerationError> {
        let ContainerFormat::Enum(EnumFormat {
            variants, tagging, ..
        }) = ctx.container.format
        else {
            return Ok(vec![]);
        };
        let codec = Codec { config: ctx.config };
        let variants: Vec<_> = variants.values().collect();
        Ok(codec.enum_functions(ctx.name(), &variants, tagging))
    }
}

// ---------------------------------------------------------------------------
// Literals and property access
// ---------------------------------------------------------------------------

/// The key of an object-literal entry holding the JSON field `name`.
///
/// Quoted, as it is a wire name. The key of `__proto__` is computed, as in
/// [`code::property_key`].
fn json_key(name: &str) -> Code {
    if name == "__proto__" {
        code::property_key(name)
    } else {
        code::string_literal(name)
    }
}

// ---------------------------------------------------------------------------
// Code generation
// ---------------------------------------------------------------------------

/// Makes the expressions that convert TypeScript values to and from JSON.
struct Codec<'a> {
    config: &'a CodeGeneratorConfig,
}

impl Codec<'_> {
    /// `Type` or `Namespace.Type`, for a struct.
    fn class(name: &QualifiedTypeName) -> Code {
        Code::raw(name.format(ToUpperCamelCase::to_upper_camel_case, "."))
    }

    fn render(&self, format: &Format) -> Code {
        code::render_type(format, self.config)
    }

    /// Whether a value of `format` is its own JSON value.
    fn is_plain(format: &Format) -> bool {
        match format {
            Format::Bool
            | Format::I8
            | Format::I16
            | Format::I32
            | Format::U8
            | Format::U16
            | Format::U32
            | Format::Char
            | Format::Str
            | Format::Uuid => true,
            Format::Option(inner) | Format::Seq(inner) | Format::Set(inner) => {
                Self::is_plain(inner)
            }
            _ => false,
        }
    }

    /// The expression converting `expr`, a value of `format`, to JSON.
    fn write_json(&self, format: &Format, expr: &Code, depth: usize) -> Code {
        let json = runtime();
        match format {
            f if Self::is_plain(f) => expr.clone(),
            Format::TypeName(name) if self.config.is_enum(name) => {
                let to_json = Code::raw(naming::enum_function(naming::TO_JSON, name));
                code! { $to_json($expr) }
            }
            Format::TypeName(name) => {
                let class = Self::class(name);
                code! { $class.toJson($expr) }
            }
            Format::Unit => NULL,
            Format::I64 | Format::I128 | Format::U64 | Format::U128 => {
                code! { $json.writeBigInt($expr) }
            }
            Format::F32 | Format::F64 => code! { $json.writeFloat($expr) },
            Format::Bytes => code! { $json.writeBytes($expr) },
            Format::Option(inner) => {
                let write_inner = self.write_json(inner, expr, depth);
                code! { ($expr === null ? null : $write_inner) }
            }
            Format::Seq(inner) | Format::Set(inner) => {
                let v = code! { v$depth };
                let write_item = self.write_json(inner, &v, depth + 1);
                code! { $expr.map(($v) => $write_item) }
            }
            Format::Map { key, value } => {
                let (k, v) = (code! { k$depth }, code! { v$depth });
                let write_key = self.write_key(key, &k, depth + 1);
                let write_value = self.write_json(value, &v, depth + 1);
                code! { $json.writeMap($expr, ($k) => $write_key, ($v) => $write_value) }
            }
            Format::Tuple(formats) => self.write_json_array(
                formats
                    .iter()
                    .enumerate()
                    .map(|(i, f)| (f, code! { $expr[$i] })),
                depth,
            ),
            Format::TupleArray { content, .. } => {
                let v = code! { v$depth };
                let write_item = self.write_json(content, &code! { $v[0] }, depth + 1);
                code! { $expr.map(($v) => $write_item) }
            }
            _ => unreachable!("plain formats are handled above"),
        }
    }

    /// `[…]`, the JSON of each `(format, expr)` element.
    fn write_json_array<'f>(
        &self,
        elements: impl Iterator<Item = (&'f Format, Code)>,
        depth: usize,
    ) -> Code {
        let items: Vec<Code> = elements
            .map(|(f, expr)| self.write_json(f, &expr, depth))
            .collect();
        code! { [$(items ", ")] }
    }

    /// The expression for the object key of `expr`, a map key of `format`.
    fn write_key(&self, format: &Format, expr: &Code, depth: usize) -> Code {
        match format {
            Format::Str | Format::Char | Format::Uuid => expr.clone(),
            Format::Bool
            | Format::I8
            | Format::I16
            | Format::I32
            | Format::I64
            | Format::I128
            | Format::U8
            | Format::U16
            | Format::U32
            | Format::U64
            | Format::U128 => code!("`${«expr»}`"),
            _ => {
                let json = runtime();
                let write_value = self.write_json(format, expr, depth);
                code! { $json.writeKey($write_value) }
            }
        }
    }

    /// The runtime reader of a leaf format, if it has one.
    const fn leaf_reader(format: &Format) -> Option<Code> {
        Some(match format {
            Format::Unit => code! { readUnit },
            Format::Bool => code! { readBool },
            Format::I8 => code! { readI8 },
            Format::I16 => code! { readI16 },
            Format::I32 => code! { readI32 },
            Format::I64 => code! { readI64 },
            Format::I128 => code! { readI128 },
            Format::U8 => code! { readU8 },
            Format::U16 => code! { readU16 },
            Format::U32 => code! { readU32 },
            Format::U64 => code! { readU64 },
            Format::U128 => code! { readU128 },
            Format::F32 => code! { readF32 },
            Format::F64 => code! { readF64 },
            Format::Char => code! { readChar },
            Format::Str => code! { readStr },
            Format::Bytes => code! { readBytes },
            _ => return None,
        })
    }

    /// The expression reading a value of `format` from `expr`, a JSON value.
    fn read_json(&self, format: &Format, expr: &Code, depth: usize) -> Code {
        let json = runtime();
        if let Some(reader) = Self::leaf_reader(format) {
            return code! { $json.$reader($expr) };
        }
        match format {
            Format::TypeName(name) if self.config.is_enum(name) => {
                let from_json = Code::raw(naming::enum_function(naming::FROM_JSON, name));
                code! { $from_json($expr) }
            }
            Format::TypeName(name) => {
                let class = Self::class(name);
                code! { $class.fromJson($expr) }
            }
            Format::Uuid => code! { $json.readUuid($expr) as Uuid },
            Format::Option(inner) => {
                let read_inner = self.reader(inner, depth);
                code! { $json.readOption($expr, $read_inner) }
            }
            Format::Seq(inner) | Format::Set(inner) => {
                let read_item = self.reader(inner, depth);
                code! { $json.readSeq($expr, $read_item) }
            }
            Format::Map { key, value } => {
                let k = code! { k$depth };
                let read_key = self.read_key(key, &k, depth + 1);
                let read_value = self.reader(value, depth);
                code! { $json.readMap($expr, ($k) => $read_key, $read_value) }
            }
            Format::Tuple(formats) => self.read_tuple(formats, expr, depth),
            Format::TupleArray { content, size } => {
                let j = code! { j$depth };
                let ty = self.render(content);
                let read_item = self.read_json(content, &j, depth + 1);
                code! { $json.readSeq($expr, ($j): [$ty] => [$read_item], $size) }
            }
            _ => unreachable!("leaf formats are handled above"),
        }
    }

    /// `$json.readTuple<[…]>(expr, […])`: an array of exactly one element of
    /// each of `formats`.
    fn read_tuple(&self, formats: &[Format], expr: &Code, depth: usize) -> Code {
        let json = runtime();
        let types: Vec<Code> = formats.iter().map(|f| self.render(f)).collect();
        let readers: Vec<Code> = formats.iter().map(|f| self.reader(f, depth)).collect();
        code! { $json.readTuple<[$(types ", ")]>($expr, [$(readers ", ")]) }
    }

    /// A function reading a value of `format` from its JSON value.
    fn reader(&self, format: &Format, depth: usize) -> Code {
        if let Some(reader) = Self::leaf_reader(format) {
            let json = runtime();
            return code! { $json.$reader };
        }
        match format {
            Format::TypeName(name) if self.config.is_enum(name) => {
                Code::raw(naming::enum_function(naming::FROM_JSON, name))
            }
            Format::TypeName(name) => {
                let class = Self::class(name);
                code! { $class.fromJson }
            }
            _ => {
                let j = code! { j$depth };
                let read_value = self.read_json(format, &j, depth + 1);
                code! { ($j) => $read_value }
            }
        }
    }

    /// The expression reading a map key of `format` from `expr`, an object
    /// key.
    fn read_key(&self, format: &Format, expr: &Code, depth: usize) -> Code {
        let json = runtime();
        match format {
            Format::Str => expr.clone(),
            Format::Char | Format::Uuid => self.read_json(format, expr, depth),
            Format::Bool
            | Format::I8
            | Format::I16
            | Format::I32
            | Format::I64
            | Format::I128
            | Format::U8
            | Format::U16
            | Format::U32
            | Format::U64
            | Format::U128 => self.read_json(format, &code! { $json.keyLiteral($expr) }, depth),
            _ => {
                let read_value = self.reader(format, depth);
                code! { $json.readKey($expr, $read_value) }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Structs
    // -----------------------------------------------------------------------

    /// The `toJson` / `fromJson` and `jsonSerialize` / `jsonDeserialize`
    /// static methods of the class `name`.
    ///
    /// They start with a blank line, which comes after the constructor.
    fn class_methods(&self, name: &str, format: &ContainerFormat) -> Code {
        let json = runtime();
        let to_json = self.class_to_json(format);
        let from_json = self.class_from_json(name, format);
        let name = code::type_name(name);

        code! {

            static toJson(value: $name): $json.JsonValue {
                return $to_json;
            }

            static fromJson(json: unknown): $name {
                $from_json
            }

            static jsonSerialize(value: $name): string {
                return $json.stringify($name.toJson(value));
            }

            static jsonDeserialize(text: string): $name {
                return $name.fromJson($json.parse(text));
            }
        }
    }

    /// The JSON of the class instance `value`, whose container is `format`.
    fn class_to_json(&self, format: &ContainerFormat) -> Code {
        match format {
            ContainerFormat::UnitStruct(_) => NULL,
            ContainerFormat::NewTypeStruct(inner, _) => self.write_json(inner, &NEWTYPE_VALUE, 0),
            ContainerFormat::TupleStruct(formats, _) => {
                let elements = Shape::Tuple(formats)
                    .member_refs()
                    .into_iter()
                    .map(|(member, f)| (f, code::member(&VALUE, &member)));
                self.write_json_array(elements, 0)
            }
            ContainerFormat::Struct(fields, _) => object(&self.json_entries(fields, &VALUE)),
            ContainerFormat::Enum(..) => unreachable!("an enum is not a class"),
        }
    }

    /// The statements that read an instance of the class `name` from `json`.
    fn class_from_json(&self, name: &str, format: &ContainerFormat) -> Code {
        let what = code::string_literal(name);
        let class = code::type_name(name);
        match format {
            ContainerFormat::UnitStruct(_) => {
                let json = runtime();
                code! {
                    $json.readUnitStruct(json, $what);
                    return new $class();
                }
            }
            ContainerFormat::NewTypeStruct(inner, _) => {
                let value = self.read_json(inner, &SOURCE, 0);
                code! { return new $class($value); }
            }
            ContainerFormat::TupleStruct(formats, _) => {
                let items = self.read_tuple(formats, &SOURCE, 0);
                code! { return new $class(...$items); }
            }
            ContainerFormat::Struct(fields, _) => {
                let read_object = read_object(fields, &SOURCE, &what);
                if fields.is_empty() {
                    return code! {
                        $read_object
                        return new $class();
                    };
                }
                let arguments: Vec<Code> =
                    fields.iter().map(|f| self.read_field(&OBJ, f)).collect();
                code! {
                    $read_object
                    return new $class(
                        $(arguments ",\n"),
                    );
                }
            }
            ContainerFormat::Enum(..) => unreachable!("an enum is not a class"),
        }
    }

    /// The entry of a JSON object for each of `fields` of `owner`, under its
    /// wire name.
    fn json_entries(&self, fields: &[Named<Format>], owner: &Code) -> Vec<Code> {
        fields
            .iter()
            .map(|field| {
                let value = code::member(owner, &field.name);
                json_entry(&field.name, &self.write_json(&field.value, &value, 0))
            })
            .collect()
    }

    /// The expression reading `field` from the object `obj`.
    fn read_field(&self, obj: &Code, field: &Named<Format>) -> Code {
        let json = runtime();
        let key = code::string_literal(&field.name);
        self.read_json(&field.value, &code! { $json.field($obj, $key) }, 0)
    }

    // -----------------------------------------------------------------------
    // Enums
    // -----------------------------------------------------------------------

    /// The functions `toJson{Enum}`, `fromJson{Enum}`, `jsonSerialize{Enum}` and
    /// `jsonDeserialize{Enum}`, each in an item.
    fn enum_functions(
        &self,
        name: &str,
        variants: &[&Named<VariantFormat>],
        tagging: &EnumTagging,
    ) -> Vec<Item> {
        let json = runtime();
        let [to_json, from_json, json_serialize, json_deserialize] = [
            naming::TO_JSON,
            naming::FROM_JSON,
            naming::JSON_SERIALIZE,
            naming::JSON_DESERIALIZE,
        ]
        .map(|prefix| Code::raw(naming::enum_function_name(prefix, name)));
        let to_json_body = self.enum_to_json(name, variants, tagging);
        let from_json_body = self.enum_from_json(name, variants, tagging);
        let name = code::type_name(name);

        let to_json_function = code! {
            export function $to_json(value: $name): $json.JsonValue {
                $to_json_body
            }
        };
        let from_json_function = code! {
            export function $from_json(json: unknown): $name {
                $from_json_body
            }
        };
        let json_serialize_function = code! {
            export function $json_serialize(value: $name): string {
                return $json.stringify($to_json(value));
            }
        };
        let json_deserialize_function = code! {
            export function $json_deserialize(text: string): $name {
                return $from_json($json.parse(text));
            }
        };
        vec![
            Item::function(to_json.as_str(), to_json_function),
            Item::function(from_json.as_str(), from_json_function),
            Item::function(json_serialize.as_str(), json_serialize_function),
            Item::function(json_deserialize.as_str(), json_deserialize_function),
        ]
    }

    /// The statements that return the JSON of `value`, a value of the enum
    /// `name`.
    fn enum_to_json(
        &self,
        name: &str,
        variants: &[&Named<VariantFormat>],
        tagging: &EnumTagging,
    ) -> Code {
        let json = runtime();
        let what = code::string_literal(name);
        let throw = code! { throw $json.unknownVariant($what, value); };
        if variants.is_empty() {
            return throw;
        }
        let tag = code::member(&VALUE, tag_field_name(tagging));
        let cases: Vec<Code> = variants
            .iter()
            .map(|variant| {
                let name = code::string_literal(&variant.name);
                let value = self.variant_to_json(variant, tagging);
                code! { case $name: return $value; }
            })
            .collect();

        code! {
            switch ($tag) {
                $cases
                default: $throw
            }
        }
    }

    /// The statements that read a value of the enum `name` from `json`.
    fn enum_from_json(
        &self,
        name: &str,
        variants: &[&Named<VariantFormat>],
        tagging: &EnumTagging,
    ) -> Code {
        let json = runtime();
        let what = code::string_literal(name);
        let units: Vec<Code> = variants
            .iter()
            .filter(|v| matches!(v.value, VariantFormat::Unit))
            .map(|v| code::string_literal(&v.name))
            .collect();
        // The local that holds the content of the variant, and the call that
        // reads it.
        let (content, read) = match tagging {
            EnumTagging::External => (
                CONTENT,
                code! { $json.readExternal(json, $what, [$(units ", ")]) },
            ),
            EnumTagging::Internal { tag } => {
                let tag = code::string_literal(tag);
                (OBJ, code! { $json.readInternal(json, $tag, $what) })
            }
            EnumTagging::Adjacent { tag, content } => {
                let (tag, content) = (code::string_literal(tag), code::string_literal(content));
                (
                    CONTENT,
                    code! { $json.readAdjacent(json, $tag, $content, $what, [$(units ", ")]) },
                )
            }
        };
        let read_variant = if units.len() == variants.len() {
            code! { const [variant] = $read; }
        } else {
            code! { const [variant, $content] = $read; }
        };
        let throw = code! { throw $json.unknownVariant($what, variant); };
        if variants.is_empty() {
            return code! {
                $read_variant
                $throw
            };
        }
        let cases: Vec<Code> = variants
            .iter()
            .map(|variant| {
                let tag = code::string_literal(&variant.name);
                let read = self.variant_from_json(name, variant, tagging, &content);
                code! { case $tag: $read }
            })
            .collect();

        code! {
            $read_variant
            switch (variant) {
                $cases
                default: $throw
            }
        }
    }

    /// The JSON of the variant `variant` held in `value`.
    fn variant_to_json(&self, variant: &Named<VariantFormat>, tagging: &EnumTagging) -> Code {
        let json = runtime();
        let name = code::string_literal(&variant.name);
        // The TypeScript value holding the variant's content. An adjacently
        // tagged tuple variant holds its elements in an array.
        let (holder, adjacent) = match tagging {
            EnumTagging::Adjacent { content, .. } => (code::member(&VALUE, content), true),
            _ => (VALUE, false),
        };
        let content = match &variant.value {
            VariantFormat::Unit => None,
            VariantFormat::NewType(inner) => Some(match (tagging, inner.as_ref()) {
                (EnumTagging::Adjacent { .. }, f) => self.write_json(f, &holder, 0),
                // The emitter spreads a named type into the variant. An
                // externally tagged enum writes a unit variant as an object.
                // A newtype struct that wraps such an enum does the same.
                (EnumTagging::Internal { .. }, f @ Format::TypeName(name)) => {
                    let payload = self.write_json(f, &VALUE, 0);
                    if self.config.external_unit_variants(name).is_some() {
                        code! { $json.writeExternalInTag($payload) }
                    } else {
                        payload
                    }
                }
                (_, f) => self.write_json(f, &NEWTYPE_VALUE, 0),
            }),
            VariantFormat::Tuple(formats) => {
                let elements = Shape::Tuple(formats)
                    .member_refs()
                    .into_iter()
                    .enumerate()
                    .map(|(i, (member, f))| {
                        let element = if adjacent {
                            code! { $holder[$i] }
                        } else {
                            code::member(&holder, &member)
                        };
                        (f, element)
                    });
                Some(self.write_json_array(elements, 0))
            }
            VariantFormat::Struct(fields) => {
                let mut entries = self.json_entries(fields, &holder);
                if let EnumTagging::Internal { tag } = tagging {
                    entries.insert(0, json_entry(tag, &name));
                    return object(&entries);
                }
                Some(object(&entries))
            }
        };

        match (tagging, content) {
            (EnumTagging::External, None) => name,
            (EnumTagging::External, Some(content)) => {
                compact_object(&[json_entry(&variant.name, &content)])
            }
            (EnumTagging::Internal { tag } | EnumTagging::Adjacent { tag, .. }, None) => {
                compact_object(&[json_entry(tag, &name)])
            }
            (EnumTagging::Internal { tag }, Some(content)) => {
                let tag = code::string_literal(tag);
                code! { $json.writeTagged($tag, $name, $content) }
            }
            (EnumTagging::Adjacent { tag, content: key }, Some(content)) => {
                compact_object(&[json_entry(tag, &name), json_entry(key, &content)])
            }
        }
    }

    /// The statement or the block that returns the variant `variant`, read
    /// from the local `content`: the variant's JSON content, or the whole
    /// object if the enum is internally tagged.
    fn variant_from_json(
        &self,
        enum_name: &str,
        variant: &Named<VariantFormat>,
        tagging: &EnumTagging,
        content: &Code,
    ) -> Code {
        let tag_key = code::property_key(tag_field_name(tagging));
        let tag_value = code::string_literal(&variant.name);
        let tag_entry = code! { $tag_key: $tag_value };
        let (internal, adjacent) = match tagging {
            EnumTagging::External => (None, None),
            EnumTagging::Internal { tag } => (Some(code::string_literal(tag)), None),
            EnumTagging::Adjacent { content, .. } => (None, Some(code::property_key(content))),
        };
        // The JSON content, which an internally tagged variant shares with
        // its tag.
        let untagged = internal.as_ref().map_or_else(
            || content.clone(),
            |tag| {
                let json = runtime();
                code! { $json.untag($content, $tag) }
            },
        );

        match &variant.value {
            VariantFormat::Unit => code! { return { $tag_entry }; },
            VariantFormat::NewType(inner) if internal.is_some() && self.is_unit_payload(inner) => {
                self.internal_unit_from_json(enum_name, &variant.name, inner, &tag_entry, &untagged)
            }
            VariantFormat::NewType(inner) => {
                let value = self.read_json(inner, &untagged, 0);
                match (adjacent, inner.as_ref()) {
                    (Some(key), _) => code! { return { $tag_entry, $key: $value }; },
                    (None, Format::TypeName(_)) if internal.is_some() => {
                        code! { return { $tag_entry, ...$value }; }
                    }
                    (None, _) => code! { return { $tag_entry, value: $value }; },
                }
            }
            VariantFormat::Tuple(formats) => {
                let items = self.read_tuple(formats, &untagged, 0);
                if let Some(key) = adjacent {
                    return code! { return { $tag_entry, $key: $items }; };
                }
                let members: Vec<Code> = Shape::Tuple(formats)
                    .member_refs()
                    .into_iter()
                    .enumerate()
                    .map(|(i, (member, _))| {
                        let member = Code::raw(member);
                        code! { $member: items[$i] }
                    })
                    .collect();
                code! {
                    {
                        const items = $items;
                        return { $tag_entry, $(members ", ") };
                    }
                }
            }
            VariantFormat::Struct(fields) => {
                let obj = if internal.is_some() { content } else { &OBJ };
                let properties: Vec<Code> = fields
                    .iter()
                    .map(|field| {
                        let key = code::property_key(&field.name);
                        let value = self.read_field(obj, field);
                        code! { $key: $value, }
                    })
                    .collect();
                let return_variant = if let Some(key) = adjacent {
                    code! {
                        return {
                            $tag_entry,
                            $key: {
                                $properties
                            },
                        };
                    }
                } else {
                    code! {
                        return {
                            $tag_entry,
                            $properties
                        };
                    }
                };
                if internal.is_some() {
                    return return_variant;
                }
                let what = code::string_literal(&format!("{enum_name}::{}", variant.name));
                let read_object = read_object(fields, content, &what);
                code! {
                    {
                        $read_object
                        $return_variant
                    }
                }
            }
        }
    }

    /// Whether `format` is `()`, or a newtype struct that wraps `()` directly
    /// or through a chain of newtype structs. As the payload of an internally
    /// tagged variant, Rust writes it as nothing in the object of the tag, and
    /// reads it only from an object that holds the tag alone.
    fn is_unit_payload(&self, format: &Format) -> bool {
        match format {
            Format::Unit => true,
            Format::TypeName(name) => self.config.unit_newtypes(name).is_some(),
            _ => false,
        }
    }

    /// `{ … }`, which reads the variant `variant_name` of the internally tagged
    /// enum `enum_name`, when its payload `inner` is `()` or a chain of newtype
    /// structs over `()` (see [`Self::is_unit_payload`]). The block checks that
    /// `untagged`, the object without its tag, is empty. Then the payload's
    /// reader reads `null` as `()`, through each newtype struct in the chain.
    ///
    /// The block names the globals through `globalThis`, because a type of the
    /// module can hide them. It uses only the runtime calls of 0.23.0, so the
    /// code also builds with a runtime that 0.23.0 generated.
    fn internal_unit_from_json(
        &self,
        enum_name: &str,
        variant_name: &str,
        inner: &Format,
        tag_entry: &Code,
        untagged: &Code,
    ) -> Code {
        let message = code::string_literal(&format!(
            "{enum_name}.{variant_name} holds (): its object must hold only the tag"
        ));
        let value = self.read_json(inner, &NULL, 0);
        let payload = match inner {
            Format::TypeName(_) => code! { ...$value },
            _ => code! { value: $value },
        };

        code! {
            {
                if (globalThis.Object.keys($untagged).length !== 0) {
                    throw new globalThis.Error($message);
                }
                return { $tag_entry, $payload };
            }
        }
    }
}

/// The binding of the runtime, [`JSON`]. In a block, a `$json` hole for it
/// looks the same as the code that it generates.
fn runtime() -> Code {
    Code::raw(JSON)
}

/// Reads the object `source` into the local `obj`, or, when there are no
/// `fields` to read from it, only checks that `source` is an object.
fn read_object(fields: &[Named<Format>], source: &Code, what: &Code) -> Code {
    let json = runtime();
    if fields.is_empty() {
        code! { $json.readObject($source, $what); }
    } else {
        code! { const obj = $json.readObject($source, $what); }
    }
}

/// The entry of an object literal that holds the expression `value` under the
/// wire name `name`.
fn json_entry(name: &str, value: &Code) -> Code {
    let key = json_key(name);
    code! { $key: $value }
}

/// An object literal with each of `entries` on its own line.
fn object(entries: &[Code]) -> Code {
    if entries.is_empty() {
        return code! { {} };
    }
    code! {
        {
            $(entries ",\n"),
        }
    }
}

/// An object literal, on one line when every one of `entries` is.
fn compact_object(entries: &[Code]) -> Code {
    if entries.iter().any(|entry| entry.as_str().contains('\n')) {
        return object(entries);
    }
    code! { { $(entries ", ") } }
}

#[cfg(test)]
#[path = "typescript_tests.rs"]
mod tests;
