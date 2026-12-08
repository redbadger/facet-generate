
public struct Bar {
    public var value: String

    public init(value: String) {
        self.value = value
    }
}

public struct Foo {
    public var bar: Bar

    public init(bar: Bar) {
        self.bar = bar
    }
}
