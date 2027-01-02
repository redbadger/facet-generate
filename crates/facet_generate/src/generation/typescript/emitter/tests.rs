//! Snapshot tests for the TypeScript emitter — **no serialization**.
//!
//! Each test defines one or more Rust types annotated with `#[derive(Facet)]`,
//! runs them through the [`emit!`] macro with no plugins, and asserts the
//! generated TypeScript source against an [`insta`] inline snapshot.
//!
//! Because no plugins are configured, the output contains only plain type declarations
//! (`export class` for structs, discriminated-union `export type` for enums) with no
//! `serialize`/`deserialize` methods.
//!
//! # Coverage
//!
//! | Category | What is tested |
//! |----------|----------------|
//! | Structs | Unit structs (with/without body), newtype wrappers, tuple structs, structs with primitive and user-defined fields |
//! | Tuples | 2-tuple, 3-tuple, 4-tuple (via `Tuple<[…]>` type alias) |
//! | Enums | Unit variants, newtype/tuple variants, struct variants, mixed-variant enums |
//! | Collections | `Vec`, `HashMap`/`BTreeMap`, `HashSet`/`BTreeSet`, fixed-size arrays (`ListTuple`) |
//! | Optional | `Option<T>` fields (mapped to `Optional<T>`, i.e. `T \| null`) |
//! | Pointers | `Box`, `Rc`, `Arc` (all transparent in generated output) |
//! | Bytes | `#[facet(fg::bytes)]` fields (mapped to `Uint8Array` via `bytes` alias) |
//! | Modules | Cross-namespace references via `import * as Namespace` wildcard imports |

#![allow(clippy::too_many_lines)]
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use crate as fg;
use facet::Facet;

use super::*;
use crate::generation::{GenerationError, plugin::Item};
use crate::{emit, emit_two_modules, generation::typescript::TypeScriptCodeGenerator};

