// The JSON converters for the Rust formats.
//
// Each type generated with the `JsonPlugin` of `facet_generate` names a generated
// `JsonConverter`, which writes the type in the shape that `serde_json` gives the
// same Rust type. A generated converter has a converter from this class for each
// of its fields, composed as the format of the field is, for example
// `JsonConverters.List(JsonConverters.Option(JsonConverters.U32))`.

using System;
using System.Buffers;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.Json.Serialization.Metadata;

namespace Facet.Runtime.Json;

/// <summary>
/// The converter for each Rust format. A format that holds other formats has a
/// function that makes its converter from their converters.
/// </summary>
public static class JsonConverters
{
    public static readonly JsonConverter<Facet.Runtime.Serde.Unit> Unit = new UnitConverter();
    public static readonly JsonConverter<bool> Bool = new BoolConverter();
    public static JsonConverter<sbyte> I8 => JsonMetadataServices.SByteConverter;
    public static JsonConverter<short> I16 => JsonMetadataServices.Int16Converter;
    public static JsonConverter<int> I32 => JsonMetadataServices.Int32Converter;
    public static JsonConverter<long> I64 => JsonMetadataServices.Int64Converter;
    public static readonly JsonConverter<Int128> I128 = new Int128Converter();
    public static JsonConverter<byte> U8 => JsonMetadataServices.ByteConverter;
    public static JsonConverter<ushort> U16 => JsonMetadataServices.UInt16Converter;
    public static JsonConverter<uint> U32 => JsonMetadataServices.UInt32Converter;
    public static JsonConverter<ulong> U64 => JsonMetadataServices.UInt64Converter;
    public static readonly JsonConverter<UInt128> U128 = new UInt128Converter();
    public static readonly JsonConverter<float> F32 = new SingleConverter();
    public static readonly JsonConverter<double> F64 = new DoubleConverter();
    public static JsonConverter<char> Char => JsonMetadataServices.CharConverter;
    public static readonly JsonConverter<string> Str = new StringConverter();
    public static readonly JsonConverter<byte[]> Bytes = new BytesConverter();
    public static JsonConverter<Guid> Uuid => JsonMetadataServices.GuidConverter;

    /// <summary>The converter the options give <typeparamref name="T"/>: a generated type's own.</summary>
    public static JsonConverter<T> Of<T>() => TypeConverter<T>.Instance;

    public static JsonConverter<T?> Option<T>(JsonConverter<T> inner) where T : struct =>
        new OptionConverter<T>(inner);

    public static JsonConverter<T?> OptionRef<T>(JsonConverter<T> inner) where T : class =>
        new OptionRefConverter<T>(inner);

    public static JsonConverter<ObservableCollection<T>> List<T>(JsonConverter<T> element) =>
        new ListConverter<T>(element);

    /// <summary>
    /// A set. The set that it reads uses <paramref name="comparer"/>, or the
    /// default comparer when it is null.
    /// </summary>
    public static JsonConverter<HashSet<T>> Set<T>(JsonConverter<T> element, IEqualityComparer<T>? comparer = null) =>
        new SetConverter<T>(element, comparer);

    public static JsonConverter<T[]> Array<T>(JsonConverter<T> element, int size) =>
        new ArrayConverter<T>(element, size);

    /// <summary>
    /// A map. The dictionary that it reads uses <paramref name="comparer"/>
    /// for its keys, or the default comparer when it is null.
    /// </summary>
    public static JsonConverter<Dictionary<K, V>> Map<K, V>(
        JsonConverter<K> key, JsonConverter<V> value, IEqualityComparer<K>? comparer = null)
        where K : notnull =>
        new MapConverter<K, V>(key, value, comparer);

    // A one-element tuple is declared as its element, but `serde_json` writes
    // it as a one-element array.
    public static JsonConverter<T1> Tuple<T1>(JsonConverter<T1> c1) =>
        new TupleConverter<T1>(
            1,
            (w, v, o) => c1.Write(w, v, o),
            (ref Utf8JsonReader r, JsonSerializerOptions o) => JsonSyntax.Element(c1, ref r, o, "a 1-tuple"));

