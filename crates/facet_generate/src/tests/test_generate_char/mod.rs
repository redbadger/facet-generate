use facet::Facet;

#[derive(Facet)]
struct MyType {
    field: char,
}

crate::test! {
    MyType for kotlin, swift, typescript, csharp
}
