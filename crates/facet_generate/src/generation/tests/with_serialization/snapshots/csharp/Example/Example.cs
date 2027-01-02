using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using Facet.Runtime.Bincode;

namespace Example;

public partial class Child : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Child> {
    [ObservableProperty]
    public required partial string Name { get; set; }

    public void Serialize(ISerializer serializer)
    {
        serializer.IncreaseContainerDepth();
        serializer.SerializeStr(Name);
        serializer.DecreaseContainerDepth();
    }

    public static Child Deserialize(IDeserializer deserializer)
    {
        deserializer.IncreaseContainerDepth();
        var name = deserializer.DeserializeStr();
        deserializer.DecreaseContainerDepth();
        return new Child {
            Name = name,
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

public partial class MyStruct : ObservableObject, IBincodeSerializable, IBincodeDeserializable<MyStruct> {
    [ObservableProperty]
    public required partial Dictionary<string, int> StringToInt { get; set; }
    [ObservableProperty]
    public required partial Dictionary<string, ObservableCollection<int>> MapToList { get; set; }
    [ObservableProperty]
    public partial ObservableCollection<HashSet<string>>? OptionOfVecOfSet { get; set; }
    [ObservableProperty]
    public required partial Parent Parent { get; set; }

    public void Serialize(ISerializer serializer)
    {
        serializer.IncreaseContainerDepth();
        BincodeContainers.SerializeMap(StringToInt, serializer, (item, s) => s.SerializeStr(item), (item, s) => s.SerializeI32(item));
        BincodeContainers.SerializeMap(MapToList, serializer, (item, s) => s.SerializeStr(item), (item, s) => BincodeContainers.SerializeCollection(item, s, (item, s) => s.SerializeI32(item)));
        BincodeContainers.SerializeOptionRef(OptionOfVecOfSet, serializer, (item, s) => BincodeContainers.SerializeCollection(item, s, (item, s) => BincodeContainers.SerializeCollection(item, s, (item, s) => s.SerializeStr(item))));
        Parent.Serialize(serializer);
        serializer.DecreaseContainerDepth();
    }

    public static MyStruct Deserialize(IDeserializer deserializer)
    {
        deserializer.IncreaseContainerDepth();
        var stringToInt = BincodeContainers.DeserializeMap(deserializer, d => d.DeserializeStr(), d => d.DeserializeI32());
        var mapToList = BincodeContainers.DeserializeMap(deserializer, d => d.DeserializeStr(), d => BincodeContainers.DeserializeList(d, d => d.DeserializeI32()));
        var optionOfVecOfSet = BincodeContainers.DeserializeOptionRef(deserializer, d => BincodeContainers.DeserializeList(d, d => BincodeContainers.DeserializeSet(d, d => d.DeserializeStr())));
        var parent = Parent.Deserialize(deserializer);
        deserializer.DecreaseContainerDepth();
        return new MyStruct {
            StringToInt = stringToInt,
            MapToList = mapToList,
            OptionOfVecOfSet = optionOfVecOfSet,
            Parent = parent,
        };
    }

    public byte[] BincodeSerialize()
    {
        var serializer = new BincodeSerializer();
        Serialize(serializer);
        return serializer.GetBytes();
    }

    public static MyStruct BincodeDeserialize(byte[] input)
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
