import B

public struct Root: Hashable, Equatable, Sendable {
    public var parent: B.Parent

    public init(parent: B.Parent) {
        self.parent = parent
    }
}
