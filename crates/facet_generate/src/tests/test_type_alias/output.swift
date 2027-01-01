
public struct Bar: Hashable, Equatable, Sendable {
    public var value: String

    public init(value: String) {
        self.value = value
    }
}

public struct Foo: Hashable, Equatable, Sendable {
    public var bar: Bar

    public init(bar: Bar) {
        self.bar = bar
    }
}