#[test]
fn test_format_type_aliases() {
    let input = BTreeSet::from([
        "bool".to_string(),
        "bytes".to_string(),
        "char".to_string(),
        "float32".to_string(),
        "float64".to_string(),
        "int128".to_string(),
        "int16".to_string(),
        "int32".to_string(),
        "int64".to_string(),
        "int8".to_string(),
        "list_tuple".to_string(),
        "option".to_string(),
        "seq".to_string(),
        "str".to_string(),
        "tuple".to_string(),
        "uint128".to_string(),
        "uint16".to_string(),
        "uint32".to_string(),
        "uint64".to_string(),
        "uint8".to_string(),
        "unit".to_string(),
    ]);
    let actual = format_type_aliases(&input);
    insta::assert_snapshot!(&actual, @"
    type bool = boolean;
    type bytes = Uint8Array;
    type char = string;
    type float32 = number;
    type float64 = number;
    type int128 = bigint;
    type int16 = number;
    type int32 = number;
    type int64 = bigint;
    type int8 = number;
    type ListTuple<T extends any[]> = T[];
    type Optional<T> = T | null;
    type Seq<T> = T[];
    type str = string;
    type Tuple<T extends any[]> = T;
    type uint128 = bigint;
    type uint16 = number;
    type uint32 = number;
    type uint64 = bigint;
    type uint8 = number;
    type unit = null;
    ");
}

#[test]
fn unit_struct() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct UnitStruct;

    let actual = emit!(UnitStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    /**
     * line 1
     * line 2
     */
    export class UnitStruct {
        constructor () {
        }
    }
    ");
}

#[test]
fn unit_struct_empty_body() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct UnitStruct {}

    let actual = emit!(UnitStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    /**
     * line 1
     * line 2
     */
    export class UnitStruct {
        constructor () {
        }
    }
    ");
}

#[test]
fn newtype_struct() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct NewType(String);

    let actual = emit!(NewType as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    /**
     * line 1
     * line 2
     */
    export class NewType {
        constructor (public value: str) {
        }
    }
    ");
}

/// A tuple struct and a tuple variant with no fields left (#315).
#[test]
fn empty_tuple_struct_and_variant() {
    #[derive(Facet)]
    #[allow(unused)]
    struct Skipped(#[facet(skip)] u8, #[facet(skip)] u8);

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Gone(#[facet(skip)] u8, #[facet(skip)] u8),
        Kept(u8),
    }

    let actual = emit!(Skipped, MyEnum as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type MyEnum =
        | { kind: "Gone" }
        | { kind: "Kept"; value: uint8 };

    export const myEnumGone = (): MyEnum => ({ kind: "Gone" });

    export const myEnumKept = (value: uint8): MyEnum => ({ kind: "Kept", value });

    export function matchMyEnum<R>(value: MyEnum, cases: {
        Gone: (v: Extract<MyEnum, { kind: "Gone" }>) => R;
        Kept: (v: Extract<MyEnum, { kind: "Kept" }>) => R;
    }): R {
        return cases[value.kind as MyEnum["kind"]](value as never);
    }


    export class Skipped {
        constructor () {
        }
    }
    "#);
}

/// A struct with every field skipped, a struct with no fields, and variants
/// with no fields left (#316). The fix for #316 changes their JSON, but this
/// output must not change.
#[test]
fn empty_struct_and_variants() {
    #[derive(Facet)]
    #[allow(unused)]
    struct Skipped {
        #[facet(skip)]
        a: u8,
    }

    #[derive(Facet)]
    struct NoFields {}

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Kept(u8),
        V {
            #[facet(skip)]
            a: u8,
        },
        T(),
        S {},
    }

    let actual = emit!(Skipped, NoFields, MyEnum as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type MyEnum =
        | { kind: "Kept"; value: uint8 }
        | { kind: "V" }
        | { kind: "T" }
        | { kind: "S" };

    export const myEnumKept = (value: uint8): MyEnum => ({ kind: "Kept", value });

    export const myEnumV = (): MyEnum => ({ kind: "V" });

    export const myEnumT = (): MyEnum => ({ kind: "T" });

    export const myEnumS = (): MyEnum => ({ kind: "S" });

    export function matchMyEnum<R>(value: MyEnum, cases: {
        Kept: (v: Extract<MyEnum, { kind: "Kept" }>) => R;
        V: (v: Extract<MyEnum, { kind: "V" }>) => R;
        T: (v: Extract<MyEnum, { kind: "T" }>) => R;
        S: (v: Extract<MyEnum, { kind: "S" }>) => R;
    }): R {
        return cases[value.kind as MyEnum["kind"]](value as never);
    }


    export class NoFields {
        constructor () {
        }
    }


    export class Skipped {
        constructor () {
        }
    }
    "#);
}

/// An enum with every variant skipped, and a struct that holds one (#383).
/// The emitter wrote `export type Vacant =;`, which did not parse
/// (TS1110 "Type expected"). With `never` in its place, `matchVacant` still
/// read `value.kind` of a `never` (TS2339, TS2349).
#[test]
fn enum_with_only_skipped_variants_in_a_struct() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Vacant {
        #[facet(skip)]
        Hidden,
    }

    #[derive(Facet)]
    struct Holder {
        maybe: Option<Vacant>,
    }

    let actual = emit!(Vacant, Holder as TypeScript).unwrap();
    assert!(actual.contains("export type Vacant = never;\n"), "{actual}");
    assert!(!actual.contains("value.kind"), "{actual}");
}

#[test]
fn tuple_struct() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct TupleStruct(String, i32);

    let actual = emit!(TupleStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    /**
     * line 1
     * line 2
     */
    export class TupleStruct {
        constructor (public field0: str, public field1: int32) {
        }
    }
    ");
}

#[test]
fn struct_with_fields_of_primitive_types() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct StructWithFields {
        unit: (),
        phantom: std::marker::PhantomData<u8>,
        bool: bool,
        i8: i8,
        i16: i16,
        i32: i32,
        i64: i64,
        i128: i128,
        u8: u8,
        u16: u16,
        u32: u32,
        u64: u64,
        u128: u128,
        f32: f32,
        f64: f64,
        char: char,
        string: String,
    }

    let actual = emit!(StructWithFields as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    /**
     * line 1
     * line 2
     */
    export class StructWithFields {
        constructor (public unit: unit, public phantom: unit, public bool: bool, public i8: int8, public i16: int16, public i32: int32, public i64: int64, public i128: int128, public u8: uint8, public u16: uint16, public u32: uint32, public u64: uint64, public u128: uint128, public f32: float32, public f64: float64, public char: char, public string: str) {
        }
    }
    ");
}

#[test]
fn struct_with_fields_of_user_types() {
    #[derive(Facet)]
    struct Inner1 {
        field1: String,
    }

    #[derive(Facet)]
    struct Inner2(String);

    #[derive(Facet)]
    struct Inner3(String, i32);

    #[derive(Facet)]
    struct Outer {
        one: Inner1,
        two: Inner2,
        three: Inner3,
    }

    let actual = emit!(Outer as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class Inner1 {
        constructor (public field1: str) {
        }
    }


    export class Inner2 {
        constructor (public value: str) {
        }
    }


    export class Inner3 {
        constructor (public field0: str, public field1: int32) {
        }
    }


    export class Outer {
        constructor (public one: Inner1, public two: Inner2, public three: Inner3) {
        }
    }
    ");
}

#[test]
fn struct_with_field_that_is_a_2_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        one: (String, i32),
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public one: Tuple<[str, int32]>) {
        }
    }
    ");
}

#[test]
fn struct_with_field_that_is_a_3_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        one: (String, i32, u16),
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public one: Tuple<[str, int32, uint16]>) {
        }
    }
    ");
}

#[test]
fn struct_with_field_that_is_a_4_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        one: (String, i32, u16, f32),
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public one: Tuple<[str, int32, uint16, float32]>) {
        }
    }
    ");
}

#[test]
fn enum_with_unit_variants() {
    /// line one
    #[derive(Facet)]
    #[repr(C)]
    /// line two
    #[allow(unused)]
    enum EnumWithUnitVariants {
        /// variant one
        Variant1,
        /// variant two
        Variant2,
        /// variant three
        Variant3,
    }

    let actual = emit!(EnumWithUnitVariants as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @r#"


    /**
     * line one
     * line two
     */
    export type EnumWithUnitVariants =
        | {
            /** variant one */
            kind: "Variant1";
        }
        | {
            /** variant two */
            kind: "Variant2";
        }
        | {
            /** variant three */
            kind: "Variant3";
        };

    /** variant one */
    export const enumWithUnitVariantsVariant1 = (): EnumWithUnitVariants => ({ kind: "Variant1" });

    /** variant two */
    export const enumWithUnitVariantsVariant2 = (): EnumWithUnitVariants => ({ kind: "Variant2" });

    /** variant three */
    export const enumWithUnitVariantsVariant3 = (): EnumWithUnitVariants => ({ kind: "Variant3" });

    export function matchEnumWithUnitVariants<R>(value: EnumWithUnitVariants, cases: {
        Variant1: (v: Extract<EnumWithUnitVariants, { kind: "Variant1" }>) => R;
        Variant2: (v: Extract<EnumWithUnitVariants, { kind: "Variant2" }>) => R;
        Variant3: (v: Extract<EnumWithUnitVariants, { kind: "Variant3" }>) => R;
    }): R {
        return cases[value.kind as EnumWithUnitVariants["kind"]](value as never);
    }
    "#);
}

#[test]
fn enum_with_unit_struct_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        // TS has no separate "unit struct variant" representation, so this maps
        // to the same empty variant class shape as a unit variant.
        Variant1 {},
    }

    let actual = emit!(MyEnum as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type MyEnum =
        | { kind: "Variant1" };

    export const myEnumVariant1 = (): MyEnum => ({ kind: "Variant1" });

    export function matchMyEnum<R>(value: MyEnum, cases: {
        Variant1: (v: Extract<MyEnum, { kind: "Variant1" }>) => R;
    }): R {
        return cases[value.kind as MyEnum["kind"]](value as never);
    }
    "#);
}

