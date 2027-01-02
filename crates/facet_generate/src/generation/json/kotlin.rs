//! `EmitterPlugin<Kotlin>` implementation for the [`JsonPlugin`].
//!
//! Generated types are `@Serializable` and are encoded with
//! kotlinx.serialization's `Json`, in the shape `serde_json` gives the same
//! Rust types — so JSON written on either side reads on the other.
//!
//! # What this plugin handles
//!
//! | Extension point | What it provides |
//! |---|---|
//! | `imports` | `kotlinx.serialization` imports, and the runtime's JSON serializers |
//! | `type_annotations` | `@Serializable`, naming the type's own serializer where it has one |
//! | `field_annotations` | `@SerialName` with the field's wire name (and `@EncodeDefault` on an optional field) |
//! | `enum_variant_annotations` | `@SerialName` with the variant's wire name |
//! | `type_body` | the `serialName` accessor of an `enum class`, and a nested `JsonSerializer` object where the type needs one |
//! | `module_items` | serializers for `Bytes`, `UUID` and `BigInteger`, and the `Bytes` and `UUID` aliases |
//! | `runtime_files` | the serde runtime, and `JsonCoding.kt` |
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
//! | `char`, `Uuid` | string |
//! | 64- and 128-bit integer | number, written and read exactly |
//! | enum | externally tagged — `"Unit"`, `{"NewType": …}`, `{"Tuple": […]}`, `{"Struct": {…}}` — or internally / adjacently tagged per `#[facet(tag, content)]` |
//!
//! # Generated and hand-written serializers
//!
//! A struct with named fields whose every field kotlinx already encodes the
//! way Rust does is left to the serializer the compiler plugin generates, with
//! `@SerialName` giving each field its wire name. An `enum class` of unit
//! variants is too, when it is externally tagged. Every other type — unit,
//! newtype and tuple structs, a struct holding `()`, a tuple or a 128-bit
//! integer, and every enum with data or a tag — names a nested
//! `JsonSerializer` object, built on the runtime's `JsonElementSerializer` or
//! `JsonNewTypeSerializer`.

use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::generation::{
    CodeGeneratorConfig, Feature, GenerationError, PackageLocation, SERDE_NAMESPACE,
    code::{Code, code},
    item::FixedItem,
    kotlin::{Kotlin, code, naming, serde_runtime_files},
    plugin::{EmitContext, EmitterPlugin, Item, ModuleView, RuntimeFile},
    shape::Shape,
};
use crate::reflection::format::{
    ContainerFormat, EnumFormat, EnumTagging, Format, Named, VariantFormat,
};

use super::JsonPlugin;

/// The JSON items for `Bytes`: a custom `KSerializer<com.novi.serde.Bytes>` that
/// writes the serde runtime's `Bytes` class as a JSON array of numbers
/// from 0 to 255, as `serde_json` writes a `Vec<u8>`, plus the `Bytes` alias
/// that binds it to the emitted type name.
///
/// The emitter writes a bare `Bytes` for [`Format::Bytes`](crate::reflection::format::Format::Bytes),
/// and `com.novi.serde.Bytes` is not itself `@Serializable`, so without this
/// alias kotlinx.serialization has neither a name nor a serializer for it.
const BYTES: &[FixedItem] = &[
    FixedItem::class(
        "BytesSerializer",
        code! {
            private object BytesSerializer : KSerializer<com.novi.serde.Bytes> {
                private val delegate = ListSerializer(kotlin.UByte.serializer())
                override val descriptor = delegate.descriptor
                override fun deserialize(decoder: Decoder): com.novi.serde.Bytes =
                    com.novi.serde.Bytes(decoder.decodeSerializableValue(delegate).map { it.toByte() }.toByteArray())
                override fun serialize(encoder: Encoder, value: com.novi.serde.Bytes) =
                    encoder.encodeSerializableValue(delegate, value.content.map { it.toUByte() })
            }
        },
    ),
    FixedItem::type_alias(
        "Bytes",
        code! { typealias Bytes = @Serializable(with = BytesSerializer::class) com.novi.serde.Bytes },
    ),
];

