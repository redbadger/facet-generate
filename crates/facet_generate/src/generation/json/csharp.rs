//! `EmitterPlugin<CSharp>` implementation for the [`JsonPlugin`].
//!
//! Every generated type names a generated `System.Text.Json` converter, which
//! writes it in the shape `serde_json` gives the same Rust type — so JSON
//! written on either side reads on the other, with the default
//! `JsonSerializerOptions`.
//!
//! # What this plugin handles
//!
//! | Extension point | What it provides |
//! |---|---|
//! | `check` | an error for a tuple of more than twelve elements, for which the runtime has no converter |
//! | `imports` | `using Facet.Runtime.Json;`, `using System.Text.Json;` and `using System.Text.Json.Serialization;` |
//! | `type_annotations` | `[JsonConverter(typeof({Type}JsonConverter))]` |
//! | `field_annotations` | `[JsonPropertyName("…")]` with a struct field's wire name |
//! | `type_body` | `JsonSerialize` / `JsonDeserialize` methods (non-unit enums/structs) |
//! | `type_items` | the type's `{Type}JsonConverter` |
//! | `module_items` | `JsonCharConverter`, the converter of a `char`, which checks it is one Unicode scalar value |
//! | `runtime_files` | the serde runtime, `JsonSerde.cs`, `JsonConverters.cs`, `JsonSyntax.cs` and `JsonEnum.cs` |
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
//! Each converter is built from the runtime's `JsonConverters`, composed
//! as the field's format is. It reads and writes the objects and arrays around
//! them with `JsonSyntax`, and the variants of an enum with `JsonEnum`. It
//! reaches another generated type through the converter that the attribute of
//! that type names.

use std::borrow::Cow;
use std::collections::BTreeMap;

use heck::ToUpperCamelCase;

use crate::generation::{
    CodeGeneratorConfig, Feature, GenerationError,
    code::{Code, code},
    csharp::{
        CSharp, code, is_value_type, naming, needs_deep_equality, render_comparer,
        serde_runtime_files, type_expression,
    },
    item::FixedItem,
    plugin::{EmitContext, EmitterPlugin, Item, ModuleView, RuntimeFile},
    shape::Shape,
    tuple_size,
};
use crate::reflection::format::{
    ContainerFormat, EnumFormat, EnumTagging, Format, Named, VariantFormat,
};

use super::JsonPlugin;

// ---------------------------------------------------------------------------
// EmitterPlugin implementation
// ---------------------------------------------------------------------------

impl EmitterPlugin<CSharp> for JsonPlugin {
    fn runtime_declarations(&self) -> Vec<String> {
        naming::SERDE_RUNTIME_TYPES
            .iter()
            .copied()
            .chain([
                "Facet.Runtime.Json.JsonConverters",
                "Facet.Runtime.Json.JsonEnum",
                "Facet.Runtime.Json.JsonSerde",
                "Facet.Runtime.Json.JsonSyntax",
            ])
            .map(str::to_string)
            .collect()
    }

    /// Returns the core, serde, and JSON C# runtime sources to be written
    /// into the output directory alongside the generated code.
    fn runtime_files(&self) -> Vec<RuntimeFile> {
        let mut files = serde_runtime_files();
        files.extend([
            RuntimeFile {
                relative_path: "Facet/Runtime/Json/JsonSerde.cs".to_string(),
                contents: include_bytes!("../../../runtime/csharp/json/JsonSerde.cs").to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Json/JsonConverters.cs".to_string(),
                contents: include_bytes!("../../../runtime/csharp/json/JsonConverters.cs").to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Json/JsonSyntax.cs".to_string(),
                contents: include_bytes!("../../../runtime/csharp/json/JsonSyntax.cs").to_vec(),
            },
            RuntimeFile {
                relative_path: "Facet/Runtime/Json/JsonEnum.cs".to_string(),
                contents: include_bytes!("../../../runtime/csharp/json/JsonEnum.cs").to_vec(),
            },
        ]);
        files
    }

    /// Rejects a module that has a tuple of more than twelve elements.
    ///
    /// The converter of a tuple uses the runtime's `JsonConverters.Tuple`, which
    /// stops at twelve elements. The type declarations and the Bincode methods have no
    /// limit, so without this plugin a tuple can have any number of elements.
    ///
    /// The check does not read the formats that the plugins declare. This plugin
    /// writes a converter only for each field of a type of the module, so it does
    /// not use `JsonConverters.Tuple` for a declared tuple.
    fn check(&self, module: &ModuleView) -> Result<(), GenerationError> {
        tuple_size::check_tuple_sizes(
            module.registry(),
            naming::RULES.language,
            MAX_TUPLE_LEN,
            &format!(
                "the JSON runtime's `JsonConverters.Tuple` converters stop at {MAX_TUPLE_LEN} elements"
            ),
        )
    }

