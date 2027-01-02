//! Snapshot tests for the C# emitter — **JSON encoding**.
//!
//! Mirrors [`super::tests`] but with [`JsonPlugin`]. Every generated type
//! names its `{Type}JsonConverter`, written after it, which writes the JSON
//! `serde_json` writes; a struct's fields get `[JsonPropertyName]` with their
//! wire names; and types other than unit enums get `JsonSerialize` /
//! `JsonDeserialize` convenience methods that call the static class
//! `JsonSerde`.

#![allow(clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Write as _;
use std::rc::Rc;
use std::sync::Arc;

use facet::Facet;

use super::*;
use crate::generation::json::JsonPlugin;
use crate::{self as fg, emit};

#[test]
fn unit_struct() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct UnitStruct;

    let actual = emit!(UnitStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    /// <summary>
    /// line 1
    /// line 2
    /// </summary>
    [JsonConverter(typeof(UnitStructJsonConverter))]
    public sealed record UnitStruct {
        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static UnitStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<UnitStruct>(input);
        }
    }

    public sealed class UnitStructJsonConverter : JsonConverter<UnitStruct> {
        public override bool HandleNull => true;

        public override UnitStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.ReadUnit(ref reader, "UnitStruct");
            return new UnitStruct();
        }

        public override void Write(Utf8JsonWriter writer, UnitStruct value, JsonSerializerOptions options)
        {
            writer.WriteNullValue();
        }
    }
    "#);
}

#[test]
fn newtype_struct() {
    #[derive(Facet)]
    struct NewType(String);

    let actual = emit!(NewType as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @"

    [JsonConverter(typeof(NewTypeJsonConverter))]
    public partial class NewType : ObservableObject {
        [ObservableProperty]
        public required partial string Value { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static NewType JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<NewType>(input);
        }
    }

    public sealed class NewTypeJsonConverter : JsonConverter<NewType> {
        private static readonly JsonConverter<string> _0 = JsonConverters.Str;

        public override bool HandleNull => true;

        public override NewType Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return new NewType { Value = JsonSyntax.Read(_0, ref reader, options) };
        }

        public override void Write(Utf8JsonWriter writer, NewType value, JsonSerializerOptions options)
        {
            _0.Write(writer, value.Value, options);
        }

        public override NewType ReadAsPropertyName(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return new NewType { Value = JsonSyntax.ReadKey(_0, ref reader, options) };
        }

        public override void WriteAsPropertyName(Utf8JsonWriter writer, NewType value, JsonSerializerOptions options)
        {
            JsonSyntax.WriteKey(_0, writer, value.Value, options);
        }
    }
    ");
}

/// A tuple struct and a tuple variant with no fields left (#315).
#[test]
fn empty_tuple_struct_and_variant() {
    #[derive(Facet)]
    #[allow(unused)]
    struct Skipped(#[facet(skip)] u8, #[facet(skip)] u8);

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Gone(#[facet(skip)] u8, #[facet(skip)] u8),
        Kept(u8),
    }

    let actual = emit!(Skipped, MyEnum as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyEnumJsonConverter))]
    public abstract record MyEnum {
        public sealed record Gone() : MyEnum;

        public sealed record Kept(byte Value) : MyEnum;

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyEnum JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyEnum>(input);
        }
    }

    public sealed class MyEnumJsonConverter : JsonConverter<MyEnum> {
        private static readonly JsonConverter<byte> _0 = JsonConverters.U8;
        private static readonly JsonEnum _enum = new("MyEnum");

        public override bool HandleNull => true;

        public override MyEnum Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, MyEnum value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case MyEnum.Gone v:
                    _enum.WriteVariant(writer, "Gone", w =>
                    {
                        w.WriteStartArray();
                        w.WriteEndArray();
                    });
                    break;
                case MyEnum.Kept v:
                    _enum.WriteVariant(writer, "Kept", w => _0.Write(w, v.Value, options));
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static MyEnum _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Gone":
                {
                    _enum.Payload(hasPayload, "Gone");
                    JsonSyntax.StartArray(ref reader, "MyEnum.Gone");
                    JsonSyntax.EndArray(ref reader, "MyEnum.Gone");
                    return new MyEnum.Gone();
                }
                case "Kept":
                    _enum.Payload(hasPayload, "Kept");
                    return new MyEnum.Kept(JsonSyntax.Read(_0, ref reader, options));
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }

    [JsonConverter(typeof(SkippedJsonConverter))]
    public partial class Skipped : ObservableObject {
        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Skipped JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Skipped>(input);
        }
    }

    public sealed class SkippedJsonConverter : JsonConverter<Skipped> {
        public override bool HandleNull => true;

        public override Skipped Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartArray(ref reader, "Skipped");
            JsonSyntax.EndArray(ref reader, "Skipped");
            return new Skipped {  };
        }

        public override void Write(Utf8JsonWriter writer, Skipped value, JsonSerializerOptions options)
        {
            writer.WriteStartArray();
            writer.WriteEndArray();
        }
    }
    "#);
}

#[test]
fn tuple_struct() {
    #[derive(Facet)]
    struct TupleStruct(String, i32);

    let actual = emit!(TupleStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(TupleStructJsonConverter))]
    public partial class TupleStruct : ObservableObject {
        [ObservableProperty]
        public required partial string Field0 { get; set; }
        [ObservableProperty]
        public required partial int Field1 { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static TupleStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<TupleStruct>(input);
        }
    }

    public sealed class TupleStructJsonConverter : JsonConverter<TupleStruct> {
        private static readonly JsonConverter<string> _0 = JsonConverters.Str;
        private static readonly JsonConverter<int> _1 = JsonConverters.I32;

        public override bool HandleNull => true;

        public override TupleStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartArray(ref reader, "TupleStruct");
            var e0 = JsonSyntax.Element(_0, ref reader, options, "TupleStruct");
            var e1 = JsonSyntax.Element(_1, ref reader, options, "TupleStruct");
            JsonSyntax.EndArray(ref reader, "TupleStruct");
            return new TupleStruct { Field0 = e0, Field1 = e1 };
        }

        public override void Write(Utf8JsonWriter writer, TupleStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartArray();
            _0.Write(writer, value.Field0, options);
            _1.Write(writer, value.Field1, options);
            writer.WriteEndArray();
        }
    }
    "#);
}

