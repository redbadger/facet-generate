#![expect(unused)]

use facet::Facet;

#[derive(Facet)]
#[facet(tag = "type", content = "content")]
#[repr(C)]
pub enum SomeEnum {
    A,
    #[facet(skip)]
    B,
    C(i32),
    #[facet(skip)]
    D(u32),
    #[facet(skip)]
    E,
}

crate::test! {
    SomeEnum for kotlin, swift, typescript, csharp
}
