import Feature

indirect public enum Root: Hashable, Equatable, Sendable {
    case feature(Feature.FeatureView)
}
