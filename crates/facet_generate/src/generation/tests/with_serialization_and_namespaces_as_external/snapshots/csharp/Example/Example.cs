using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using Facet.Runtime.Bincode;

namespace Example;

public partial class Child : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Child> {
    [ObservableProperty]
    public required partial Example.Other.OtherParent External { get; set; }

    public void Serialize(ISerializer serializer)
    {
        serializer.IncreaseContainerDepth();
        External.Serialize(serializer);
        serializer.DecreaseContainerDepth();
    }

    public static Child Deserialize(IDeserializer deserializer)
    {
        deserializer.IncreaseContainerDepth();
        var external = Example.Other.OtherParent.Deserialize(deserializer);
        deserializer.DecreaseContainerDepth();
        return new Child {
            External = external,
        };
    }

    public byte[] BincodeSerialize()
    {
        var serializer = new BincodeSerializer();
        Serialize(serializer);
        return serializer.GetBytes();
    }

    public static Child BincodeDeserialize(byte[] input)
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

public abstract record Parent : IBincodeSerializable, IBincodeDeserializable<Parent> {
    public sealed partial record Child(global::Example.Child Value) : Parent;

    public abstract void Serialize(ISerializer serializer);

    private static Parent DeserializeChild(IDeserializer deserializer)
    {
        var value = global::Example.Child.Deserialize(deserializer);
        return new Child(value);
    }

    public sealed partial record Child
    {
        public override void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeVariantIndex(0);
            Value.Serialize(serializer);
            serializer.DecreaseContainerDepth();
        }
    }

    public static Parent Deserialize(IDeserializer deserializer)
    {
        deserializer.IncreaseContainerDepth();
        var index = deserializer.DeserializeVariantIndex();
        Parent value = index switch
        {
            0 => DeserializeChild(deserializer),
            _ => throw new DeserializationError("Unknown variant index for Parent: " + index),
        };
        deserializer.DecreaseContainerDepth();
        return value;
    }

    public byte[] BincodeSerialize()
    {
        var serializer = new BincodeSerializer();
        Serialize(serializer);
        return serializer.GetBytes();
    }

    public static Parent BincodeDeserialize(byte[] input)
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
