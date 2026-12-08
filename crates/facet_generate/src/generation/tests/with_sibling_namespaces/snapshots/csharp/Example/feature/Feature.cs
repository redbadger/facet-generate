using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example.Feature;

public partial class FeatureView : ObservableObject {
    [ObservableProperty]
    public required partial ObservableCollection<Example.Kit.Row> Rows { get; set; }
}
