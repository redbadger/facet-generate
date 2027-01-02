//! Snapshot tests for the C# emitter — **no serialization**.
//!
//! Every test uses the [`emit!`] macro with no plugins, producing
//! plain MVVM types verified against `insta` inline snapshots.
//!
//! # Output shapes
//!
//! - `sealed record` — unit structs / empty structs
//! - `partial class : ObservableObject` — structs with fields
//! - `public enum` — enums with only unit variants
//! - `abstract record` + `sealed record` — enums with data variants
//!
//! # Coverage
//!
//! Structs (unit, newtype, tuple, regular, user-type fields), tuples (2/3/4),
//! enums (unit, newtype, tuple, struct, mixed), collections (`Vec`, `HashMap`,
//! `BTreeMap`, `HashSet`, `BTreeSet`, nested generics), optionals, pointers
//! (`Box`, `Rc`, `Arc`), bytes (`#[facet(fg::bytes)]`), fixed-size arrays, and
//! external-namespace types.

#![allow(clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use facet::Facet;

use super::*;
use crate::generation::{GenerationError, plugin::Item};

use crate::{self as fg, emit};

#[test]
fn unit_struct() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct UnitStruct;

    let actual = emit!(UnitStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    /// <summary>
    /// line 1
    /// line 2
    /// </summary>
    public sealed record UnitStruct;
    ");
}

#[test]
fn newtype_struct() {
    #[derive(Facet)]
    struct NewType(String);

    let actual = emit!(NewType as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class NewType : ObservableObject {
        [ObservableProperty]
        public required partial string Value { get; set; }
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

    let actual = emit!(Skipped, MyEnum as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record MyEnum {
        public sealed record Gone() : MyEnum;

        public sealed record Kept(byte Value) : MyEnum;
    }

    public partial class Skipped : ObservableObject {}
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

    let actual = emit!(Skipped, NoFields, MyEnum as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record MyEnum {
        public sealed record Kept(byte Value) : MyEnum;

        public sealed record V() : MyEnum;

        public sealed record T() : MyEnum;

        public sealed record S() : MyEnum;
    }

    public sealed record NoFields;

    public sealed record Skipped;
    ");
}

#[test]
fn tuple_struct() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct TupleStruct(String, i32);

    let actual = emit!(TupleStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    /// <summary>
    /// line 1
    /// line 2
    /// </summary>
    public partial class TupleStruct : ObservableObject {
        [ObservableProperty]
        public required partial string Field0 { get; set; }
        [ObservableProperty]
        public required partial int Field1 { get; set; }
    }
    ");
}

#[test]
fn struct_with_fields_of_primitive_types() {
    #[derive(Facet)]
    #[allow(clippy::struct_field_names)]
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

    let actual = emit!(StructWithFields as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class StructWithFields : ObservableObject {
        [ObservableProperty]
        public required partial Unit Unit { get; set; }
        [ObservableProperty]
        public required partial Unit Phantom { get; set; }
        [ObservableProperty]
        public required partial bool Bool { get; set; }
        [ObservableProperty]
        public required partial sbyte I8 { get; set; }
        [ObservableProperty]
        public required partial short I16 { get; set; }
        [ObservableProperty]
        public required partial int I32 { get; set; }
        [ObservableProperty]
        public required partial long I64 { get; set; }
        [ObservableProperty]
        public required partial Int128 I128 { get; set; }
        [ObservableProperty]
        public required partial byte U8 { get; set; }
        [ObservableProperty]
        public required partial ushort U16 { get; set; }
        [ObservableProperty]
        public required partial uint U32 { get; set; }
        [ObservableProperty]
        public required partial ulong U64 { get; set; }
        [ObservableProperty]
        public required partial UInt128 U128 { get; set; }
        [ObservableProperty]
        public required partial float F32 { get; set; }
        [ObservableProperty]
        public required partial double F64 { get; set; }
        [ObservableProperty]
        public required partial string Char { get; set; }
        [ObservableProperty]
        public required partial string String { get; set; }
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

    let actual = emit!(Outer as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class Inner1 : ObservableObject {
        [ObservableProperty]
        public required partial string Field1 { get; set; }
    }

    public partial class Inner2 : ObservableObject {
        [ObservableProperty]
        public required partial string Value { get; set; }
    }

    public partial class Inner3 : ObservableObject {
        [ObservableProperty]
        public required partial string Field0 { get; set; }
        [ObservableProperty]
        public required partial int Field1 { get; set; }
    }

    public partial class Outer : ObservableObject {
        [ObservableProperty]
        public required partial Inner1 One { get; set; }
        [ObservableProperty]
        public required partial Inner2 Two { get; set; }
        [ObservableProperty]
        public required partial Inner3 Three { get; set; }
    }
    ");
}

#[test]
fn struct_with_field_that_is_a_2_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        one: (String, i32),
    }

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public required partial (string, int) One { get; set; }
    }
    ");
}

#[test]
fn struct_with_field_that_is_a_3_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        one: (String, i32, u16),
    }

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public required partial (string, int, ushort) One { get; set; }
    }
    ");
}

#[test]
fn struct_with_field_that_is_a_4_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        one: (String, i32, u16, f32),
    }

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public required partial (string, int, ushort, float) One { get; set; }
    }
    ");
}

