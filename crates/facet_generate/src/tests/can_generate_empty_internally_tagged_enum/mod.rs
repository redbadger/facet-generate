use facet::Facet;

#[derive(Facet)]
#[facet(tag = "type")]
#[repr(C)]
pub enum Test {
    AnonymousEmptyStruct {},
    NoStruct,
}

crate::test! {
    Test for kotlin, swift, typescript, csharp
}
