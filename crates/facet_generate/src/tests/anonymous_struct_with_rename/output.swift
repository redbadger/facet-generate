
indirect public enum AnonymousStructWithRename: Hashable, Equatable, Sendable {
    case list(list: [String])
    case longFieldNames(someLongFieldName: String, and: Bool, butOneMore: [String])
    case kebabCase(anotherList: [String], camelCaseStringField: String, somethingElse: Bool)
}
