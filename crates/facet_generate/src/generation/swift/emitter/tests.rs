//! Snapshot tests for the Swift emitter — **no serialization**.
//!
//! Each test defines one or more Rust types annotated with `#[derive(Facet)]`,
//! runs them through the [`emit!`] macro with no plugins, and asserts the
//! generated Swift source against an [`insta`] inline snapshot.
//!
//! Because no plugins are configured, the output contains only type declarations
//! (`public struct`, `indirect public enum`) with their `Hashable`, `Equatable` and
//! `Sendable` conformances, and a manual `==` where Swift cannot synthesize one. It
//! does not contain `serialize`/`deserialize` methods.
//!
//! # Coverage
//!
//! | Category | What is tested |
//! |----------|----------------|
//! | Structs | Unit structs (with/without fields), newtype wrappers, tuple structs, structs with primitive and user-defined fields |
//! | Tuples | 2-tuple, 3-tuple, 4-tuple (native Swift tuples) |
//! | Enums | Unit variants, newtype/tuple variants, struct variants, mixed-variant enums |
//! | Collections | `Vec`, `HashMap`/`BTreeMap`, `HashSet`/`BTreeSet`, fixed-size arrays |
//! | Optional | `Option<T>` fields (mapped to `T?`) |
//! | Pointers | `Box`, `Rc`, `Arc` (all transparent in generated output) |
//! | Bytes | `#[facet(fg::bytes)]`-annotated `Vec<u8>` and byte slices |
//! | Modules | Multi-module generation via [`emit_two_modules!`] |

#![allow(clippy::too_many_lines)]

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use crate as fg;
use facet::Facet;

use super::*;
use crate::generation::{
    indent::{IndentConfig, IndentedWriter},
    plugin::Item,
};
use crate::reflection::format::ContainerFormat;
use crate::{emit, emit_two_modules, generation::swift::SwiftCodeGenerator};

#[test]
fn unit_struct_1() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct UnitStruct;

    let actual = emit!(UnitStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    /// line 1
    /// line 2
    public struct UnitStruct: Hashable, Equatable, Sendable {
        public init() {
        }
    }
    ");
}