    public static JsonConverter<(T1, T2)> Tuple<T1, T2>(JsonConverter<T1> c1, JsonConverter<T2> c2) =>
        new TupleConverter<(T1, T2)>(
            2,
            (w, v, o) => { c1.Write(w, v.Item1, o); c2.Write(w, v.Item2, o); },
            (ref Utf8JsonReader r, JsonSerializerOptions o) =>
                (JsonSyntax.Element(c1, ref r, o, "a 2-tuple"), JsonSyntax.Element(c2, ref r, o, "a 2-tuple")));

    public static JsonConverter<(T1, T2, T3)> Tuple<T1, T2, T3>(
        JsonConverter<T1> c1, JsonConverter<T2> c2, JsonConverter<T3> c3) =>
        new TupleConverter<(T1, T2, T3)>(
            3,
            (w, v, o) => { c1.Write(w, v.Item1, o); c2.Write(w, v.Item2, o); c3.Write(w, v.Item3, o); },
            (ref Utf8JsonReader r, JsonSerializerOptions o) =>
                (JsonSyntax.Element(c1, ref r, o, "a 3-tuple"), JsonSyntax.Element(c2, ref r, o, "a 3-tuple"),
                 JsonSyntax.Element(c3, ref r, o, "a 3-tuple")));

    public static JsonConverter<(T1, T2, T3, T4)> Tuple<T1, T2, T3, T4>(
        JsonConverter<T1> c1, JsonConverter<T2> c2, JsonConverter<T3> c3, JsonConverter<T4> c4) =>
        new TupleConverter<(T1, T2, T3, T4)>(
            4,
            (w, v, o) =>
            {
                c1.Write(w, v.Item1, o); c2.Write(w, v.Item2, o); c3.Write(w, v.Item3, o);
                c4.Write(w, v.Item4, o);
            },
            (ref Utf8JsonReader r, JsonSerializerOptions o) =>
                (JsonSyntax.Element(c1, ref r, o, "a 4-tuple"), JsonSyntax.Element(c2, ref r, o, "a 4-tuple"),
                 JsonSyntax.Element(c3, ref r, o, "a 4-tuple"), JsonSyntax.Element(c4, ref r, o, "a 4-tuple")));

    public static JsonConverter<(T1, T2, T3, T4, T5)> Tuple<T1, T2, T3, T4, T5>(
        JsonConverter<T1> c1, JsonConverter<T2> c2, JsonConverter<T3> c3, JsonConverter<T4> c4,
        JsonConverter<T5> c5) =>
        new TupleConverter<(T1, T2, T3, T4, T5)>(
            5,
            (w, v, o) =>
            {
                c1.Write(w, v.Item1, o); c2.Write(w, v.Item2, o); c3.Write(w, v.Item3, o);
                c4.Write(w, v.Item4, o); c5.Write(w, v.Item5, o);
            },
            (ref Utf8JsonReader r, JsonSerializerOptions o) =>
                (JsonSyntax.Element(c1, ref r, o, "a 5-tuple"), JsonSyntax.Element(c2, ref r, o, "a 5-tuple"),
                 JsonSyntax.Element(c3, ref r, o, "a 5-tuple"), JsonSyntax.Element(c4, ref r, o, "a 5-tuple"),
                 JsonSyntax.Element(c5, ref r, o, "a 5-tuple")));

    public static JsonConverter<(T1, T2, T3, T4, T5, T6)> Tuple<T1, T2, T3, T4, T5, T6>(
        JsonConverter<T1> c1, JsonConverter<T2> c2, JsonConverter<T3> c3, JsonConverter<T4> c4,
        JsonConverter<T5> c5, JsonConverter<T6> c6) =>
        new TupleConverter<(T1, T2, T3, T4, T5, T6)>(
            6,
            (w, v, o) =>
            {
                c1.Write(w, v.Item1, o); c2.Write(w, v.Item2, o); c3.Write(w, v.Item3, o);
                c4.Write(w, v.Item4, o); c5.Write(w, v.Item5, o); c6.Write(w, v.Item6, o);
            },
            (ref Utf8JsonReader r, JsonSerializerOptions o) =>
                (JsonSyntax.Element(c1, ref r, o, "a 6-tuple"), JsonSyntax.Element(c2, ref r, o, "a 6-tuple"),
                 JsonSyntax.Element(c3, ref r, o, "a 6-tuple"), JsonSyntax.Element(c4, ref r, o, "a 6-tuple"),
                 JsonSyntax.Element(c5, ref r, o, "a 6-tuple"), JsonSyntax.Element(c6, ref r, o, "a 6-tuple")));

