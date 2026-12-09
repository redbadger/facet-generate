use facet::Facet;

#[derive(Facet)]
pub struct MyStruct {
    a: i32,
    #[facet(skip)]
    b: i32,
    c: i32,
    d: i32,
}

crate::test! {
    MyStruct for kotlin, swift, typescript, csharp
}
