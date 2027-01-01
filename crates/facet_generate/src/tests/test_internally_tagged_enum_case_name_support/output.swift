
indirect public enum AdvancedEnum: Hashable, Equatable, Sendable {
    case unitVariant
    case a(field1: String)
    case otherAnonymousStruct(field1: UInt32, field2: Float)
    case b(field3: Bool?)
}
