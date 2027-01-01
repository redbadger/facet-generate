
public struct Tag: Hashable, Equatable, Sendable {
    public init() {
    }
}

public struct Video: Hashable, Equatable, Sendable {
    public var tags: [Tag]

    public init(tags: [Tag]) {
        self.tags = tags
    }
}
