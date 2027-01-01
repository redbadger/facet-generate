
indirect public enum GenericEnum: Hashable, Equatable, Sendable {
    case variantA(String)
    case variantB(Int16)
}

indirect public enum GenericEnumUsingGenericEnum: Hashable, Equatable, Sendable {
    case variantC(GenericEnum)
    case variantD([String: String])
}

indirect public enum GenericEnumsUsingStructVariants: Hashable, Equatable, Sendable {
    case variantF(action: String)
    case variantG(action: String, response: UInt32)
    case variantH(nonGeneric: Int32)
    case variantI(vec: [String], action: MyType)
}

public struct MyType: Hashable, Equatable, Sendable {
    public var field1: String
    public var field2: UInt32

    public init(field1: String, field2: UInt32) {
        self.field1 = field1
        self.field2 = field2
    }
}

public struct StructUsingGenericEnum: Hashable, Equatable, Sendable {
    public var enumField: GenericEnum
    public var enumUsingEnum: GenericEnumUsingGenericEnum
    public var structVariants: GenericEnumsUsingStructVariants

    public init(enumField: GenericEnum, enumUsingEnum: GenericEnumUsingGenericEnum, structVariants: GenericEnumsUsingStructVariants) {
        self.enumField = enumField
        self.enumUsingEnum = enumUsingEnum
        self.structVariants = structVariants
    }
}
