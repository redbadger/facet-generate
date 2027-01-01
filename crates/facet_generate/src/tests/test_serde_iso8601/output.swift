
public struct Foo: Hashable, Equatable, Sendable {
    public var time: String

    public init(time: String) {
        self.time = time
    }
}
