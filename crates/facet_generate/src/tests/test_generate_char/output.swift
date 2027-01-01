
public struct MyType: Hashable, Equatable, Sendable {
    public var field: Character

    public init(field: Character) {
        self.field = field
    }
}
