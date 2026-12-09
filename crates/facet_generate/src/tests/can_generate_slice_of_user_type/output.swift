
public struct Tag {
    public init() {
    }
}

public struct Video {
    public var tags: [Tag]

    public init(tags: [Tag]) {
        self.tags = tags
    }
}
