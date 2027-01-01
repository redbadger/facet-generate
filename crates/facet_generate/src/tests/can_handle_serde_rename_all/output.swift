
/// This is a Person struct with camelCase rename
public struct Person: Hashable, Equatable, Sendable {
    public var firstName: String
    public var lastName: String
    public var age: UInt8
    public var extraSpecialField1: Int32
    public var extraSpecialField2: [String]?

    public init(firstName: String, lastName: String, age: UInt8, extraSpecialField1: Int32, extraSpecialField2: [String]?) {
        self.firstName = firstName
        self.lastName = lastName
        self.age = age
        self.extraSpecialField1 = extraSpecialField1
        self.extraSpecialField2 = extraSpecialField2
    }
}

/// This is a Person2 struct with `SCREAMING_SNAKE_CASE` rename
public struct Person2: Hashable, Equatable, Sendable {
    public var firstName: String
    public var lastName: String
    public var age: UInt8

    public init(firstName: String, lastName: String, age: UInt8) {
        self.firstName = firstName
        self.lastName = lastName
        self.age = age
    }
}
