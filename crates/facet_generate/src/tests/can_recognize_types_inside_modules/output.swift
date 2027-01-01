
public struct A: Hashable, Equatable, Sendable {
    public var field: UInt32

    public init(field: UInt32) {
        self.field = field
    }
}

public struct AB: Hashable, Equatable, Sendable {
    public var field: UInt32

    public init(field: UInt32) {
        self.field = field
    }
}

public struct ABC: Hashable, Equatable, Sendable {
    public var field: UInt32

    public init(field: UInt32) {
        self.field = field
    }
}

public struct OutsideOfModules: Hashable, Equatable, Sendable {
    public var field: UInt32

    public init(field: UInt32) {
        self.field = field
    }
}
