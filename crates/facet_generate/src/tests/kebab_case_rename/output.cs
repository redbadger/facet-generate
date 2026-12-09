using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

/// <summary>
/// This is a comment.
/// </summary>
public partial class Things : ObservableObject {
    [ObservableProperty]
    public required partial string Bla { get; set; }
    [ObservableProperty]
    public partial string? Label { get; set; }
    [ObservableProperty]
    public partial string? LabelLeft { get; set; }
}
