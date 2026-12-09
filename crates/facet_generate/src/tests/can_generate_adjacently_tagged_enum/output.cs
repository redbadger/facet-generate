using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

/// <summary>
/// Enum comment
/// </summary>
public abstract record AdvancedColors {
    public sealed record Unit() : AdvancedColors;

    /// <summary>
    /// This is a case comment
    /// </summary>
    public sealed record Str(string Value) : AdvancedColors;

    public sealed record Number(int Value) : AdvancedColors;

    public sealed record UnsignedNumber(uint Value) : AdvancedColors;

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

    public sealed record TestWithAnonymousStruct(uint A, uint B) : AdvancedColors;

    /// <summary>
    /// Comment on the last element
    /// </summary>
    public sealed record TestWithExplicitlyNamedStruct(ExplicitlyNamedStruct Value) : AdvancedColors;
}

public abstract record AdvancedColors2 {
    /// <summary>
    /// This is a case comment
    /// </summary>
    public sealed record Str(string Value) : AdvancedColors2;

    public sealed record Number(int Value) : AdvancedColors2;

    public sealed record NumberArray(ObservableCollection<int> Value) : AdvancedColors2 {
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

    /// <summary>
    /// Comment on the last element
    /// </summary>
    public sealed record ReallyCoolType(ExplicitlyNamedStruct Value) : AdvancedColors2;
}

/// <summary>
/// Struct comment
/// </summary>
public partial class ExplicitlyNamedStruct : ObservableObject {
    /// <summary>
    /// Field comment
    /// </summary>
    [ObservableProperty]
    public required partial uint A { get; set; }
    [ObservableProperty]
    public required partial uint B { get; set; }
}
