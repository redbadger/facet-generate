type bool = boolean;

export type SomeEnum =
    | { kind: "AnonymousStruct"; all: bool };

export const someEnumAnonymousStruct = (all: bool): SomeEnum => ({ kind: "AnonymousStruct", all });

export function matchSomeEnum<R>(value: SomeEnum, cases: {
    AnonymousStruct: (v: Extract<SomeEnum, { kind: "AnonymousStruct" }>) => R;
}): R {
    return cases[value.kind as SomeEnum["kind"]](value as never);
}
