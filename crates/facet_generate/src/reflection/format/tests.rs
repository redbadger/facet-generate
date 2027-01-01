// Copyright (c) Facebook, Inc. and its affiliates
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::{
    collections::{BTreeMap, HashSet},
    string::ToString,
};

use crate::reflection::format::{
    ContainerFormat, Doc, EnumFormat, EnumTagging, Format, FormatHolder, Named, VariantFormat,
};

#[test]
fn test_format_visiting() {
    use Format::*;

    let format = ContainerFormat::Enum(EnumFormat {
        variants: vec![(
            0,
            Named {
                name: "foo".into(),
                doc: Doc::new(),
                value: VariantFormat::Tuple(vec![
                    TypeName("foo".into()),
                    TypeName("bar".into()),
                    Seq(Box::new(TypeName("foo".into()))),
                ]),
            },
        )]
        .into_iter()
        .collect(),
        tagging: EnumTagging::External,
        doc: Doc::new(),
    });
    let mut names = HashSet::new();
    format.visit(&mut |f| {
        if let TypeName(x) = f {
            names.insert(x.format(ToString::to_string, "."));
        }
    });
    assert_eq!(names.len(), 2);
}

#[test]
fn try_visit_returns_the_first_error_and_then_stops() {
    use crate::error::Error;

    let format = Format::Tuple(vec![Format::U8, Format::Str, Format::Bool]);
    let mut seen = vec![];
    let result = format.try_visit(&mut |format| {
        seen.push(format.clone());
        match format {
            Format::Str => Err(Error::UntaggedEnum("first".to_string())),
            Format::Bool => Err(Error::UntaggedEnum("second".to_string())),
            _ => Ok(()),
        }
    });
    assert_eq!(result, Err(Error::UntaggedEnum("first".to_string())));
    assert_eq!(seen, [Format::U8, Format::Str]);

    let mut count = 0;
    let result = format.try_visit(&mut |_| {
        count += 1;
        Ok(())
    });
    assert_eq!(result, Ok(()));
    assert_eq!(count, 4);
}

/// A struct with a doc comment on a field, for the serde round-trip tests.
#[derive(facet::Facet)]
struct RoundTripStruct {
    /// The doc comment of a field.
    field: u32,
    other: String,
}

/// An enum with a doc comment on a variant, for the serde round-trip tests.
#[derive(facet::Facet)]
#[repr(C)]
#[allow(dead_code)]
enum RoundTripEnum {
    /// The doc comment of a variant.
    Unit,
    Struct {
        /// The doc comment of a field in a variant.
        inner: bool,
    },
}

#[test]
fn json_round_trip_keeps_doc_of_field_and_variant() {
    let registry = crate::reflect!(RoundTripStruct, RoundTripEnum).unwrap();
    for format in registry.values() {
        let json = serde_json::to_string(format).unwrap();
        assert!(json.contains("The doc comment of a"));
        let read: ContainerFormat = serde_json::from_str(&json).unwrap();
        assert_eq!(&read, format);
    }
}

#[test]
fn bincode_round_trip_keeps_doc_of_field_and_variant() {
    let registry = crate::reflect!(RoundTripStruct, RoundTripEnum).unwrap();
    let bytes = bincode::serialize(&registry).unwrap();
    let read: crate::Registry = bincode::deserialize(&bytes).unwrap();
    assert_eq!(read, registry);
}

#[test]
fn json_without_doc_reads_as_an_empty_doc() {
    let read: Named<Format> = serde_json::from_str(r#"{"field":"U32"}"#).unwrap();
    assert_eq!(
        read,
        Named {
            name: "field".to_string(),
            doc: Doc::new(),
            value: Format::U32,
        }
    );
}

#[test]
fn enum_format_keeps_its_serialized_form() {
    let format = ContainerFormat::Enum(EnumFormat {
        variants: BTreeMap::new(),
        tagging: EnumTagging::External,
        doc: Doc::new(),
    });

    let json = serde_json::to_string(&format).unwrap();

    assert_eq!(json, r#"{"ENUM":[{},"EXTERNAL",[]]}"#);
    assert_eq!(
        serde_json::from_str::<ContainerFormat>(&json).unwrap(),
        format
    );
}
