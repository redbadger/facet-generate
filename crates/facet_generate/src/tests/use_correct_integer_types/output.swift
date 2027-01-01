
/// This is a comment.
public struct Foo: Hashable, Equatable, Sendable {
    public var a: Int8
    public var b: Int16
    public var c: Int32
    public var e: UInt8
    public var f: UInt16
    public var g: UInt32

    public init(a: Int8, b: Int16, c: Int32, e: UInt8, f: UInt16, g: UInt32) {
        self.a = a
        self.b = b
        self.c = c
        self.e = e
        self.f = f
        self.g = g
    }
}
