using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public sealed record Tag;

public partial class Video : ObservableObject {
    [ObservableProperty]
    public required partial ObservableCollection<Tag> Tags { get; set; }
}
