
indirect public enum AdvancedColors: Hashable, Equatable, Sendable {
    case str(String)
    case number(Int32)
    case numberArray([Int32])
    case reallyCoolType(ItemDetailsFieldValue)
    case arrayReallyCoolType([ItemDetailsFieldValue])
    case dictionaryReallyCoolType([String: ItemDetailsFieldValue])
}

public struct ItemDetailsFieldValue: Hashable, Equatable, Sendable {
    public var hello: String

    public init(hello: String) {
        self.hello = hello
    }
}
