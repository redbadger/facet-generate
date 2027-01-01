
public struct OtherType: Hashable, Equatable, Sendable {
    public init() {
    }
}

/// This is a comment.
public struct PersonTwo: Hashable, Equatable, Sendable {
    public var name: String
    public var age: UInt8
    public var extraSpecialFieldOne: Int32
    public var extraSpecialFieldTwo: [String]?
    public var nonStandardDataType: OtherType
    public var nonStandardDataTypeInArray: [OtherType]?

    public init(name: String, age: UInt8, extraSpecialFieldOne: Int32, extraSpecialFieldTwo: [String]?, nonStandardDataType: OtherType, nonStandardDataTypeInArray: [OtherType]?) {
        self.name = name
        self.age = age
        self.extraSpecialFieldOne = extraSpecialFieldOne
        self.extraSpecialFieldTwo = extraSpecialFieldTwo
        self.nonStandardDataType = nonStandardDataType
        self.nonStandardDataTypeInArray = nonStandardDataTypeInArray
    }
}
