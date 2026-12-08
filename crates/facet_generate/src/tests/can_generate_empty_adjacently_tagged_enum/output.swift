
public struct NamedEmptyStruct {
    public init() {
    }
}

indirect public enum Test {
    case namedEmptyStruct(NamedEmptyStruct)
    case anonymousEmptyStruct
    case noStruct
}
