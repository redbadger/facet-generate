using System;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Facet.Runtime.Json;

/// <summary>
/// Reads and writes the structure of JSON: the start and the end of an object or
/// an array, and each field, element and map key. A converter reads and writes
/// the values.
/// </summary>
public static class JsonSyntax
{
    /// <summary>The value at the reader, read with <paramref name="converter"/>.</summary>
    public static T Read<T>(JsonConverter<T> converter, ref Utf8JsonReader reader, JsonSerializerOptions options) =>
        converter.Read(ref reader, typeof(T), options)!;

    /// <summary>The map key at the reader, read with <paramref name="converter"/>.</summary>
    public static T ReadKey<T>(JsonConverter<T> converter, ref Utf8JsonReader reader, JsonSerializerOptions options) =>
        converter.ReadAsPropertyName(ref reader, typeof(T), options);

    /// <summary>
    /// Writes <paramref name="value"/> as a map key with <paramref name="converter"/>.
    /// Rust cannot write a <c>None</c> map key, so a <c>null</c> value throws.
    /// </summary>
    public static void WriteKey<T>(JsonConverter<T> converter, Utf8JsonWriter writer, T value, JsonSerializerOptions options)
    {
        if (value is null)
        {
            throw KeyMustBeAString();
        }
        converter.WriteAsPropertyName(writer, value, options);
    }

    /// <summary>The error of <c>serde_json</c> for a map key that is <c>None</c>.</summary>
    internal static JsonException KeyMustBeAString() => new("key must be a string");

    /// <summary>
    /// The number of options that the map key at the reader has open on this
    /// thread. A key is never <c>None</c>, so an option key always reads its
    /// inner key. If the inner key holds the same option again, such as
    /// <c>struct List(Option&lt;Box&lt;List&gt;&gt;)</c>, the read does not stop.
    /// </summary>
    [ThreadStatic]
    private static int keyDepth;

    /// <summary>
    /// The map key at the reader, read with <paramref name="inner"/> inside an
    /// option. Past the maximum depth of <paramref name="options"/> (64 by
    /// default), this throws a <see cref="JsonException"/>, because the key
    /// type can only recurse. Without this limit, the read would overflow the
    /// stack, which stops the process.
    /// </summary>
    internal static T ReadOptionKey<T>(JsonConverter<T> inner, ref Utf8JsonReader reader, JsonSerializerOptions options)
    {
        var limit = options.MaxDepth == 0 ? 64 : options.MaxDepth;
        if (keyDepth >= limit)
        {
            throw new JsonException(
                $"A map key of {typeof(T)} holds more than {limit} options: the key type can only recurse");
        }
        keyDepth++;
        try
        {
            return inner.ReadAsPropertyName(ref reader, typeof(T), options);
        }
        finally
        {
            keyDepth--;
        }
    }

    /// <summary>Writes the field <paramref name="name"/> of an object.</summary>
    public static void WriteField<T>(
        Utf8JsonWriter writer, string name, JsonConverter<T> converter, T value, JsonSerializerOptions options)
    {
        writer.WritePropertyName(name);
        converter.Write(writer, value, options);
    }

    /// <summary>Checks that the reader is at the start of an object, the value of <paramref name="type"/>.</summary>
    public static void StartObject(ref Utf8JsonReader reader, string type)
    {
        if (reader.TokenType != JsonTokenType.StartObject)
        {
            throw Expected("an object", type, ref reader);
        }
    }

    /// <summary>
    /// Moves to the next field of an object, leaving the reader at its value,
    /// or returns <c>false</c> at the end of the object.
    /// </summary>
    public static bool NextField(ref Utf8JsonReader reader, out string name)
    {
        Next(ref reader);
        if (reader.TokenType == JsonTokenType.EndObject)
        {
            name = "";
            return false;
        }
        name = reader.GetString()!;
        Next(ref reader);
        return true;
    }

    /// <summary>The value of a field that must be present.</summary>
    public static T Required<T>(bool present, T value, string field, string type) =>
        present ? value : throw new JsonException($"Missing field `{field}` of {type}");

    /// <summary>Checks that the reader is at the start of an array, the value of <paramref name="type"/>.</summary>
    public static void StartArray(ref Utf8JsonReader reader, string type)
    {
        if (reader.TokenType != JsonTokenType.StartArray)
        {
            throw Expected("an array", type, ref reader);
        }
    }

    /// <summary>The next element of an array, which must have one.</summary>
    public static T Element<T>(JsonConverter<T> converter, ref Utf8JsonReader reader, JsonSerializerOptions options, string type)
    {
        Next(ref reader);
        if (reader.TokenType == JsonTokenType.EndArray)
        {
            throw new JsonException($"Too few elements for {type}");
        }
        return converter.Read(ref reader, typeof(T), options)!;
    }

    /// <summary>Checks that the array has no more elements.</summary>
    public static void EndArray(ref Utf8JsonReader reader, string type)
    {
        Next(ref reader);
        if (reader.TokenType != JsonTokenType.EndArray)
        {
            throw new JsonException($"Too many elements for {type}");
        }
    }

    /// <summary>
    /// Reads a unit struct: <c>null</c>, or <c>{}</c>, which Rust writes for a
    /// braced struct with no fields.
    /// </summary>
    public static void ReadUnit(ref Utf8JsonReader reader, string type)
    {
        if (reader.TokenType == JsonTokenType.Null)
        {
            return;
        }
        StartObject(ref reader, type);
        Next(ref reader);
        if (reader.TokenType != JsonTokenType.EndObject)
        {
            throw new JsonException($"Expected null or an empty object for {type}");
        }
    }

    internal static void Next(ref Utf8JsonReader reader)
    {
        if (!reader.Read())
        {
            throw new JsonException("Unexpected end of JSON");
        }
    }

    internal static JsonException Expected(string what, string type, ref Utf8JsonReader reader) =>
        new($"Expected {what} for {type}, found {reader.TokenType}");
}
