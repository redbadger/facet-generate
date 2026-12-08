
indirect public enum AdvancedColors {
    case str(String)
    case number(Int32)
    case numberArray([Int32])
    case reallyCoolType(ItemDetailsFieldValue)
}

public struct ItemDetailsFieldValue {
    public init() {
    }
}
