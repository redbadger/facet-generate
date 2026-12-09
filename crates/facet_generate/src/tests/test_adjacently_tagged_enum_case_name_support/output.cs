using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public abstract record AdvancedColors {
    public sealed record Str(string Value) : AdvancedColors;

    public sealed record Number(int Value) : AdvancedColors;

    public sealed record NumberArray(ObservableCollection<int> Value) : AdvancedColors {
        private static readonly global::System.Collections.Generic.IEqualityComparer<ObservableCollection<int>> _comparer0 = StructuralEquality.List(global::System.Collections.Generic.EqualityComparer<int>.Default);

        public bool Equals(NumberArray? other) =>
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

    public sealed record ReallyCoolType(ItemDetailsFieldValue Value) : AdvancedColors;
}

public sealed record ItemDetailsFieldValue;
