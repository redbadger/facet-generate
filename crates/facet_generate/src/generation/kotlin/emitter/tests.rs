//! Snapshot tests for the Kotlin emitter — **no serialization**.
//!
//! Each test defines one or more Rust types annotated with `#[derive(Facet)]`,
//! runs them through the [`emit!`] macro with no plugins, and asserts the
//! generated Kotlin source against an [`insta`] inline snapshot.
//!
//! Because no plugins are configured, the output contains only plain type declarations
//! (`data class`, `data object`, `sealed interface`, `enum class`) with no
//! `serialize`/`deserialize` methods and no `@Serializable` annotations.
//!
//! # Coverage
//!
//! | Category | What is tested |
//! |----------|----------------|
//! | Structs | Unit structs (with/without fields), newtype wrappers, tuple structs, structs with primitive and user-defined fields |
//! | Tuples | 2-tuple (`Pair`), 3-tuple (`Triple`), 4-tuple (`Tuple4`) |
//! | Enums | Unit variants, newtype/tuple variants, struct variants, mixed-variant enums |
//! | Collections | `Vec`, `HashMap`/`BTreeMap`, `HashSet`/`BTreeSet`, fixed-size arrays |
//! | Optional | `Option<T>` fields (mapped to `T?`) |
//! | Pointers | `Box`, `Rc`, `Arc` (all transparent in generated output) |
//! | Bytes | `#[facet(fg::bytes)]`-annotated `Vec<u8>` and byte slices |
//! | Namespaces | Multi-module generation via [`emit_two_modules!`] |

#![allow(clippy::too_many_lines)]
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use crate::{self as fg};
use facet::Facet;

use super::*;
use crate::generation::plugin::Item;
use crate::{emit, emit_two_modules, generation::kotlin::KotlinCodeGenerator};

#[test]
fn unit_struct_1() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct UnitStruct;

    let actual = emit!(UnitStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    /**
     * line 1
     * line 2
     */
    data object UnitStruct
    ");
}

#[test]
fn unit_struct_2() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct UnitStruct {}

    let actual = emit!(UnitStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    /**
     * line 1
     * line 2
     */
    data object UnitStruct
    ");
}

#[test]
fn newtype_struct() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct NewType(String);

    let actual = emit!(NewType as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    /**
     * line 1
     * line 2
     */
    data class NewType(
        val value: String,
    )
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

    let actual = emit!(Skipped, MyEnum as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    sealed interface MyEnum {
        data object Gone: MyEnum

        data class Kept(
            val value: UByte,
        ) : MyEnum
    }

    data object Skipped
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

    let actual = emit!(Skipped, NoFields, MyEnum as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    sealed interface MyEnum {
        data class Kept(
            val value: UByte,
        ) : MyEnum

        data object V: MyEnum

        data object T: MyEnum

        data object S: MyEnum
    }

    data object NoFields

    data object Skipped
    ");
}

#[test]
fn tuple_struct() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct TupleStruct(String, i32);

    let actual = emit!(TupleStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    /**
     * line 1
     * line 2
     */
    data class TupleStruct(
        val field0: String,
        val field1: Int,
    )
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

    let actual = emit!(StructWithFields as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    /**
     * line 1
     * line 2
     */
    data class StructWithFields(
        /** unit type */
        val unit: Unit,
        val phantom: Unit,
        /** boolean */
        val bool: Boolean,
        val i8: Byte,
        val i16: Short,
        val i32: Int,
        val i64: Long,
        val i128: BigInteger,
        val u8: UByte,
        val u16: UShort,
        val u32: UInt,
        val u64: ULong,
        val u128: BigInteger,
        val f32: Float,
        val f64: Double,
        val char: String,
        val string: String,
    )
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

    let actual = emit!(Outer as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class Inner1(
        val field1: String,
    )

    data class Inner2(
        val value: String,
    )

    data class Inner3(
        val field0: String,
        val field1: Int,
    )

    data class Outer(
        val one: Inner1,
        val two: Inner2,
        val three: Inner3,
    )
    ");
}

#[test]
fn struct_with_field_that_is_a_2_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        one: (String, i32),
    }

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val one: Pair<String, Int>,
    )
    ");
}

#[test]
fn struct_with_field_that_is_a_3_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        one: (String, i32, u16),
    }

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val one: Triple<String, Int, UShort>,
    )
    ");
}

