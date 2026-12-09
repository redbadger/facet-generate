using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public sealed record Location;

/// <summary>
/// This is a comment.
/// </summary>
public partial class Person : ObservableObject {
    /// <summary>
    /// This is another comment
    /// </summary>
    [ObservableProperty]
    public required partial string Name { get; set; }
    [ObservableProperty]
    public required partial byte Age { get; set; }
    [ObservableProperty]
    public partial string? Info { get; set; }
    [ObservableProperty]
    public required partial ObservableCollection<string> Emails { get; set; }
    [ObservableProperty]
    public required partial Location Location { get; set; }
}