#[test]
fn struct_with_fields_of_primitive_types() {
    #[derive(Facet)]
    #[allow(clippy::struct_field_names)]
    struct StructWithFields {
        unit: (),
        phantom: std::marker::PhantomData<u8>,
        bool: bool,
        i8: i8,
        i16: i16,
        i32: i32,
        i64: i64,
        i128: i128,
        u8: u8,
        u16: u16,
        u32: u32,
        u64: u64,
        u128: u128,
        f32: f32,
        f64: f64,
        char: char,
        string: String,
    }

    let actual = emit!(StructWithFields as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(StructWithFieldsJsonConverter))]
    public partial class StructWithFields : ObservableObject {
        [JsonPropertyName("unit")]
        [ObservableProperty]
        public required partial Unit Unit { get; set; }
        [JsonPropertyName("phantom")]
        [ObservableProperty]
        public required partial Unit Phantom { get; set; }
        [JsonPropertyName("bool")]
        [ObservableProperty]
        public required partial bool Bool { get; set; }
        [JsonPropertyName("i8")]
        [ObservableProperty]
        public required partial sbyte I8 { get; set; }
        [JsonPropertyName("i16")]
        [ObservableProperty]
        public required partial short I16 { get; set; }
        [JsonPropertyName("i32")]
        [ObservableProperty]
        public required partial int I32 { get; set; }
        [JsonPropertyName("i64")]
        [ObservableProperty]
        public required partial long I64 { get; set; }
        [JsonPropertyName("i128")]
        [ObservableProperty]
        public required partial Int128 I128 { get; set; }
        [JsonPropertyName("u8")]
        [ObservableProperty]
        public required partial byte U8 { get; set; }
        [JsonPropertyName("u16")]
        [ObservableProperty]
        public required partial ushort U16 { get; set; }
        [JsonPropertyName("u32")]
        [ObservableProperty]
        public required partial uint U32 { get; set; }
        [JsonPropertyName("u64")]
        [ObservableProperty]
        public required partial ulong U64 { get; set; }
        [JsonPropertyName("u128")]
        [ObservableProperty]
        public required partial UInt128 U128 { get; set; }
        [JsonPropertyName("f32")]
        [ObservableProperty]
        public required partial float F32 { get; set; }
        [JsonPropertyName("f64")]
        [ObservableProperty]
        public required partial double F64 { get; set; }
        [JsonPropertyName("char")]
        [ObservableProperty]
        public required partial string Char { get; set; }
        [JsonPropertyName("string")]
        [ObservableProperty]
        public required partial string String { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static StructWithFields JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<StructWithFields>(input);
        }
    }

    public sealed class StructWithFieldsJsonConverter : JsonConverter<StructWithFields> {
        private static readonly JsonConverter<Unit> _0 = JsonConverters.Unit;
        private static readonly JsonConverter<Unit> _1 = JsonConverters.Unit;
        private static readonly JsonConverter<bool> _2 = JsonConverters.Bool;
        private static readonly JsonConverter<sbyte> _3 = JsonConverters.I8;
        private static readonly JsonConverter<short> _4 = JsonConverters.I16;
        private static readonly JsonConverter<int> _5 = JsonConverters.I32;
        private static readonly JsonConverter<long> _6 = JsonConverters.I64;
        private static readonly JsonConverter<Int128> _7 = JsonConverters.I128;
        private static readonly JsonConverter<byte> _8 = JsonConverters.U8;
        private static readonly JsonConverter<ushort> _9 = JsonConverters.U16;
        private static readonly JsonConverter<uint> _10 = JsonConverters.U32;
        private static readonly JsonConverter<ulong> _11 = JsonConverters.U64;
        private static readonly JsonConverter<UInt128> _12 = JsonConverters.U128;
        private static readonly JsonConverter<float> _13 = JsonConverters.F32;
        private static readonly JsonConverter<double> _14 = JsonConverters.F64;
        private static readonly JsonConverter<string> _15 = new JsonCharConverter();
        private static readonly JsonConverter<string> _16 = JsonConverters.Str;

        public override bool HandleNull => true;

        public override StructWithFields Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "StructWithFields");
            Unit f0 = default!;
            var has0 = false;
            Unit f1 = default!;
            var has1 = false;
            bool f2 = default!;
            var has2 = false;
            sbyte f3 = default!;
            var has3 = false;
            short f4 = default!;
            var has4 = false;
            int f5 = default!;
            var has5 = false;
            long f6 = default!;
            var has6 = false;
            Int128 f7 = default!;
            var has7 = false;
            byte f8 = default!;
            var has8 = false;
            ushort f9 = default!;
            var has9 = false;
            uint f10 = default!;
            var has10 = false;
            ulong f11 = default!;
            var has11 = false;
            UInt128 f12 = default!;
            var has12 = false;
            float f13 = default!;
            var has13 = false;
            double f14 = default!;
            var has14 = false;
            string f15 = default!;
            var has15 = false;
            string f16 = default!;
            var has16 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "unit":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "phantom":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    case "bool":
                        f2 = JsonSyntax.Read(_2, ref reader, options);
                        has2 = true;
                        break;
                    case "i8":
                        f3 = JsonSyntax.Read(_3, ref reader, options);
                        has3 = true;
                        break;
                    case "i16":
                        f4 = JsonSyntax.Read(_4, ref reader, options);
                        has4 = true;
                        break;
                    case "i32":
                        f5 = JsonSyntax.Read(_5, ref reader, options);
                        has5 = true;
                        break;
                    case "i64":
                        f6 = JsonSyntax.Read(_6, ref reader, options);
                        has6 = true;
                        break;
                    case "i128":
                        f7 = JsonSyntax.Read(_7, ref reader, options);
                        has7 = true;
                        break;
                    case "u8":
                        f8 = JsonSyntax.Read(_8, ref reader, options);
                        has8 = true;
                        break;
                    case "u16":
                        f9 = JsonSyntax.Read(_9, ref reader, options);
                        has9 = true;
                        break;
                    case "u32":
                        f10 = JsonSyntax.Read(_10, ref reader, options);
                        has10 = true;
                        break;
                    case "u64":
                        f11 = JsonSyntax.Read(_11, ref reader, options);
                        has11 = true;
                        break;
                    case "u128":
                        f12 = JsonSyntax.Read(_12, ref reader, options);
                        has12 = true;
                        break;
                    case "f32":
                        f13 = JsonSyntax.Read(_13, ref reader, options);
                        has13 = true;
                        break;
                    case "f64":
                        f14 = JsonSyntax.Read(_14, ref reader, options);
                        has14 = true;
                        break;
                    case "char":
                        f15 = JsonSyntax.Read(_15, ref reader, options);
                        has15 = true;
                        break;
                    case "string":
                        f16 = JsonSyntax.Read(_16, ref reader, options);
                        has16 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new StructWithFields
            {
                Unit = JsonSyntax.Required(has0, f0, "unit", "StructWithFields"),
                Phantom = JsonSyntax.Required(has1, f1, "phantom", "StructWithFields"),
                Bool = JsonSyntax.Required(has2, f2, "bool", "StructWithFields"),
                I8 = JsonSyntax.Required(has3, f3, "i8", "StructWithFields"),
                I16 = JsonSyntax.Required(has4, f4, "i16", "StructWithFields"),
                I32 = JsonSyntax.Required(has5, f5, "i32", "StructWithFields"),
                I64 = JsonSyntax.Required(has6, f6, "i64", "StructWithFields"),
                I128 = JsonSyntax.Required(has7, f7, "i128", "StructWithFields"),
                U8 = JsonSyntax.Required(has8, f8, "u8", "StructWithFields"),
                U16 = JsonSyntax.Required(has9, f9, "u16", "StructWithFields"),
                U32 = JsonSyntax.Required(has10, f10, "u32", "StructWithFields"),
                U64 = JsonSyntax.Required(has11, f11, "u64", "StructWithFields"),
                U128 = JsonSyntax.Required(has12, f12, "u128", "StructWithFields"),
                F32 = JsonSyntax.Required(has13, f13, "f32", "StructWithFields"),
                F64 = JsonSyntax.Required(has14, f14, "f64", "StructWithFields"),
                Char = JsonSyntax.Required(has15, f15, "char", "StructWithFields"),
                String = JsonSyntax.Required(has16, f16, "string", "StructWithFields"),
            };
        }

        public override void Write(Utf8JsonWriter writer, StructWithFields value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "unit", _0, value.Unit, options);
            JsonSyntax.WriteField(writer, "phantom", _1, value.Phantom, options);
            JsonSyntax.WriteField(writer, "bool", _2, value.Bool, options);
            JsonSyntax.WriteField(writer, "i8", _3, value.I8, options);
            JsonSyntax.WriteField(writer, "i16", _4, value.I16, options);
            JsonSyntax.WriteField(writer, "i32", _5, value.I32, options);
            JsonSyntax.WriteField(writer, "i64", _6, value.I64, options);
            JsonSyntax.WriteField(writer, "i128", _7, value.I128, options);
            JsonSyntax.WriteField(writer, "u8", _8, value.U8, options);
            JsonSyntax.WriteField(writer, "u16", _9, value.U16, options);
            JsonSyntax.WriteField(writer, "u32", _10, value.U32, options);
            JsonSyntax.WriteField(writer, "u64", _11, value.U64, options);
            JsonSyntax.WriteField(writer, "u128", _12, value.U128, options);
            JsonSyntax.WriteField(writer, "f32", _13, value.F32, options);
            JsonSyntax.WriteField(writer, "f64", _14, value.F64, options);
            JsonSyntax.WriteField(writer, "char", _15, value.Char, options);
            JsonSyntax.WriteField(writer, "string", _16, value.String, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_fields_of_user_types() {
    #[derive(Facet)]
    struct Inner1 {
        field1: String,
    }

    #[derive(Facet)]
    struct Inner2(String);

    #[derive(Facet)]
    struct Inner3(String, i32);

    #[derive(Facet)]
    struct Outer {
        one: Inner1,
        two: Inner2,
        three: Inner3,
    }

    let actual = emit!(Outer as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(Inner1JsonConverter))]
    public partial class Inner1 : ObservableObject {
        [JsonPropertyName("field1")]
        [ObservableProperty]
        public required partial string Field1 { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Inner1 JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Inner1>(input);
        }
    }

    public sealed class Inner1JsonConverter : JsonConverter<Inner1> {
        private static readonly JsonConverter<string> _0 = JsonConverters.Str;

        public override bool HandleNull => true;

        public override Inner1 Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "Inner1");
            string f0 = default!;
            var has0 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "field1":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new Inner1
            {
                Field1 = JsonSyntax.Required(has0, f0, "field1", "Inner1"),
            };
        }

        public override void Write(Utf8JsonWriter writer, Inner1 value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "field1", _0, value.Field1, options);
            writer.WriteEndObject();
        }
    }

    [JsonConverter(typeof(Inner2JsonConverter))]
    public partial class Inner2 : ObservableObject {
        [ObservableProperty]
        public required partial string Value { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Inner2 JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Inner2>(input);
        }
    }

    public sealed class Inner2JsonConverter : JsonConverter<Inner2> {
        private static readonly JsonConverter<string> _0 = JsonConverters.Str;

        public override bool HandleNull => true;

        public override Inner2 Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return new Inner2 { Value = JsonSyntax.Read(_0, ref reader, options) };
        }

        public override void Write(Utf8JsonWriter writer, Inner2 value, JsonSerializerOptions options)
        {
            _0.Write(writer, value.Value, options);
        }

        public override Inner2 ReadAsPropertyName(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return new Inner2 { Value = JsonSyntax.ReadKey(_0, ref reader, options) };
        }

        public override void WriteAsPropertyName(Utf8JsonWriter writer, Inner2 value, JsonSerializerOptions options)
        {
            JsonSyntax.WriteKey(_0, writer, value.Value, options);
        }
    }

    [JsonConverter(typeof(Inner3JsonConverter))]
    public partial class Inner3 : ObservableObject {
        [ObservableProperty]
        public required partial string Field0 { get; set; }
        [ObservableProperty]
        public required partial int Field1 { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Inner3 JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Inner3>(input);
        }
    }

    public sealed class Inner3JsonConverter : JsonConverter<Inner3> {
        private static readonly JsonConverter<string> _0 = JsonConverters.Str;
        private static readonly JsonConverter<int> _1 = JsonConverters.I32;

        public override bool HandleNull => true;

        public override Inner3 Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartArray(ref reader, "Inner3");
            var e0 = JsonSyntax.Element(_0, ref reader, options, "Inner3");
            var e1 = JsonSyntax.Element(_1, ref reader, options, "Inner3");
            JsonSyntax.EndArray(ref reader, "Inner3");
            return new Inner3 { Field0 = e0, Field1 = e1 };
        }

        public override void Write(Utf8JsonWriter writer, Inner3 value, JsonSerializerOptions options)
        {
            writer.WriteStartArray();
            _0.Write(writer, value.Field0, options);
            _1.Write(writer, value.Field1, options);
            writer.WriteEndArray();
        }
    }

    [JsonConverter(typeof(OuterJsonConverter))]
    public partial class Outer : ObservableObject {
        [JsonPropertyName("one")]
        [ObservableProperty]
        public required partial Inner1 One { get; set; }
        [JsonPropertyName("two")]
        [ObservableProperty]
        public required partial Inner2 Two { get; set; }
        [JsonPropertyName("three")]
        [ObservableProperty]
        public required partial Inner3 Three { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Outer JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Outer>(input);
        }
    }

    public sealed class OuterJsonConverter : JsonConverter<Outer> {
        private static readonly JsonConverter<Inner1> _0 = JsonConverters.Of<Inner1>();
        private static readonly JsonConverter<Inner2> _1 = JsonConverters.Of<Inner2>();
        private static readonly JsonConverter<Inner3> _2 = JsonConverters.Of<Inner3>();

        public override bool HandleNull => true;

        public override Outer Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "Outer");
            Inner1 f0 = default!;
            var has0 = false;
            Inner2 f1 = default!;
            var has1 = false;
            Inner3 f2 = default!;
            var has2 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "one":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "two":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    case "three":
                        f2 = JsonSyntax.Read(_2, ref reader, options);
                        has2 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new Outer
            {
                One = JsonSyntax.Required(has0, f0, "one", "Outer"),
                Two = JsonSyntax.Required(has1, f1, "two", "Outer"),
                Three = JsonSyntax.Required(has2, f2, "three", "Outer"),
            };
        }

        public override void Write(Utf8JsonWriter writer, Outer value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "one", _0, value.One, options);
            JsonSyntax.WriteField(writer, "two", _1, value.Two, options);
            JsonSyntax.WriteField(writer, "three", _2, value.Three, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_field_that_is_a_2_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        one: (String, i32),
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("one")]
        [ObservableProperty]
        public required partial (string, int) One { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<(string, int)> _0 = JsonConverters.Tuple(JsonConverters.Str, JsonConverters.I32);

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            (string, int) f0 = default!;
            var has0 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "one":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                One = JsonSyntax.Required(has0, f0, "one", "MyStruct"),
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "one", _0, value.One, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_field_that_is_a_3_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        one: (String, i32, u16),
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("one")]
        [ObservableProperty]
        public required partial (string, int, ushort) One { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<(string, int, ushort)> _0 = JsonConverters.Tuple(JsonConverters.Str, JsonConverters.I32, JsonConverters.U16);

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            (string, int, ushort) f0 = default!;
            var has0 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "one":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                One = JsonSyntax.Required(has0, f0, "one", "MyStruct"),
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "one", _0, value.One, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_field_that_is_a_4_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        one: (String, i32, u16, f32),
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("one")]
        [ObservableProperty]
        public required partial (string, int, ushort, float) One { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<(string, int, ushort, float)> _0 = JsonConverters.Tuple(JsonConverters.Str, JsonConverters.I32, JsonConverters.U16, JsonConverters.F32);

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            (string, int, ushort, float) f0 = default!;
            var has0 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "one":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                One = JsonSyntax.Required(has0, f0, "one", "MyStruct"),
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "one", _0, value.One, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn enum_with_unit_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum EnumWithUnitVariants {
        Variant1,
        Variant2,
        Variant3,
    }

    let actual = emit!(EnumWithUnitVariants as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(EnumWithUnitVariantsJsonConverter))]
    public enum EnumWithUnitVariants {
        Variant1,
        Variant2,
        Variant3
    }

    public sealed class EnumWithUnitVariantsJsonConverter : JsonConverter<EnumWithUnitVariants> {
        private static readonly JsonEnum _enum = new("EnumWithUnitVariants");

        public override bool HandleNull => true;

        public override EnumWithUnitVariants Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, EnumWithUnitVariants value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case EnumWithUnitVariants.Variant1:
                    _enum.WriteVariant(writer, "Variant1");
                    break;
                case EnumWithUnitVariants.Variant2:
                    _enum.WriteVariant(writer, "Variant2");
                    break;
                case EnumWithUnitVariants.Variant3:
                    _enum.WriteVariant(writer, "Variant3");
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        public override EnumWithUnitVariants ReadAsPropertyName(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            var variant = reader.GetString()!;
            switch (variant)
            {
                case "Variant1":
                    return EnumWithUnitVariants.Variant1;
                case "Variant2":
                    return EnumWithUnitVariants.Variant2;
                case "Variant3":
                    return EnumWithUnitVariants.Variant3;
                default:
                    throw _enum.Unknown(variant);
            }
        }

        public override void WriteAsPropertyName(Utf8JsonWriter writer, EnumWithUnitVariants value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case EnumWithUnitVariants.Variant1:
                    writer.WritePropertyName("Variant1");
                    break;
                case EnumWithUnitVariants.Variant2:
                    writer.WritePropertyName("Variant2");
                    break;
                case EnumWithUnitVariants.Variant3:
                    writer.WritePropertyName("Variant3");
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static EnumWithUnitVariants _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Variant1":
                    _enum.Unit(hasPayload, ref reader, "Variant1");
                    return EnumWithUnitVariants.Variant1;
                case "Variant2":
                    _enum.Unit(hasPayload, ref reader, "Variant2");
                    return EnumWithUnitVariants.Variant2;
                case "Variant3":
                    _enum.Unit(hasPayload, ref reader, "Variant3");
                    return EnumWithUnitVariants.Variant3;
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }
    "#);
}

#[test]
fn enum_with_unit_struct_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Variant1 {},
    }

    let actual = emit!(MyEnum as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyEnumJsonConverter))]
    public abstract record MyEnum {
        public sealed record Variant1() : MyEnum;

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyEnum JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyEnum>(input);
        }
    }

    public sealed class MyEnumJsonConverter : JsonConverter<MyEnum> {
        private static readonly JsonEnum _enum = new("MyEnum");

        public override bool HandleNull => true;

        public override MyEnum Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, MyEnum value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case MyEnum.Variant1 v:
                    _enum.WriteStructVariant(writer, "Variant1", w =>
                    {
                    });
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static MyEnum _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Variant1":
                {
                    _enum.Payload(hasPayload, "Variant1");
                    JsonSyntax.StartObject(ref reader, "MyEnum.Variant1");
                    while (JsonSyntax.NextField(ref reader, out var key))
                    {
                        reader.Skip();
                    }
                    return new MyEnum.Variant1();
                }
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }
    "#);
}

#[test]
fn enum_with_1_tuple_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Variant1(String),
    }

    let actual = emit!(MyEnum as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyEnumJsonConverter))]
    public abstract record MyEnum {
        public sealed record Variant1(string Value) : MyEnum;

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyEnum JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyEnum>(input);
        }
    }

    public sealed class MyEnumJsonConverter : JsonConverter<MyEnum> {
        private static readonly JsonConverter<string> _0 = JsonConverters.Str;
        private static readonly JsonEnum _enum = new("MyEnum");

        public override bool HandleNull => true;

        public override MyEnum Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, MyEnum value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case MyEnum.Variant1 v:
                    _enum.WriteVariant(writer, "Variant1", w => _0.Write(w, v.Value, options));
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static MyEnum _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Variant1":
                    _enum.Payload(hasPayload, "Variant1");
                    return new MyEnum.Variant1(JsonSyntax.Read(_0, ref reader, options));
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }
    "#);
}