#[test]
fn enum_with_1_tuple_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Variant1(String),
    }

    let actual = emit!(MyEnum as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type MyEnum =
        | { kind: "Variant1"; value: str };

    export const myEnumVariant1 = (value: str): MyEnum => ({ kind: "Variant1", value });

    export function matchMyEnum<R>(value: MyEnum, cases: {
        Variant1: (v: Extract<MyEnum, { kind: "Variant1" }>) => R;
    }): R {
        return cases[value.kind as MyEnum["kind"]](value as never);
    }
    "#);
}

#[test]
fn enum_with_newtype_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Variant1(String),
        Variant2(i32),
    }

    let actual = emit!(MyEnum as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type MyEnum =
        | { kind: "Variant1"; value: str }
        | { kind: "Variant2"; value: int32 };

    export const myEnumVariant1 = (value: str): MyEnum => ({ kind: "Variant1", value });

    export const myEnumVariant2 = (value: int32): MyEnum => ({ kind: "Variant2", value });

    export function matchMyEnum<R>(value: MyEnum, cases: {
        Variant1: (v: Extract<MyEnum, { kind: "Variant1" }>) => R;
        Variant2: (v: Extract<MyEnum, { kind: "Variant2" }>) => R;
    }): R {
        return cases[value.kind as MyEnum["kind"]](value as never);
    }
    "#);
}

#[test]
fn enum_with_tuple_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Variant1(String, i32),
        Variant2(bool, f64, u8),
    }

    let actual = emit!(MyEnum as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type MyEnum =
        | { kind: "Variant1"; field0: str; field1: int32 }
        | { kind: "Variant2"; field0: bool; field1: float64; field2: uint8 };

    export const myEnumVariant1 = (field0: str, field1: int32): MyEnum => ({ kind: "Variant1", field0, field1 });

    export const myEnumVariant2 = (field0: bool, field1: float64, field2: uint8): MyEnum => ({ kind: "Variant2", field0, field1, field2 });

    export function matchMyEnum<R>(value: MyEnum, cases: {
        Variant1: (v: Extract<MyEnum, { kind: "Variant1" }>) => R;
        Variant2: (v: Extract<MyEnum, { kind: "Variant2" }>) => R;
    }): R {
        return cases[value.kind as MyEnum["kind"]](value as never);
    }
    "#);
}

#[test]
fn enum_with_struct_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Variant1 { field1: String, field2: i32 },
    }

    let actual = emit!(MyEnum as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type MyEnum =
        | { kind: "Variant1"; field1: str; field2: int32 };

    export const myEnumVariant1 = (field1: str, field2: int32): MyEnum => ({ kind: "Variant1", field1, field2 });

    export function matchMyEnum<R>(value: MyEnum, cases: {
        Variant1: (v: Extract<MyEnum, { kind: "Variant1" }>) => R;
    }): R {
        return cases[value.kind as MyEnum["kind"]](value as never);
    }
    "#);
}

#[test]
fn enum_with_mixed_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Unit,
        NewType(String),
        Tuple(String, i32),
        Struct { field: bool },
    }

    let actual = emit!(MyEnum as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type MyEnum =
        | { kind: "Unit" }
        | { kind: "NewType"; value: str }
        | { kind: "Tuple"; field0: str; field1: int32 }
        | { kind: "Struct"; field: bool };

    export const myEnumUnit = (): MyEnum => ({ kind: "Unit" });

    export const myEnumNewType = (value: str): MyEnum => ({ kind: "NewType", value });

    export const myEnumTuple = (field0: str, field1: int32): MyEnum => ({ kind: "Tuple", field0, field1 });

    export const myEnumStruct = (field: bool): MyEnum => ({ kind: "Struct", field });

    export function matchMyEnum<R>(value: MyEnum, cases: {
        Unit: (v: Extract<MyEnum, { kind: "Unit" }>) => R;
        NewType: (v: Extract<MyEnum, { kind: "NewType" }>) => R;
        Tuple: (v: Extract<MyEnum, { kind: "Tuple" }>) => R;
        Struct: (v: Extract<MyEnum, { kind: "Struct" }>) => R;
    }): R {
        return cases[value.kind as MyEnum["kind"]](value as never);
    }
    "#);
}

#[test]
fn struct_with_vec_field() {
    #[derive(Facet)]
    struct MyStruct {
        items: Vec<String>,
        numbers: Vec<i32>,
        nested_items: Vec<Vec<String>>,
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public items: Seq<str>, public numbers: Seq<int32>, public nested_items: Seq<Seq<str>>) {
        }
    }
    ");
}

