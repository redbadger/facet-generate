import Other

public struct Child: Hashable, Equatable, Sendable {
    public var external: Other.OtherParent

    public init(external: Other.OtherParent) {
        self.external = external
    }
}

indirect public enum Parent: Hashable, Equatable, Sendable {
    case child(Child)
}
