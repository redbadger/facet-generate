
public struct ExplicitlyNamedStruct: Hashable, Equatable, Sendable {
    public var aField: String
    public var anotherField: UInt32

    public init(aField: String, anotherField: UInt32) {
        self.aField = aField
        self.anotherField = anotherField
    }
}

indirect public enum SomeEnum: Hashable, Equatable, Sendable {
    case a
    case b(field1: String)
    case c(field1: UInt32, field2: Float)
    case d(field3: Bool?)
    case e(ExplicitlyNamedStruct)
}
