using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public sealed record OtherType;

/// <summary>
/// This is a comment.
/// </summary>
public partial class PersonTwo : ObservableObject {
    [ObservableProperty]
    public required partial string Name { get; set; }
    [ObservableProperty]
    public required partial byte Age { get; set; }
    [ObservableProperty]
    public required partial int ExtraSpecialFieldOne { get; set; }
    [ObservableProperty]
    public partial ObservableCollection<string>? ExtraSpecialFieldTwo { get; set; }
    [ObservableProperty]
    public required partial OtherType NonStandardDataType { get; set; }
    [ObservableProperty]
    public partial ObservableCollection<OtherType>? NonStandardDataTypeInArray { get; set; }
}
