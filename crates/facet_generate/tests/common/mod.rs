#![allow(
    clippy::must_use_candidate,
    clippy::missing_panics_doc,
    clippy::unsafe_derive_deserialize
)]

use std::collections::BTreeMap;

use facet::Facet;
use maplit::btreemap;
use serde::{Deserialize, Serialize};

use facet_generate as fg;
use facet_generate::{Registry, reflect};

// Simple data formats used to create and test values in each language.
#[allow(clippy::unsafe_derive_deserialize)]
#[derive(Facet, Serialize, Deserialize)]
pub struct Test {
    pub a: Vec<u32>,
    pub b: (i64, u64),
    pub c: Choice,
}

#[derive(Facet, Serialize, Deserialize)]
#[repr(C)]
pub enum Choice {
    A,
    B(u64),
    C { x: u8 },
}

pub fn get_simple_registry() -> Registry {
    reflect!(Test).unwrap()
}

// More complex data format used to test re-serialization and basic fuzzing.
#[derive(Facet, Debug, Serialize, Deserialize, PartialEq)]
#[repr(C)]
pub enum SerdeData {
    PrimitiveTypes(PrimitiveTypes),
    OtherTypes(OtherTypes),
    UnitVariant,
    NewTypeVariant(String),
    TupleVariant(u32, u64),
    StructVariant {
        f0: UnitStruct,
        f1: NewTypeStruct,
        f2: TupleStruct,
        f3: Struct,
    },
    ListWithMutualRecursion(List<Box<Self>>),
    TreeWithMutualRecursion(Tree<Box<Self>>),
    TupleArray([u32; 3]),
    UnitVector(Vec<()>),
    SimpleList(SimpleList),
    CStyleEnum(CStyleEnum),
    #[allow(clippy::zero_sized_map_values)]
    ComplexMap(BTreeMap<([u32; 2], [u8; 4]), ()>),
    // TODO: Facet has a problem with empty tuple variants
    // EmptyTupleVariant(),
    EmptyStructVariant {},
}

#[allow(clippy::unsafe_derive_deserialize)]
#[derive(Facet, Debug, Serialize, Deserialize, PartialEq)]
#[allow(clippy::struct_field_names)]
pub struct PrimitiveTypes {
    f_bool: bool,
    f_u8: u8,
    f_u16: u16,
    f_u32: u32,
    f_u64: u64,
    f_u128: u128,
    f_i8: i8,
    f_i16: i16,
    f_i32: i32,
    f_i64: i64,
    f_i128: i128,
    // The following types are not supported by our bincode runtime, therefore
    // we don't populate them for testing.
    f_f32: Option<f32>,
    f_f64: Option<f64>,
    f_char: Option<char>,
}

#[allow(clippy::unsafe_derive_deserialize)]
#[derive(Facet, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[allow(clippy::struct_field_names)]
pub struct OtherTypes {
    f_string: String,
    #[facet(fg::bytes)]
    f_bytes: Vec<u8>,
    f_option: Option<Struct>,
    f_unit: (),
    f_seq: Vec<Struct>,
    f_opt_seq: Option<Vec<i32>>,
    f_tuple: (u8, u16),
    f_stringmap: BTreeMap<String, u32>,
    #[allow(clippy::zero_sized_map_values)]
    f_intset: BTreeMap<u64, ()>, // Avoiding BTreeSet because Serde treats them as sequences.
    f_nested_seq: Vec<Vec<Struct>>,
}

#[allow(clippy::unsafe_derive_deserialize)]
#[derive(Facet, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct UnitStruct;

#[allow(clippy::unsafe_derive_deserialize)]
#[derive(Facet, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct NewTypeStruct(u64);

#[allow(clippy::unsafe_derive_deserialize)]
#[derive(Facet, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TupleStruct(u32, u64);

#[allow(clippy::unsafe_derive_deserialize)]
#[derive(Facet, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Struct {
    x: u32,
    y: u64,
}

#[derive(Facet, Debug, Serialize, Deserialize, PartialEq)]
#[repr(C)]
pub enum List<T> {
    Empty,
    Node(T, Box<Self>),
}

#[derive(Facet, Debug, Serialize, Deserialize, PartialEq)]
pub struct Tree<T> {
    value: T,
    children: Vec<Self>,
}

#[allow(clippy::unsafe_derive_deserialize)]
#[derive(Facet, Debug, Serialize, Deserialize, PartialEq)]
pub struct SimpleList(pub Option<Box<Self>>);

#[derive(Facet, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[repr(C)]
pub enum CStyleEnum {
    A,
    B,
    C,
    D,
    E = 10,
}

/// The registry corresponding to the test data structures above.
pub fn get_registry() -> Registry {
    reflect!(SerdeData).unwrap()
}

/// Manually generate sample values.
#[allow(clippy::too_many_lines)]
pub fn get_sample_values() -> Vec<SerdeData> {
    let v0 = SerdeData::PrimitiveTypes(PrimitiveTypes {
        f_bool: false,
        f_u8: 6,
        f_u16: 5,
        f_u32: 4,
        f_u64: 3,
        f_u128: 2,
        f_i8: 1,
        f_i16: 0,
        f_i32: -1,
        f_i64: -2,
        f_i128: -3,
        f_f32: Some(0.4),
        f_f64: Some(35.21),
        f_char: None,
    });

    let v1 = SerdeData::PrimitiveTypes(PrimitiveTypes {
        f_bool: true,
        f_u8: u8::MAX,
        f_u16: u16::MAX,
        f_u32: u32::MAX,
        f_u64: u64::MAX,
        f_u128: u128::MAX,
        f_i8: i8::MIN,
        f_i16: i16::MIN,
        f_i32: i32::MIN,
        f_i64: i64::MIN,
        f_i128: i128::MIN,
        f_f32: Some(-4111.0),
        f_f64: Some(-0.0021),
        f_char: None,
    });

    let v2 = SerdeData::OtherTypes(OtherTypes {
        f_string: "test".to_string(),
        f_bytes: b"bytes".to_vec(),
        f_option: Some(Struct { x: 2, y: 3 }),
        f_unit: (),
        f_seq: vec![Struct { x: 1, y: 3 }],
        f_opt_seq: Some(vec![1]),
        f_tuple: (4, 5),
        f_stringmap: btreemap! {"foo".to_string() => 1},
        #[allow(clippy::zero_sized_map_values)]
        f_intset: BTreeMap::new(),
        f_nested_seq: vec![
            vec![Struct { x: 4, y: 5 }, Struct { x: 6, y: 7 }],
            vec![Struct { x: 8, y: 9 }],
        ],
    });

    let v2bis = SerdeData::OtherTypes(OtherTypes {
        f_string: String::new(),
        f_bytes: b"".to_vec(),
        f_option: None,
        f_unit: (),
        f_seq: Vec::new(),
        f_opt_seq: None,
        f_tuple: (4, 5),
        f_stringmap: BTreeMap::new(),
        f_intset: btreemap! {64 => ()},
        f_nested_seq: vec![],
    });

    let v2ter = SerdeData::OtherTypes(OtherTypes {
        f_string: String::new(),
        f_bytes: vec![1u8; 129],
        f_option: None,
        f_unit: (),
        f_seq: Vec::new(),
        f_opt_seq: None,
        f_tuple: (4, 5),
        f_stringmap: BTreeMap::new(),
        #[allow(clippy::zero_sized_map_values)]
        f_intset: BTreeMap::new(),
        f_nested_seq: vec![],
    });

    let v3 = SerdeData::UnitVariant;

    let v4 =
        SerdeData::NewTypeVariant("test.\u{10348}.\u{00a2}\u{0939}\u{20ac}\u{d55c}..".to_string());

    let v5 = SerdeData::TupleVariant(3, 6);

    let v6 = SerdeData::StructVariant {
        f0: UnitStruct,
        f1: NewTypeStruct(1),
        f2: TupleStruct(2, 3),
        f3: Struct { x: 4, y: 5 },
    };

    let v7 = SerdeData::ListWithMutualRecursion(List::Empty);

    let v8 = SerdeData::TreeWithMutualRecursion(Tree {
        value: Box::new(SerdeData::PrimitiveTypes(PrimitiveTypes {
            f_bool: false,
            f_u8: 0,
            f_u16: 1,
            f_u32: 2,
            f_u64: 3,
            f_u128: 4,
            f_i8: 5,
            f_i16: 6,
            f_i32: 7,
            f_i64: 8,
            f_i128: 9,
            f_f32: None,
            f_f64: None,
            f_char: None,
        })),
        children: vec![Tree {
            value: Box::new(SerdeData::PrimitiveTypes(PrimitiveTypes {
                f_bool: false,
                f_u8: 0,
                f_u16: 0,
                f_u32: 0,
                f_u64: 0,
                f_u128: 0,
                f_i8: 0,
                f_i16: 0,
                f_i32: 0,
                f_i64: 0,
                f_i128: 0,
                f_f32: None,
                f_f64: None,
                f_char: None,
            })),
            children: vec![],
        }],
    });

    let v9 = SerdeData::TupleArray([0, 2, 3]);

    let v10 = SerdeData::UnitVector(vec![(); 1000]);

    let v11 = SerdeData::SimpleList(SimpleList(Some(Box::new(SimpleList(None)))));

    let v12 = SerdeData::CStyleEnum(CStyleEnum::C);

    let v13 = SerdeData::ComplexMap(btreemap! { ([1,2], [3,4,5,6]) => ()});

    // let v14 = SerdeData::EmptyTupleVariant();
    let v15 = SerdeData::EmptyStructVariant {};

    vec![
        v0, v1, v2, v2bis, v2ter, v3, v4, v5, v6, v7, v8, v9, v10, v11, v12, v13, //v14,
        v15,
    ]
}

#[cfg(test)]
// Used to test limits on "container depth".
#[must_use]
pub fn get_sample_value_with_container_depth(depth: usize) -> Option<SerdeData> {
    if depth < 2 {
        return None;
    }
    let mut list = List::Empty;
    for _ in 2..depth {
        list = List::Node(Box::new(SerdeData::UnitVariant), Box::new(list));
    }
    Some(SerdeData::ListWithMutualRecursion(list))
}

#[cfg(test)]
// Used to test limits on "container depth".
#[must_use]
pub fn get_alternate_sample_value_with_container_depth(depth: usize) -> Option<SerdeData> {
    if depth < 2 {
        return None;
    }
    let mut list = SimpleList(None);
    for _ in 2..depth {
        list = SimpleList(Some(Box::new(list)));
    }
    Some(SerdeData::SimpleList(list))
}

