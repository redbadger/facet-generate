
public struct FooBar: Hashable, Equatable, Sendable {
    public var foo: UInt32?
    public var bar: OptionalU16

    public init(foo: UInt32?, bar: OptionalU16) {
        self.foo = foo
        self.bar = bar
    }
}

public struct OptionalU16: Hashable, Equatable, Sendable {
    public var value: UInt16?

    public init(value: UInt16?) {
        self.value = value
    }
}
