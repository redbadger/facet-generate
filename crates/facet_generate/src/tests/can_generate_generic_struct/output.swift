
indirect public enum EnumUsingGenericStruct: Hashable, Equatable, Sendable {
    case variantA(GenericStruct)
    case variantB(GenericStructUsingGenericStruct)
}

public struct GenericStruct: Hashable, Equatable, Sendable {
    public var fieldA: String
    public var fieldB: [Float]

    public init(fieldA: String, fieldB: [Float]) {
        self.fieldA = fieldA
        self.fieldB = fieldB
    }
}

public struct GenericStructUsingGenericStruct: Hashable, Equatable, Sendable {
    public var structField: GenericStruct
    public var secondStructField: [Float]

    public init(structField: GenericStruct, secondStructField: [Float]) {
        self.structField = structField
        self.secondStructField = secondStructField
    }
}
