
indirect public enum MoreOptions: Hashable, Equatable, Sendable {
    case news(Bool)
    case exactly(config: String)
    case built(top: MoreOptions)
}

indirect public enum Options: Hashable, Equatable, Sendable {
    case red(Bool)
    case banana(String)
    case vermont(Options)
}