#[cfg(test)]
// Used to test limits on sequence lengths and container depth.
#[must_use]
pub fn get_sample_value_with_long_sequence(length: usize) -> SerdeData {
    SerdeData::UnitVector(vec![(); length])
}

/// Serialize each sample value with bincode, returning the serialized bytes.
pub fn get_positive_samples() -> Vec<Vec<u8>> {
    get_sample_values()
        .iter()
        .map(|v| bincode::serialize(v).unwrap())
        .collect()
}

/// Construct serialized bytes for a list with the given container depth.
/// Bytes are constructed directly to allow testing depths outside normal limits.
pub fn get_sample_with_container_depth(depth: usize) -> Option<Vec<u8>> {
    if depth < 2 {
        return None;
    }
    let mut e = bincode::serialize::<List<SerdeData>>(&List::Empty).unwrap();

    let f0 = bincode::serialize(&List::Node(
        Box::new(SerdeData::UnitVariant),
        Box::new(List::Empty),
    ))
    .unwrap();
    let node = f0[..f0.len() - e.len()].to_vec();

    let h0 = bincode::serialize(&SerdeData::ListWithMutualRecursion(List::Empty)).unwrap();
    let mut result = h0[..h0.len() - e.len()].to_vec();

    for _ in 2..depth {
        result.append(&mut node.clone());
    }
    result.append(&mut e);
    Some(result)
}

/// Construct serialized bytes for a `SimpleList` with the given container depth.
/// Bytes are constructed directly to allow testing depths outside normal limits.
pub fn get_alternate_sample_with_container_depth(depth: usize) -> Option<Vec<u8>> {
    if depth < 2 {
        return None;
    }
    let mut e = bincode::serialize::<SimpleList>(&SimpleList(None)).unwrap();

    let f0 = bincode::serialize(&SimpleList(Some(Box::new(SimpleList(None))))).unwrap();
    let node = f0[..f0.len() - e.len()].to_vec();

    let h0 = bincode::serialize(&SerdeData::SimpleList(SimpleList(None))).unwrap();
    let mut result = h0[..h0.len() - e.len()].to_vec();

    for _ in 2..depth {
        result.append(&mut node.clone());
    }
    result.append(&mut e);
    Some(result)
}

/// Construct serialized bytes for a `UnitVector` with the given length.
/// Bytes are constructed directly to allow testing lengths outside normal limits.
pub fn get_sample_with_long_sequence(length: usize) -> Vec<u8> {
    let e = bincode::serialize::<Vec<()>>(&Vec::new()).unwrap();
    let f0 = bincode::serialize(&SerdeData::UnitVector(Vec::new())).unwrap();
    let mut result = f0[..f0.len() - e.len()].to_vec();
    result.append(&mut bincode::serialize(&(length as u64)).unwrap());
    result
}

// ---------------------------------------------------------------------------
// Swift-compatible test fixture
//
// `SerdeData` includes `ComplexMap(BTreeMap<([u32; 2], [u8; 4]), ()>)` whose
// key is a native tuple — valid in Rust but not representable as a Swift
// `Dictionary` key (native tuples do not conform to `Hashable`).
//
// `SwiftSerdeData` covers the same surface area without that variant.
// `SwiftSimpleList` is a recursive struct; it compiles in Swift because the
// emitter generates `@Indirect` for the recursive field.
// ---------------------------------------------------------------------------

#[derive(Facet, Debug, Serialize, Deserialize, PartialEq)]
#[repr(C)]
#[allow(dead_code)]
pub enum SwiftSerdeData {
    PrimitiveTypes(SwiftPrimitiveTypes),
    OtherTypes(SwiftOtherTypes),
    UnitVariant,
    NewTypeVariant(String),
    TupleVariant(u32, u64),
    StructVariant {
        f0: SwiftUnitStruct,
        f1: SwiftNewTypeStruct,
        f2: SwiftTupleStruct,
        f3: SwiftStruct,
    },
    ListWithMutualRecursion(SwiftList<Box<Self>>),
    TreeWithMutualRecursion(Tree<Box<Self>>),
    TupleArray([u32; 3]),
    UnitVector(Vec<()>),
    SimpleList(SwiftSimpleList),
    EmptyStructVariant {},
}

#[allow(dead_code)]
#[derive(Facet, Debug, Serialize, Deserialize, PartialEq)]
#[allow(clippy::struct_field_names)]
pub struct SwiftPrimitiveTypes {
    pub f_bool: bool,
    pub f_u8: u8,
    pub f_u16: u16,
    pub f_u32: u32,
    pub f_u64: u64,
    pub f_u128: u128,
    pub f_i8: i8,
    pub f_i16: i16,
    pub f_i32: i32,
    pub f_i64: i64,
    pub f_i128: i128,
    pub f_f32: Option<f32>,
    pub f_f64: Option<f64>,
    pub f_char: Option<char>,
}

#[allow(dead_code)]
#[derive(Facet, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[allow(clippy::struct_field_names)]
pub struct SwiftOtherTypes {
    pub f_string: String,
    #[facet(fg::bytes)]
    pub f_bytes: Vec<u8>,
    pub f_option: Option<SwiftStruct>,
    pub f_unit: (),
    pub f_seq: Vec<SwiftStruct>,
    pub f_opt_seq: Option<Vec<i32>>,
    pub f_tuple: (u8, u16),
    pub f_stringmap: BTreeMap<String, u32>,
    pub f_nested_seq: Vec<Vec<SwiftStruct>>,
}

#[allow(dead_code)]
#[derive(Facet, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SwiftUnitStruct;

#[allow(dead_code)]
#[derive(Facet, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SwiftNewTypeStruct(pub u64);

#[allow(dead_code)]
#[derive(Facet, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SwiftTupleStruct(pub u32, pub u64);

#[allow(dead_code)]
#[derive(Facet, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SwiftStruct {
    pub x: u32,
    pub y: u64,
}

#[derive(Facet, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[repr(C)]
#[allow(dead_code)]
pub enum SwiftList<T> {
    Empty,
    Node(T, Box<Self>),
}

#[allow(dead_code)]
#[derive(Facet, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SwiftSimpleList(pub Option<Box<Self>>);

// ---------------------------------------------------------------------------
// Tuple fixtures
// ---------------------------------------------------------------------------

/// Tuples of four to twelve elements (#129): bare, nested in each other and
/// in pairs, and held by a list, an option, a map and an enum variant.
#[allow(clippy::type_complexity)]
#[derive(Facet, Serialize, Deserialize, Debug, PartialEq)]
pub struct WideTuples {
    pub four: (u8, i32, String, bool),
    pub six: (u8, u16, u32, u64, i8, i16),
    pub seven: (String, u8, bool, Option<u32>, Vec<i64>, f64, (u8, u16)),
    pub twelve: (u8, u16, u32, u64, i8, i16, i32, i64, f32, f64, bool, String),
    pub nested: (u8, u8, u8, (String, bool, i32, u64)),
    pub in_pair: (String, (u8, u8, u8, u8, u8, u8)),
    pub list: Vec<(u32, u32, u32, u32)>,
    pub maybe: Option<(bool, String, u8, u16, u32, u64, i64)>,
    pub keyed: BTreeMap<String, (i8, i16, i32, i64, u8)>,
    pub choices: Vec<WideChoice>,
}

/// Eleven elements and a 4-tuple.
pub type NestedTwelve = (
    i8,
    i8,
    i8,
    i8,
    i8,
    i8,
    i8,
    i8,
    i8,
    i8,
    i8,
    (String, u8, u8, u8),
);

#[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum WideChoice {
    Narrow,
    Wide((u8, u16, u32, u64)),
    Wider { twelve: NestedTwelve },
}

/// Returns a registry containing only [`WideTuples`] and the types it holds.
pub fn get_wide_tuples_registry() -> Registry {
    reflect!(WideTuples).unwrap()
}

/// A sample [`WideTuples`], with every element distinct from its neighbours
/// so that a transposition would show.
pub fn wide_tuples_sample() -> WideTuples {
    WideTuples {
        four: (1, -2, "three".to_string(), true),
        six: (1, 2, 3, 4, -5, -6),
        seven: ("s".to_string(), 7, false, Some(9), vec![-1, 2], 1.5, (3, 4)),
        twelve: (
            1,
            2,
            3,
            u64::MAX,
            -5,
            -6,
            -7,
            i64::MIN,
            2.5,
            -0.25,
            true,
            "twelve".to_string(),
        ),
        nested: (1, 2, 3, ("four".to_string(), false, -5, 6)),
        in_pair: ("pair".to_string(), (1, 2, 3, 4, 5, 6)),
        list: vec![(1, 2, 3, 4), (5, 6, 7, 8)],
        maybe: Some((true, "maybe".to_string(), 1, 2, 3, 4, -5)),
        keyed: BTreeMap::from([("key".to_string(), (-1, -2, -3, -4, 5))]),
        choices: vec![
            WideChoice::Narrow,
            WideChoice::Wide((1, 2, 3, 4)),
            WideChoice::Wider {
                twelve: (
                    1,
                    2,
                    3,
                    4,
                    5,
                    6,
                    7,
                    8,
                    9,
                    10,
                    11,
                    ("x".to_string(), 1, 2, 3),
                ),
            },
        ],
    }
}

// ---------------------------------------------------------------------------
// UUID round-trip fixtures
// ---------------------------------------------------------------------------

/// Two well-known RFC 4122 UUIDs used as pinned test vectors.
/// Using `uuid!` gives a compile-time constant so the bytes are deterministic.
pub const UUID_ID: uuid::Uuid = uuid::uuid!("550e8400-e29b-41d4-a716-446655440000");
pub const UUID_PARENT_ID: uuid::Uuid = uuid::uuid!("6ba7b810-9dad-11d1-80b4-00c04fd430c8");

/// A struct with a required and an optional UUID field.
#[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct UuidData {
    pub id: uuid::Uuid,
    pub parent_id: Option<uuid::Uuid>,
}

/// Returns a registry containing only [`UuidData`].
pub fn get_uuid_registry() -> Registry {
    reflect!(UuidData).unwrap()
}

/// Serialize the canonical UUID test value with bincode.
/// The resulting bytes are used as the reference wire encoding in all
/// language round-trip tests.
pub fn get_uuid_reference_bytes() -> Vec<u8> {
    bincode::serialize(&UuidData {
        id: UUID_ID,
        parent_id: Some(UUID_PARENT_ID),
    })
    .unwrap()
}

