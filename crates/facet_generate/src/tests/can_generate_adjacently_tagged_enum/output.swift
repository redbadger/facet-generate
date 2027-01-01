
/// Enum comment
indirect public enum AdvancedColors: Hashable, Equatable, Sendable {
    case unit
    /// This is a case comment
    case str(String)
    case number(Int32)
    case unsignedNumber(UInt32)
    case numberArray([Int32])
    case testWithAnonymousStruct(a: UInt32, b: UInt32)
    /// Comment on the last element
    case testWithExplicitlyNamedStruct(ExplicitlyNamedStruct)
}

indirect public enum AdvancedColors2: Hashable, Equatable, Sendable {
    /// This is a case comment
    case str(String)
    case number(Int32)
    case numberArray([Int32])
    /// Comment on the last element
    case reallyCoolType(ExplicitlyNamedStruct)
}

/// Struct comment
public struct ExplicitlyNamedStruct: Hashable, Equatable, Sendable {
    /// Field comment
    public var a: UInt32
    public var b: UInt32

    public init(a: UInt32, b: UInt32) {
        self.a = a
        self.b = b
    }
}
