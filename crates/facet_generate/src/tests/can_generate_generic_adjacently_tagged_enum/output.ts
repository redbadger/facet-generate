type int16 = number;
type int32 = number;
type Seq<T> = T[];
type str = string;
type uint32 = number;

export type GenericEnum =
    | { type: "VariantA"; content: str }
    | { type: "VariantB"; content: int16 };

export const genericEnumVariantA = (value: str): GenericEnum => ({ type: "VariantA", content: value });

export const genericEnumVariantB = (value: int16): GenericEnum => ({ type: "VariantB", content: value });

export function matchGenericEnum<R>(value: GenericEnum, cases: {
    VariantA: (v: Extract<GenericEnum, { type: "VariantA" }>) => R;
    VariantB: (v: Extract<GenericEnum, { type: "VariantB" }>) => R;
}): R {
    return cases[value.type as GenericEnum["type"]](value as never);
}

export type GenericEnumUsingGenericEnum =
    | { type: "VariantC"; content: GenericEnum }
    | { type: "VariantD"; content: Map<str,str> };

export const genericEnumUsingGenericEnumVariantC = (value: GenericEnum): GenericEnumUsingGenericEnum => ({ type: "VariantC", content: value });

export const genericEnumUsingGenericEnumVariantD = (value: Map<str,str>): GenericEnumUsingGenericEnum => ({ type: "VariantD", content: value });

export function matchGenericEnumUsingGenericEnum<R>(value: GenericEnumUsingGenericEnum, cases: {
    VariantC: (v: Extract<GenericEnumUsingGenericEnum, { type: "VariantC" }>) => R;
    VariantD: (v: Extract<GenericEnumUsingGenericEnum, { type: "VariantD" }>) => R;
}): R {
    return cases[value.type as GenericEnumUsingGenericEnum["type"]](value as never);
}

export type GenericEnumsUsingStructVariants =
    | { type: "VariantF"; content: { action: str; } }
    | { type: "VariantG"; content: { action: str; response: uint32; } }
    | { type: "VariantH"; content: { non_generic: int32; } }
    | { type: "VariantI"; content: { vec: Seq<str>; action: MyType; } };

export const genericEnumsUsingStructVariantsVariantF = (action: str): GenericEnumsUsingStructVariants => ({ type: "VariantF", content: { action } });

export const genericEnumsUsingStructVariantsVariantG = (action: str, response: uint32): GenericEnumsUsingStructVariants => ({ type: "VariantG", content: { action, response } });

export const genericEnumsUsingStructVariantsVariantH = (non_generic: int32): GenericEnumsUsingStructVariants => ({ type: "VariantH", content: { non_generic } });

export const genericEnumsUsingStructVariantsVariantI = (vec: Seq<str>, action: MyType): GenericEnumsUsingStructVariants => ({ type: "VariantI", content: { vec, action } });

export function matchGenericEnumsUsingStructVariants<R>(value: GenericEnumsUsingStructVariants, cases: {
    VariantF: (v: Extract<GenericEnumsUsingStructVariants, { type: "VariantF" }>) => R;
    VariantG: (v: Extract<GenericEnumsUsingStructVariants, { type: "VariantG" }>) => R;
    VariantH: (v: Extract<GenericEnumsUsingStructVariants, { type: "VariantH" }>) => R;
    VariantI: (v: Extract<GenericEnumsUsingStructVariants, { type: "VariantI" }>) => R;
}): R {
    return cases[value.type as GenericEnumsUsingStructVariants["type"]](value as never);
}

export class MyType {
    constructor (public field1: str, public field2: uint32) {
    }
}

export class StructUsingGenericEnum {
    constructor (public enum_field: GenericEnum, public enum_using_enum: GenericEnumUsingGenericEnum, public struct_variants: GenericEnumsUsingStructVariants) {
    }
}
