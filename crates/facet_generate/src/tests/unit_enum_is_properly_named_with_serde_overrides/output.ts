
/**
 * This is a comment.
 * Continued lovingly here
 */
export type Colors =
    | { kind: "red" }
    | { kind: "blue" }
    | {
        /** Green is a cool color */
        kind: "green-like";
    };

export const colorsRed = (): Colors => ({ kind: "red" });

export const colorsBlue = (): Colors => ({ kind: "blue" });

/** Green is a cool color */
export const colorsGreenLike = (): Colors => ({ kind: "green-like" });

export function matchColors<R>(value: Colors, cases: {
    red: (v: Extract<Colors, { kind: "red" }>) => R;
    blue: (v: Extract<Colors, { kind: "blue" }>) => R;
    "green-like": (v: Extract<Colors, { kind: "green-like" }>) => R;
}): R {
    return cases[value.kind as Colors["kind"]](value as never);
}
