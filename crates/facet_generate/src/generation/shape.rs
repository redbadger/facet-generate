//! The shape of a container or a variant: what kind of type it is, and the
//! members that the generated code declares for it.
//!
//! A newtype and a tuple have no member names in Rust. The generated code
//! names the member of a newtype `value`, and the members of a tuple `field0`,
//! `field1`, and so on. [`Shape::member_refs`] is the one place that writes
//! these names.

use std::{borrow::Cow, collections::BTreeMap};

use crate::reflection::format::{ContainerFormat, Doc, Format, Named, VariantFormat};

/// The shape of a container or a variant, from its format.
///
/// The kind of the shape stays visible after the members are named. So a
/// caller can tell an empty tuple (JSON `[]`) from an empty struct (JSON `{}`)
/// and from a unit (JSON `null`).
#[derive(Debug, Clone, Copy)]
pub(crate) enum Shape<'a> {
    /// A unit struct or a unit variant.
    Unit,
    /// A newtype struct or a newtype variant, with the format that it wraps.
    NewType(&'a Format),
    /// A tuple struct or a tuple variant, with the format of each member.
    Tuple(&'a [Format]),
    /// A struct or a struct variant, with its fields.
    Struct(&'a [Named<Format>]),
    /// An enum, with its variants.
    Enum(&'a BTreeMap<u32, Named<VariantFormat>>),
}

impl<'a> Shape<'a> {
    /// The shape of the container `format`.
    pub(crate) fn of_container(format: &'a ContainerFormat) -> Self {
        match format {
            ContainerFormat::UnitStruct(_) => Self::Unit,
            ContainerFormat::NewTypeStruct(format, _) => Self::NewType(format),
            ContainerFormat::TupleStruct(formats, _) => Self::Tuple(formats),
            ContainerFormat::Struct(fields, _) => Self::Struct(fields),
            ContainerFormat::Enum(variants, _, _) => Self::Enum(variants),
        }
    }

    /// The shape of the variant `format`, or `None` for a placeholder
    /// ([`VariantFormat::Variable`]).
    #[cfg_attr(
        not(any(
            feature = "swift",
            feature = "typescript",
            feature = "kotlin",
            feature = "csharp"
        )),
        allow(dead_code)
    )]
    pub(crate) fn of_variant(format: &'a VariantFormat) -> Option<Self> {
        match format {
            VariantFormat::Variable(_) => None,
            VariantFormat::Unit => Some(Self::Unit),
            VariantFormat::NewType(format) => Some(Self::NewType(format)),
            VariantFormat::Tuple(formats) => Some(Self::Tuple(formats)),
            VariantFormat::Struct(fields) => Some(Self::Struct(fields)),
        }
    }

    /// The name and the format of each member, in order.
    ///
    /// A newtype has one member, `value`. A tuple has one member for each
    /// element, `field0`, `field1`, and so on. A struct has its fields. A unit
    /// and an enum have no members.
    pub(crate) fn member_refs(&self) -> Vec<(Cow<'a, str>, &'a Format)> {
        match *self {
            Self::Unit | Self::Enum(_) => vec![],
            Self::NewType(format) => vec![(Cow::Borrowed("value"), format)],
            Self::Tuple(formats) => formats
                .iter()
                .enumerate()
                .map(|(i, format)| (Cow::Owned(format!("field{i}")), format))
                .collect(),
            Self::Struct(fields) => fields
                .iter()
                .map(|field| (Cow::Borrowed(field.name.as_str()), &field.value))
                .collect(),
        }
    }

    /// The members as [`Named`] formats, with the names of
    /// [`member_refs`](Self::member_refs). The fields of a struct keep their
    /// docs.
    pub(crate) fn members(&self) -> Vec<Named<Format>> {
        match *self {
            Self::Struct(fields) => fields.to_vec(),
            _ => self
                .member_refs()
                .into_iter()
                .map(|(name, format)| Named::new(format, name.into_owned()))
                .collect(),
        }
    }

    /// Whether the generated type has no members: a unit, a tuple with no
    /// elements, or a struct with no fields.
    ///
    /// The kind still tells these apart. An enum is never empty.
    #[cfg_attr(not(any(feature = "kotlin", feature = "swift")), allow(dead_code))]
    pub(crate) fn is_empty(&self) -> bool {
        match self {
            Self::Unit | Self::Tuple([]) | Self::Struct([]) => true,
            Self::NewType(_) | Self::Tuple(_) | Self::Struct(_) | Self::Enum(_) => false,
        }
    }

    /// Whether this is an enum whose variants are all unit variants.
    ///
    /// An enum with no variants counts as one. Any other shape is not.
    pub(crate) fn all_unit(&self) -> bool {
        match self {
            Self::Enum(variants) => variants
                .values()
                .all(|variant| matches!(variant.value, VariantFormat::Unit)),
            _ => false,
        }
    }
}

/// The doc comment of the container `format`.
#[cfg_attr(
    not(any(
        feature = "swift",
        feature = "typescript",
        feature = "kotlin",
        feature = "csharp"
    )),
    allow(dead_code)
)]
pub(crate) const fn container_doc(format: &ContainerFormat) -> &Doc {
    match format {
        ContainerFormat::UnitStruct(doc)
        | ContainerFormat::NewTypeStruct(_, doc)
        | ContainerFormat::TupleStruct(_, doc)
        | ContainerFormat::Struct(_, doc)
        | ContainerFormat::Enum(_, _, doc) => doc,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(shape: &Shape) -> Vec<String> {
        shape
            .member_refs()
            .into_iter()
            .map(|(name, _)| name.into_owned())
            .collect()
    }

    #[test]
    fn a_unit_struct_has_no_members() {
        let format = ContainerFormat::UnitStruct(Doc::new());
        let shape = Shape::of_container(&format);
        assert!(matches!(shape, Shape::Unit));
        assert_eq!(shape.members(), Vec::<Named<Format>>::new());
        assert!(!shape.all_unit());
    }

    #[test]
    fn a_newtype_has_one_member_named_value() {
        let format = ContainerFormat::NewTypeStruct(Box::new(Format::U8), Doc::new());
        let shape = Shape::of_container(&format);
        assert!(matches!(shape, Shape::NewType(Format::U8)));
        assert_eq!(names(&shape), ["value"]);
        assert_eq!(
            shape.members(),
            [Named::new(&Format::U8, "value".to_string())]
        );
    }

    #[test]
    fn a_tuple_has_a_member_for_each_element() {
        let format = VariantFormat::Tuple(vec![Format::U8, Format::Str, Format::Bool]);
        let shape = Shape::of_variant(&format).unwrap();
        assert!(matches!(shape, Shape::Tuple(_)));
        assert_eq!(names(&shape), ["field0", "field1", "field2"]);
        assert_eq!(shape.members()[1].value, Format::Str);
    }

    #[test]
    fn a_one_element_tuple_is_not_a_newtype() {
        let format = VariantFormat::Tuple(vec![Format::U8]);
        let shape = Shape::of_variant(&format).unwrap();
        assert!(matches!(shape, Shape::Tuple(_)));
        assert_eq!(names(&shape), ["field0"]);
    }

    #[test]
    fn an_empty_tuple_stays_a_tuple() {
        let tuple = ContainerFormat::TupleStruct(vec![], Doc::new());
        let empty_struct = ContainerFormat::Struct(vec![], Doc::new());
        assert!(matches!(Shape::of_container(&tuple), Shape::Tuple([])));
        assert!(matches!(
            Shape::of_container(&empty_struct),
            Shape::Struct([])
        ));
        assert_eq!(
            Shape::of_container(&tuple).members(),
            Vec::<Named<Format>>::new()
        );
    }

    #[test]
    fn a_shape_with_no_members_is_empty() {
        let unit = ContainerFormat::UnitStruct(Doc::new());
        let tuple = VariantFormat::Tuple(vec![]);
        let empty_struct = VariantFormat::Struct(vec![]);
        assert!(Shape::of_container(&unit).is_empty());
        assert!(Shape::of_variant(&tuple).unwrap().is_empty());
        assert!(Shape::of_variant(&empty_struct).unwrap().is_empty());

        let newtype = VariantFormat::NewType(Box::new(Format::Unit));
        let pair = VariantFormat::Tuple(vec![Format::U8, Format::U8]);
        let no_variants = ContainerFormat::Enum(
            BTreeMap::new(),
            crate::reflection::format::EnumTagging::External,
            Doc::new(),
        );
        assert!(!Shape::of_variant(&newtype).unwrap().is_empty());
        assert!(!Shape::of_variant(&pair).unwrap().is_empty());
        assert!(!Shape::of_container(&no_variants).is_empty());
    }

    #[test]
    fn a_struct_keeps_its_fields_and_their_docs() {
        let mut field = Named::new(&Format::I32, "count".to_string());
        field.doc = Doc::from(&["How many."][..]);
        let format = VariantFormat::Struct(vec![field.clone()]);
        let shape = Shape::of_variant(&format).unwrap();
        assert_eq!(names(&shape), ["count"]);
        assert_eq!(shape.members(), [field]);
    }

    #[test]
    #[allow(deprecated)]
    fn a_placeholder_variant_has_no_shape() {
        let format = VariantFormat::unknown();
        assert!(Shape::of_variant(&format).is_none());
    }

    #[test]
    fn an_enum_knows_if_all_its_variants_are_unit() {
        let unit = Named::new(&VariantFormat::Unit, "A".to_string());
        let newtype = Named::new(
            &VariantFormat::NewType(Box::new(Format::U8)),
            "B".to_string(),
        );

        let units = ContainerFormat::Enum(
            BTreeMap::from([(0, unit.clone())]),
            crate::reflection::format::EnumTagging::External,
            Doc::new(),
        );
        let mixed = ContainerFormat::Enum(
            BTreeMap::from([(0, unit), (1, newtype)]),
            crate::reflection::format::EnumTagging::External,
            Doc::new(),
        );

        assert!(Shape::of_container(&units).all_unit());
        assert!(!Shape::of_container(&mixed).all_unit());
        assert_eq!(
            Shape::of_container(&mixed).members(),
            Vec::<Named<Format>>::new()
        );
    }
}
