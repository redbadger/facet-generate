using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

/// <summary>
/// This is a comment.
/// </summary>
public partial class Foo : ObservableObject {
    [ObservableProperty]
    public required partial sbyte A { get; set; }
    [ObservableProperty]
    public required partial short B { get; set; }
    [ObservableProperty]
    public required partial int C { get; set; }
    [ObservableProperty]
    public required partial byte E { get; set; }
    [ObservableProperty]
    public required partial ushort F { get; set; }
    [ObservableProperty]
    public required partial uint G { get; set; }
}
