type unit = null;

/** This enum has a variant associated with unit data */
export type EnumHasVoidType =
    | { type: "hasAUnit"; content: unit };

export const enumHasVoidTypeHasAUnit = (value: unit): EnumHasVoidType => ({ type: "hasAUnit", content: value });

export function matchEnumHasVoidType<R>(value: EnumHasVoidType, cases: {
    hasAUnit: (v: Extract<EnumHasVoidType, { type: "hasAUnit" }>) => R;
}): R {
    return cases[value.type as EnumHasVoidType["type"]](value as never);
}

/** This struct has a unit field */
export class StructHasVoidType {
    constructor (public thisIsAUnit: unit) {
    }
}