#[test]
fn enum_with_newtype_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Variant1(String),
        Variant2(i32),
    }

    let actual = emit!(MyEnum as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyEnumJsonConverter))]
    public abstract record MyEnum {
        public sealed record Variant1(string Value) : MyEnum;

        public sealed record Variant2(int Value) : MyEnum;

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyEnum JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyEnum>(input);
        }
    }

    public sealed class MyEnumJsonConverter : JsonConverter<MyEnum> {
        private static readonly JsonConverter<string> _0 = JsonConverters.Str;
        private static readonly JsonConverter<int> _1 = JsonConverters.I32;
        private static readonly JsonEnum _enum = new("MyEnum");

        public override bool HandleNull => true;

        public override MyEnum Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, MyEnum value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case MyEnum.Variant1 v:
                    _enum.WriteVariant(writer, "Variant1", w => _0.Write(w, v.Value, options));
                    break;
                case MyEnum.Variant2 v:
                    _enum.WriteVariant(writer, "Variant2", w => _1.Write(w, v.Value, options));
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static MyEnum _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Variant1":
                    _enum.Payload(hasPayload, "Variant1");
                    return new MyEnum.Variant1(JsonSyntax.Read(_0, ref reader, options));
                case "Variant2":
                    _enum.Payload(hasPayload, "Variant2");
                    return new MyEnum.Variant2(JsonSyntax.Read(_1, ref reader, options));
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }
    "#);
}

#[test]
fn enum_with_tuple_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Variant1(String, i32),
        Variant2(bool, f64, u8),
    }

    let actual = emit!(MyEnum as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyEnumJsonConverter))]
    public abstract record MyEnum {
        public sealed record Variant1(string Field0, int Field1) : MyEnum;

        public sealed record Variant2(bool Field0, double Field1, byte Field2) : MyEnum;

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyEnum JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyEnum>(input);
        }
    }

    public sealed class MyEnumJsonConverter : JsonConverter<MyEnum> {
        private static readonly JsonConverter<string> _0 = JsonConverters.Str;
        private static readonly JsonConverter<int> _1 = JsonConverters.I32;
        private static readonly JsonConverter<bool> _2 = JsonConverters.Bool;
        private static readonly JsonConverter<double> _3 = JsonConverters.F64;
        private static readonly JsonConverter<byte> _4 = JsonConverters.U8;
        private static readonly JsonEnum _enum = new("MyEnum");

        public override bool HandleNull => true;

        public override MyEnum Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, MyEnum value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case MyEnum.Variant1 v:
                    _enum.WriteVariant(writer, "Variant1", w =>
                    {
                        w.WriteStartArray();
                        _0.Write(w, v.Field0, options);
                        _1.Write(w, v.Field1, options);
                        w.WriteEndArray();
                    });
                    break;
                case MyEnum.Variant2 v:
                    _enum.WriteVariant(writer, "Variant2", w =>
                    {
                        w.WriteStartArray();
                        _2.Write(w, v.Field0, options);
                        _3.Write(w, v.Field1, options);
                        _4.Write(w, v.Field2, options);
                        w.WriteEndArray();
                    });
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static MyEnum _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Variant1":
                {
                    _enum.Payload(hasPayload, "Variant1");
                    JsonSyntax.StartArray(ref reader, "MyEnum.Variant1");
                    var e0 = JsonSyntax.Element(_0, ref reader, options, "MyEnum.Variant1");
                    var e1 = JsonSyntax.Element(_1, ref reader, options, "MyEnum.Variant1");
                    JsonSyntax.EndArray(ref reader, "MyEnum.Variant1");
                    return new MyEnum.Variant1(e0, e1);
                }
                case "Variant2":
                {
                    _enum.Payload(hasPayload, "Variant2");
                    JsonSyntax.StartArray(ref reader, "MyEnum.Variant2");
                    var e0 = JsonSyntax.Element(_2, ref reader, options, "MyEnum.Variant2");
                    var e1 = JsonSyntax.Element(_3, ref reader, options, "MyEnum.Variant2");
                    var e2 = JsonSyntax.Element(_4, ref reader, options, "MyEnum.Variant2");
                    JsonSyntax.EndArray(ref reader, "MyEnum.Variant2");
                    return new MyEnum.Variant2(e0, e1, e2);
                }
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }
    "#);
}

#[test]
fn enum_with_struct_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Variant1 { field1: String, field2: i32 },
    }

    let actual = emit!(MyEnum as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyEnumJsonConverter))]
    public abstract record MyEnum {
        public sealed record Variant1(string Field1, int Field2) : MyEnum;

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyEnum JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyEnum>(input);
        }
    }

    public sealed class MyEnumJsonConverter : JsonConverter<MyEnum> {
        private static readonly JsonConverter<string> _0 = JsonConverters.Str;
        private static readonly JsonConverter<int> _1 = JsonConverters.I32;
        private static readonly JsonEnum _enum = new("MyEnum");

        public override bool HandleNull => true;

        public override MyEnum Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, MyEnum value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case MyEnum.Variant1 v:
                    _enum.WriteStructVariant(writer, "Variant1", w =>
                    {
                        JsonSyntax.WriteField(w, "field1", _0, v.Field1, options);
                        JsonSyntax.WriteField(w, "field2", _1, v.Field2, options);
                    });
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static MyEnum _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Variant1":
                {
                    _enum.Payload(hasPayload, "Variant1");
                    JsonSyntax.StartObject(ref reader, "MyEnum.Variant1");
                    string f0 = default!;
                    var has0 = false;
                    int f1 = default!;
                    var has1 = false;
                    while (JsonSyntax.NextField(ref reader, out var key))
                    {
                        switch (key)
                        {
                            case "field1":
                                f0 = JsonSyntax.Read(_0, ref reader, options);
                                has0 = true;
                                break;
                            case "field2":
                                f1 = JsonSyntax.Read(_1, ref reader, options);
                                has1 = true;
                                break;
                            default:
                                reader.Skip();
                                break;
                        }
                    }
                    return new MyEnum.Variant1(
                        JsonSyntax.Required(has0, f0, "field1", "MyEnum.Variant1"),
                        JsonSyntax.Required(has1, f1, "field2", "MyEnum.Variant1"));
                }
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }
    "#);
}

#[test]
fn enum_with_mixed_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Unit,
        NewType(String),
        Tuple(String, i32),
        Struct { field: bool },
    }

    let actual = emit!(MyEnum as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyEnumJsonConverter))]
    public abstract record MyEnum {
        public sealed record Unit() : MyEnum;

        public sealed record NewType(string Value) : MyEnum;

        public sealed record Tuple(string Field0, int Field1) : MyEnum;

        public sealed record Struct(bool Field) : MyEnum;

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyEnum JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyEnum>(input);
        }
    }

    public sealed class MyEnumJsonConverter : JsonConverter<MyEnum> {
        private static readonly JsonConverter<string> _0 = JsonConverters.Str;
        private static readonly JsonConverter<string> _1 = JsonConverters.Str;
        private static readonly JsonConverter<int> _2 = JsonConverters.I32;
        private static readonly JsonConverter<bool> _3 = JsonConverters.Bool;
        private static readonly JsonEnum _enum = new("MyEnum");

        public override bool HandleNull => true;

        public override MyEnum Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, MyEnum value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case MyEnum.Unit:
                    _enum.WriteVariant(writer, "Unit");
                    break;
                case MyEnum.NewType v:
                    _enum.WriteVariant(writer, "NewType", w => _0.Write(w, v.Value, options));
                    break;
                case MyEnum.Tuple v:
                    _enum.WriteVariant(writer, "Tuple", w =>
                    {
                        w.WriteStartArray();
                        _1.Write(w, v.Field0, options);
                        _2.Write(w, v.Field1, options);
                        w.WriteEndArray();
                    });
                    break;
                case MyEnum.Struct v:
                    _enum.WriteStructVariant(writer, "Struct", w =>
                    {
                        JsonSyntax.WriteField(w, "field", _3, v.Field, options);
                    });
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static MyEnum _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Unit":
                    _enum.Unit(hasPayload, ref reader, "Unit");
                    return new MyEnum.Unit();
                case "NewType":
                    _enum.Payload(hasPayload, "NewType");
                    return new MyEnum.NewType(JsonSyntax.Read(_0, ref reader, options));
                case "Tuple":
                {
                    _enum.Payload(hasPayload, "Tuple");
                    JsonSyntax.StartArray(ref reader, "MyEnum.Tuple");
                    var e0 = JsonSyntax.Element(_1, ref reader, options, "MyEnum.Tuple");
                    var e1 = JsonSyntax.Element(_2, ref reader, options, "MyEnum.Tuple");
                    JsonSyntax.EndArray(ref reader, "MyEnum.Tuple");
                    return new MyEnum.Tuple(e0, e1);
                }
                case "Struct":
                {
                    _enum.Payload(hasPayload, "Struct");
                    JsonSyntax.StartObject(ref reader, "MyEnum.Struct");
                    bool f0 = default!;
                    var has0 = false;
                    while (JsonSyntax.NextField(ref reader, out var key))
                    {
                        switch (key)
                        {
                            case "field":
                                f0 = JsonSyntax.Read(_3, ref reader, options);
                                has0 = true;
                                break;
                            default:
                                reader.Skip();
                                break;
                        }
                    }
                    return new MyEnum.Struct(
                        JsonSyntax.Required(has0, f0, "field", "MyEnum.Struct"));
                }
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }
    "#);
}