#[test]
fn struct_with_field_that_is_a_4_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        one: (String, i32, u16, f32),
    }

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val one: Tuple4<String, Int, UShort, Float>,
    )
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

    let actual = emit!(EnumWithUnitVariants as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    /**
     * line one
     * line two
     */
    enum class EnumWithUnitVariants {
        /** variant one */
        VARIANT1,
        /** variant two */
        VARIANT2,
        /** variant three */
        VARIANT3;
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

    let actual = emit!(MyEnum as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    sealed interface MyEnum {
        data object Variant1: MyEnum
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

    let actual = emit!(MyEnum as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    sealed interface MyEnum {
        data class Variant1(
            val value: String,
        ) : MyEnum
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

    let actual = emit!(MyEnum as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    sealed interface MyEnum {
        data class Variant1(
            val value: String,
        ) : MyEnum

        data class Variant2(
            val value: Int,
        ) : MyEnum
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

    let actual = emit!(MyEnum as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    sealed interface MyEnum {
        data class Variant1(
            val field0: String,
            val field1: Int,
        ) : MyEnum

        data class Variant2(
            val field0: Boolean,
            val field1: Double,
            val field2: UByte,
        ) : MyEnum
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

    let actual = emit!(MyEnum as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    sealed interface MyEnum {
        data class Variant1(
            val field1: String,
            val field2: Int,
        ) : MyEnum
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

    let actual = emit!(MyEnum as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    sealed interface MyEnum {
        data object Unit: MyEnum

        data class NewType(
            val value: String,
        ) : MyEnum

        data class Tuple(
            val field0: String,
            val field1: Int,
        ) : MyEnum

        data class Struct(
            val field: Boolean,
        ) : MyEnum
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

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val items: List<String>,
        val numbers: List<Int>,
        val nestedItems: List<List<String>>,
    )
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

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val optionalString: String? = null,
        val optionalNumber: Int? = null,
        val optionalBool: Boolean? = null,
    )
    ");
}

#[test]
fn struct_with_hashmap_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_to_int: HashMap<String, i32>,
        int_to_bool: HashMap<i32, bool>,
    }

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val stringToInt: Map<String, Int>,
        val intToBool: Map<Int, Boolean>,
    )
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

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val optionalList: List<String>? = null,
        val listOfOptionals: List<Int?>,
        val mapToList: Map<String, List<Boolean>>,
        val optionalMap: Map<String, Int>? = null,
        val complex: List<Map<String, List<Boolean>>?>,
    )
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

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val fixedArray: List<Int>,
        val byteArray: List<UByte>,
        val stringArray: List<String>,
    )
    ");
}

#[test]
fn struct_with_btreemap_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_to_int: BTreeMap<String, i32>,
        int_to_bool: BTreeMap<i32, bool>,
    }

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val stringToInt: Map<String, Int>,
        val intToBool: Map<Int, Boolean>,
    )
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

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val stringSet: Set<String>,
        val intSet: Set<Int>,
    )
    ");
}

#[test]
fn struct_with_btreeset_field() {
    // NOTE: BTreeSet<T> now maps to Set<T> in Kotlin with the new Format::Set variant.
    // This preserves the uniqueness constraint and provides better type safety.
    #[derive(Facet)]
    struct MyStruct {
        string_set: BTreeSet<String>,
        int_set: BTreeSet<i32>,
    }

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val stringSet: Set<String>,
        val intSet: Set<Int>,
    )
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

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val boxedString: String,
        val boxedInt: Int,
    )
    ");
}

#[test]
fn struct_with_rc_field() {
    #[derive(Facet)]
    struct MyStruct {
        rc_string: Rc<String>,
        rc_int: Rc<i32>,
    }

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val rcString: String,
        val rcInt: Int,
    )
    ");
}

