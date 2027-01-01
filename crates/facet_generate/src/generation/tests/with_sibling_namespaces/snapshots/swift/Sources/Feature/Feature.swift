import Kit

public struct FeatureView: Hashable, Equatable, Sendable {
    public var rows: [Kit.Row]

    public init(rows: [Kit.Row]) {
        self.rows = rows
    }
}
