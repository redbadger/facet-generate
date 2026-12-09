using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public abstract record AdjacentlyTaggedEnum {
    public sealed record SomeVariant(bool VariantField) : AdjacentlyTaggedEnum;
}

public abstract record ExternallyTaggedEnum {
    public sealed record SomeVariant(bool VariantField) : ExternallyTaggedEnum;
}

public abstract record InternallyTaggedEnum {
    public sealed record SomeVariant(bool VariantField) : InternallyTaggedEnum;
}