    public static JsonConverter<(T1, T2, T3, T4, T5, T6, T7)> Tuple<T1, T2, T3, T4, T5, T6, T7>(
        JsonConverter<T1> c1, JsonConverter<T2> c2, JsonConverter<T3> c3, JsonConverter<T4> c4,
        JsonConverter<T5> c5, JsonConverter<T6> c6, JsonConverter<T7> c7) =>
        new TupleConverter<(T1, T2, T3, T4, T5, T6, T7)>(
            7,
            (w, v, o) =>
            {
                c1.Write(w, v.Item1, o); c2.Write(w, v.Item2, o); c3.Write(w, v.Item3, o);
                c4.Write(w, v.Item4, o); c5.Write(w, v.Item5, o); c6.Write(w, v.Item6, o);
                c7.Write(w, v.Item7, o);
            },
            (ref Utf8JsonReader r, JsonSerializerOptions o) =>
                (JsonSyntax.Element(c1, ref r, o, "a 7-tuple"), JsonSyntax.Element(c2, ref r, o, "a 7-tuple"),
                 JsonSyntax.Element(c3, ref r, o, "a 7-tuple"), JsonSyntax.Element(c4, ref r, o, "a 7-tuple"),
                 JsonSyntax.Element(c5, ref r, o, "a 7-tuple"), JsonSyntax.Element(c6, ref r, o, "a 7-tuple"),
                 JsonSyntax.Element(c7, ref r, o, "a 7-tuple")));

    // Past seven elements, a `ValueTuple` holds the rest in a nested `TRest`,
    // which the tuple syntax hides: its elements are still `Item8` onwards, and
    // Rust writes them all in one flat array, up to the twelve facet reflects.
    public static JsonConverter<(T1, T2, T3, T4, T5, T6, T7, T8)> Tuple<T1, T2, T3, T4, T5, T6, T7, T8>(
        JsonConverter<T1> c1, JsonConverter<T2> c2, JsonConverter<T3> c3, JsonConverter<T4> c4,
        JsonConverter<T5> c5, JsonConverter<T6> c6, JsonConverter<T7> c7, JsonConverter<T8> c8) =>
        new TupleConverter<(T1, T2, T3, T4, T5, T6, T7, T8)>(
            8,
            (w, v, o) =>
            {
                c1.Write(w, v.Item1, o); c2.Write(w, v.Item2, o); c3.Write(w, v.Item3, o);
                c4.Write(w, v.Item4, o); c5.Write(w, v.Item5, o); c6.Write(w, v.Item6, o);
                c7.Write(w, v.Item7, o); c8.Write(w, v.Item8, o);
            },
            (ref Utf8JsonReader r, JsonSerializerOptions o) =>
                (JsonSyntax.Element(c1, ref r, o, "an 8-tuple"), JsonSyntax.Element(c2, ref r, o, "an 8-tuple"),
                 JsonSyntax.Element(c3, ref r, o, "an 8-tuple"), JsonSyntax.Element(c4, ref r, o, "an 8-tuple"),
                 JsonSyntax.Element(c5, ref r, o, "an 8-tuple"), JsonSyntax.Element(c6, ref r, o, "an 8-tuple"),
                 JsonSyntax.Element(c7, ref r, o, "an 8-tuple"), JsonSyntax.Element(c8, ref r, o, "an 8-tuple")));

