using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example.Other;

public partial class OtherChild : ObservableObject {
    [ObservableProperty]
    public required partial string Name { get; set; }
}

public abstract record OtherParent {
    public sealed record Child(OtherChild Value) : OtherParent;
}
