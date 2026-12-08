type float32 = number;
type Seq<T> = T[];
type str = string;

export type EnumUsingGenericStruct =
    | { type: "VariantA"; content: GenericStruct }
    | { type: "VariantB"; content: GenericStructUsingGenericStruct };

export const enumUsingGenericStructVariantA = (value: GenericStruct): EnumUsingGenericStruct => ({ type: "VariantA", content: value });

export const enumUsingGenericStructVariantB = (value: GenericStructUsingGenericStruct): EnumUsingGenericStruct => ({ type: "VariantB", content: value });

export function matchEnumUsingGenericStruct<R>(value: EnumUsingGenericStruct, cases: {
    VariantA: (v: Extract<EnumUsingGenericStruct, { type: "VariantA" }>) => R;
    VariantB: (v: Extract<EnumUsingGenericStruct, { type: "VariantB" }>) => R;
}): R {
    return cases[value.type as EnumUsingGenericStruct["type"]](value as never);
}

export class GenericStruct {
    constructor (public field_a: str, public field_b: Seq<float32>) {
    }
}

export class GenericStructUsingGenericStruct {
    constructor (public struct_field: GenericStruct, public second_struct_field: Seq<float32>) {
    }
}
