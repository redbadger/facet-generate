type int32 = number;
type Seq<T> = T[];
type str = string;

export type AdvancedColors =
    | { type: "str"; content: str }
    | { type: "number"; content: int32 }
    | { type: "number-array"; content: Seq<int32> }
    | { type: "reallyCoolType"; content: ItemDetailsFieldValue };

export const advancedColorsStr = (value: str): AdvancedColors => ({ type: "str", content: value });

export const advancedColorsNumber = (value: int32): AdvancedColors => ({ type: "number", content: value });

export const advancedColorsNumberArray = (value: Seq<int32>): AdvancedColors => ({ type: "number-array", content: value });

export const advancedColorsReallyCoolType = (value: ItemDetailsFieldValue): AdvancedColors => ({ type: "reallyCoolType", content: value });

export function matchAdvancedColors<R>(value: AdvancedColors, cases: {
    str: (v: Extract<AdvancedColors, { type: "str" }>) => R;
    number: (v: Extract<AdvancedColors, { type: "number" }>) => R;
    "number-array": (v: Extract<AdvancedColors, { type: "number-array" }>) => R;
    reallyCoolType: (v: Extract<AdvancedColors, { type: "reallyCoolType" }>) => R;
}): R {
    return cases[value.type as AdvancedColors["type"]](value as never);
}

export class ItemDetailsFieldValue {
    constructor () {
    }
}