    /// Returns `using` directives for JSON support.
    ///
    /// Always includes `Facet.Runtime.Json`, `System.Text.Json` and
    /// `System.Text.Json.Serialization`. When `Feature::Uuid` is active, also
    /// adds `System` so that `Guid` resolves.
    fn imports(&self, config: &CodeGeneratorConfig) -> Vec<String> {
        let mut imports = vec![
            "using Facet.Runtime.Json;".to_string(),
            "using System.Text.Json;".to_string(),
            "using System.Text.Json.Serialization;".to_string(),
        ];
        if config.has_feature(Feature::Uuid) {
            imports.push("using System;".to_string());
        }
        imports
    }

    /// The class `JsonCharConverter`, if the module has a `char`.
    fn module_items(&self, module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        let config = module.config();
        let items = if config.has_feature(Feature::Char) {
            CHAR
        } else {
            &[]
        };
        Ok(items
            .iter()
            .map(|fixed| fixed.item(Cow::Borrowed))
            .collect())
    }

    /// `[JsonConverter(typeof({Type}JsonConverter))]`, naming the converter
    /// that [`type_items`](Self::type_items) returns.
    fn type_annotations(&self, ctx: &EmitContext) -> Vec<Code> {
        if ctx.is_variant() {
            return vec![];
        }
        let converter = Code::raw(converter_name(ctx.name()));
        vec![code! { [JsonConverter(typeof($converter))] }]
    }

    /// `[JsonPropertyName("…")]` with the wire name of a struct's field, for
    /// the partial property of the field. A newtype or tuple struct's JSON has
    /// no field names.
    fn field_annotations(&self, field: &Named<Format>, ctx: &EmitContext) -> Vec<Code> {
        if !matches!(ctx.container.format, ContainerFormat::Struct(..)) {
            return vec![];
        }
        let name = code::string_literal(&field.name);
        vec![code! { [JsonPropertyName($name)] }]
    }

    /// Returns the `JsonSerialize` and `JsonDeserialize` convenience methods.
    ///
    /// An all-unit enum is a plain C# `enum`, which can't have methods, so its
    /// body is empty.
    fn type_body(&self, ctx: &EmitContext) -> Code {
        if Shape::of_container(ctx.container.format).all_unit() {
            return Code::default();
        }
        // A property (or, in a variant hierarchy, a nested variant record)
        // named `JsonSerde` would hide the runtime class, so reach it through
        // its qualified name then.
        let hides_json_serde = match ctx.container.format {
            ContainerFormat::Enum(EnumFormat { variants, .. }) => variants
                .values()
                .any(|v| naming::variant_record_name(ctx.name(), &v.name) == JSON_SERDE),
            _ => naming::struct_properties(ctx.name(), &ctx.fields())
                .iter()
                .any(|property| property == JSON_SERDE),
        };
        let json_serde = Code::raw(JSON_SERDE);
        let json_serde = if hides_json_serde {
            code! { global::Facet.Runtime.Json.$json_serde }
        } else {
            json_serde
        };
        json_methods(&code::type_name(ctx.name()), &json_serde)
    }

    /// Returns the type's `{Type}JsonConverter`.
    fn type_items(&self, ctx: &EmitContext) -> Result<Vec<Item>, GenerationError> {
        Ok(vec![Item::class(
            converter_name(ctx.name()),
            Converter::new(ctx).class(),
        )])
    }
}

// ---------------------------------------------------------------------------
// The fixed item of a `char`, and the JSON methods
// ---------------------------------------------------------------------------

/// The converter of a `char`, emitted once per module that has one.
///
/// A Rust `char` is one Unicode scalar value, which a C# `char` (one UTF-16
/// code unit) cannot hold outside the BMP, so the generated types declare it
/// as a `string`. `serde_json` writes it as a JSON string holding that one
/// scalar, as a value and as an object key, and rejects any other string.
/// The runtime's `JsonConverters.Str` checks nothing, so this is generated rather
/// than added to the runtime, and an external serde package needs nothing
/// new. Every type is qualified, since a generated type could shadow it.
const CHAR: &[FixedItem] = &[FixedItem::class(
    "JsonCharConverter",
    code! {
        internal sealed class JsonCharConverter : global::System.Text.Json.Serialization.JsonConverter<string>
        {
            public override bool HandleNull => true;

            public override string Read(ref global::System.Text.Json.Utf8JsonReader reader, global::System.Type typeToConvert, global::System.Text.Json.JsonSerializerOptions options) =>
                reader.TokenType == global::System.Text.Json.JsonTokenType.String
                    ? Check(reader.GetString()!)
                    : throw new global::System.Text.Json.JsonException($"Expected a string for a char, found {reader.TokenType}");

            public override void Write(global::System.Text.Json.Utf8JsonWriter writer, string value, global::System.Text.Json.JsonSerializerOptions options) =>
                writer.WriteStringValue(Check(value));

            public override string ReadAsPropertyName(ref global::System.Text.Json.Utf8JsonReader reader, global::System.Type typeToConvert, global::System.Text.Json.JsonSerializerOptions options) =>
                Check(reader.GetString()!);

            public override void WriteAsPropertyName(global::System.Text.Json.Utf8JsonWriter writer, string value, global::System.Text.Json.JsonSerializerOptions options) =>
                writer.WritePropertyName(Check(value));

            private static string Check(string value) =>
                value is not null
                    && global::System.Text.Rune.DecodeFromUtf16(value, out _, out var length) == global::System.Buffers.OperationStatus.Done
                    && length == value.Length
                    ? value
                    : throw new global::System.Text.Json.JsonException("A char must be exactly one Unicode scalar value");
        }
    },
)];