#[test]
fn struct_with_vec_field() {
    #[derive(Facet)]
    struct MyStruct {
        items: Vec<String>,
        numbers: Vec<i32>,
        nested_items: Vec<Vec<String>>,
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("items")]
        [ObservableProperty]
        public required partial ObservableCollection<string> Items { get; set; }
        [JsonPropertyName("numbers")]
        [ObservableProperty]
        public required partial ObservableCollection<int> Numbers { get; set; }
        [JsonPropertyName("nested_items")]
        [ObservableProperty]
        public required partial ObservableCollection<ObservableCollection<string>> NestedItems { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<ObservableCollection<string>> _0 = JsonConverters.List(JsonConverters.Str);
        private static readonly JsonConverter<ObservableCollection<int>> _1 = JsonConverters.List(JsonConverters.I32);
        private static readonly JsonConverter<ObservableCollection<ObservableCollection<string>>> _2 = JsonConverters.List(JsonConverters.List(JsonConverters.Str));

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            ObservableCollection<string> f0 = default!;
            var has0 = false;
            ObservableCollection<int> f1 = default!;
            var has1 = false;
            ObservableCollection<ObservableCollection<string>> f2 = default!;
            var has2 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "items":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "numbers":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    case "nested_items":
                        f2 = JsonSyntax.Read(_2, ref reader, options);
                        has2 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                Items = JsonSyntax.Required(has0, f0, "items", "MyStruct"),
                Numbers = JsonSyntax.Required(has1, f1, "numbers", "MyStruct"),
                NestedItems = JsonSyntax.Required(has2, f2, "nested_items", "MyStruct"),
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "items", _0, value.Items, options);
            JsonSyntax.WriteField(writer, "numbers", _1, value.Numbers, options);
            JsonSyntax.WriteField(writer, "nested_items", _2, value.NestedItems, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_option_field() {
    #[derive(Facet)]
    #[allow(clippy::struct_field_names)]
    struct MyStruct {
        optional_string: Option<String>,
        optional_number: Option<i32>,
        optional_bool: Option<bool>,
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("optional_string")]
        [ObservableProperty]
        public partial string? OptionalString { get; set; }
        [JsonPropertyName("optional_number")]
        [ObservableProperty]
        public partial int? OptionalNumber { get; set; }
        [JsonPropertyName("optional_bool")]
        [ObservableProperty]
        public partial bool? OptionalBool { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<string?> _0 = JsonConverters.OptionRef(JsonConverters.Str);
        private static readonly JsonConverter<int?> _1 = JsonConverters.Option(JsonConverters.I32);
        private static readonly JsonConverter<bool?> _2 = JsonConverters.Option(JsonConverters.Bool);

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            string? f0 = default;
            int? f1 = default;
            bool? f2 = default;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "optional_string":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        break;
                    case "optional_number":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        break;
                    case "optional_bool":
                        f2 = JsonSyntax.Read(_2, ref reader, options);
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                OptionalString = f0,
                OptionalNumber = f1,
                OptionalBool = f2,
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "optional_string", _0, value.OptionalString, options);
            JsonSyntax.WriteField(writer, "optional_number", _1, value.OptionalNumber, options);
            JsonSyntax.WriteField(writer, "optional_bool", _2, value.OptionalBool, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_hashmap_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_to_int: HashMap<String, i32>,
        int_to_bool: HashMap<i32, bool>,
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("string_to_int")]
        [ObservableProperty]
        public required partial Dictionary<string, int> StringToInt { get; set; }
        [JsonPropertyName("int_to_bool")]
        [ObservableProperty]
        public required partial Dictionary<int, bool> IntToBool { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<Dictionary<string, int>> _0 = JsonConverters.Map(JsonConverters.Str, JsonConverters.I32);
        private static readonly JsonConverter<Dictionary<int, bool>> _1 = JsonConverters.Map(JsonConverters.I32, JsonConverters.Bool);

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            Dictionary<string, int> f0 = default!;
            var has0 = false;
            Dictionary<int, bool> f1 = default!;
            var has1 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "string_to_int":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "int_to_bool":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                StringToInt = JsonSyntax.Required(has0, f0, "string_to_int", "MyStruct"),
                IntToBool = JsonSyntax.Required(has1, f1, "int_to_bool", "MyStruct"),
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "string_to_int", _0, value.StringToInt, options);
            JsonSyntax.WriteField(writer, "int_to_bool", _1, value.IntToBool, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_nested_generics() {
    #[derive(Facet)]
    struct MyStruct {
        optional_list: Option<Vec<String>>,
        list_of_optionals: Vec<Option<i32>>,
        map_to_list: HashMap<String, Vec<bool>>,
        optional_map: Option<HashMap<String, i32>>,
        complex: Vec<Option<HashMap<String, Vec<bool>>>>,
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("optional_list")]
        [ObservableProperty]
        public partial ObservableCollection<string>? OptionalList { get; set; }
        [JsonPropertyName("list_of_optionals")]
        [ObservableProperty]
        public required partial ObservableCollection<int?> ListOfOptionals { get; set; }
        [JsonPropertyName("map_to_list")]
        [ObservableProperty]
        public required partial Dictionary<string, ObservableCollection<bool>> MapToList { get; set; }
        [JsonPropertyName("optional_map")]
        [ObservableProperty]
        public partial Dictionary<string, int>? OptionalMap { get; set; }
        [JsonPropertyName("complex")]
        [ObservableProperty]
        public required partial ObservableCollection<Dictionary<string, ObservableCollection<bool>>?> Complex { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<ObservableCollection<string>?> _0 = JsonConverters.OptionRef(JsonConverters.List(JsonConverters.Str));
        private static readonly JsonConverter<ObservableCollection<int?>> _1 = JsonConverters.List(JsonConverters.Option(JsonConverters.I32));
        private static readonly JsonConverter<Dictionary<string, ObservableCollection<bool>>> _2 = JsonConverters.Map(JsonConverters.Str, JsonConverters.List(JsonConverters.Bool));
        private static readonly JsonConverter<Dictionary<string, int>?> _3 = JsonConverters.OptionRef(JsonConverters.Map(JsonConverters.Str, JsonConverters.I32));
        private static readonly JsonConverter<ObservableCollection<Dictionary<string, ObservableCollection<bool>>?>> _4 = JsonConverters.List(JsonConverters.OptionRef(JsonConverters.Map(JsonConverters.Str, JsonConverters.List(JsonConverters.Bool))));

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            ObservableCollection<string>? f0 = default;
            ObservableCollection<int?> f1 = default!;
            var has1 = false;
            Dictionary<string, ObservableCollection<bool>> f2 = default!;
            var has2 = false;
            Dictionary<string, int>? f3 = default;
            ObservableCollection<Dictionary<string, ObservableCollection<bool>>?> f4 = default!;
            var has4 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "optional_list":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        break;
                    case "list_of_optionals":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    case "map_to_list":
                        f2 = JsonSyntax.Read(_2, ref reader, options);
                        has2 = true;
                        break;
                    case "optional_map":
                        f3 = JsonSyntax.Read(_3, ref reader, options);
                        break;
                    case "complex":
                        f4 = JsonSyntax.Read(_4, ref reader, options);
                        has4 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                OptionalList = f0,
                ListOfOptionals = JsonSyntax.Required(has1, f1, "list_of_optionals", "MyStruct"),
                MapToList = JsonSyntax.Required(has2, f2, "map_to_list", "MyStruct"),
                OptionalMap = f3,
                Complex = JsonSyntax.Required(has4, f4, "complex", "MyStruct"),
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "optional_list", _0, value.OptionalList, options);
            JsonSyntax.WriteField(writer, "list_of_optionals", _1, value.ListOfOptionals, options);
            JsonSyntax.WriteField(writer, "map_to_list", _2, value.MapToList, options);
            JsonSyntax.WriteField(writer, "optional_map", _3, value.OptionalMap, options);
            JsonSyntax.WriteField(writer, "complex", _4, value.Complex, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_array_field() {
    #[derive(Facet)]
    #[allow(clippy::struct_field_names)]
    struct MyStruct {
        fixed_array: [i32; 5],
        byte_array: [u8; 32],
        string_array: [String; 3],
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("fixed_array")]
        [ObservableProperty]
        public required partial int[] FixedArray { get; set; }
        [JsonPropertyName("byte_array")]
        [ObservableProperty]
        public required partial byte[] ByteArray { get; set; }
        [JsonPropertyName("string_array")]
        [ObservableProperty]
        public required partial string[] StringArray { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<int[]> _0 = JsonConverters.Array(JsonConverters.I32, 5);
        private static readonly JsonConverter<byte[]> _1 = JsonConverters.Array(JsonConverters.U8, 32);
        private static readonly JsonConverter<string[]> _2 = JsonConverters.Array(JsonConverters.Str, 3);

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            int[] f0 = default!;
            var has0 = false;
            byte[] f1 = default!;
            var has1 = false;
            string[] f2 = default!;
            var has2 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "fixed_array":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "byte_array":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    case "string_array":
                        f2 = JsonSyntax.Read(_2, ref reader, options);
                        has2 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                FixedArray = JsonSyntax.Required(has0, f0, "fixed_array", "MyStruct"),
                ByteArray = JsonSyntax.Required(has1, f1, "byte_array", "MyStruct"),
                StringArray = JsonSyntax.Required(has2, f2, "string_array", "MyStruct"),
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "fixed_array", _0, value.FixedArray, options);
            JsonSyntax.WriteField(writer, "byte_array", _1, value.ByteArray, options);
            JsonSyntax.WriteField(writer, "string_array", _2, value.StringArray, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_btreemap_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_to_int: BTreeMap<String, i32>,
        int_to_bool: BTreeMap<i32, bool>,
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("string_to_int")]
        [ObservableProperty]
        public required partial Dictionary<string, int> StringToInt { get; set; }
        [JsonPropertyName("int_to_bool")]
        [ObservableProperty]
        public required partial Dictionary<int, bool> IntToBool { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<Dictionary<string, int>> _0 = JsonConverters.Map(JsonConverters.Str, JsonConverters.I32);
        private static readonly JsonConverter<Dictionary<int, bool>> _1 = JsonConverters.Map(JsonConverters.I32, JsonConverters.Bool);

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            Dictionary<string, int> f0 = default!;
            var has0 = false;
            Dictionary<int, bool> f1 = default!;
            var has1 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "string_to_int":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "int_to_bool":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                StringToInt = JsonSyntax.Required(has0, f0, "string_to_int", "MyStruct"),
                IntToBool = JsonSyntax.Required(has1, f1, "int_to_bool", "MyStruct"),
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "string_to_int", _0, value.StringToInt, options);
            JsonSyntax.WriteField(writer, "int_to_bool", _1, value.IntToBool, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_hashset_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_set: HashSet<String>,
        int_set: HashSet<i32>,
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("string_set")]
        [ObservableProperty]
        public required partial HashSet<string> StringSet { get; set; }
        [JsonPropertyName("int_set")]
        [ObservableProperty]
        public required partial HashSet<int> IntSet { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<HashSet<string>> _0 = JsonConverters.Set(JsonConverters.Str);
        private static readonly JsonConverter<HashSet<int>> _1 = JsonConverters.Set(JsonConverters.I32);

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            HashSet<string> f0 = default!;
            var has0 = false;
            HashSet<int> f1 = default!;
            var has1 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "string_set":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "int_set":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                StringSet = JsonSyntax.Required(has0, f0, "string_set", "MyStruct"),
                IntSet = JsonSyntax.Required(has1, f1, "int_set", "MyStruct"),
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "string_set", _0, value.StringSet, options);
            JsonSyntax.WriteField(writer, "int_set", _1, value.IntSet, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_btreeset_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_set: BTreeSet<String>,
        int_set: BTreeSet<i32>,
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("string_set")]
        [ObservableProperty]
        public required partial HashSet<string> StringSet { get; set; }
        [JsonPropertyName("int_set")]
        [ObservableProperty]
        public required partial HashSet<int> IntSet { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<HashSet<string>> _0 = JsonConverters.Set(JsonConverters.Str);
        private static readonly JsonConverter<HashSet<int>> _1 = JsonConverters.Set(JsonConverters.I32);

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            HashSet<string> f0 = default!;
            var has0 = false;
            HashSet<int> f1 = default!;
            var has1 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "string_set":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "int_set":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                StringSet = JsonSyntax.Required(has0, f0, "string_set", "MyStruct"),
                IntSet = JsonSyntax.Required(has1, f1, "int_set", "MyStruct"),
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "string_set", _0, value.StringSet, options);
            JsonSyntax.WriteField(writer, "int_set", _1, value.IntSet, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_box_field() {
    #[derive(Facet)]
    #[allow(clippy::box_collection)]
    struct MyStruct {
        boxed_string: Box<String>,
        boxed_int: Box<i32>,
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("boxed_string")]
        [ObservableProperty]
        public required partial string BoxedString { get; set; }
        [JsonPropertyName("boxed_int")]
        [ObservableProperty]
        public required partial int BoxedInt { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<string> _0 = JsonConverters.Str;
        private static readonly JsonConverter<int> _1 = JsonConverters.I32;

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            string f0 = default!;
            var has0 = false;
            int f1 = default!;
            var has1 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "boxed_string":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "boxed_int":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                BoxedString = JsonSyntax.Required(has0, f0, "boxed_string", "MyStruct"),
                BoxedInt = JsonSyntax.Required(has1, f1, "boxed_int", "MyStruct"),
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "boxed_string", _0, value.BoxedString, options);
            JsonSyntax.WriteField(writer, "boxed_int", _1, value.BoxedInt, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_rc_field() {
    #[derive(Facet)]
    struct MyStruct {
        rc_string: Rc<String>,
        rc_int: Rc<i32>,
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("rc_string")]
        [ObservableProperty]
        public required partial string RcString { get; set; }
        [JsonPropertyName("rc_int")]
        [ObservableProperty]
        public required partial int RcInt { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<string> _0 = JsonConverters.Str;
        private static readonly JsonConverter<int> _1 = JsonConverters.I32;

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            string f0 = default!;
            var has0 = false;
            int f1 = default!;
            var has1 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "rc_string":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "rc_int":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                RcString = JsonSyntax.Required(has0, f0, "rc_string", "MyStruct"),
                RcInt = JsonSyntax.Required(has1, f1, "rc_int", "MyStruct"),
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "rc_string", _0, value.RcString, options);
            JsonSyntax.WriteField(writer, "rc_int", _1, value.RcInt, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_arc_field() {
    #[derive(Facet)]
    struct MyStruct {
        arc_string: Arc<String>,
        arc_int: Arc<i32>,
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("arc_string")]
        [ObservableProperty]
        public required partial string ArcString { get; set; }
        [JsonPropertyName("arc_int")]
        [ObservableProperty]
        public required partial int ArcInt { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<string> _0 = JsonConverters.Str;
        private static readonly JsonConverter<int> _1 = JsonConverters.I32;

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            string f0 = default!;
            var has0 = false;
            int f1 = default!;
            var has1 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "arc_string":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "arc_int":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                ArcString = JsonSyntax.Required(has0, f0, "arc_string", "MyStruct"),
                ArcInt = JsonSyntax.Required(has1, f1, "arc_int", "MyStruct"),
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "arc_string", _0, value.ArcString, options);
            JsonSyntax.WriteField(writer, "arc_int", _1, value.ArcInt, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_mixed_collections_and_pointers() {
    #[derive(Facet)]
    #[allow(clippy::box_collection)]
    struct MyStruct {
        vec_of_sets: Vec<HashSet<String>>,
        optional_btree: Option<BTreeMap<String, i32>>,
        boxed_vec: Box<Vec<String>>,
        arc_option: Arc<Option<String>>,
        array_of_boxes: [Box<i32>; 3],
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("vec_of_sets")]
        [ObservableProperty]
        public required partial ObservableCollection<HashSet<string>> VecOfSets { get; set; }
        [JsonPropertyName("optional_btree")]
        [ObservableProperty]
        public partial Dictionary<string, int>? OptionalBtree { get; set; }
        [JsonPropertyName("boxed_vec")]
        [ObservableProperty]
        public required partial ObservableCollection<string> BoxedVec { get; set; }
        [JsonPropertyName("arc_option")]
        [ObservableProperty]
        public partial string? ArcOption { get; set; }
        [JsonPropertyName("array_of_boxes")]
        [ObservableProperty]
        public required partial int[] ArrayOfBoxes { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<ObservableCollection<HashSet<string>>> _0 = JsonConverters.List(JsonConverters.Set(JsonConverters.Str));
        private static readonly JsonConverter<Dictionary<string, int>?> _1 = JsonConverters.OptionRef(JsonConverters.Map(JsonConverters.Str, JsonConverters.I32));
        private static readonly JsonConverter<ObservableCollection<string>> _2 = JsonConverters.List(JsonConverters.Str);
        private static readonly JsonConverter<string?> _3 = JsonConverters.OptionRef(JsonConverters.Str);
        private static readonly JsonConverter<int[]> _4 = JsonConverters.Array(JsonConverters.I32, 3);

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            ObservableCollection<HashSet<string>> f0 = default!;
            var has0 = false;
            Dictionary<string, int>? f1 = default;
            ObservableCollection<string> f2 = default!;
            var has2 = false;
            string? f3 = default;
            int[] f4 = default!;
            var has4 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "vec_of_sets":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "optional_btree":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        break;
                    case "boxed_vec":
                        f2 = JsonSyntax.Read(_2, ref reader, options);
                        has2 = true;
                        break;
                    case "arc_option":
                        f3 = JsonSyntax.Read(_3, ref reader, options);
                        break;
                    case "array_of_boxes":
                        f4 = JsonSyntax.Read(_4, ref reader, options);
                        has4 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                VecOfSets = JsonSyntax.Required(has0, f0, "vec_of_sets", "MyStruct"),
                OptionalBtree = f1,
                BoxedVec = JsonSyntax.Required(has2, f2, "boxed_vec", "MyStruct"),
                ArcOption = f3,
                ArrayOfBoxes = JsonSyntax.Required(has4, f4, "array_of_boxes", "MyStruct"),
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "vec_of_sets", _0, value.VecOfSets, options);
            JsonSyntax.WriteField(writer, "optional_btree", _1, value.OptionalBtree, options);
            JsonSyntax.WriteField(writer, "boxed_vec", _2, value.BoxedVec, options);
            JsonSyntax.WriteField(writer, "arc_option", _3, value.ArcOption, options);
            JsonSyntax.WriteField(writer, "array_of_boxes", _4, value.ArrayOfBoxes, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_bytes_field() {
    #[derive(Facet)]
    struct MyStruct {
        #[facet(fg::bytes)]
        data: Vec<u8>,
        name: String,
        #[facet(fg::bytes)]
        header: Vec<u8>,
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("data")]
        [ObservableProperty]
        public required partial byte[] Data { get; set; }
        [JsonPropertyName("name")]
        [ObservableProperty]
        public required partial string Name { get; set; }
        [JsonPropertyName("header")]
        [ObservableProperty]
        public required partial byte[] Header { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<byte[]> _0 = JsonConverters.Bytes;
        private static readonly JsonConverter<string> _1 = JsonConverters.Str;
        private static readonly JsonConverter<byte[]> _2 = JsonConverters.Bytes;

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            byte[] f0 = default!;
            var has0 = false;
            string f1 = default!;
            var has1 = false;
            byte[] f2 = default!;
            var has2 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "data":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "name":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    case "header":
                        f2 = JsonSyntax.Read(_2, ref reader, options);
                        has2 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                Data = JsonSyntax.Required(has0, f0, "data", "MyStruct"),
                Name = JsonSyntax.Required(has1, f1, "name", "MyStruct"),
                Header = JsonSyntax.Required(has2, f2, "header", "MyStruct"),
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "data", _0, value.Data, options);
            JsonSyntax.WriteField(writer, "name", _1, value.Name, options);
            JsonSyntax.WriteField(writer, "header", _2, value.Header, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn struct_with_bytes_field_and_slice() {
    #[derive(Facet)]
    struct MyStruct<'a> {
        #[facet(fg::bytes)]
        data: &'a [u8],
        name: String,
        #[facet(fg::bytes)]
        header: Vec<u8>,
        optional_bytes: Option<Vec<u8>>,
    }

    let actual = emit!(MyStruct as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MyStructJsonConverter))]
    public partial class MyStruct : ObservableObject {
        [JsonPropertyName("data")]
        [ObservableProperty]
        public required partial byte[] Data { get; set; }
        [JsonPropertyName("name")]
        [ObservableProperty]
        public required partial string Name { get; set; }
        [JsonPropertyName("header")]
        [ObservableProperty]
        public required partial byte[] Header { get; set; }
        [JsonPropertyName("optional_bytes")]
        [ObservableProperty]
        public partial ObservableCollection<byte>? OptionalBytes { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static MyStruct JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<MyStruct>(input);
        }
    }

    public sealed class MyStructJsonConverter : JsonConverter<MyStruct> {
        private static readonly JsonConverter<byte[]> _0 = JsonConverters.Bytes;
        private static readonly JsonConverter<string> _1 = JsonConverters.Str;
        private static readonly JsonConverter<byte[]> _2 = JsonConverters.Bytes;
        private static readonly JsonConverter<ObservableCollection<byte>?> _3 = JsonConverters.OptionRef(JsonConverters.List(JsonConverters.U8));

        public override bool HandleNull => true;

        public override MyStruct Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "MyStruct");
            byte[] f0 = default!;
            var has0 = false;
            string f1 = default!;
            var has1 = false;
            byte[] f2 = default!;
            var has2 = false;
            ObservableCollection<byte>? f3 = default;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "data":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "name":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    case "header":
                        f2 = JsonSyntax.Read(_2, ref reader, options);
                        has2 = true;
                        break;
                    case "optional_bytes":
                        f3 = JsonSyntax.Read(_3, ref reader, options);
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new MyStruct
            {
                Data = JsonSyntax.Required(has0, f0, "data", "MyStruct"),
                Name = JsonSyntax.Required(has1, f1, "name", "MyStruct"),
                Header = JsonSyntax.Required(has2, f2, "header", "MyStruct"),
                OptionalBytes = f3,
            };
        }

        public override void Write(Utf8JsonWriter writer, MyStruct value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "data", _0, value.Data, options);
            JsonSyntax.WriteField(writer, "name", _1, value.Name, options);
            JsonSyntax.WriteField(writer, "header", _2, value.Header, options);
            JsonSyntax.WriteField(writer, "optional_bytes", _3, value.OptionalBytes, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn keyword_fields_struct() {
    #[derive(Facet)]
    #[allow(clippy::struct_excessive_bools)]
    struct KeywordFields {
        r#default: String,
        r#in: i32,
        object: bool,
        import: bool,
    }

    let actual = emit!(KeywordFields as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(KeywordFieldsJsonConverter))]
    public partial class KeywordFields : ObservableObject {
        [JsonPropertyName("default")]
        [ObservableProperty]
        public required partial string Default { get; set; }
        [JsonPropertyName("in")]
        [ObservableProperty]
        public required partial int In { get; set; }
        [JsonPropertyName("object")]
        [ObservableProperty]
        public required partial bool Object { get; set; }
        [JsonPropertyName("import")]
        [ObservableProperty]
        public required partial bool Import { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static KeywordFields JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<KeywordFields>(input);
        }
    }

    public sealed class KeywordFieldsJsonConverter : JsonConverter<KeywordFields> {
        private static readonly JsonConverter<string> _0 = JsonConverters.Str;
        private static readonly JsonConverter<int> _1 = JsonConverters.I32;
        private static readonly JsonConverter<bool> _2 = JsonConverters.Bool;
        private static readonly JsonConverter<bool> _3 = JsonConverters.Bool;

        public override bool HandleNull => true;

        public override KeywordFields Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "KeywordFields");
            string f0 = default!;
            var has0 = false;
            int f1 = default!;
            var has1 = false;
            bool f2 = default!;
            var has2 = false;
            bool f3 = default!;
            var has3 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "default":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "in":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    case "object":
                        f2 = JsonSyntax.Read(_2, ref reader, options);
                        has2 = true;
                        break;
                    case "import":
                        f3 = JsonSyntax.Read(_3, ref reader, options);
                        has3 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new KeywordFields
            {
                Default = JsonSyntax.Required(has0, f0, "default", "KeywordFields"),
                In = JsonSyntax.Required(has1, f1, "in", "KeywordFields"),
                Object = JsonSyntax.Required(has2, f2, "object", "KeywordFields"),
                Import = JsonSyntax.Required(has3, f3, "import", "KeywordFields"),
            };
        }

        public override void Write(Utf8JsonWriter writer, KeywordFields value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "default", _0, value.Default, options);
            JsonSyntax.WriteField(writer, "in", _1, value.In, options);
            JsonSyntax.WriteField(writer, "object", _2, value.Object, options);
            JsonSyntax.WriteField(writer, "import", _3, value.Import, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

#[test]
fn keyword_enum() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum KeywordEnum {
        Default,
        Switch(String),
        Where { r#in: i32, r#default: String },
    }

    let actual = emit!(KeywordEnum as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(KeywordEnumJsonConverter))]
    public abstract record KeywordEnum {
        public sealed record Default() : KeywordEnum;

        public sealed record Switch(string Value) : KeywordEnum;

        public sealed record Where(int In, string Default) : KeywordEnum {
            public new string Default { get; init; } = Default;
        }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static KeywordEnum JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<KeywordEnum>(input);
        }
    }

    public sealed class KeywordEnumJsonConverter : JsonConverter<KeywordEnum> {
        private static readonly JsonConverter<string> _0 = JsonConverters.Str;
        private static readonly JsonConverter<int> _1 = JsonConverters.I32;
        private static readonly JsonConverter<string> _2 = JsonConverters.Str;
        private static readonly JsonEnum _enum = new("KeywordEnum");

        public override bool HandleNull => true;

        public override KeywordEnum Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, KeywordEnum value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case KeywordEnum.Default:
                    _enum.WriteVariant(writer, "Default");
                    break;
                case KeywordEnum.Switch v:
                    _enum.WriteVariant(writer, "Switch", w => _0.Write(w, v.Value, options));
                    break;
                case KeywordEnum.Where v:
                    _enum.WriteStructVariant(writer, "Where", w =>
                    {
                        JsonSyntax.WriteField(w, "in", _1, v.In, options);
                        JsonSyntax.WriteField(w, "default", _2, v.Default, options);
                    });
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static KeywordEnum _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Default":
                    _enum.Unit(hasPayload, ref reader, "Default");
                    return new KeywordEnum.Default();
                case "Switch":
                    _enum.Payload(hasPayload, "Switch");
                    return new KeywordEnum.Switch(JsonSyntax.Read(_0, ref reader, options));
                case "Where":
                {
                    _enum.Payload(hasPayload, "Where");
                    JsonSyntax.StartObject(ref reader, "KeywordEnum.Where");
                    int f0 = default!;
                    var has0 = false;
                    string f1 = default!;
                    var has1 = false;
                    while (JsonSyntax.NextField(ref reader, out var key))
                    {
                        switch (key)
                        {
                            case "in":
                                f0 = JsonSyntax.Read(_1, ref reader, options);
                                has0 = true;
                                break;
                            case "default":
                                f1 = JsonSyntax.Read(_2, ref reader, options);
                                has1 = true;
                                break;
                            default:
                                reader.Skip();
                                break;
                        }
                    }
                    return new KeywordEnum.Where(
                        JsonSyntax.Required(has0, f0, "in", "KeywordEnum.Where"),
                        JsonSyntax.Required(has1, f1, "default", "KeywordEnum.Where"));
                }
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }
    "#);
}

/// A property named `JsonSerde` hides the runtime class the JSON methods call,
/// so they reach it through its qualified name (#159).
#[test]
fn property_named_like_the_json_runtime_class_qualifies_calls_on_it() {
    #[derive(Facet)]
    struct Wire {
        json_serde: u32,
    }

    let actual = emit!(Wire as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(WireJsonConverter))]
    public partial class Wire : ObservableObject {
        [JsonPropertyName("json_serde")]
        [ObservableProperty]
        public required partial uint JsonSerde { get; set; }

        public string JsonSerialize()
        {
            return global::Facet.Runtime.Json.JsonSerde.Serialize(this);
        }

        public static Wire JsonDeserialize(string input)
        {
            return global::Facet.Runtime.Json.JsonSerde.Deserialize<Wire>(input);
        }
    }

    public sealed class WireJsonConverter : JsonConverter<Wire> {
        private static readonly JsonConverter<uint> _0 = JsonConverters.U32;

        public override bool HandleNull => true;

        public override Wire Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "Wire");
            uint f0 = default!;
            var has0 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "json_serde":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new Wire
            {
                JsonSerde = JsonSyntax.Required(has0, f0, "json_serde", "Wire"),
            };
        }

        public override void Write(Utf8JsonWriter writer, Wire value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "json_serde", _0, value.JsonSerde, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

/// A variant named like a type it holds, or like a sibling's property
/// (#174): the type is written through its `global::` name, and the property
/// is declared again with `new`.
#[test]
fn variants_named_like_a_payload_type_or_a_sibling_property() {
    #[derive(Facet)]
    struct Presence {
        x: u32,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Event {
        Presence(Presence),
        Seen { presence: u32, other: Presence },
        Value,
        Wrap(u32),
    }

    let actual = emit!(Event as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(EventJsonConverter))]
    public abstract record Event {
        public sealed record Presence(global::Test.Presence Value) : Event {
            public new global::Test.Presence Value { get; init; } = Value;
        }

        public sealed record Seen(uint Presence, global::Test.Presence Other) : Event {
            public new uint Presence { get; init; } = Presence;
        }

        public sealed record Value() : Event;

        public sealed record Wrap(uint Value) : Event {
            public new uint Value { get; init; } = Value;
        }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Event JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Event>(input);
        }
    }

    public sealed class EventJsonConverter : JsonConverter<Event> {
        private static readonly JsonConverter<Presence> _0 = JsonConverters.Of<Presence>();
        private static readonly JsonConverter<uint> _1 = JsonConverters.U32;
        private static readonly JsonConverter<Presence> _2 = JsonConverters.Of<Presence>();
        private static readonly JsonConverter<uint> _3 = JsonConverters.U32;
        private static readonly JsonEnum _enum = new("Event");

        public override bool HandleNull => true;

        public override Event Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, Event value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case Event.Presence v:
                    _enum.WriteVariant(writer, "Presence", w => _0.Write(w, v.Value, options));
                    break;
                case Event.Seen v:
                    _enum.WriteStructVariant(writer, "Seen", w =>
                    {
                        JsonSyntax.WriteField(w, "presence", _1, v.Presence, options);
                        JsonSyntax.WriteField(w, "other", _2, v.Other, options);
                    });
                    break;
                case Event.Value:
                    _enum.WriteVariant(writer, "Value");
                    break;
                case Event.Wrap v:
                    _enum.WriteVariant(writer, "Wrap", w => _3.Write(w, v.Value, options));
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static Event _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Presence":
                    _enum.Payload(hasPayload, "Presence");
                    return new Event.Presence(JsonSyntax.Read(_0, ref reader, options));
                case "Seen":
                {
                    _enum.Payload(hasPayload, "Seen");
                    JsonSyntax.StartObject(ref reader, "Event.Seen");
                    uint f0 = default!;
                    var has0 = false;
                    Presence f1 = default!;
                    var has1 = false;
                    while (JsonSyntax.NextField(ref reader, out var key))
                    {
                        switch (key)
                        {
                            case "presence":
                                f0 = JsonSyntax.Read(_1, ref reader, options);
                                has0 = true;
                                break;
                            case "other":
                                f1 = JsonSyntax.Read(_2, ref reader, options);
                                has1 = true;
                                break;
                            default:
                                reader.Skip();
                                break;
                        }
                    }
                    return new Event.Seen(
                        JsonSyntax.Required(has0, f0, "presence", "Event.Seen"),
                        JsonSyntax.Required(has1, f1, "other", "Event.Seen"));
                }
                case "Value":
                    _enum.Unit(hasPayload, ref reader, "Value");
                    return new Event.Value();
                case "Wrap":
                    _enum.Payload(hasPayload, "Wrap");
                    return new Event.Wrap(JsonSyntax.Read(_3, ref reader, options));
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }

    [JsonConverter(typeof(PresenceJsonConverter))]
    public partial class Presence : ObservableObject {
        [JsonPropertyName("x")]
        [ObservableProperty]
        public required partial uint X { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Presence JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Presence>(input);
        }
    }

    public sealed class PresenceJsonConverter : JsonConverter<Presence> {
        private static readonly JsonConverter<uint> _0 = JsonConverters.U32;

        public override bool HandleNull => true;

        public override Presence Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "Presence");
            uint f0 = default!;
            var has0 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "x":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new Presence
            {
                X = JsonSyntax.Required(has0, f0, "x", "Presence"),
            };
        }

        public override void Write(Utf8JsonWriter writer, Presence value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "x", _0, value.X, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

/// The wire names are the registry's: renamed fields and variants keep their
/// spelling, and a unit variant is a map key.
#[test]
fn renamed_fields_and_variants() {
    #[derive(Facet)]
    #[facet(rename_all = "camelCase")]
    struct Renamed {
        snake_case_field: u8,
        #[facet(rename = "$ref")]
        reference: String,
        #[facet(rename = "with-dash")]
        dashed: Option<u8>,
    }

    #[derive(Facet, PartialEq, Eq, PartialOrd, Ord)]
    #[repr(C)]
    #[allow(unused)]
    enum Level {
        Low,
        #[facet(rename = "HIGH")]
        High,
    }

    #[derive(Facet)]
    struct Holder {
        renamed: Renamed,
        by_level: BTreeMap<Level, u8>,
    }

    let actual = emit!(Holder as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(HolderJsonConverter))]
    public partial class Holder : ObservableObject {
        [JsonPropertyName("renamed")]
        [ObservableProperty]
        public required partial Renamed Renamed { get; set; }
        [JsonPropertyName("by_level")]
        [ObservableProperty]
        public required partial Dictionary<Level, byte> ByLevel { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Holder JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Holder>(input);
        }
    }

    public sealed class HolderJsonConverter : JsonConverter<Holder> {
        private static readonly JsonConverter<Renamed> _0 = JsonConverters.Of<Renamed>();
        private static readonly JsonConverter<Dictionary<Level, byte>> _1 = JsonConverters.Map(JsonConverters.Of<Level>(), JsonConverters.U8);

        public override bool HandleNull => true;

        public override Holder Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "Holder");
            Renamed f0 = default!;
            var has0 = false;
            Dictionary<Level, byte> f1 = default!;
            var has1 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "renamed":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "by_level":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new Holder
            {
                Renamed = JsonSyntax.Required(has0, f0, "renamed", "Holder"),
                ByLevel = JsonSyntax.Required(has1, f1, "by_level", "Holder"),
            };
        }

        public override void Write(Utf8JsonWriter writer, Holder value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "renamed", _0, value.Renamed, options);
            JsonSyntax.WriteField(writer, "by_level", _1, value.ByLevel, options);
            writer.WriteEndObject();
        }
    }

    [JsonConverter(typeof(LevelJsonConverter))]
    public enum Level {
        Low,
        High
    }

    public sealed class LevelJsonConverter : JsonConverter<Level> {
        private static readonly JsonEnum _enum = new("Level");

        public override bool HandleNull => true;

        public override Level Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, Level value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case Level.Low:
                    _enum.WriteVariant(writer, "Low");
                    break;
                case Level.High:
                    _enum.WriteVariant(writer, "HIGH");
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        public override Level ReadAsPropertyName(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            var variant = reader.GetString()!;
            switch (variant)
            {
                case "Low":
                    return Level.Low;
                case "HIGH":
                    return Level.High;
                default:
                    throw _enum.Unknown(variant);
            }
        }

        public override void WriteAsPropertyName(Utf8JsonWriter writer, Level value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case Level.Low:
                    writer.WritePropertyName("Low");
                    break;
                case Level.High:
                    writer.WritePropertyName("HIGH");
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static Level _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Low":
                    _enum.Unit(hasPayload, ref reader, "Low");
                    return Level.Low;
                case "HIGH":
                    _enum.Unit(hasPayload, ref reader, "HIGH");
                    return Level.High;
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }

    [JsonConverter(typeof(RenamedJsonConverter))]
    public partial class Renamed : ObservableObject {
        [JsonPropertyName("snakeCaseField")]
        [ObservableProperty]
        public required partial byte SnakeCaseField { get; set; }
        [JsonPropertyName("$ref")]
        [ObservableProperty]
        public required partial string Ref { get; set; }
        [JsonPropertyName("with-dash")]
        [ObservableProperty]
        public partial byte? WithDash { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Renamed JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Renamed>(input);
        }
    }

    public sealed class RenamedJsonConverter : JsonConverter<Renamed> {
        private static readonly JsonConverter<byte> _0 = JsonConverters.U8;
        private static readonly JsonConverter<string> _1 = JsonConverters.Str;
        private static readonly JsonConverter<byte?> _2 = JsonConverters.Option(JsonConverters.U8);

        public override bool HandleNull => true;

        public override Renamed Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "Renamed");
            byte f0 = default!;
            var has0 = false;
            string f1 = default!;
            var has1 = false;
            byte? f2 = default;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "snakeCaseField":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "$ref":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    case "with-dash":
                        f2 = JsonSyntax.Read(_2, ref reader, options);
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new Renamed
            {
                SnakeCaseField = JsonSyntax.Required(has0, f0, "snakeCaseField", "Renamed"),
                Ref = JsonSyntax.Required(has1, f1, "$ref", "Renamed"),
                WithDash = f2,
            };
        }

        public override void Write(Utf8JsonWriter writer, Renamed value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "snakeCaseField", _0, value.SnakeCaseField, options);
            JsonSyntax.WriteField(writer, "$ref", _1, value.Ref, options);
            JsonSyntax.WriteField(writer, "with-dash", _2, value.WithDash, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

/// `#[facet(tag)]`: the tag joins a struct variant's fields, or those of the
/// struct a newtype variant holds.
#[test]
fn internally_tagged_enum() {
    #[derive(Facet)]
    struct Point {
        x: i32,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[facet(tag = "type")]
    #[allow(unused)]
    enum Internal {
        Unit,
        Wrapped(Point),
        Struct { x: i32 },
    }

    let actual = emit!(Internal as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(InternalJsonConverter))]
    public abstract record Internal {
        public sealed record Unit() : Internal;

        public sealed record Wrapped(Point Value) : Internal;

        public sealed record Struct(int X) : Internal;

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Internal JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Internal>(input);
        }
    }

    public sealed class InternalJsonConverter : JsonConverter<Internal> {
        private static readonly JsonConverter<Point> _0 = JsonConverters.Of<Point>();
        private static readonly JsonConverter<int> _1 = JsonConverters.I32;
        private static readonly JsonEnum _enum = new("Internal", tag: "type");

        public override bool HandleNull => true;

        public override Internal Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, Internal value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case Internal.Unit:
                    _enum.WriteVariant(writer, "Unit");
                    break;
                case Internal.Wrapped v:
                    _enum.WriteVariant(writer, "Wrapped", w => _0.Write(w, v.Value, options));
                    break;
                case Internal.Struct v:
                    _enum.WriteStructVariant(writer, "Struct", w =>
                    {
                        JsonSyntax.WriteField(w, "x", _1, v.X, options);
                    });
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static Internal _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Unit":
                    _enum.Unit(hasPayload, ref reader, "Unit");
                    return new Internal.Unit();
                case "Wrapped":
                    _enum.Payload(hasPayload, "Wrapped");
                    return new Internal.Wrapped(JsonSyntax.Read(_0, ref reader, options));
                case "Struct":
                {
                    _enum.Payload(hasPayload, "Struct");
                    JsonSyntax.StartObject(ref reader, "Internal.Struct");
                    int f0 = default!;
                    var has0 = false;
                    while (JsonSyntax.NextField(ref reader, out var key))
                    {
                        switch (key)
                        {
                            case "x":
                                f0 = JsonSyntax.Read(_1, ref reader, options);
                                has0 = true;
                                break;
                            default:
                                reader.Skip();
                                break;
                        }
                    }
                    return new Internal.Struct(
                        JsonSyntax.Required(has0, f0, "x", "Internal.Struct"));
                }
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }

    [JsonConverter(typeof(PointJsonConverter))]
    public partial class Point : ObservableObject {
        [JsonPropertyName("x")]
        [ObservableProperty]
        public required partial int X { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Point JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Point>(input);
        }
    }

    public sealed class PointJsonConverter : JsonConverter<Point> {
        private static readonly JsonConverter<int> _0 = JsonConverters.I32;

        public override bool HandleNull => true;

        public override Point Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "Point");
            int f0 = default!;
            var has0 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "x":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new Point
            {
                X = JsonSyntax.Required(has0, f0, "x", "Point"),
            };
        }

        public override void Write(Utf8JsonWriter writer, Point value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "x", _0, value.X, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

/// An internally tagged enum of unit variants is an object holding the tag,
/// not a bare string.
#[test]
fn internally_tagged_unit_enum() {
    #[derive(Facet)]
    #[repr(C)]
    #[facet(tag = "kind")]
    #[allow(unused)]
    enum Mode {
        Fast,
        Slow,
    }

    let actual = emit!(Mode as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(ModeJsonConverter))]
    public enum Mode {
        Fast,
        Slow
    }

    public sealed class ModeJsonConverter : JsonConverter<Mode> {
        private static readonly JsonEnum _enum = new("Mode", tag: "kind");

        public override bool HandleNull => true;

        public override Mode Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, Mode value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case Mode.Fast:
                    _enum.WriteVariant(writer, "Fast");
                    break;
                case Mode.Slow:
                    _enum.WriteVariant(writer, "Slow");
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static Mode _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Fast":
                    _enum.Unit(hasPayload, ref reader, "Fast");
                    return Mode.Fast;
                case "Slow":
                    _enum.Unit(hasPayload, ref reader, "Slow");
                    return Mode.Slow;
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }
    "#);
}

/// `#[facet(tag, content)]`: the tag and the payload are two fields.
#[test]
fn adjacently_tagged_enum() {
    #[derive(Facet)]
    #[repr(C)]
    #[facet(tag = "t", content = "c")]
    #[allow(unused)]
    enum Adjacent {
        Unit,
        NewType(Option<u8>),
        Tuple(u8, String),
        Struct { name: String },
    }

    let actual = emit!(Adjacent as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(AdjacentJsonConverter))]
    public abstract record Adjacent {
        public sealed record Unit() : Adjacent;

        public sealed record NewType(byte? Value) : Adjacent;

        public sealed record Tuple(byte Field0, string Field1) : Adjacent;

        public sealed record Struct(string Name) : Adjacent;

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Adjacent JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Adjacent>(input);
        }
    }

    public sealed class AdjacentJsonConverter : JsonConverter<Adjacent> {
        private static readonly JsonConverter<byte?> _0 = JsonConverters.Option(JsonConverters.U8);
        private static readonly JsonConverter<byte> _1 = JsonConverters.U8;
        private static readonly JsonConverter<string> _2 = JsonConverters.Str;
        private static readonly JsonConverter<string> _3 = JsonConverters.Str;
        private static readonly JsonEnum _enum = new("Adjacent", tag: "t", content: "c");

        public override bool HandleNull => true;

        public override Adjacent Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, Adjacent value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case Adjacent.Unit:
                    _enum.WriteVariant(writer, "Unit");
                    break;
                case Adjacent.NewType v:
                    _enum.WriteVariant(writer, "NewType", w => _0.Write(w, v.Value, options));
                    break;
                case Adjacent.Tuple v:
                    _enum.WriteVariant(writer, "Tuple", w =>
                    {
                        w.WriteStartArray();
                        _1.Write(w, v.Field0, options);
                        _2.Write(w, v.Field1, options);
                        w.WriteEndArray();
                    });
                    break;
                case Adjacent.Struct v:
                    _enum.WriteStructVariant(writer, "Struct", w =>
                    {
                        JsonSyntax.WriteField(w, "name", _3, v.Name, options);
                    });
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static Adjacent _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Unit":
                    _enum.Unit(hasPayload, ref reader, "Unit");
                    return new Adjacent.Unit();
                case "NewType":
                    _enum.Payload(hasPayload, "NewType");
                    return new Adjacent.NewType(JsonSyntax.Read(_0, ref reader, options));
                case "Tuple":
                {
                    _enum.Payload(hasPayload, "Tuple");
                    JsonSyntax.StartArray(ref reader, "Adjacent.Tuple");
                    var e0 = JsonSyntax.Element(_1, ref reader, options, "Adjacent.Tuple");
                    var e1 = JsonSyntax.Element(_2, ref reader, options, "Adjacent.Tuple");
                    JsonSyntax.EndArray(ref reader, "Adjacent.Tuple");
                    return new Adjacent.Tuple(e0, e1);
                }
                case "Struct":
                {
                    _enum.Payload(hasPayload, "Struct");
                    JsonSyntax.StartObject(ref reader, "Adjacent.Struct");
                    string f0 = default!;
                    var has0 = false;
                    while (JsonSyntax.NextField(ref reader, out var key))
                    {
                        switch (key)
                        {
                            case "name":
                                f0 = JsonSyntax.Read(_3, ref reader, options);
                                has0 = true;
                                break;
                            default:
                                reader.Skip();
                                break;
                        }
                    }
                    return new Adjacent.Struct(
                        JsonSyntax.Required(has0, f0, "name", "Adjacent.Struct"));
                }
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }
    "#);
}

/// Tuples are arrays, bytes an array of numbers, and 128-bit integers exact
/// numbers, each through the runtime's converter for it.
#[test]
fn struct_with_tuples_bytes_and_big_integers() {
    #[derive(Facet)]
    struct Mixed {
        pair: (u8, String),
        units: Vec<()>,
        #[facet(fg::bytes)]
        bytes: Vec<u8>,
        big: u128,
        by_big: BTreeMap<i128, Option<char>>,
        array: [u16; 3],
    }

    let actual = emit!(Mixed as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MixedJsonConverter))]
    public partial class Mixed : ObservableObject {
        [JsonPropertyName("pair")]
        [ObservableProperty]
        public required partial (byte, string) Pair { get; set; }
        [JsonPropertyName("units")]
        [ObservableProperty]
        public required partial ObservableCollection<Unit> Units { get; set; }
        [JsonPropertyName("bytes")]
        [ObservableProperty]
        public required partial byte[] Bytes { get; set; }
        [JsonPropertyName("big")]
        [ObservableProperty]
        public required partial UInt128 Big { get; set; }
        [JsonPropertyName("by_big")]
        [ObservableProperty]
        public required partial Dictionary<Int128, string?> ByBig { get; set; }
        [JsonPropertyName("array")]
        [ObservableProperty]
        public required partial ushort[] Array { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Mixed JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Mixed>(input);
        }
    }

    public sealed class MixedJsonConverter : JsonConverter<Mixed> {
        private static readonly JsonConverter<(byte, string)> _0 = JsonConverters.Tuple(JsonConverters.U8, JsonConverters.Str);
        private static readonly JsonConverter<ObservableCollection<Unit>> _1 = JsonConverters.List(JsonConverters.Unit);
        private static readonly JsonConverter<byte[]> _2 = JsonConverters.Bytes;
        private static readonly JsonConverter<UInt128> _3 = JsonConverters.U128;
        private static readonly JsonConverter<Dictionary<Int128, string?>> _4 = JsonConverters.Map(JsonConverters.I128, JsonConverters.OptionRef(new JsonCharConverter()));
        private static readonly JsonConverter<ushort[]> _5 = JsonConverters.Array(JsonConverters.U16, 3);

        public override bool HandleNull => true;

        public override Mixed Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "Mixed");
            (byte, string) f0 = default!;
            var has0 = false;
            ObservableCollection<Unit> f1 = default!;
            var has1 = false;
            byte[] f2 = default!;
            var has2 = false;
            UInt128 f3 = default!;
            var has3 = false;
            Dictionary<Int128, string?> f4 = default!;
            var has4 = false;
            ushort[] f5 = default!;
            var has5 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "pair":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "units":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    case "bytes":
                        f2 = JsonSyntax.Read(_2, ref reader, options);
                        has2 = true;
                        break;
                    case "big":
                        f3 = JsonSyntax.Read(_3, ref reader, options);
                        has3 = true;
                        break;
                    case "by_big":
                        f4 = JsonSyntax.Read(_4, ref reader, options);
                        has4 = true;
                        break;
                    case "array":
                        f5 = JsonSyntax.Read(_5, ref reader, options);
                        has5 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new Mixed
            {
                Pair = JsonSyntax.Required(has0, f0, "pair", "Mixed"),
                Units = JsonSyntax.Required(has1, f1, "units", "Mixed"),
                Bytes = JsonSyntax.Required(has2, f2, "bytes", "Mixed"),
                Big = JsonSyntax.Required(has3, f3, "big", "Mixed"),
                ByBig = JsonSyntax.Required(has4, f4, "by_big", "Mixed"),
                Array = JsonSyntax.Required(has5, f5, "array", "Mixed"),
            };
        }

        public override void Write(Utf8JsonWriter writer, Mixed value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "pair", _0, value.Pair, options);
            JsonSyntax.WriteField(writer, "units", _1, value.Units, options);
            JsonSyntax.WriteField(writer, "bytes", _2, value.Bytes, options);
            JsonSyntax.WriteField(writer, "big", _3, value.Big, options);
            JsonSyntax.WriteField(writer, "by_big", _4, value.ByBig, options);
            JsonSyntax.WriteField(writer, "array", _5, value.Array, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

/// A property named like its own variant takes a trailing underscore
/// (CS0542, #193), and its JSON key stays the field's wire name.
#[test]
fn variants_with_a_property_named_like_the_variant_rename_it() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Event {
        Presence { presence: u32, status: u8 },
        Status { status: u8 },
        Value(u32),
        Field0(u32, u32),
    }

    let actual = emit!(Event as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(EventJsonConverter))]
    public abstract record Event {
        public sealed record Presence(uint Presence_, byte Status) : Event {
            public new byte Status { get; init; } = Status;
        }

        public sealed record Status(byte Status_) : Event;

        public sealed record Value(uint Value_) : Event;

        public sealed record Field0(uint Field0_, uint Field1) : Event;

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Event JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Event>(input);
        }
    }

    public sealed class EventJsonConverter : JsonConverter<Event> {
        private static readonly JsonConverter<uint> _0 = JsonConverters.U32;
        private static readonly JsonConverter<byte> _1 = JsonConverters.U8;
        private static readonly JsonConverter<byte> _2 = JsonConverters.U8;
        private static readonly JsonConverter<uint> _3 = JsonConverters.U32;
        private static readonly JsonConverter<uint> _4 = JsonConverters.U32;
        private static readonly JsonConverter<uint> _5 = JsonConverters.U32;
        private static readonly JsonEnum _enum = new("Event");

        public override bool HandleNull => true;

        public override Event Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, Event value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case Event.Presence v:
                    _enum.WriteStructVariant(writer, "Presence", w =>
                    {
                        JsonSyntax.WriteField(w, "presence", _0, v.Presence_, options);
                        JsonSyntax.WriteField(w, "status", _1, v.Status, options);
                    });
                    break;
                case Event.Status v:
                    _enum.WriteStructVariant(writer, "Status", w =>
                    {
                        JsonSyntax.WriteField(w, "status", _2, v.Status_, options);
                    });
                    break;
                case Event.Value v:
                    _enum.WriteVariant(writer, "Value", w => _3.Write(w, v.Value_, options));
                    break;
                case Event.Field0 v:
                    _enum.WriteVariant(writer, "Field0", w =>
                    {
                        w.WriteStartArray();
                        _4.Write(w, v.Field0_, options);
                        _5.Write(w, v.Field1, options);
                        w.WriteEndArray();
                    });
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static Event _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Presence":
                {
                    _enum.Payload(hasPayload, "Presence");
                    JsonSyntax.StartObject(ref reader, "Event.Presence");
                    uint f0 = default!;
                    var has0 = false;
                    byte f1 = default!;
                    var has1 = false;
                    while (JsonSyntax.NextField(ref reader, out var key))
                    {
                        switch (key)
                        {
                            case "presence":
                                f0 = JsonSyntax.Read(_0, ref reader, options);
                                has0 = true;
                                break;
                            case "status":
                                f1 = JsonSyntax.Read(_1, ref reader, options);
                                has1 = true;
                                break;
                            default:
                                reader.Skip();
                                break;
                        }
                    }
                    return new Event.Presence(
                        JsonSyntax.Required(has0, f0, "presence", "Event.Presence"),
                        JsonSyntax.Required(has1, f1, "status", "Event.Presence"));
                }
                case "Status":
                {
                    _enum.Payload(hasPayload, "Status");
                    JsonSyntax.StartObject(ref reader, "Event.Status");
                    byte f0 = default!;
                    var has0 = false;
                    while (JsonSyntax.NextField(ref reader, out var key))
                    {
                        switch (key)
                        {
                            case "status":
                                f0 = JsonSyntax.Read(_2, ref reader, options);
                                has0 = true;
                                break;
                            default:
                                reader.Skip();
                                break;
                        }
                    }
                    return new Event.Status(
                        JsonSyntax.Required(has0, f0, "status", "Event.Status"));
                }
                case "Value":
                    _enum.Payload(hasPayload, "Value");
                    return new Event.Value(JsonSyntax.Read(_3, ref reader, options));
                case "Field0":
                {
                    _enum.Payload(hasPayload, "Field0");
                    JsonSyntax.StartArray(ref reader, "Event.Field0");
                    var e0 = JsonSyntax.Element(_4, ref reader, options, "Event.Field0");
                    var e1 = JsonSyntax.Element(_5, ref reader, options, "Event.Field0");
                    JsonSyntax.EndArray(ref reader, "Event.Field0");
                    return new Event.Field0(e0, e1);
                }
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }
    "#);
}

/// A one-element tuple is declared as its element but written as a
/// one-element array, as `serde_json` does (#236).
#[test]
fn one_element_tuples_are_one_element_arrays() {
    #[derive(Facet)]
    #[allow(dead_code)]
    struct Singles {
        number: (u8,),
        text: (String,),
        list: Vec<(u8,)>,
        maybe_text: Option<(String,)>,
        nested: ((u8,), u16),
    }

    let actual = emit!(Singles as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(SinglesJsonConverter))]
    public partial class Singles : ObservableObject {
        [JsonPropertyName("number")]
        [ObservableProperty]
        public required partial byte Number { get; set; }
        [JsonPropertyName("text")]
        [ObservableProperty]
        public required partial string Text { get; set; }
        [JsonPropertyName("list")]
        [ObservableProperty]
        public required partial ObservableCollection<byte> List { get; set; }
        [JsonPropertyName("maybe_text")]
        [ObservableProperty]
        public partial string? MaybeText { get; set; }
        [JsonPropertyName("nested")]
        [ObservableProperty]
        public required partial (byte, ushort) Nested { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Singles JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Singles>(input);
        }
    }

    public sealed class SinglesJsonConverter : JsonConverter<Singles> {
        private static readonly JsonConverter<byte> _0 = JsonConverters.Tuple(JsonConverters.U8);
        private static readonly JsonConverter<string> _1 = JsonConverters.Tuple(JsonConverters.Str);
        private static readonly JsonConverter<ObservableCollection<byte>> _2 = JsonConverters.List(JsonConverters.Tuple(JsonConverters.U8));
        private static readonly JsonConverter<string?> _3 = JsonConverters.OptionRef(JsonConverters.Tuple(JsonConverters.Str));
        private static readonly JsonConverter<(byte, ushort)> _4 = JsonConverters.Tuple(JsonConverters.Tuple(JsonConverters.U8), JsonConverters.U16);

        public override bool HandleNull => true;

        public override Singles Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "Singles");
            byte f0 = default!;
            var has0 = false;
            string f1 = default!;
            var has1 = false;
            ObservableCollection<byte> f2 = default!;
            var has2 = false;
            string? f3 = default;
            (byte, ushort) f4 = default!;
            var has4 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "number":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "text":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    case "list":
                        f2 = JsonSyntax.Read(_2, ref reader, options);
                        has2 = true;
                        break;
                    case "maybe_text":
                        f3 = JsonSyntax.Read(_3, ref reader, options);
                        break;
                    case "nested":
                        f4 = JsonSyntax.Read(_4, ref reader, options);
                        has4 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new Singles
            {
                Number = JsonSyntax.Required(has0, f0, "number", "Singles"),
                Text = JsonSyntax.Required(has1, f1, "text", "Singles"),
                List = JsonSyntax.Required(has2, f2, "list", "Singles"),
                MaybeText = f3,
                Nested = JsonSyntax.Required(has4, f4, "nested", "Singles"),
            };
        }

        public override void Write(Utf8JsonWriter writer, Singles value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "number", _0, value.Number, options);
            JsonSyntax.WriteField(writer, "text", _1, value.Text, options);
            JsonSyntax.WriteField(writer, "list", _2, value.List, options);
            JsonSyntax.WriteField(writer, "maybe_text", _3, value.MaybeText, options);
            JsonSyntax.WriteField(writer, "nested", _4, value.Nested, options);
            writer.WriteEndObject();
        }
    }
    "#);
}

/// A property named like its struct takes a trailing underscore (CS0542,
/// #268), and its JSON key stays the field's wire name.
#[test]
fn structs_with_a_property_named_like_the_struct_rename_it() {
    #[derive(Facet)]
    struct Keys {
        keys: Vec<String>,
        next_cursor: u64,
    }

    #[derive(Facet)]
    struct Value(u32);

    #[derive(Facet)]
    struct Field1(u32, u32);

    let actual = emit!(Keys, Value, Field1 as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(Field1JsonConverter))]
    public partial class Field1 : ObservableObject {
        [ObservableProperty]
        public required partial uint Field0 { get; set; }
        [ObservableProperty]
        public required partial uint Field1_ { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Field1 JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Field1>(input);
        }
    }

    public sealed class Field1JsonConverter : JsonConverter<Field1> {
        private static readonly JsonConverter<uint> _0 = JsonConverters.U32;
        private static readonly JsonConverter<uint> _1 = JsonConverters.U32;

        public override bool HandleNull => true;

        public override Field1 Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartArray(ref reader, "Field1");
            var e0 = JsonSyntax.Element(_0, ref reader, options, "Field1");
            var e1 = JsonSyntax.Element(_1, ref reader, options, "Field1");
            JsonSyntax.EndArray(ref reader, "Field1");
            return new Field1 { Field0 = e0, Field1_ = e1 };
        }

        public override void Write(Utf8JsonWriter writer, Field1 value, JsonSerializerOptions options)
        {
            writer.WriteStartArray();
            _0.Write(writer, value.Field0, options);
            _1.Write(writer, value.Field1_, options);
            writer.WriteEndArray();
        }
    }

    [JsonConverter(typeof(KeysJsonConverter))]
    public partial class Keys : ObservableObject {
        [JsonPropertyName("keys")]
        [ObservableProperty]
        public required partial ObservableCollection<string> Keys_ { get; set; }
        [JsonPropertyName("next_cursor")]
        [ObservableProperty]
        public required partial ulong NextCursor { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Keys JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Keys>(input);
        }
    }

    public sealed class KeysJsonConverter : JsonConverter<Keys> {
        private static readonly JsonConverter<ObservableCollection<string>> _0 = JsonConverters.List(JsonConverters.Str);
        private static readonly JsonConverter<ulong> _1 = JsonConverters.U64;

        public override bool HandleNull => true;

        public override Keys Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "Keys");
            ObservableCollection<string> f0 = default!;
            var has0 = false;
            ulong f1 = default!;
            var has1 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "keys":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "next_cursor":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new Keys
            {
                Keys_ = JsonSyntax.Required(has0, f0, "keys", "Keys"),
                NextCursor = JsonSyntax.Required(has1, f1, "next_cursor", "Keys"),
            };
        }

        public override void Write(Utf8JsonWriter writer, Keys value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "keys", _0, value.Keys_, options);
            JsonSyntax.WriteField(writer, "next_cursor", _1, value.NextCursor, options);
            writer.WriteEndObject();
        }
    }

    [JsonConverter(typeof(ValueJsonConverter))]
    public partial class Value : ObservableObject {
        [ObservableProperty]
        public required partial uint Value_ { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Value JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Value>(input);
        }
    }

    public sealed class ValueJsonConverter : JsonConverter<Value> {
        private static readonly JsonConverter<uint> _0 = JsonConverters.U32;

        public override bool HandleNull => true;

        public override Value Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return new Value { Value_ = JsonSyntax.Read(_0, ref reader, options) };
        }

        public override void Write(Utf8JsonWriter writer, Value value, JsonSerializerOptions options)
        {
            _0.Write(writer, value.Value_, options);
        }

        public override Value ReadAsPropertyName(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return new Value { Value_ = JsonSyntax.ReadKey(_0, ref reader, options) };
        }

        public override void WriteAsPropertyName(Utf8JsonWriter writer, Value value, JsonSerializerOptions options)
        {
            JsonSyntax.WriteKey(_0, writer, value.Value_, options);
        }
    }
    "#);
}

