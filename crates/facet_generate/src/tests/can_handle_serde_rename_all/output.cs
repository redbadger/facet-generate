using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

/// <summary>
/// This is a Person struct with camelCase rename
/// </summary>
public partial class Person : ObservableObject {
    [ObservableProperty]
    public required partial string FirstName { get; set; }
    [ObservableProperty]
    public required partial string LastName { get; set; }
    [ObservableProperty]
    public required partial byte Age { get; set; }
    [ObservableProperty]
    public required partial int ExtraSpecialField1 { get; set; }
    [ObservableProperty]
    public partial ObservableCollection<string>? ExtraSpecialField2 { get; set; }
}

/// <summary>
/// This is a Person2 struct with `SCREAMING_SNAKE_CASE` rename
/// </summary>
public partial class Person2 : ObservableObject {
    [ObservableProperty]
    public required partial string FirstName { get; set; }
    [ObservableProperty]
    public required partial string LastName { get; set; }
    [ObservableProperty]
    public required partial byte Age { get; set; }
}
