// Comparers that compare values by content, for the C# types that the
// generated code uses for Rust bytes, collections and tuples.
//
// A `byte[]`, an `ObservableCollection<T>`, a `HashSet<T>`, a
// `Dictionary<K, V>` and a `T[]` compare by reference. A `ValueTuple`
// compares each element with its default comparer, so it compares a `byte[]`
// element by reference too. The generated code composes these comparers for
// each field, as the Rust type is composed:
// `StructuralEquality.List(StructuralEquality.Bytes)`.
//
// The comparers use no reflection and do not box values.

using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Facet.Runtime.Serde;

/// <summary>
/// Makes comparers that compare bytes, collections and tuples by content.
/// </summary>
/// <remarks>
/// A <c>HashSet&lt;byte[]&gt;</c> or a <c>Dictionary&lt;byte[], V&gt;</c>
/// that you make yourself uses the default comparer, which finds a
/// <c>byte[]</c> by reference. To find it by content, give the set or the
/// dictionary <see cref="Bytes"/> as its comparer.
/// </remarks>
public static class StructuralEquality
{
    /// <summary>Compares two byte arrays by their bytes.</summary>
    public static readonly IEqualityComparer<byte[]> Bytes = new BytesComparer();

    /// <summary>Compares two lists element by element, in order.</summary>
    public static IEqualityComparer<ObservableCollection<T>> List<T>(IEqualityComparer<T> element) =>
        new ListComparer<ObservableCollection<T>, T>(element);

    /// <summary>Compares two arrays element by element, in order.</summary>
    public static IEqualityComparer<T[]> Array<T>(IEqualityComparer<T> element) =>
        new ListComparer<T[], T>(element);

    /// <summary>
    /// Compares two sets by their elements, in any order. The comparer does
    /// not use the comparer of the sets.
    /// </summary>
    public static IEqualityComparer<HashSet<T>> Set<T>(IEqualityComparer<T> element) =>
        new SetComparer<T>(element);

    /// <summary>
    /// Compares two dictionaries by their entries, in any order. The comparer
    /// does not use the comparer of the dictionaries.
    /// </summary>
    public static IEqualityComparer<Dictionary<K, V>> Map<K, V>(IEqualityComparer<K> key, IEqualityComparer<V> value)
        where K : notnull =>
        new MapComparer<K, V>(key, value);

    /// <summary>Compares two nullable values. Two nulls are equal.</summary>
    public static IEqualityComparer<T?> Nullable<T>(IEqualityComparer<T> inner) where T : struct =>
        new NullableComparer<T>(inner);

    /// <summary>Compares two references that can be null. Two nulls are equal.</summary>
    public static IEqualityComparer<T?> NullableRef<T>(IEqualityComparer<T> inner) where T : class =>
        new NullableRefComparer<T>(inner);

    /// <summary>
    /// Compares a one-element <c>ValueTuple</c>. C# uses one only as the
    /// <c>Rest</c> of a tuple of eight elements.
    /// </summary>
    public static IEqualityComparer<ValueTuple<T1>> Tuple<T1>(IEqualityComparer<T1> c1) =>
        new TupleComparer<ValueTuple<T1>>(
            (x, y) => c1.Equals(x.Item1, y.Item1),
            v =>
            {
                var hash = new HashCode();
                hash.Add(v.Item1, c1);
                return hash.ToHashCode();
            });

    /// <summary>Compares two tuples element by element.</summary>
    public static IEqualityComparer<(T1, T2)> Tuple<T1, T2>(IEqualityComparer<T1> c1, IEqualityComparer<T2> c2) =>
        new TupleComparer<(T1, T2)>(
            (x, y) => c1.Equals(x.Item1, y.Item1) && c2.Equals(x.Item2, y.Item2),
            v =>
            {
                var hash = new HashCode();
                hash.Add(v.Item1, c1);
                hash.Add(v.Item2, c2);
                return hash.ToHashCode();
            });

