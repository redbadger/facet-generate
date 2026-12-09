use facet::Facet;

/// This struct has a unit field
#[derive(Default, Facet)]
#[facet(default, rename_all = "camelCase")]
struct StructHasVoidType {
    this_is_a_unit: (),
}

/// This enum has a variant associated with unit data
#[derive(Facet)]
#[facet(default, rename_all = "camelCase", tag = "type", content = "content")]
#[repr(C)]
enum EnumHasVoidType {
    HasAUnit(()),
}

impl Default for EnumHasVoidType {
    fn default() -> Self {
        Self::HasAUnit(())
    }
}

crate::test! {
    StructHasVoidType, EnumHasVoidType for kotlin, swift, typescript, csharp
}