/// Registry used for Swift compilation and runtime tests.
///
/// Excludes `ComplexMap(BTreeMap<([u32; 2], [u8; 4]), ()>)` because native
/// Swift tuples are not `Hashable` and cannot be used as `Dictionary` keys.
/// Includes `SwiftSimpleList` which the Swift emitter handles with selective
/// `@Indirect` on the recursive field.
pub fn get_swift_registry() -> Registry {
    reflect!(SwiftSerdeData).unwrap()
}

/// Sample values for [`SwiftSerdeData`], serialised with bincode.
#[allow(clippy::too_many_lines)]
pub fn get_swift_positive_samples() -> Vec<Vec<u8>> {
    let values: Vec<SwiftSerdeData> = vec![
        SwiftSerdeData::UnitVariant,
        SwiftSerdeData::NewTypeVariant("test.\u{10348}".to_string()),
        SwiftSerdeData::TupleVariant(3, 6),
        SwiftSerdeData::PrimitiveTypes(SwiftPrimitiveTypes {
            f_bool: false,
            f_u8: 6,
            f_u16: 5,
            f_u32: 4,
            f_u64: 3,
            f_u128: 2,
            f_i8: 1,
            f_i16: 0,
            f_i32: -1,
            f_i64: -2,
            f_i128: -3,
            f_f32: Some(0.4),
            f_f64: Some(35.21),
            f_char: None,
        }),
        SwiftSerdeData::OtherTypes(SwiftOtherTypes {
            f_string: "test".to_string(),
            f_bytes: b"bytes".to_vec(),
            f_option: Some(SwiftStruct { x: 2, y: 3 }),
            f_unit: (),
            f_seq: vec![SwiftStruct { x: 1, y: 3 }],
            f_opt_seq: Some(vec![1]),
            f_tuple: (4, 5),
            f_stringmap: {
                let mut m = BTreeMap::new();
                m.insert("foo".to_string(), 1u32);
                m
            },
            f_nested_seq: vec![vec![SwiftStruct { x: 4, y: 5 }]],
        }),
        SwiftSerdeData::OtherTypes(SwiftOtherTypes {
            f_string: String::new(),
            f_bytes: b"".to_vec(),
            f_option: None,
            f_unit: (),
            f_seq: Vec::new(),
            f_opt_seq: None,
            f_tuple: (0, 0),
            f_stringmap: BTreeMap::new(),
            f_nested_seq: vec![],
        }),
        SwiftSerdeData::StructVariant {
            f0: SwiftUnitStruct,
            f1: SwiftNewTypeStruct(1),
            f2: SwiftTupleStruct(2, 3),
            f3: SwiftStruct { x: 4, y: 5 },
        },
        SwiftSerdeData::TupleArray([0, 2, 3]),
        SwiftSerdeData::UnitVector(vec![(); 3]),
        SwiftSerdeData::SimpleList(SwiftSimpleList(Some(Box::new(SwiftSimpleList(None))))),
        SwiftSerdeData::EmptyStructVariant {},
    ];
    values
        .iter()
        .map(|v| bincode::serialize(v).unwrap())
        .collect()
}

// ---------------------------------------------------------------------------
// Keyword fixture — shared by the per-language compilation tests.
//
// Every field and variant name here collides with a keyword in at least one
// target language, except `import` and `type`, which are soft or contextual
// keywords everywhere and must come through untouched.
// ---------------------------------------------------------------------------

#[derive(Facet)]
#[allow(clippy::struct_excessive_bools)]
pub struct KeywordFields {
    pub r#default: String,
    pub r#in: i32,
    pub class: bool,
    pub object: String,
    pub r#static: bool,
    pub r#let: String,
    pub when: i32,
    pub is: bool,
    pub fun: String,
    pub operator: String,
    pub import: String,
    pub r#type: String,
    pub function: Option<String>,
    /// A tuple field: the Swift plugin derives `whereField0` / `whereField1`
    /// locals from this name, which must stay unescaped.
    pub r#where: (i32, String),
}

#[derive(Facet)]
pub struct KeywordTuple(pub String, pub i32);

#[derive(Facet)]
pub struct KeywordNewType(pub String);

#[derive(Facet)]
#[repr(C)]
#[allow(dead_code)]
pub enum KeywordEnum {
    Default,
    Case,
    Switch(String),
    Where { r#in: i32, r#default: String },
}

/// Registry of the keyword fixture types, used by the per-language
/// compilation tests.
pub fn get_keyword_registry() -> Registry {
    reflect!(KeywordFields, KeywordTuple, KeywordNewType, KeywordEnum).unwrap()
}

// ---------------------------------------------------------------------------
// Builtin-shadowing fixture — shared by the per-language compilation tests.
//
// `Set` is declared as a top-level struct, so every `Set<T>` the generated
// module writes must be qualified (`kotlin.collections.Set`, `Swift.Set`, …)
// while the declaration itself keeps its name.
// ---------------------------------------------------------------------------

#[derive(Facet)]
pub struct Get {
    pub key: String,
}

#[derive(Facet)]
pub struct Set {
    pub key: String,
    #[facet(fg::bytes)]
    pub value: Vec<u8>,
}

#[derive(Facet)]
pub struct Delete {
    pub key: String,
}

#[derive(Facet)]
pub struct Exists {
    pub key: String,
}

#[derive(Facet)]
pub struct ListKeys {
    pub prefix: String,
    pub cursor: u64,
}

#[derive(Facet)]
pub struct Keys {
    // Named `items` rather than `keys`: C# would rename a property named like
    // its enclosing type to `Keys_` (CS0542).
    pub items: Vec<String>,
    pub next_cursor: u64,
}

// `Value::Bytes` becomes a nested class in Kotlin and C#, beside a module that
// imports `Bytes` for `Set.value`: the nested class only shadows the import
// inside `Value`, where nothing uses it.
#[derive(Facet)]
#[repr(C)]
#[allow(dead_code)]
pub enum Value {
    None,
    Bytes(Vec<u8>),
}

#[derive(Facet)]
#[repr(C)]
#[allow(dead_code)]
pub enum ValueResult {
    Ok(Value),
    Err(String),
}

#[derive(Facet)]
#[repr(C)]
#[allow(dead_code)]
pub enum BoolResult {
    Ok(bool),
    Err(String),
}

#[derive(Facet)]
#[repr(C)]
#[allow(dead_code)]
pub enum KeysResult {
    Ok(Keys),
    Err(String),
}

#[derive(Facet)]
pub struct Store {
    pub tags: std::collections::HashSet<String>,
    pub entries: BTreeMap<String, String>,
    pub blob: Vec<u8>,
    pub pair: (i32, String),
}

/// Registry of the builtin-shadowing fixture types, used by the per-language
/// compilation tests.
pub fn get_shadowing_registry() -> Registry {
    reflect!(
        Get,
        Set,
        Delete,
        Exists,
        ListKeys,
        Keys,
        Value,
        ValueResult,
        BoolResult,
        KeysResult,
        Store
    )
    .unwrap()
}

/// Fixed-size arrays (`[T; N]`) in every position a format nests, and no
/// tuple, so a TypeScript module for them declares no `Tuple` alias (#190).
pub mod fixed_arrays {
    use std::collections::BTreeMap;

    use facet::Facet;
    use facet_generate::{Registry, reflect};
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Grid {
        pub cells: [u8; 4],
        pub maybe: Option<[u16; 2]>,
        pub rows: Vec<[i32; 3]>,
        pub by_name: BTreeMap<String, [bool; 2]>,
        pub nested: [[u8; 2]; 3],
        pub cells_of: Vec<Cell>,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Cell {
        Empty,
        Filled([u8; 2]),
        Named { values: [String; 2] },
    }

    pub fn get_registry() -> Registry {
        reflect!(Grid).unwrap()
    }

    /// A value holding every field. The map's keys are the same length, so
    /// bincode's order for them (by encoding) is Rust's.
    pub fn sample() -> Grid {
        Grid {
            cells: [1, 2, 3, 255],
            maybe: Some([7, 65535]),
            rows: vec![[-1, 0, 1], [i32::MIN, i32::MAX, 5]],
            by_name: BTreeMap::from([
                ("ab".to_string(), [true, false]),
                ("cd".to_string(), [false, true]),
            ]),
            nested: [[1, 2], [3, 4], [5, 6]],
            cells_of: vec![
                Cell::Empty,
                Cell::Filled([9, 8]),
                Cell::Named {
                    values: ["x".to_string(), "yz".to_string()],
                },
            ],
        }
    }

    /// [`sample`] as the generated TypeScript spells it: each `[T; N]` is an
    /// array of one-element tuples, `[T][]`.
    pub const TYPESCRIPT_SAMPLE: &str = r#"const sample = new Grid(
    [[1], [2], [3], [255]],
    [[7], [65535]],
    [[[-1], [0], [1]], [[-2147483648], [2147483647], [5]]],
    new Map([["ab", [[true], [false]]], ["cd", [[false], [true]]]]),
    [[[[1], [2]]], [[[3], [4]]], [[[5], [6]]]],
    [cellEmpty(), cellFilled([[9], [8]]), cellNamed([["x"], ["yz"]])],
);"#;
}

/// Tuples of eight to twelve elements (#212).
///
/// The tuples are past the seven elements that a C# `ValueTuple` holds before it
/// nests the rest in its `TRest`. They are bare, nested in each other across that
/// boundary, and held by a list, an option, a map and an enum variant.
#[allow(clippy::type_complexity)]
pub mod long_tuples {
    use std::collections::BTreeMap;

    use facet::Facet;
    use facet_generate::{Registry, reflect};
    use serde::{Deserialize, Serialize};

