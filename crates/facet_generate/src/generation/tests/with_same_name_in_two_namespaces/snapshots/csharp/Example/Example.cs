using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public partial class Root : ObservableObject {
    [ObservableProperty]
    public required partial Example.B.Parent Parent { get; set; }
}
