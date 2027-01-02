using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using Facet.Runtime.Bincode;
using System;

namespace Example;

public partial class StructWithUuid : ObservableObject, IBincodeSerializable, IBincodeDeserializable<StructWithUuid> {
    [ObservableProperty]
    public required partial Guid Id { get; set; }
    [ObservableProperty]
    public partial Guid? ParentId { get; set; }
    [ObservableProperty]
    public required partial string Name { get; set; }

    public void Serialize(ISerializer serializer)
    {
        serializer.IncreaseContainerDepth();
        UuidSerde.Serialize(Id, serializer);
        BincodeContainers.SerializeOption(ParentId, serializer, (item, s) => UuidSerde.Serialize(item, s));
        serializer.SerializeStr(Name);
        serializer.DecreaseContainerDepth();
    }

    public static StructWithUuid Deserialize(IDeserializer deserializer)
    {
        deserializer.IncreaseContainerDepth();
        var id = UuidSerde.Deserialize(deserializer);
        var parentId = BincodeContainers.DeserializeOption(deserializer, d => UuidSerde.Deserialize(d));
        var name = deserializer.DeserializeStr();
        deserializer.DecreaseContainerDepth();
        return new StructWithUuid {
            Id = id,
            ParentId = parentId,
            Name = name,
        };
    }

    public byte[] BincodeSerialize()
    {
        var serializer = new BincodeSerializer();
        Serialize(serializer);
        return serializer.GetBytes();
    }

    public static StructWithUuid BincodeDeserialize(byte[] input)
    {
        if (input is null)
        {
            throw new DeserializationError("Cannot deserialize null array");
        }
        var deserializer = new BincodeDeserializer(input);
        var value = Deserialize(deserializer);
        if (deserializer.GetBufferOffset() < input.Length)
        {
            throw new DeserializationError("Some input bytes were not read");
        }
        return value;
    }
}

internal static class UuidSerde
{
    public static void Serialize(Guid value, ISerializer serializer)
    {
        // .NET 5+: bigEndian: true produces RFC 4122 byte order,
        // matching Rust's uuid::Uuid::as_bytes() wire format.
        Span<byte> bytes = stackalloc byte[16];
        value.TryWriteBytes(bytes, bigEndian: true, out _);
        serializer.SerializeBytes(bytes.ToArray());
    }

    public static Guid Deserialize(IDeserializer deserializer)
    {
        var bytes = deserializer.DeserializeBytes();
        if (bytes.Length != 16)
        {
            throw new DeserializationError($"UUID must be 16 bytes, got {bytes.Length}");
        }
        return new Guid(bytes, bigEndian: true);
    }
}
