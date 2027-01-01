
public struct MyStruct: Hashable, Equatable, Sendable {
    public var a: Int32
    public var c: Int32
    public var d: Int32

    public init(a: Int32, c: Int32, d: Int32) {
        self.a = a
        self.c = c
        self.d = d
    }
}
