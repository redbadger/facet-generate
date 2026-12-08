using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public partial class FooBar : ObservableObject {
    [ObservableProperty]
    public partial uint? Foo { get; set; }
    [ObservableProperty]
    public required partial OptionalU16 Bar { get; set; }
}

public partial class OptionalU16 : ObservableObject {
    [ObservableProperty]
    public partial ushort? Value { get; set; }
}