/// The JSON items for `UUID`: a custom `KSerializer<java.util.UUID>` that
/// round-trips `UUID` values through JSON string literals.
const UUID: &[FixedItem] = &[
    FixedItem::class(
        "UUIDSerializer",
        code! {
            private object UUIDSerializer : KSerializer<java.util.UUID> {
                override val descriptor = PrimitiveSerialDescriptor("UUID", PrimitiveKind.STRING)
                override fun deserialize(decoder: Decoder): java.util.UUID = java.util.UUID.fromString(decoder.decodeString())
                override fun serialize(encoder: Encoder, value: java.util.UUID) = encoder.encodeString(value.toString())
            }
        },
    ),
    FixedItem::type_alias(
        "UUID",
        code! { typealias UUID = @Serializable(with = UUIDSerializer::class) java.util.UUID },
    ),
];

/// The JSON item for `BigInteger`: a custom `KSerializer<BigInteger>` that
/// round-trips a 128-bit integer through an unquoted JSON number, as
/// `serde_json` writes it.
///
/// The types that hold one name it in their own serializers: a `typealias`
/// cannot bind it, since the module's `import java.math.BigInteger` outranks
/// a same-package declaration.
const BIGINT: &[FixedItem] = &[FixedItem::class(
    "BigIntegerSerializer",
    code! {
        @OptIn(ExperimentalSerializationApi::class)
        private object BigIntegerSerializer : KSerializer<BigInteger> {
            override val descriptor =
                PrimitiveSerialDescriptor("java.math.BigInteger", PrimitiveKind.STRING)

            override fun deserialize(decoder: Decoder): BigInteger =
                when (decoder) {
                    is JsonDecoder -> decoder.decodeJsonElement().jsonPrimitive.content.toBigInteger()
                    else -> decoder.decodeString().toBigInteger()
                }

            override fun serialize(encoder: Encoder, value: BigInteger) =
                when (encoder) {
                    is JsonEncoder -> encoder.encodeJsonElement(JsonUnquotedLiteral(value.toString()))
                    else -> encoder.encodeString(value.toString())
                }
        }
    },
)];

/// The name of the serializer object nested in each type that has one.
const SERIALIZER: Code = code! { JsonSerializer };

/// The runtime's serializer of `()` and of an empty tuple.
const UNIT_SERIALIZER: Code = code! { JsonUnitSerializer };

/// The parameter of the generated lambdas that read a JSON element.
const ELEMENT: Code = code! { element };

/// The runtime's JSON serializers, which every module imports.
const RUNTIME_SERIALIZERS: &[&str] = &[
    "JsonElementSerializer",
    "JsonNewTypeSerializer",
    "JsonPairSerializer",
    "JsonSingleSerializer",
    "JsonTripleSerializer",
    "JsonUnitSerializer",
];

/// The items that the code for `feature` needs.
const fn items_for(feature: Feature) -> &'static [FixedItem] {
    match feature {
        Feature::BigInt => BIGINT,
        Feature::Bytes => BYTES,
        Feature::Uuid => UUID,
        _ => &[],
    }
}

impl EmitterPlugin<Kotlin> for JsonPlugin {
    /// Returns the serde Kotlin runtime sources, and the JSON serializers the
    /// generated types use.
    fn runtime_files(&self) -> Vec<RuntimeFile> {
        let mut files = serde_runtime_files();
        files.push(RuntimeFile {
            relative_path: "com/novi/serde/JsonCoding.kt".to_string(),
            contents: include_bytes!("../../../runtime/kotlin-json/com/novi/serde/JsonCoding.kt")
                .to_vec(),
        });
        files
    }

    /// Returns the kotlinx-serialization-json Gradle dependency needed for
    /// JSON encoding.
    fn manifest_dependencies(&self) -> Vec<String> {
        vec![
            r#"    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.9.0")"#
                .to_string(),
        ]
    }

