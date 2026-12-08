using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public sealed record CustomType;

public partial class Types : ObservableObject {
    [ObservableProperty]
    public required partial string S { get; set; }
    [ObservableProperty]
    public required partial string StaticS { get; set; }
    [ObservableProperty]
    public required partial sbyte Int8 { get; set; }
    [ObservableProperty]
    public required partial float Float { get; set; }
    [ObservableProperty]
    public required partial double Double { get; set; }
    [ObservableProperty]
    public required partial ObservableCollection<string> Array { get; set; }
    [ObservableProperty]
    public required partial string[] FixedLengthArray { get; set; }
    [ObservableProperty]
    public required partial Dictionary<string, int> Dictionary { get; set; }
    [ObservableProperty]
    public partial Dictionary<string, int>? OptionalDictionary { get; set; }
    [ObservableProperty]
    public required partial CustomType CustomType { get; set; }
}
