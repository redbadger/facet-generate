#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "Diffable should probably be fixed upstream"
)]
use difficient::Diffable;
use facet::Facet;

#[derive(Facet, Clone)]
#[facet(rename_all = "camelCase", tag = "type")]
#[derive(Diffable)]
#[repr(C)]
pub enum InternallyTagged {
    Unit,
    AnonymousStruct { count: isize, bar: String },
    EmptyStruct {},
    Tuple(String),
}

#[derive(Facet, Diffable, Clone)]
#[facet(rename_all = "camelCase")]
#[repr(C)]
pub enum ExternallyTagged {
    AnonymousStruct { count: isize, bar: String },
    Tuple(String),
}

#[derive(Facet, Diffable, Clone)]
#[facet(rename_all = "camelCase")]
#[repr(C)]
pub enum Unit {
    Foo,
    Bar,
}

// Diffable does not support generic type parameters
// #[derive(Facet, Diffable)]
// #[facet(rename_all = "camelCase")]
// #[repr(C)]
// pub enum Generic<T> {
//     AnonymousStruct { count: T },
//     Tuple(T),
// }
