
public struct NamedEmptyStruct: Hashable, Equatable, Sendable {
    public init() {
    }
}

indirect public enum Test: Hashable, Equatable, Sendable {
    case namedEmptyStruct(NamedEmptyStruct)
    case anonymousEmptyStruct
    case noStruct
}
