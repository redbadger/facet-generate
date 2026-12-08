#![expect(unused)]

use facet::Facet;

// A registry holds one instantiation of each generic type, so each generic
// type here is used with one set of type parameters.

#[derive(Facet)]
pub struct GenericStruct<A, B> {
    field_a: A,
    field_b: Vec<B>,
}

#[derive(Facet)]
#[facet(tag = "type", content = "content")]
#[repr(C)]
pub enum EnumUsingGenericStruct {
    VariantA(GenericStruct<String, f32>),
    VariantB(GenericStructUsingGenericStruct<f32>),
}

#[derive(Facet)]
pub struct GenericStructUsingGenericStruct<T> {
    struct_field: GenericStruct<String, T>,
    second_struct_field: Vec<T>,
}

crate::test! {
    EnumUsingGenericStruct for kotlin, swift, typescript, csharp
}
