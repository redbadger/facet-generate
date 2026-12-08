using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public partial class ExplicitlyNamedStruct : ObservableObject {
    [ObservableProperty]
    public required partial string AField { get; set; }
    [ObservableProperty]
    public required partial uint AnotherField { get; set; }
}

public abstract record SomeEnum {
    public sealed record A() : SomeEnum;

    public sealed record B(string Field1) : SomeEnum;

    public sealed record C(uint Field1, float Field2) : SomeEnum;

    public sealed record D(bool? Field3) : SomeEnum;

    public sealed record E(ExplicitlyNamedStruct Value) : SomeEnum;
}
