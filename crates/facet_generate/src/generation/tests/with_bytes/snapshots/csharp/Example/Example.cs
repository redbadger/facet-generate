using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using Facet.Runtime.Bincode;

namespace Example;

public partial class StructWithBytes : ObservableObject, IBincodeSerializable, IBincodeDeserializable<StructWithBytes> {
    [ObservableProperty]
    public required partial byte[] Data { get; set; }
    [ObservableProperty]
    public required partial string Name { get; set; }

    public void Serialize(ISerializer serializer)
    {
        serializer.IncreaseContainerDepth();
        serializer.SerializeBytes(Data);
        serializer.SerializeStr(Name);
        serializer.DecreaseContainerDepth();
    }

    public static StructWithBytes Deserialize(IDeserializer deserializer)
    {
        deserializer.IncreaseContainerDepth();
        var data = deserializer.DeserializeBytes();
        var name = deserializer.DeserializeStr();
        deserializer.DecreaseContainerDepth();
        return new StructWithBytes {
            Data = data,
            Name = name,
        };
    }

    public byte[] BincodeSerialize()
    {
        var serializer = new BincodeSerializer();
        Serialize(serializer);
        return serializer.GetBytes();
    }

    public static StructWithBytes BincodeDeserialize(byte[] input)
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
