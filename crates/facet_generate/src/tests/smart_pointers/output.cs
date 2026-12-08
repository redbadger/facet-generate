using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

/// <summary>
/// This is a comment.
/// </summary>
public abstract record BoxyColors {
    public sealed record Red() : BoxyColors;

    public sealed record Blue() : BoxyColors;

    public sealed record Green(string Value) : BoxyColors;
}

/// <summary>
/// This is a comment.
/// </summary>
public partial class CowyColors : ObservableObject {
    [ObservableProperty]
    public required partial string Lifetime { get; set; }
}
