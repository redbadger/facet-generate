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
    csharp::{
        CSharp, is_value_type, naming, needs_deep_equality, render_comparer, render_type_hiding,
        serde_runtime_files,
    },
    indent::{self, IndentWrite},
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
        let type_name = ctx.name().to_upper_camel_case();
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
        write_json_helpers(w, &type_name, &json_serde)
    }

    /// Emits the type's `{Type}JsonConverter`, after the type.
    fn after_type(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        writeln!(w)?;
        Converter::new(ctx).write(w)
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

/// Writes `JsonSerialize` / `JsonDeserialize` methods backed by `JsonSerde`,
/// called through `json_serde`.
fn write_json_helpers(
    w: &mut dyn IndentWrite,
    type_name: &str,
    json_serde: &str,
) -> io::Result<()> {
    writeln!(w, "public string JsonSerialize()")?;
    indent::block(w, |w| writeln!(w, "return {json_serde}.Serialize(this);"))?;
    writeln!(w)?;
    writeln!(w, "public static {type_name} JsonDeserialize(string input)")?;
    indent::block(w, |w| {
        writeln!(w, "return {json_serde}.Deserialize<{type_name}>(input);")
    })?;
    Ok(())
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

/// The type the reader and writer methods take, which the inherited `Type`
/// property would hide.
const SYSTEM_TYPE: &str = "global::System.Type";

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
    type_name: String,
    hidden: Vec<String>,
    /// The type and expression of each field `_0`, `_1`, … holding a
    /// converter, in the order the payloads are written.
    converters: Vec<(String, String)>,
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
            type_name,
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

    /// `name`, one of the runtime's or `System.Text.Json`'s types, qualified
    /// when the module declares a type of the same name.
    fn qualified(&self, name: &str, namespace: &str) -> String {
        if naming::shadows(name, self.config) {
            format!("global::{namespace}.{name}")
        } else {
            name.to_string()
        }
    }

    fn json_helpers(&self) -> String {
        self.qualified("JsonHelpers", "Facet.Runtime.Json")
    }

    fn reader(&self) -> String {
        self.qualified("Utf8JsonReader", "System.Text.Json")
    }

    fn writer(&self) -> String {
        self.qualified("Utf8JsonWriter", "System.Text.Json")
    }

    fn options(&self) -> String {
        self.qualified("JsonSerializerOptions", "System.Text.Json")
    }

    fn render(&self, format: &Format) -> String {
        render_type_hiding(format, self.config, &self.hidden)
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
        let json = self.json_helpers();
        let builtin = |name: &str| format!("{json}.{name}");
        match format {
            Format::TypeName(_) => format!("{json}.Of<{}>()", self.render(format)),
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
    fn read_signature(&self, method: &str) -> String {
        format!(
            "public override {} {method}(ref {} reader, {SYSTEM_TYPE} typeToConvert, {} options)",
            self.type_name,
            self.reader(),
            self.options()
        )
    }

    /// `public override void Write(…)`, the signature of a writer method.
    fn write_signature(&self, method: &str) -> String {
        format!(
            "public override void {method}({} writer, {} value, {} options)",
            self.writer(),
            self.type_name,
            self.options()
        )
    }

    fn write(&self, w: &mut dyn IndentWrite) -> io::Result<()> {
        let json_converter = self.qualified("JsonConverter", "System.Text.Json.Serialization");
        write!(
            w,
            "public sealed class {} : {json_converter}<{}> ",
            converter_name(self.name),
            self.type_name
        )?;
        indent::block(w, |w| {
            for (index, (ty, expr)) in self.converters.iter().enumerate() {
                writeln!(
                    w,
                    "private static readonly {json_converter}<{ty}> _{index} = {expr};"
                )?;
            }
            if let ContainerFormat::Enum(_, tagging, _) = self.format {
                writeln!(
                    w,
                    "private static readonly {} _enum = new({});",
                    self.qualified("JsonEnum", "Facet.Runtime.Json"),
                    enum_arguments(self.name, tagging)
                )?;
            }
            if !self.converters.is_empty() || matches!(self.format, ContainerFormat::Enum(..)) {
                writeln!(w)?;
            }
            writeln!(w, "public override bool HandleNull => true;")?;
            writeln!(w)?;
            match self.format {
                ContainerFormat::UnitStruct(_) => self.write_unit_struct(w),
                ContainerFormat::NewTypeStruct(..) => self.write_newtype_struct(w),
                ContainerFormat::TupleStruct(formats, _) => self.write_tuple_struct(w, formats),
                ContainerFormat::Struct(fields, _) => self.write_struct(w, fields),
                ContainerFormat::Enum(variants, tagging, _) => {
                    self.write_enum(w, variants, tagging)
                }
            }
        })
    }

    /// Writes a method whose signature is `signature` and body `body`.
    fn method(
        w: &mut dyn IndentWrite,
        signature: &str,
        body: impl FnOnce(&mut dyn IndentWrite) -> io::Result<()>,
    ) -> io::Result<()> {
        writeln!(w, "{signature}")?;
        indent::block(w, |w| body(w))
    }

    /// Rust writes a unit struct as `null`. The reader also accepts `{}`.
    /// A braced struct with no fields left is an empty `Struct` in the
    /// registry, not a unit struct, and is written as `{}`.
    fn write_unit_struct(&self, w: &mut dyn IndentWrite) -> io::Result<()> {
        let json = self.json_helpers();
        Self::method(w, &self.read_signature("Read"), |w| {
            writeln!(w, "{json}.ReadUnit(ref reader, {});", literal(self.name))?;
            writeln!(w, "return new {}();", self.type_name)
        })?;
        writeln!(w)?;
        Self::method(w, &self.write_signature("Write"), |w| {
            writeln!(w, "writer.WriteNullValue();")
        })
    }

    /// Rust writes a newtype struct as the value it wraps, and a newtype of a
    /// map key as that key. The key goes through `JsonHelpers.WriteKey`, which
    /// throws for a `null` key, as Rust does for a `None` key. Thus a newtype
    /// over an `Option` can be a map key (redbadger/facet-generate#399).
    fn write_newtype_struct(&self, w: &mut dyn IndentWrite) -> io::Result<()> {
        let json = self.json_helpers();
        let ty = &self.type_name;
        let value = naming::property_name(self.name, "value");
        Self::method(w, &self.read_signature("Read"), |w| {
            writeln!(
                w,
                "return new {ty} {{ {value} = {json}.Read(_0, ref reader, options) }};"
            )
        })?;
        writeln!(w)?;
        Self::method(w, &self.write_signature("Write"), |w| {
            writeln!(w, "_0.Write(writer, value.{value}, options);")
        })?;
        writeln!(w)?;
        Self::method(w, &self.read_signature("ReadAsPropertyName"), |w| {
            writeln!(
                w,
                "return new {ty} {{ {value} = {json}.ReadKey(_0, ref reader, options) }};"
            )
        })?;
        writeln!(w)?;
        Self::method(w, &self.write_signature("WriteAsPropertyName"), |w| {
            writeln!(w, "{json}.WriteKey(_0, writer, value.{value}, options);")
        })
    }

    /// Rust writes a tuple struct as an array.
    fn write_tuple_struct(&self, w: &mut dyn IndentWrite, formats: &[Format]) -> io::Result<()> {
        let properties = Shape::Tuple(formats)
            .member_refs()
            .into_iter()
            .map(|(member, _)| naming::property_name(self.name, &member))
            .collect::<Vec<_>>();
        Self::method(w, &self.read_signature("Read"), |w| {
            self.read_elements(w, 0, formats.len(), self.name)?;
            let assignments = properties
                .iter()
                .enumerate()
                .map(|(i, property)| format!("{property} = e{i}"))
                .collect::<Vec<_>>();
            writeln!(
                w,
                "return new {} {{ {} }};",
                self.type_name,
                assignments.join(", ")
            )
        })?;
        writeln!(w)?;
        Self::method(w, &self.write_signature("Write"), |w| {
            write_elements(w, "writer", 0, &properties, "value")
        })
    }

    /// A struct with named fields is a JSON object keyed by the fields' wire
    /// names.
    fn write_struct(&self, w: &mut dyn IndentWrite, fields: &[Named<Format>]) -> io::Result<()> {
        let properties = naming::struct_properties(self.name, fields);
        Self::method(w, &self.read_signature("Read"), |w| {
            let values = self.read_fields(w, 0, fields, self.name)?;
            let assignments = properties
                .iter()
                .zip(values)
                .map(|(property, value)| format!("{property} = {value},"))
                .collect::<Vec<_>>();
            if assignments.is_empty() {
                return writeln!(w, "return new {}();", self.type_name);
            }
            writeln!(w, "return new {}", self.type_name)?;
            indent::expr_block(w, |w| {
                for assignment in &assignments {
                    writeln!(w, "{assignment}")?;
                }
                Ok(())
            })?;
            writeln!(w, ";")
        })?;
        writeln!(w)?;
        Self::method(w, &self.write_signature("Write"), |w| {
            writeln!(w, "writer.WriteStartObject();")?;
            self.write_fields(w, "writer", 0, fields, &properties, "value")?;
            writeln!(w, "writer.WriteEndObject();")
        })
    }

    /// Reads `count` array elements into `e0`, `e1`, … with the converters
    /// from `_{first}`.
    fn read_elements(
        &self,
        w: &mut dyn IndentWrite,
        first: usize,
        count: usize,
        label: &str,
    ) -> io::Result<()> {
        let json = self.json_helpers();
        let label = literal(label);
        writeln!(w, "{json}.StartArray(ref reader, {label});")?;
        for i in 0..count {
            writeln!(
                w,
                "var e{i} = {json}.Element(_{}, ref reader, options, {label});",
                first + i
            )?;
        }
        writeln!(w, "{json}.EndArray(ref reader, {label});")
    }

    /// Reads the object `fields` with the converters from `_{first}`, and
    /// returns the expressions holding their values.
    fn read_fields(
        &self,
        w: &mut dyn IndentWrite,
        first: usize,
        fields: &[Named<Format>],
        label: &str,
    ) -> io::Result<Vec<String>> {
        let json = self.json_helpers();
        let label = literal(label);
        writeln!(w, "{json}.StartObject(ref reader, {label});")?;
        for (i, field) in fields.iter().enumerate() {
            let ty = self.render(&field.value);
            if is_optional(&field.value) {
                writeln!(w, "{ty} f{i} = default;")?;
            } else {
                writeln!(w, "{ty} f{i} = default!;")?;
                writeln!(w, "var has{i} = false;")?;
            }
        }
        writeln!(w, "while ({json}.NextField(ref reader, out var key))")?;
        indent::block(w, |w| {
            if fields.is_empty() {
                return writeln!(w, "reader.Skip();");
            }
            writeln!(w, "switch (key)")?;
            indent::block(w, |w| {
                for (i, field) in fields.iter().enumerate() {
                    indent::case(w, literal(&field.name), |w| {
                        writeln!(
                            w,
                            "f{i} = {json}.Read(_{}, ref reader, options);",
                            first + i
                        )?;
                        if !is_optional(&field.value) {
                            writeln!(w, "has{i} = true;")?;
                        }
                        writeln!(w, "break;")
                    })?;
                }
                indent::default_case(w, |w| {
                    writeln!(w, "reader.Skip();")?;
                    writeln!(w, "break;")
                })?;
                Ok(())
            })
        })?;
        Ok(fields
            .iter()
            .enumerate()
            .map(|(i, field)| {
                if is_optional(&field.value) {
                    format!("f{i}")
                } else {
                    format!(
                        "{json}.Required(has{i}, f{i}, {}, {label})",
                        literal(&field.name)
                    )
                }
            })
            .collect())
    }

    /// Writes `fields` of `value`, its C# `properties`, as the fields of an
    /// object keyed by their wire names, with the converters from `_{first}`.
    fn write_fields(
        &self,
        w: &mut dyn IndentWrite,
        writer: &str,
        first: usize,
        fields: &[Named<Format>],
        properties: &[String],
        value: &str,
    ) -> io::Result<()> {
        let json = self.json_helpers();
        for (i, (field, property)) in fields.iter().zip(properties).enumerate() {
            writeln!(
                w,
                "{json}.WriteField({writer}, {}, _{}, {value}.{property}, options);",
                literal(&field.name),
                first + i,
            )?;
        }
        Ok(())
    }

    /// An enum is written as its variant, tagged as the registry records:
    /// externally — `"Unit"`, `{"NewType": …}`, `{"Tuple": […]}`,
    /// `{"Struct": {…}}` — or internally or adjacently, per
    /// `#[facet(tag, content)]`.
    fn write_enum(
        &self,
        w: &mut dyn IndentWrite,
        variants: &BTreeMap<u32, Named<VariantFormat>>,
        tagging: &EnumTagging,
    ) -> io::Result<()> {
        let unit_enum = Shape::Enum(variants).all_unit();
        let ty = &self.type_name;
        // The first converter field of each variant's payload.
        let mut firsts = Vec::with_capacity(variants.len());
        let mut next = 0;
        for variant in variants.values() {
            firsts.push(next);
            next += variant_formats(&variant.value).len();
        }

        Self::method(w, &self.read_signature("Read"), |w| {
            writeln!(w, "return _enum.Read(ref reader, options, _readVariant);")
        })?;
        writeln!(w)?;
        Self::method(w, &self.write_signature("Write"), |w| {
            writeln!(w, "switch (value)")?;
            indent::block(w, |w| {
                for (variant, first) in variants.values().zip(&firsts) {
                    self.write_variant(w, variant, tagging, *first, unit_enum)?;
                }
                indent::default_case(w, |w| {
                    writeln!(
                        w,
                        "throw new global::System.ArgumentOutOfRangeException(nameof(value));"
                    )
                })?;
                Ok(())
            })
        })?;

        if unit_enum && matches!(tagging, EnumTagging::External) {
            // A unit variant can be a map key, which Rust writes as its name.
            writeln!(w)?;
            Self::method(w, &self.read_signature("ReadAsPropertyName"), |w| {
                writeln!(w, "var variant = reader.GetString()!;")?;
                writeln!(w, "switch (variant)")?;
                indent::block(w, |w| {
                    for variant in variants.values() {
                        indent::case(w, literal(&variant.name), |w| {
                            writeln!(w, "return {ty}.{};", variant.name.to_upper_camel_case())
                        })?;
                    }
                    indent::default_case(w, |w| writeln!(w, "throw _enum.Unknown(variant);"))?;
                    Ok(())
                })
            })?;
            writeln!(w)?;
            Self::method(w, &self.write_signature("WriteAsPropertyName"), |w| {
                writeln!(w, "switch (value)")?;
                indent::block(w, |w| {
                    for variant in variants.values() {
                        indent::case(
                            w,
                            format_args!("{ty}.{}", variant.name.to_upper_camel_case()),
                            |w| {
                                writeln!(
                                    w,
                                    "writer.WritePropertyName({});",
                                    literal(&variant.name)
                                )?;
                                writeln!(w, "break;")
                            },
                        )?;
                    }
                    indent::default_case(w, |w| {
                        writeln!(
                            w,
                            "throw new global::System.ArgumentOutOfRangeException(nameof(value));"
                        )
                    })?;
                    Ok(())
                })
            })?;
        }

        writeln!(w)?;
        let signature = format!(
            "private static {ty} _readVariant(string variant, bool hasPayload, ref {} reader, {} options)",
            self.reader(),
            self.options()
        );
        Self::method(w, &signature, |w| {
            writeln!(w, "switch (variant)")?;
            indent::block(w, |w| {
                for (variant, first) in variants.values().zip(&firsts) {
                    self.read_variant(w, variant, tagging, *first, unit_enum)?;
                }
                indent::default_case(w, |w| writeln!(w, "throw _enum.Unknown(variant);"))?;
                Ok(())
            })
        })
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
        w: &mut dyn IndentWrite,
        variant: &Named<VariantFormat>,
        tagging: &EnumTagging,
        first: usize,
        unit_enum: bool,
    ) -> io::Result<()> {
        let ty = &self.type_name;
        let csharp = self.variant_name(variant, unit_enum);
        let wire = literal(&variant.name);
        let properties = naming::variant_properties(self.name, variant)
            .into_iter()
            .map(|(name, _)| name)
            .collect::<Vec<_>>();
        // A variant with a payload binds the record to `v`.
        let binding = if matches!(variant.value, VariantFormat::Unit) {
            ""
        } else {
            " v"
        };
        indent::case(w, format_args!("{ty}.{csharp}{binding}"), |w| {
            match &variant.value {
                VariantFormat::Unit => {
                    writeln!(w, "_enum.WriteVariant(writer, {wire});")?;
                }
                VariantFormat::NewType(format) => {
                    // An externally tagged enum writes a unit variant as an
                    // object in the object of an internal tag. A newtype struct
                    // that wraps such an enum does the same.
                    let method = match (tagging, format.as_ref()) {
                        (EnumTagging::Internal { .. }, Format::TypeName(name))
                            if self.config.external_unit_variants(name).is_some() =>
                        {
                            "WriteExternalVariant"
                        }
                        _ => "WriteVariant",
                    };
                    writeln!(
                        w,
                        "_enum.{method}(writer, {wire}, w => _{first}.Write(w, v.{}, options));",
                        properties[0]
                    )?;
                }
                VariantFormat::Tuple(_) => {
                    write!(w, "_enum.WriteVariant(writer, {wire}, w =>")?;
                    writeln!(w)?;
                    indent::expr_block(w, |w| write_elements(w, "w", first, &properties, "v"))?;
                    writeln!(w, ");")?;
                }
                VariantFormat::Struct(fields) => {
                    writeln!(w, "_enum.WriteStructVariant(writer, {wire}, w =>")?;
                    indent::expr_block(w, |w| {
                        self.write_fields(w, "w", first, fields, &properties, "v")
                    })?;
                    writeln!(w, ");")?;
                }
            }
            debug_assert!(!unit_enum || matches!(variant.value, VariantFormat::Unit));
            writeln!(w, "break;")
        })
    }

    /// The `case` of `_readVariant` that reads `variant`.
    fn read_variant(
        &self,
        w: &mut dyn IndentWrite,
        variant: &Named<VariantFormat>,
        tagging: &EnumTagging,
        first: usize,
        unit_enum: bool,
    ) -> io::Result<()> {
        let json = self.json_helpers();
        let ty = &self.type_name;
        let csharp = self.variant_name(variant, unit_enum);
        let wire = literal(&variant.name);
        let label = format!("{}.{}", self.name, variant.name);
        writeln!(w, "case {wire}:")?;
        match &variant.value {
            VariantFormat::Unit => {
                indent::indent(w, |w| {
                    writeln!(w, "_enum.Unit(hasPayload, ref reader, {wire});")?;
                    if unit_enum {
                        writeln!(w, "return {ty}.{csharp};")
                    } else {
                        writeln!(w, "return new {ty}.{csharp}();")
                    }
                })?;
            }
            VariantFormat::NewType(format)
                if matches!(tagging, EnumTagging::Internal { .. })
                    && self.is_unit_payload(format) =>
            {
                indent::block(w, |w| {
                    writeln!(w, "_enum.Payload(hasPayload, {wire});")?;
                    self.read_internal_unit(w, &label)?;
                    writeln!(
                        w,
                        "return new {ty}.{csharp}({json}.Read(_{first}, ref unit, options));"
                    )
                })?;
            }
            VariantFormat::NewType(_) => {
                indent::indent(w, |w| {
                    writeln!(w, "_enum.Payload(hasPayload, {wire});")?;
                    writeln!(
                        w,
                        "return new {ty}.{csharp}({json}.Read(_{first}, ref reader, options));"
                    )
                })?;
            }
            VariantFormat::Tuple(formats) => {
                indent::block(w, |w| {
                    writeln!(w, "_enum.Payload(hasPayload, {wire});")?;
                    self.read_elements(w, first, formats.len(), &label)?;
                    let elements = (0..formats.len())
                        .map(|i| format!("e{i}"))
                        .collect::<Vec<_>>();
                    writeln!(w, "return new {ty}.{csharp}({});", elements.join(", "))
                })?;
            }
            VariantFormat::Struct(fields) => {
                indent::block(w, |w| {
                    writeln!(w, "_enum.Payload(hasPayload, {wire});")?;
                    let values = self.read_fields(w, first, fields, &label)?;
                    if values.is_empty() {
                        return writeln!(w, "return new {ty}.{csharp}();");
                    }
                    writeln!(w, "return new {ty}.{csharp}(")?;
                    indent::indent(w, |w| {
                        let last = values.len() - 1;
                        for (i, value) in values.iter().enumerate() {
                            let separator = if i == last { ");" } else { "," };
                            writeln!(w, "{value}{separator}")?;
                        }
                        Ok(())
                    })
                })?;
            }
        }
        Ok(())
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

    /// Checks that the object at `reader`, the object of the tag without the
    /// tag, is empty, and declares the local `unit`, a reader at `null`. The
    /// payload's converter reads `null` as `()` through each newtype struct in
    /// the chain. `label` names the variant in the error.
    ///
    /// The code names the types of `System.Text.Json` in full, so the usings
    /// do not change. It uses only the runtime calls of 0.23.0, so it also
    /// builds with a runtime that 0.23.0 generated.
    fn read_internal_unit(&self, w: &mut dyn IndentWrite, label: &str) -> io::Result<()> {
        let tokens = "global::System.Text.Json.JsonTokenType";
        writeln!(
            w,
            "if (reader.TokenType != {tokens}.StartObject || !reader.Read() || reader.TokenType != {tokens}.EndObject)"
        )?;
        indent::block(w, |w| {
            writeln!(
                w,
                "throw new global::System.Text.Json.JsonException({});",
                literal(&format!(
                    "{label} holds (): its object must hold only the tag"
                ))
            )
        })?;
        writeln!(w, "var unit = new {}(\"null\"u8);", self.reader())?;
        writeln!(w, "unit.Read();")
    }
}

/// Writes the C# `properties` of `value`, its `Field0`, `Field1`, …, as an
/// array, with the converters from `_{first}`.
fn write_elements(
    w: &mut dyn IndentWrite,
    writer: &str,
    first: usize,
    properties: &[String],
    value: &str,
) -> io::Result<()> {
    writeln!(w, "{writer}.WriteStartArray();")?;
    for (i, property) in properties.iter().enumerate() {
        writeln!(
            w,
            "_{}.Write({writer}, {value}.{property}, options);",
            first + i
        )?;
    }
    writeln!(w, "{writer}.WriteEndArray();")
}

/// The arguments constructing an enum's `JsonEnum`, with its tagging.
fn enum_arguments(name: &str, tagging: &EnumTagging) -> String {
    match tagging {
        EnumTagging::External => literal(name),
        EnumTagging::Internal { tag } => format!("{}, tag: {}", literal(name), literal(tag)),
        EnumTagging::Adjacent { tag, content } => format!(
            "{}, tag: {}, content: {}",
            literal(name),
            literal(tag),
            literal(content)
        ),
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
