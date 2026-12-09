using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

/// <summary>
/// This enum has a variant associated with unit data
/// </summary>
public abstract record EnumHasVoidType {
    public sealed record HasAUnit(Unit Value) : EnumHasVoidType;
}

/// <summary>
/// This struct has a unit field
/// </summary>
public partial class StructHasVoidType : ObservableObject {
    [ObservableProperty]
    public required partial Unit ThisIsAUnit { get; set; }
}
