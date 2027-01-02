// The functions that read and write the containers of the generated code: lists,
// sets, maps, arrays and options.
//
// In the other languages, each generated module holds the functions that it
// uses. In C#, one class of the runtime holds them all, because a `using`
// directive makes it accessible from each generated namespace.

using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using Facet.Runtime.Serde;

namespace Facet.Runtime.Bincode;

/// <summary>Reads and writes lists, sets, maps, arrays and options.</summary>
public static class BincodeContainers
{
    public static void SerializeCollection<T>(IReadOnlyCollection<T> collection, ISerializer serializer, Action<T, ISerializer> serializeElement)
    {
        serializer.SerializeLen((ulong)collection.Count);
        foreach (var item in collection)
        {
            serializeElement(item, serializer);
        }
    }

    public static ObservableCollection<T> DeserializeList<T>(IDeserializer deserializer, Func<IDeserializer, T> deserializeElement)
    {
        var len = deserializer.DeserializeLen();
        var list = new ObservableCollection<T>();
        for (ulong i = 0; i < len; i++)
        {
            list.Add(deserializeElement(deserializer));
        }
        return list;
    }

    /// <summary>
    /// Reads a set. The set uses <paramref name="comparer"/>, or the default
    /// comparer when it is null.
    /// </summary>
    public static HashSet<T> DeserializeSet<T>(IDeserializer deserializer, Func<IDeserializer, T> deserializeElement, IEqualityComparer<T>? comparer = null)
    {
        var len = deserializer.DeserializeLen();
        var set = new HashSet<T>(comparer);
        for (ulong i = 0; i < len; i++)
        {
            set.Add(deserializeElement(deserializer));
        }
        return set;
    }

    public static void SerializeMap<K, V>(IReadOnlyDictionary<K, V> map, ISerializer serializer, Action<K, ISerializer> serializeKey, Action<V, ISerializer> serializeValue)
    {
        serializer.SerializeLen((ulong)map.Count);
        foreach (var entry in map)
        {
            serializeKey(entry.Key, serializer);
            serializeValue(entry.Value, serializer);
        }
    }

    /// <summary>
    /// Reads a map. The dictionary uses <paramref name="comparer"/> for its
    /// keys, or the default comparer when it is null.
    /// </summary>
    public static Dictionary<K, V> DeserializeMap<K, V>(IDeserializer deserializer, Func<IDeserializer, K> deserializeKey, Func<IDeserializer, V> deserializeValue, IEqualityComparer<K>? comparer = null)
        where K : notnull
    {
        var len = deserializer.DeserializeLen();
        var map = new Dictionary<K, V>(comparer);
        for (ulong i = 0; i < len; i++)
        {
            map.Add(deserializeKey(deserializer), deserializeValue(deserializer));
        }
        return map;
    }

    public static void SerializeArray<T>(T[] array, ISerializer serializer, Action<T, ISerializer> serializeElement)
    {
        foreach (var item in array)
        {
            serializeElement(item, serializer);
        }
    }

    public static T[] DeserializeArray<T>(IDeserializer deserializer, int size, Func<IDeserializer, T> deserializeElement)
    {
        var array = new T[size];
        for (int i = 0; i < size; i++)
        {
            array[i] = deserializeElement(deserializer);
        }
        return array;
    }

    public static void SerializeOption<T>(T? value, ISerializer serializer, Action<T, ISerializer> serializeValue) where T : struct
    {
        if (value is not null)
        {
            serializer.SerializeOptionTag(true);
            serializeValue(value.Value, serializer);
        }
        else
        {
            serializer.SerializeOptionTag(false);
        }
    }

    public static T? DeserializeOption<T>(IDeserializer deserializer, Func<IDeserializer, T> deserializeValue) where T : struct
    {
        if (deserializer.DeserializeOptionTag())
        {
            return deserializeValue(deserializer);
        }
        return null;
    }

    public static void SerializeOptionRef<T>(T? value, ISerializer serializer, Action<T, ISerializer> serializeValue) where T : class
    {
        if (value is not null)
        {
            serializer.SerializeOptionTag(true);
            serializeValue(value, serializer);
        }
        else
        {
            serializer.SerializeOptionTag(false);
        }
    }

    public static T? DeserializeOptionRef<T>(IDeserializer deserializer, Func<IDeserializer, T> deserializeValue) where T : class
    {
        if (deserializer.DeserializeOptionTag())
        {
            return deserializeValue(deserializer);
        }
        return null;
    }
}
