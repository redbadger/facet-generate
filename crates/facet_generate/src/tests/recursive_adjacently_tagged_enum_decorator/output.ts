type bool = boolean;
type str = string;

export type MoreOptions =
    | { type: "news"; content: bool }
    | { type: "exactly"; content: { config: str; } }
    | { type: "built"; content: { top: MoreOptions; } };

export const moreOptionsNews = (value: bool): MoreOptions => ({ type: "news", content: value });

export const moreOptionsExactly = (config: str): MoreOptions => ({ type: "exactly", content: { config } });

export const moreOptionsBuilt = (top: MoreOptions): MoreOptions => ({ type: "built", content: { top } });

export function matchMoreOptions<R>(value: MoreOptions, cases: {
    news: (v: Extract<MoreOptions, { type: "news" }>) => R;
    exactly: (v: Extract<MoreOptions, { type: "exactly" }>) => R;
    built: (v: Extract<MoreOptions, { type: "built" }>) => R;
}): R {
    return cases[value.type as MoreOptions["type"]](value as never);
}

export type Options =
    | { type: "red"; content: bool }
    | { type: "banana"; content: str }
    | { type: "vermont"; content: Options };

export const optionsRed = (value: bool): Options => ({ type: "red", content: value });

export const optionsBanana = (value: str): Options => ({ type: "banana", content: value });

export const optionsVermont = (value: Options): Options => ({ type: "vermont", content: value });

export function matchOptions<R>(value: Options, cases: {
    red: (v: Extract<Options, { type: "red" }>) => R;
    banana: (v: Extract<Options, { type: "banana" }>) => R;
    vermont: (v: Extract<Options, { type: "vermont" }>) => R;
}): R {
    return cases[value.type as Options["type"]](value as never);
}
