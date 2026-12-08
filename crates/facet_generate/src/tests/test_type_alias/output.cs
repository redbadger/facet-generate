using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public partial class Bar : ObservableObject {
    [ObservableProperty]
    public required partial string Value { get; set; }
}

public partial class Foo : ObservableObject {
    [ObservableProperty]
    public required partial Bar Bar { get; set; }
}
