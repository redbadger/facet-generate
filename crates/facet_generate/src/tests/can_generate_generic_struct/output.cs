using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public abstract record EnumUsingGenericStruct {
    public sealed record VariantA(GenericStruct Value) : EnumUsingGenericStruct;

    public sealed record VariantB(GenericStructUsingGenericStruct Value) : EnumUsingGenericStruct;
}

public partial class GenericStruct : ObservableObject {
    [ObservableProperty]
    public required partial string FieldA { get; set; }
    [ObservableProperty]
    public required partial ObservableCollection<float> FieldB { get; set; }
}

public partial class GenericStructUsingGenericStruct : ObservableObject {
    [ObservableProperty]
    public required partial GenericStruct StructField { get; set; }
    [ObservableProperty]
    public required partial ObservableCollection<float> SecondStructField { get; set; }
}
