using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public abstract record AdvancedEnum {
    public sealed record UnitVariant() : AdvancedEnum;

    public sealed record A(string Field1) : AdvancedEnum;

    public sealed record OtherAnonymousStruct(uint Field1, float Field2) : AdvancedEnum;

    public sealed record B(bool? Field3) : AdvancedEnum;
}
