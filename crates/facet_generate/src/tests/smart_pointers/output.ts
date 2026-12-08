type Seq<T> = T[];
type str = string;

/** This is a comment. */
export class ArcyColors {
    constructor (public blue: str, public green: Seq<str>) {
    }
}

/** This is a comment. */
export type BoxyColors =
    | { type: "Red" }
    | { type: "Blue" }
    | { type: "Green"; content: str };

export const boxyColorsRed = (): BoxyColors => ({ type: "Red" });

export const boxyColorsBlue = (): BoxyColors => ({ type: "Blue" });

export const boxyColorsGreen = (value: str): BoxyColors => ({ type: "Green", content: value });

export function matchBoxyColors<R>(value: BoxyColors, cases: {
    Red: (v: Extract<BoxyColors, { type: "Red" }>) => R;
    Blue: (v: Extract<BoxyColors, { type: "Blue" }>) => R;
    Green: (v: Extract<BoxyColors, { type: "Green" }>) => R;
}): R {
    return cases[value.type as BoxyColors["type"]](value as never);
}

/** This is a comment. */
export class CowyColors {
    constructor (public lifetime: str) {
    }
}

/** This is a comment. */
export class RcyColors {
    constructor (public blue: Seq<str>, public green: str) {
    }
}
