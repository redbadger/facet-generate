
indirect public enum AdvancedColors: Hashable, Equatable, Sendable {
    case str(String)
    case number(Int32)
    case numberArray([Int32])
    case reallyCoolType(ItemDetailsFieldValue)
}

public struct ItemDetailsFieldValue: Hashable, Equatable, Sendable {
    public init() {
    }
}
