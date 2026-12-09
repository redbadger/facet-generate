type Optional<T> = T | null;
type uint16 = number;
type uint32 = number;

export class FooBar {
    constructor (public foo: Optional<uint32>, public bar: OptionalU16) {
    }
}

export class OptionalU16 {
    constructor (public value: Optional<uint16>) {
    }
}
