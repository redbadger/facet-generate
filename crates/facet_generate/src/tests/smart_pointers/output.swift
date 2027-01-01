
/// This is a comment.
public struct ArcyColors: Hashable, Equatable, Sendable {
    public var blue: String
    public var green: [String]

    public init(blue: String, green: [String]) {
        self.blue = blue
        self.green = green
    }
}

/// This is a comment.
indirect public enum BoxyColors: Hashable, Equatable, Sendable {
    case red
    case blue
    case green(String)
}

/// This is a comment.
public struct CowyColors: Hashable, Equatable, Sendable {
    public var lifetime: String

    public init(lifetime: String) {
        self.lifetime = lifetime
    }
}

/// This is a comment.
public struct RcyColors: Hashable, Equatable, Sendable {
    public var blue: [String]
    public var green: String

    public init(blue: [String], green: String) {
        self.blue = blue
        self.green = green
    }
}
