
public struct CustomType: Hashable, Equatable, Sendable {
    public init() {
    }
}

public struct Types: Hashable, Equatable, Sendable {
    public var s: String
    public var staticS: String
    public var int8: Int8
    public var float: Float
    public var double: Double
    public var array: [String]
    public var fixedLengthArray: [String]
    public var dictionary: [String: Int32]
    public var optionalDictionary: [String: Int32]?
    public var customType: CustomType

    public init(s: String, staticS: String, int8: Int8, float: Float, double: Double, array: [String], fixedLengthArray: [String], dictionary: [String: Int32], optionalDictionary: [String: Int32]?, customType: CustomType) {
        self.s = s
        self.staticS = staticS
        self.int8 = int8
        self.float = float
        self.double = double
        self.array = array
        self.fixedLengthArray = fixedLengthArray
        self.dictionary = dictionary
        self.optionalDictionary = optionalDictionary
        self.customType = customType
    }
}
