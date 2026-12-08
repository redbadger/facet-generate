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
crate::test! {
    Colors for kotlin, swift, typescript = "#278", csharp
}
