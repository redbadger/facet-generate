
/// Enum keeping track of who autofilled a field
indirect public enum AutofilledBy: Hashable, Equatable, Sendable {
    /// This field was autofilled by us
    ///
    /// - Parameters:
    ///   - uuid: The UUID for the fill
    case us(uuid: String)
    /// Something else autofilled this field
    ///
    /// - Parameters:
    ///   - uuid: The UUID for the fill
    ///   - thing: Some other thing
    case somethingElse(uuid: String, thing: Int32)
}

/// This is a comment (yareek sameek wuz here)
indirect public enum EnumWithManyVariants: Hashable, Equatable, Sendable {
    case unitVariant
    case tupleVariantString(String)
    case anonVariant(uuid: String)
    case tupleVariantInt(Int32)
    case anotherUnitVariant
    case anotherAnonVariant(uuid: String, thing: Int32)
}
