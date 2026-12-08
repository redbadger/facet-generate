using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public abstract record GenericEnum {
    public sealed record VariantA(string Value) : GenericEnum;

    public sealed record VariantB(short Value) : GenericEnum;
}

public abstract record GenericEnumUsingGenericEnum {
    public sealed record VariantC(GenericEnum Value) : GenericEnumUsingGenericEnum;

    public sealed record VariantD(Dictionary<string, string> Value) : GenericEnumUsingGenericEnum {
        private static readonly global::System.Collections.Generic.IEqualityComparer<Dictionary<string, string>> _comparer0 = StructuralEquality.Map(global::System.Collections.Generic.EqualityComparer<string>.Default, global::System.Collections.Generic.EqualityComparer<string>.Default);

        public bool Equals(VariantD? other) =>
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
}

public abstract record GenericEnumsUsingStructVariants {
    public sealed record VariantF(string Action) : GenericEnumsUsingStructVariants;

    public sealed record VariantG(string Action, uint Response) : GenericEnumsUsingStructVariants;

    public sealed record VariantH(int NonGeneric) : GenericEnumsUsingStructVariants;

    public sealed record VariantI(ObservableCollection<string> Vec, MyType Action) : GenericEnumsUsingStructVariants {
        private static readonly global::System.Collections.Generic.IEqualityComparer<ObservableCollection<string>> _comparer0 = StructuralEquality.List(global::System.Collections.Generic.EqualityComparer<string>.Default);

        public bool Equals(VariantI? other) =>
            other is not null
            && base.Equals(other)
            && _comparer0.Equals(Vec, other.Vec)
            && global::System.Collections.Generic.EqualityComparer<MyType>.Default.Equals(Action, other.Action);

        public override int GetHashCode() {
            var hash = new global::System.HashCode();
            hash.Add(base.GetHashCode());
            hash.Add(Vec, _comparer0);
            hash.Add(Action);
            return hash.ToHashCode();
        }
    }
}

public partial class MyType : ObservableObject {
    [ObservableProperty]
    public required partial string Field1 { get; set; }
    [ObservableProperty]
    public required partial uint Field2 { get; set; }
}

public partial class StructUsingGenericEnum : ObservableObject {
    [ObservableProperty]
    public required partial GenericEnum EnumField { get; set; }
    [ObservableProperty]
    public required partial GenericEnumUsingGenericEnum EnumUsingEnum { get; set; }
    [ObservableProperty]
    public required partial GenericEnumsUsingStructVariants StructVariants { get; set; }
}