#[test]
fn enum_with_unit_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum EnumWithUnitVariants {
        Variant1,
        Variant2,
        Variant3,
    }

    let actual = emit!(EnumWithUnitVariants as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public enum EnumWithUnitVariants {
        Variant1,
        Variant2,
        Variant3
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

    let actual = emit!(MyEnum as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record MyEnum {
        public sealed record Variant1() : MyEnum;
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

    let actual = emit!(MyEnum as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record MyEnum {
        public sealed record Variant1(string Value) : MyEnum;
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

    let actual = emit!(MyEnum as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record MyEnum {
        public sealed record Variant1(string Value) : MyEnum;

        public sealed record Variant2(int Value) : MyEnum;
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

    let actual = emit!(MyEnum as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record MyEnum {
        public sealed record Variant1(string Field0, int Field1) : MyEnum;

        public sealed record Variant2(bool Field0, double Field1, byte Field2) : MyEnum;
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

    let actual = emit!(MyEnum as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record MyEnum {
        public sealed record Variant1(string Field1, int Field2) : MyEnum;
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

    let actual = emit!(MyEnum as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record MyEnum {
        public sealed record Unit() : MyEnum;

        public sealed record NewType(string Value) : MyEnum;

        public sealed record Tuple(string Field0, int Field1) : MyEnum;

        public sealed record Struct(bool Field) : MyEnum;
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

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public required partial ObservableCollection<string> Items { get; set; }
        [ObservableProperty]
        public required partial ObservableCollection<int> Numbers { get; set; }
        [ObservableProperty]
        public required partial ObservableCollection<ObservableCollection<string>> NestedItems { get; set; }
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

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public partial string? OptionalString { get; set; }
        [ObservableProperty]
        public partial int? OptionalNumber { get; set; }
        [ObservableProperty]
        public partial bool? OptionalBool { get; set; }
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

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public required partial Dictionary<string, int> StringToInt { get; set; }
        [ObservableProperty]
        public required partial Dictionary<int, bool> IntToBool { get; set; }
    }
    ");
}

#[test]
fn struct_with_nested_types() {
    #[derive(Facet)]
    struct MyStruct {
        optional_list: Option<Vec<String>>,
        list_of_optionals: Vec<Option<i32>>,
        map_to_list: HashMap<String, Vec<bool>>,
        optional_map: Option<HashMap<String, i32>>,
        set_of_values: HashSet<u16>,
        tuple_value: (String, i32, bool),
        fixed_array: [i32; 4],
    }

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public partial ObservableCollection<string>? OptionalList { get; set; }
        [ObservableProperty]
        public required partial ObservableCollection<int?> ListOfOptionals { get; set; }
        [ObservableProperty]
        public required partial Dictionary<string, ObservableCollection<bool>> MapToList { get; set; }
        [ObservableProperty]
        public partial Dictionary<string, int>? OptionalMap { get; set; }
        [ObservableProperty]
        public required partial HashSet<ushort> SetOfValues { get; set; }
        [ObservableProperty]
        public required partial (string, int, bool) TupleValue { get; set; }
        [ObservableProperty]
        public required partial int[] FixedArray { get; set; }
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

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public required partial int[] FixedArray { get; set; }
        [ObservableProperty]
        public required partial byte[] ByteArray { get; set; }
        [ObservableProperty]
        public required partial string[] StringArray { get; set; }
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
    }

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public required partial byte[] Data { get; set; }
        [ObservableProperty]
        public required partial string Name { get; set; }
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

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public required partial byte[] Data { get; set; }
        [ObservableProperty]
        public required partial string Name { get; set; }
        [ObservableProperty]
        public required partial byte[] Header { get; set; }
        [ObservableProperty]
        public partial ObservableCollection<byte>? OptionalBytes { get; set; }
    }
    ");
}

#[test]
fn struct_with_btreemap_field() {
    #[derive(Facet)]
    struct MyStruct {
        map: BTreeMap<String, i32>,
    }

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public required partial Dictionary<string, int> Map { get; set; }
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

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public required partial HashSet<string> StringSet { get; set; }
        [ObservableProperty]
        public required partial HashSet<int> IntSet { get; set; }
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

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public required partial HashSet<string> StringSet { get; set; }
        [ObservableProperty]
        public required partial HashSet<int> IntSet { get; set; }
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

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public required partial string BoxedString { get; set; }
        [ObservableProperty]
        public required partial int BoxedInt { get; set; }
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

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public required partial string RcString { get; set; }
        [ObservableProperty]
        public required partial int RcInt { get; set; }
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

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public required partial string ArcString { get; set; }
        [ObservableProperty]
        public required partial int ArcInt { get; set; }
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

    let actual = emit!(MyStruct as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class MyStruct : ObservableObject {
        [ObservableProperty]
        public required partial ObservableCollection<HashSet<string>> VecOfSets { get; set; }
        [ObservableProperty]
        public partial Dictionary<string, int>? OptionalBtree { get; set; }
        [ObservableProperty]
        public required partial ObservableCollection<string> BoxedVec { get; set; }
        [ObservableProperty]
        public partial string? ArcOption { get; set; }
        [ObservableProperty]
        public required partial int[] ArrayOfBoxes { get; set; }
    }
    ");
}

#[test]
fn struct_with_external_namespace_type() {
    #[derive(Facet)]
    #[facet(fg::namespace = "external_models")]
    struct Child {
        value: String,
    }

    #[derive(Facet)]
    struct Parent {
        child: Child,
        maybe_child: Option<Child>,
        many_children: Vec<Child>,
    }

    let actual = emit!(Parent as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class Parent : ObservableObject {
        [ObservableProperty]
        public required partial ExternalModels.Child Child { get; set; }
        [ObservableProperty]
        public partial ExternalModels.Child? MaybeChild { get; set; }
        [ObservableProperty]
        public required partial ObservableCollection<ExternalModels.Child> ManyChildren { get; set; }
    }

    public partial class Child : ObservableObject {
        [ObservableProperty]
        public required partial string Value { get; set; }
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

impl EmitterPlugin<CSharp> for TypeItemsProbe {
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

    let actual = emit!(Point as CSharp with TypeItemsProbe).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class Point : ObservableObject {
        [ObservableProperty]
        public required partial int X { get; set; }
    }

    // type_items: Point (variant: false)
    ");
}

#[test]
fn type_items_is_called_once_for_a_sealed_record() {
    #[derive(Facet)]
    struct Marker;

    let actual = emit!(Marker as CSharp with TypeItemsProbe).unwrap();
    insta::assert_snapshot!(actual, @"

    public sealed record Marker;

    // type_items: Marker (variant: false)
    ");
}

#[test]
fn type_items_is_called_once_for_an_enum() {
    #[derive(Facet)]
    #[repr(C)]
    enum Flag {
        On,
        Off,
    }

    let actual = emit!(Flag as CSharp with TypeItemsProbe).unwrap();
    insta::assert_snapshot!(actual, @"

    public enum Flag {
        On,
        Off
    }

    // type_items: Flag (variant: false)
    ");
}

#[test]
fn type_items_is_called_once_for_a_record_hierarchy_not_per_variant() {
    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the payload only has to exist for reflection")]
    enum Shape {
        Empty,
        Round(u32),
    }

    let actual = emit!(Shape as CSharp with TypeItemsProbe).unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record Shape {
        public sealed record Empty() : Shape;

        public sealed record Round(uint Value) : Shape;
    }

    // type_items: Shape (variant: false)
    ");
}

// ---------------------------------------------------------------------------
// Public naming / type-rendering functions
// ---------------------------------------------------------------------------

#[test]
fn render_type_matches_the_emitter() {
    use crate::reflection::format::{Namespace, QualifiedTypeName};

    let config = CodeGeneratorConfig::new("Test".to_string());

    assert_eq!(code::render_type(&Format::I32, &config).as_str(), "int");
    assert_eq!(
        code::render_type(&Format::Seq(Box::new(Format::Str)), &config).as_str(),
        "ObservableCollection<string>"
    );
    assert_eq!(
        code::render_type(&Format::Option(Box::new(Format::Bool)), &config).as_str(),
        "bool?"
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

#[test]
fn escape_identifier_prefixes_reserved_keywords() {
    assert_eq!(code::escape_identifier("class").as_str(), "@class");
    assert_eq!(code::escape_identifier("value").as_str(), "value");
}

/// A declaration named `Dictionary` shadows the `using`-imported
/// `System.Collections.Generic.Dictionary`, so the emitter must write the
/// `global::` qualified name.
#[test]
fn declared_dictionary_qualifies_the_bcl_type() {
    #[derive(Facet)]
    #[facet(rename = "Dictionary")]
    struct MyDictionary {
        text: String,
    }

    #[derive(Facet)]
    struct Holder {
        entries: BTreeMap<String, String>,
        inner: MyDictionary,
    }

    let actual = emit!(Holder as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class Dictionary : ObservableObject {
        [ObservableProperty]
        public required partial string Text { get; set; }
    }

    public partial class Holder : ObservableObject {
        [ObservableProperty]
        public required partial global::System.Collections.Generic.Dictionary<string, string> Entries { get; set; }
        [ObservableProperty]
        public required partial Dictionary Inner { get; set; }
    }
    ");
}

/// A one-element tuple is declared as its element, as in Swift and Kotlin: a
/// `ValueTuple` needs two elements (CS8124). An option of one holding a
/// reference type is a reference-type option (#236).
#[test]
fn one_element_tuples_are_their_element() {
    #[derive(Facet)]
    #[allow(dead_code)]
    struct Singles {
        number: (u8,),
        text: (String,),
        list: Vec<(u8,)>,
        maybe_text: Option<(String,)>,
        nested: ((u8,), u16),
    }

    let actual = emit!(Singles as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public partial class Singles : ObservableObject {
        [ObservableProperty]
        public required partial byte Number { get; set; }
        [ObservableProperty]
        public required partial string Text { get; set; }
        [ObservableProperty]
        public required partial ObservableCollection<byte> List { get; set; }
        [ObservableProperty]
        public partial string? MaybeText { get; set; }
        [ObservableProperty]
        public required partial (byte, ushort) Nested { get; set; }
    }
    ");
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

    let actual = emit!(Documented as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    /// <summary>
    /// First line.
    ///
    /// More text, with `Option&lt;String&gt;` &amp; a /* nested */ comment.
    /// </summary>
    public partial class Documented : ObservableObject {
        /// <summary>
        /// Single line, with */ in it.
        /// </summary>
        [ObservableProperty]
        public required partial string One { get; set; }
        /// <summary>
        /// Two lines,
        /// with a &gt; b.
        /// </summary>
        [ObservableProperty]
        public required partial int Two { get; set; }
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
        Undocumented {
            /// Two lines,
            /// with `Option<T>` & more.
            field: bool,
        },
    }

    let actual = emit!(DocumentedEnum as CSharp).unwrap();
    insta::assert_snapshot!(actual, @r#"

    /// <summary>
    /// An enum.
    /// </summary>
    public abstract record DocumentedEnum {
        /// <summary>
        /// A unit variant.
        /// </summary>
        public sealed record Unit() : DocumentedEnum;

        /// <summary>
        /// A newtype variant.
        ///
        /// It holds a string.
        /// </summary>
        public sealed record NewType(string Value) : DocumentedEnum;

        /// <summary>
        /// A struct variant.
        /// </summary>
        /// <param name="Field">A field */ of a variant.</param>
        /// <param name="Other"></param>
        public sealed record Struct(bool Field, int Other) : DocumentedEnum;

        /// <param name="Field">
        /// Two lines,
        /// with `Option&lt;T&gt;` &amp; more.
        /// </param>
        public sealed record Undocumented(bool Field) : DocumentedEnum;
    }
    "#);
}

#[test]
fn doc_comments_on_renamed_and_hiding_variant_fields() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Clash {
        Unit,
        Name {
            /// Renamed, because it is named like its variant.
            name: String,
        },
        Other {
            /// Declared again, because it is named like another variant.
            unit: bool,
        },
    }

    let actual = emit!(Clash as CSharp).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record Clash {
        public sealed record Unit() : Clash;

        /// <param name="Name_">Renamed, because it is named like its variant.</param>
        public sealed record Name(string Name_) : Clash;

        /// <param name="Unit">Declared again, because it is named like another variant.</param>
        public sealed record Other(bool Unit) : Clash {
            /// <summary>
            /// Declared again, because it is named like another variant.
            /// </summary>
            public new bool Unit { get; init; } = Unit;
        }
    }
    "#);
}

#[test]
fn doc_comments_on_unit_enum_variants() {
    /// A C-style enum.
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum UnitEnum {
        /// The first case, for `Vec<u8>` & more.
        First,
        Second,
    }

    let actual = emit!(UnitEnum as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    /// <summary>
    /// A C-style enum.
    /// </summary>
    public enum UnitEnum {
        /// <summary>
        /// The first case, for `Vec&lt;u8&gt;` &amp; more.
        /// </summary>
        First,
        Second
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

    let actual = emit!(Linked as CSharp).unwrap();
    insta::assert_snapshot!(actual, @r#"

    /// <summary>
    /// Holds a `Value::None` or a `DataResult`.
    ///
    /// See the guide (https://example.com/guide) and `serde` (https://serde.rs). A `[u8; 32]` key stays.
    /// </summary>
    public abstract record Linked {
        /// <summary>
        /// The unit variant, not `Linked::Other`.
        /// </summary>
        public sealed record Unit() : Linked;

        /// <param name="Field"></param>
        /// <param name="Other_">The unit variant.</param>
        public sealed record Other(bool Field, int Other_) : Linked;
    }
    "#);
}

/// A data enum's variant named like the enum becomes a record with a trailing
/// underscore, because C# forbids a nested type named like its enclosing type
/// (CS0542, #270). A field named like the enum keeps its name, because the
/// record that holds it has a different name. A unit enum's member named
/// like the enum is legal C#, so it keeps its name.
#[test]
fn variants_named_like_their_data_enum_take_an_underscore() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Event {
        Event(u32),
        Other,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Holder {
        Holder { holder: u32 },
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Signal {
        Signal,
        Level(u8),
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Color {
        Color,
        Red,
    }

    let actual = emit!(Event as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record Event {
        public sealed record Event_(uint Value) : Event;

        public sealed record Other() : Event;
    }
    ");
    let actual = emit!(Holder as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record Holder {
        public sealed record Holder_(uint Holder) : Holder;
    }
    ");
    let actual = emit!(Signal as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record Signal {
        public sealed record Signal_() : Signal;

        public sealed record Level(byte Value) : Signal;
    }
    ");
    let actual = emit!(Color as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public enum Color {
        Color,
        Red
    }
    ");
}

/// A variant with a bytes, collection, array or tuple field gets its own
/// `Equals` and `GetHashCode`, which compare that field with a comparer from
/// `StructuralEquality` (#347). A variant without one is not changed.
#[test]
fn variant_records_with_deep_fields_compare_by_content() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Message {
        Raw {
            #[facet(fg::bytes)]
            data: Vec<u8>,
            id: u32,
        },
        Tags(BTreeSet<String>),
        Scores(BTreeMap<String, Vec<u32>>),
        MaybePair(Option<(u8, Vec<u32>)>),
        Fixed([u16; 3]),
        Long((u8, u8, u8, u8, u8, u8, u8, u8, Vec<u32>)),
        Plain(u32, String),
    }

    let actual = emit!(Message as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record Message {
        public sealed record Raw(byte[] Data, uint Id) : Message {
            private static readonly global::System.Collections.Generic.IEqualityComparer<byte[]> _comparer0 = StructuralEquality.Bytes;

            public bool Equals(Raw? other) =>
                other is not null
                && base.Equals(other)
                && _comparer0.Equals(Data, other.Data)
                && global::System.Collections.Generic.EqualityComparer<uint>.Default.Equals(Id, other.Id);

            public override int GetHashCode() {
                var hash = new global::System.HashCode();
                hash.Add(base.GetHashCode());
                hash.Add(Data, _comparer0);
                hash.Add(Id);
                return hash.ToHashCode();
            }
        }

        public sealed record Tags(HashSet<string> Value) : Message {
            private static readonly global::System.Collections.Generic.IEqualityComparer<HashSet<string>> _comparer0 = StructuralEquality.Set(global::System.Collections.Generic.EqualityComparer<string>.Default);

            public bool Equals(Tags? other) =>
                other is not null
                && base.Equals(other)
                && _comparer0.Equals(Value, other.Value);

            public override int GetHashCode() {
                var hash = new global::System.HashCode();
                hash.Add(base.GetHashCode());
                hash.Add(Value, _comparer0);
                return hash.ToHashCode();
            }
        }

        public sealed record Scores(Dictionary<string, ObservableCollection<uint>> Value) : Message {
            private static readonly global::System.Collections.Generic.IEqualityComparer<Dictionary<string, ObservableCollection<uint>>> _comparer0 = StructuralEquality.Map(global::System.Collections.Generic.EqualityComparer<string>.Default, StructuralEquality.List(global::System.Collections.Generic.EqualityComparer<uint>.Default));

            public bool Equals(Scores? other) =>
                other is not null
                && base.Equals(other)
                && _comparer0.Equals(Value, other.Value);

            public override int GetHashCode() {
                var hash = new global::System.HashCode();
                hash.Add(base.GetHashCode());
                hash.Add(Value, _comparer0);
                return hash.ToHashCode();
            }
        }

        public sealed record MaybePair((byte, ObservableCollection<uint>)? Value) : Message {
            private static readonly global::System.Collections.Generic.IEqualityComparer<(byte, ObservableCollection<uint>)?> _comparer0 = StructuralEquality.Nullable(StructuralEquality.Tuple(global::System.Collections.Generic.EqualityComparer<byte>.Default, StructuralEquality.List(global::System.Collections.Generic.EqualityComparer<uint>.Default)));

            public bool Equals(MaybePair? other) =>
                other is not null
                && base.Equals(other)
                && _comparer0.Equals(Value, other.Value);

            public override int GetHashCode() {
                var hash = new global::System.HashCode();
                hash.Add(base.GetHashCode());
                hash.Add(Value, _comparer0);
                return hash.ToHashCode();
            }
        }

        public sealed record Fixed(ushort[] Value) : Message {
            private static readonly global::System.Collections.Generic.IEqualityComparer<ushort[]> _comparer0 = StructuralEquality.Array(global::System.Collections.Generic.EqualityComparer<ushort>.Default);

            public bool Equals(Fixed? other) =>
                other is not null
                && base.Equals(other)
                && _comparer0.Equals(Value, other.Value);

            public override int GetHashCode() {
                var hash = new global::System.HashCode();
                hash.Add(base.GetHashCode());
                hash.Add(Value, _comparer0);
                return hash.ToHashCode();
            }
        }

        public sealed record Long((byte, byte, byte, byte, byte, byte, byte, byte, ObservableCollection<uint>) Value) : Message {
            private static readonly global::System.Collections.Generic.IEqualityComparer<(byte, byte, byte, byte, byte, byte, byte, byte, ObservableCollection<uint>)> _comparer0 = StructuralEquality.Tuple(global::System.Collections.Generic.EqualityComparer<byte>.Default, global::System.Collections.Generic.EqualityComparer<byte>.Default, global::System.Collections.Generic.EqualityComparer<byte>.Default, global::System.Collections.Generic.EqualityComparer<byte>.Default, global::System.Collections.Generic.EqualityComparer<byte>.Default, global::System.Collections.Generic.EqualityComparer<byte>.Default, global::System.Collections.Generic.EqualityComparer<byte>.Default, StructuralEquality.Tuple(global::System.Collections.Generic.EqualityComparer<byte>.Default, StructuralEquality.List(global::System.Collections.Generic.EqualityComparer<uint>.Default)));

            public bool Equals(Long? other) =>
                other is not null
                && base.Equals(other)
                && _comparer0.Equals(Value, other.Value);

            public override int GetHashCode() {
                var hash = new global::System.HashCode();
                hash.Add(base.GetHashCode());
                hash.Add(Value, _comparer0);
                return hash.ToHashCode();
            }
        }

        public sealed record Plain(uint Field0, string Field1) : Message;
    }
    ");
}

/// A property and a nested record named `StructuralEquality` hide the runtime
/// class, so the comparer names it through `global::`. The property is
/// declared again with `new`, in the same body as the equality members.
#[test]
fn variant_record_with_a_deep_field_named_like_a_variant() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Event {
        StructuralEquality,
        Holder { structural_equality: Vec<u32> },
    }

    let actual = emit!(Event as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record Event {
        public sealed record StructuralEquality() : Event;

        public sealed record Holder(ObservableCollection<uint> StructuralEquality) : Event {
            public new ObservableCollection<uint> StructuralEquality { get; init; } = StructuralEquality;

            private static readonly global::System.Collections.Generic.IEqualityComparer<ObservableCollection<uint>> _comparer0 = global::Facet.Runtime.Serde.StructuralEquality.List(global::System.Collections.Generic.EqualityComparer<uint>.Default);

            public bool Equals(Holder? other) =>
                other is not null
                && base.Equals(other)
                && _comparer0.Equals(StructuralEquality, other.StructuralEquality);

            public override int GetHashCode() {
                var hash = new global::System.HashCode();
                hash.Add(base.GetHashCode());
                hash.Add(StructuralEquality, _comparer0);
                return hash.ToHashCode();
            }
        }
    }
    ");
}

/// C# declares a one-element tuple as its element. So an option of a
/// one-element tuple of bytes is a `byte[]?` reference, and its comparer is
/// `NullableRef`. An option of a one-element tuple of a tuple is a nullable
/// `ValueTuple`, and its comparer is `Nullable` (#347).
#[test]
fn option_of_a_one_element_tuple_takes_the_comparer_of_its_element() {
    let config = CodeGeneratorConfig::new("Test".to_string());
    let option = |format: Format| Format::Option(Box::new(format));

    let bytes = option(Format::Tuple(vec![Format::Bytes]));
    assert_eq!(code::render_type(&bytes, &config).as_str(), "byte[]?");
    assert_eq!(
        render_comparer(&bytes, &config, &[]).as_str(),
        "StructuralEquality.NullableRef(StructuralEquality.Bytes)"
    );

    let pair = option(Format::Tuple(vec![Format::Tuple(vec![
        Format::Bytes,
        Format::U32,
    ])]));
    assert_eq!(
        code::render_type(&pair, &config).as_str(),
        "(byte[], uint)?"
    );
    assert_eq!(
        render_comparer(&pair, &config, &[]).as_str(),
        "StructuralEquality.Nullable(StructuralEquality.Tuple(StructuralEquality.Bytes, \
         global::System.Collections.Generic.EqualityComparer<uint>.Default))"
    );
}

/// The comparer field of a variant record takes more leading underscores
/// until its name is not the name of a member or a nested type (#347).
#[test]
fn comparer_field_names_are_not_member_names() {
    let taken = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(unused_name("_comparer0", &[]), "_comparer0");
    assert_eq!(
        unused_name("_comparer0", &taken(&["_comparer0"])),
        "__comparer0"
    );
    assert_eq!(
        unused_name(
            "_comparer0",
            &taken(&["_comparer0", "__comparer0", "Comparer0"])
        ),
        "___comparer0"
    );

    // Today no Rust field gives a property with a leading underscore.
    assert_eq!(naming::property_name("Event", "_comparer0"), "Comparer0");
    assert_eq!(naming::property_name("Event", "__comparer0"), "Comparer0");
}

/// A field named like the comparer field keeps the `UpperCamelCase` name of a
/// property, so the two names are different (#347).
#[test]
fn variant_record_with_a_field_named_like_its_comparer() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Event {
        Holder { _comparer0: Vec<u32> },
    }

    let actual = emit!(Event as CSharp).unwrap();
    insta::assert_snapshot!(actual, @"

    public abstract record Event {
        public sealed record Holder(ObservableCollection<uint> Comparer0) : Event {
            private static readonly global::System.Collections.Generic.IEqualityComparer<ObservableCollection<uint>> _comparer0 = StructuralEquality.List(global::System.Collections.Generic.EqualityComparer<uint>.Default);

            public bool Equals(Holder? other) =>
                other is not null
                && base.Equals(other)
                && _comparer0.Equals(Comparer0, other.Comparer0);

            public override int GetHashCode() {
                var hash = new global::System.HashCode();
                hash.Add(base.GetHashCode());
                hash.Add(Comparer0, _comparer0);
                return hash.ToHashCode();
            }
        }
    }
    ");
}
