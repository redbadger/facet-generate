using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using Facet.Runtime.Bincode;

namespace Example.Kv;

public partial class Entry : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Entry> {
    [ObservableProperty]
    public required partial Example.Level Level { get; set; }
    [ObservableProperty]
    public required partial Example.Outcome Outcome { get; set; }

    public void Serialize(ISerializer serializer)
    {
        serializer.IncreaseContainerDepth();
        Example.LevelBincode.Serialize(Level, serializer);
        Outcome.Serialize(serializer);
        serializer.DecreaseContainerDepth();
    }

    public static Entry Deserialize(IDeserializer deserializer)
    {
        deserializer.IncreaseContainerDepth();
        var level = Example.LevelBincode.Deserialize(deserializer);
        var outcome = Example.Outcome.Deserialize(deserializer);
        deserializer.DecreaseContainerDepth();
        return new Entry {
            Level = level,
            Outcome = outcome,
        };
    }

    public byte[] BincodeSerialize()
    {
        var serializer = new BincodeSerializer();
        Serialize(serializer);
        return serializer.GetBytes();
    }

    public static Entry BincodeDeserialize(byte[] input)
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
