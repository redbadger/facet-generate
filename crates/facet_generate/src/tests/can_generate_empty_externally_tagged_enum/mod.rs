use facet::Facet;

#[derive(Facet)]
pub struct NamedEmptyStruct {}

#[derive(Facet)]
#[repr(C)]
pub enum Test {
    NamedEmptyStruct(NamedEmptyStruct),
    AnonymousEmptyStruct {},
}

crate::test! {
    NamedEmptyStruct, Test for kotlin, swift, typescript, csharp
}
