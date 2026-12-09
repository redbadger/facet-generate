using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

/// <summary>
/// Enum keeping track of who autofilled a field
/// </summary>
public abstract record AutofilledBy {
    /// <summary>
    /// This field was autofilled by us
    /// </summary>
    /// <param name="Uuid">The UUID for the fill</param>
    public sealed record Us(string Uuid) : AutofilledBy;

    /// <summary>
    /// Something else autofilled this field
    /// </summary>
    /// <param name="Uuid">The UUID for the fill</param>
    /// <param name="Thing">Some other thing</param>
    public sealed record SomethingElse(string Uuid, int Thing) : AutofilledBy;
}

/// <summary>
/// This is a comment (yareek sameek wuz here)
/// </summary>
public abstract record EnumWithManyVariants {
    public sealed record UnitVariant() : EnumWithManyVariants;

    public sealed record TupleVariantString(string Value) : EnumWithManyVariants;

    public sealed record AnonVariant(string Uuid) : EnumWithManyVariants;

    public sealed record TupleVariantInt(int Value) : EnumWithManyVariants;

    public sealed record AnotherUnitVariant() : EnumWithManyVariants;

    public sealed record AnotherAnonVariant(string Uuid, int Thing) : EnumWithManyVariants;
}
