using System;
using System.Buffers;
using System.Text.Json;

namespace Facet.Runtime.Json;

/// <summary>
/// Reads the variant of an enum and its payload, if the JSON has one, leaving
/// the reader at the payload's last token.
/// </summary>
public delegate T JsonVariantReader<T>(
    string variant, bool hasPayload, ref Utf8JsonReader reader, JsonSerializerOptions options);

/// <summary>
/// The JSON of an enum's variants, tagged as the Rust enum is: externally
/// (serde's default) with neither a tag nor content, internally with
/// <c>tag</c> alone (<c>#[serde(tag = "…")]</c>), and adjacently with both
/// (<c>#[serde(tag = "…", content = "…")]</c>).
/// </summary>
public sealed class JsonEnum(string name, string? tag = null, string? content = null)
{
    /// <summary>Writes the unit variant <paramref name="variant"/>.</summary>
    public void WriteVariant(Utf8JsonWriter writer, string variant)
    {
        if (tag is null)
        {
            writer.WriteStringValue(variant);
            return;
        }
        writer.WriteStartObject();
        writer.WriteString(tag, variant);
        writer.WriteEndObject();
    }

    /// <summary>Writes the variant <paramref name="variant"/>, holding what <paramref name="payload"/> writes.</summary>
    public void WriteVariant(Utf8JsonWriter writer, string variant, Action<Utf8JsonWriter> payload) =>
        WriteVariant(writer, variant, payload, external: false);

    /// <summary>
    /// Writes the variant <paramref name="variant"/>, holding an externally tagged enum that
    /// <paramref name="payload"/> writes. In the object of an internal tag, Rust writes a unit
    /// variant of the payload as <c>"Name": null</c>, not as the string <c>"Name"</c>.
    /// </summary>
    public void WriteExternalVariant(Utf8JsonWriter writer, string variant, Action<Utf8JsonWriter> payload) =>
        WriteVariant(writer, variant, payload, external: true);

    private void WriteVariant(Utf8JsonWriter writer, string variant, Action<Utf8JsonWriter> payload, bool external)
    {
        if (tag is null)
        {
            writer.WriteStartObject();
            writer.WritePropertyName(variant);
            payload(writer);
            writer.WriteEndObject();
            return;
        }
        if (content is not null)
        {
            writer.WriteStartObject();
            writer.WriteString(tag, variant);
            writer.WritePropertyName(content);
            payload(writer);
            writer.WriteEndObject();
            return;
        }

        // Internally tagged: the tag joins the payload's own fields.
        var buffer = new ArrayBufferWriter<byte>();
        using (var inner = new Utf8JsonWriter(buffer))
        {
            payload(inner);
        }
        using var document = JsonDocument.Parse(buffer.WrittenMemory);
        var root = document.RootElement;
        writer.WriteStartObject();
        writer.WriteString(tag, variant);
        switch (root.ValueKind)
        {
            case JsonValueKind.Object:
                foreach (var field in root.EnumerateObject())
                {
                    field.WriteTo(writer);
                }
                break;
            case JsonValueKind.Null:
                break;
            case JsonValueKind.String when external:
                writer.WriteNull(root.GetString()!);
                break;
            default:
                throw new JsonException(
                    $"{name}.{variant} cannot be internally tagged: its payload is not written as an object");
        }
        writer.WriteEndObject();
    }

    /// <summary>Writes the struct variant <paramref name="variant"/>, whose fields <paramref name="fields"/> writes.</summary>
    public void WriteStructVariant(Utf8JsonWriter writer, string variant, Action<Utf8JsonWriter> fields)
    {
        writer.WriteStartObject();
        if (tag is null)
        {
            writer.WritePropertyName(variant);
            writer.WriteStartObject();
            fields(writer);
            writer.WriteEndObject();
        }
        else if (content is not null)
        {
            writer.WriteString(tag, variant);
            writer.WritePropertyName(content);
            writer.WriteStartObject();
            fields(writer);
            writer.WriteEndObject();
        }
        else
        {
            writer.WriteString(tag, variant);
            fields(writer);
        }
        writer.WriteEndObject();
    }

