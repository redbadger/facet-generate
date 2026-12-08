using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public abstract record MoreOptions {
    public sealed record News(bool Value) : MoreOptions;

    public sealed record Exactly(string Config) : MoreOptions;

    public sealed record Built(MoreOptions Top) : MoreOptions;
}

public abstract record Options {
    public sealed record Red(bool Value) : Options;

    public sealed record Banana(string Value) : Options;

    public sealed record Vermont(Options Value) : Options;
}
