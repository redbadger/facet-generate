using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public partial class Child : ObservableObject {
    [ObservableProperty]
    private string _name;
}

public abstract record Parent {
    public sealed record Child(global::Example.Child Value) : Parent;

}
