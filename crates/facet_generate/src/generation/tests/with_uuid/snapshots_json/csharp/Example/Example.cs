using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using Facet.Runtime.Json;
using System.Text.Json;
using System.Text.Json.Serialization;
using System;

namespace Example;

[JsonConverter(typeof(StructWithUuidJsonConverter))]
public partial class StructWithUuid : ObservableObject {
    [JsonPropertyName("id")]
    [ObservableProperty]
    public required partial Guid Id { get; set; }
    [JsonPropertyName("parent_id")]
    [ObservableProperty]
    public partial Guid? ParentId { get; set; }
    [JsonPropertyName("name")]
    [ObservableProperty]
    public required partial string Name { get; set; }

    public string JsonSerialize()
    {
        return JsonSerde.Serialize(this);
    }

    public static StructWithUuid JsonDeserialize(string input)
    {
        return JsonSerde.Deserialize<StructWithUuid>(input);
    }
}

public sealed class StructWithUuidJsonConverter : JsonConverter<StructWithUuid> {
    private static readonly JsonConverter<Guid> _0 = FacetJson.Uuid;
    private static readonly JsonConverter<Guid?> _1 = FacetJson.Option(FacetJson.Uuid);
    private static readonly JsonConverter<string> _2 = FacetJson.Str;

    public override bool HandleNull => true;

    public override StructWithUuid Read(ref Utf8JsonReader reader, global::System.Type typeToConvert, JsonSerializerOptions options)
    {
        FacetJson.StartObject(ref reader, "StructWithUuid");
        Guid f0 = default!;
        var has0 = false;
        Guid? f1 = default;
        string f2 = default!;
        var has2 = false;
        while (FacetJson.NextField(ref reader, out var key))
        {
            switch (key)
            {
                case "id":
                    f0 = FacetJson.Read(_0, ref reader, options);
                    has0 = true;
                    break;
                case "parent_id":
                    f1 = FacetJson.Read(_1, ref reader, options);
                    break;
                case "name":
                    f2 = FacetJson.Read(_2, ref reader, options);
                    has2 = true;
                    break;
                default:
                    reader.Skip();
                    break;
            }
        }
        return new StructWithUuid
        {
            Id = FacetJson.Required(has0, f0, "id", "StructWithUuid"),
            ParentId = f1,
            Name = FacetJson.Required(has2, f2, "name", "StructWithUuid"),
        };
    }

    public override void Write(Utf8JsonWriter writer, StructWithUuid value, JsonSerializerOptions options)
    {
        writer.WriteStartObject();
        FacetJson.WriteField(writer, "id", _0, value.Id, options);
        FacetJson.WriteField(writer, "parent_id", _1, value.ParentId, options);
        FacetJson.WriteField(writer, "name", _2, value.Name, options);
        writer.WriteEndObject();
    }
}