#[test]
fn unit_struct_2() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct UnitStruct {}

    let actual = emit!(UnitStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    /// line 1
    /// line 2
    public struct UnitStruct: Hashable, Equatable, Sendable {
        public init() {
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

    let actual = emit!(NewType as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    /// line 1
    /// line 2
    public struct NewType: Hashable, Equatable, Sendable {
        public var value: String

        public init(value: String) {
            self.value = value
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

    let actual = emit!(Skipped, MyEnum as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case gone
        case kept(UInt8)
    }

    public struct Skipped: Hashable, Equatable, Sendable {
        public init() {
        }
    }
    ");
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

    let actual = emit!(Skipped, NoFields, MyEnum as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case kept(UInt8)
        case v
        case t
        case s
    }

    public struct NoFields: Hashable, Equatable, Sendable {
        public init() {
        }
    }

    public struct Skipped: Hashable, Equatable, Sendable {
        public init() {
        }
    }
    ");
}

#[test]
fn tuple_struct() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct TupleStruct(String, i32);

    let actual = emit!(TupleStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    /// line 1
    /// line 2
    public struct TupleStruct: Hashable, Equatable, Sendable {
        public var field0: String
        public var field1: Int32

        public init(field0: String, field1: Int32) {
            self.field0 = field0
            self.field1 = field1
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
        /// unit type
        unit: (),
        phantom: std::marker::PhantomData<u8>,
        /// boolean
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

    let actual = emit!(StructWithFields as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    /// line 1
    /// line 2
    public struct StructWithFields: Sendable {
        /// unit type
        public var unit: Void
        public var phantom: Void
        /// boolean
        public var bool: Bool
        public var i8: Int8
        public var i16: Int16
        public var i32: Int32
        public var i64: Int64
        public var i128: Int128
        public var u8: UInt8
        public var u16: UInt16
        public var u32: UInt32
        public var u64: UInt64
        public var u128: UInt128
        public var f32: Float
        public var f64: Double
        public var char: Character
        public var string: String

        public init(unit: Void, phantom: Void, bool: Bool, i8: Int8, i16: Int16, i32: Int32, i64: Int64, i128: Int128, u8: UInt8, u16: UInt16, u32: UInt32, u64: UInt64, u128: UInt128, f32: Float, f64: Double, char: Character, string: String) {
            self.unit = unit
            self.phantom = phantom
            self.bool = bool
            self.i8 = i8
            self.i16 = i16
            self.i32 = i32
            self.i64 = i64
            self.i128 = i128
            self.u8 = u8
            self.u16 = u16
            self.u32 = u32
            self.u64 = u64
            self.u128 = u128
            self.f32 = f32
            self.f64 = f64
            self.char = char
            self.string = string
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

    let actual = emit!(Outer as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct Inner1: Hashable, Equatable, Sendable {
        public var field1: String

        public init(field1: String) {
            self.field1 = field1
        }
    }

    public struct Inner2: Hashable, Equatable, Sendable {
        public var value: String

        public init(value: String) {
            self.value = value
        }
    }

    public struct Inner3: Hashable, Equatable, Sendable {
        public var field0: String
        public var field1: Int32

        public init(field0: String, field1: Int32) {
            self.field0 = field0
            self.field1 = field1
        }
    }

    public struct Outer: Hashable, Equatable, Sendable {
        public var one: Inner1
        public var two: Inner2
        public var three: Inner3

        public init(one: Inner1, two: Inner2, three: Inner3) {
            self.one = one
            self.two = two
            self.three = three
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

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Equatable, Sendable {
        public var one: (String, Int32)

        public init(one: (String, Int32)) {
            self.one = one
        }

        public static func == (lhs: MyStruct, rhs: MyStruct) -> Bool {
            return lhs.one == rhs.one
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

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Equatable, Sendable {
        public var one: (String, Int32, UInt16)

        public init(one: (String, Int32, UInt16)) {
            self.one = one
        }

        public static func == (lhs: MyStruct, rhs: MyStruct) -> Bool {
            return lhs.one == rhs.one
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

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Equatable, Sendable {
        public var one: (String, Int32, UInt16, Float)

        public init(one: (String, Int32, UInt16, Float)) {
            self.one = one
        }

        public static func == (lhs: MyStruct, rhs: MyStruct) -> Bool {
            return lhs.one == rhs.one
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
        Variant2,
        /// variant three
        Variant3,
    }

    let actual = emit!(EnumWithUnitVariants as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    /// line one
    /// line two
    indirect public enum EnumWithUnitVariants: Hashable, Equatable, Sendable {
        /// variant one
        case variant1
        case variant2
        /// variant three
        case variant3
    }
    ");
}

#[test]
fn enum_with_unit_struct_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Variant1 {},
    }

    let actual = emit!(MyEnum as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case variant1
    }
    ");
}

#[test]
fn enum_with_1_tuple_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Variant1(String),
    }

    let actual = emit!(MyEnum as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case variant1(String)
    }
    ");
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

    let actual = emit!(MyEnum as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case variant1(String)
        case variant2(Int32)
    }
    ");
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

    let actual = emit!(MyEnum as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case variant1(String, Int32)
        case variant2(Bool, Double, UInt8)
    }
    ");
}

#[test]
fn enum_with_struct_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Variant1 { field1: String, field2: i32 },
    }

    let actual = emit!(MyEnum as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case variant1(field1: String, field2: Int32)
    }
    ");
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

    let actual = emit!(MyEnum as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case unit
        case newType(String)
        case tuple(String, Int32)
        case `struct`(field: Bool)
    }
    ");
}

#[test]
fn struct_with_vec_field() {
    #[derive(Facet)]
    struct MyStruct {
        items: Vec<String>,
        numbers: Vec<i32>,
        nested_items: Vec<Vec<String>>,
    }

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Hashable, Equatable, Sendable {
        public var items: [String]
        public var numbers: [Int32]
        public var nestedItems: [[String]]

        public init(items: [String], numbers: [Int32], nestedItems: [[String]]) {
            self.items = items
            self.numbers = numbers
            self.nestedItems = nestedItems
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

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Hashable, Equatable, Sendable {
        public var optionalString: String?
        public var optionalNumber: Int32?
        public var optionalBool: Bool?

        public init(optionalString: String?, optionalNumber: Int32?, optionalBool: Bool?) {
            self.optionalString = optionalString
            self.optionalNumber = optionalNumber
            self.optionalBool = optionalBool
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

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Hashable, Equatable, Sendable {
        public var stringToInt: [String: Int32]
        public var intToBool: [Int32: Bool]

        public init(stringToInt: [String: Int32], intToBool: [Int32: Bool]) {
            self.stringToInt = stringToInt
            self.intToBool = intToBool
        }
    }
    ");
}

#[test]
fn struct_with_nested_generics() {
    #[derive(Facet)]
    struct MyStruct {
        optional_list: Option<Vec<String>>,
        list_of_options: Vec<Option<i32>>,
        map_to_list: HashMap<String, Vec<bool>>,
        optional_map: Option<HashMap<String, i32>>,
        complex: Vec<Option<HashMap<String, Vec<bool>>>>,
    }

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Hashable, Equatable, Sendable {
        public var optionalList: [String]?
        public var listOfOptions: [Int32?]
        public var mapToList: [String: [Bool]]
        public var optionalMap: [String: Int32]?
        public var complex: [[String: [Bool]]?]

        public init(optionalList: [String]?, listOfOptions: [Int32?], mapToList: [String: [Bool]], optionalMap: [String: Int32]?, complex: [[String: [Bool]]?]) {
            self.optionalList = optionalList
            self.listOfOptions = listOfOptions
            self.mapToList = mapToList
            self.optionalMap = optionalMap
            self.complex = complex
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

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Hashable, Equatable, Sendable {
        public var fixedArray: [Int32]
        public var byteArray: [UInt8]
        public var stringArray: [String]

        public init(fixedArray: [Int32], byteArray: [UInt8], stringArray: [String]) {
            self.fixedArray = fixedArray
            self.byteArray = byteArray
            self.stringArray = stringArray
        }
    }
    ");
}

#[test]
fn struct_with_map_fields() {
    #[derive(Facet)]
    struct MyStruct {
        string_to_int: BTreeMap<String, i32>,
        int_to_bool: BTreeMap<i32, bool>,
    }

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Hashable, Equatable, Sendable {
        public var stringToInt: [String: Int32]
        public var intToBool: [Int32: Bool]

        public init(stringToInt: [String: Int32], intToBool: [Int32: Bool]) {
            self.stringToInt = stringToInt
            self.intToBool = intToBool
        }
    }
    ");
}

#[test]
fn struct_with_map_field_with_non_hashable_value_generates_without_hashable() {
    // The key (String) is Hashable, but the value is a multi-element native
    // tuple, which is not Hashable in Swift. The struct should still generate
    // — it just won't have Hashable conformance.
    #[derive(Facet)]
    struct MyStruct {
        map: BTreeMap<String, (i32, i32)>,
    }

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @r"
    public struct MyStruct: Sendable {
        public var map: [String: (Int32, Int32)]

        public init(map: [String: (Int32, Int32)]) {
            self.map = map
        }
    }
    ");
}

#[test]
fn struct_with_hashset_field() {
    // NOTE: HashSet<T> now maps to Set<T> in Kotlin with the new Format::Set variant.
    // This preserves the uniqueness constraint and provides better type safety.
    #[derive(Facet)]
    struct MyStruct {
        string_set: HashSet<String>,
        int_set: HashSet<i32>,
    }

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Hashable, Equatable, Sendable {
        public var stringSet: Set<String>
        public var intSet: Set<Int32>

        public init(stringSet: Set<String>, intSet: Set<Int32>) {
            self.stringSet = stringSet
            self.intSet = intSet
        }
    }
    ");
}

#[test]
fn struct_with_set_fields() {
    // NOTE: BTreeSet<T> now maps to Set<T> in Kotlin with the new Format::Set variant.
    // This preserves the uniqueness constraint and provides better type safety.
    #[derive(Facet)]
    struct MyStruct {
        string_set: BTreeSet<String>,
        int_set: BTreeSet<i32>,
    }

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Hashable, Equatable, Sendable {
        public var stringSet: Set<String>
        public var intSet: Set<Int32>

        public init(stringSet: Set<String>, intSet: Set<Int32>) {
            self.stringSet = stringSet
            self.intSet = intSet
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

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Hashable, Equatable, Sendable {
        public var boxedString: String
        public var boxedInt: Int32

        public init(boxedString: String, boxedInt: Int32) {
            self.boxedString = boxedString
            self.boxedInt = boxedInt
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

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Hashable, Equatable, Sendable {
        public var rcString: String
        public var rcInt: Int32

        public init(rcString: String, rcInt: Int32) {
            self.rcString = rcString
            self.rcInt = rcInt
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

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Hashable, Equatable, Sendable {
        public var arcString: String
        public var arcInt: Int32

        public init(arcString: String, arcInt: Int32) {
            self.arcString = arcString
            self.arcInt = arcInt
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

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Hashable, Equatable, Sendable {
        public var vecOfSets: [Set<String>]
        public var optionalBtree: [String: Int32]?
        public var boxedVec: [String]
        public var arcOption: String?
        public var arrayOfBoxes: [Int32]

        public init(vecOfSets: [Set<String>], optionalBtree: [String: Int32]?, boxedVec: [String], arcOption: String?, arrayOfBoxes: [Int32]) {
            self.vecOfSets = vecOfSets
            self.optionalBtree = optionalBtree
            self.boxedVec = boxedVec
            self.arcOption = arcOption
            self.arrayOfBoxes = arrayOfBoxes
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

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Hashable, Equatable, Sendable {
        public var data: [UInt8]
        public var name: String
        public var header: [UInt8]

        public init(data: [UInt8], name: String, header: [UInt8]) {
            self.data = data
            self.name = name
            self.header = header
        }
    }
    ");
}

#[test]
fn struct_with_bytes_field_and_slice() {
    #[derive(Facet)]
    struct MyStruct<'a> {
        #[facet(fg::bytes)]
        data: &'a [u8],
        name: String,
        #[facet(fg::bytes)]
        header: Vec<u8>,
        optional_bytes: Option<Vec<u8>>,
    }

    let actual = emit!(MyStruct as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Hashable, Equatable, Sendable {
        public var data: [UInt8]
        public var name: String
        public var header: [UInt8]
        public var optionalBytes: [UInt8]?

        public init(data: [UInt8], name: String, header: [UInt8], optionalBytes: [UInt8]?) {
            self.data = data
            self.name = name
            self.header = header
            self.optionalBytes = optionalBytes
        }
    }
    ");
}

#[test]
fn namespaced_child() {
    #[derive(Facet)]
    #[facet(fg::namespace = "Test")]
    struct Child {
        test: String,
    }

    #[derive(Facet)]
    struct Parent {
        child: Child,
    }

    let actual = emit!(Parent as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct Parent: Hashable, Equatable, Sendable {
        public var child: Test.Child

        public init(child: Test.Child) {
            self.child = child
        }
    }

    public struct Child: Hashable, Equatable, Sendable {
        public var test: String

        public init(test: String) {
            self.test = test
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

    let (other, root) = emit_two_modules!(SwiftCodeGenerator, Parent, "root");
    insta::assert_snapshot!(other, @"

    public struct Child: Hashable, Equatable, Sendable {
        public var value: Int32

        public init(value: Int32) {
            self.value = value
        }
    }
    ");

    insta::assert_snapshot!(root, @"
    import Other

    public struct Child: Hashable, Equatable, Sendable {
        public var value: String

        public init(value: String) {
            self.value = value
        }
    }

    public struct Parent: Hashable, Equatable, Sendable {
        public var child: Child
        public var otherChild: Other.Child

        public init(child: Child, otherChild: Other.Child) {
            self.child = child
            self.otherChild = otherChild
        }
    }
    ");
}

#[test]
fn type_in_root_and_map_in_named_namespace() {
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
            value: std::collections::HashMap<Key, Value>,
        }
        #[derive(PartialEq, Eq, Hash, Facet)]
        #[facet(fg::namespace = "other")]
        pub struct Key(String);
        #[derive(Facet)]
        #[facet(fg::namespace = "other")]
        pub struct Value(i32);
    }

    #[derive(Facet)]
    struct Parent {
        other_map: other::Child,
    }

    let (other_module, root_module) = emit_two_modules!(SwiftCodeGenerator, Parent, "root");

    // Snapshot the "other" module - types in named namespace should render with bare names internally
    insta::assert_snapshot!(other_module, @r"
    public struct Child: Hashable, Equatable, Sendable {
        public var value: [Key: Value]

        public init(value: [Key: Value]) {
            self.value = value
        }
    }

    public struct Key: Hashable, Equatable, Sendable {
        public var value: String

        public init(value: String) {
            self.value = value
        }
    }

    public struct Value: Hashable, Equatable, Sendable {
        public var value: Int32

        public init(value: Int32) {
            self.value = value
        }
    }
    ");

    // Snapshot the "root" module - references to external namespace should be prefixed
    insta::assert_snapshot!(root_module, @r"
    import Other

    public struct Parent: Hashable, Equatable, Sendable {
        public var otherMap: Other.Child

        public init(otherMap: Other.Child) {
            self.otherMap = otherMap
        }
    }
    ");
}

// ---------------------------------------------------------------------------
// Plugin `type_items` hook
// ---------------------------------------------------------------------------

/// A plugin that records each `type_items` call in an item, to show for what the
/// hook is called and with what context.
#[derive(Debug)]
struct TypeItemsProbe;

impl EmitterPlugin<Swift> for TypeItemsProbe {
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
fn type_items_is_called_once_for_a_struct() {
    #[derive(Facet)]
    struct Point {
        x: i32,
    }

    let actual = emit!(Point as Swift with TypeItemsProbe).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct Point: Hashable, Equatable, Sendable {
        public var x: Int32

        public init(x: Int32) {
            self.x = x
        }
    }

    // type_items: Point (variant: false)
    ");
}

#[test]
fn type_items_is_called_once_for_an_enum_not_per_case() {
    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the payload only has to exist for reflection")]
    enum Shape {
        Empty,
        Round(u32),
    }

    let actual = emit!(Shape as Swift with TypeItemsProbe).unwrap();
    insta::assert_snapshot!(actual, @"

    indirect public enum Shape: Hashable, Equatable, Sendable {
        case empty
        case round(UInt32)
    }

    // type_items: Shape (variant: false)
    ");
}

// ---------------------------------------------------------------------------
// `Sendable` (#120)
// ---------------------------------------------------------------------------

/// A plugin that returns `self.0` from `type_conformances`.
#[derive(Debug)]
struct ConformancesProbe(&'static [&'static str]);

impl EmitterPlugin<Swift> for ConformancesProbe {
    fn type_conformances(&self, _ctx: &EmitContext) -> Vec<Code> {
        self.0.iter().copied().map(Code::raw).collect()
    }
}

/// The first line of each type declaration in `source`.
fn declarations(source: &str) -> Vec<&str> {
    source
        .lines()
        .filter(|line| line.contains("public struct ") || line.contains("public enum "))
        .collect()
}

/// `Sendable` does not depend on the fields: a type that is not `Hashable`, or
/// not `Equatable`, declares it too.
#[test]
fn each_type_is_sendable_with_a_plugin() {
    #[derive(Facet)]
    struct Plain {
        x: i32,
    }

    #[derive(Facet)]
    struct Pair(String, (i32, i32));

    #[derive(Facet)]
    struct Nothing {
        unit: (),
    }

    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the payload only has to exist for reflection")]
    enum Choice {
        Plain(Plain),
        Pair(Pair),
    }

    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the payload only has to exist for reflection")]
    enum Maybe {
        Nothing(Nothing),
    }

    let actual =
        emit!(Plain, Pair, Nothing, Choice, Maybe as Swift with ConformancesProbe(&[])).unwrap();
    assert_eq!(
        declarations(&actual),
        [
            "indirect public enum Choice: Equatable, Sendable {",
            "indirect public enum Maybe: Sendable {",
            "public struct Nothing: Sendable {",
            "public struct Pair: Equatable, Sendable {",
            "public struct Plain: Hashable, Equatable, Sendable {",
        ]
    );
}

/// The conformances of a plugin come after `Sendable`, and a `Sendable` from a
/// plugin is not written again.
#[test]
fn sendable_comes_before_the_conformances_of_a_plugin_and_is_not_repeated() {
    #[derive(Facet)]
    struct Plain {
        x: i32,
    }

    let actual = emit!(Plain as Swift with ConformancesProbe(&["Probe", "Sendable"])).unwrap();
    assert_eq!(
        declarations(&actual),
        ["public struct Plain: Hashable, Equatable, Sendable, Probe {"]
    );
}

/// A type named `Sendable` does not capture the conformance.
#[test]
fn sendable_is_qualified_beside_a_type_of_that_name() {
    #[derive(Facet)]
    struct Sendable {
        on: bool,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the payload only has to exist for reflection")]
    enum Choice {
        Sendable(Sendable),
    }

    let actual = emit!(Choice as Swift with ConformancesProbe(&[])).unwrap();
    assert_eq!(
        declarations(&actual),
        [
            "indirect public enum Choice: Hashable, Equatable, Swift.Sendable {",
            "public struct Sendable: Hashable, Equatable, Swift.Sendable {",
        ]
    );
}

// ---------------------------------------------------------------------------
// Conformances with no plugin (#237)
// ---------------------------------------------------------------------------

/// The declarations are the same with no plugin as with a plugin that adds
/// nothing.
#[test]
fn each_type_declares_its_conformances_with_no_plugin() {
    #[derive(Facet)]
    struct Plain {
        x: i32,
    }

    #[derive(Facet)]
    struct Pair(String, (i32, i32));

    #[derive(Facet)]
    struct Nothing {
        unit: (),
    }

    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the payload only has to exist for reflection")]
    enum Simple {
        Plain(Plain),
    }

    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the payload only has to exist for reflection")]
    enum Choice {
        Plain(Plain),
        Pair(Pair),
    }

    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the payload only has to exist for reflection")]
    enum Maybe {
        Nothing(Nothing),
    }

    let actual = emit!(Plain, Pair, Nothing, Simple, Choice, Maybe as Swift).unwrap();
    assert_eq!(
        declarations(&actual),
        [
            "indirect public enum Choice: Equatable, Sendable {",
            "indirect public enum Maybe: Sendable {",
            "public struct Nothing: Sendable {",
            "public struct Pair: Equatable, Sendable {",
            "public struct Plain: Hashable, Equatable, Sendable {",
            "indirect public enum Simple: Hashable, Equatable, Sendable {",
        ]
    );

    let with_plugin =
        emit!(Plain, Pair, Nothing, Simple, Choice, Maybe as Swift with ConformancesProbe(&[]))
            .unwrap();
    assert_eq!(actual, with_plugin);
}

/// A type named `Hashable` or `Sendable` does not capture the conformance with
/// no plugin.
#[test]
fn conformances_are_qualified_beside_types_of_those_names_with_no_plugin() {
    #[derive(Facet)]
    struct Hashable {
        on: bool,
    }

    #[derive(Facet)]
    struct Sendable {
        on: bool,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the payload only has to exist for reflection")]
    enum Choice {
        Hashable(Hashable),
        Sendable(Sendable),
    }

    let actual = emit!(Choice as Swift).unwrap();
    assert_eq!(
        declarations(&actual),
        [
            "indirect public enum Choice: Swift.Hashable, Equatable, Swift.Sendable {",
            "public struct Hashable: Swift.Hashable, Equatable, Swift.Sendable {",
            "public struct Sendable: Swift.Hashable, Equatable, Swift.Sendable {",
        ]
    );
}

/// Swift does not synthesize `==` for a struct with a native tuple field, so
/// the emitter writes it with no plugin too.
#[test]
fn struct_with_a_tuple_field_has_a_manual_eq_with_no_plugin() {
    #[derive(Facet)]
    struct Segment {
        name: String,
        ends: (i32, i32),
    }

    let actual = emit!(Segment as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct Segment: Equatable, Sendable {
        public var name: String
        public var ends: (Int32, Int32)

        public init(name: String, ends: (Int32, Int32)) {
            self.name = name
            self.ends = ends
        }

        public static func == (lhs: Segment, rhs: Segment) -> Bool {
            return lhs.name == rhs.name
                && lhs.ends == rhs.ends
        }
    }
    ");
}

/// Swift does not synthesize `==` for an enum with a native tuple in a case, so
/// the emitter writes it with no plugin too.
#[test]
fn enum_with_a_tuple_value_has_a_manual_eq_with_no_plugin() {
    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the payload only has to exist for reflection")]
    enum Path {
        Empty,
        Step((i32, i32)),
        Line { from: (i32, i32), to: (i32, i32) },
    }

    let actual = emit!(Path as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    indirect public enum Path: Equatable, Sendable {
        case empty
        case step((Int32, Int32))
        case line(from: (Int32, Int32), to: (Int32, Int32))

        public static func == (lhs: Path, rhs: Path) -> Bool {
            switch (lhs, rhs) {
            case (.empty, .empty): return true
            case (.step(let l), .step(let r)): return l == r
            case (.line(from: let l0, to: let l1), .line(from: let r0, to: let r1)): return l0 == r0 && l1 == r1
            default: return false
            }
        }
    }
    ");
}

// ---------------------------------------------------------------------------
// Members in a box (#237)
// ---------------------------------------------------------------------------

/// A struct that holds itself needs a box to have a finite size. The box is
/// private to the struct, so it needs neither a plugin nor the runtime. The doc
/// comment stays on the public property.
#[test]
fn recursive_struct_has_a_box() {
    /// A node of a list.
    #[derive(Facet)]
    #[allow(
        clippy::use_self,
        reason = "A fixture names its own type, as user code does."
    )]
    struct Node {
        /// The number of the node.
        id: i32,
        /// The node after this one.
        ///
        /// It is absent at the end.
        next: Option<Box<Node>>,
    }

    let actual = emit!(Node as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    /// A node of a list.
    public struct Node: Hashable, Equatable, Sendable {
        /// The number of the node.
        public var id: Int32
        /// The node after this one.
        ///
        /// It is absent at the end.
        public var next: Node? {
            get { switch _next { case .value(let value): return value } }
            set { _next = .value(newValue) }
        }
        private var _next: Box_next
        private indirect enum Box_next: Hashable, Equatable, Sendable {
            case value(Node?)
        }

        public init(id: Int32, next: Node?) {
            self.id = id
            self._next = .value(next)
        }
    }
    ");

    let with_plugin = emit!(Node as Swift with ConformancesProbe(&[])).unwrap();
    assert_eq!(actual, with_plugin);
}

/// Each struct on a cycle has a box.
#[test]
fn structs_that_hold_each_other_have_a_box() {
    #[derive(Facet)]
    struct Head {
        tail: Option<Box<Tail>>,
    }

    #[derive(Facet)]
    struct Tail {
        head: Head,
    }

    let actual = emit!(Head as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct Head: Hashable, Equatable, Sendable {
        public var tail: Tail? {
            get { switch _tail { case .value(let value): return value } }
            set { _tail = .value(newValue) }
        }
        private var _tail: Box_tail
        private indirect enum Box_tail: Hashable, Equatable, Sendable {
            case value(Tail?)
        }

        public init(tail: Tail?) {
            self._tail = .value(tail)
        }
    }

    public struct Tail: Hashable, Equatable, Sendable {
        public var head: Head {
            get { switch _head { case .value(let value): return value } }
            set { _head = .value(newValue) }
        }
        private var _head: Box_head
        private indirect enum Box_head: Hashable, Equatable, Sendable {
            case value(Head)
        }

        public init(head: Head) {
            self._head = .value(head)
        }
    }
    ");
}

#[test]
fn recursive_newtype_and_tuple_struct_have_a_box() {
    #[derive(Facet)]
    #[allow(
        clippy::use_self,
        reason = "A fixture names its own type, as user code does."
    )]
    struct Wrap(Option<Box<Wrap>>);

    #[derive(Facet)]
    #[allow(
        clippy::use_self,
        reason = "A fixture names its own type, as user code does."
    )]
    struct Pair(u8, Option<Box<Pair>>);

    let actual = emit!(Wrap, Pair as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct Pair: Hashable, Equatable, Sendable {
        public var field0: UInt8
        public var field1: Pair? {
            get { switch _field1 { case .value(let value): return value } }
            set { _field1 = .value(newValue) }
        }
        private var _field1: Box_field1
        private indirect enum Box_field1: Hashable, Equatable, Sendable {
            case value(Pair?)
        }

        public init(field0: UInt8, field1: Pair?) {
            self.field0 = field0
            self._field1 = .value(field1)
        }
    }

    public struct Wrap: Hashable, Equatable, Sendable {
        public var value: Wrap? {
            get { switch _value { case .value(let value): return value } }
            set { _value = .value(newValue) }
        }
        private var _value: Box_value
        private indirect enum Box_value: Hashable, Equatable, Sendable {
            case value(Wrap?)
        }

        public init(value: Wrap?) {
            self._value = .value(value)
        }
    }
    ");
}

/// A native tuple is not `Equatable`, so its box isn't either. The manual `==`
/// of the struct compares the public property.
#[test]
fn box_of_a_tuple_is_only_sendable() {
    #[derive(Facet)]
    #[allow(
        clippy::use_self,
        reason = "A fixture names its own type, as user code does."
    )]
    struct Link {
        pair: (Option<Box<Link>>, i32),
    }

    let actual = emit!(Link as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct Link: Equatable, Sendable {
        public var pair: (Link?, Int32) {
            get { switch _pair { case .value(let value): return value } }
            set { _pair = .value(newValue) }
        }
        private var _pair: Box_pair
        private indirect enum Box_pair: Sendable {
            case value((Link?, Int32))
        }

        public init(pair: (Link?, Int32)) {
            self._pair = .value(pair)
        }

        public static func == (lhs: Link, rhs: Link) -> Bool {
            return lhs.pair == rhs.pair
        }
    }
    ");
}

/// The box holds a `Table`, which holds a tuple, so it is `Equatable` but not
/// `Hashable`.
#[test]
fn box_is_hashable_only_if_its_value_is() {
    #[derive(Facet)]
    #[allow(
        clippy::use_self,
        reason = "A fixture names its own type, as user code does."
    )]
    struct Table {
        size: (i32, i32),
        parent: Option<Box<Table>>,
    }

    let actual = emit!(Table as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct Table: Equatable, Sendable {
        public var size: (Int32, Int32)
        public var parent: Table? {
            get { switch _parent { case .value(let value): return value } }
            set { _parent = .value(newValue) }
        }
        private var _parent: Box_parent
        private indirect enum Box_parent: Equatable, Sendable {
            case value(Table?)
        }

        public init(size: (Int32, Int32), parent: Table?) {
            self.size = size
            self._parent = .value(parent)
        }

        public static func == (lhs: Table, rhs: Table) -> Bool {
            return lhs.size == rhs.size
                && lhs.parent == rhs.parent
        }
    }
    ");
}

/// The public property and the parameter need backticks. The names of the
/// storage and of the box are not keywords.
#[test]
fn boxed_member_named_like_a_keyword() {
    #[derive(Facet)]
    #[allow(
        clippy::use_self,
        reason = "A fixture names its own type, as user code does."
    )]
    struct Scope {
        r#in: Option<Box<Scope>>,
    }

    let actual = emit!(Scope as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct Scope: Hashable, Equatable, Sendable {
        public var `in`: Scope? {
            get { switch _in { case .value(let value): return value } }
            set { _in = .value(newValue) }
        }
        private var _in: Box_in
        private indirect enum Box_in: Hashable, Equatable, Sendable {
            case value(Scope?)
        }

        public init(`in`: Scope?) {
            self._in = .value(`in`)
        }
    }
    ");
}

/// A nested type hides a type of the module that has the same name. So the box
/// gets a different name if the module has a type with the name of the box.
#[test]
fn box_does_not_hide_a_type_of_the_same_name() {
    #[derive(Facet)]
    #[facet(rename = "Box_next")]
    struct First {
        on: bool,
    }

    #[derive(Facet)]
    #[facet(rename = "Box_next_")]
    struct Second {
        on: bool,
    }

    #[derive(Facet)]
    #[allow(
        clippy::use_self,
        reason = "A fixture names its own type, as user code does."
    )]
    struct Node {
        first: First,
        second: Second,
        next: Option<Box<Node>>,
    }

    let actual = emit!(Node as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct Box_next: Hashable, Equatable, Sendable {
        public var on: Bool

        public init(on: Bool) {
            self.on = on
        }
    }

    public struct Box_next_: Hashable, Equatable, Sendable {
        public var on: Bool

        public init(on: Bool) {
            self.on = on
        }
    }

    public struct Node: Hashable, Equatable, Sendable {
        public var first: Box_next
        public var second: Box_next_
        public var next: Node? {
            get { switch _next { case .value(let value): return value } }
            set { _next = .value(newValue) }
        }
        private var _next: Box_next__
        private indirect enum Box_next__: Hashable, Equatable, Sendable {
            case value(Node?)
        }

        public init(first: Box_next, second: Box_next_, next: Node?) {
            self.first = first
            self.second = second
            self._next = .value(next)
        }
    }
    ");
}

/// The storage and the box of a member have names that no other member, storage
/// or box has.
#[test]
fn storage_and_box_names_are_distinct() {
    #[derive(Facet)]
    #[allow(
        clippy::use_self,
        reason = "A fixture names its own type, as user code does."
    )]
    struct Node {
        next: Option<Box<Node>>,
        next_box: Option<Box<Node>>,
        box_next: Option<Box<Node>>,
    }

    let actual = emit!(Node as Swift).unwrap();
    let boxes: Vec<_> = actual
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("private "))
        .collect();
    assert_eq!(
        boxes,
        [
            "private var _next: Box_next",
            "private indirect enum Box_next: Hashable, Equatable, Sendable {",
            "private var _nextBox: Box_nextBox",
            "private indirect enum Box_nextBox: Hashable, Equatable, Sendable {",
            "private var _boxNext: Box_boxNext",
            "private indirect enum Box_boxNext: Hashable, Equatable, Sendable {",
        ]
    );
}

/// A type named `Hashable` or `Sendable` does not capture the conformances of a
/// box.
#[test]
fn conformances_of_a_box_are_qualified_beside_types_of_those_names() {
    #[derive(Facet)]
    #[allow(
        clippy::use_self,
        reason = "A fixture names its own type, as user code does."
    )]
    struct Hashable {
        next: Option<Box<Hashable>>,
    }

    #[derive(Facet)]
    struct Sendable {
        on: bool,
    }

    let actual = emit!(Hashable, Sendable as Swift).unwrap();
    assert!(
        actual.contains(
            "private indirect enum Box_next: Swift.Hashable, Equatable, Swift.Sendable {"
        ),
        "{actual}"
    );
}

// ---------------------------------------------------------------------------
// `EmitContext::is_indirect` (#309)
// ---------------------------------------------------------------------------

/// A plugin that writes, in `type_body` and in `type_items`, the members of
/// the type for which `ctx.is_indirect` is `true`.
#[derive(Debug)]
struct IndirectProbe;

impl IndirectProbe {
    fn indirect_members(ctx: &EmitContext) -> String {
        ctx.fields()
            .iter()
            .filter(|field| ctx.is_indirect(&field.name))
            .map(|field| field.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl EmitterPlugin<Swift> for IndirectProbe {
    fn type_body(&self, ctx: &EmitContext) -> Code {
        Code::raw(format!("// type_body: [{}]", Self::indirect_members(ctx)))
    }

    fn type_items(&self, ctx: &EmitContext) -> std::result::Result<Vec<Item>, GenerationError> {
        let members = format!("// type_items: [{}]", Self::indirect_members(ctx));
        Ok(vec![Item::extension(ctx.name(), Code::raw(members))])
    }
}

/// `is_indirect` is `true` for each member that the emitter stores in a
/// box: a field, the `value` of a newtype struct and an element of a
/// tuple struct. It is `false` for each other member and for an enum.
#[test]
fn is_indirect_gives_the_members_in_a_box() {
    #[derive(Facet)]
    struct N(Option<Box<M>>);

    #[derive(Facet)]
    struct M {
        id: u8,
        n: N,
    }

    #[derive(Facet)]
    #[allow(
        clippy::use_self,
        reason = "A fixture names its own type, as user code does."
    )]
    struct S(u8, Option<Box<S>>);

    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the payload only has to exist for reflection")]
    enum E {
        V(Box<M>),
    }

    let actual = emit!(N, S, E as Swift with IndirectProbe).unwrap();
    insta::assert_snapshot!(actual, @"

    indirect public enum E: Hashable, Equatable, Sendable {
        case v(M)
        // type_body: []
    }

    // type_items: []

    public struct M: Hashable, Equatable, Sendable {
        public var id: UInt8
        public var n: N {
            get { switch _n { case .value(let value): return value } }
            set { _n = .value(newValue) }
        }
        private var _n: Box_n
        private indirect enum Box_n: Hashable, Equatable, Sendable {
            case value(N)
        }

        public init(id: UInt8, n: N) {
            self.id = id
            self._n = .value(n)
        }
        // type_body: [n]
    }

    // type_items: [n]

    public struct N: Hashable, Equatable, Sendable {
        public var value: M? {
            get { switch _value { case .value(let value): return value } }
            set { _value = .value(newValue) }
        }
        private var _value: Box_value
        private indirect enum Box_value: Hashable, Equatable, Sendable {
            case value(M?)
        }

        public init(value: M?) {
            self._value = .value(value)
        }
        // type_body: [value]
    }

    // type_items: [value]

    public struct S: Hashable, Equatable, Sendable {
        public var field0: UInt8
        public var field1: S? {
            get { switch _field1 { case .value(let value): return value } }
            set { _field1 = .value(newValue) }
        }
        private var _field1: Box_field1
        private indirect enum Box_field1: Hashable, Equatable, Sendable {
            case value(S?)
        }

        public init(field0: UInt8, field1: S?) {
            self.field0 = field0
            self._field1 = .value(field1)
        }
        // type_body: [field1]
    }

    // type_items: [field1]
    ");
}

// ---------------------------------------------------------------------------
// Public naming / type-rendering functions
// ---------------------------------------------------------------------------

#[test]
fn render_type_matches_the_emitter() {
    use crate::reflection::format::{Namespace, QualifiedTypeName};

    let config = CodeGeneratorConfig::new("test".to_string());

    assert_eq!(code::render_type(&Format::I32, &config).as_str(), "Int32");
    assert_eq!(
        code::render_type(&Format::Seq(Box::new(Format::Str)), &config).as_str(),
        "[String]"
    );
    assert_eq!(
        code::render_type(&Format::Option(Box::new(Format::Bool)), &config).as_str(),
        "Bool?"
    );
    // A type in the module being generated is unqualified …
    assert_eq!(
        code::render_type(
            &Format::TypeName(QualifiedTypeName {
                namespace: Namespace::Named("test".to_string()),
                name: "Child".to_string(),
            }),
            &config
        )
        .as_str(),
        "Child"
    );
    // … a type in another namespace is not.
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

#[test]
fn case_name_lower_camel_cases() {
    assert_eq!(code::case_name("NotFound").as_str(), "notFound");
    assert_eq!(code::case_name("HTTP").as_str(), "http");
}

/// A declaration named `String` shadows `Swift.String` for the whole module,
/// so the emitter must write the standard-library type fully qualified.
#[test]
fn declared_string_qualifies_the_swift_standard_library_type() {
    #[derive(Facet)]
    #[facet(rename = "String")]
    struct MyString {
        text: std::string::String,
    }

    #[derive(Facet)]
    struct Holder {
        label: std::string::String,
        inner: MyString,
    }

    let actual = emit!(Holder as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct Holder: Hashable, Equatable, Sendable {
        public var label: Swift.String
        public var inner: String

        public init(label: Swift.String, inner: String) {
            self.label = label
            self.inner = inner
        }
    }

    public struct String: Hashable, Equatable, Sendable {
        public var text: Swift.String

        public init(text: Swift.String) {
            self.text = text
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
        /// A struct variant.
        Struct {
            /// A field of a variant.
            field: bool,
            other: i32,
            /// Two lines,
            /// with a > b.
            r#default: String,
        },
        Undocumented {
            /// A field of an undocumented variant.
            field: bool,
        },
    }

    let actual = emit!(DocumentedEnum as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    /// An enum.
    indirect public enum DocumentedEnum: Hashable, Equatable, Sendable {
        /// A unit variant.
        case unit
        /// A struct variant.
        ///
        /// - Parameters:
        ///   - field: A field of a variant.
        ///   - default: Two lines,
        ///     with a > b.
        case `struct`(field: Bool, other: Int32, `default`: String)
        /// - Parameters:
        ///   - field: A field of an undocumented variant.
        case undocumented(field: Bool)
    }
    ");
}

#[test]
fn doc_comments_drop_outer_blank_lines() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Trailing {
        ///
        /// A struct variant.
        ///
        Struct {
            /// A field.
            field: bool,
        },
    }

    let actual = emit!(Trailing as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    indirect public enum Trailing: Hashable, Equatable, Sendable {
        /// A struct variant.
        ///
        /// - Parameters:
        ///   - field: A field.
        case `struct`(field: Bool)
    }
    ");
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

    let actual = emit!(Linked as Swift).unwrap();
    insta::assert_snapshot!(actual, @"

    /// Holds a `Value::None` or a `DataResult`.
    ///
    /// See [the guide](https://example.com/guide) and [`serde`](https://serde.rs). A `[u8; 32]` key stays.
    indirect public enum Linked: Hashable, Equatable, Sendable {
        /// The unit variant, not `Linked::Other`.
        case unit
        /// - Parameters:
        ///   - other: The unit variant.
        case other(field: Bool, other: Int32)
    }
    ");
}

/// A direct call of `Emitter::write` does not run the checks of the generator.
/// The `?` operator gives the error of the emitter as `Invalid`, as from the
/// generator.
#[test]
fn a_direct_write_of_a_type_that_is_not_hashable_is_invalid() {
    fn write(node: &impl Emitter<Swift>) -> Result<(), GenerationError> {
        let config = CodeGeneratorConfig::new("test".to_string());
        let lang = Swift::new(&config, &Registry::new());
        let mut out = Vec::new();
        node.write(
            &mut IndentedWriter::new(&mut out, IndentConfig::Space(4)),
            &lang,
        )?;
        Ok(())
    }

    let set = Format::Set(Box::new(Format::Unit));
    let name = QualifiedTypeName::root("Holder".to_string());
    let format = ContainerFormat::NewTypeStruct(Box::new(set.clone()), Doc::new());
    let container = Container {
        name: &name,
        format: &format,
    };
    for result in [write(&set), write(&container)] {
        let error = result.unwrap_err();
        let GenerationError::Invalid(message) = &error else {
            panic!("expected an invalid-input error, got {error:?}");
        };
        assert_eq!(
            message,
            "Set element type is not Hashable in Swift; native tuples, `()`, and types that \
             contain them are not Hashable"
        );
    }
}
