type int32 = number;
type Seq<T> = T[];
type str = string;

export type AdvancedColors =
    | { t: "Str"; c: str }
    | { t: "Number"; c: int32 }
    | { t: "NumberArray"; c: Seq<int32> }
    | { t: "ReallyCoolType"; c: ItemDetailsFieldValue }
    | { t: "ArrayReallyCoolType"; c: Seq<ItemDetailsFieldValue> }
    | { t: "DictionaryReallyCoolType"; c: Map<str,ItemDetailsFieldValue> };

export const advancedColorsStr = (value: str): AdvancedColors => ({ t: "Str", c: value });

export const advancedColorsNumber = (value: int32): AdvancedColors => ({ t: "Number", c: value });

export const advancedColorsNumberArray = (value: Seq<int32>): AdvancedColors => ({ t: "NumberArray", c: value });

export const advancedColorsReallyCoolType = (value: ItemDetailsFieldValue): AdvancedColors => ({ t: "ReallyCoolType", c: value });

export const advancedColorsArrayReallyCoolType = (value: Seq<ItemDetailsFieldValue>): AdvancedColors => ({ t: "ArrayReallyCoolType", c: value });

export const advancedColorsDictionaryReallyCoolType = (value: Map<str,ItemDetailsFieldValue>): AdvancedColors => ({ t: "DictionaryReallyCoolType", c: value });

export function matchAdvancedColors<R>(value: AdvancedColors, cases: {
    Str: (v: Extract<AdvancedColors, { t: "Str" }>) => R;
    Number: (v: Extract<AdvancedColors, { t: "Number" }>) => R;
    NumberArray: (v: Extract<AdvancedColors, { t: "NumberArray" }>) => R;
    ReallyCoolType: (v: Extract<AdvancedColors, { t: "ReallyCoolType" }>) => R;
    ArrayReallyCoolType: (v: Extract<AdvancedColors, { t: "ArrayReallyCoolType" }>) => R;
    DictionaryReallyCoolType: (v: Extract<AdvancedColors, { t: "DictionaryReallyCoolType" }>) => R;
}): R {
    return cases[value.t as AdvancedColors["t"]](value as never);
}

export class ItemDetailsFieldValue {
    constructor (public hello: str) {
    }
}
