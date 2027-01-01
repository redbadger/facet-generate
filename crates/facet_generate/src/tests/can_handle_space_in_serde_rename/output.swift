
indirect public enum AdjacentlyTaggedEnum: Hashable, Equatable, Sendable {
    case someVariant(variantField: Bool)
}

indirect public enum ExternallyTaggedEnum: Hashable, Equatable, Sendable {
    case someVariant(variantField: Bool)
}

indirect public enum InternallyTaggedEnum: Hashable, Equatable, Sendable {
    case someVariant(variantField: Bool)
}
