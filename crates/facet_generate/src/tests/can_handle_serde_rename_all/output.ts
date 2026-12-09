type int32 = number;
type Optional<T> = T | null;
type Seq<T> = T[];
type str = string;
type uint8 = number;

/** This is a Person struct with camelCase rename */
export class Person {
    constructor (public firstName: str, public lastName: str, public age: uint8, public extraSpecialField1: int32, public extraSpecialField2: Optional<Seq<str>>) {
    }
}

/** This is a Person2 struct with `SCREAMING_SNAKE_CASE` rename */
export class Person2 {
    constructor (public FIRST_NAME: str, public LAST_NAME: str, public AGE: uint8) {
    }
}