    pub type Eight = (u8, i16, u32, i64, bool, String, f64, Option<u16>);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq)]
    pub struct LongTuples {
        pub eight: Eight,
        pub nine: (u8, u8, u8, u8, u8, u8, u8, u8, String),
        pub twelve: (u8, u16, u32, u64, i8, i16, i32, i64, f32, f64, bool, String),
        /// An 8-tuple as the eighth element, the first of the `TRest`.
        pub nested: (u8, u8, u8, u8, u8, u8, u8, Eight, u8),
        /// A 9-tuple as the twelfth.
        pub nested_last: (
            i8,
            i8,
            i8,
            i8,
            i8,
            i8,
            i8,
            i8,
            i8,
            i8,
            i8,
            (String, u8, u8, u8, u8, u8, u8, u8, Vec<u8>),
        ),
        pub list: Vec<Eight>,
        pub maybe: Option<(u8, u8, u8, u8, u8, u8, u8, u8, u8)>,
        pub none: Option<(u8, u8, u8, u8, u8, u8, u8, u8, u8)>,
        pub keyed: BTreeMap<String, (u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8)>,
        pub choices: Vec<LongChoice>,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq)]
    #[repr(C)]
    pub enum LongChoice {
        Short,
        Wrapped(Eight),
        Fields(u8, u8, u8, u8, u8, u8, u8, u8, u8),
        Named {
            twelve: (u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, String),
        },
    }

    /// Returns a registry containing only [`LongTuples`] and the types it
    /// holds.
    pub fn get_registry() -> Registry {
        reflect!(LongTuples).unwrap()
    }

    fn eight(base: u8) -> Eight {
        (
            base,
            -i16::from(base) - 1,
            u32::from(base) + 2,
            -i64::from(base) - 3,
            base.is_multiple_of(2),
            format!("s{base}"),
            f64::from(base) + 0.5,
            Some(u16::from(base) + 7),
        )
    }

    /// A sample [`LongTuples`], with every element distinct from its
    /// neighbours so that a transposition would show.
    pub fn sample() -> LongTuples {
        LongTuples {
            eight: eight(1),
            nine: (1, 2, 3, 4, 5, 6, 7, 8, "nine".to_string()),
            twelve: (
                1,
                2,
                3,
                u64::MAX,
                -5,
                -6,
                -7,
                i64::MIN,
                2.5,
                -0.25,
                true,
                "twelve".to_string(),
            ),
            nested: (1, 2, 3, 4, 5, 6, 7, eight(8), 9),
            nested_last: (
                -1,
                -2,
                -3,
                -4,
                -5,
                -6,
                -7,
                -8,
                -9,
                -10,
                -11,
                ("last".to_string(), 1, 2, 3, 4, 5, 6, 7, vec![8, 9]),
            ),
            list: vec![eight(2), eight(3)],
            maybe: Some((9, 8, 7, 6, 5, 4, 3, 2, 1)),
            none: None,
            keyed: BTreeMap::from([("key".to_string(), (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12))]),
            choices: vec![
                LongChoice::Short,
                LongChoice::Wrapped(eight(4)),
                LongChoice::Fields(1, 2, 3, 4, 5, 6, 7, 8, 9),
                LongChoice::Named {
                    twelve: (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, "x".to_string()),
                },
            ],
        }
    }

    /// [`sample`] as the generated C# spells it.
    pub const CSHARP_SAMPLE: &str = r#"
static (byte, short, uint, long, bool, string, double, ushort?) Eight(byte b) =>
    (b, (short)(-b - 1), (uint)(b + 2), -b - 3L, b % 2 == 0, $"s{b}", b + 0.5, (ushort)(b + 7));

static LongTuples Sample() => new LongTuples
{
    Eight = Eight(1),
    Nine = (1, 2, 3, 4, 5, 6, 7, 8, "nine"),
    Twelve = (1, 2, 3, ulong.MaxValue, -5, -6, -7, long.MinValue, 2.5f, -0.25, true, "twelve"),
    Nested = (1, 2, 3, 4, 5, 6, 7, Eight(8), 9),
    NestedLast = (-1, -2, -3, -4, -5, -6, -7, -8, -9, -10, -11, ("last", 1, 2, 3, 4, 5, 6, 7, new ObservableCollection<byte> { 8, 9 })),
    List = new ObservableCollection<(byte, short, uint, long, bool, string, double, ushort?)> { Eight(2), Eight(3) },
    Maybe = (9, 8, 7, 6, 5, 4, 3, 2, 1),
    None = null,
    Keyed = new Dictionary<string, (byte, byte, byte, byte, byte, byte, byte, byte, byte, byte, byte, byte)>
    {
        ["key"] = (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12),
    },
    Choices = new ObservableCollection<LongChoice>
    {
        new LongChoice.Short(),
        new LongChoice.Wrapped(Eight(4)),
        new LongChoice.Fields(1, 2, 3, 4, 5, 6, 7, 8, 9),
        new LongChoice.Named((1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, "x")),
    },
};
"#;
}

/// Tuples nested in tuples, beside each other in one type, and inside every
/// other format, including a field named like a tuple element's local (#211),
/// and a list of tuples inside a tuple inside a list.
#[allow(clippy::type_complexity)]
pub mod tuples {
    use std::collections::BTreeMap;

    use facet::Facet;
    use facet_generate::{Registry, reflect};
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Pairs {
        pub nested: (u8, (String, bool)),
        pub first: (u16, String),
        pub second: (bool, u32),
        pub deep: ((u8, (u8, u8)), u8),
        pub field0: (u8, (u8, u8)),
        pub list: Vec<(u8, (String, bool))>,
        pub layered: Vec<(u8, Vec<(u8, (String, bool))>)>,
        pub maybe: Option<(u8, (String, bool))>,
        pub by_pair: BTreeMap<(u8, u16), (String, (bool, u8))>,
        pub fixed: [(u8, (u8, bool)); 2],
        pub pairings: Vec<Pairing>,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Pairing {
        Tuple((u8, (String, bool)), (u16, u8)),
        Wrapped((u8, (String, bool))),
        Struct {
            first: (u8, bool),
            second: (String, (u8, u8)),
        },
    }

    /// [`Pairs`] for Swift, whose native tuples are not `Hashable` and so
    /// cannot key a `Dictionary`: `by_pair` is keyed by a `u16` instead.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct SwiftPairs {
        pub nested: (u8, (String, bool)),
        pub first: (u16, String),
        pub second: (bool, u32),
        pub deep: ((u8, (u8, u8)), u8),
        pub field0: (u8, (u8, u8)),
        pub list: Vec<(u8, (String, bool))>,
        pub layered: Vec<(u8, Vec<(u8, (String, bool))>)>,
        pub maybe: Option<(u8, (String, bool))>,
        pub by_pair: BTreeMap<u16, (String, (bool, u8))>,
        pub fixed: [(u8, (u8, bool)); 2],
        pub pairings: Vec<Pairing>,
    }

    pub fn get_registry() -> Registry {
        reflect!(Pairs).unwrap()
    }

    pub fn get_swift_registry() -> Registry {
        reflect!(SwiftPairs).unwrap()
    }

    /// A value holding every field. The map's keys are the same length, so
    /// bincode's order for them (by encoding) is Rust's.
    pub fn sample() -> Pairs {
        Pairs {
            nested: (1, ("one".to_string(), true)),
            first: (515, "first".to_string()),
            second: (false, 70000),
            deep: ((2, (3, 4)), 5),
            field0: (6, (7, 8)),
            list: vec![
                (9, ("a".to_string(), false)),
                (10, ("bc".to_string(), true)),
            ],
            layered: vec![(23, vec![(24, ("l".to_string(), true))]), (25, vec![])],
            maybe: Some((11, ("maybe".to_string(), true))),
            by_pair: BTreeMap::from([
                ((1, 2), ("x".to_string(), (true, 3))),
                ((4, 5), ("yz".to_string(), (false, 6))),
            ]),
            fixed: [(12, (13, true)), (14, (15, false))],
            pairings: vec![
                Pairing::Tuple((16, ("t".to_string(), false)), (17, 18)),
                Pairing::Wrapped((19, ("w".to_string(), true))),
                Pairing::Struct {
                    first: (20, true),
                    second: ("s".to_string(), (21, 22)),
                },
            ],
        }
    }

    /// [`sample`] as [`SwiftPairs`], its map holding only the last entry, keyed
    /// by its key's second element: Swift writes a `Dictionary`'s entries in
    /// no particular order, so bincode's for more than one isn't Rust's.
    pub fn swift_sample() -> SwiftPairs {
        let Pairs {
            nested,
            first,
            second,
            deep,
            field0,
            list,
            layered,
            maybe,
            by_pair,
            fixed,
            pairings,
        } = sample();
        SwiftPairs {
            nested,
            first,
            second,
            deep,
            field0,
            list,
            layered,
            maybe,
            by_pair: by_pair
                .into_iter()
                .map(|((_, k), v)| (k, v))
                .skip(1)
                .collect(),
            fixed,
            pairings,
        }
    }

    /// [`sample`] as the generated C# spells it, built by `Sample()`.
    pub const CSHARP_SAMPLE: &str = r#"
static Pairs Sample() => new Pairs
{
    Nested = (1, ("one", true)),
    First = (515, "first"),
    Second = (false, 70000),
    Deep = ((2, (3, 4)), 5),
    Field0 = (6, (7, 8)),
    List = new ObservableCollection<(byte, (string, bool))> { (9, ("a", false)), (10, ("bc", true)) },
    Layered = new ObservableCollection<(byte, ObservableCollection<(byte, (string, bool))>)>
    {
        (23, new ObservableCollection<(byte, (string, bool))> { (24, ("l", true)) }),
        (25, new ObservableCollection<(byte, (string, bool))>()),
    },
    Maybe = (11, ("maybe", true)),
    ByPair = new Dictionary<(byte, ushort), (string, (bool, byte))>
    {
        [(1, 2)] = ("x", (true, 3)),
        [(4, 5)] = ("yz", (false, 6)),
    },
    Fixed = new (byte, (byte, bool))[] { (12, (13, true)), (14, (15, false)) },
    Pairings = new ObservableCollection<Pairing>
    {
        new Pairing.Tuple((16, ("t", false)), (17, 18)),
        new Pairing.Wrapped((19, ("w", true))),
        new Pairing.Struct((20, true), ("s", (21, 22))),
    },
};
"#;

    /// [`swift_sample`] as the generated Swift spells it, as `sample`.
    pub const SWIFT_SAMPLE: &str = r#"
let sample = SwiftPairs(
    nested: (1, ("one", true)),
    first: (515, "first"),
    second: (false, 70000),
    deep: ((2, (3, 4)), 5),
    field0: (6, (7, 8)),
    list: [(9, ("a", false)), (10, ("bc", true))],
    layered: [(23, [(24, ("l", true))]), (25, [])],
    maybe: (11, ("maybe", true)),
    byPair: [5: ("yz", (false, 6))],
    fixed: [(12, (13, true)), (14, (15, false))],
    pairings: [
        .tuple((16, ("t", false)), (17, 18)),
        .wrapped((19, ("w", true))),
        .struct(first: (20, true), second: ("s", (21, 22))),
    ]
)
"#;