#[test]
fn struct_with_option_field() {
    #[derive(Facet)]
    #[allow(clippy::struct_field_names)]
    struct MyStruct {
        optional_string: Option<String>,
        optional_number: Option<i32>,
        optional_bool: Option<bool>,
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public optional_string: Optional<str>, public optional_number: Optional<int32>, public optional_bool: Optional<bool>) {
        }
    }
    ");
}

#[test]
fn struct_with_hashmap_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_to_int: HashMap<String, i32>,
        int_to_bool: HashMap<i32, bool>,
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public string_to_int: Map<str,int32>, public int_to_bool: Map<int32,bool>) {
        }
    }
    ");
}

#[test]
fn struct_with_nested_generics() {
    #[derive(Facet)]
    struct MyStruct {
        optional_list: Option<Vec<String>>,
        list_of_optionals: Vec<Option<i32>>,
        map_to_list: HashMap<String, Vec<bool>>,
        optional_map: Option<HashMap<String, i32>>,
        complex: Vec<Option<HashMap<String, Vec<bool>>>>,
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public optional_list: Optional<Seq<str>>, public list_of_optionals: Seq<Optional<int32>>, public map_to_list: Map<str,Seq<bool>>, public optional_map: Optional<Map<str,int32>>, public complex: Seq<Optional<Map<str,Seq<bool>>>>) {
        }
    }
    ");
}

#[test]
fn struct_with_array_field() {
    #[derive(Facet)]
    #[allow(clippy::struct_field_names)]
    struct MyStruct {
        fixed_array: [i32; 5],
        byte_array: [u8; 32],
        string_array: [String; 3],
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public fixed_array: ListTuple<[int32]>, public byte_array: ListTuple<[uint8]>, public string_array: ListTuple<[str]>) {
        }
    }
    ");
}

#[test]
fn struct_with_btreemap_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_to_int: BTreeMap<String, i32>,
        int_to_bool: BTreeMap<i32, bool>,
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public string_to_int: Map<str,int32>, public int_to_bool: Map<int32,bool>) {
        }
    }
    ");
}

#[test]
fn struct_with_hashset_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_set: HashSet<String>,
        int_set: HashSet<i32>,
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public string_set: Seq<str>, public int_set: Seq<int32>) {
        }
    }
    ");
}

#[test]
fn struct_with_btreeset_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_set: BTreeSet<String>,
        int_set: BTreeSet<i32>,
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public string_set: Seq<str>, public int_set: Seq<int32>) {
        }
    }
    ");
}

#[test]
fn struct_with_box_field() {
    #[derive(Facet)]
    #[allow(clippy::box_collection)]
    struct MyStruct {
        boxed_string: Box<String>,
        boxed_int: Box<i32>,
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public boxed_string: str, public boxed_int: int32) {
        }
    }
    ");
}

#[test]
fn struct_with_rc_field() {
    #[derive(Facet)]
    struct MyStruct {
        rc_string: Rc<String>,
        rc_int: Rc<i32>,
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public rc_string: str, public rc_int: int32) {
        }
    }
    ");
}

#[test]
fn struct_with_arc_field() {
    #[derive(Facet)]
    struct MyStruct {
        arc_string: Arc<String>,
        arc_int: Arc<i32>,
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public arc_string: str, public arc_int: int32) {
        }
    }
    ");
}

#[test]
fn struct_with_mixed_collections_and_pointers() {
    #[derive(Facet)]
    #[allow(clippy::box_collection)]
    struct MyStruct {
        vec_of_sets: Vec<HashSet<String>>,
        optional_btree: Option<BTreeMap<String, i32>>,
        boxed_vec: Box<Vec<String>>,
        arc_option: Arc<Option<String>>,
        array_of_boxes: [Box<i32>; 3],
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public vec_of_sets: Seq<Seq<str>>, public optional_btree: Optional<Map<str,int32>>, public boxed_vec: Seq<str>, public arc_option: Optional<str>, public array_of_boxes: ListTuple<[int32]>) {
        }
    }
    ");
}

#[test]
fn struct_with_bytes_field() {
    #[derive(Facet)]
    struct MyStruct {
        #[facet(fg::bytes)]
        data: Vec<u8>,
        name: String,
        #[facet(fg::bytes)]
        header: Vec<u8>,
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public data: bytes, public name: str, public header: bytes) {
        }
    }
    ");
}

#[test]
fn struct_with_bytes_field_and_slice() {
    #[derive(Facet)]
    struct MyStruct {
        #[facet(fg::bytes)]
        data: &'static [u8],
        name: String,
        #[facet(fg::bytes)]
        header: Vec<u8>,
        optional_bytes: Option<Vec<u8>>,
    }

    let actual = emit!(MyStruct as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public data: bytes, public name: str, public header: bytes, public optional_bytes: Optional<Seq<uint8>>) {
        }
    }
    ");
}

