//! Unit tests for the Kotlin Bincode plugin. They cover the parts that the
//! emitter snapshots do not show: the imports, the module helpers, the
//! predicates and the public `write_serialize_value`.

use super::*;
use crate::generation::{CodeGeneratorConfig, indent::IndentedWriter};
use crate::reflection::format::EnumTagging;

fn make_config(features: &[Feature]) -> CodeGeneratorConfig {
    CodeGeneratorConfig::new("com.example".to_string()).with_features(features.iter().copied())
}

#[test]
fn base_imports_are_present() {
    let cfg = make_config(&[]);
    let plugin = &BincodePlugin as &dyn EmitterPlugin<Kotlin>;
    let imports = plugin.imports(&cfg);

    insta::assert_snapshot!(imports.join("\n"), @"
    import com.novi.bincode.BincodeDeserializer
    import com.novi.bincode.BincodeSerializer
    import com.novi.serde.DeserializationError
    import com.novi.serde.Deserializer
    import com.novi.serde.Serializer
    ");
}

#[test]
fn bytes_feature_adds_import() {
    let cfg = make_config(&[Feature::Bytes]);
    let plugin = &BincodePlugin as &dyn EmitterPlugin<Kotlin>;
    let imports = plugin.imports(&cfg);

    insta::assert_snapshot!(imports.join("\n"), @"
    import com.novi.bincode.BincodeDeserializer
    import com.novi.bincode.BincodeSerializer
    import com.novi.serde.DeserializationError
    import com.novi.serde.Deserializer
    import com.novi.serde.Serializer
    import com.novi.serde.Bytes
    ");
}

#[test]
fn bigint_feature_adds_imports() {
    let cfg = make_config(&[Feature::BigInt]);
    let plugin = &BincodePlugin as &dyn EmitterPlugin<Kotlin>;
    let imports = plugin.imports(&cfg);

    insta::assert_snapshot!(imports.join("\n"), @"
    import com.novi.bincode.BincodeDeserializer
    import com.novi.bincode.BincodeSerializer
    import com.novi.serde.DeserializationError
    import com.novi.serde.Deserializer
    import com.novi.serde.Serializer
    import java.math.BigInteger
    import com.novi.serde.Int128
    import com.novi.serde.UInt128
    import com.novi.serde.SerializationError
    ");
}

#[test]
fn module_helpers_emit_list_of_t() {
    let cfg = make_config(&[Feature::ListOfT]);
    let plugin = &BincodePlugin as &dyn EmitterPlugin<Kotlin>;

    let mut buf = Vec::new();
    {
        let mut w = IndentedWriter::new(&mut buf, cfg.indent());
        plugin.module_helpers(&mut w, &cfg).unwrap();
    }

    let output = String::from_utf8(buf).unwrap();
    insta::assert_snapshot!(output, @"
    fun <T> List<T>.serialize(
        serializer: Serializer,
        serializeElement: Serializer.(T) -> Unit,
    ) {
        serializer.serialize_len(size.toLong())
        forEach { element ->
            serializer.serializeElement(element)
        }
    }

    fun <T> Deserializer.deserializeListOf(deserializeElement: (Deserializer) -> T): List<T> {
        val length = deserialize_len()
        val list = mutableListOf<T>()
        repeat(length.toInt()) {
            list.add(deserializeElement(this))
        }
        return list
    }
    ");
}

#[test]
fn has_type_body_true_for_a_unit_struct() {
    use crate::generation::Container;
    use crate::reflection::format::{ContainerFormat, Doc, QualifiedTypeName};

    let cfg = make_config(&[]);
    let plugin = &BincodePlugin as &dyn EmitterPlugin<Kotlin>;

    let name = QualifiedTypeName::root("Foo".to_string());
    let format = ContainerFormat::UnitStruct(Doc::default());
    let container = Container {
        name: &name,
        format: &format,
    };
    let ctx = EmitContext::top_level(&container, &cfg);
    assert!(plugin.has_type_body(&ctx));
}

#[test]
fn type_body_preamble_noop_for_enum_class() {
    use crate::generation::Container;
    use crate::reflection::format::{ContainerFormat, Doc, EnumFormat, QualifiedTypeName};
    use std::collections::BTreeMap;

    let cfg = make_config(&[]);
    let plugin = &BincodePlugin as &dyn EmitterPlugin<Kotlin>;

    // All-unit enum → enum class
    let mut variants = BTreeMap::new();
    variants.insert(
        0,
        Named {
            name: "A".to_string(),
            doc: Doc::default(),
            value: VariantFormat::Unit,
        },
    );
    let name = QualifiedTypeName::root("MyEnum".to_string());
    let format = ContainerFormat::Enum(EnumFormat {
        variants,
        tagging: EnumTagging::External,
        doc: Doc::default(),
    });
    let container = Container {
        name: &name,
        format: &format,
    };
    let ctx = EmitContext::top_level(&container, &cfg);

    let mut buf = Vec::new();
    {
        let mut w = IndentedWriter::new(&mut buf, cfg.indent());
        plugin
            .type_body_preamble(&mut w as &mut dyn IndentWrite, &ctx)
            .unwrap();
    }
    let output = String::from_utf8(buf).unwrap();
    assert_eq!(output, "");
}

// ---------------------------------------------------------------------------
// write_serialize_value — public helper for plugin authors
// ---------------------------------------------------------------------------

fn render(f: impl FnOnce(&mut dyn IndentWrite) -> Result<()>) -> String {
    use crate::generation::indent::IndentConfig;
    let mut buf = Vec::new();
    {
        let mut w = IndentedWriter::new(&mut buf, IndentConfig::Space(4));
        f(&mut w).unwrap();
    }
    String::from_utf8(buf).unwrap()
}

#[test]
fn write_serialize_value_emits_a_primitive_call() {
    let cfg = make_config(&[]);
    let out = render(|w| write_serialize_value(w, "output", &Format::Str, &cfg));
    insta::assert_snapshot!(out, @"serializer.serialize_str(output)");
}

#[test]
fn write_serialize_value_emits_a_method_call_for_a_named_type() {
    use crate::reflection::format::QualifiedTypeName;
    let cfg = make_config(&[]);
    let format = Format::TypeName(QualifiedTypeName::root("HttpResult".to_string()));
    let out = render(|w| write_serialize_value(w, "output", &format, &cfg));
    insta::assert_snapshot!(out, @"output.serialize(serializer)");
}

#[test]
fn write_serialize_value_emits_a_lambda_for_a_container() {
    let cfg = make_config(&[]);
    let format = Format::Seq(Box::new(Format::U8));
    let out = render(|w| write_serialize_value(w, "output", &format, &cfg));
    insta::assert_snapshot!(out, @"
    output.serialize(serializer) {
        serializer.serialize_u8(it)
    }
    ");
}

/// An empty tuple only occurs in a registry that is made by hand. The code
/// after the code that reads it must start on a new line.
#[test]
fn code_after_an_empty_tuple_is_on_a_new_line() {
    let unit = Format::Tuple(vec![]);
    let field = |name: &str, value: Format| Named {
        name: name.to_string(),
        doc: crate::reflection::format::Doc::default(),
        value,
    };
    let fields = [
        field("first", unit.clone()),
        field("option", Format::Option(Box::new(unit.clone()))),
        field("pair", Format::Tuple(vec![Format::U8, unit.clone()])),
        field(
            "map",
            Format::Map {
                key: Box::new(unit.clone()),
                value: Box::new(unit.clone()),
            },
        ),
        field("last", unit),
    ];

    let method = deserialize_method(&code! { Example }, &fields);
    insta::assert_snapshot!(method.as_str(), @"
    fun deserialize(deserializer: Deserializer): Example {
        deserializer.increase_container_depth()
        val first = deserializer.deserialize_unit()
        val option =
            deserializer.deserializeOptionOf {
                deserializer.deserialize_unit()
            }
        val pair = run {
            val first = deserializer.deserialize_u8()
            val second = deserializer.deserialize_unit()
            Pair(first, second)
        }
        val map =
            deserializer.deserializeMapOf {
                val key =
                    deserializer.deserialize_unit()
                val value =
                    deserializer.deserialize_unit()
                Pair(key, value)
            }
        val last = deserializer.deserialize_unit()
        deserializer.decrease_container_depth()
        return Example(first, option, pair, map, last)
    }
    ");
}
