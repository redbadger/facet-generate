using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public partial class Child : ObservableObject {
    [ObservableProperty]
    public required partial string Name { get; set; }
}

public abstract record Parent {
    public sealed record Child(global::Example.Child Value) : Parent;
}