/// The parameter of the generated `Write` method that holds the JSON writer.
const WRITER: Code = code! { writer };

/// The parameter of the generated `Write` method that holds the value.
const VALUE: Code = code! { value };

/// The parameter of the generated lambda that writes the payload of a variant.
const PAYLOAD_WRITER: Code = code! { w };

/// The local that holds the record of a variant with a payload.
const VARIANT: Code = code! { v };

/// The runtime class the JSON methods call, in `Facet.Runtime.Json`.
const JSON_SERDE: &str = "JsonSerde";

/// The `JsonSerialize` and `JsonDeserialize` methods, which call the runtime
/// class through the name `json_serde`.
fn json_methods(type_name: &Code, json_serde: &Code) -> Code {
    code! {
        public string JsonSerialize()
        {
            return $json_serde.Serialize(this);
        }

        public static $type_name JsonDeserialize(string input)
        {
            return $json_serde.Deserialize<$type_name>(input);
        }
    }
}

/// The name of the converter generated for the type `name`.
fn converter_name(name: &str) -> String {
    format!(
        "{}{}",
        name.to_upper_camel_case(),
        naming::JSON_CONVERTER_SUFFIX
    )
}

/// The most elements a tuple can have with the JSON plugin: the runtime's
/// `JsonConverters.Tuple` converters stop at twelve elements.
const MAX_TUPLE_LEN: usize = 12;

/// The members every converter inherits from `JsonConverter<T>`, which hide a
/// type of the same name inside it.
const INHERITED: &[&str] = &[
    "CanConvert",
    "Equals",
    "Finalize",
    "GetHashCode",
    "GetType",
    "HandleNull",
    "MemberwiseClone",
    "Read",
    "ReadAsPropertyName",
    "ReferenceEquals",
    "ToString",
    "Type",
    "Write",
    "WriteAsPropertyName",
];

// ---------------------------------------------------------------------------
// Converter
// ---------------------------------------------------------------------------

/// The `{Type}JsonConverter` of one top-level type.
struct Converter<'a> {
    config: &'a CodeGeneratorConfig,
    format: &'a ContainerFormat,
    /// The Rust name, for error messages.
    name: &'a str,
    /// The C# spelling of the type inside its converter.
    type_name: Code,
    /// The C# spelling of the runtime class `JsonConverters`.
    json_converters: Code,
    /// The C# spelling of the runtime class `JsonSyntax`.
    json_syntax: Code,
    hidden: Vec<String>,
    /// The type and expression of each field `_0`, `_1`, … holding a
    /// converter, in the order the payloads are written.
    converters: Vec<(Code, Code)>,
}

impl<'a> Converter<'a> {
    fn new(ctx: &'a EmitContext<'a>) -> Self {
        let config = ctx.config;
        let name = ctx.container.name.name.as_str();
        let hidden: Vec<String> = INHERITED.iter().map(ToString::to_string).collect();
        let type_name = code::type_name(name);
        let type_name = if hidden.iter().any(|hidden| hidden == type_name.as_str()) {
            let namespace = code::namespace_name(config.module_name());
            code! { global::$namespace.$type_name }
        } else {
            type_name
        };
        let mut converter = Self {
            config,
            format: ctx.container.format,
            name,
            type_name,
            json_converters: qualified("JsonConverters", "Facet.Runtime.Json", config),
            json_syntax: qualified("JsonSyntax", "Facet.Runtime.Json", config),
            hidden,
            converters: vec![],
        };
        for format in payload_formats(ctx.container.format) {
            let ty = converter.render(format);
            let expr = converter.converter(format);
            converter.converters.push((ty, expr));
        }
        converter
    }

    /// [`qualified`] in the module of this converter.
    fn qualified(&self, name: &str, namespace: &str) -> Code {
        qualified(name, namespace, self.config)
    }

    fn reader(&self) -> Code {
        self.qualified("Utf8JsonReader", "System.Text.Json")
    }

