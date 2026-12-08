#![expect(unused)]

use facet::Facet;

#[derive(Facet)]
#[repr(C)]
pub enum SomeEnum {
    AnonymousStruct {
        all: bool,
        #[facet(skip)]
        none: bool,
    },
}
