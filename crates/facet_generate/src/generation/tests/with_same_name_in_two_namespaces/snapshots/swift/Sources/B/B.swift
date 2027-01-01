import A

public struct Child: Hashable, Equatable, Sendable {
    public var y: UInt8

    public init(y: UInt8) {
        self.y = y
    }
}

public struct Parent: Hashable, Equatable, Sendable {
    public var first: A.Child
    public var second: Child

    public init(first: A.Child, second: Child) {
        self.first = first
        self.second = second
    }
}
