type int32 = number;
type Optional<T> = T | null;
type Seq<T> = T[];
type str = string;
type uint8 = number;

export class OtherType {
    constructor () {
    }
}

/** This is a comment. */
export class PersonTwo {
    constructor (public name: str, public age: uint8, public extraSpecialFieldOne: int32, public extraSpecialFieldTwo: Optional<Seq<str>>, public nonStandardDataType: OtherType, public nonStandardDataTypeInArray: Optional<Seq<OtherType>>) {
    }
}
