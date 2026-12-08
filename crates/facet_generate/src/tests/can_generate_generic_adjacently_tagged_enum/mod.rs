#![expect(unused)]

use std::collections::HashMap;

use facet::Facet;

// A registry holds one instantiation of each generic type, so each generic
// type here is used with one set of type parameters.

#[derive(Facet)]
#[facet(tag = "type", content = "content")]
#[repr(C)]
pub enum GenericEnum<A, B> {
    VariantA(A),
    VariantB(B),
}

#[derive(Facet)]
#[repr(C)]
pub struct StructUsingGenericEnum {
    enum_field: GenericEnum<String, i16>,
    enum_using_enum: GenericEnumUsingGenericEnum<String>,
    struct_variants: GenericEnumsUsingStructVariants<String, u32>,
}

#[derive(Facet)]
#[facet(tag = "type", content = "content")]
#[repr(C)]
pub enum GenericEnumUsingGenericEnum<T> {
    VariantC(GenericEnum<T, i16>),
    VariantD(HashMap<String, T>),
}

#[derive(Facet)]
#[facet(tag = "type", content = "content")]
#[repr(C)]
pub enum GenericEnumsUsingStructVariants<T, U> {
    VariantF { action: T },
    VariantG { action: T, response: U },
    VariantH { non_generic: i32 },
    VariantI { vec: Vec<T>, action: MyType<T, U> },
}

#[derive(Facet)]
pub struct MyType<T, U> {
    field1: T,
    field2: U,
}

crate::test! {
    StructUsingGenericEnum for kotlin, swift, typescript, csharp
}
