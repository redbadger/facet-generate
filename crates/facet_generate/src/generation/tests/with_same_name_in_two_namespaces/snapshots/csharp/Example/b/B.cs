using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example.B;

public partial class Child : ObservableObject {
    [ObservableProperty]
    public required partial byte Y { get; set; }
}

public partial class Parent : ObservableObject {
    [ObservableProperty]
    public required partial Example.A.Child First { get; set; }
    [ObservableProperty]
    public required partial Child Second { get; set; }
}
