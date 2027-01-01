
indirect public enum SomeEnum: Hashable, Equatable, Sendable {
    case a(field1: String)
    case b(field1: UInt32, field2: Float)
    case c(field3: Bool?)
    case d(UInt32)
    case e(SomeNamedStruct)
    case f(SomeNamedStruct?)
}

public struct SomeNamedStruct: Hashable, Equatable, Sendable {
    public var aField: String
    public var anotherField: UInt32

    public init(aField: String, anotherField: UInt32) {
        self.aField = aField
        self.anotherField = anotherField
    }
}

indirect public enum SomeResult: Hashable, Equatable, Sendable {
    case ok(UInt32)
    case error(String)
}