    /// JSON / kotlinx.serialization imports for a Kotlin module.
    ///
    /// The annotations, the builtin serializers and the runtime's JSON
    /// serializers, plus the ones only a module whose types hold a particular
    /// format uses.
    fn imports(&self, config: &CodeGeneratorConfig) -> Vec<String> {
        let serde = serde_package(config);
        let mut imports = vec![
            "import kotlinx.serialization.Serializable".to_string(),
            "import kotlinx.serialization.SerialName".to_string(),
            "import kotlinx.serialization.builtins.serializer".to_string(),
        ];
        imports.extend(
            RUNTIME_SERIALIZERS
                .iter()
                .map(|name| format!("import {serde}.{name}")),
        );

        let features = config.features();
        if features.contains(&Feature::OptionOfT) {
            imports.extend([
                "import kotlinx.serialization.EncodeDefault".to_string(),
                "import kotlinx.serialization.ExperimentalSerializationApi".to_string(),
                "import kotlinx.serialization.builtins.nullable".to_string(),
            ]);
        }
        if features.contains(&Feature::ListOfT) {
            imports.push("import kotlinx.serialization.builtins.ListSerializer".to_string());
        }
        if features.contains(&Feature::TupleArray) {
            imports.push(format!("import {serde}.JsonArraySerializer"));
        }
        if features.contains(&Feature::SetOfT) {
            imports.push("import kotlinx.serialization.builtins.SetSerializer".to_string());
        }
        if features.contains(&Feature::MapOfT) {
            imports.extend([
                "import kotlinx.serialization.builtins.MapSerializer".to_string(),
                format!("import {serde}.JsonKeySerializer"),
            ]);
        }

        // A tuple of four or more elements is the runtime's `TupleN`, which
        // its serializer writes as an array.
        for feature in features {
            if let Feature::Tuple(len) = feature {
                imports.extend([
                    format!("import {serde}.Tuple{len}"),
                    format!("import {serde}.JsonTuple{len}Serializer"),
                ]);
            }
        }

        // Bytes JSON-specific imports
        if features.contains(&Feature::Bytes) {
            imports.extend([
                "import kotlinx.serialization.KSerializer".to_string(),
                "import kotlinx.serialization.builtins.ListSerializer".to_string(),
                "import kotlinx.serialization.encoding.Decoder".to_string(),
                "import kotlinx.serialization.encoding.Encoder".to_string(),
            ]);
        }

        // UUID JSON-specific imports
        if features.contains(&Feature::Uuid) {
            imports.extend([
                "import kotlinx.serialization.KSerializer".to_string(),
                "import kotlinx.serialization.descriptors.PrimitiveKind".to_string(),
                "import kotlinx.serialization.descriptors.PrimitiveSerialDescriptor".to_string(),
                "import kotlinx.serialization.encoding.Decoder".to_string(),
                "import kotlinx.serialization.encoding.Encoder".to_string(),
            ]);
        }

        // BigInt JSON-specific imports
        if features.contains(&Feature::BigInt) {
            imports.extend([
                "import kotlinx.serialization.ExperimentalSerializationApi".to_string(),
                "import kotlinx.serialization.KSerializer".to_string(),
                "import kotlinx.serialization.descriptors.PrimitiveKind".to_string(),
                "import kotlinx.serialization.descriptors.PrimitiveSerialDescriptor".to_string(),
                "import kotlinx.serialization.encoding.Decoder".to_string(),
                "import kotlinx.serialization.encoding.Encoder".to_string(),
                "import kotlinx.serialization.json.JsonDecoder".to_string(),
                "import kotlinx.serialization.json.JsonEncoder".to_string(),
                "import kotlinx.serialization.json.JsonUnquotedLiteral".to_string(),
                "import kotlinx.serialization.json.jsonPrimitive".to_string(),
            ]);
        }

        imports
    }

    /// A `KSerializer` for each of `Bytes`, `UUID` and `BigInteger` that the
    /// module uses. For `Bytes` and `UUID`, an alias binds the serializer to the
    /// name that the emitter writes.
    fn module_items(&self, module: &ModuleView) -> Result<Vec<Item>, GenerationError> {
        let config = module.config();
        Ok(config
            .features()
            .iter()
            .flat_map(|feature| items_for(*feature))
            .map(|fixed| fixed.item(Cow::Borrowed))
            .collect())
    }

    /// The annotations above each type.
    ///
    /// A type whose JSON the compiler plugin's serializer writes gets
    /// `@Serializable` and `@SerialName("…")` (and an opt-in to
    /// `@EncodeDefault`, when it has an optional field); any other names its
    /// nested `JsonSerializer`. The variants of a `sealed interface` get none:
    /// the interface's serializer writes them.
    fn type_annotations(&self, ctx: &EmitContext) -> Vec<Code> {
        if ctx.is_variant() {
            return vec![];
        }
        let name = ctx.name();
        if has_serializer(ctx.container.format, ctx.config) {
            let name = code::type_name(name);
            return vec![code! { @Serializable(with = $name.$SERIALIZER::class) }];
        }
        let mut annotations = vec![];
        if let ContainerFormat::Struct(fields, _) = ctx.container.format
            && fields.iter().any(|f| is_optional(&f.value))
        {
            annotations.push(code! { @OptIn(ExperimentalSerializationApi::class) });
        }
        annotations.push(code! { @Serializable });
        annotations.push(serial_name_annotation(name));
        annotations
    }

