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
//! | `imports` | `using Facet.Runtime.Json;`, `using System.Text.Json;` and `using System.Text.Json.Serialization;` |
//! | `module_helpers` | `JsonCharConverter`, the converter of a `char`, which checks it is one Unicode scalar value |
//! | `type_annotations` | `[JsonConverter(typeof({Type}JsonConverter))]` |
//! | `field_annotations` | `[JsonPropertyName("…")]` with a struct field's wire name |
//! | `has_type_body` | `true` for non-unit-enum types |
//! | `type_body` | `JsonSerialize` / `JsonDeserialize` static helper methods |
//! | `after_type` | the type's `{Type}JsonConverter` |
//! | `runtime_files` | the serde runtime, `JsonSerde.cs` and `JsonHelpers.cs` |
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
//! Each converter is built from the runtime's `JsonHelpers` converters, composed
//! as the field's format is, and reaches another generated type through the
//! converter its own attribute names.

use std::collections::BTreeMap;
use std::io;

use heck::ToUpperCamelCase;

use crate::generation::{
    CodeGeneratorConfig, Feature,
    code::{Code, code},
    csharp::{
        CSharp, code, is_value_type, naming, needs_deep_equality, render_comparer,
        render_type_hiding, serde_runtime_files,
    },
    indent::IndentWrite,
    plugin::{EmitContext, EmitterPlugin, RuntimeFile},
    shape::Shape,
};
use crate::reflection::format::{ContainerFormat, EnumTagging, Format, Named, VariantFormat};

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
                JSON_HELPERS,
                "Facet.Runtime.Json.JsonEnum",
                "Facet.Runtime.Json.JsonSerde",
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
                relative_path: "Facet/Runtime/Json/JsonHelpers.cs".to_string(),
                contents: include_bytes!("../../../runtime/csharp/json/JsonHelpers.cs").to_vec(),
            },
        ]);
        files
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

    /// Emits the `JsonCharConverter` class when `Feature::Char` is active.
    fn module_helpers(
        &self,
        w: &mut dyn IndentWrite,
        config: &CodeGeneratorConfig,
    ) -> io::Result<()> {
        if config.has_feature(Feature::Char) {
            write!(w, "{FEATURE_CHAR}")?;
            writeln!(w)?;
        }
        Ok(())
    }

    fn module_declarations(&self, config: &CodeGeneratorConfig) -> Vec<String> {
        let mut names: Vec<_> = config
            .registry_type_names()
            .iter()
            .filter(|name| config.generates(name))
            .map(|name| converter_name(&name.name))
            .collect();
        if config.has_feature(Feature::Char) {
            names.push("JsonCharConverter".to_string());
        }
        names
    }

    /// `[JsonConverter(typeof({Type}JsonConverter))]`, naming the converter
    /// [`after_type`](Self::after_type) writes.
    fn type_annotations(&self, ctx: &EmitContext) -> Vec<String> {
        if ctx.is_variant() {
            return vec![];
        }
        vec![format!(
            "[JsonConverter(typeof({}))]",
            converter_name(ctx.name())
        )]
    }

    /// `[JsonPropertyName("…")]` with the wire name of a struct's field, for
    /// the partial property of the field. A newtype or tuple struct's JSON has
    /// no field names.
    fn field_annotations(&self, field: &Named<Format>, ctx: &EmitContext) -> Vec<String> {
        if !matches!(ctx.container.format, ContainerFormat::Struct(..)) {
            return vec![];
        }
        vec![format!("[JsonPropertyName({})]", literal(&field.name))]
    }

    /// Returns `true` for types that need `JsonSerialize` / `JsonDeserialize`
    /// methods — i.e. everything except all-unit enums (plain C# `enum` types
    /// don't need instance helpers).
    fn has_type_body(&self, ctx: &EmitContext) -> bool {
        !Shape::of_container(ctx.container.format).all_unit()
    }

    /// Emits `JsonSerialize` and `JsonDeserialize` convenience methods.
    fn type_body(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        // A property (or, in a variant hierarchy, a nested variant record)
        // named `JsonSerde` would hide the runtime class, so reach it through
        // its qualified name then.
        let hides_json_serde = match ctx.container.format {
            ContainerFormat::Enum(variants, _, _) => variants
                .values()
                .any(|v| naming::variant_record_name(ctx.name(), &v.name) == JSON_SERDE),
            _ => naming::struct_properties(ctx.name(), &ctx.fields())
                .iter()
                .any(|property| property == JSON_SERDE),
        };
        let json_serde = if hides_json_serde {
            format!("global::Facet.Runtime.Json.{JSON_SERDE}")
        } else {
            JSON_SERDE.to_string()
        };
        json_helpers(&code::type_name(ctx.name()), &Code::raw(json_serde)).write(w)
    }

    /// Emits the type's `{Type}JsonConverter`, after the type.
    fn after_type(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        writeln!(w)?;
        Converter::new(ctx).class().write(w)
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// The converter of a `char`, emitted once per module that has one.
///
/// A Rust `char` is one Unicode scalar value, which a C# `char` (one UTF-16
/// code unit) cannot hold outside the BMP, so the generated types declare it
/// as a `string`. `serde_json` writes it as a JSON string holding that one
/// scalar, as a value and as an object key, and rejects any other string.
/// The runtime's `JsonHelpers.Str` checks nothing, so this is generated rather
/// than added to the runtime, and an external serde package needs nothing
/// new. Every type is qualified, since a generated type could shadow it.
const FEATURE_CHAR: &str = r#"internal sealed class JsonCharConverter : global::System.Text.Json.Serialization.JsonConverter<string>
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
"#;

/// The runtime class the JSON helpers call, in `Facet.Runtime.Json`.
const JSON_SERDE: &str = "JsonSerde";

/// The `JsonSerialize` and `JsonDeserialize` methods, which call the runtime
/// class through the name `json_serde`.
fn json_helpers(type_name: &Code, json_serde: &Code) -> Code {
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

/// The full CLR name of the runtime class that holds the JSON converters, such as
/// `JsonHelpers.Tuple`. Only the JSON plugin declares this class in its
/// [`runtime_declarations`](EmitterPlugin::runtime_declarations).
pub(crate) const JSON_HELPERS: &str = "Facet.Runtime.Json.JsonHelpers";

/// The most elements a tuple can have with the JSON plugin: the runtime's
/// `JsonHelpers.Tuple` converters stop at twelve elements.
pub(crate) const MAX_TUPLE_LEN: usize = 12;

/// A C# string literal holding `value`.
fn literal(value: &str) -> String {
    crate::generation::literal::string(
        value,
        crate::generation::literal::UnicodeEscape::FourDigits,
        &[],
        // C# reads LINE SEPARATOR and PARAGRAPH SEPARATOR as new lines, which a string
        // literal cannot contain (CS1010).
        &['\u{2028}', '\u{2029}'],
    )
}

/// The [`literal`] that holds `value`, as [`Code`].
fn string_literal(value: &str) -> Code {
    Code::raw(literal(value))
}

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
    /// The C# spelling of the runtime class `JsonHelpers`.
    json_helpers: Code,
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
        let bare = name.to_upper_camel_case();
        let type_name = if hidden.contains(&bare) {
            format!(
                "global::{}.{bare}",
                naming::namespace_name(config.module_name())
            )
        } else {
            bare
        };
        let mut converter = Self {
            config,
            format: ctx.container.format,
            name,
            type_name: Code::raw(type_name),
            json_helpers: qualified("JsonHelpers", "Facet.Runtime.Json", config),
            hidden,
            converters: vec![],
        };
        for format in payload_formats(ctx.container.format) {
            let ty = converter.render(format);
            let expr = Code::raw(converter.converter(format));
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
        Code::raw(render_type_hiding(format, self.config, &self.hidden))
    }

    /// `, comparer` after the arguments of `JsonHelpers.Set` or `JsonHelpers.Map`,
    /// when an element or key of `format` needs a comparer to compare by
    /// content (redbadger/facet-generate#347), and nothing otherwise. Without
    /// it, the set or dictionary finds a `byte[]` or collection key by
    /// reference.
    fn key_comparer(&self, format: &Format) -> String {
        if needs_deep_equality(format) {
            format!(", {}", render_comparer(format, self.config, &self.hidden))
        } else {
            String::new()
        }
    }

    /// A C# expression for the converter that writes a value of `format` the
    /// way `serde_json` writes the Rust value.
    fn converter(&self, format: &Format) -> String {
        let json = self.json_helpers.as_str();
        let builtin = |name: &str| format!("{json}.{name}");
        match format {
            Format::TypeName(_) => format!("{json}.Of<{}>()", self.render(format).as_str()),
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
            Format::Char => "new JsonCharConverter()".to_string(),
            Format::Str => builtin("Str"),
            Format::Bytes => builtin("Bytes"),
            Format::Uuid => builtin("Uuid"),
            Format::Option(inner) => {
                let option = if is_value_type(inner, self.config) {
                    "Option"
                } else {
                    "OptionRef"
                };
                format!("{json}.{option}({})", self.converter(inner))
            }
            Format::Seq(inner) => format!("{json}.List({})", self.converter(inner)),
            Format::Set(inner) => {
                format!(
                    "{json}.Set({}{})",
                    self.converter(inner),
                    self.key_comparer(inner)
                )
            }
            Format::TupleArray { content, size } => {
                format!("{json}.Array({}, {size})", self.converter(content))
            }
            Format::Map { key, value } => format!(
                "{json}.Map({}, {}{})",
                self.converter(key),
                self.converter(value),
                self.key_comparer(key)
            ),
            Format::Tuple(formats) => match formats.as_slice() {
                [] => builtin("Unit"),
                // A one-element tuple is declared as its element, but
                // `serde_json` writes it as a one-element array.
                [format] => format!("{json}.Tuple({})", self.converter(format)),
                _ => format!(
                    "{json}.Tuple({})",
                    formats
                        .iter()
                        .map(|f| self.converter(f))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            },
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
                let index = number(index);
                code! { private static readonly $json_converter<$ty> _$index = $expr; }
            })
            .collect();
        if let ContainerFormat::Enum(_, tagging, _) = self.format {
            let json_enum = self.qualified("JsonEnum", "Facet.Runtime.Json");
            let arguments = enum_arguments(self.name, tagging);
            statics.push(code! { private static readonly $json_enum _enum = new($arguments); });
        }
        // A blank line comes after the fields, if there are any.
        let statics = code! { $statics }.with_suffix("\n");
        let methods = match self.format {
            ContainerFormat::UnitStruct(_) => self.unit_struct_methods(),
            ContainerFormat::NewTypeStruct(..) => self.newtype_struct_methods(),
            ContainerFormat::TupleStruct(formats, _) => self.tuple_struct_methods(formats),
            ContainerFormat::Struct(fields, _) => self.struct_methods(fields),
            ContainerFormat::Enum(variants, tagging, _) => self.enum_methods(variants, tagging),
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
        let json = &self.json_helpers;
        let ty = &self.type_name;
        let label = string_literal(self.name);
        let read = self.read_signature("Read");
        let write = self.write_signature("Write");

        code! {
            $read
            {
                $json.ReadUnit(ref reader, $label);
                return new $ty();
            }

            $write
            {
                writer.WriteNullValue();
            }
        }
    }

    /// Rust writes a newtype struct as the value it wraps, and a newtype of a
    /// map key as that key. The key goes through `JsonHelpers.WriteKey`, which
    /// throws for a `null` key, as Rust does for a `None` key. Thus a newtype
    /// over an `Option` can be a map key (redbadger/facet-generate#399).
    fn newtype_struct_methods(&self) -> Code {
        let json = &self.json_helpers;
        let ty = &self.type_name;
        let property = Code::raw(naming::property_name(self.name, "value"));
        let read = self.read_signature("Read");
        let write = self.write_signature("Write");
        let read_key = self.read_signature("ReadAsPropertyName");
        let write_key = self.write_signature("WriteAsPropertyName");

        code! {
            $read
            {
                return new $ty { $property = $json.Read(_0, ref reader, options) };
            }

            $write
            {
                _0.Write(writer, value.$property, options);
            }

            $read_key
            {
                return new $ty { $property = $json.ReadKey(_0, ref reader, options) };
            }

            $write_key
            {
                $json.WriteKey(_0, writer, value.$property, options);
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
            .map(|(index, property)| {
                let index = number(index);
                code! { $property = e$index }
            })
            .collect();
        let read_elements = self.read_elements(0, formats.len(), self.name);
        let write_elements = write_elements("writer", 0, &properties, "value");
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
        let write_fields = self.write_fields("writer", 0, fields, &properties, "value");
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
        let json = &self.json_helpers;
        let label = string_literal(label);
        let elements: Vec<Code> = (0..count)
            .map(|i| {
                let index = number(i);
                let converter = number(first + i);
                code! { var e$index = $json.Element(_$converter, ref reader, options, $label); }
            })
            .collect();

        code! {
            $json.StartArray(ref reader, $label);
            $elements
            $json.EndArray(ref reader, $label);
        }
    }

    /// The statements that read the object `fields` into `f0`, `f1`, … with the
    /// converters from `_{first}`. The local `has0` and so on is `true` when the object has the
    /// key of a field that is not optional.
    fn read_fields(&self, first: usize, fields: &[Named<Format>], label: &str) -> Code {
        let json = &self.json_helpers;
        let label = string_literal(label);
        let locals: Vec<Code> = fields
            .iter()
            .enumerate()
            .map(|(index, field)| {
                let index = number(index);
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
                .map(|(i, field)| {
                    let index = number(i);
                    let converter = number(first + i);
                    let key = string_literal(&field.name);
                    let set_has = (!is_optional(&field.value)).then(|| code! { has$index = true; });
                    code! {
                        case $key:
                            f$index = $json.Read(_$converter, ref reader, options);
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
            $json.StartObject(ref reader, $label);
            $locals
            while ($json.NextField(ref reader, out var key))
            {
                $read_field
            }
        }
    }

    /// The expressions that hold the values of `fields`, after the code from
    /// [`read_fields`](Self::read_fields).
    fn field_values(&self, fields: &[Named<Format>], label: &str) -> Vec<Code> {
        let json = &self.json_helpers;
        let label = string_literal(label);
        fields
            .iter()
            .enumerate()
            .map(|(index, field)| {
                let index = number(index);
                if is_optional(&field.value) {
                    code! { f$index }
                } else {
                    let key = string_literal(&field.name);
                    code! { $json.Required(has$index, f$index, $key, $label) }
                }
            })
            .collect()
    }

    /// The statements that write `fields` of `value`, its C# `properties`, as
    /// the fields of an object keyed by their wire names, with the converters
    /// from `_{first}`.
    fn write_fields(
        &self,
        writer: &'static str,
        first: usize,
        fields: &[Named<Format>],
        properties: &[Code],
        value: &'static str,
    ) -> Vec<Code> {
        let json = &self.json_helpers;
        let writer = Code::raw(writer);
        let value = Code::raw(value);
        fields
            .iter()
            .zip(properties)
            .enumerate()
            .map(|(i, (field, property))| {
                let key = string_literal(&field.name);
                let converter = number(first + i);
                code! { $json.WriteField($writer, $key, _$converter, $value.$property, options); }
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
        // A unit variant can be a map key, which Rust writes as its name. A
        // blank line comes after the methods.
        let key_methods = (unit_enum && matches!(tagging, EnumTagging::External))
            .then(|| self.unit_enum_key_methods(variants).with_suffix("\n"));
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
            let member = Code::raw(self.variant_name(variant, true));
            let wire = string_literal(&variant.name);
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
    fn variant_name(&self, variant: &Named<VariantFormat>, unit_enum: bool) -> String {
        if unit_enum {
            variant.name.to_upper_camel_case()
        } else {
            naming::variant_record_name(self.name, &variant.name)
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
        let name = Code::raw(self.variant_name(variant, unit_enum));
        let wire = string_literal(&variant.name);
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
                let method = Code::raw(match (tagging, format.as_ref()) {
                    (EnumTagging::Internal { .. }, Format::TypeName(name))
                        if self.config.external_unit_variants(name).is_some() =>
                    {
                        "WriteExternalVariant"
                    }
                    _ => "WriteVariant",
                });
                let converter = number(first);
                let property = &properties[0];
                code! {
                    _enum.$method(writer, $wire, w => _$converter.Write(w, v.$property, options));
                }
            }
            VariantFormat::Tuple(_) => {
                let write_elements = write_elements("w", first, &properties, "v");
                code! {
                    _enum.WriteVariant(writer, $wire, w =>
                    {
                        $write_elements
                    });
                }
            }
            VariantFormat::Struct(fields) => {
                let write_fields = self.write_fields("w", first, fields, &properties, "v");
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
        let json = &self.json_helpers;
        let ty = &self.type_name;
        let name = Code::raw(self.variant_name(variant, unit_enum));
        let wire = string_literal(&variant.name);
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
                let converter = number(first);
                code! {
                    case $wire:
                    {
                        _enum.Payload(hasPayload, $wire);
                        $read_unit
                        return new $ty.$name($json.Read(_$converter, ref unit, options));
                    }
                }
            }
            VariantFormat::NewType(_) => {
                let converter = number(first);
                code! {
                    case $wire:
                        _enum.Payload(hasPayload, $wire);
                        return new $ty.$name($json.Read(_$converter, ref reader, options));
                }
            }
            VariantFormat::Tuple(formats) => {
                let read_elements = self.read_elements(first, formats.len(), &label);
                let elements: Vec<Code> = (0..formats.len())
                    .map(|index| {
                        let index = number(index);
                        code! { e$index }
                    })
                    .collect();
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
    /// do not change. It uses only the runtime calls of 0.23.0, so it also
    /// builds with a runtime that 0.23.0 generated.
    fn read_internal_unit(&self, label: &str) -> Code {
        let message = string_literal(&format!(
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
fn write_elements(
    writer: &'static str,
    first: usize,
    properties: &[Code],
    value: &'static str,
) -> Code {
    let writer = Code::raw(writer);
    let value = Code::raw(value);
    let elements: Vec<Code> = properties
        .iter()
        .enumerate()
        .map(|(i, property)| {
            let converter = number(first + i);
            code! { _$converter.Write($writer, $value.$property, options); }
        })
        .collect();

    code! {
        $writer.WriteStartArray();
        $elements
        $writer.WriteEndArray();
    }
}

/// The number at the end of a generated name, such as the converter `_0` or
/// the local `e0`.
fn number(index: usize) -> Code {
    Code::raw(index.to_string())
}

/// `name`, one of the runtime's or `System.Text.Json`'s types, qualified
/// when the module declares a type of the same name.
fn qualified(name: &str, namespace: &str, config: &CodeGeneratorConfig) -> Code {
    Code::raw(if naming::shadows(name, config) {
        format!("global::{namespace}.{name}")
    } else {
        name.to_string()
    })
}

/// The arguments constructing an enum's `JsonEnum`, with its tagging.
fn enum_arguments(name: &str, tagging: &EnumTagging) -> Code {
    let name = string_literal(name);
    match tagging {
        EnumTagging::External => name,
        EnumTagging::Internal { tag } => {
            let tag = string_literal(tag);
            code! { $name, tag: $tag }
        }
        EnumTagging::Adjacent { tag, content } => {
            let tag = string_literal(tag);
            let content = string_literal(content);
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
        ContainerFormat::Enum(variants, _, _) => variants
            .values()
            .flat_map(|v| variant_formats(&v.value))
            .collect(),
    }
}

#[cfg(test)]
#[path = "csharp_tests.rs"]
mod tests;
