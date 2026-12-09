
indirect public enum MoreOptions {
    case news(Bool)
    case exactly(config: String)
    case built(top: MoreOptions)
}

indirect public enum Options {
    case red(Bool)
    case banana(String)
    case vermont(Options)
}
