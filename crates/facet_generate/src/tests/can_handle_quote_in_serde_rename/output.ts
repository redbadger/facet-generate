
/** This is a comment. */
export type Colors =
    | { kind: "Green\\" };

export const colorsGreen = (): Colors => ({ kind: "Green\\" });

export function matchColors<R>(value: Colors, cases: {
    "Green\\": (v: Extract<Colors, { kind: "Green\\" }>) => R;
}): R {
    return cases[value.kind as Colors["kind"]](value as never);
}