/// A data enum's variant named like the enum becomes the record `Event_`
/// (CS0542, #270), but its JSON tag stays the Rust name `"Event"`. A unit
/// enum's member named like the enum keeps its name.
#[test]
fn variants_named_like_their_data_enum_take_an_underscore() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Event {
        Event(u32),
        Other,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Holder {
        Holder { holder: u32 },
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Color {
        Color,
        Red,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Signal {
        Signal,
        Level(u8),
    }

    let actual = emit!(Event as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(EventJsonConverter))]
    public abstract record Event {
        public sealed record Event_(uint Value) : Event;

        public sealed record Other() : Event;

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Event JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Event>(input);
        }
    }

    public sealed class EventJsonConverter : JsonConverter<Event> {
        private static readonly JsonConverter<uint> _0 = JsonConverters.U32;
        private static readonly JsonEnum _enum = new("Event");

        public override bool HandleNull => true;

        public override Event Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, Event value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case Event.Event_ v:
                    _enum.WriteVariant(writer, "Event", w => _0.Write(w, v.Value, options));
                    break;
                case Event.Other:
                    _enum.WriteVariant(writer, "Other");
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static Event _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Event":
                    _enum.Payload(hasPayload, "Event");
                    return new Event.Event_(JsonSyntax.Read(_0, ref reader, options));
                case "Other":
                    _enum.Unit(hasPayload, ref reader, "Other");
                    return new Event.Other();
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }
    "#);
    let actual = emit!(Holder as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(HolderJsonConverter))]
    public abstract record Holder {
        public sealed record Holder_(uint Holder) : Holder;

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Holder JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Holder>(input);
        }
    }

    public sealed class HolderJsonConverter : JsonConverter<Holder> {
        private static readonly JsonConverter<uint> _0 = JsonConverters.U32;
        private static readonly JsonEnum _enum = new("Holder");

        public override bool HandleNull => true;

        public override Holder Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, Holder value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case Holder.Holder_ v:
                    _enum.WriteStructVariant(writer, "Holder", w =>
                    {
                        JsonSyntax.WriteField(w, "holder", _0, v.Holder, options);
                    });
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static Holder _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Holder":
                {
                    _enum.Payload(hasPayload, "Holder");
                    JsonSyntax.StartObject(ref reader, "Holder.Holder");
                    uint f0 = default!;
                    var has0 = false;
                    while (JsonSyntax.NextField(ref reader, out var key))
                    {
                        switch (key)
                        {
                            case "holder":
                                f0 = JsonSyntax.Read(_0, ref reader, options);
                                has0 = true;
                                break;
                            default:
                                reader.Skip();
                                break;
                        }
                    }
                    return new Holder.Holder_(
                        JsonSyntax.Required(has0, f0, "holder", "Holder.Holder"));
                }
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }
    "#);
    let actual = emit!(Signal as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(SignalJsonConverter))]
    public abstract record Signal {
        public sealed record Signal_() : Signal;

        public sealed record Level(byte Value) : Signal;

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Signal JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Signal>(input);
        }
    }

    public sealed class SignalJsonConverter : JsonConverter<Signal> {
        private static readonly JsonConverter<byte> _0 = JsonConverters.U8;
        private static readonly JsonEnum _enum = new("Signal");

        public override bool HandleNull => true;

        public override Signal Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, Signal value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case Signal.Signal_:
                    _enum.WriteVariant(writer, "Signal");
                    break;
                case Signal.Level v:
                    _enum.WriteVariant(writer, "Level", w => _0.Write(w, v.Value, options));
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static Signal _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Signal":
                    _enum.Unit(hasPayload, ref reader, "Signal");
                    return new Signal.Signal_();
                case "Level":
                    _enum.Payload(hasPayload, "Level");
                    return new Signal.Level(JsonSyntax.Read(_0, ref reader, options));
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }
    "#);
    let actual = emit!(Color as CSharp with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(ColorJsonConverter))]
    public enum Color {
        Color,
        Red
    }

    public sealed class ColorJsonConverter : JsonConverter<Color> {
        private static readonly JsonEnum _enum = new("Color");

        public override bool HandleNull => true;

        public override Color Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, Color value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case Color.Color:
                    _enum.WriteVariant(writer, "Color");
                    break;
                case Color.Red:
                    _enum.WriteVariant(writer, "Red");
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        public override Color ReadAsPropertyName(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            var variant = reader.GetString()!;
            switch (variant)
            {
                case "Color":
                    return Color.Color;
                case "Red":
                    return Color.Red;
                default:
                    throw _enum.Unknown(variant);
            }
        }

        public override void WriteAsPropertyName(Utf8JsonWriter writer, Color value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case Color.Color:
                    writer.WritePropertyName("Color");
                    break;
                case Color.Red:
                    writer.WritePropertyName("Red");
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static Color _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "Color":
                    _enum.Unit(hasPayload, ref reader, "Color");
                    return Color.Color;
                case "Red":
                    _enum.Unit(hasPayload, ref reader, "Red");
                    return Color.Red;
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }
    "#);
}

