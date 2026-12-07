using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example.Kit;

public partial class Row : ObservableObject {
    [ObservableProperty]
    private string _label;
}