    /// [`sample`] as the generated TypeScript spells it: a `[T; N]` is an
    /// array of one-element tuples, `[T][]`.
    pub const TYPESCRIPT_SAMPLE: &str = r#"const sample = new Pairs(
    [1, ["one", true]],
    [515, "first"],
    [false, 70000],
    [[2, [3, 4]], 5],
    [6, [7, 8]],
    [[9, ["a", false]], [10, ["bc", true]]],
    [[23, [[24, ["l", true]]]], [25, []]],
    [11, ["maybe", true]],
    new Map([[[1, 2], ["x", [true, 3]]], [[4, 5], ["yz", [false, 6]]]]),
    [[[12, [13, true]]], [[14, [15, false]]]],
    [
        pairingTuple([16, ["t", false]], [17, 18]),
        pairingWrapped([19, ["w", true]]),
        pairingStruct([20, true], ["s", [21, 22]]),
    ],
);"#;
}

// ---------------------------------------------------------------------------
// One-element tuples — shared by the compilation and runtime tests (#236).
//
// Swift, Kotlin and C# declare `(T,)` as `T`. Bincode writes it as the
// element, and `serde_json` as a one-element array.
// ---------------------------------------------------------------------------

pub mod single_tuples {
    use std::collections::BTreeMap;

    use facet::Facet;
    use facet_generate::{Registry, reflect};
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Singles {
        pub number: (u8,),
        pub text: (String,),
        pub list: Vec<(u8,)>,
        pub maybe_text: Option<(String,)>,
        pub maybe_number: Option<(u32,)>,
        pub nested: ((u8,), u16),
        pub by_key: BTreeMap<String, (u8,)>,
        pub variants: Vec<Solo>,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Solo {
        Wrapped((u8,)),
        Tuple((String,), u8),
        Struct { one: (bool,) },
    }

    pub fn get_registry() -> Registry {
        reflect!(Singles).unwrap()
    }

    pub fn sample() -> Singles {
        Singles {
            number: (5,),
            text: ("five".to_string(),),
            list: vec![(1,), (2,)],
            maybe_text: Some(("maybe".to_string(),)),
            maybe_number: None,
            nested: ((3,), 515),
            by_key: BTreeMap::from([("a".to_string(), (1,)), ("b".to_string(), (2,))]),
            variants: vec![
                Solo::Wrapped((6,)),
                Solo::Tuple(("t".to_string(),), 7),
                Solo::Struct { one: (true,) },
            ],
        }
    }
}

// ---------------------------------------------------------------------------
// Tuples with no fields left — shared by the runtime tests (#315).
//
// A tuple struct with no fields, and a tuple struct or a tuple variant with
// only skipped fields, reflect as an empty tuple. `serde_json` writes each as
// `[]`, and bincode writes nothing for it.
// ---------------------------------------------------------------------------

pub mod empty_tuples {
    use facet::Facet;
    use facet_generate::{Registry, reflect};
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Holder {
        pub empty: Empty,
        pub skipped: Skipped,
        pub variants: Vec<Remnant>,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Empty();

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Skipped(
        #[facet(skip)]
        #[serde(skip)]
        pub u8,
        #[facet(skip)]
        #[serde(skip)]
        pub u8,
    );

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Remnant {
        Gone(
            #[facet(skip)]
            #[serde(skip)]
            u8,
            #[facet(skip)]
            #[serde(skip)]
            u8,
        ),
        Kept(u8),
    }

    pub fn get_registry() -> Registry {
        reflect!(Holder).unwrap()
    }

    pub fn sample() -> Holder {
        Holder {
            empty: Empty(),
            skipped: Skipped(0, 0),
            variants: vec![Remnant::Gone(0, 0), Remnant::Kept(7)],
        }
    }
}

// ---------------------------------------------------------------------------
// Structs and variants with no fields left: shared by the runtime tests (#316).
//
// A struct with named fields that are all skipped, a struct variant with all
// fields skipped, a tuple variant with no fields and a struct variant with no
// fields. `serde_json` writes them as `{}`, `{"V":{}}`, `{"T":[]}` and
// `{"S":{}}`, and bincode writes nothing for each, apart from the variant
// index.
//
// The tests read and write each value through `Holder`, and do not build the
// enums in the other language. So the same test code works when an enum is
// declared in a different form.
// ---------------------------------------------------------------------------

pub mod empty_structs {
    use facet::Facet;
    use facet_generate::{Registry, reflect};
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Holder {
        pub skipped: Skipped,
        pub plain: Vec<Plain>,
        pub mixed: Vec<Mixed>,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Skipped {
        #[facet(skip)]
        #[serde(skip)]
        pub a: u8,
    }

    /// Unit variants, and variants with no fields left.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Plain {
        A,
        V {
            #[facet(skip)]
            #[serde(skip)]
            a: u8,
        },
        T(),
        S {},
        B,
    }

    /// The same as `Plain`, with a variant that has data.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Mixed {
        Kept(u8),
        A,
        V {
            #[facet(skip)]
            #[serde(skip)]
            a: u8,
        },
        T(),
        S {},
    }

    pub fn get_registry() -> Registry {
        reflect!(Holder).unwrap()
    }

    /// Each variant of each enum, so that each variant index occurs.
    pub fn sample() -> Holder {
        Holder {
            skipped: Skipped { a: 0 },
            plain: vec![
                Plain::A,
                Plain::V { a: 0 },
                Plain::T(),
                Plain::S {},
                Plain::B,
            ],
            mixed: vec![
                Mixed::Kept(7),
                Mixed::A,
                Mixed::V { a: 0 },
                Mixed::T(),
                Mixed::S {},
            ],
        }
    }

    /// The JSON that `serde_json` writes for `sample`, with a check of the
    /// shapes that the tests rely on.
    pub fn reference_json() -> Vec<u8> {
        let json = serde_json::to_string(&sample()).unwrap();
        assert_eq!(
            json,
            concat!(
                r#"{"skipped":{},"#,
                r#""plain":["A",{"V":{}},{"T":[]},{"S":{}},"B"],"#,
                r#""mixed":[{"Kept":7},"A",{"V":{}},{"T":[]},{"S":{}}]}"#,
            )
        );
        json.into_bytes()
    }

    /// Checks the lines that a JSON test printed: first the JSON that the
    /// generated code wrote for a `Skipped` that it built, then the JSON that
    /// it wrote for the `Holder` that it read from `reference_json`.
    ///
    /// The message of a failure gives both lines.
    pub fn check_json_outputs(outputs: &[String]) {
        let [skipped, holder] = outputs else {
            panic!("expected two lines of JSON: {outputs:?}");
        };
        let expected_skipped = serde_json::to_value(Skipped { a: 0 }).unwrap();
        let expected_holder: serde_json::Value = serde_json::from_slice(&reference_json()).unwrap();
        let same = |output: &str, expected: &serde_json::Value| {
            serde_json::from_str::<serde_json::Value>(output).is_ok_and(|v| v == *expected)
        };
        assert!(
            same(skipped, &expected_skipped) && same(holder, &expected_holder),
            "the JSON is not what serde_json writes\n  \
             Skipped: {skipped}\n  expected {expected_skipped}\n  \
             Holder:  {holder}\n  expected {expected_holder}"
        );
        let value: Holder = serde_json::from_str(holder)
            .unwrap_or_else(|e| panic!("serde_json could not read the JSON: {e}\n{holder}"));
        assert_eq!(value, sample(), "{holder}");
    }
}

// ---------------------------------------------------------------------------
// JSON arrays of the wrong length: shared by the runtime tests (#325, #356).
//
// `serde_json` reads a tuple or a fixed-size array only from a JSON array of
// the correct length. Each case gives a type, one input of the correct length
// and inputs of a wrong length. The generated code must read the first and
// reject the others, as `serde_json` does.
// ---------------------------------------------------------------------------

/// A type, an input that `serde_json` reads as that type, and inputs that it
/// rejects.
pub struct LengthCase {
    /// The name of the type, the same in each language.
    pub type_name: &'static str,
    /// Whether the type is an enum. TypeScript reads an enum with a free
    /// function, not a static method.
    pub is_enum: bool,
    /// JSON with arrays of the correct length.
    pub good: &'static str,
    /// JSON with an array that is too short or too long.
    pub bad: &'static [&'static str],
    /// Whether `serde_json` reads the input as the Rust type.
    pub serde_reads: fn(&str) -> bool,
}

impl LengthCase {
    /// Panics if `serde_json` does not read `good` or reads one of `bad`.
    pub fn check_serde_json(&self) {
        assert!(
            (self.serde_reads)(self.good),
            "serde_json rejected {}: {}",
            self.type_name,
            self.good
        );
        for bad in self.bad {
            assert!(
                !(self.serde_reads)(bad),
                "serde_json read {}: {bad}",
                self.type_name
            );
        }
    }
}

fn serde_reads<T: serde::de::DeserializeOwned>(input: &str) -> bool {
    serde_json::from_str::<T>(input).is_ok()
}

/// A tuple struct, a tuple variant and a tuple field, each read from an
/// array that is too long (#325).
pub mod tuple_lengths {
    use facet::Facet;
    use facet_generate::{Registry, reflect};
    use serde::{Deserialize, Serialize};

