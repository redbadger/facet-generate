using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public abstract record SomeEnum {
    public sealed record A(string Field1) : SomeEnum;

    public sealed record B(uint Field1, float Field2) : SomeEnum;

    public sealed record C(bool? Field3) : SomeEnum;

    public sealed record D(uint Value) : SomeEnum;

    public sealed record E(SomeNamedStruct Value) : SomeEnum;

    public sealed record F(SomeNamedStruct? Value) : SomeEnum;
}

public partial class SomeNamedStruct : ObservableObject {
    [ObservableProperty]
    public required partial string AField { get; set; }
    [ObservableProperty]
    public required partial uint AnotherField { get; set; }
}

public abstract record SomeResult {
    public sealed record Ok(uint Value) : SomeResult;

    public sealed record Error(string Value) : SomeResult;
}
