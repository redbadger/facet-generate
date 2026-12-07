using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public abstract record Root {
    public sealed record Feature(Example.Feature.FeatureView Value) : Root;

}
