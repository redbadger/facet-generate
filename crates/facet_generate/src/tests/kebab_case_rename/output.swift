
/// This is a comment.
public struct Things: Hashable, Equatable, Sendable {
    public var bla: String
    public var label: String?
    public var labelLeft: String?

    public init(bla: String, label: String?, labelLeft: String?) {
        self.bla = bla
        self.label = label
        self.labelLeft = labelLeft
    }
}
