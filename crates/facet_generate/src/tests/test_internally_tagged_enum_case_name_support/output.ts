type bool = boolean;
type float32 = number;
type Optional<T> = T | null;
type str = string;
type uint32 = number;

export type AdvancedEnum =
    | { type: "unitVariant" }
    | { type: "A"; field1: str }
    | { type: "otherAnonymousStruct"; field1: uint32; field2: float32 }
    | { type: "B"; field3: Optional<bool> };

export const advancedEnumUnitVariant = (): AdvancedEnum => ({ type: "unitVariant" });

export const advancedEnumA = (field1: str): AdvancedEnum => ({ type: "A", field1 });

export const advancedEnumOtherAnonymousStruct = (field1: uint32, field2: float32): AdvancedEnum => ({ type: "otherAnonymousStruct", field1, field2 });

export const advancedEnumB = (field3: Optional<bool>): AdvancedEnum => ({ type: "B", field3 });

export function matchAdvancedEnum<R>(value: AdvancedEnum, cases: {
    unitVariant: (v: Extract<AdvancedEnum, { type: "unitVariant" }>) => R;
    A: (v: Extract<AdvancedEnum, { type: "A" }>) => R;
    otherAnonymousStruct: (v: Extract<AdvancedEnum, { type: "otherAnonymousStruct" }>) => R;
    B: (v: Extract<AdvancedEnum, { type: "B" }>) => R;
}): R {
    return cases[value.type as AdvancedEnum["type"]](value as never);
}
