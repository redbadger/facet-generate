using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public partial class MyType : ObservableObject {
    [ObservableProperty]
    public required partial string Field { get; set; }
}
