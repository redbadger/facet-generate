
/// This enum has a variant associated with unit data
indirect public enum EnumHasVoidType: Sendable {
    case hasAUnit(Void)
}

/// This struct has a unit field
public struct StructHasVoidType: Sendable {
    public var thisIsAUnit: Void

    public init(thisIsAUnit: Void) {
        self.thisIsAUnit = thisIsAUnit
    }
}