    /// `@SerialName("…")` with the field's wire name, on each property of a
    /// struct the compiler plugin serializes, and `@EncodeDefault` on an
    /// optional one, since Rust writes `null` where kotlinx would leave out a
    /// property that holds its default.
    fn field_annotations(&self, field: &Named<Format>, ctx: &EmitContext) -> Vec<Code> {
        if ctx.is_variant() {
            return vec![];
        }
        match ctx.container.format {
            ContainerFormat::Struct(..) if !has_serializer(ctx.container.format, ctx.config) => {
                let mut annotations = vec![serial_name_annotation(&field.name)];
                if is_optional(&field.value) {
                    annotations.push(code! { @EncodeDefault });
                }
                annotations
            }
            _ => vec![],
        }
    }

    /// `@SerialName("…")` inline annotation for each all-unit enum class
    /// variant.
    ///
    /// Emitted on the same line as the uppercased variant name, e.g.:
    ///
    /// ```text
    /// @SerialName("Variant1") VARIANT1,
    /// ```
    ///
    /// This preserves the original Rust variant name as the serialized tag,
    /// while Kotlin's convention uppercases the entry identifier.
    fn enum_variant_annotations(&self, ctx: &EmitContext) -> Vec<Code> {
        let Some(variant) = &ctx.variant else {
            return vec![];
        };
        vec![serial_name_annotation(variant.name)]
    }

    /// The `serialName` accessor of an all-unit enum class, and the nested
    /// `JsonSerializer` of a type that has one.
    fn type_body(&self, ctx: &EmitContext) -> Code {
        if ctx.is_variant() {
            return Code::default();
        }

        let format = ctx.container.format;
        let accessor = Shape::of_container(format).all_unit().then(serial_name);
        if !has_serializer(format, ctx.config) {
            return code! { $accessor };
        }
        let name = code::type_name(ctx.name());
        let names = Names::new(ctx.config);
        let serializer = match format {
            ContainerFormat::UnitStruct(_) => unit_struct(&name),
            ContainerFormat::NewTypeStruct(format, _) => newtype_struct(&name, format, &names),
            ContainerFormat::TupleStruct(formats, _) => tuple_struct(&name, formats, &names),
            ContainerFormat::Struct(fields, _) => named_struct(&name, fields, &names),
            ContainerFormat::Enum(EnumFormat {
                variants, tagging, ..
            }) => {
                let serializer = enumeration(&name, variants, tagging, &names);
                // The blank line comes after the last variant, or after
                // `serialName`.
                code! {

                    $serializer
                }
            }
        };
        code! {
            $accessor
            $serializer
        }
    }
}

/// `@SerialName("…")` with the wire name `name`.
fn serial_name_annotation(name: &str) -> Code {
    let name = code::string_literal(name);
    code! { @SerialName($name) }
}

/// The package of the serde runtime: an external package's path, or the one
/// the installer writes.
fn serde_package(config: &CodeGeneratorConfig) -> String {
    config
        .external_packages()
        .get(SERDE_NAMESPACE)
        .and_then(|pkg| match &pkg.location {
            PackageLocation::Path(path) => Some(path.clone()),
            PackageLocation::Url(_) => None,
        })
        .unwrap_or_else(|| "com.novi.serde".to_string())
}

// ---------------------------------------------------------------------------
// Classification
// ---------------------------------------------------------------------------

/// Whether a value of this format encodes, through the serializer
/// kotlinx.serialization finds for its Kotlin type, exactly the way
/// `serde_json` encodes the Rust value.
///
/// kotlinx writes `Unit` as `{}` and a `Pair` or `Triple` as an object, and
/// has no serializer for `BigInteger` or for the runtime's `Tuple4` to
/// `Tuple12`. It writes a map's string, number,
/// boolean and enum keys as strings, as Rust does. It reads a fixed-size
/// array as a `List` of any length, where Rust rejects the wrong length. The
/// emitter declares a one-element tuple `(T,)` as `T`, which kotlinx writes as
/// the element alone, where Rust writes an array of one. It writes a `null`
/// map key, where Rust gives an error.
fn is_native(format: &Format, config: &CodeGeneratorConfig) -> bool {
    match format {
        Format::Unit
        | Format::I128
        | Format::U128
        | Format::TupleArray { .. }
        | Format::Tuple(_) => false,
        Format::Option(inner) | Format::Seq(inner) | Format::Set(inner) => is_native(inner, config),
        Format::Map { key, value } => {
            !key_can_be_null(key, config) && is_native(key, config) && is_native(value, config)
        }
        _ => true,
    }
}