/// C# reads LINE SEPARATOR (U+2028) and PARAGRAPH SEPARATOR (U+2029) as new
/// lines, so a wire name that holds one is written with a Unicode escape
/// (#290). Without the escape, the string literal does not build (CS1010).
/// A `rename` can hold these characters only as raw characters in the
/// source, so the test puts them in the registry.
#[test]
fn wire_names_with_line_and_paragraph_separators_are_escaped() {
    use crate::generation::{CodeGeneratorConfig, Container, indent::IndentedWriter, plugin_items};
    use crate::reflection::format::{ContainerFormat, EnumFormat, QualifiedTypeName};

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Mark {
        End,
    }

    #[derive(Facet)]
    struct Text {
        line: u8,
        mark: Mark,
    }

    let mut registry = crate::reflect!(Text).unwrap();
    let Some(ContainerFormat::Struct(fields, _)) =
        registry.get_mut(&QualifiedTypeName::root("Text".to_string()))
    else {
        panic!("expected the struct `Text`");
    };
    fields[0].name = "a\u{2028}b".to_string();
    let Some(ContainerFormat::Enum(EnumFormat { variants, .. })) =
        registry.get_mut(&QualifiedTypeName::root("Mark".to_string()))
    else {
        panic!("expected the enum `Mark`");
    };
    variants.get_mut(&0).unwrap().name = "End\u{2029}".to_string();

    let mut cfg = CodeGeneratorConfig::new("test".to_string());
    cfg.update_from(&registry);
    let lang = CSharp::new(&cfg, &registry).with_plugin(Arc::new(JsonPlugin));
    let mut out = Vec::new();
    let mut w = IndentedWriter::new(&mut out, cfg.indent());
    let items = plugin_items::type_items(&lang, &registry).unwrap();
    for container in registry.iter().map(Container::from) {
        writeln!(&mut w).unwrap();
        plugin_items::write_type(&mut w, &container, &lang, &items).unwrap();
    }
    let actual = String::from_utf8(out).unwrap();
    assert!(
        !actual.contains(['\u{2028}', '\u{2029}']),
        "no raw separator: {actual}"
    );
    insta::assert_snapshot!(actual, @r#"

    [JsonConverter(typeof(MarkJsonConverter))]
    public enum Mark {
        End
    }

    public sealed class MarkJsonConverter : JsonConverter<Mark> {
        private static readonly JsonEnum _enum = new("Mark");

        public override bool HandleNull => true;

        public override Mark Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            return _enum.Read(ref reader, options, _readVariant);
        }

        public override void Write(Utf8JsonWriter writer, Mark value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case Mark.End:
                    _enum.WriteVariant(writer, "End\u2029");
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        public override Mark ReadAsPropertyName(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            var variant = reader.GetString()!;
            switch (variant)
            {
                case "End\u2029":
                    return Mark.End;
                default:
                    throw _enum.Unknown(variant);
            }
        }

        public override void WriteAsPropertyName(Utf8JsonWriter writer, Mark value, JsonSerializerOptions options)
        {
            switch (value)
            {
                case Mark.End:
                    writer.WritePropertyName("End\u2029");
                    break;
                default:
                    throw new global::System.ArgumentOutOfRangeException(nameof(value));
            }
        }

        private static Mark _readVariant(string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options)
        {
            switch (variant)
            {
                case "End\u2029":
                    _enum.Unit(hasPayload, ref reader, "End\u2029");
                    return Mark.End;
                default:
                    throw _enum.Unknown(variant);
            }
        }
    }

    [JsonConverter(typeof(TextJsonConverter))]
    public partial class Text : ObservableObject {
        [JsonPropertyName("a\u2028b")]
        [ObservableProperty]
        public required partial byte AB { get; set; }
        [JsonPropertyName("mark")]
        [ObservableProperty]
        public required partial Mark Mark { get; set; }

        public string JsonSerialize()
        {
            return JsonSerde.Serialize(this);
        }

        public static Text JsonDeserialize(string input)
        {
            return JsonSerde.Deserialize<Text>(input);
        }
    }

    public sealed class TextJsonConverter : JsonConverter<Text> {
        private static readonly JsonConverter<byte> _0 = JsonConverters.U8;
        private static readonly JsonConverter<Mark> _1 = JsonConverters.Of<Mark>();

        public override bool HandleNull => true;

        public override Text Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "Text");
            byte f0 = default!;
            var has0 = false;
            Mark f1 = default!;
            var has1 = false;
            while (JsonSyntax.NextField(ref reader, out var key))
            {
                switch (key)
                {
                    case "a\u2028b":
                        f0 = JsonSyntax.Read(_0, ref reader, options);
                        has0 = true;
                        break;
                    case "mark":
                        f1 = JsonSyntax.Read(_1, ref reader, options);
                        has1 = true;
                        break;
                    default:
                        reader.Skip();
                        break;
                }
            }
            return new Text
            {
                AB = JsonSyntax.Required(has0, f0, "a\u2028b", "Text"),
                Mark = JsonSyntax.Required(has1, f1, "mark", "Text"),
            };
        }

        public override void Write(Utf8JsonWriter writer, Text value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            JsonSyntax.WriteField(writer, "a\u2028b", _0, value.AB, options);
            JsonSyntax.WriteField(writer, "mark", _1, value.Mark, options);
            writer.WriteEndObject();
        }
    }
    "#);
}