    public static JsonConverter<(T1, T2, T3, T4, T5, T6, T7, T8, T9)> Tuple<T1, T2, T3, T4, T5, T6, T7, T8, T9>(
        JsonConverter<T1> c1, JsonConverter<T2> c2, JsonConverter<T3> c3, JsonConverter<T4> c4,
        JsonConverter<T5> c5, JsonConverter<T6> c6, JsonConverter<T7> c7, JsonConverter<T8> c8,
        JsonConverter<T9> c9) =>
        new TupleConverter<(T1, T2, T3, T4, T5, T6, T7, T8, T9)>(
            9,
            (w, v, o) =>
            {
                c1.Write(w, v.Item1, o); c2.Write(w, v.Item2, o); c3.Write(w, v.Item3, o);
                c4.Write(w, v.Item4, o); c5.Write(w, v.Item5, o); c6.Write(w, v.Item6, o);
                c7.Write(w, v.Item7, o); c8.Write(w, v.Item8, o); c9.Write(w, v.Item9, o);
            },
            (ref Utf8JsonReader r, JsonSerializerOptions o) =>
                (JsonSyntax.Element(c1, ref r, o, "a 9-tuple"), JsonSyntax.Element(c2, ref r, o, "a 9-tuple"),
                 JsonSyntax.Element(c3, ref r, o, "a 9-tuple"), JsonSyntax.Element(c4, ref r, o, "a 9-tuple"),
                 JsonSyntax.Element(c5, ref r, o, "a 9-tuple"), JsonSyntax.Element(c6, ref r, o, "a 9-tuple"),
                 JsonSyntax.Element(c7, ref r, o, "a 9-tuple"), JsonSyntax.Element(c8, ref r, o, "a 9-tuple"),
                 JsonSyntax.Element(c9, ref r, o, "a 9-tuple")));

    public static JsonConverter<(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10)> Tuple<T1, T2, T3, T4, T5, T6, T7, T8, T9, T10>(
        JsonConverter<T1> c1, JsonConverter<T2> c2, JsonConverter<T3> c3, JsonConverter<T4> c4,
        JsonConverter<T5> c5, JsonConverter<T6> c6, JsonConverter<T7> c7, JsonConverter<T8> c8,
        JsonConverter<T9> c9, JsonConverter<T10> c10) =>
        new TupleConverter<(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10)>(
            10,
            (w, v, o) =>
            {
                c1.Write(w, v.Item1, o); c2.Write(w, v.Item2, o); c3.Write(w, v.Item3, o);
                c4.Write(w, v.Item4, o); c5.Write(w, v.Item5, o); c6.Write(w, v.Item6, o);
                c7.Write(w, v.Item7, o); c8.Write(w, v.Item8, o); c9.Write(w, v.Item9, o);
                c10.Write(w, v.Item10, o);
            },
            (ref Utf8JsonReader r, JsonSerializerOptions o) =>
                (JsonSyntax.Element(c1, ref r, o, "a 10-tuple"), JsonSyntax.Element(c2, ref r, o, "a 10-tuple"),
                 JsonSyntax.Element(c3, ref r, o, "a 10-tuple"), JsonSyntax.Element(c4, ref r, o, "a 10-tuple"),
                 JsonSyntax.Element(c5, ref r, o, "a 10-tuple"), JsonSyntax.Element(c6, ref r, o, "a 10-tuple"),
                 JsonSyntax.Element(c7, ref r, o, "a 10-tuple"), JsonSyntax.Element(c8, ref r, o, "a 10-tuple"),
                 JsonSyntax.Element(c9, ref r, o, "a 10-tuple"), JsonSyntax.Element(c10, ref r, o, "a 10-tuple")));

