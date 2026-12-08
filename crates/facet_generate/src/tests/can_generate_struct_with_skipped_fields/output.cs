using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public partial class MyStruct : ObservableObject {
    [ObservableProperty]
    public required partial int A { get; set; }
    [ObservableProperty]
    public required partial int C { get; set; }
    [ObservableProperty]
    public required partial int D { get; set; }
}