    use super::{LengthCase, serde_reads};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Holder {
        pub empty: Empty,
        pub pair: Pair,
        pub choice: Choice,
        pub adjacent: Adjacent,
        pub fields: Fields,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Empty();

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Pair(pub u8, pub u8);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Choice {
        Unit,
        Tuple(u8, u8),
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    #[facet(tag = "t", content = "c")]
    #[serde(tag = "t", content = "c")]
    pub enum Adjacent {
        Unit,
        Tuple(u8, u8),
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Fields {
        pub tuple: (u8, u8),
    }

    pub fn get_registry() -> Registry {
        reflect!(Holder).unwrap()
    }

    pub fn cases() -> Vec<LengthCase> {
        vec![
            LengthCase {
                type_name: "Empty",
                is_enum: false,
                good: "[]",
                bad: &["[1]"],
                serde_reads: serde_reads::<Empty>,
            },
            LengthCase {
                type_name: "Pair",
                is_enum: false,
                good: "[1,2]",
                bad: &["[1,2,3]"],
                serde_reads: serde_reads::<Pair>,
            },
            LengthCase {
                type_name: "Choice",
                is_enum: true,
                good: r#"{"Tuple":[1,2]}"#,
                bad: &[r#"{"Tuple":[1,2,3]}"#],
                serde_reads: serde_reads::<Choice>,
            },
            LengthCase {
                type_name: "Adjacent",
                is_enum: true,
                good: r#"{"t":"Tuple","c":[1,2]}"#,
                bad: &[r#"{"t":"Tuple","c":[1,2,3]}"#],
                serde_reads: serde_reads::<Adjacent>,
            },
            LengthCase {
                type_name: "Fields",
                is_enum: false,
                good: r#"{"tuple":[1,2]}"#,
                bad: &[r#"{"tuple":[1,2,3]}"#],
                serde_reads: serde_reads::<Fields>,
            },
        ]
    }
}

/// Fixed-size arrays read from an array that is too short or too long (#356).
///
/// The elements of `numbers` encode the same way in each language and in Rust.
/// The elements of `letters` do not, so the generated code reads them one by one.
pub mod array_lengths {
    use facet::Facet;
    use facet_generate::{Registry, reflect};
    use serde::{Deserialize, Serialize};

    use super::{LengthCase, serde_reads};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Arrays {
        pub numbers: [u8; 2],
        pub letters: [char; 2],
    }

    pub fn get_registry() -> Registry {
        reflect!(Arrays).unwrap()
    }

    pub fn cases() -> Vec<LengthCase> {
        vec![LengthCase {
            type_name: "Arrays",
            is_enum: false,
            good: r#"{"numbers":[1,2],"letters":["a","b"]}"#,
            bad: &[
                r#"{"numbers":[1],"letters":["a","b"]}"#,
                r#"{"numbers":[1,2,3],"letters":["a","b"]}"#,
                r#"{"numbers":[1,2],"letters":["a"]}"#,
                r#"{"numbers":[1,2],"letters":["a","b","c"]}"#,
            ],
            serde_reads: serde_reads::<Arrays>,
        }]
    }
}

// ---------------------------------------------------------------------------
// `PhantomData`: shared by the runtime tests (#336).
//
// serde writes a `PhantomData` as it writes `()`: `null` in JSON and no bytes
// in Bincode. So the generated code declares each `PhantomData` as the unit
// type of the language, as it declares the `()` beside it.
// ---------------------------------------------------------------------------

pub mod phantom_data {
    use std::marker::PhantomData;

    use facet::Facet;
    use facet_generate::{Registry, reflect};
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Holder {
        pub unit: (),
        pub phantom: PhantomData<u8>,
        pub events: Vec<Event>,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Event {
        A(PhantomData<u8>),
        Kept(u8),
    }

    pub fn get_registry() -> Registry {
        reflect!(Holder).unwrap()
    }

    pub fn sample() -> Holder {
        Holder {
            unit: (),
            phantom: PhantomData,
            events: vec![Event::A(PhantomData), Event::Kept(7)],
        }
    }
}

// ---------------------------------------------------------------------------
// Bytes in a transparent wrapper: shared by the runtime tests (#341).
//
// A transparent wrapper whose field has `fg::bytes` is bytes wherever a type
// holds it: directly, in an `Option`, in a sequence and as a map value. Bytes
// and a sequence of `u8` are the same on the wire, in Bincode and in JSON. So
// the generated code must declare each as the bytes type of the language for
// the tests to see the difference.
// ---------------------------------------------------------------------------

pub mod bytes_wrappers {
    use std::collections::BTreeMap;

    use facet::Facet;
    use facet_generate::{self as fg, Registry, reflect};
    use maplit::btreemap;
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Holder {
        pub one: Blob,
        pub some: Option<Blob>,
        pub none: Option<Blob>,
        pub many: Vec<Blob>,
        pub named: BTreeMap<String, Blob>,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[facet(transparent)]
    #[serde(transparent)]
    pub struct Blob(#[facet(fg::bytes)] pub Vec<u8>);

    pub fn get_registry() -> Registry {
        reflect!(Holder).unwrap()
    }

    pub fn sample() -> Holder {
        Holder {
            one: Blob(vec![1, 2, 255]),
            some: Some(Blob(vec![128])),
            none: None,
            many: vec![Blob(vec![]), Blob(vec![0, 200])],
            named: btreemap! { "a".to_string() => Blob(vec![7]) },
        }
    }
}

// ---------------------------------------------------------------------------
// Skipped variants: shared by the runtime tests (#332).
//
// serde does not use the same variant index on the two sides of the wire
// (serde#2614). `Serialize` writes the declaration index, which counts the
// skipped variants. `Deserialize` reads the position among the variants that
// are not skipped. So the generated code must read the declaration index and
// write the position.
// ---------------------------------------------------------------------------

pub mod skipped_variants {
    use facet::Facet;
    use facet_generate::{Registry, reflect};
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Holder {
        pub levels: Vec<Level>,
        pub messages: Vec<Message>,
        pub modes: Vec<Mode>,
    }

    /// A unit-only enum with a skipped variant between kept variants.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Level {
        Low,
        #[facet(skip)]
        #[serde(skip)]
        Hidden,
        Mid,
        High,
    }

    /// An enum with data and a skipped variant between kept variants.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Message {
        Text(String),
        #[facet(skip)]
        #[serde(skip)]
        Internal(u32),
        Point {
            x: u8,
            y: u8,
        },
        Count(u8),
    }

    /// A unit-only enum whose first variant is skipped.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Mode {
        #[facet(skip)]
        #[serde(skip)]
        Internal,
        On,
        Off,
    }

    pub fn get_registry() -> Registry {
        reflect!(Holder).unwrap()
    }

    /// Each kept variant once, in an order that differs from the declaration.
    pub fn sample() -> Holder {
        Holder {
            levels: vec![Level::High, Level::Low, Level::Mid],
            messages: vec![
                Message::Count(9),
                Message::Text("t".to_string()),
                Message::Point { x: 1, y: 2 },
            ],
            modes: vec![Mode::Off, Mode::On],
        }
    }

    /// The bytes that Rust writes for [`sample`]: each variant index is the
    /// declaration index.
    pub fn rust_writes() -> Vec<u8> {
        bincode::serialize(&sample()).unwrap()
    }

    /// The bytes that Rust reads as [`sample`]: each variant index is the
    /// position among the variants that are not skipped.
    ///
    /// # Panics
    ///
    /// Panics if Rust does not read these bytes as [`sample`].
    pub fn rust_reads() -> Vec<u8> {
        let bytes = bincode::serialize(&kept::sample()).unwrap();
        let value: Holder = bincode::deserialize(&bytes).unwrap();
        assert_eq!(value, sample(), "Rust does not read the kept positions");
        bytes
    }

    /// The same types without the skipped variants. bincode writes each
    /// variant index of these types as a position among the kept variants.
    mod kept {
        use serde::Serialize;

        #[derive(Serialize)]
        pub struct Holder {
            pub levels: Vec<Level>,
            pub messages: Vec<Message>,
            pub modes: Vec<Mode>,
        }

        #[derive(Serialize)]
        pub enum Level {
            Low,
            Mid,
            High,
        }

        #[derive(Serialize)]
        pub enum Message {
            Text(String),
            Point { x: u8, y: u8 },
            Count(u8),
        }

        #[derive(Serialize)]
        pub enum Mode {
            On,
            Off,
        }

        pub fn sample() -> Holder {
            Holder {
                levels: vec![Level::High, Level::Low, Level::Mid],
                messages: vec![
                    Message::Count(9),
                    Message::Text("t".to_string()),
                    Message::Point { x: 1, y: 2 },
                ],
                modes: vec![Mode::Off, Mode::On],
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Renames that are not identifiers — shared by the compilation and runtime
// tests (#233).
//
// A variant or field renamed with a character an identifier cannot hold keeps
// that name on the wire, while the generated code writes a valid identifier.
// ---------------------------------------------------------------------------

pub mod renames {
    use facet::Facet;
    use facet_generate::{
        Registry, reflect,
        reflection::format::{ContainerFormat, EnumFormat},
    };
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Status {
        #[facet(rename = "on-hold")]
        #[serde(rename = "on-hold")]
        OnHold,
        #[facet(rename = "with space")]
        #[serde(rename = "with space")]
        WithSpace,
        Done,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Event {
        #[facet(rename = "on-hold")]
        #[serde(rename = "on-hold")]
        OnHold(u32),
        #[facet(rename = "in review")]
        #[serde(rename = "in review")]
        InReview {
            #[facet(rename = "reviewer-name")]
            #[serde(rename = "reviewer-name")]
            reviewer_name: String,
        },
        #[facet(rename = "with space")]
        #[serde(rename = "with space")]
        WithSpace,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Ticket {
        #[facet(rename = "first-name")]
        #[serde(rename = "first-name")]
        pub first_name: String,
        #[facet(rename = "with space")]
        #[serde(rename = "with space")]
        pub with_space: bool,
        pub status: Status,
        pub statuses: Vec<Status>,
        pub events: Vec<Event>,
    }

    pub fn get_registry() -> Registry {
        reflect!(Ticket).unwrap()
    }

    /// [`get_registry`] with control characters in the wire names.
    ///
    /// `first-name` becomes `first\u{1}name` and `on-hold` becomes `on\u{7f}hold`. The names
    /// are changed in the registry, because the reflected name of a `rename` keeps an escape
    /// such as `\u{1}` as text.
    pub fn get_control_character_registry() -> Registry {
        let rename = |name: &mut String| match name.as_str() {
            "first-name" => *name = "first\u{1}name".to_string(),
            "on-hold" => *name = "on\u{7f}hold".to_string(),
            _ => {}
        };
        let mut registry = get_registry();
        for container in registry.values_mut() {
            match container {
                ContainerFormat::Struct(fields, _) => {
                    for field in fields {
                        rename(&mut field.name);
                    }
                }
                ContainerFormat::Enum(EnumFormat { variants, .. }) => {
                    for variant in variants.values_mut() {
                        rename(&mut variant.name);
                    }
                }
                _ => {}
            }
        }
        registry
    }

    pub fn sample() -> Ticket {
        Ticket {
            first_name: "Ada".to_string(),
            with_space: true,
            status: Status::OnHold,
            statuses: vec![Status::OnHold, Status::WithSpace, Status::Done],
            events: vec![
                Event::OnHold(7),
                Event::InReview {
                    reviewer_name: "Grace".to_string(),
                },
                Event::WithSpace,
            ],
        }
    }
}

// ---------------------------------------------------------------------------
// Cross-namespace fixtures — shared by the per-language compilation tests.
//
// Types that reference types in another namespace, where the generated code
// depends on what kind of type the referenced one is (an enum is serialized
// differently from a struct) or on which names it brings into scope.
//
// A namespaced type referencing a ROOT one (`across_namespaces::to_root`) is
// compiled in every language. Swift compiles it without the ROOT type holding
// the namespaced one (`to_root::get_namespace_registry`): its targets cannot
// depend on each other, so it rejects `to_root::get_registry`.
// ---------------------------------------------------------------------------

pub mod across_namespaces {
    use std::collections::BTreeSet;

    use facet::Facet;
    use facet_generate as fg;
    use facet_generate::{Registry, reflect};

    pub mod kit {
        use std::collections::BTreeSet;

        use facet::Facet;
        use facet_generate as fg;

        #[derive(Facet)]
        #[repr(C)]
        #[facet(fg::namespace = "kit")]
        #[allow(dead_code)]
        pub enum Presence {
            Online,
            Offline,
        }

        #[derive(Facet)]
        #[repr(C)]
        #[facet(fg::namespace = "kit")]
        #[allow(dead_code)]
        pub enum Shape {
            Circle(f64),
            Empty,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "kit")]
        pub struct Badge {
            pub presence: Presence,
            pub shape: Shape,
        }

        /// Shadows `Swift.Set` in every module that imports `Kit`.
        #[derive(Facet)]
        #[facet(fg::namespace = "kit")]
        pub struct Set {
            pub value: u32,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "kit")]
        pub struct Tray {
            pub nothing: (),
            pub ids: BTreeSet<u32>,
        }
    }

    /// Shares its name with the `kit` enum, and is still a class.
    #[derive(Facet)]
    pub struct Presence {
        pub since: u64,
    }

    /// Holds the ROOT `Presence`, beside [`Card`] holding the `kit` one.
    ///
    /// Not a field of `Card`: C# would resolve `Presence.Deserialize` inside
    /// `Card` to its `Presence` property (#159).
    #[derive(Facet)]
    pub struct Sighting {
        pub last_seen: Presence,
    }

    /// Shadows the C# runtime's `Unit` in the namespaces nested in the root
    /// one.
    #[derive(Facet)]
    pub struct Unit {
        pub value: u32,
    }

    /// A ROOT type holding enums from `kit`, beside a `kit` type holding them.
    #[derive(Facet)]
    pub struct Card {
        pub presence: kit::Presence,
        pub shape: kit::Shape,
        pub shapes: Vec<Option<kit::Shape>>,
        pub badge: kit::Badge,
    }

    /// Builtin names declared in the other module: `kit::Set` for Swift, and
    /// the ROOT `Unit` for C# (which `kit::Tray` has to spell out).
    ///
    /// `kit::Tray` is not a field: its `()` makes it not `Hashable` in Swift,
    /// and Swift decides a ROOT type's conformance as if every type from
    /// another module were `Hashable` (#156).
    #[derive(Facet)]
    pub struct Shelf {
        pub set: kit::Set,
        pub ids: BTreeSet<u32>,
        pub unit: Unit,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[facet(fg::namespace = "b")]
    #[allow(dead_code)]
    pub enum Status {
        Up,
        Down,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[facet(fg::namespace = "b")]
    #[allow(dead_code)]
    pub enum Signal {
        Level(u8),
        Silent,
    }

    /// A type in namespace `a` holding enums from namespace `b`.
    #[derive(Facet)]
    #[facet(fg::namespace = "a")]
    pub struct Row {
        pub status: Status,
        pub signal: Signal,
    }

    /// References from ROOT into `kit`, and from `kit` into `kit`.
    pub fn get_registry() -> Registry {
        use kit::Tray;
        reflect!(Card, Sighting, Shelf, Tray).unwrap()
    }

    /// Gives the root module a type, which a Swift package needs for its root
    /// target to have sources.
    #[derive(Facet)]
    pub struct Table {
        pub row: Row,
    }

    /// References from namespace `a` into namespace `b`.
    pub fn get_sibling_registry() -> Registry {
        reflect!(Table).unwrap()
    }

    /// A type in namespace `kv` holding types pinned to ROOT, held in turn by
    /// a ROOT type, so the root module and `kv` reference each other.
    pub mod to_root {
        use facet::Facet;
        use facet_generate as fg;
        use facet_generate::{Registry, reflect};
        use serde::{Deserialize, Serialize};

        pub mod kv {
            use std::collections::BTreeMap;

            use facet::Facet;
            use facet_generate as fg;
            use serde::{Deserialize, Serialize};

            /// Shares its name with the ROOT enum, and is still a class.
            #[derive(Facet, Serialize, Deserialize)]
            #[facet(fg::namespace = "kv")]
            pub struct Presence {
                pub since: u64,
            }

            #[derive(Facet, Serialize, Deserialize)]
            #[facet(fg::namespace = "kv")]
            pub struct Entry {
                pub shared: super::Shared,
                pub level: super::Level,
                pub outcome: super::Outcome,
                /// Not called `presence`: C# would resolve the local
                /// `Presence.Deserialize` inside `Entry` to that property (#159).
                pub status: super::Presence,
                pub local: Presence,
            }

            /// ROOT types nested in generics, which keep their pin to ROOT.
            #[derive(Facet)]
            #[facet(fg::namespace = "kv")]
            pub struct Batch {
                pub many: Vec<Option<super::Shared>>,
                pub levels: BTreeMap<String, super::Level>,
                pub outcome: Option<super::Outcome>,
                pub statuses: Option<Vec<super::Presence>>,
            }
        }

        #[derive(Facet, Serialize, Deserialize)]
        #[facet(fg::namespace)]
        pub struct Shared {
            pub id: u32,
        }

        #[derive(Facet, Serialize, Deserialize)]
        #[repr(C)]
        #[facet(fg::namespace)]
        #[allow(dead_code)]
        pub enum Level {
            Low,
            High,
        }

        #[derive(Facet, Serialize, Deserialize)]
        #[repr(C)]
        #[facet(fg::namespace)]
        #[allow(dead_code)]
        pub enum Outcome {
            Score(u32),
            Missing,
        }

        /// Shares its name with the `kv` struct.
        #[derive(Facet, Serialize, Deserialize)]
        #[repr(C)]
        #[facet(fg::namespace)]
        #[allow(dead_code)]
        pub enum Presence {
            Online,
            Offline,
        }

        #[derive(Facet, Serialize, Deserialize)]
        pub struct App {
            pub entry: kv::Entry,
            pub shared: Shared,
        }

        /// References from ROOT into `kv`, and from `kv` back into ROOT.
        pub fn get_registry() -> Registry {
            use kv::Batch;
            reflect!(App, Batch).unwrap()
        }

        /// References from `kv` into ROOT only.
        pub fn get_namespace_registry() -> Registry {
            use kv::{Batch, Entry};
            reflect!(Entry, Batch).unwrap()
        }
    }

    /// Types with no namespace attribute, reached only from a type in `detail`.
    ///
    /// So they are generated in `detail` too, and every reference to them,
    /// however it is wrapped, is to `detail` (#167). A ROOT type holds the
    /// `detail` one, so a reference from `detail` to ROOT would make each module
    /// depend on the other.
    pub mod inherited {
        use std::collections::BTreeMap;

        use facet::Facet;
        use facet_generate as fg;
        use facet_generate::{Registry, reflect};

        #[derive(Facet)]
        pub struct Neighbour {
            pub id: u32,
        }

        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        pub enum Visit {
            Planned(Option<Neighbour>),
            Done,
        }

        #[derive(Facet)]
        pub struct Neighbourhood {
            pub manager: Option<Neighbour>,
            pub reports: Vec<Neighbour>,
            pub by_name: BTreeMap<String, Neighbour>,
            pub deputies: Option<Vec<Neighbour>>,
            pub visits: Vec<Visit>,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "detail")]
        pub struct ViewModel {
            pub neighbourhood: Neighbourhood,
        }

        #[derive(Facet)]
        pub struct App {
            pub detail: ViewModel,
        }

        pub fn get_registry() -> Registry {
            reflect!(App).unwrap()
        }
    }
}

/// An internally tagged enum with one newtype variant for each kind of payload.
///
/// `serde_json` writes a payload's fields into the object that holds the tag.
/// It refuses to write a payload that is not written as an object.
pub mod internal_payloads {
    use std::collections::BTreeMap;

    use facet::Facet;
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    #[facet(tag = "type")]
    #[serde(tag = "type")]
    pub enum Tagged {
        Fields(Point),
        Map(BTreeMap<String, u32>),
        StringMap(BTreeMap<String, String>),
        Unit(UnitStruct),
        Empty(Empty),
        NewTypeOverStruct(NewTypeOverStruct),
        NewTypeOverPrimitive(NewTypeOverPrimitive),
        TupleStruct(TupleStruct),
        NewTypeOverMap(NewTypeOverMap),
        NewTypeOverIntMap(NewTypeOverIntMap),
        Optional(Option<Point>),
        Primitive(u8),
        Internal(Internal),
        Adjacent(Adjacent),
        External(External),
        AllUnit(AllUnit),
        NewTypeOverExternal(NewTypeOverExternal),
        NewTypeOverNewTypeOverExternal(NewTypeOverNewTypeOverExternal),
        NewTypeOverAllUnit(NewTypeOverAllUnit),
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct UnitStruct;

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Empty {}

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct NewTypeOverStruct(pub Point);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct NewTypeOverPrimitive(pub u8);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct TupleStruct(pub u8, pub i16);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct NewTypeOverMap(pub BTreeMap<String, String>);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct NewTypeOverIntMap(pub BTreeMap<String, u32>);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    #[facet(tag = "kind")]
    #[serde(tag = "kind")]
    pub enum Internal {
        Plain,
        Fields { n: u8 },
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    #[facet(tag = "t", content = "c")]
    #[serde(tag = "t", content = "c")]
    pub enum Adjacent {
        Plain,
        Wrapped(u8),
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum External {
        Plain,
        Wrapped(u8),
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct NewTypeOverExternal(pub External);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct NewTypeOverNewTypeOverExternal(pub NewTypeOverExternal);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct NewTypeOverAllUnit(pub AllUnit);

    /// Swift codes an enum with only unit variants as a bare string.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum AllUnit {
        Low,
        High,
    }

    const POINT: Point = Point { x: 1, y: -1 };

    /// Returns the Rust value for the case `name`. The Swift side builds the
    /// same value under the same name.
    pub fn value(name: &str) -> Tagged {
        match name {
            "Fields" => Tagged::Fields(POINT),
            "Map" => Tagged::Map(BTreeMap::from([("a".to_string(), 1)])),
            "StringMap" => Tagged::StringMap(BTreeMap::from([("a".to_string(), "b".to_string())])),
            "Unit" => Tagged::Unit(UnitStruct),
            "Empty" => Tagged::Empty(Empty {}),
            "NewTypeOverStruct" => Tagged::NewTypeOverStruct(NewTypeOverStruct(POINT)),
            "NewTypeOverPrimitive" => Tagged::NewTypeOverPrimitive(NewTypeOverPrimitive(5)),
            "TupleStruct" => Tagged::TupleStruct(TupleStruct(1, -1)),
            "NewTypeOverMap" => Tagged::NewTypeOverMap(NewTypeOverMap(BTreeMap::from([(
                "a".to_string(),
                "b".to_string(),
            )]))),
            "NewTypeOverIntMap" => {
                Tagged::NewTypeOverIntMap(NewTypeOverIntMap(BTreeMap::from([("a".to_string(), 1)])))
            }
            "OptionalSome" => Tagged::Optional(Some(POINT)),
            "OptionalNone" => Tagged::Optional(None),
            "Primitive" => Tagged::Primitive(5),
            "InternalPlain" => Tagged::Internal(Internal::Plain),
            "InternalFields" => Tagged::Internal(Internal::Fields { n: 3 }),
            "AdjacentPlain" => Tagged::Adjacent(Adjacent::Plain),
            "AdjacentWrapped" => Tagged::Adjacent(Adjacent::Wrapped(3)),
            "ExternalPlain" => Tagged::External(External::Plain),
            "ExternalWrapped" => Tagged::External(External::Wrapped(3)),
            "AllUnit" => Tagged::AllUnit(AllUnit::High),
            "NewTypeOverExternal" => {
                Tagged::NewTypeOverExternal(NewTypeOverExternal(External::Plain))
            }
            "NewTypeOverNewTypeOverExternal" => Tagged::NewTypeOverNewTypeOverExternal(
                NewTypeOverNewTypeOverExternal(NewTypeOverExternal(External::Plain)),
            ),
            "NewTypeOverAllUnit" => Tagged::NewTypeOverAllUnit(NewTypeOverAllUnit(AllUnit::High)),
            _ => panic!("no case {name}"),
        }
    }

    /// The JSON that each case in `names` is read from: what `serde_json`
    /// writes for it, or, if `serde_json` refuses to write it, an object with
    /// the tag only. The result maps each name to its JSON.
    pub fn inputs(names: &[&str]) -> serde_json::Value {
        names
            .iter()
            .map(|name| {
                let json = serde_json::to_string(&value(name)).unwrap_or_else(|_| {
                    let tag = name.trim_end_matches("Some").trim_end_matches("None");
                    format!(r#"{{"type":"{tag}"}}"#)
                });
                ((*name).to_string(), serde_json::Value::String(json))
            })
            .collect()
    }

    /// Checks the lines that a program printed for each case in `names`.
    ///
    /// The lines are `ENC:NAME:…` and `DEC:NAME:…`. If `serde_json` writes the
    /// case, the program must write the same JSON and read `serde_json`'s JSON
    /// back as an equal value (`EQUAL`). If `serde_json` refuses to write it, the
    /// program must refuse to write it and to read the tag alone (`THROWS`).
    pub fn check_outputs(language: &str, names: &[&str], output: &str) {
        let line = |kind: &str, name: &str| {
            let prefix = format!("{kind}:{name}:");
            output
                .lines()
                .find_map(|line| line.strip_prefix(&prefix))
                .unwrap_or_else(|| panic!("{language} printed no {prefix}\n{output}"))
                .to_string()
        };
        for name in names {
            let encoded = line("ENC", name);
            let decoded = line("DEC", name);
            if let Ok(reference) = serde_json::to_string(&value(name)) {
                let actual: serde_json::Value = serde_json::from_str(&encoded)
                    .unwrap_or_else(|_| panic!("{language} {name}: wrote {encoded}"));
                let expected: serde_json::Value = serde_json::from_str(&reference).unwrap();
                assert_eq!(actual, expected, "{language} {name}: wrote {encoded}");
                assert_eq!(decoded, "EQUAL", "{language} {name}: read {reference}");
            } else {
                assert!(
                    encoded.starts_with("THROWS"),
                    "{language} {name}: wrote {encoded}"
                );
                assert!(
                    decoded.starts_with("THROWS"),
                    "{language} {name}: read {decoded}"
                );
            }
        }
    }
}

/// An internally tagged enum whose newtype variants hold `()` (#369).
///
/// A variant holds `()` directly, in a newtype struct, or in a newtype struct
/// over a newtype struct. `serde_json` writes each variant as the tag alone,
/// and reads only the tag alone.
///
/// A Swift enum that holds `()` is not `Equatable`, so this enum is not part of
/// [`internal_payloads`].
pub mod internal_unit_payloads {
    use facet::Facet;
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    #[facet(tag = "type")]
    #[serde(tag = "type")]
    pub enum Tagged {
        Bare(()),
        Wrapped(NewTypeOverUnit),
        Nested(NewTypeOverNewTypeOverUnit),
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct NewTypeOverUnit(pub ());

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct NewTypeOverNewTypeOverUnit(pub NewTypeOverUnit);

    /// Returns the Rust value for the case `name`. A program in another
    /// language builds the same value under the same name.
    pub fn value(name: &str) -> Tagged {
        match name {
            "Bare" => Tagged::Bare(()),
            "Wrapped" => Tagged::Wrapped(NewTypeOverUnit(())),
            "Nested" => Tagged::Nested(NewTypeOverNewTypeOverUnit(NewTypeOverUnit(()))),
            _ => panic!("no case {name}"),
        }
    }

    /// For each case, JSON that has a field in addition to the tag.
    /// `serde_json` does not read it.
    pub const fn extra_field_inputs() -> [(&'static str, &'static str); 3] {
        [
            ("Bare", r#"{"type":"Bare","x":1}"#),
            ("Wrapped", r#"{"type":"Wrapped","x":1}"#),
            ("Nested", r#"{"type":"Nested","x":1}"#),
        ]
    }
}

/// A module whose own types use almost no formats, and the formats that a
/// plugin uses in that module all the same (#425). The plugin declares the
/// formats with `referenced_formats`.
pub mod plugin_formats {
    use facet::Facet;
    use facet_generate as fg;
    use facet_generate::{
        Registry, reflect,
        reflection::format::{Format, QualifiedTypeName},
    };

    /// The only type of the root module. Its only format is `bool`.
    #[derive(Facet)]
    pub struct App {
        pub flag: bool,
    }

    /// A type that no type of the root module refers to. The plugin uses it
    /// only through a format.
    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    pub struct Presence {
        pub online: bool,
    }

    pub fn app() -> QualifiedTypeName {
        QualifiedTypeName::root("App".to_string())
    }

    pub fn presence() -> QualifiedTypeName {
        QualifiedTypeName::namespaced("kit".to_string(), "Presence".to_string())
    }

    pub fn get_registry() -> Registry {
        reflect!(App, Presence).unwrap()
    }

    /// One format for each serializer helper and each type alias that the
    /// generators declare only when a module uses a format, in registry
    /// spelling.
    pub fn formats() -> Vec<Format> {
        vec![
            Format::Option(Box::new(Format::U64)),
            Format::Seq(Box::new(Format::Str)),
            Format::Set(Box::new(Format::I32)),
            Format::Map {
                key: Box::new(Format::Str),
                value: Box::new(Format::U128),
            },
            Format::TupleArray {
                content: Box::new(Format::U16),
                size: 3,
            },
            Format::Tuple(vec![Format::Bool, Format::U8, Format::I16, Format::U32]),
            Format::Char,
            Format::Uuid,
            Format::Bytes,
            Format::Option(Box::new(Format::TypeName(presence()))),
        ]
    }
}

/// Puts a line terminator in the docs of a registry, to show that each
/// generator writes a doc with a line terminator as code that builds.
pub mod doc_separator {
    use facet_generate::{
        Registry,
        reflection::format::{ContainerFormat, Doc, EnumFormat, Format, Named, VariantFormat},
    };

    /// The mark that [`put_separator`] replaces in the docs of a registry. A
    /// test writes it in the Rust docs of its types.
    pub const SEPARATOR_MARK: char = '~';

    /// Puts the lines of a doc in a fenced code block if `fenced` is true.
    pub fn fence(lines: Vec<String>, fenced: bool) -> Vec<String> {
        if fenced {
            std::iter::once("```".to_string())
                .chain(lines)
                .chain(std::iter::once("```".to_string()))
                .collect()
        } else {
            lines
        }
    }

    /// Replaces each [`SEPARATOR_MARK`] in the docs of `registry` with
    /// `separator`, and returns the number of docs that it changed. If `fenced`
    /// is true, it also puts each doc that it changed in a fenced code block.
    pub fn put_separator(registry: &mut Registry, separator: &str, fenced: bool) -> usize {
        fn replace(doc: &mut Doc, separator: &str, fenced: bool) -> usize {
            if !doc
                .comments()
                .iter()
                .any(|line| line.contains(SEPARATOR_MARK))
            {
                return 0;
            }
            let lines = doc
                .comments()
                .iter()
                .map(|line| line.replace(SEPARATOR_MARK, separator))
                .collect();
            let mut changed = Doc::new();
            for line in fence(lines, fenced) {
                changed.push(line);
            }
            *doc = changed;
            1
        }

        fn replace_fields(fields: &mut [Named<Format>], separator: &str, fenced: bool) -> usize {
            fields
                .iter_mut()
                .map(|field| replace(&mut field.doc, separator, fenced))
                .sum()
        }

        let mut count = 0;
        for container in registry.values_mut() {
            count += match container {
                ContainerFormat::UnitStruct(doc)
                | ContainerFormat::NewTypeStruct(_, doc)
                | ContainerFormat::TupleStruct(_, doc) => replace(doc, separator, fenced),
                ContainerFormat::Struct(fields, doc) => {
                    replace(doc, separator, fenced) + replace_fields(fields, separator, fenced)
                }
                ContainerFormat::Enum(EnumFormat { variants, doc, .. }) => {
                    let mut count = replace(doc, separator, fenced);
                    for variant in variants.values_mut() {
                        count += replace(&mut variant.doc, separator, fenced);
                        if let VariantFormat::Struct(fields) = &mut variant.value {
                            count += replace_fields(fields, separator, fenced);
                        }
                    }
                    count
                }
            };
        }
        count
    }
}