    public static JsonConverter<(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11)> Tuple<T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11>(
        JsonConverter<T1> c1, JsonConverter<T2> c2, JsonConverter<T3> c3, JsonConverter<T4> c4,
        JsonConverter<T5> c5, JsonConverter<T6> c6, JsonConverter<T7> c7, JsonConverter<T8> c8,
        JsonConverter<T9> c9, JsonConverter<T10> c10, JsonConverter<T11> c11) =>
        new TupleConverter<(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11)>(
            11,
            (w, v, o) =>
            {
                c1.Write(w, v.Item1, o); c2.Write(w, v.Item2, o); c3.Write(w, v.Item3, o);
                c4.Write(w, v.Item4, o); c5.Write(w, v.Item5, o); c6.Write(w, v.Item6, o);
                c7.Write(w, v.Item7, o); c8.Write(w, v.Item8, o); c9.Write(w, v.Item9, o);
                c10.Write(w, v.Item10, o); c11.Write(w, v.Item11, o);
            },
            (ref Utf8JsonReader r, JsonSerializerOptions o) =>
                (JsonSyntax.Element(c1, ref r, o, "an 11-tuple"), JsonSyntax.Element(c2, ref r, o, "an 11-tuple"),
                 JsonSyntax.Element(c3, ref r, o, "an 11-tuple"), JsonSyntax.Element(c4, ref r, o, "an 11-tuple"),
                 JsonSyntax.Element(c5, ref r, o, "an 11-tuple"), JsonSyntax.Element(c6, ref r, o, "an 11-tuple"),
                 JsonSyntax.Element(c7, ref r, o, "an 11-tuple"), JsonSyntax.Element(c8, ref r, o, "an 11-tuple"),
                 JsonSyntax.Element(c9, ref r, o, "an 11-tuple"), JsonSyntax.Element(c10, ref r, o, "an 11-tuple"),
                 JsonSyntax.Element(c11, ref r, o, "an 11-tuple")));

    public static JsonConverter<(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12)> Tuple<T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12>(
        JsonConverter<T1> c1, JsonConverter<T2> c2, JsonConverter<T3> c3, JsonConverter<T4> c4,
        JsonConverter<T5> c5, JsonConverter<T6> c6, JsonConverter<T7> c7, JsonConverter<T8> c8,
        JsonConverter<T9> c9, JsonConverter<T10> c10, JsonConverter<T11> c11, JsonConverter<T12> c12) =>
        new TupleConverter<(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12)>(
            12,
            (w, v, o) =>
            {
                c1.Write(w, v.Item1, o); c2.Write(w, v.Item2, o); c3.Write(w, v.Item3, o);
                c4.Write(w, v.Item4, o); c5.Write(w, v.Item5, o); c6.Write(w, v.Item6, o);
                c7.Write(w, v.Item7, o); c8.Write(w, v.Item8, o); c9.Write(w, v.Item9, o);
                c10.Write(w, v.Item10, o); c11.Write(w, v.Item11, o); c12.Write(w, v.Item12, o);
            },
            (ref Utf8JsonReader r, JsonSerializerOptions o) =>
                (JsonSyntax.Element(c1, ref r, o, "a 12-tuple"), JsonSyntax.Element(c2, ref r, o, "a 12-tuple"),
                 JsonSyntax.Element(c3, ref r, o, "a 12-tuple"), JsonSyntax.Element(c4, ref r, o, "a 12-tuple"),
                 JsonSyntax.Element(c5, ref r, o, "a 12-tuple"), JsonSyntax.Element(c6, ref r, o, "a 12-tuple"),
                 JsonSyntax.Element(c7, ref r, o, "a 12-tuple"), JsonSyntax.Element(c8, ref r, o, "a 12-tuple"),
                 JsonSyntax.Element(c9, ref r, o, "a 12-tuple"), JsonSyntax.Element(c10, ref r, o, "a 12-tuple"),
                 JsonSyntax.Element(c11, ref r, o, "a 12-tuple"), JsonSyntax.Element(c12, ref r, o, "a 12-tuple")));

    // -----------------------------------------------------------------------
    // The converter classes
    // -----------------------------------------------------------------------

    private sealed class TypeConverter<T> : JsonConverter<T>
    {
        public static readonly TypeConverter<T> Instance = new();

        public override bool HandleNull => true;

        private static JsonConverter<T> Resolve(JsonSerializerOptions options) =>
            options.GetConverter(typeof(T)) as JsonConverter<T>
                ?? throw new JsonException($"No JSON converter for {typeof(T)}");

        public override T Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            Resolve(options).Read(ref reader, typeof(T), options)!;

        public override void Write(Utf8JsonWriter writer, T value, JsonSerializerOptions options) =>
            Resolve(options).Write(writer, value, options);