    /// <summary>Compares two tuples element by element.</summary>
    public static IEqualityComparer<(T1, T2, T3)> Tuple<T1, T2, T3>(
        IEqualityComparer<T1> c1, IEqualityComparer<T2> c2, IEqualityComparer<T3> c3) =>
        new TupleComparer<(T1, T2, T3)>(
            (x, y) => c1.Equals(x.Item1, y.Item1) && c2.Equals(x.Item2, y.Item2) && c3.Equals(x.Item3, y.Item3),
            v =>
            {
                var hash = new HashCode();
                hash.Add(v.Item1, c1);
                hash.Add(v.Item2, c2);
                hash.Add(v.Item3, c3);
                return hash.ToHashCode();
            });

    /// <summary>Compares two tuples element by element.</summary>
    public static IEqualityComparer<(T1, T2, T3, T4)> Tuple<T1, T2, T3, T4>(
        IEqualityComparer<T1> c1, IEqualityComparer<T2> c2, IEqualityComparer<T3> c3, IEqualityComparer<T4> c4) =>
        new TupleComparer<(T1, T2, T3, T4)>(
            (x, y) => c1.Equals(x.Item1, y.Item1) && c2.Equals(x.Item2, y.Item2) && c3.Equals(x.Item3, y.Item3)
                && c4.Equals(x.Item4, y.Item4),
            v =>
            {
                var hash = new HashCode();
                hash.Add(v.Item1, c1);
                hash.Add(v.Item2, c2);
                hash.Add(v.Item3, c3);
                hash.Add(v.Item4, c4);
                return hash.ToHashCode();
            });

    /// <summary>Compares two tuples element by element.</summary>
    public static IEqualityComparer<(T1, T2, T3, T4, T5)> Tuple<T1, T2, T3, T4, T5>(
        IEqualityComparer<T1> c1, IEqualityComparer<T2> c2, IEqualityComparer<T3> c3, IEqualityComparer<T4> c4,
        IEqualityComparer<T5> c5) =>
        new TupleComparer<(T1, T2, T3, T4, T5)>(
            (x, y) => c1.Equals(x.Item1, y.Item1) && c2.Equals(x.Item2, y.Item2) && c3.Equals(x.Item3, y.Item3)
                && c4.Equals(x.Item4, y.Item4) && c5.Equals(x.Item5, y.Item5),
            v =>
            {
                var hash = new HashCode();
                hash.Add(v.Item1, c1);
                hash.Add(v.Item2, c2);
                hash.Add(v.Item3, c3);
                hash.Add(v.Item4, c4);
                hash.Add(v.Item5, c5);
                return hash.ToHashCode();
            });

    /// <summary>Compares two tuples element by element.</summary>
    public static IEqualityComparer<(T1, T2, T3, T4, T5, T6)> Tuple<T1, T2, T3, T4, T5, T6>(
        IEqualityComparer<T1> c1, IEqualityComparer<T2> c2, IEqualityComparer<T3> c3, IEqualityComparer<T4> c4,
        IEqualityComparer<T5> c5, IEqualityComparer<T6> c6) =>
        new TupleComparer<(T1, T2, T3, T4, T5, T6)>(
            (x, y) => c1.Equals(x.Item1, y.Item1) && c2.Equals(x.Item2, y.Item2) && c3.Equals(x.Item3, y.Item3)
                && c4.Equals(x.Item4, y.Item4) && c5.Equals(x.Item5, y.Item5) && c6.Equals(x.Item6, y.Item6),
            v =>
            {
                var hash = new HashCode();
                hash.Add(v.Item1, c1);
                hash.Add(v.Item2, c2);
                hash.Add(v.Item3, c3);
                hash.Add(v.Item4, c4);
                hash.Add(v.Item5, c5);
                hash.Add(v.Item6, c6);
                return hash.ToHashCode();
            });

