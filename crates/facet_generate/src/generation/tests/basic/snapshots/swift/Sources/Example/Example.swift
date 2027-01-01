
public struct Child: Hashable, Equatable, Sendable {
    public var name: String

    public init(name: String) {
        self.name = name
    }
}

indirect public enum Parent: Hashable, Equatable, Sendable {
    case child(Child)
}
