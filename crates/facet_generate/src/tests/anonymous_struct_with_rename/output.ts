type bool = boolean;
type Seq<T> = T[];
type str = string;

export type AnonymousStructWithRename =
    | { type: "list"; content: { list: Seq<str>; } }
    | { type: "longFieldNames"; content: { some_long_field_name: str; and: bool; but_one_more: Seq<str>; } }
    | { type: "kebabCase"; content: { "another-list": Seq<str>; camelCaseStringField: str; "something-else": bool; } };

export const anonymousStructWithRenameList = (list: Seq<str>): AnonymousStructWithRename => ({ type: "list", content: { list } });

export const anonymousStructWithRenameLongFieldNames = (some_long_field_name: str, and: bool, but_one_more: Seq<str>): AnonymousStructWithRename => ({ type: "longFieldNames", content: { some_long_field_name, and, but_one_more } });

export const anonymousStructWithRenameKebabCase = (another_list: Seq<str>, camelCaseStringField: str, something_else: bool): AnonymousStructWithRename => ({ type: "kebabCase", content: { "another-list": another_list, camelCaseStringField, "something-else": something_else } });

export function matchAnonymousStructWithRename<R>(value: AnonymousStructWithRename, cases: {
    list: (v: Extract<AnonymousStructWithRename, { type: "list" }>) => R;
    longFieldNames: (v: Extract<AnonymousStructWithRename, { type: "longFieldNames" }>) => R;
    kebabCase: (v: Extract<AnonymousStructWithRename, { type: "kebabCase" }>) => R;
}): R {
    return cases[value.type as AnonymousStructWithRename["type"]](value as never);
}