    /// <summary>Compares two tuples element by element.</summary>
    public static IEqualityComparer<(T1, T2, T3, T4, T5, T6, T7)> Tuple<T1, T2, T3, T4, T5, T6, T7>(
        IEqualityComparer<T1> c1, IEqualityComparer<T2> c2, IEqualityComparer<T3> c3, IEqualityComparer<T4> c4,
        IEqualityComparer<T5> c5, IEqualityComparer<T6> c6, IEqualityComparer<T7> c7) =>
        new TupleComparer<(T1, T2, T3, T4, T5, T6, T7)>(
            (x, y) => c1.Equals(x.Item1, y.Item1) && c2.Equals(x.Item2, y.Item2) && c3.Equals(x.Item3, y.Item3)
                && c4.Equals(x.Item4, y.Item4) && c5.Equals(x.Item5, y.Item5) && c6.Equals(x.Item6, y.Item6)
                && c7.Equals(x.Item7, y.Item7),
            v =>
            {
                var hash = new HashCode();
                hash.Add(v.Item1, c1);
                hash.Add(v.Item2, c2);
                hash.Add(v.Item3, c3);
                hash.Add(v.Item4, c4);
                hash.Add(v.Item5, c5);
                hash.Add(v.Item6, c6);
                hash.Add(v.Item7, c7);
                return hash.ToHashCode();
            });

    /// <summary>
    /// Compares two tuples of more than seven elements. A <c>ValueTuple</c>
    /// holds the elements after the seventh in a nested tuple,
    /// <c>Rest</c>, and <paramref name="rest"/> compares it. For eight
    /// elements, <c>Rest</c> is a one-element tuple, which
    /// <see cref="Tuple{T1}(IEqualityComparer{T1})"/> compares.
    /// </summary>
    public static IEqualityComparer<ValueTuple<T1, T2, T3, T4, T5, T6, T7, TRest>> Tuple<T1, T2, T3, T4, T5, T6, T7, TRest>(
        IEqualityComparer<T1> c1, IEqualityComparer<T2> c2, IEqualityComparer<T3> c3, IEqualityComparer<T4> c4,
        IEqualityComparer<T5> c5, IEqualityComparer<T6> c6, IEqualityComparer<T7> c7, IEqualityComparer<TRest> rest)
        where TRest : struct =>
        new TupleComparer<ValueTuple<T1, T2, T3, T4, T5, T6, T7, TRest>>(
            (x, y) => c1.Equals(x.Item1, y.Item1) && c2.Equals(x.Item2, y.Item2) && c3.Equals(x.Item3, y.Item3)
                && c4.Equals(x.Item4, y.Item4) && c5.Equals(x.Item5, y.Item5) && c6.Equals(x.Item6, y.Item6)
                && c7.Equals(x.Item7, y.Item7) && rest.Equals(x.Rest, y.Rest),
            v =>
            {
                var hash = new HashCode();
                hash.Add(v.Item1, c1);
                hash.Add(v.Item2, c2);
                hash.Add(v.Item3, c3);
                hash.Add(v.Item4, c4);
                hash.Add(v.Item5, c5);
                hash.Add(v.Item6, c6);
                hash.Add(v.Item7, c7);
                hash.Add(v.Rest, rest);
                return hash.ToHashCode();
            });

    private sealed class BytesComparer : IEqualityComparer<byte[]>
    {
        public bool Equals(byte[]? x, byte[]? y) =>
            ReferenceEquals(x, y) || (x is not null && y is not null && x.AsSpan().SequenceEqual(y));

        public int GetHashCode(byte[] obj)
        {
            var hash = new HashCode();
            hash.AddBytes(obj);
            return hash.ToHashCode();
        }
    }

    /// <summary>A list or an array, compared in order.</summary>
    private sealed class ListComparer<C, T>(IEqualityComparer<T> element) : IEqualityComparer<C>
        where C : class, IList<T>
    {
        public bool Equals(C? x, C? y)
        {
            if (ReferenceEquals(x, y)) return true;
            if (x is null || y is null || x.Count != y.Count) return false;
            for (var i = 0; i < x.Count; i++)
            {
                if (!element.Equals(x[i], y[i])) return false;
            }
            return true;
        }

        public int GetHashCode(C obj)
        {
            var hash = new HashCode();
            foreach (var item in obj)
            {
                hash.Add(item, element);
            }
            return hash.ToHashCode();
        }
    }

