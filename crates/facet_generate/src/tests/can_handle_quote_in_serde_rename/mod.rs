use facet::Facet;

/// This is a comment.
#[derive(Facet)]
#[repr(C)]
pub enum Colors {
    #[facet(rename = "Green\"")]
    Green,
}

// facet 0.46.5 does not unescape a `rename` value: it removes each `"` at the ends of the
// literal, so the name of the variant is `Green\`, not `Green"`.
//
// FAULT: typescript: #278 a tag value is written into a string literal with no escape.
// `Green\` gives `"Green\"`, which does not end.
crate::test! {
    Colors for kotlin, swift, csharp
}
