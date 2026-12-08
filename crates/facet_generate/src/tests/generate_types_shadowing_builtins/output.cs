using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public abstract record BoolResult {
    public sealed record Ok(bool Value) : BoolResult;

    public sealed record Err(string Value) : BoolResult;
}

public partial class Delete : ObservableObject {
    [ObservableProperty]
    public required partial string Key { get; set; }
}

public partial class Exists : ObservableObject {
    [ObservableProperty]
    public required partial string Key { get; set; }
}

public partial class Get : ObservableObject {
    [ObservableProperty]
    public required partial string Key { get; set; }
}

public partial class Keys : ObservableObject {
    [ObservableProperty]
    public required partial ObservableCollection<string> Items { get; set; }
    [ObservableProperty]
    public required partial ulong NextCursor { get; set; }
}

public abstract record KeysResult {
    public sealed record Ok(Keys Value) : KeysResult;

    public sealed record Err(string Value) : KeysResult;
}

public partial class ListKeys : ObservableObject {
    [ObservableProperty]
    public required partial string Prefix { get; set; }
    [ObservableProperty]
    public required partial ulong Cursor { get; set; }
}

public partial class Set : ObservableObject {
    [ObservableProperty]
    public required partial string Key { get; set; }
    [ObservableProperty]
    public required partial byte[] Value { get; set; }
}

public partial class Store : ObservableObject {
    [ObservableProperty]
    public required partial HashSet<string> Tags { get; set; }
    [ObservableProperty]
    public required partial Dictionary<string, string> Entries { get; set; }
    [ObservableProperty]
    public required partial ObservableCollection<byte> Blob { get; set; }
    [ObservableProperty]
    public required partial (int, string) Pair { get; set; }
}

public abstract record ValueResult {
    public sealed record Ok(ObservableCollection<byte>? Value) : ValueResult {
        private static readonly global::System.Collections.Generic.IEqualityComparer<ObservableCollection<byte>?> _comparer0 = StructuralEquality.NullableRef(StructuralEquality.List(global::System.Collections.Generic.EqualityComparer<byte>.Default));

        public bool Equals(Ok? other) =>
            other is not null
            && base.Equals(other)
            && _comparer0.Equals(Value, other.Value);

        public override int GetHashCode() {
            var hash = new global::System.HashCode();
            hash.Add(base.GetHashCode());
            hash.Add(Value, _comparer0);
            return hash.ToHashCode();
        }
    }

    public sealed record Err(string Value) : ValueResult;
}
