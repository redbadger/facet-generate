
/// This enum has a variant associated with unit data
indirect public enum EnumHasVoidType {
    case hasAUnit(Void)
}

/// This struct has a unit field
public struct StructHasVoidType {
    public var thisIsAUnit: Void

    public init(thisIsAUnit: Void) {
        self.thisIsAUnit = thisIsAUnit
    }
}