/// Whether a map key of this format can be `null`: an option, or a newtype
/// struct that wraps one.
fn key_can_be_null(format: &Format, config: &CodeGeneratorConfig) -> bool {
    match format {
        Format::Option(_) => true,
        Format::TypeName(name) => config.is_nullable_newtype(name),
        _ => false,
    }
}

/// Whether a field of this format is optional: the emitter gives its property
/// the default `null`, and Rust reads a missing key as `None`.
const fn is_optional(format: &Format) -> bool {
    matches!(format, Format::Option(_))
}

/// Whether the Kotlin type of this format is already nullable.
fn is_nullable(format: &Format) -> bool {
    match format {
        Format::Option(_) => true,
        Format::Tuple(formats) if formats.len() == 1 => is_nullable(&formats[0]),
        _ => false,
    }
}

/// Whether a type of this format has a nested `JsonSerializer`, because the
/// compiler plugin's serializer would not write the JSON Rust does.
fn has_serializer(format: &ContainerFormat, config: &CodeGeneratorConfig) -> bool {
    match format {
        ContainerFormat::UnitStruct(_)
        | ContainerFormat::NewTypeStruct(..)
        | ContainerFormat::TupleStruct(..) => true,
        // A struct with no fields is a `data object`, which the serializer
        // writes as `{}` and reads from an object, as Rust does.
        ContainerFormat::Struct(fields, _) => {
            fields.is_empty() || !fields.iter().all(|f| is_native(&f.value, config))
        }
        ContainerFormat::Enum(EnumFormat {
            variants, tagging, ..
        }) => {
            !Shape::Enum(variants).all_unit()
                || (!variants.is_empty() && !matches!(tagging, EnumTagging::External))
        }
    }
}

// ---------------------------------------------------------------------------
// Serializer expressions
// ---------------------------------------------------------------------------

/// The spellings of the builtin types the generated serializers name,
/// qualified where the module shadows them.
struct Names<'a> {
    config: &'a CodeGeneratorConfig,
}

impl<'a> Names<'a> {
    const fn new(config: &'a CodeGeneratorConfig) -> Self {
        Self { config }
    }

    fn builtin(&self, name: &'static str) -> Code {
        Code::raw(naming::builtin(name, self.config))
    }

    fn render(&self, format: &Format) -> Code {
        code::render_type(format, self.config)
    }

