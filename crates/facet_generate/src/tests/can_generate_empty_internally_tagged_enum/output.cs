using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public abstract record Test {
    public sealed record AnonymousEmptyStruct() : Test;

    public sealed record NoStruct() : Test;
}
