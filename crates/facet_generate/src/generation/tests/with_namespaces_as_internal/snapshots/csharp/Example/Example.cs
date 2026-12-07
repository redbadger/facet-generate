using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public partial class Child : ObservableObject {
    [ObservableProperty]
    private Example.Other.OtherParent _external;
}

public abstract record Parent {
    public sealed record Child(global::Example.Child Value) : Parent;

}