    /// A Kotlin expression for the serializer that writes a value of `format`
    /// the way `serde_json` writes the Rust value.
    fn serializer(&self, format: &Format) -> Code {
        let builtin = |name| {
            let ty = self.builtin(name);
            code! { $ty.serializer() }
        };
        match format {
            Format::TypeName(_) => {
                let ty = self.render(format);
                code! { $ty.serializer() }
            }
            Format::Unit => UNIT_SERIALIZER,
            Format::Bool => builtin("Boolean"),
            Format::I8 => builtin("Byte"),
            Format::I16 => builtin("Short"),
            Format::I32 => builtin("Int"),
            Format::I64 => builtin("Long"),
            Format::I128 | Format::U128 => code! { BigIntegerSerializer },
            Format::U8 => builtin("UByte"),
            Format::U16 => builtin("UShort"),
            Format::U32 => builtin("UInt"),
            Format::U64 => builtin("ULong"),
            Format::F32 => builtin("Float"),
            Format::F64 => builtin("Double"),
            Format::Char | Format::Str => builtin("String"),
            Format::Bytes => code! { BytesSerializer },
            Format::Uuid => code! { UUIDSerializer },
            // Kotlin has no `T??`: an optional option is the same `T?`.
            Format::Option(inner) if is_nullable(inner) => match inner.as_ref() {
                // `(T?,)` is declared as `T?`, so its `null` is this option's
                // `None` (#359).
                Format::Tuple(formats) if formats.len() == 1 => {
                    let element = self.serializer(&formats[0]);
                    code! { JsonSingleSerializer($element, optional = true) }
                }
                _ => self.serializer(inner),
            },
            Format::Option(inner) => {
                let inner = self.serializer(inner);
                code! { $inner.nullable }
            }
            Format::Seq(inner) => {
                let inner = self.serializer(inner);
                code! { ListSerializer($inner) }
            }
            Format::Set(inner) => {
                let inner = self.serializer(inner);
                code! { SetSerializer($inner) }
            }
            Format::Map { key, value } => {
                let (key_serializer, value) = (self.serializer(key), self.serializer(value));
                // A `null` key is an error, as in Rust.
                let key = if key_can_be_null(key, self.config) {
                    code! { JsonKeySerializer($key_serializer) }
                } else {
                    key_serializer
                };
                code! { MapSerializer($key, $value) }
            }
            Format::Tuple(formats) => {
                let serializers: Vec<Code> = formats.iter().map(|f| self.serializer(f)).collect();
                match formats.len() {
                    0 => UNIT_SERIALIZER,
                    // Declared as its element, but written as an array of one.
                    1 => code! { JsonSingleSerializer($serializers) },
                    2 => code! { JsonPairSerializer($(serializers ", ")) },
                    3 => code! { JsonTripleSerializer($(serializers ", ")) },
                    len => code! { JsonTuple$(len)Serializer($(serializers ", ")) },
                }
            }
            Format::TupleArray { content, size } => {
                let content = self.serializer(content);
                code! { JsonArraySerializer($content, $size) }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Serializers
// ---------------------------------------------------------------------------

/// The `serialName` accessor of an all-unit `enum class`.
///
/// It starts with a blank line, which comes after the constants.
const fn serial_name() -> Code {
    code! {

        val serialName: String
            get() = javaClass.getDeclaredField(name).getAnnotation(SerialName::class.java)!!.value
    }
}

/// The `JsonSerializer` object of the type `name`, where `to_json` and
/// `from_json` are the bodies of its lambdas. `to_json` reads `value`, and
/// `from_json` reads `element`. `tagging` is an enum's.
fn element_serializer(
    name: &Code,
    tagging: Option<&EnumTagging>,
    to_json: &Code,
    from_json: &Code,
) -> Code {
    let type_name = code::string_literal(name.as_str());
    let tagging = match tagging {
        None | Some(EnumTagging::External) => Code::default(),
        Some(EnumTagging::Internal { tag }) => {
            let tag = code::string_literal(tag);
            code! { tag = $tag, }
        }
        Some(EnumTagging::Adjacent { tag, content }) => {
            let tag = code::string_literal(tag);
            let content = code::string_literal(content);
            code! {
                tag = $tag,
                content = $content,
            }
        }
    };

    code! {
        object $SERIALIZER : JsonElementSerializer<$name>(
            $type_name,
            $tagging
            toJson = { value ->
                $to_json
            },
            fromJson = { element ->
                $from_json
            },
        )
    }
}

/// A call of `function` with one argument per line, or `function()` if there
/// are no arguments.
fn call(function: &Code, args: &[Code]) -> Code {
    if args.is_empty() {
        return code! { $function() };
    }
    code! {
        $function(
            $(args ",\n"),
        )
    }
}

/// `encode(serializer, value)`: the JSON of `value`, a value of `format`.
fn encode(format: &Format, value: &Code, names: &Names) -> Code {
    let serializer = names.serializer(format);
    code! { encode($serializer, $value) }
}

/// Whether `format` is an externally tagged enum with a unit variant, or a
/// newtype struct that wraps one, as the payload of an internally tagged
/// variant. `serde` writes such a unit variant as `{"Name":null}` in the object
/// of the tag. `Some(true)` if the enum has unit variants only. Kotlin reads
/// such an enum as a string, so the reader must change the object to the name.
fn external_unit_payload(tagging: &EnumTagging, format: &Format, names: &Names) -> Option<bool> {
    let (EnumTagging::Internal { .. }, Format::TypeName(name)) = (tagging, format) else {
        return None;
    };
    names
        .config
        .external_unit_variants(name)
        .map(|variants| variants.all_unit)
}

/// Whether `format` is `()`, or a newtype struct that wraps `()` directly or
/// through a chain of newtype structs, as the payload of an internally tagged
/// variant. Rust writes such a payload as nothing in the object of the tag,
/// and reads it only from an object that holds the tag alone.
fn internal_unit_payload(tagging: &EnumTagging, format: &Format, names: &Names) -> bool {
    matches!(tagging, EnumTagging::Internal { .. })
        && match format {
            Format::Unit => true,
            Format::TypeName(name) => names.config.unit_newtypes(name).is_some(),
            _ => false,
        }
}

/// `decode(serializer, element)`: the value of `format` the JSON `element`
/// holds.
fn decode(format: &Format, element: &Code, names: &Names) -> Code {
    let serializer = names.serializer(format);
    code! { decode($serializer, $element) }
}

/// `obj(…)`: the JSON object that holds `fields`, read from `value`.
fn encode_fields(fields: &[Named<Format>], names: &Names) -> Code {
    let entries: Vec<Code> = fields
        .iter()
        .map(|field| {
            let key = code::string_literal(&field.name);
            let property = code::field_name(&field.name);
            let json = encode(&field.value, &code! { value.$property }, names);
            code! { $key to $json }
        })
        .collect();
    call(&code! { obj }, &entries)
}

/// `array(…)`: the JSON array that holds `formats`, read from the properties
/// of `value` that [`Shape::member_refs`] names.
fn encode_elements(formats: &[Format], names: &Names) -> Code {
    let elements: Vec<Code> = Shape::Tuple(formats)
        .member_refs()
        .into_iter()
        .map(|(member, format)| {
            let property = code::field_name(&member);
            encode(format, &code! { value.$property }, names)
        })
        .collect();
    call(&code! { array }, &elements)
}

/// The code that reads the fields of the object `source` and builds `name`
/// from them.
///
/// A struct with no fields is a `data object`, so the code checks that
/// `source` is an object and gives the object.
fn decode_fields(name: &Code, source: &Code, fields: &[Named<Format>], names: &Names) -> Code {
    if fields.is_empty() {
        return code! {
            fields($source)
            $name
        };
    }
    let args: Vec<Code> = fields
        .iter()
        .map(|field| {
            let key = code::string_literal(&field.name);
            let element = if is_optional(&field.value) {
                code! { fields.optional($key) }
            } else {
                code! { fields.required($key) }
            };
            let property = code::field_name(&field.name);
            let value = decode(&field.value, &element, names);
            code! { $property = $value }
        })
        .collect();
    let value = call(name, &args);

    code! {
        val fields = fields($source)
        $value
    }
}

/// The code that reads the elements of the array `source` and builds `name`
/// from them.
///
/// A tuple with no elements is a `data object`, so the code checks that the
/// array is empty and gives the object.
fn decode_elements(name: &Code, source: &Code, formats: &[Format], names: &Names) -> Code {
    if formats.is_empty() {
        return code! {
            tuple($source, 0)
            $name
        };
    }
    let len = formats.len();
    let args: Vec<Code> = formats
        .iter()
        .enumerate()
        .map(|(index, format)| decode(format, &code! { items[$index] }, names))
        .collect();
    let value = call(name, &args);

    code! {
        val items = tuple($source, $len)
        $value
    }
}

/// Rust writes a unit struct as `null`. The reader also accepts `{}`.
fn unit_struct(name: &Code) -> Code {
    let to_json = code! { unit() };
    let from_json = code! {
        unit(element)
        $name
    };
    element_serializer(name, None, &to_json, &from_json)
}

/// Rust writes a newtype struct as the value it wraps.
fn newtype_struct(name: &Code, format: &Format, names: &Names) -> Code {
    let value_type = names.render(format);
    let value_serializer = names.serializer(format);

    code! {
        object $SERIALIZER : JsonNewTypeSerializer<$name, $value_type>(
            serializer = { $value_serializer },
            wrap = { $name(it) },
            unwrap = { it.value },
        )
    }
}

/// Rust writes a tuple struct as an array.
fn tuple_struct(name: &Code, formats: &[Format], names: &Names) -> Code {
    let to_json = encode_elements(formats, names);
    let from_json = decode_elements(name, &ELEMENT, formats, names);
    element_serializer(name, None, &to_json, &from_json)
}

/// A struct with named fields is a JSON object keyed by the fields' wire
/// names.
fn named_struct(name: &Code, fields: &[Named<Format>], names: &Names) -> Code {
    let to_json = encode_fields(fields, names);
    let from_json = decode_fields(name, &ELEMENT, fields, names);
    element_serializer(name, None, &to_json, &from_json)
}

/// An enum is written as its variant, tagged as the registry records:
/// externally — `"Unit"`, `{"NewType": …}`, `{"Tuple": […]}`,
/// `{"Struct": {…}}` — or internally or adjacently, per
/// `#[facet(tag, content)]`.
fn enumeration(
    name: &Code,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    tagging: &EnumTagging,
    names: &Names,
) -> Code {
    let unit_enum = Shape::Enum(variants).all_unit();
    let (encode_branches, decode_branches): (Vec<Code>, Vec<Code>) = variants
        .values()
        .map(|variant| {
            // An `enum class` constant, or a class (or object) nested in the
            // `sealed interface`.
            let (kotlin, pattern) = if unit_enum {
                let constant = code::enum_constant_name(&variant.name);
                (constant.clone(), constant)
            } else {
                let class = code::variant_class_name(name.as_str(), &variant.name);
                let pattern = code! { is $class };
                (class, pattern)
            };
            (
                encode_branch(&pattern, variant, tagging, names),
                decode_branch(name, &kotlin, variant, tagging, names),
            )
        })
        .unzip();
    let content = if unit_enum {
        code! { _ }
    } else {
        code! { content }
    };

    let to_json = code! {
        when (value) {
            $encode_branches
        }
    };
    let from_json = code! {
        val (tag, $content) = variant(element)
        when (tag) {
            $decode_branches
            else -> unknownVariant(tag)
        }
    };
    element_serializer(name, Some(tagging), &to_json, &from_json)
}

/// The `when` branch that writes `variant`, which `pattern` matches.
fn encode_branch(
    pattern: &Code,
    variant: &Named<VariantFormat>,
    tagging: &EnumTagging,
    names: &Names,
) -> Code {
    let wire = code::string_literal(&variant.name);
    let content = match &variant.value {
        VariantFormat::Unit => return code! { $pattern -> variant($wire) },
        VariantFormat::NewType(format) => {
            let mut payload = encode(format, &code! { value.value }, names);
            if external_unit_payload(tagging, format, names).is_some() {
                payload = code! { externalInTag($payload) };
            }
            return code! { $pattern -> variant($wire, $payload) };
        }
        VariantFormat::Tuple(formats) => encode_elements(formats, names),
        VariantFormat::Struct(fields) => encode_fields(fields, names),
    };

    code! {
        $pattern -> variant(
            $wire,
            $content,
        )
    }
}

/// The `when` branch that reads `variant` of the enum `name`. `kotlin` is the
/// Kotlin name of the variant.
fn decode_branch(
    name: &Code,
    kotlin: &Code,
    variant: &Named<VariantFormat>,
    tagging: &EnumTagging,
    names: &Names,
) -> Code {
    let wire = code::string_literal(&variant.name);
    let content = code! { content };
    let body = match &variant.value {
        VariantFormat::Unit => return code! { $wire -> $kotlin },
        VariantFormat::NewType(format) if internal_unit_payload(tagging, format, names) => {
            decode_internal_unit(name, kotlin, &variant.name, format, names)
        }
        VariantFormat::NewType(format) => {
            let payload = match external_unit_payload(tagging, format, names) {
                Some(true) => code! { unitVariantInTag(payload(content)) },
                _ => code! { payload(content) },
            };
            let value = decode(format, &payload, names);
            return code! { $wire -> $kotlin($value) };
        }
        VariantFormat::Tuple(formats) => decode_elements(kotlin, &content, formats, names),
        VariantFormat::Struct(fields) => decode_fields(kotlin, &content, fields, names),
    };

    code! {
        $wire -> {
            $body
        }
    }
}

/// The code that reads the variant `variant` of the internally tagged enum
/// `name`, whose payload `format` is `()` or a chain of newtype structs over
/// `()` (see [`internal_unit_payload`]). The code checks that the object of
/// the tag holds nothing else. Then the payload's serializer reads `null` as
/// `()`, through each newtype struct in the chain.
///
/// The names are qualified, because the module does not import them. The
/// code uses only the runtime calls of 0.23.0, so it also builds with a
/// runtime that 0.23.0 generated.
fn decode_internal_unit(
    name: &Code,
    kotlin: &Code,
    variant: &str,
    format: &Format,
    names: &Names,
) -> Code {
    let message = code::string_literal(&format!(
        "{}.{variant} holds (): its object must hold only the tag",
        name.as_str()
    ));
    let null = code! { kotlinx.serialization.json.JsonNull };
    let value = decode(format, &null, names);

    code! {
        if ((content as? kotlinx.serialization.json.JsonObject)?.isEmpty() != true) {
            throw kotlinx.serialization.SerializationException($message)
        }
        $kotlin($value)
    }
}

#[cfg(test)]
#[path = "kotlin_tests.rs"]
mod tests;