    /// <summary>
    /// A set, compared in any order. A set that you make with another
    /// comparer can hold two elements that this comparer finds equal, so
    /// both methods use the distinct elements.
    /// </summary>
    private sealed class SetComparer<T>(IEqualityComparer<T> element) : IEqualityComparer<HashSet<T>>
    {
        public bool Equals(HashSet<T>? x, HashSet<T>? y)
        {
            if (ReferenceEquals(x, y)) return true;
            if (x is null || y is null) return false;
            return new HashSet<T>(x, element).SetEquals(y);
        }

        public int GetHashCode(HashSet<T> obj)
        {
            // A sum does not change with the order of the elements. It is
            // unchecked, so a project with checked arithmetic does not throw.
            var sum = 0;
            foreach (var item in new HashSet<T>(obj, element))
            {
                sum = unchecked(sum + (item is null ? 0 : element.GetHashCode(item)));
            }
            return sum;
        }
    }

    /// <summary>
    /// A dictionary, compared in any order. A dictionary that you make with
    /// another comparer can hold two keys that this comparer finds equal.
    /// Then both methods use the first of these entries.
    /// </summary>
    private sealed class MapComparer<K, V>(IEqualityComparer<K> key, IEqualityComparer<V> value)
        : IEqualityComparer<Dictionary<K, V>> where K : notnull
    {
        public bool Equals(Dictionary<K, V>? x, Dictionary<K, V>? y)
        {
            if (ReferenceEquals(x, y)) return true;
            if (x is null || y is null) return false;
            var left = Distinct(x);
            var right = Distinct(y);
            if (left.Count != right.Count) return false;
            foreach (var entry in left)
            {
                if (!right.TryGetValue(entry.Key, out var other) || !value.Equals(entry.Value, other)) return false;
            }
            return true;
        }

        public int GetHashCode(Dictionary<K, V> obj)
        {
            // A sum does not change with the order of the entries. It is
            // unchecked, so a project with checked arithmetic does not throw.
            var sum = 0;
            foreach (var entry in Distinct(obj))
            {
                var hash = new HashCode();
                hash.Add(entry.Key, key);
                hash.Add(entry.Value, value);
                sum = unchecked(sum + hash.ToHashCode());
            }
            return sum;
        }

        private Dictionary<K, V> Distinct(Dictionary<K, V> map)
        {
            var distinct = new Dictionary<K, V>(map.Count, key);
            foreach (var entry in map)
            {
                distinct.TryAdd(entry.Key, entry.Value);
            }
            return distinct;
        }
    }

    private sealed class NullableComparer<T>(IEqualityComparer<T> inner) : IEqualityComparer<T?> where T : struct
    {
        public bool Equals(T? x, T? y) =>
            x.HasValue == y.HasValue && (!x.HasValue || inner.Equals(x.GetValueOrDefault(), y.GetValueOrDefault()));

        public int GetHashCode(T? obj) => obj.HasValue ? inner.GetHashCode(obj.GetValueOrDefault()) : 0;
    }

    private sealed class NullableRefComparer<T>(IEqualityComparer<T> inner) : IEqualityComparer<T?> where T : class
    {
        public bool Equals(T? x, T? y) =>
            ReferenceEquals(x, y) || (x is not null && y is not null && inner.Equals(x, y));

        public int GetHashCode(T obj) => inner.GetHashCode(obj);
    }

    private sealed class TupleComparer<T>(Func<T, T, bool> equals, Func<T, int> hash) : IEqualityComparer<T>
        where T : struct
    {
        public bool Equals(T x, T y) => equals(x, y);

        public int GetHashCode(T obj) => hash(obj);
    }
}
