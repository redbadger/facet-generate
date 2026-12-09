using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public partial class A : ObservableObject {
    [ObservableProperty]
    public required partial uint Field { get; set; }
}

public partial class Ab : ObservableObject {
    [ObservableProperty]
    public required partial uint Field { get; set; }
}

public partial class Abc : ObservableObject {
    [ObservableProperty]
    public required partial uint Field { get; set; }
}

public partial class OutsideOfModules : ObservableObject {
    [ObservableProperty]
    public required partial uint Field { get; set; }
}
