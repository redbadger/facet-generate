//! Unit tests for the Kotlin JSON plugin. They cover the parts that the
//! emitter snapshots do not show: the imports, the module helpers, the
//! predicates, the literals and the serializers.

use super::*;
use crate::generation::CodeGeneratorConfig;
use std::collections::BTreeSet;

fn make_config(features: &[Feature]) -> CodeGeneratorConfig {
    let mut cfg = CodeGeneratorConfig::new("com.example".to_string());
    cfg.features = features.iter().copied().collect::<BTreeSet<_>>();
    cfg
}

#[test]
fn base_imports_are_present() {
    let cfg = make_config(&[]);
    let plugin = &JsonPlugin as &dyn EmitterPlugin<Kotlin>;
    let imports = plugin.imports(&cfg);

    insta::assert_snapshot!(imports.join("\n"), @"
    import kotlinx.serialization.Serializable
    import kotlinx.serialization.SerialName
    import kotlinx.serialization.builtins.serializer
    import com.novi.serde.JsonElementSerializer
    import com.novi.serde.JsonNewTypeSerializer
    import com.novi.serde.JsonPairSerializer
    import com.novi.serde.JsonSingleSerializer
    import com.novi.serde.JsonTripleSerializer
    import com.novi.serde.JsonUnitSerializer
    ");
}

#[test]
fn bytes_adds_json_imports_and_alias() {
    let cfg = make_config(&[Feature::Bytes]);
    let plugin = &JsonPlugin as &dyn EmitterPlugin<Kotlin>;
    let imports = plugin.imports(&cfg);

    insta::assert_snapshot!(imports.join("\n"), @"
    import kotlinx.serialization.Serializable
    import kotlinx.serialization.SerialName
    import kotlinx.serialization.builtins.serializer
    import com.novi.serde.JsonElementSerializer
    import com.novi.serde.JsonNewTypeSerializer
    import com.novi.serde.JsonPairSerializer
    import com.novi.serde.JsonSingleSerializer
    import com.novi.serde.JsonTripleSerializer
    import com.novi.serde.JsonUnitSerializer
    import kotlinx.serialization.KSerializer
    import kotlinx.serialization.builtins.ListSerializer
    import kotlinx.serialization.encoding.Decoder
    import kotlinx.serialization.encoding.Encoder
    ");

    let mut buf = Vec::new();
    {
        use crate::generation::indent::IndentedWriter;
        let mut w = IndentedWriter::new(&mut buf, cfg.indent());
        plugin.module_helpers(&mut w, &cfg).unwrap();
    }

    let output = String::from_utf8(buf).unwrap();
    insta::assert_snapshot!(output, @"
    private object BytesSerializer : KSerializer<com.novi.serde.Bytes> {
        private val delegate = ListSerializer(kotlin.UByte.serializer())
        override val descriptor = delegate.descriptor
        override fun deserialize(decoder: Decoder): com.novi.serde.Bytes =
            com.novi.serde.Bytes(decoder.decodeSerializableValue(delegate).map { it.toByte() }.toByteArray())
        override fun serialize(encoder: Encoder, value: com.novi.serde.Bytes) =
            encoder.encodeSerializableValue(delegate, value.content.map { it.toUByte() })
    }

    typealias Bytes = @Serializable(with = BytesSerializer::class) com.novi.serde.Bytes
    ");
}

#[test]
fn bigint_adds_json_imports() {
    let cfg = make_config(&[Feature::BigInt]);
    let plugin = &JsonPlugin as &dyn EmitterPlugin<Kotlin>;
    let imports = plugin.imports(&cfg);

    insta::assert_snapshot!(imports.join("\n"), @"
    import kotlinx.serialization.Serializable
    import kotlinx.serialization.SerialName
    import kotlinx.serialization.builtins.serializer
    import com.novi.serde.JsonElementSerializer
    import com.novi.serde.JsonNewTypeSerializer
    import com.novi.serde.JsonPairSerializer
    import com.novi.serde.JsonSingleSerializer
    import com.novi.serde.JsonTripleSerializer
    import com.novi.serde.JsonUnitSerializer
    import kotlinx.serialization.ExperimentalSerializationApi
    import kotlinx.serialization.KSerializer
    import kotlinx.serialization.descriptors.PrimitiveKind
    import kotlinx.serialization.descriptors.PrimitiveSerialDescriptor
    import kotlinx.serialization.encoding.Decoder
    import kotlinx.serialization.encoding.Encoder
    import kotlinx.serialization.json.JsonDecoder
    import kotlinx.serialization.json.JsonEncoder
    import kotlinx.serialization.json.JsonUnquotedLiteral
    import kotlinx.serialization.json.jsonPrimitive
    ");
}

#[test]
fn bigint_module_helpers_emit_feature() {
    let cfg = make_config(&[Feature::BigInt]);
    let plugin = &JsonPlugin as &dyn EmitterPlugin<Kotlin>;

    let mut buf = Vec::new();
    {
        use crate::generation::indent::IndentedWriter;
        let mut w = IndentedWriter::new(&mut buf, cfg.indent());
        plugin.module_helpers(&mut w, &cfg).unwrap();
    }

    let output = String::from_utf8(buf).unwrap();
    insta::assert_snapshot!(output, @r#"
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
    "#);
}

#[test]
fn type_annotations_include_serializable_and_serial_name() {
    use crate::generation::Container;
    use crate::reflection::format::{ContainerFormat, Doc, QualifiedTypeName};

    let config = make_config(&[]);
    let name = QualifiedTypeName::root("Foo".to_string());
    let format = ContainerFormat::Struct(
        vec![Named::new(&Format::U8, "a".to_string())],
        Doc::default(),
    );
    let container = Container {
        name: &name,
        format: &format,
    };
    let ctx = EmitContext::top_level(&container, &config);
    let plugin = &JsonPlugin as &dyn EmitterPlugin<Kotlin>;
    let annotations = plugin.type_annotations(&ctx);

    assert_eq!(annotations.len(), 2);
    assert_eq!(annotations[0], "@Serializable");
    assert_eq!(annotations[1], r#"@SerialName("Foo")"#);
}

#[test]
fn literal_escapes_kotlin_templates() {
    assert_eq!(string_literal(r#"$ref "a\b""#), r#""\$ref \"a\\b\"""#);
    assert_eq!(string_literal("a\u{1}b\u{7f}"), r#""a\u0001b\u007f""#);
    // A Kotlin string literal can contain LINE SEPARATOR and PARAGRAPH SEPARATOR.
    assert_eq!(
        string_literal("a\u{2028}b\u{2029}"),
        "\"a\u{2028}b\u{2029}\""
    );
}

#[test]
fn serializers_compose_serde_shapes() {
    let cfg = make_config(&[]);
    let names = Names::new(&cfg);
    let pair = Format::Tuple(vec![Format::U8, Format::Unit]);
    assert_eq!(
        names.serializer(&Format::Seq(Box::new(pair))),
        "ListSerializer(JsonPairSerializer(UByte.serializer(), JsonUnitSerializer))"
    );
    let map = Format::Map {
        key: Box::new(Format::U128),
        value: Box::new(Format::Option(Box::new(Format::Option(Box::new(
            Format::Str,
        ))))),
    };
    assert_eq!(
        names.serializer(&map),
        "MapSerializer(BigIntegerSerializer, String.serializer().nullable)"
    );
}

#[test]
fn has_serializer_false_only_for_a_struct_kotlinx_writes_like_serde() {
    use crate::reflection::format::Doc;

    let struct_of = |format: Format| {
        ContainerFormat::Struct(vec![Named::new(&format, "f".to_string())], Doc::default())
    };
    let map = Format::Map {
        key: Box::new(Format::U32),
        value: Box::new(Format::Option(Box::new(Format::Str))),
    };
    assert!(!has_serializer(&struct_of(map)));
    assert!(has_serializer(&struct_of(Format::Unit)));
    assert!(has_serializer(&struct_of(Format::I128)));
    assert!(has_serializer(&struct_of(Format::Tuple(vec![
        Format::U8,
        Format::U8
    ]))));
    // A struct with no fields is a `data object`, which needs one to
    // write `{}` (#316).
    assert!(has_serializer(&ContainerFormat::Struct(
        vec![],
        Doc::default()
    )));
    assert!(has_serializer(&ContainerFormat::UnitStruct(Doc::default())));
}