#[test]
fn type_in_root_and_named_namespace() {
    #[derive(Facet)]
    struct Child {
        value: String,
    }

    mod other {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[facet(fg::namespace = "other")]
        pub struct Child {
            value: i32,
        }
    }

    #[derive(Facet)]
    struct Parent {
        child: Child,
        other_child: other::Child,
    }

    let (other, root) = emit_two_modules!(TypeScriptCodeGenerator, Parent, "root");
    insta::assert_snapshot!(other, @"
    type int32 = number;

    export class Child {
        constructor (public value: int32) {
        }
    }
    ");
    insta::assert_snapshot!(root, @r#"
    import * as Other from "./other";
    type str = string;

    export class Child {
        constructor (public value: str) {
        }
    }

    export class Parent {
        constructor (public child: Child, public other_child: Other.Child) {
        }
    }
    "#);
}

// ---------------------------------------------------------------------------
// Plugin `type_items` hook
// ---------------------------------------------------------------------------

/// A plugin that records each `type_items` call in an item, to show for what the
/// hook is called and with what context.
#[derive(Debug)]
struct TypeItemsProbe;

impl EmitterPlugin<TypeScript> for TypeItemsProbe {
    fn type_items(&self, ctx: &EmitContext) -> std::result::Result<Vec<Item>, GenerationError> {
        let call = format!(
            "// type_items: {} (variant: {})",
            ctx.name(),
            ctx.is_variant()
        );
        Ok(vec![Item::extension(ctx.name(), Code::raw(call))])
    }
}

#[test]
fn type_items_is_called_once_for_a_class() {
    #[derive(Facet)]
    struct Point {
        x: i32,
    }

    let actual = emit!(Point as TypeScript with TypeItemsProbe).unwrap();
    insta::assert_snapshot!(actual, @"


    export class Point {
        constructor (public x: int32) {
        }
    }

    // type_items: Point (variant: false)
    ");
}

#[test]
fn type_items_is_called_once_for_an_enum_not_per_variant() {
    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the payload only has to exist for reflection")]
    enum Shape {
        Empty,
        Round(u32),
    }

    let actual = emit!(Shape as TypeScript with TypeItemsProbe).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type Shape =
        | { kind: "Empty" }
        | { kind: "Round"; value: uint32 };

    export const shapeEmpty = (): Shape => ({ kind: "Empty" });

    export const shapeRound = (value: uint32): Shape => ({ kind: "Round", value });

    export function matchShape<R>(value: Shape, cases: {
        Empty: (v: Extract<Shape, { kind: "Empty" }>) => R;
        Round: (v: Extract<Shape, { kind: "Round" }>) => R;
    }): R {
        return cases[value.kind as Shape["kind"]](value as never);
    }

    // type_items: Shape (variant: false)
    "#);
}

// ---------------------------------------------------------------------------
// Public type-rendering function
// ---------------------------------------------------------------------------

#[test]
fn render_type_matches_the_emitter() {
    use crate::reflection::format::{Namespace, QualifiedTypeName};

    let config = CodeGeneratorConfig::new("test".to_string());

    assert_eq!(code::render_type(&Format::I32, &config).as_str(), "int32");
    assert_eq!(
        code::render_type(&Format::Seq(Box::new(Format::Str)), &config).as_str(),
        "Seq<str>"
    );
    assert_eq!(
        code::render_type(&Format::Option(Box::new(Format::Bool)), &config).as_str(),
        "Optional<bool>"
    );
    assert_eq!(
        code::render_type(
            &Format::TypeName(QualifiedTypeName {
                namespace: Namespace::Named("other".to_string()),
                name: "Child".to_string(),
            }),
            &config
        )
        .as_str(),
        "Other.Child"
    );
}

/// A declaration named `Map` shadows the global `Map` for the whole module, so
/// the emitter must reach the global one through `globalThis`.
#[test]
fn declared_map_qualifies_the_global_map() {
    #[derive(Facet)]
    #[facet(rename = "Map")]
    struct MyMap {
        text: String,
    }

    #[derive(Facet)]
    struct Holder {
        entries: BTreeMap<String, String>,
        inner: MyMap,
    }

    let actual = emit!(Holder as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class Holder {
        constructor (public entries: globalThis.Map<str,str>, public inner: Map) {
        }
    }


    export class Map {
        constructor (public text: str) {
        }
    }
    ");
}

// `[T; N]` in every position a format nests, with no tuple anywhere, so the
// module declares no `Tuple` alias (#190).
#[derive(Facet)]
pub(super) struct Grid {
    cells: [u8; 4],
    maybe: Option<[u16; 2]>,
    rows: Vec<[i32; 3]>,
    by_name: BTreeMap<String, [bool; 2]>,
    nested: [[u8; 2]; 3],
    cell: Cell,
}

#[derive(Facet)]
#[repr(C)]
#[allow(unused)]
pub(super) enum Cell {
    Empty,
    Filled([u8; 2]),
    Named { values: [String; 2] },
}

/// The whole module generated for [`Grid`] with `plugins`, aliases included.
pub(super) fn grid_module(plugins: Vec<Arc<dyn EmitterPlugin<TypeScript>>>) -> String {
    let registry = crate::reflect!(Grid).unwrap();
    let config = CodeGeneratorConfig::new("test".to_string());
    let mut out = Vec::new();
    TypeScriptCodeGenerator::new(&config)
        .with_plugins(plugins)
        .output(&mut out, &registry)
        .unwrap();
    String::from_utf8(out).unwrap()
}

/// A module with `[T; N]` but no tuple declares the `ListTuple` alias without
/// needing `Tuple` (#190).
#[test]
fn fixed_size_arrays_module() {
    insta::assert_snapshot!(grid_module(vec![]), @r#"
    type bool = boolean;
    type int32 = number;
    type ListTuple<T extends any[]> = T[];
    type Optional<T> = T | null;
    type Seq<T> = T[];
    type str = string;
    type uint16 = number;
    type uint8 = number;

    export type Cell =
        | { kind: "Empty" }
        | { kind: "Filled"; value: ListTuple<[uint8]> }
        | { kind: "Named"; values: ListTuple<[str]> };

    export const cellEmpty = (): Cell => ({ kind: "Empty" });

    export const cellFilled = (value: ListTuple<[uint8]>): Cell => ({ kind: "Filled", value });

    export const cellNamed = (values: ListTuple<[str]>): Cell => ({ kind: "Named", values });

    export function matchCell<R>(value: Cell, cases: {
        Empty: (v: Extract<Cell, { kind: "Empty" }>) => R;
        Filled: (v: Extract<Cell, { kind: "Filled" }>) => R;
        Named: (v: Extract<Cell, { kind: "Named" }>) => R;
    }): R {
        return cases[value.kind as Cell["kind"]](value as never);
    }

    export class Grid {
        constructor (public cells: ListTuple<[uint8]>, public maybe: Optional<ListTuple<[uint16]>>, public rows: Seq<ListTuple<[int32]>>, public by_name: Map<str,ListTuple<[bool]>>, public nested: ListTuple<[ListTuple<[uint8]>]>, public cell: Cell) {
        }
    }
    "#);
}

#[test]
fn doc_comments() {
    /// First line.
    ///
    /// More text, with `Option<String>` & a /* nested */ comment.
    #[derive(Facet)]
    struct Documented {
        /// Single line, with */ in it.
        one: String,
        /// Two lines,
        /// with a > b.
        two: i32,
    }

    let actual = emit!(Documented as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @r"


    /**
     * First line.
     *
     * More text, with `Option<String>` & a /* nested *\/ comment.
     */
    export class Documented {
        constructor (
            /** Single line, with *\/ in it. */
            public one: str,
            /**
             * Two lines,
             * with a > b.
             */
            public two: int32,
        ) {
        }
    }
    ");
}

#[test]
fn doc_comments_on_enum_variants() {
    /// An enum.
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum DocumentedEnum {
        /// A unit variant.
        Unit,
        /// A newtype variant.
        ///
        /// It holds a string.
        NewType(String),
        /// A struct variant.
        Struct {
            /// A field */ of a variant.
            field: bool,
            other: i32,
        },
        /// A tuple variant.
        Tuple(i32, bool),
        Plain(bool),
    }

    let actual = emit!(DocumentedEnum as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @r#"


    /** An enum. */
    export type DocumentedEnum =
        | {
            /** A unit variant. */
            kind: "Unit";
        }
        | {
            /**
             * A newtype variant.
             *
             * It holds a string.
             */
            kind: "NewType";
            value: str;
        }
        | {
            /** A struct variant. */
            kind: "Struct";
            /** A field *\/ of a variant. */
            field: bool;
            other: int32;
        }
        | {
            /** A tuple variant. */
            kind: "Tuple";
            field0: int32;
            field1: bool;
        }
        | { kind: "Plain"; value: bool };

    /** A unit variant. */
    export const documentedEnumUnit = (): DocumentedEnum => ({ kind: "Unit" });

    /**
     * A newtype variant.
     *
     * It holds a string.
     */
    export const documentedEnumNewType = (value: str): DocumentedEnum => ({ kind: "NewType", value });

    /** A struct variant. */
    export const documentedEnumStruct = (field: bool, other: int32): DocumentedEnum => ({ kind: "Struct", field, other });

    /** A tuple variant. */
    export const documentedEnumTuple = (field0: int32, field1: bool): DocumentedEnum => ({ kind: "Tuple", field0, field1 });

    export const documentedEnumPlain = (value: bool): DocumentedEnum => ({ kind: "Plain", value });

    export function matchDocumentedEnum<R>(value: DocumentedEnum, cases: {
        Unit: (v: Extract<DocumentedEnum, { kind: "Unit" }>) => R;
        NewType: (v: Extract<DocumentedEnum, { kind: "NewType" }>) => R;
        Struct: (v: Extract<DocumentedEnum, { kind: "Struct" }>) => R;
        Tuple: (v: Extract<DocumentedEnum, { kind: "Tuple" }>) => R;
        Plain: (v: Extract<DocumentedEnum, { kind: "Plain" }>) => R;
    }): R {
        return cases[value.kind as DocumentedEnum["kind"]](value as never);
    }
    "#);
}

#[test]
fn doc_comments_on_fields_with_reserved_names() {
    #[derive(Facet)]
    struct Reserved {
        /// A field named like a keyword.
        default: String,
        other: i32,
    }

    let actual = emit!(Reserved as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @"


    export class Reserved {
        /** A field named like a keyword. */
        public default: str;
        public other: int32;

        constructor (default_: str, other: int32) {
            this.default = default_;
            this.other = other;
        }
    }
    ");
}

#[test]
fn doc_comments_on_internally_tagged_enum_variants() {
    #[derive(Facet)]
    struct Point {
        x: i32,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[facet(tag = "type")]
    #[allow(unused)]
    enum Internal {
        /// A wrapped struct.
        Wrapped(Point),
        Struct {
            /// The first field.
            x: i32,
        },
    }

    let actual = emit!(Internal as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type Internal =
        | {
            /** A wrapped struct. */
            type: "Wrapped";
        } & Point
        | {
            type: "Struct";
            /** The first field. */
            x: int32;
        };

    /** A wrapped struct. */
    export const internalWrapped = (value: Point): Internal => ({ type: "Wrapped", ...value });

    export const internalStruct = (x: int32): Internal => ({ type: "Struct", x });

    export function matchInternal<R>(value: Internal, cases: {
        Wrapped: (v: Extract<Internal, { type: "Wrapped" }>) => R;
        Struct: (v: Extract<Internal, { type: "Struct" }>) => R;
    }): R {
        return cases[value.type as Internal["type"]](value as never);
    }


    export class Point {
        constructor (public x: int32) {
        }
    }
    "#);
}

#[test]
fn doc_comments_on_adjacently_tagged_enum_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[facet(tag = "t", content = "c")]
    #[allow(unused)]
    enum Adjacent {
        /// A newtype variant.
        NewType(String),
        /// A struct variant.
        Struct {
            /// The first field.
            x: i32,
            y: bool,
        },
    }

    let actual = emit!(Adjacent as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type Adjacent =
        | {
            /** A newtype variant. */
            t: "NewType";
            c: str;
        }
        | {
            /** A struct variant. */
            t: "Struct";
            c: {
                /** The first field. */
                x: int32;
                y: bool;
            };
        };

    /** A newtype variant. */
    export const adjacentNewType = (value: str): Adjacent => ({ t: "NewType", c: value });

    /** A struct variant. */
    export const adjacentStruct = (x: int32, y: bool): Adjacent => ({ t: "Struct", c: { x, y } });

    export function matchAdjacent<R>(value: Adjacent, cases: {
        NewType: (v: Extract<Adjacent, { t: "NewType" }>) => R;
        Struct: (v: Extract<Adjacent, { t: "Struct" }>) => R;
    }): R {
        return cases[value.t as Adjacent["t"]](value as never);
    }
    "#);
}

#[test]
fn doc_comment_on_adjacently_tagged_tuple_variant() {
    #[derive(Facet)]
    #[repr(C)]
    #[facet(tag = "t", content = "c")]
    #[allow(unused)]
    enum Adjacent {
        /// A tuple variant.
        Tuple(i32, String),
    }

    let actual = emit!(Adjacent as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type Adjacent =
        | {
            /** A tuple variant. */
            t: "Tuple";
            c: [int32, str];
        };

    /** A tuple variant. */
    export const adjacentTuple = (field0: int32, field1: str): Adjacent => ({ t: "Tuple", c: [field0, field1] });

    export function matchAdjacent<R>(value: Adjacent, cases: {
        Tuple: (v: Extract<Adjacent, { t: "Tuple" }>) => R;
    }): R {
        return cases[value.t as Adjacent["t"]](value as never);
    }
    "#);
}

#[test]
fn doc_comments_with_links() {
    /// Holds a [`Value::None`](crate::Value::None) or a [`DataResult`].
    ///
    /// See [the guide] and [`serde`](https://serde.rs). A `[u8; 32]` key stays.
    ///
    /// [`DataResult`]: crate::DataResult
    /// [the guide]: https://example.com/guide
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Linked {
        /// The unit variant, not [`Linked::Other`].
        Unit,
        Other {
            /// [`Linked`]: crate::Linked
            field: bool,
            /// The [unit][`Linked::Unit`] variant.
            other: i32,
        },
    }

    let actual = emit!(Linked as TypeScript).unwrap();
    insta::assert_snapshot!(actual, @r#"


    /**
     * Holds a `Value::None` or a `DataResult`.
     *
     * See [the guide](https://example.com/guide) and [`serde`](https://serde.rs). A `[u8; 32]` key stays.
     */
    export type Linked =
        | {
            /** The unit variant, not `Linked::Other`. */
            kind: "Unit";
        }
        | {
            kind: "Other";
            field: bool;
            /** The unit variant. */
            other: int32;
        };

    /** The unit variant, not `Linked::Other`. */
    export const linkedUnit = (): Linked => ({ kind: "Unit" });

    export const linkedOther = (field: bool, other: int32): Linked => ({ kind: "Other", field, other });

    export function matchLinked<R>(value: Linked, cases: {
        Unit: (v: Extract<Linked, { kind: "Unit" }>) => R;
        Other: (v: Extract<Linked, { kind: "Other" }>) => R;
    }): R {
        return cases[value.kind as Linked["kind"]](value as never);
    }
    "#);
}

/// Reflects `T`, gives its variants the names in `variants` in order, and
/// gives a tagged enum the tag `tag`. Then emits the TypeScript of each
/// container with `plugins`.
///
/// facet does not unescape a `rename` value, so it cannot give a variant a
/// name with `"` (#278). These tests set the names by hand.
pub(super) fn emit_renamed<'a, T: Facet<'a>>(
    variants: &[&str],
    tag: Option<&str>,
    plugins: &[Arc<dyn EmitterPlugin<TypeScript>>],
) -> String {
    use crate::generation::{Container, indent::IndentedWriter, plugin_items};
    use std::io::Write as _;

    let mut registry = crate::reflect!(T).unwrap();
    for format in registry.values_mut() {
        if let ContainerFormat::Enum(EnumFormat {
            variants: named,
            tagging,
            ..
        }) = format
        {
            for (variant, name) in named.values_mut().zip(variants) {
                variant.name = (*name).to_string();
            }
            if let (
                Some(tag),
                EnumTagging::Internal { tag: old } | EnumTagging::Adjacent { tag: old, .. },
            ) = (tag, tagging)
            {
                *old = tag.to_string();
            }
        }
    }

    let mut out = Vec::new();
    let mut cfg = CodeGeneratorConfig::new("test".to_string());
    cfg.update_from(&registry);
    let mut w = IndentedWriter::new(&mut out, cfg.indent());
    let lang = TypeScript::new(&cfg, &registry).with_plugins(plugins);
    let items = plugin_items::type_items(&lang, &registry).unwrap();
    for container in registry.iter().map(Container::from) {
        writeln!(&mut w).unwrap();
        plugin_items::write_type(&mut w, &container, &lang, &items).unwrap();
    }
    String::from_utf8(out).unwrap()
}

#[test]
fn variant_name_with_quote_or_backslash_is_escaped() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Escaped {
        Unit,
        NewType(String),
        Tuple(String, u8),
        Struct { field: String },
    }

    let actual = emit_renamed::<Escaped>(
        &[r#"Un"it"#, r"New\Type", r#"Tu"ple"#, r"Str\uct"],
        None,
        &[],
    );
    insta::assert_snapshot!(actual, @r#"


    export type Escaped =
        | { kind: "Un\"it" }
        | { kind: "New\\Type"; value: str }
        | { kind: "Tu\"ple"; field0: str; field1: uint8 }
        | { kind: "Str\\uct"; field: str };

    export const escapedUnIt = (): Escaped => ({ kind: "Un\"it" });

    export const escapedNewType = (value: str): Escaped => ({ kind: "New\\Type", value });

    export const escapedTuPle = (field0: str, field1: uint8): Escaped => ({ kind: "Tu\"ple", field0, field1 });

    export const escapedStrUct = (field: str): Escaped => ({ kind: "Str\\uct", field });

    export function matchEscaped<R>(value: Escaped, cases: {
        "Un\"it": (v: Extract<Escaped, { kind: "Un\"it" }>) => R;
        "New\\Type": (v: Extract<Escaped, { kind: "New\\Type" }>) => R;
        "Tu\"ple": (v: Extract<Escaped, { kind: "Tu\"ple" }>) => R;
        "Str\\uct": (v: Extract<Escaped, { kind: "Str\\uct" }>) => R;
    }): R {
        return cases[value.kind as Escaped["kind"]](value as never);
    }
    "#);
}

#[test]
fn variant_name_with_quote_or_backslash_is_escaped_with_a_doc() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Escaped {
        /// A doc.
        Quote,
        /// A doc.
        Backslash,
    }

    let actual = emit_renamed::<Escaped>(&[r#"Quo"te"#, r"Back\slash"], None, &[]);
    insta::assert_snapshot!(actual, @r#"


    export type Escaped =
        | {
            /** A doc. */
            kind: "Quo\"te";
        }
        | {
            /** A doc. */
            kind: "Back\\slash";
        };

    /** A doc. */
    export const escapedQuoTe = (): Escaped => ({ kind: "Quo\"te" });

    /** A doc. */
    export const escapedBackSlash = (): Escaped => ({ kind: "Back\\slash" });

    export function matchEscaped<R>(value: Escaped, cases: {
        "Quo\"te": (v: Extract<Escaped, { kind: "Quo\"te" }>) => R;
        "Back\\slash": (v: Extract<Escaped, { kind: "Back\\slash" }>) => R;
    }): R {
        return cases[value.kind as Escaped["kind"]](value as never);
    }
    "#);
}

#[test]
fn variant_name_with_quote_or_backslash_is_escaped_when_adjacently_tagged() {
    #[derive(Facet)]
    #[repr(C)]
    #[facet(tag = "t", content = "c")]
    #[allow(dead_code)]
    enum Escaped {
        Unit,
        NewType(String),
        Tuple(String, u8),
        Struct { field: String },
    }

    let actual = emit_renamed::<Escaped>(
        &[r#"Un"it"#, r"New\Type", r#"Tu"ple"#, r"Str\uct"],
        None,
        &[],
    );
    insta::assert_snapshot!(actual, @r#"


    export type Escaped =
        | { t: "Un\"it" }
        | { t: "New\\Type"; c: str }
        | { t: "Tu\"ple"; c: [str, uint8] }
        | { t: "Str\\uct"; c: { field: str; } };

    export const escapedUnIt = (): Escaped => ({ t: "Un\"it" });

    export const escapedNewType = (value: str): Escaped => ({ t: "New\\Type", c: value });

    export const escapedTuPle = (field0: str, field1: uint8): Escaped => ({ t: "Tu\"ple", c: [field0, field1] });

    export const escapedStrUct = (field: str): Escaped => ({ t: "Str\\uct", c: { field } });

    export function matchEscaped<R>(value: Escaped, cases: {
        "Un\"it": (v: Extract<Escaped, { t: "Un\"it" }>) => R;
        "New\\Type": (v: Extract<Escaped, { t: "New\\Type" }>) => R;
        "Tu\"ple": (v: Extract<Escaped, { t: "Tu\"ple" }>) => R;
        "Str\\uct": (v: Extract<Escaped, { t: "Str\\uct" }>) => R;
    }): R {
        return cases[value.t as Escaped["t"]](value as never);
    }
    "#);
}

#[test]
fn tag_with_quote_or_backslash_is_escaped_when_internally_tagged() {
    #[derive(Facet)]
    #[repr(C)]
    #[facet(tag = "type")]
    #[allow(dead_code)]
    enum Escaped {
        Unit,
        Struct { field: String },
    }

    let actual = emit_renamed::<Escaped>(&[r#"Un"it"#, r"Str\uct"], Some(r#"ty"p\e"#), &[]);
    insta::assert_snapshot!(actual, @r#"


    export type Escaped =
        | { "ty\"p\\e": "Un\"it" }
        | { "ty\"p\\e": "Str\\uct"; field: str };

    export const escapedUnIt = (): Escaped => ({ "ty\"p\\e": "Un\"it" });

    export const escapedStrUct = (field: str): Escaped => ({ "ty\"p\\e": "Str\\uct", field });

    export function matchEscaped<R>(value: Escaped, cases: {
        "Un\"it": (v: Extract<Escaped, { "ty\"p\\e": "Un\"it" }>) => R;
        "Str\\uct": (v: Extract<Escaped, { "ty\"p\\e": "Str\\uct" }>) => R;
    }): R {
        return cases[value["ty\"p\\e"] as Escaped["ty\"p\\e"]](value as never);
    }
    "#);
}