        public override T ReadAsPropertyName(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            Resolve(options).ReadAsPropertyName(ref reader, typeof(T), options);

        public override void WriteAsPropertyName(Utf8JsonWriter writer, T value, JsonSerializerOptions options) =>
            Resolve(options).WriteAsPropertyName(writer, value!, options);
    }

    private sealed class UnitConverter : JsonConverter<Facet.Runtime.Serde.Unit>
    {
        public override Facet.Runtime.Serde.Unit Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            reader.TokenType == JsonTokenType.Null
                ? default
                : throw JsonSyntax.Expected("null", "()", ref reader);

        public override void Write(Utf8JsonWriter writer, Facet.Runtime.Serde.Unit value, JsonSerializerOptions options) =>
            writer.WriteNullValue();
    }

    private sealed class BoolConverter : JsonConverter<bool>
    {
        public override bool Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            reader.GetBoolean();

        public override void Write(Utf8JsonWriter writer, bool value, JsonSerializerOptions options) =>
            writer.WriteBooleanValue(value);

        public override bool ReadAsPropertyName(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            reader.GetString() switch
            {
                "true" => true,
                "false" => false,
                var key => throw new JsonException($"Expected `true` or `false` for a bool key, found `{key}`"),
            };

        public override void WriteAsPropertyName(Utf8JsonWriter writer, bool value, JsonSerializerOptions options) =>
            writer.WritePropertyName(value ? "true" : "false");
    }

    private sealed class StringConverter : JsonConverter<string>
    {
        public override bool HandleNull => true;

        public override string Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            reader.TokenType == JsonTokenType.String
                ? reader.GetString()!
                : throw JsonSyntax.Expected("a string", "String", ref reader);

        public override void Write(Utf8JsonWriter writer, string value, JsonSerializerOptions options) =>
            writer.WriteStringValue(value);

        public override string ReadAsPropertyName(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            reader.GetString()!;

        public override void WriteAsPropertyName(Utf8JsonWriter writer, string value, JsonSerializerOptions options) =>
            writer.WritePropertyName(value);
    }

    /// <summary>Writes a float as <c>serde_json</c> does: always with a fraction or an exponent, and <c>null</c> when it is not finite.</summary>
    private static class Floats
    {
        public static string Format(string text) =>
            text.AsSpan().IndexOfAny('.', 'E') >= 0 ? text : text + ".0";

        public static double Parse(string key) =>
            double.Parse(key, NumberStyles.Float, CultureInfo.InvariantCulture);
    }

    private sealed class DoubleConverter : JsonConverter<double>
    {
        public override double Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            reader.GetDouble();

        public override void Write(Utf8JsonWriter writer, double value, JsonSerializerOptions options)
        {
            if (double.IsFinite(value))
            {
                writer.WriteRawValue(Floats.Format(value.ToString("R", CultureInfo.InvariantCulture)));
            }
            else
            {
                writer.WriteNullValue();
            }
        }

        public override double ReadAsPropertyName(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            Floats.Parse(reader.GetString()!);

        public override void WriteAsPropertyName(Utf8JsonWriter writer, double value, JsonSerializerOptions options) =>
            writer.WritePropertyName(Floats.Format(value.ToString("R", CultureInfo.InvariantCulture)));
    }

    private sealed class SingleConverter : JsonConverter<float>
    {
        public override float Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            reader.GetSingle();

        public override void Write(Utf8JsonWriter writer, float value, JsonSerializerOptions options)
        {
            if (float.IsFinite(value))
            {
                writer.WriteRawValue(Floats.Format(value.ToString("R", CultureInfo.InvariantCulture)));
            }
            else
            {
                writer.WriteNullValue();
            }
        }

        public override float ReadAsPropertyName(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            (float)Floats.Parse(reader.GetString()!);

        public override void WriteAsPropertyName(Utf8JsonWriter writer, float value, JsonSerializerOptions options) =>
            writer.WritePropertyName(Floats.Format(value.ToString("R", CultureInfo.InvariantCulture)));
    }

