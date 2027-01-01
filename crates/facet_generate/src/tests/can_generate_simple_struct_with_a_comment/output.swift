
public struct Location: Hashable, Equatable, Sendable {
    public init() {
    }
}

/// This is a comment.
public struct Person: Hashable, Equatable, Sendable {
    /// This is another comment
    public var name: String
    public var age: UInt8
    public var info: String?
    public var emails: [String]
    public var location: Location

    public init(name: String, age: UInt8, info: String?, emails: [String], location: Location) {
        self.name = name
        self.age = age
        self.info = info
        self.emails = emails
        self.location = location
    }
}
