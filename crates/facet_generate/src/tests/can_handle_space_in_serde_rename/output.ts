type bool = boolean;

export type AdjacentlyTaggedEnum =
    | { name: "Some Variant"; properties: { "Variant Field": bool; } };

export const adjacentlyTaggedEnumSomeVariant = (Variant_Field: bool): AdjacentlyTaggedEnum => ({ name: "Some Variant", properties: { "Variant Field": Variant_Field } });

export function matchAdjacentlyTaggedEnum<R>(value: AdjacentlyTaggedEnum, cases: {
    "Some Variant": (v: Extract<AdjacentlyTaggedEnum, { name: "Some Variant" }>) => R;
}): R {
    return cases[value.name as AdjacentlyTaggedEnum["name"]](value as never);
}

export type ExternallyTaggedEnum =
    | { kind: "Some Variant"; "Variant Field": bool };

export const externallyTaggedEnumSomeVariant = (Variant_Field: bool): ExternallyTaggedEnum => ({ kind: "Some Variant", "Variant Field": Variant_Field });

export function matchExternallyTaggedEnum<R>(value: ExternallyTaggedEnum, cases: {
    "Some Variant": (v: Extract<ExternallyTaggedEnum, { kind: "Some Variant" }>) => R;
}): R {
    return cases[value.kind as ExternallyTaggedEnum["kind"]](value as never);
}

export type InternallyTaggedEnum =
    | { type: "Some Variant"; "Variant Field": bool };

export const internallyTaggedEnumSomeVariant = (Variant_Field: bool): InternallyTaggedEnum => ({ type: "Some Variant", "Variant Field": Variant_Field });

export function matchInternallyTaggedEnum<R>(value: InternallyTaggedEnum, cases: {
    "Some Variant": (v: Extract<InternallyTaggedEnum, { type: "Some Variant" }>) => R;
}): R {
    return cases[value.type as InternallyTaggedEnum["type"]](value as never);
}