    /// <summary>Reads the digits of an integer too large for the reader's own accessors.</summary>
    private static class BigIntegers
    {
        public static string Digits(ref Utf8JsonReader reader, string type)
        {
            if (reader.TokenType != JsonTokenType.Number)
            {
                throw JsonSyntax.Expected("a number", type, ref reader);
            }
            return reader.HasValueSequence
                ? Encoding.UTF8.GetString(reader.ValueSequence.ToArray())
                : Encoding.UTF8.GetString(reader.ValueSpan);
        }
    }

    private sealed class Int128Converter : JsonConverter<Int128>
    {
        public override Int128 Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            Int128.Parse(BigIntegers.Digits(ref reader, "i128"), NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture);

        public override void Write(Utf8JsonWriter writer, Int128 value, JsonSerializerOptions options) =>
            writer.WriteRawValue(value.ToString(CultureInfo.InvariantCulture));

        public override Int128 ReadAsPropertyName(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            Int128.Parse(reader.GetString()!, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture);

        public override void WriteAsPropertyName(Utf8JsonWriter writer, Int128 value, JsonSerializerOptions options) =>
            writer.WritePropertyName(value.ToString(CultureInfo.InvariantCulture));
    }

    private sealed class UInt128Converter : JsonConverter<UInt128>
    {
        public override UInt128 Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            UInt128.Parse(BigIntegers.Digits(ref reader, "u128"), NumberStyles.None, CultureInfo.InvariantCulture);

        public override void Write(Utf8JsonWriter writer, UInt128 value, JsonSerializerOptions options) =>
            writer.WriteRawValue(value.ToString(CultureInfo.InvariantCulture));

        public override UInt128 ReadAsPropertyName(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            UInt128.Parse(reader.GetString()!, NumberStyles.None, CultureInfo.InvariantCulture);

        public override void WriteAsPropertyName(Utf8JsonWriter writer, UInt128 value, JsonSerializerOptions options) =>
            writer.WritePropertyName(value.ToString(CultureInfo.InvariantCulture));
    }

    /// <summary>Bytes, which Rust writes as an array of numbers from 0 to 255.</summary>
    private sealed class BytesConverter : JsonConverter<byte[]>
    {
        public override bool HandleNull => true;

        public override byte[] Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartArray(ref reader, "bytes");
            var bytes = new List<byte>();
            for (JsonSyntax.Next(ref reader); reader.TokenType != JsonTokenType.EndArray; JsonSyntax.Next(ref reader))
            {
                bytes.Add(reader.GetByte());
            }
            return bytes.ToArray();
        }

        public override void Write(Utf8JsonWriter writer, byte[] value, JsonSerializerOptions options)
        {
            writer.WriteStartArray();
            foreach (var b in value)
            {
                writer.WriteNumberValue(b);
            }
            writer.WriteEndArray();
        }
    }

    private sealed class OptionConverter<T>(JsonConverter<T> inner) : JsonConverter<T?> where T : struct
    {
        public override bool HandleNull => true;

        public override T? Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            reader.TokenType == JsonTokenType.Null ? null : inner.Read(ref reader, typeof(T), options);

        public override void Write(Utf8JsonWriter writer, T? value, JsonSerializerOptions options)
        {
            if (value is { } some)
            {
                inner.Write(writer, some, options);
            }
            else
            {
                writer.WriteNullValue();
            }
        }

        public override T? ReadAsPropertyName(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            JsonSyntax.ReadOptionKey(inner, ref reader, options);

        public override void WriteAsPropertyName(Utf8JsonWriter writer, T? value, JsonSerializerOptions options) =>
            inner.WriteAsPropertyName(writer, value ?? throw JsonSyntax.KeyMustBeAString(), options);
    }

    private sealed class OptionRefConverter<T>(JsonConverter<T> inner) : JsonConverter<T?> where T : class
    {
        public override bool HandleNull => true;

        public override T? Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            reader.TokenType == JsonTokenType.Null ? null : inner.Read(ref reader, typeof(T), options);

        public override void Write(Utf8JsonWriter writer, T? value, JsonSerializerOptions options)
        {
            if (value is null)
            {
                writer.WriteNullValue();
            }
            else
            {
                inner.Write(writer, value, options);
            }
        }

