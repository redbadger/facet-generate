// `Int128` and `UInt128` of the standard library need the Swift 6 compiler. An
// older compiler only reports that it cannot find these types, so this file
// gives the reason. The language mode can still be Swift 5.

#if compiler(<6.0)
#error("The Serde runtime of facet_generate needs the Swift 6 compiler (Xcode 16) or later")
#endif