    /// <summary>Reads a variant, calling <paramref name="read"/> with its name and payload.</summary>
    public T Read<T>(ref Utf8JsonReader reader, JsonSerializerOptions options, JsonVariantReader<T> read)
    {
        if (tag is null)
        {
            if (reader.TokenType == JsonTokenType.String)
            {
                return read(reader.GetString()!, false, ref reader, options);
            }
            if (reader.TokenType != JsonTokenType.StartObject)
            {
                throw JsonSyntax.Expected("a variant name, or an object with a single key", name, ref reader);
            }
            JsonSyntax.Next(ref reader);
            if (reader.TokenType != JsonTokenType.PropertyName)
            {
                throw new JsonException($"Expected an object with a single key for {name}");
            }
            var variant = reader.GetString()!;
            JsonSyntax.Next(ref reader);
            var value = read(variant, true, ref reader, options);
            JsonSyntax.Next(ref reader);
            if (reader.TokenType != JsonTokenType.EndObject)
            {
                throw new JsonException($"Expected an object with a single key for {name}");
            }
            return value;
        }

        JsonSyntax.StartObject(ref reader, name);
        if (content is null)
        {
            // Internally tagged: the payload is the object without its tag.
            using var document = JsonDocument.ParseValue(ref reader);
            var root = document.RootElement;
            if (!root.TryGetProperty(tag, out var variant) || variant.ValueKind != JsonValueKind.String)
            {
                throw new JsonException($"Missing tag `{tag}` of {name}");
            }
            var buffer = new ArrayBufferWriter<byte>();
            using (var writer = new Utf8JsonWriter(buffer))
            {
                writer.WriteStartObject();
                foreach (var field in root.EnumerateObject())
                {
                    if (field.Name != tag)
                    {
                        field.WriteTo(writer);
                    }
                }
                writer.WriteEndObject();
            }
            var payload = new Utf8JsonReader(buffer.WrittenSpan);
            payload.Read();
            return read(variant.GetString()!, true, ref payload, options);
        }

        // Adjacently tagged, in either order.
        string? found = null;
        byte[]? buffered = null;
        var done = false;
        T result = default!;
        while (JsonSyntax.NextField(ref reader, out var key))
        {
            if (key == tag)
            {
                if (reader.TokenType != JsonTokenType.String)
                {
                    throw JsonSyntax.Expected("a variant name", name, ref reader);
                }
                found = reader.GetString()!;
            }
            else if (key == content)
            {
                if (found is not null)
                {
                    result = read(found, true, ref reader, options);
                    done = true;
                }
                else
                {
                    using var document = JsonDocument.ParseValue(ref reader);
                    buffered = JsonSerializer.SerializeToUtf8Bytes(document.RootElement);
                }
            }
            else
            {
                reader.Skip();
            }
        }
        if (found is null)
        {
            throw new JsonException($"Missing tag `{tag}` of {name}");
        }
        if (done)
        {
            return result;
        }
        if (buffered is not null)
        {
            var payload = new Utf8JsonReader(buffered);
            payload.Read();
            return read(found, true, ref payload, options);
        }
        return read(found, false, ref reader, options);
    }

    /// <summary>Checks the payload of a unit variant, if the JSON has one: <c>null</c>, or the fields of an object.</summary>
    public void Unit(bool hasPayload, ref Utf8JsonReader reader, string variant)
    {
        if (!hasPayload || reader.TokenType == JsonTokenType.Null)
        {
            return;
        }
        if (reader.TokenType != JsonTokenType.StartObject)
        {
            throw JsonSyntax.Expected("null", $"{name}.{variant}", ref reader);
        }
        reader.Skip();
    }

    /// <summary>Checks that a variant that holds a value has its payload.</summary>
    public void Payload(bool hasPayload, string variant)
    {
        if (!hasPayload)
        {
            throw new JsonException($"Missing the payload of {name}.{variant}");
        }
    }

    /// <summary>A variant the enum does not have.</summary>
    public JsonException Unknown(string variant) => new($"Unknown variant `{variant}` of {name}");
}