    fn writer(&self) -> Code {
        self.qualified("Utf8JsonWriter", "System.Text.Json")
    }

    fn options(&self) -> Code {
        self.qualified("JsonSerializerOptions", "System.Text.Json")
    }

    fn render(&self, format: &Format) -> Code {
        type_expression(format, self.config, &self.hidden)
    }

    /// The last argument of `JsonConverters.Set` or `JsonConverters.Map`: a comparer,
    /// when an element or key of `format` needs one to compare by content
    /// (redbadger/facet-generate#347), or an empty value. Without it, the set or
    /// dictionary finds a `byte[]` or collection key by reference.
    fn key_comparer(&self, format: &Format) -> Code {
        if needs_deep_equality(format) {
            render_comparer(format, self.config, &self.hidden)
        } else {
            Code::default()
        }
    }

    /// A C# expression for the converter that writes a value of `format` the
    /// way `serde_json` writes the Rust value.
    fn converter(&self, format: &Format) -> Code {
        let converters = &self.json_converters;
        let builtin = |name: &'static str| {
            let name = Code::raw(name);
            code! { $converters.$name }
        };
        match format {
            Format::TypeName(_) => {
                let ty = self.render(format);
                code! { $converters.Of<$ty>() }
            }
            Format::Unit => builtin("Unit"),
            Format::Bool => builtin("Bool"),
            Format::I8 => builtin("I8"),
            Format::I16 => builtin("I16"),
            Format::I32 => builtin("I32"),
            Format::I64 => builtin("I64"),
            Format::I128 => builtin("I128"),
            Format::U8 => builtin("U8"),
            Format::U16 => builtin("U16"),
            Format::U32 => builtin("U32"),
            Format::U64 => builtin("U64"),
            Format::U128 => builtin("U128"),
            Format::F32 => builtin("F32"),
            Format::F64 => builtin("F64"),
            Format::Char => code! { new JsonCharConverter() },
            Format::Str => builtin("Str"),
            Format::Bytes => builtin("Bytes"),
            Format::Uuid => builtin("Uuid"),
            Format::Option(inner) => {
                let option = builtin(if is_value_type(inner, self.config) {
                    "Option"
                } else {
                    "OptionRef"
                });
                let inner = self.converter(inner);
                code! { $option($inner) }
            }
            Format::Seq(inner) => {
                let inner = self.converter(inner);
                code! { $converters.List($inner) }
            }
            Format::Set(inner) => {
                let comparer = self.key_comparer(inner).with_prefix(", ");
                let inner = self.converter(inner);
                code! { $converters.Set($inner$comparer) }
            }
            Format::Map { key, value } => {
                let comparer = self.key_comparer(key).with_prefix(", ");
                let (key, value) = (self.converter(key), self.converter(value));
                code! { $converters.Map($key, $value$comparer) }
            }
            Format::Tuple(formats) if formats.is_empty() => builtin("Unit"),
            // A one-element tuple is declared as its element, but
            // `serde_json` writes it as a one-element array.
            Format::Tuple(formats) => {
                let elements: Vec<Code> = formats.iter().map(|f| self.converter(f)).collect();
                code! { $converters.Tuple($(elements ", ")) }
            }
            Format::TupleArray { content, size } => {
                let content = self.converter(content);
                code! { $converters.Array($content, $size) }
            }
        }
    }

    /// `public override T Read(…)`, the signature of a reader method.
    ///
    /// The inherited `Type` property would hide a bare `Type`, so its name is
    /// qualified.
    fn read_signature(&self, method: &'static str) -> Code {
        let method = Code::raw(method);
        let ty = &self.type_name;
        let reader = self.reader();
        let options = self.options();

        code! { public override $ty $method(ref $reader reader, global::System.Type typeToConvert, $options options) }
    }

    /// `public override void Write(…)`, the signature of a writer method.
    fn write_signature(&self, method: &'static str) -> Code {
        let method = Code::raw(method);
        let writer = self.writer();
        let ty = &self.type_name;
        let options = self.options();

        code! { public override void $method($writer writer, $ty value, $options options) }
    }

    /// The whole converter class.
    fn class(&self) -> Code {
        let json_converter = self.qualified("JsonConverter", "System.Text.Json.Serialization");
        let class_name = Code::raw(converter_name(self.name));
        let ty = &self.type_name;
        let mut statics: Vec<Code> = self
            .converters
            .iter()
            .enumerate()
            .map(|(index, (ty, expr))| {
                code! { private static readonly $json_converter<$ty> _$index = $expr; }
            })
            .collect();
        if let ContainerFormat::Enum(EnumFormat { tagging, .. }) = self.format {
            let json_enum = self.qualified("JsonEnum", "Facet.Runtime.Json");
            let arguments = enum_arguments(self.name, tagging);
            statics.push(code! { private static readonly $json_enum _enum = new($arguments); });
        }
        let methods = match self.format {
            ContainerFormat::UnitStruct(_) => self.unit_struct_methods(),
            ContainerFormat::NewTypeStruct(..) => self.newtype_struct_methods(),
            ContainerFormat::TupleStruct(formats, _) => self.tuple_struct_methods(formats),
            ContainerFormat::Struct(fields, _) => self.struct_methods(fields),
            ContainerFormat::Enum(EnumFormat {
                variants, tagging, ..
            }) => self.enum_methods(variants, tagging),
        };

        code! {
            public sealed class $class_name : $json_converter<$ty> {
                $statics

                public override bool HandleNull => true;

                $methods
            }
        }
    }

    /// Rust writes a unit struct as `null`. The reader also accepts `{}`.
    /// A braced struct with no fields left is an empty `Struct` in the
    /// registry, not a unit struct, and is written as `{}`.
    fn unit_struct_methods(&self) -> Code {
        let syntax = &self.json_syntax;
        let ty = &self.type_name;
        let label = code::string_literal(self.name);
        let read = self.read_signature("Read");
        let write = self.write_signature("Write");

        code! {
            $read
            {
                $syntax.ReadUnit(ref reader, $label);
                return new $ty();
            }

            $write
            {
                writer.WriteNullValue();
            }
        }
    }

    /// Rust writes a newtype struct as the value it wraps, and a newtype of a
    /// map key as that key. The key goes through `JsonSyntax.WriteKey`, which
    /// throws for a `null` key, as Rust does for a `None` key. Thus a newtype
    /// over an `Option` can be a map key (redbadger/facet-generate#399).
    fn newtype_struct_methods(&self) -> Code {
        let syntax = &self.json_syntax;
        let ty = &self.type_name;
        let property = Code::raw(naming::property_name(self.name, "value"));
        let read = self.read_signature("Read");
        let write = self.write_signature("Write");
        let read_key = self.read_signature("ReadAsPropertyName");
        let write_key = self.write_signature("WriteAsPropertyName");

        code! {
            $read
            {
                return new $ty { $property = $syntax.Read(_0, ref reader, options) };
            }

            $write
            {
                _0.Write(writer, value.$property, options);
            }

            $read_key
            {
                return new $ty { $property = $syntax.ReadKey(_0, ref reader, options) };
            }

            $write_key
            {
                $syntax.WriteKey(_0, writer, value.$property, options);
            }
        }
    }

    /// Rust writes a tuple struct as an array.
    fn tuple_struct_methods(&self, formats: &[Format]) -> Code {
        let ty = &self.type_name;
        let properties: Vec<Code> = Shape::Tuple(formats)
            .member_refs()
            .into_iter()
            .map(|(member, _)| Code::raw(naming::property_name(self.name, &member)))
            .collect();
        let assignments: Vec<Code> = properties
            .iter()
            .enumerate()
            .map(|(index, property)| code! { $property = e$index })
            .collect();
        let read_elements = self.read_elements(0, formats.len(), self.name);
        let write_elements = write_elements(&WRITER, 0, &properties, &VALUE);
        let read = self.read_signature("Read");
        let write = self.write_signature("Write");

        code! {
            $read
            {
                $read_elements
                return new $ty { $(assignments ", ") };
            }

            $write
            {
                $write_elements
            }
        }
    }

    /// A struct with named fields is a JSON object keyed by the fields' wire
    /// names.
    fn struct_methods(&self, fields: &[Named<Format>]) -> Code {
        let ty = &self.type_name;
        let properties: Vec<Code> = naming::struct_properties(self.name, fields)
            .into_iter()
            .map(Code::raw)
            .collect();
        let read_fields = self.read_fields(0, fields, self.name);
        let return_value = if fields.is_empty() {
            code! { return new $ty(); }
        } else {
            let assignments: Vec<Code> = properties
                .iter()
                .zip(self.field_values(fields, self.name))
                .map(|(property, value)| code! { $property = $value, })
                .collect();
            code! {
                return new $ty
                {
                    $assignments
                };
            }
        };
        let write_fields = self.write_fields(&WRITER, 0, fields, &properties, &VALUE);
        let read = self.read_signature("Read");
        let write = self.write_signature("Write");

        code! {
            $read
            {
                $read_fields
                $return_value
            }

            $write
            {
                writer.WriteStartObject();
                $write_fields
                writer.WriteEndObject();
            }
        }
    }

    /// The statements that read `count` array elements into `e0`, `e1`, … with
    /// the converters from `_{first}`.
    fn read_elements(&self, first: usize, count: usize, label: &str) -> Code {
        let syntax = &self.json_syntax;
        let label = code::string_literal(label);
        let elements: Vec<Code> = (0..count)
            .map(|index| {
                let converter = first + index;
                code! { var e$index = $syntax.Element(_$converter, ref reader, options, $label); }
            })
            .collect();

        code! {
            $syntax.StartArray(ref reader, $label);
            $elements
            $syntax.EndArray(ref reader, $label);
        }
    }

    /// The statements that read the object `fields` into `f0`, `f1`, … with the
    /// converters from `_{first}`. The local `has0` and so on is `true` when the object has the
    /// key of a field that is not optional.
    fn read_fields(&self, first: usize, fields: &[Named<Format>], label: &str) -> Code {
        let syntax = &self.json_syntax;
        let label = code::string_literal(label);
        let locals: Vec<Code> = fields
            .iter()
            .enumerate()
            .map(|(index, field)| {
                let ty = self.render(&field.value);
                if is_optional(&field.value) {
                    code! { $ty f$index = default; }
                } else {
                    code! {
                        $ty f$index = default!;
                        var has$index = false;
                    }
                }
            })
            .collect();
        let read_field = if fields.is_empty() {
            code! { reader.Skip(); }
        } else {
            let cases: Vec<Code> = fields
                .iter()
                .enumerate()
                .map(|(index, field)| {
                    let converter = first + index;
                    let key = code::string_literal(&field.name);
                    let set_has = (!is_optional(&field.value)).then(|| code! { has$index = true; });
                    code! {
                        case $key:
                            f$index = $syntax.Read(_$converter, ref reader, options);
                            $set_has
                            break;
                    }
                })
                .collect();
            code! {
                switch (key)
                {
                    $cases
                    default:
                        reader.Skip();
                        break;
                }
            }
        };

        code! {
            $syntax.StartObject(ref reader, $label);
            $locals
            while ($syntax.NextField(ref reader, out var key))
            {
                $read_field
            }
        }
    }

    /// The expressions that hold the values of `fields`, after the code from
    /// [`read_fields`](Self::read_fields).
    fn field_values(&self, fields: &[Named<Format>], label: &str) -> Vec<Code> {
        let syntax = &self.json_syntax;
        let label = code::string_literal(label);
        fields
            .iter()
            .enumerate()
            .map(|(index, field)| {
                if is_optional(&field.value) {
                    code! { f$index }
                } else {
                    let key = code::string_literal(&field.name);
                    code! { $syntax.Required(has$index, f$index, $key, $label) }
                }
            })
            .collect()
    }

    /// The statements that write `fields` of `value`, its C# `properties`, as
    /// the fields of an object keyed by their wire names, with the converters
    /// from `_{first}`.
    fn write_fields(
        &self,
        writer: &Code,
        first: usize,
        fields: &[Named<Format>],
        properties: &[Code],
        value: &Code,
    ) -> Vec<Code> {
        let syntax = &self.json_syntax;
        fields
            .iter()
            .zip(properties)
            .enumerate()
            .map(|(i, (field, property))| {
                let key = code::string_literal(&field.name);
                let converter = first + i;
                code! { $syntax.WriteField($writer, $key, _$converter, $value.$property, options); }
            })
            .collect()
    }

    /// An enum is written as its variant, tagged as the registry records:
    /// externally — `"Unit"`, `{"NewType": …}`, `{"Tuple": […]}`,
    /// `{"Struct": {…}}` — or internally or adjacently, per
    /// `#[facet(tag, content)]`.
    fn enum_methods(
        &self,
        variants: &BTreeMap<u32, Named<VariantFormat>>,
        tagging: &EnumTagging,
    ) -> Code {
        let unit_enum = Shape::Enum(variants).all_unit();
        let ty = &self.type_name;
        let (mut write_cases, mut read_cases) = (vec![], vec![]);
        // The first converter field of each variant's payload.
        let mut first = 0;
        for variant in variants.values() {
            write_cases.push(self.write_variant(variant, tagging, first, unit_enum));
            read_cases.push(self.read_variant(variant, tagging, first, unit_enum));
            first += variant_formats(&variant.value).len();
        }
        // A unit variant can be a map key, which Rust writes as its name.
        let key_methods = (unit_enum && matches!(tagging, EnumTagging::External))
            .then(|| self.unit_enum_key_methods(variants));
        let read = self.read_signature("Read");
        let write = self.write_signature("Write");
        let reader = self.reader();
        let options = self.options();

        code! {
            $read
            {
                return _enum.Read(ref reader, options, _readVariant);
            }

            $write
            {
                switch (value)
                {
                    $write_cases
                    default:
                        throw new global::System.ArgumentOutOfRangeException(nameof(value));
                }
            }

            $key_methods

            private static $ty _readVariant(string variant, bool hasPayload, ref $reader reader, $options options)
            {
                switch (variant)
                {
                    $read_cases
                    default:
                        throw _enum.Unknown(variant);
                }
            }
        }
    }

    /// The methods that read and write a value of a unit enum as a map key.
    fn unit_enum_key_methods(&self, variants: &BTreeMap<u32, Named<VariantFormat>>) -> Code {
        let ty = &self.type_name;
        let (mut read_cases, mut write_cases) = (vec![], vec![]);
        for variant in variants.values() {
            let member = code::enum_member_name(&variant.name);
            let wire = code::string_literal(&variant.name);
            read_cases.push(code! {
                case $wire:
                    return $ty.$member;
            });
            write_cases.push(code! {
                case $ty.$member:
                    writer.WritePropertyName($wire);
                    break;
            });
        }
        let read = self.read_signature("ReadAsPropertyName");
        let write = self.write_signature("WriteAsPropertyName");

        code! {
            $read
            {
                var variant = reader.GetString()!;
                switch (variant)
                {
                    $read_cases
                    default:
                        throw _enum.Unknown(variant);
                }
            }

            $write
            {
                switch (value)
                {
                    $write_cases
                    default:
                        throw new global::System.ArgumentOutOfRangeException(nameof(value));
                }
            }
        }
    }

    /// The C# name of `variant`: a member of a unit enum, which keeps the
    /// variant's name, or else a nested record, named by
    /// [`naming::variant_record_name`].
    fn variant_name(&self, variant: &Named<VariantFormat>, unit_enum: bool) -> Code {
        if unit_enum {
            code::enum_member_name(&variant.name)
        } else {
            code::variant_record_name(self.name, &variant.name)
        }
    }

    /// The `case` of `Write` that writes `variant`.
    fn write_variant(
        &self,
        variant: &Named<VariantFormat>,
        tagging: &EnumTagging,
        first: usize,
        unit_enum: bool,
    ) -> Code {
        let ty = &self.type_name;
        let name = self.variant_name(variant, unit_enum);
        let wire = code::string_literal(&variant.name);
        let properties: Vec<Code> = naming::variant_properties(self.name, variant)
            .into_iter()
            .map(|(name, _)| Code::raw(name))
            .collect();
        let write_payload = match &variant.value {
            VariantFormat::Unit => {
                return code! {
                    case $ty.$name:
                        _enum.WriteVariant(writer, $wire);
                        break;
                };
            }
            VariantFormat::NewType(format) => {
                // An externally tagged enum writes a unit variant as an
                // object in the object of an internal tag. A newtype struct
                // that wraps such an enum does the same.
                let method = match (tagging, format.as_ref()) {
                    (EnumTagging::Internal { .. }, Format::TypeName(name))
                        if self.config.external_unit_variants(name).is_some() =>
                    {
                        code! { WriteExternalVariant }
                    }
                    _ => code! { WriteVariant },
                };
                let property = &properties[0];
                code! {
                    _enum.$method(writer, $wire, w => _$first.Write(w, v.$property, options));
                }
            }
            VariantFormat::Tuple(_) => {
                let write_elements = write_elements(&PAYLOAD_WRITER, first, &properties, &VARIANT);
                code! {
                    _enum.WriteVariant(writer, $wire, w =>
                    {
                        $write_elements
                    });
                }
            }
            VariantFormat::Struct(fields) => {
                let write_fields =
                    self.write_fields(&PAYLOAD_WRITER, first, fields, &properties, &VARIANT);
                code! {
                    _enum.WriteStructVariant(writer, $wire, w =>
                    {
                        $write_fields
                    });
                }
            }
        };
        debug_assert!(!unit_enum);

        // A variant with a payload binds the record to `v`.
        code! {
            case $ty.$name v:
                $write_payload
                break;
        }
    }

    /// The `case` of `_readVariant` that reads `variant`.
    fn read_variant(
        &self,
        variant: &Named<VariantFormat>,
        tagging: &EnumTagging,
        first: usize,
        unit_enum: bool,
    ) -> Code {
        let syntax = &self.json_syntax;
        let ty = &self.type_name;
        let name = self.variant_name(variant, unit_enum);
        let wire = code::string_literal(&variant.name);
        let label = format!("{}.{}", self.name, variant.name);
        match &variant.value {
            VariantFormat::Unit => {
                let value = if unit_enum {
                    code! { $ty.$name }
                } else {
                    code! { new $ty.$name() }
                };
                code! {
                    case $wire:
                        _enum.Unit(hasPayload, ref reader, $wire);
                        return $value;
                }
            }
            VariantFormat::NewType(format)
                if matches!(tagging, EnumTagging::Internal { .. })
                    && self.is_unit_payload(format) =>
            {
                let read_unit = self.read_internal_unit(&label);
                code! {
                    case $wire:
                    {
                        _enum.Payload(hasPayload, $wire);
                        $read_unit
                        return new $ty.$name($syntax.Read(_$first, ref unit, options));
                    }
                }
            }
            VariantFormat::NewType(_) => {
                code! {
                    case $wire:
                        _enum.Payload(hasPayload, $wire);
                        return new $ty.$name($syntax.Read(_$first, ref reader, options));
                }
            }
            VariantFormat::Tuple(formats) => {
                let read_elements = self.read_elements(first, formats.len(), &label);
                let elements: Vec<Code> =
                    (0..formats.len()).map(|index| code! { e$index }).collect();
                code! {
                    case $wire:
                    {
                        _enum.Payload(hasPayload, $wire);
                        $read_elements
                        return new $ty.$name($(elements ", "));
                    }
                }
            }
            VariantFormat::Struct(fields) => {
                let read_fields = self.read_fields(first, fields, &label);
                let return_value = if fields.is_empty() {
                    code! { return new $ty.$name(); }
                } else {
                    let values = self.field_values(fields, &label);
                    code! {
                        return new $ty.$name(
                            $(values ",\n"));
                    }
                };
                code! {
                    case $wire:
                    {
                        _enum.Payload(hasPayload, $wire);
                        $read_fields
                        $return_value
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

    /// The statements that check that the object at `reader`, the object of the
    /// tag without the tag, is empty, and declare the local `unit`, a reader at `null`. The
    /// payload's converter reads `null` as `()` through each newtype struct in
    /// the chain. `label` names the variant in the error.
    ///
    /// The code names the types of `System.Text.Json` in full, so the usings
    /// do not change.
    fn read_internal_unit(&self, label: &str) -> Code {
        let message = code::string_literal(&format!(
            "{label} holds (): its object must hold only the tag"
        ));
        let reader = self.reader();

        code! {
            if (reader.TokenType != global::System.Text.Json.JsonTokenType.StartObject || !reader.Read() || reader.TokenType != global::System.Text.Json.JsonTokenType.EndObject)
            {
                throw new global::System.Text.Json.JsonException($message);
            }
            var unit = new $reader("null"u8);
            unit.Read();
        }
    }
}

/// The statements that write the C# `properties` of `value`, its `Field0`,
/// `Field1`, …, as an array, with the converters from `_{first}`.
fn write_elements(writer: &Code, first: usize, properties: &[Code], value: &Code) -> Code {
    let elements: Vec<Code> = properties
        .iter()
        .enumerate()
        .map(|(i, property)| {
            let converter = first + i;
            code! { _$converter.Write($writer, $value.$property, options); }
        })
        .collect();

    code! {
        $writer.WriteStartArray();
        $elements
        $writer.WriteEndArray();
    }
}

/// `name`, one of the runtime's or `System.Text.Json`'s types, qualified
/// when the module declares a type of the same name.
fn qualified(name: &str, namespace: &str, config: &CodeGeneratorConfig) -> Code {
    let type_name = Code::raw(name);
    if naming::shadows(name, config) {
        let namespace = Code::raw(namespace);
        code! { global::$namespace.$type_name }
    } else {
        type_name
    }
}

/// The arguments constructing an enum's `JsonEnum`, with its tagging.
fn enum_arguments(name: &str, tagging: &EnumTagging) -> Code {
    let name = code::string_literal(name);
    match tagging {
        EnumTagging::External => name,
        EnumTagging::Internal { tag } => {
            let tag = code::string_literal(tag);
            code! { $name, tag: $tag }
        }
        EnumTagging::Adjacent { tag, content } => {
            let tag = code::string_literal(tag);
            let content = code::string_literal(content);
            code! { $name, tag: $tag, content: $content }
        }
    }
}

/// Whether a field of this format is optional: Rust reads a missing key as
/// `None`.
const fn is_optional(format: &Format) -> bool {
    matches!(format, Format::Option(_))
}

/// The formats a variant's payload holds, in order.
fn variant_formats(variant: &VariantFormat) -> Vec<&Format> {
    match variant {
        VariantFormat::Unit => vec![],
        VariantFormat::NewType(format) => vec![format],
        VariantFormat::Tuple(formats) => formats.iter().collect(),
        VariantFormat::Struct(fields) => fields.iter().map(|f| &f.value).collect(),
    }
}

/// The formats a container holds, in the order its converter's fields `_0`,
/// `_1`, … are numbered.
fn payload_formats(format: &ContainerFormat) -> Vec<&Format> {
    match format {
        ContainerFormat::UnitStruct(_) => vec![],
        ContainerFormat::NewTypeStruct(format, _) => vec![format],
        ContainerFormat::TupleStruct(formats, _) => formats.iter().collect(),
        ContainerFormat::Struct(fields, _) => fields.iter().map(|f| &f.value).collect(),
        ContainerFormat::Enum(EnumFormat { variants, .. }) => variants
            .values()
            .flat_map(|v| variant_formats(&v.value))
            .collect(),
    }
}

#[cfg(test)]
#[path = "csharp_tests.rs"]
mod tests;
