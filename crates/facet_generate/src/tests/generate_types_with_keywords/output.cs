using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public abstract record KeywordEnum {
    public sealed record Default() : KeywordEnum;

    public sealed record Case() : KeywordEnum;

    public sealed record Switch(string Value) : KeywordEnum;

    public sealed record Where(int In, string Default) : KeywordEnum {
        public new string Default { get; init; } = Default;
    }
}

/// <summary>
/// A struct whose every field is a keyword in at least one target language.
/// Each language escapes only its own reserved words: `import` is escaped in
/// Swift and TypeScript but is a soft keyword in Kotlin, and `type` is
/// contextual everywhere, so both come through bare where they are legal.
/// </summary>
public partial class KeywordFields : ObservableObject {
    [ObservableProperty]
    public required partial string Default { get; set; }
    [ObservableProperty]
    public required partial int In { get; set; }
    [ObservableProperty]
    public required partial bool Class { get; set; }
    [ObservableProperty]
    public required partial string Object { get; set; }
    [ObservableProperty]
    public required partial bool Static { get; set; }
    [ObservableProperty]
    public required partial string Let { get; set; }
    [ObservableProperty]
    public required partial int When { get; set; }
    [ObservableProperty]
    public required partial bool Is { get; set; }
    [ObservableProperty]
    public required partial string Fun { get; set; }
    [ObservableProperty]
    public required partial string Operator { get; set; }
    [ObservableProperty]
    public required partial string Import { get; set; }
    [ObservableProperty]
    public required partial string Type { get; set; }
    [ObservableProperty]
    public partial string? Function { get; set; }
    /// <summary>
    /// A tuple field: the Swift plugin derives `whereField0` / `whereField1`
    /// locals from this name, which must stay unescaped.
    /// </summary>
    [ObservableProperty]
    public required partial (int, string) Where { get; set; }
}

/// <summary>
/// Newtype struct — its member is named `value`, a Kotlin soft keyword that
/// must not be escaped.
/// </summary>
public partial class KeywordNewType : ObservableObject {
    [ObservableProperty]
    public required partial string Value { get; set; }
}

/// <summary>
/// Tuple struct — its members are named `field0`, `field1`, which are never
/// keywords.
/// </summary>
public partial class KeywordTuple : ObservableObject {
    [ObservableProperty]
    public required partial string Field0 { get; set; }
    [ObservableProperty]
    public required partial int Field1 { get; set; }
}
