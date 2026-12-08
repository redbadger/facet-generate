type str = string;

export class Bar {
    constructor (public value: str) {
    }
}

export class Foo {
    constructor (public bar: Bar) {
    }
}
