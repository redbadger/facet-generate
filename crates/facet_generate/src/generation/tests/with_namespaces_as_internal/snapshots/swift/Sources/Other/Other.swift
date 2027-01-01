
public struct OtherChild: Hashable, Equatable, Sendable {
    public var name: String

    public init(name: String) {
        self.name = name
    }
}

indirect public enum OtherParent: Hashable, Equatable, Sendable {
    case child(OtherChild)
}