#[test]
fn struct_with_arc_field() {
    #[derive(Facet)]
    struct MyStruct {
        arc_string: Arc<String>,
        arc_int: Arc<i32>,
    }

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val arcString: String,
        val arcInt: Int,
    )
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

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val vecOfSets: List<Set<String>>,
        val optionalBtree: Map<String, Int>? = null,
        val boxedVec: List<String>,
        val arcOption: String? = null,
        val arrayOfBoxes: List<Int>,
    )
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

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val data: Bytes,
        val name: String,
        val header: Bytes,
    )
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

    let actual = emit!(MyStruct as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class MyStruct(
        val data: Bytes,
        val name: String,
        val header: Bytes,
        val optionalBytes: List<UByte>? = null,
    )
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

    let (other, root) = emit_two_modules!(KotlinCodeGenerator, Parent, "root");
    insta::assert_snapshot!(other, @"
    package other

    data class Child(
        val value: Int,
    )
    ");

    insta::assert_snapshot!(root, @"
    package root

    data class Child(
        val value: String,
    )

    data class Parent(
        val child: root.Child,
        val otherChild: root.other.Child,
    )
    ");
}

// ---------------------------------------------------------------------------
// Plugin doc comments
// ---------------------------------------------------------------------------

/// A plugin that adds a documented member to each type body with
/// `kotlin::code::doc`, as a plugin outside this crate can.
#[derive(Debug)]
struct DocPlugin;

impl EmitterPlugin<Kotlin> for DocPlugin {
    fn type_body(&self, _ctx: &EmitContext) -> std::io::Result<Code> {
        let doc = code::doc(&["Returns the name.", "", "Ends a */ comment."]);
        Ok(code! {
            $doc
            fun name(): String = "point"
        })
    }
}

#[test]
fn plugin_writes_a_doc_comment_at_the_body_indentation() {
    #[derive(Facet)]
    struct Point {
        x: i32,
    }

    let actual = emit!(Point as Kotlin with DocPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class Point(
        val x: Int,
    ) {
        /**
         * Returns the name.
         *
         * Ends a *\/ comment.
         */
        fun name(): String = "point"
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

impl EmitterPlugin<Kotlin> for TypeItemsProbe {
    fn type_items(&self, ctx: &EmitContext) -> std::io::Result<Vec<Item>> {
        let call = format!(
            "// type_items: {} (variant: {})",
            ctx.name(),
            ctx.is_variant()
        );
        Ok(vec![Item::extension(ctx.name(), Code::raw(call))])
    }
}

#[test]
fn type_items_is_called_once_for_a_data_class() {
    #[derive(Facet)]
    struct Point {
        x: i32,
    }

    let actual = emit!(Point as Kotlin with TypeItemsProbe).unwrap();
    insta::assert_snapshot!(actual, @"

    data class Point(
        val x: Int,
    )

    // type_items: Point (variant: false)
    ");
}

#[test]
fn type_items_is_called_once_for_an_enum_class() {
    #[derive(Facet)]
    #[repr(C)]
    enum Flag {
        On,
        Off,
    }

    let actual = emit!(Flag as Kotlin with TypeItemsProbe).unwrap();
    insta::assert_snapshot!(actual, @"

    enum class Flag {
        ON,
        OFF;
    }

    // type_items: Flag (variant: false)
    ");
}

#[test]
fn type_items_is_called_once_for_a_sealed_interface_not_per_variant() {
    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the payload only has to exist for reflection")]
    enum Shape {
        Empty,
        Round(u32),
    }

    let actual = emit!(Shape as Kotlin with TypeItemsProbe).unwrap();
    insta::assert_snapshot!(actual, @"

    sealed interface Shape {
        data object Empty: Shape

        data class Round(
            val value: UInt,
        ) : Shape
    }

    // type_items: Shape (variant: false)
    ");
}

// ---------------------------------------------------------------------------
// Plugin `enum_variant_annotations` hook
// ---------------------------------------------------------------------------

/// A plugin that writes the context of each `enum_variant_annotations` call as
/// an annotation, to pin down the context that the hook receives.
#[derive(Debug)]
struct EnumVariantProbe;

impl EmitterPlugin<Kotlin> for EnumVariantProbe {
    fn enum_variant_annotations(&self, ctx: &EmitContext) -> Vec<Code> {
        let variant = ctx.variant.as_ref().expect("a variant context");
        vec![Code::raw(format!(
            "@Probe({}, {}, {}, {}, {}, {})",
            variant.name,
            variant.identifier,
            variant.index,
            variant.parent_name,
            ctx.container.name.name,
            ctx.variants().map_or(0, BTreeMap::len),
        ))]
    }
}

#[test]
fn enum_variant_annotations_receives_the_variant_context() {
    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the variants only have to exist for reflection")]
    enum Level {
        Low,
        #[facet(skip)]
        Hidden,
        HighValue,
    }

    // The name is the registry name and the identifier is the constant. The
    // index of `HighValue` is its position (1), not its key (2), and the
    // container is the enum, with its two variants.
    let actual = emit!(Level as Kotlin with EnumVariantProbe).unwrap();
    insta::assert_snapshot!(actual, @"

    enum class Level {
        @Probe(Low, LOW, 0, Level, Level, 2) LOW,
        @Probe(HighValue, HIGHVALUE, 1, Level, Level, 2) HIGHVALUE;
    }
    ");
}

// ---------------------------------------------------------------------------
// The context of a `sealed interface` variant (#396)
// ---------------------------------------------------------------------------

/// A plugin that writes, in the type body of each variant of a
/// `sealed interface`, the context that the hook receives.
#[derive(Debug)]
struct SealedVariantProbe;

impl EmitterPlugin<Kotlin> for SealedVariantProbe {
    fn type_body(&self, ctx: &EmitContext) -> std::io::Result<Code> {
        let Some(variant) = &ctx.variant else {
            return Ok(Code::default());
        };
        Ok(Code::raw(format!(
            "// name: {}, identifier: {}, ctx.name(): {}, parent: {}, container: {}, variants: {:?}",
            variant.name,
            variant.identifier,
            ctx.name(),
            variant.parent_name,
            ctx.container.name.name,
            ctx.variants().map(BTreeMap::len),
        )))
    }
}

/// In a `sealed interface` variant context, the name is the registry name,
/// and the identifier is the name of the class: a character that an
/// identifier cannot hold is replaced, and a hard keyword is in backticks.
/// The container is the enum, so `variants()` gives all its variants.
#[test]
fn sealed_interface_variant_context_has_the_enum_and_both_names() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Event {
        Plain(u8),
        #[facet(rename = "on-hold")]
        OnHold {
            reason: String,
        },
        #[facet(rename = "in")]
        In,
    }

    let actual = emit!(Event as Kotlin with SealedVariantProbe).unwrap();
    insta::assert_snapshot!(actual, @"

    sealed interface Event {
        data class Plain(
            val value: UByte,
        ) : Event {
            // name: Plain, identifier: Plain, ctx.name(): Plain, parent: Event, container: Event, variants: Some(3)
        }

        data class on_hold(
            val reason: String,
        ) : Event {
            // name: on-hold, identifier: on_hold, ctx.name(): on-hold, parent: Event, container: Event, variants: Some(3)
        }

        data object `in`: Event {
            // name: in, identifier: `in`, ctx.name(): in, parent: Event, container: Event, variants: Some(3)
        }
    }
    ");
}

// ---------------------------------------------------------------------------
// `EmitContext::is_indirect` (#309)
// ---------------------------------------------------------------------------

/// A plugin that writes, in `type_annotations`, the members of the type or
/// variant for which `ctx.is_indirect` is `true`.
#[derive(Debug)]
struct IndirectProbe;

impl EmitterPlugin<Kotlin> for IndirectProbe {
    fn type_annotations(&self, ctx: &EmitContext) -> Vec<Code> {
        let members: Vec<String> = ctx
            .fields()
            .into_iter()
            .filter(|field| ctx.is_indirect(&field.name))
            .map(|field| field.name)
            .collect();
        vec![Code::raw(format!(
            "// {}: [{}]",
            ctx.name(),
            members.join(", ")
        ))]
    }
}

/// Only the Swift emitter stores a member in a box. So in Kotlin, `is_indirect` is
/// `false` for each member, also on a cycle that Swift breaks, and in a
/// variant context.
#[test]
fn is_indirect_is_false_in_kotlin() {
    #[derive(Facet)]
    struct A {
        b: Option<Box<B>>,
    }

    #[derive(Facet)]
    struct B {
        a: A,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[expect(dead_code, reason = "the payload only has to exist for reflection")]
    enum E {
        V { a: A },
    }

    let actual = emit!(A, E as Kotlin with IndirectProbe).unwrap();
    insta::assert_snapshot!(actual, @"

    // A: []
    data class A(
        val b: B? = null,
    )

    // B: []
    data class B(
        val a: A,
    )

    // E: []
    sealed interface E {
        // V: []
        data class V(
            val a: A,
        ) : E
    }
    ");
}

// ---------------------------------------------------------------------------
// Public naming / type-rendering helpers
// ---------------------------------------------------------------------------

#[test]
fn render_type_matches_the_emitter() {
    use crate::reflection::format::{Namespace, QualifiedTypeName};

    let config = CodeGeneratorConfig::new("com.example".to_string());

    assert_eq!(code::render_type(&Format::I32, &config).as_str(), "Int");
    assert_eq!(
        code::render_type(&Format::Seq(Box::new(Format::Str)), &config).as_str(),
        "List<String>"
    );
    assert_eq!(
        code::render_type(&Format::Option(Box::new(Format::Bool)), &config).as_str(),
        "Boolean?"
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
        "other.Child"
    );
}

#[test]
fn variant_names_match_the_emitter() {
    assert_eq!(
        code::variant_class_name("Parent", "NotFound").as_str(),
        "NotFound"
    );
    assert_eq!(code::enum_constant_name("NotFound").as_str(), "NOTFOUND");

    // A rename that is not an identifier is rewritten into one (#233).
    assert_eq!(
        code::variant_class_name("Parent", "on-hold").as_str(),
        "on_hold"
    );
    assert_eq!(code::enum_constant_name("on-hold").as_str(), "ON_HOLD");
    assert_eq!(
        code::variant_class_name("Parent", "with space").as_str(),
        "with_space"
    );
    assert_eq!(
        code::enum_constant_name("with space").as_str(),
        "WITH_SPACE"
    );
    assert_eq!(code::variant_class_name("Parent", "2fa").as_str(), "_2fa");
    assert_eq!(code::enum_constant_name("2fa").as_str(), "_2FA");
    assert_eq!(
        code::variant_class_name("Parent", "class").as_str(),
        "`class`"
    );
    assert_eq!(code::field_name("first-name").as_str(), "firstName");
    assert_eq!(code::field_name("2nd").as_str(), "_2nd");
}

/// A variant or field renamed to a name that is not a Kotlin identifier is
/// written as one: characters an identifier cannot hold become `_`, and a
/// leading digit gets a `_` in front (#233).
#[test]
fn renames_that_are_not_identifiers() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Status {
        #[facet(rename = "on-hold")]
        OnHold,
        #[facet(rename = "with space")]
        WithSpace,
        #[facet(rename = "2fa")]
        TwoFactor,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Event {
        #[facet(rename = "on-hold")]
        OnHold(u32),
        #[facet(rename = "in review")]
        InReview {
            #[facet(rename = "reviewer-name")]
            reviewer_name: String,
        },
        #[facet(rename = "2fa")]
        TwoFactor,
    }

    #[derive(Facet)]
    #[allow(dead_code)]
    struct Ticket {
        #[facet(rename = "first-name")]
        first_name: String,
        #[facet(rename = "2nd")]
        second: u8,
        status: Status,
        event: Event,
    }

    let actual = emit!(Ticket as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    sealed interface Event {
        data class on_hold(
            val value: UInt,
        ) : Event

        data class in_review(
            val reviewerName: String,
        ) : Event

        data object _2fa: Event
    }

    enum class Status {
        ON_HOLD,
        WITH_SPACE,
        _2FA;
    }

    data class Ticket(
        val firstName: String,
        val _2nd: UByte,
        val status: Status,
        val event: Event,
    )
    ");
}

/// A declaration named `String` shadows `kotlin.String` for the whole package,
/// so the emitter must write the prelude type fully qualified.
#[test]
fn declared_string_qualifies_the_kotlin_prelude_type() {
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

    let actual = emit!(Holder as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    data class Holder(
        val label: kotlin.String,
        val inner: String,
    )

    data class String(
        val text: kotlin.String,
    )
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

    let actual = emit!(Documented as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @r"

    /**
     * First line.
     *
     * More text, with `Option<String>` & a /\* nested *\/ comment.
     */
    data class Documented(
        /** Single line, with *\/ in it. */
        val one: String,
        /**
         * Two lines,
         * with a > b.
         */
        val two: Int,
    )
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
        },
    }

    let actual = emit!(DocumentedEnum as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @r"

    /** An enum. */
    sealed interface DocumentedEnum {
        /** A unit variant. */
        data object Unit: DocumentedEnum

        /**
         * A newtype variant.
         *
         * It holds a string.
         */
        data class NewType(
            val value: String,
        ) : DocumentedEnum

        /** A struct variant. */
        data class Struct(
            /** A field *\/ of a variant. */
            val field: Boolean,
        ) : DocumentedEnum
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

    let actual = emit!(Linked as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    /**
     * Holds a `Value::None` or a `DataResult`.
     *
     * See [the guide](https://example.com/guide) and [`serde`](https://serde.rs). A `[u8; 32]` key stays.
     */
    sealed interface Linked {
        /** The unit variant, not `Linked::Other`. */
        data object Unit: Linked

        data class Other(
            val field: Boolean,
            /** The unit variant. */
            val other: Int,
        ) : Linked
    }
    ");
}

/// Writes, above each variant of a `sealed interface`, the kind of the
/// variant's format and the names of its fields, as the plugin hooks see them.
#[derive(Debug)]
struct VariantInfoProbe;

impl EmitterPlugin<Kotlin> for VariantInfoProbe {
    fn type_annotations(&self, ctx: &EmitContext) -> Vec<Code> {
        let Some(variant) = &ctx.variant else {
            return vec![];
        };
        let format = match variant.format {
            VariantFormat::Unit => "Unit".to_string(),
            VariantFormat::NewType(_) => "NewType".to_string(),
            VariantFormat::Tuple(formats) => format!("Tuple({})", formats.len()),
            VariantFormat::Struct(fields) => format!("Struct({})", fields.len()),
        };
        let fields: Vec<&str> = variant.fields.iter().map(|f| f.name.as_str()).collect();
        vec![Code::raw(format!(
            "// format: {format}, fields: [{}]",
            fields.join(", ")
        ))]
    }
}

/// A data enum's variant named like the enum becomes a class with a trailing
/// underscore, because a class with the interface's name would hide the
/// `sealed interface` that it implements (#303). A unit enum's constant is in
/// upper case, so it does not change.
#[test]
fn variants_named_like_their_data_enum_take_an_underscore() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Effect {
        Effect(u32),
        Other(String),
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

    let actual = emit!(Effect, Signal, Color as Kotlin).unwrap();
    insta::assert_snapshot!(actual, @"

    enum class Color {
        COLOR,
        RED;
    }

    sealed interface Effect {
        data class Effect_(
            val value: UInt,
        ) : Effect

        data class Other(
            val value: String,
        ) : Effect
    }

    sealed interface Signal {
        data object Signal_: Signal

        data class Level(
            val value: UByte,
        ) : Signal
    }
    ");
}

/// The `VariantInfo` of each variant has the variant's own format, and the
/// fields as the `data class` declares them (#322).
#[test]
fn variant_info_has_the_format_of_the_variant() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Unit,
        NewType(u8),
        Tuple(u8, String),
        Struct { a: bool },
    }

    let actual = emit!(MyEnum as Kotlin with VariantInfoProbe).unwrap();
    insta::assert_snapshot!(actual, @"

    sealed interface MyEnum {
        // format: Unit, fields: []
        data object Unit: MyEnum

        // format: NewType, fields: [value]
        data class NewType(
            val value: UByte,
        ) : MyEnum

        // format: Tuple(2), fields: [field0, field1]
        data class Tuple(
            val field0: UByte,
            val field1: String,
        ) : MyEnum

        // format: Struct(1), fields: [a]
        data class Struct(
            val a: Boolean,
        ) : MyEnum
    }
    ");
}
