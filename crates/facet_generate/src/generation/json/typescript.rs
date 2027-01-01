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
//! | `after_type` | `toJson{Enum}` / `fromJson{Enum}` and `jsonSerialize{Enum}` / `jsonDeserialize{Enum}` beside an enum |
//! | `module_declarations` | those four functions of each enum, which the TypeScript check compares with the other names of the module |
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

use std::io;

use heck::ToUpperCamelCase;

use crate::generation::{
    CodeGeneratorConfig, SERDE_NAMESPACE,
    code::{Code, code},
    indent::IndentWrite,
    plugin::{EmitContext, EmitterPlugin, RuntimeFile},
    shape::Shape,
    typescript::{TypeScript, code, naming, render_type, tag_field_name},
};
use crate::reflection::format::{
    ContainerFormat, EnumFormat, EnumTagging, Format, Named, QualifiedTypeName, VariantFormat,
};

use super::JsonPlugin;

/// The binding the generated code imports the runtime under.
const JSON: &str = "$json";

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

    fn has_type_body(&self, _ctx: &EmitContext) -> bool {
        true
    }

    fn type_body(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        let codec = Codec { config: ctx.config };
        match ctx.container.format {
            ContainerFormat::Enum(..) => Ok(()),
            format => codec.class_methods(ctx.name(), format).write(w),
        }
    }

    /// `toJson{Enum}`, `fromJson{Enum}`, `jsonSerialize{Enum}` and
    /// `jsonDeserialize{Enum}` for each enum of the module, which
    /// [`after_type`](Self::after_type) writes.
    fn module_declarations(&self, config: &CodeGeneratorConfig) -> Vec<String> {
        naming::enum_functions(config, naming::JSON_ENUM_FUNCTIONS)
    }

    fn after_type(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        if let ContainerFormat::Enum(EnumFormat {
            variants, tagging, ..
        }) = ctx.container.format
        {
            let codec = Codec { config: ctx.config };
            let variants: Vec<_> = variants.values().collect();
            codec
                .enum_functions(ctx.name(), &variants, tagging)
                .write(w)?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Literals and property access
// ---------------------------------------------------------------------------

/// The key of an object-literal entry holding the JSON field `name`.
///
/// Quoted, as it is a wire name. The key of `__proto__` is computed, as in
/// [`naming::property_key`].
fn json_key(name: &str) -> String {
    if name == "__proto__" {
        naming::property_key(name).into_owned()
    } else {
        naming::string_literal(name)
    }
}

// ---------------------------------------------------------------------------
// Code generation
// ---------------------------------------------------------------------------

/// Writes the expressions converting TypeScript values to and from JSON.
struct Codec<'a> {
    config: &'a CodeGeneratorConfig,
}

impl Codec<'_> {
    /// `Type` or `Namespace.Type`, for a struct.
    fn class(name: &QualifiedTypeName) -> String {
        name.format(ToUpperCamelCase::to_upper_camel_case, ".")
    }

    fn render(&self, format: &Format) -> String {
        render_type(format, self.config)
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
    fn write_json(&self, format: &Format, expr: &str, depth: usize) -> String {
        match format {
            f if Self::is_plain(f) => expr.to_string(),
            Format::TypeName(name) if self.config.is_enum(name) => {
                format!("{}({expr})", naming::enum_function(naming::TO_JSON, name))
            }
            Format::TypeName(name) => format!("{}.toJson({expr})", Self::class(name)),
            Format::Unit => "null".to_string(),
            Format::I64 | Format::I128 | Format::U64 | Format::U128 => {
                format!("{JSON}.writeBigInt({expr})")
            }
            Format::F32 | Format::F64 => format!("{JSON}.writeFloat({expr})"),
            Format::Bytes => format!("{JSON}.writeBytes({expr})"),
            Format::Option(inner) => format!(
                "({expr} === null ? null : {})",
                self.write_json(inner, expr, depth)
            ),
            Format::Seq(inner) | Format::Set(inner) => {
                let v = format!("v{depth}");
                format!(
                    "{expr}.map(({v}) => {})",
                    self.write_json(inner, &v, depth + 1)
                )
            }
            Format::Map { key, value } => {
                let (k, v) = (format!("k{depth}"), format!("v{depth}"));
                format!(
                    "{JSON}.writeMap({expr}, ({k}) => {}, ({v}) => {})",
                    self.write_key(key, &k, depth + 1),
                    self.write_json(value, &v, depth + 1)
                )
            }
            Format::Tuple(formats) => self.write_json_array(
                formats
                    .iter()
                    .enumerate()
                    .map(|(i, f)| (f, format!("{expr}[{i}]"))),
                depth,
            ),
            Format::TupleArray { content, .. } => {
                let v = format!("v{depth}");
                format!(
                    "{expr}.map(({v}) => {})",
                    self.write_json(content, &format!("{v}[0]"), depth + 1)
                )
            }
            _ => unreachable!("plain formats are handled above"),
        }
    }

    /// `[…]`, the JSON of each `(format, expr)` element.
    fn write_json_array<'f>(
        &self,
        elements: impl Iterator<Item = (&'f Format, String)>,
        depth: usize,
    ) -> String {
        let items: Vec<String> = elements
            .map(|(f, expr)| self.write_json(f, &expr, depth))
            .collect();
        format!("[{}]", items.join(", "))
    }

    /// The expression for the object key of `expr`, a map key of `format`.
    fn write_key(&self, format: &Format, expr: &str, depth: usize) -> String {
        match format {
            Format::Str | Format::Char | Format::Uuid => expr.to_string(),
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
            | Format::U128 => format!("`${{{expr}}}`"),
            _ => format!("{JSON}.writeKey({})", self.write_json(format, expr, depth)),
        }
    }

    /// The runtime reader of a leaf format, if it has one.
    const fn leaf_reader(format: &Format) -> Option<&'static str> {
        Some(match format {
            Format::Unit => "readUnit",
            Format::Bool => "readBool",
            Format::I8 => "readI8",
            Format::I16 => "readI16",
            Format::I32 => "readI32",
            Format::I64 => "readI64",
            Format::I128 => "readI128",
            Format::U8 => "readU8",
            Format::U16 => "readU16",
            Format::U32 => "readU32",
            Format::U64 => "readU64",
            Format::U128 => "readU128",
            Format::F32 => "readF32",
            Format::F64 => "readF64",
            Format::Char => "readChar",
            Format::Str => "readStr",
            Format::Bytes => "readBytes",
            _ => return None,
        })
    }

    /// The expression reading a value of `format` from `expr`, a JSON value.
    fn read_json(&self, format: &Format, expr: &str, depth: usize) -> String {
        if let Some(reader) = Self::leaf_reader(format) {
            return format!("{JSON}.{reader}({expr})");
        }
        match format {
            Format::TypeName(name) if self.config.is_enum(name) => {
                format!("{}({expr})", naming::enum_function(naming::FROM_JSON, name))
            }
            Format::TypeName(name) => format!("{}.fromJson({expr})", Self::class(name)),
            Format::Uuid => format!("{JSON}.readUuid({expr}) as Uuid"),
            Format::Option(inner) => {
                format!("{JSON}.readOption({expr}, {})", self.reader(inner, depth))
            }
            Format::Seq(inner) | Format::Set(inner) => {
                format!("{JSON}.readSeq({expr}, {})", self.reader(inner, depth))
            }
            Format::Map { key, value } => {
                let k = format!("k{depth}");
                format!(
                    "{JSON}.readMap({expr}, ({k}) => {}, {})",
                    self.read_key(key, &k, depth + 1),
                    self.reader(value, depth)
                )
            }
            Format::Tuple(formats) => self.read_tuple(formats, expr, depth),
            Format::TupleArray { content, size } => {
                let j = format!("j{depth}");
                format!(
                    "{JSON}.readSeq({expr}, ({j}): [{}] => [{}], {size})",
                    self.render(content),
                    self.read_json(content, &j, depth + 1)
                )
            }
            _ => unreachable!("leaf formats are handled above"),
        }
    }

    /// `$json.readTuple<[…]>(expr, […])`: an array of exactly one element of
    /// each of `formats`.
    fn read_tuple(&self, formats: &[Format], expr: &str, depth: usize) -> String {
        let types: Vec<String> = formats.iter().map(|f| self.render(f)).collect();
        let readers: Vec<String> = formats.iter().map(|f| self.reader(f, depth)).collect();
        format!(
            "{JSON}.readTuple<[{}]>({expr}, [{}])",
            types.join(", "),
            readers.join(", ")
        )
    }

    /// A function reading a value of `format` from its JSON value.
    fn reader(&self, format: &Format, depth: usize) -> String {
        if let Some(reader) = Self::leaf_reader(format) {
            return format!("{JSON}.{reader}");
        }
        match format {
            Format::TypeName(name) if self.config.is_enum(name) => {
                naming::enum_function(naming::FROM_JSON, name)
            }
            Format::TypeName(name) => format!("{}.fromJson", Self::class(name)),
            _ => {
                let j = format!("j{depth}");
                format!("({j}) => {}", self.read_json(format, &j, depth + 1))
            }
        }
    }

    /// The expression reading a map key of `format` from `expr`, an object
    /// key.
    fn read_key(&self, format: &Format, expr: &str, depth: usize) -> String {
        match format {
            Format::Str => expr.to_string(),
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
            | Format::U128 => self.read_json(format, &format!("{JSON}.keyLiteral({expr})"), depth),
            _ => format!("{JSON}.readKey({expr}, {})", self.reader(format, depth)),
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
            ContainerFormat::UnitStruct(_) => code! { null },
            ContainerFormat::NewTypeStruct(inner, _) => {
                Code::raw(self.write_json(inner, "value.value", 0))
            }
            ContainerFormat::TupleStruct(formats, _) => {
                let elements = Shape::Tuple(formats)
                    .member_refs()
                    .into_iter()
                    .map(|(member, f)| (f, format!("value.{member}")));
                Code::raw(self.write_json_array(elements, 0))
            }
            ContainerFormat::Struct(fields, _) => object(&self.json_entries(fields, "value")),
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
                let value = Code::raw(self.read_json(inner, "json", 0));
                code! { return new $class($value); }
            }
            ContainerFormat::TupleStruct(formats, _) => {
                let items = Code::raw(self.read_tuple(formats, "json", 0));
                code! { return new $class(...$items); }
            }
            ContainerFormat::Struct(fields, _) => {
                let read_object = read_object(fields, "json", &what);
                if fields.is_empty() {
                    return code! {
                        $read_object
                        return new $class();
                    };
                }
                let arguments: Vec<Code> =
                    fields.iter().map(|f| self.read_field("obj", f)).collect();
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
    fn json_entries(&self, fields: &[Named<Format>], owner: &str) -> Vec<Code> {
        fields
            .iter()
            .map(|field| {
                let value = naming::member(owner, &field.name);
                json_entry(&field.name, &self.write_json(&field.value, &value, 0))
            })
            .collect()
    }

    /// The expression reading `field` from the object `obj`.
    fn read_field(&self, obj: &str, field: &Named<Format>) -> Code {
        let key = naming::string_literal(&field.name);
        let value = format!("{JSON}.field({obj}, {key})");
        Code::raw(self.read_json(&field.value, &value, 0))
    }

    // -----------------------------------------------------------------------
    // Enums
    // -----------------------------------------------------------------------

    /// `toJson{Enum}` / `fromJson{Enum}` and `jsonSerialize{Enum}` /
    /// `jsonDeserialize{Enum}`.
    ///
    /// They start with a blank line, which comes after the declarations of the
    /// enum.
    fn enum_functions(
        &self,
        name: &str,
        variants: &[&Named<VariantFormat>],
        tagging: &EnumTagging,
    ) -> Code {
        let json = runtime();
        let function = |prefix| Code::raw(naming::enum_function_name(prefix, name));
        let to_json = function(naming::TO_JSON);
        let from_json = function(naming::FROM_JSON);
        let json_serialize = function(naming::JSON_SERIALIZE);
        let json_deserialize = function(naming::JSON_DESERIALIZE);
        let to_json_body = self.enum_to_json(name, variants, tagging);
        let from_json_body = self.enum_from_json(name, variants, tagging);
        let name = code::type_name(name);

        code! {

            export function $to_json(value: $name): $json.JsonValue {
                $to_json_body
            }

            export function $from_json(json: unknown): $name {
                $from_json_body
            }

            export function $json_serialize(value: $name): string {
                return $json.stringify($to_json(value));
            }

            export function $json_deserialize(text: string): $name {
                return $from_json($json.parse(text));
            }
        }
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
        let tag = code::member(&code! { value }, tag_field_name(tagging));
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
                "content",
                code! { $json.readExternal(json, $what, [$(units ", ")]) },
            ),
            EnumTagging::Internal { tag } => {
                let tag = code::string_literal(tag);
                ("obj", code! { $json.readInternal(json, $tag, $what) })
            }
            EnumTagging::Adjacent { tag, content } => {
                let (tag, content) = (code::string_literal(tag), code::string_literal(content));
                (
                    "content",
                    code! { $json.readAdjacent(json, $tag, $content, $what, [$(units ", ")]) },
                )
            }
        };
        let read_variant = if units.len() == variants.len() {
            code! { const [variant] = $read; }
        } else {
            let content = Code::raw(content);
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
                let read = self.variant_from_json(name, variant, tagging, content);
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
        let name = naming::string_literal(&variant.name);
        // The TypeScript value holding the variant's content. An adjacently
        // tagged tuple variant holds its elements in an array.
        let (holder, adjacent) = match tagging {
            EnumTagging::Adjacent { content, .. } => (naming::member("value", content), true),
            _ => ("value".to_string(), false),
        };
        let content = match &variant.value {
            VariantFormat::Unit => None,
            VariantFormat::NewType(inner) => Some(match (tagging, inner.as_ref()) {
                (EnumTagging::Adjacent { .. }, f) => self.write_json(f, &holder, 0),
                // The emitter spreads a named type into the variant. An
                // externally tagged enum writes a unit variant as an object.
                // A newtype struct that wraps such an enum does the same.
                (EnumTagging::Internal { .. }, f @ Format::TypeName(name)) => {
                    let json = self.write_json(f, "value", 0);
                    if self.config.external_unit_variants(name).is_some() {
                        format!("{JSON}.writeExternalInTag({json})")
                    } else {
                        json
                    }
                }
                (_, f) => self.write_json(f, "value.value", 0),
            }),
            VariantFormat::Tuple(formats) => {
                let elements = Shape::Tuple(formats)
                    .member_refs()
                    .into_iter()
                    .enumerate()
                    .map(|(i, (member, f))| {
                        let element = if adjacent {
                            format!("{holder}[{i}]")
                        } else {
                            format!("{holder}.{member}")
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
                Some(object(&entries).as_str().to_string())
            }
        };

        match (tagging, content) {
            (EnumTagging::External, None) => Code::raw(name),
            (EnumTagging::External, Some(content)) => {
                compact_object(&[json_entry(&variant.name, &content)])
            }
            (EnumTagging::Internal { tag } | EnumTagging::Adjacent { tag, .. }, None) => {
                compact_object(&[json_entry(tag, &name)])
            }
            (EnumTagging::Internal { tag }, Some(content)) => {
                let json = runtime();
                let tag = code::string_literal(tag);
                let (name, content) = (Code::raw(name), Code::raw(content));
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
        content: &str,
    ) -> Code {
        let tag_key = code::property_key(tag_field_name(tagging));
        let tag_value = code::string_literal(&variant.name);
        let tag_entry = code! { $tag_key: $tag_value };
        let (internal, adjacent) = match tagging {
            EnumTagging::External => (None, None),
            EnumTagging::Internal { tag } => (Some(naming::string_literal(tag)), None),
            EnumTagging::Adjacent { content, .. } => (None, Some(code::property_key(content))),
        };
        // The JSON content, which an internally tagged variant shares with
        // its tag.
        let untagged = internal.as_ref().map_or_else(
            || content.to_string(),
            |tag| format!("{JSON}.untag({content}, {tag})"),
        );

        match &variant.value {
            VariantFormat::Unit => code! { return { $tag_entry }; },
            VariantFormat::NewType(inner) if internal.is_some() && self.is_unit_payload(inner) => {
                let untagged = Code::raw(untagged);
                self.internal_unit_from_json(enum_name, &variant.name, inner, &tag_entry, &untagged)
            }
            VariantFormat::NewType(inner) => {
                let value = Code::raw(self.read_json(inner, &untagged, 0));
                match (adjacent, inner.as_ref()) {
                    (Some(key), _) => code! { return { $tag_entry, $key: $value }; },
                    (None, Format::TypeName(_)) if internal.is_some() => {
                        code! { return { $tag_entry, ...$value }; }
                    }
                    (None, _) => code! { return { $tag_entry, value: $value }; },
                }
            }
            VariantFormat::Tuple(formats) => {
                let items = Code::raw(self.read_tuple(formats, &untagged, 0));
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
                let obj = if internal.is_some() { content } else { "obj" };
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
        let value = Code::raw(self.read_json(inner, "null", 0));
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
fn read_object(fields: &[Named<Format>], source: &str, what: &Code) -> Code {
    let json = runtime();
    let source = Code::raw(source);
    if fields.is_empty() {
        code! { $json.readObject($source, $what); }
    } else {
        code! { const obj = $json.readObject($source, $what); }
    }
}

/// The entry of an object literal that holds the expression `value` under the
/// wire name `name`.
fn json_entry(name: &str, value: &str) -> Code {
    let (key, value) = (Code::raw(json_key(name)), Code::raw(value));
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
