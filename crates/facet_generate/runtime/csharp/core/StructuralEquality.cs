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
// The comparers use no reflection and do not box values. Two comparers of the
// same kind with equal inner comparers are equal, so a set or a map that a
// deserializer makes with a new comparer can use the fast path of `Set` and
// `Map`.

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
    /// Compares two sets by their elements, in any order, with
    /// <paramref name="element"/>. If the comparer of a set is equal to
    /// <paramref name="element"/>, the comparer uses that set directly.
    /// Otherwise it copies the set into a set that uses
    /// <paramref name="element"/>.
    /// </summary>
    public static IEqualityComparer<HashSet<T>> Set<T>(IEqualityComparer<T> element) =>
        new SetComparer<T>(element);

    /// <summary>
    /// Compares two dictionaries by their entries, in any order, with
    /// <paramref name="key"/> and <paramref name="value"/>. If the comparer of
    /// a dictionary is equal to <paramref name="key"/>, the comparer uses that
    /// dictionary directly. Otherwise it copies the dictionary into a
    /// dictionary that uses <paramref name="key"/>.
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
            }, c1);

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
            }, c1, c2);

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
            }, c1, c2, c3);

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
            }, c1, c2, c3, c4);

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
            }, c1, c2, c3, c4, c5);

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
            }, c1, c2, c3, c4, c5, c6);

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
            }, c1, c2, c3, c4, c5, c6, c7);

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
            }, c1, c2, c3, c4, c5, c6, c7, rest);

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
    private sealed class ListComparer<C, T> : IEqualityComparer<C>
        where C : class, IList<T>
    {
        private readonly IEqualityComparer<T> element;

        public ListComparer(IEqualityComparer<T> element) => this.element = element;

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
            // A loop by index does not box the enumerator of the list.
            var hash = new HashCode();
            for (var i = 0; i < obj.Count; i++)
            {
                hash.Add(obj[i], element);
            }
            return hash.ToHashCode();
        }

        public override bool Equals(object? obj) =>
            obj is ListComparer<C, T> other && Same(element, other.element);

        public override int GetHashCode() => element.GetHashCode();
    }

    /// <summary>
    /// A set, compared in any order. A set with another comparer can hold two
    /// elements that this comparer finds equal. So both methods use the
    /// distinct elements: the set itself if its comparer is equal to this
    /// element comparer, and a copy otherwise.
    /// </summary>
    private sealed class SetComparer<T> : IEqualityComparer<HashSet<T>>
    {
        private readonly IEqualityComparer<T> element;

        public SetComparer(IEqualityComparer<T> element) => this.element = element;

        public bool Equals(HashSet<T>? x, HashSet<T>? y)
        {
            if (ReferenceEquals(x, y)) return true;
            if (x is null || y is null) return false;
            var left = Distinct(x);
            var right = Distinct(y);
            // Both sets are distinct under this element comparer, so equal
            // counts and one subset make equal sets.
            if (left.Count != right.Count) return false;
            foreach (var item in right)
            {
                if (!left.Contains(item)) return false;
            }
            return true;
        }

        public int GetHashCode(HashSet<T> obj)
        {
            // A sum does not change with the order of the elements. It is
            // unchecked, so a project with checked arithmetic does not throw.
            var sum = 0;
            foreach (var item in Distinct(obj))
            {
                sum = unchecked(sum + (item is null ? 0 : element.GetHashCode(item)));
            }
            return sum;
        }

        public override bool Equals(object? obj) =>
            obj is SetComparer<T> other && Same(element, other.element);

        public override int GetHashCode() => element.GetHashCode();

        private HashSet<T> Distinct(HashSet<T> set) =>
            Same(element, set.Comparer) ? set : new HashSet<T>(set, element);
    }

    /// <summary>
    /// A dictionary, compared in any order. A dictionary with another comparer
    /// can hold two keys that this comparer finds equal. Then both methods use
    /// the first of these entries. A dictionary whose comparer is equal to
    /// this key comparer has distinct keys, so the methods use it directly.
    /// </summary>
    private sealed class MapComparer<K, V> : IEqualityComparer<Dictionary<K, V>> where K : notnull
    {
        private readonly IEqualityComparer<K> key;
        private readonly IEqualityComparer<V> value;

        public MapComparer(IEqualityComparer<K> key, IEqualityComparer<V> value)
        {
            this.key = key;
            this.value = value;
        }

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

        public override bool Equals(object? obj) =>
            obj is MapComparer<K, V> other && Same(key, other.key) && Same(value, other.value);

        public override int GetHashCode() => HashCode.Combine(key, value);

        private Dictionary<K, V> Distinct(Dictionary<K, V> map)
        {
            if (Same(key, map.Comparer)) return map;
            var distinct = new Dictionary<K, V>(map.Count, key);
            foreach (var entry in map)
            {
                distinct.TryAdd(entry.Key, entry.Value);
            }
            return distinct;
        }
    }

    private sealed class NullableComparer<T> : IEqualityComparer<T?> where T : struct
    {
        private readonly IEqualityComparer<T> inner;

        public NullableComparer(IEqualityComparer<T> inner) => this.inner = inner;

        public bool Equals(T? x, T? y) =>
            x.HasValue == y.HasValue && (!x.HasValue || inner.Equals(x.GetValueOrDefault(), y.GetValueOrDefault()));

        public int GetHashCode(T? obj) => obj.HasValue ? inner.GetHashCode(obj.GetValueOrDefault()) : 0;

        public override bool Equals(object? obj) =>
            obj is NullableComparer<T> other && Same(inner, other.inner);

        public override int GetHashCode() => inner.GetHashCode();
    }

    private sealed class NullableRefComparer<T> : IEqualityComparer<T?> where T : class
    {
        private readonly IEqualityComparer<T> inner;

        public NullableRefComparer(IEqualityComparer<T> inner) => this.inner = inner;

        public bool Equals(T? x, T? y) =>
            ReferenceEquals(x, y) || (x is not null && y is not null && inner.Equals(x, y));

        public int GetHashCode(T obj) => inner.GetHashCode(obj);

        public override bool Equals(object? obj) =>
            obj is NullableRefComparer<T> other && Same(inner, other.inner);

        public override int GetHashCode() => inner.GetHashCode();
    }

    /// <summary>
    /// A tuple, compared with the functions <c>equals</c> and <c>hash</c>.
    /// These functions use the element comparers in <c>comparers</c>, and only
    /// one factory makes a comparer of the tuple type
    /// <typeparamref name="T"/>. So two comparers of the same type with equal
    /// element comparers are equal.
    /// </summary>
    private sealed class TupleComparer<T> : IEqualityComparer<T> where T : struct
    {
        private readonly Func<T, T, bool> equals;
        private readonly Func<T, int> hash;
        private readonly object[] comparers;

        public TupleComparer(Func<T, T, bool> equals, Func<T, int> hash, params object[] comparers)
        {
            this.equals = equals;
            this.hash = hash;
            this.comparers = comparers;
        }

        public bool Equals(T x, T y) => equals(x, y);

        public int GetHashCode(T obj) => hash(obj);

        public override bool Equals(object? obj)
        {
            if (obj is not TupleComparer<T> other || other.comparers.Length != comparers.Length) return false;
            for (var i = 0; i < comparers.Length; i++)
            {
                if (!Same(comparers[i], other.comparers[i])) return false;
            }
            return true;
        }

        public override int GetHashCode()
        {
            var combined = new HashCode();
            foreach (var comparer in comparers)
            {
                combined.Add(comparer);
            }
            return combined.ToHashCode();
        }
    }

    /// <summary>
    /// Whether two comparers are the same instance or are equal. The comparers
    /// in this class are equal when they are of the same kind and their inner
    /// comparers are equal. <c>EqualityComparer&lt;T&gt;.Default</c> is equal
    /// to itself.
    /// </summary>
    private static bool Same(object a, object b) => ReferenceEquals(a, b) || a.Equals(b);
}
