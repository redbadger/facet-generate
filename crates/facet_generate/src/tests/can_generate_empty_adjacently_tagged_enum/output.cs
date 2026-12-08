using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public sealed record NamedEmptyStruct;

public abstract record Test {
    public sealed record NamedEmptyStruct(global::Example.NamedEmptyStruct Value) : Test;

    public sealed record AnonymousEmptyStruct() : Test;

    public sealed record NoStruct() : Test;
}