        public override T? ReadAsPropertyName(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            JsonSyntax.ReadOptionKey(inner, ref reader, options);

        public override void WriteAsPropertyName(Utf8JsonWriter writer, T? value, JsonSerializerOptions options) =>
            inner.WriteAsPropertyName(writer, value ?? throw JsonSyntax.KeyMustBeAString(), options);
    }

    private abstract class SequenceConverter<C, T>(JsonConverter<T> element) : JsonConverter<C>
        where C : IEnumerable<T>
    {
        public override bool HandleNull => true;

        protected abstract C Create(List<T> items);

        public override C Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartArray(ref reader, "a sequence");
            var items = new List<T>();
            for (JsonSyntax.Next(ref reader); reader.TokenType != JsonTokenType.EndArray; JsonSyntax.Next(ref reader))
            {
                items.Add(element.Read(ref reader, typeof(T), options)!);
            }
            return Create(items);
        }

        public override void Write(Utf8JsonWriter writer, C value, JsonSerializerOptions options)
        {
            writer.WriteStartArray();
            foreach (var item in value)
            {
                element.Write(writer, item, options);
            }
            writer.WriteEndArray();
        }
    }

    private sealed class ListConverter<T>(JsonConverter<T> element)
        : SequenceConverter<ObservableCollection<T>, T>(element)
    {
        protected override ObservableCollection<T> Create(List<T> items) => new(items);
    }

    private sealed class SetConverter<T>(JsonConverter<T> element, IEqualityComparer<T>? comparer)
        : SequenceConverter<HashSet<T>, T>(element)
    {
        protected override HashSet<T> Create(List<T> items) => new(items, comparer);
    }

    private sealed class ArrayConverter<T>(JsonConverter<T> element, int size) : SequenceConverter<T[], T>(element)
    {
        protected override T[] Create(List<T> items) =>
            items.Count == size
                ? items.ToArray()
                : throw new JsonException($"Expected {size} elements for an array, found {items.Count}");
    }

    /// <summary>A map, which Rust writes as an object, with its keys written as strings.</summary>
    private sealed class MapConverter<K, V>(JsonConverter<K> key, JsonConverter<V> value, IEqualityComparer<K>? comparer)
        : JsonConverter<Dictionary<K, V>> where K : notnull
    {
        public override bool HandleNull => true;

        public override Dictionary<K, V> Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
        {
            JsonSyntax.StartObject(ref reader, "a map");
            var map = new Dictionary<K, V>(comparer);
            for (JsonSyntax.Next(ref reader); reader.TokenType != JsonTokenType.EndObject; JsonSyntax.Next(ref reader))
            {
                var k = key.ReadAsPropertyName(ref reader, typeof(K), options);
                JsonSyntax.Next(ref reader);
                map[k] = value.Read(ref reader, typeof(V), options)!;
            }
            return map;
        }

        public override void Write(Utf8JsonWriter writer, Dictionary<K, V> map, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            foreach (var entry in map)
            {
                key.WriteAsPropertyName(writer, entry.Key, options);
                value.Write(writer, entry.Value, options);
            }
            writer.WriteEndObject();
        }
    }

    private delegate T TupleReader<T>(ref Utf8JsonReader reader, JsonSerializerOptions options);

    /// <summary>A tuple, which Rust writes as an array.</summary>
    private sealed class TupleConverter<T>(
        int size, Action<Utf8JsonWriter, T, JsonSerializerOptions> write, TupleReader<T> read) : JsonConverter<T>
    {
        public override T Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
        {
            var type = size is 8 or 11 ? $"an {size}-tuple" : $"a {size}-tuple";
            JsonSyntax.StartArray(ref reader, type);
            var value = read(ref reader, options);
            JsonSyntax.EndArray(ref reader, type);
            return value;
        }

        public override void Write(Utf8JsonWriter writer, T value, JsonSerializerOptions options)
        {
            writer.WriteStartArray();
            write(writer, value, options);
            writer.WriteEndArray();
        }
    }
}
