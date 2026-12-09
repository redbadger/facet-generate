using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public abstract record SomeEnum {
    public sealed record AnonymousStruct(bool All) : SomeEnum;
}
