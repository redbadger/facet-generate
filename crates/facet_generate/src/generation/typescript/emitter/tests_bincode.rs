//! Snapshot tests for the TypeScript emitter — **Bincode encoding**.
//!
//! Mirrors the structure of [`tests`](super::tests) but uses
//! `BincodePlugin` so that every generated type includes hand-written
//! `serialize`/`deserialize` methods using the `Serializer`/`Deserializer`
//! interface pattern.
//!
//! These tests verify the byte-level serialization code that the emitter
//! produces: field ordering, nested `serialize`/`deserialize` calls for
//! user-defined types, collection helpers (`serializeArray`, `deserializeMap`,
//! etc.), option encoding (`serializeOption`/`deserializeOption`), and the
//! `Serializer`/`Deserializer` API surface.

#![allow(clippy::too_many_lines)]
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use crate::{self as fg, generation::bincode::BincodePlugin};
use facet::Facet;

use super::*;
use crate::emit;

#[test]
fn unit_struct_1() {
    #[derive(Facet)]
    struct UnitStruct;

    let actual = emit!(UnitStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class UnitStruct {
        constructor () {
        }

        public serialize(serializer: Serializer): void {
        }

        static deserialize(deserializer: Deserializer): UnitStruct {
            return new UnitStruct();
        }
    }
    ");
}

#[test]
fn unit_struct_2() {
    #[derive(Facet)]
    struct UnitStruct {}

    let actual = emit!(UnitStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class UnitStruct {
        constructor () {
        }

        public serialize(serializer: Serializer): void {
        }

        static deserialize(deserializer: Deserializer): UnitStruct {
            return new UnitStruct();
        }
    }
    ");
}

#[test]
fn newtype_struct() {
    #[derive(Facet)]
    struct NewType(String);

    let actual = emit!(NewType as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class NewType {
        constructor (public value: str) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeStr(this.value);
        }

        static deserialize(deserializer: Deserializer): NewType {
            const value = deserializer.deserializeStr();
            return new NewType(value);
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

    let actual = emit!(Skipped, MyEnum as TypeScript with BincodePlugin).unwrap();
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

    export function serializeMyEnum(value: MyEnum, serializer: Serializer): void {
        switch (value.kind) {
            case "Gone": {
                serializer.serializeVariantIndex(0);
                break;
            }
            case "Kept": {
                serializer.serializeVariantIndex(1);
                serializer.serializeU8(value.value);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeMyEnum(deserializer: Deserializer): MyEnum {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                return { kind: "Gone" };
            }
            case 1: {
                const value = deserializer.deserializeU8();
                return { kind: "Kept", value };
            }
            default: throw new Error("Unknown variant index for MyEnum: " + index);
        }
    }


    export class Skipped {
        constructor () {
        }

        public serialize(serializer: Serializer): void {
        }

        static deserialize(deserializer: Deserializer): Skipped {
            return new Skipped();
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

    let actual = emit!(Skipped, NoFields, MyEnum as TypeScript with BincodePlugin).unwrap();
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

    export function serializeMyEnum(value: MyEnum, serializer: Serializer): void {
        switch (value.kind) {
            case "Kept": {
                serializer.serializeVariantIndex(0);
                serializer.serializeU8(value.value);
                break;
            }
            case "V": {
                serializer.serializeVariantIndex(1);
                break;
            }
            case "T": {
                serializer.serializeVariantIndex(2);
                break;
            }
            case "S": {
                serializer.serializeVariantIndex(3);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeMyEnum(deserializer: Deserializer): MyEnum {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                const value = deserializer.deserializeU8();
                return { kind: "Kept", value };
            }
            case 1: {
                return { kind: "V" };
            }
            case 2: {
                return { kind: "T" };
            }
            case 3: {
                return { kind: "S" };
            }
            default: throw new Error("Unknown variant index for MyEnum: " + index);
        }
    }


    export class NoFields {
        constructor () {
        }

        public serialize(serializer: Serializer): void {
        }

        static deserialize(deserializer: Deserializer): NoFields {
            return new NoFields();
        }
    }


    export class Skipped {
        constructor () {
        }

        public serialize(serializer: Serializer): void {
        }

        static deserialize(deserializer: Deserializer): Skipped {
            return new Skipped();
        }
    }
    "#);
}

/// An enum with every variant skipped, and a struct that holds one (#383).
/// The emitter wrote `export type Vacant =;`, which did not parse
/// (TS1110 "Type expected"). With `never` in its place, `matchVacant` and
/// `serializeVacant` still read `value.kind` of a `never` (TS2339).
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

    let actual = emit!(Vacant, Holder as TypeScript with BincodePlugin).unwrap();
    assert!(actual.contains("export type Vacant = never;\n"), "{actual}");
    assert!(!actual.contains("value.kind"), "{actual}");
}

#[test]
fn tuple_struct() {
    #[derive(Facet)]
    struct TupleStruct(String, i32);

    let actual = emit!(TupleStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class TupleStruct {
        constructor (public field0: str, public field1: int32) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeStr(this.field0);
            serializer.serializeI32(this.field1);
        }

        static deserialize(deserializer: Deserializer): TupleStruct {
            const field0 = deserializer.deserializeStr();
            const field1 = deserializer.deserializeI32();
            return new TupleStruct(field0,field1);
        }
    }
    ");
}

#[test]
fn struct_with_fields_of_primitive_types() {
    #[derive(Facet)]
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

    let actual = emit!(StructWithFields as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class StructWithFields {
        constructor (public unit: unit, public phantom: unit, public bool: bool, public i8: int8, public i16: int16, public i32: int32, public i64: int64, public i128: int128, public u8: uint8, public u16: uint16, public u32: uint32, public u64: uint64, public u128: uint128, public f32: float32, public f64: float64, public char: char, public string: str) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeUnit(this.unit);
            serializer.serializeUnit(this.phantom);
            serializer.serializeBool(this.bool);
            serializer.serializeI8(this.i8);
            serializer.serializeI16(this.i16);
            serializer.serializeI32(this.i32);
            serializer.serializeI64(this.i64);
            serializer.serializeI128(this.i128);
            serializer.serializeU8(this.u8);
            serializer.serializeU16(this.u16);
            serializer.serializeU32(this.u32);
            serializer.serializeU64(this.u64);
            serializer.serializeU128(this.u128);
            serializer.serializeF32(this.f32);
            serializer.serializeF64(this.f64);
            writeChar(this.char, serializer);
            serializer.serializeStr(this.string);
        }

        static deserialize(deserializer: Deserializer): StructWithFields {
            const unit = deserializer.deserializeUnit();
            const phantom = deserializer.deserializeUnit();
            const bool = deserializer.deserializeBool();
            const i8 = deserializer.deserializeI8();
            const i16 = deserializer.deserializeI16();
            const i32 = deserializer.deserializeI32();
            const i64 = deserializer.deserializeI64();
            const i128 = deserializer.deserializeI128();
            const u8 = deserializer.deserializeU8();
            const u16 = deserializer.deserializeU16();
            const u32 = deserializer.deserializeU32();
            const u64 = deserializer.deserializeU64();
            const u128 = deserializer.deserializeU128();
            const f32 = deserializer.deserializeF32();
            const f64 = deserializer.deserializeF64();
            const char = readChar(deserializer);
            const string = deserializer.deserializeStr();
            return new StructWithFields(unit,phantom,bool,i8,i16,i32,i64,i128,u8,u16,u32,u64,u128,f32,f64,char,string);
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

    let actual = emit!(Outer as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class Inner1 {
        constructor (public field1: str) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeStr(this.field1);
        }

        static deserialize(deserializer: Deserializer): Inner1 {
            const field1 = deserializer.deserializeStr();
            return new Inner1(field1);
        }
    }


    export class Inner2 {
        constructor (public value: str) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeStr(this.value);
        }

        static deserialize(deserializer: Deserializer): Inner2 {
            const value = deserializer.deserializeStr();
            return new Inner2(value);
        }
    }


    export class Inner3 {
        constructor (public field0: str, public field1: int32) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeStr(this.field0);
            serializer.serializeI32(this.field1);
        }

        static deserialize(deserializer: Deserializer): Inner3 {
            const field0 = deserializer.deserializeStr();
            const field1 = deserializer.deserializeI32();
            return new Inner3(field0,field1);
        }
    }


    export class Outer {
        constructor (public one: Inner1, public two: Inner2, public three: Inner3) {
        }

        public serialize(serializer: Serializer): void {
            this.one.serialize(serializer);
            this.two.serialize(serializer);
            this.three.serialize(serializer);
        }

        static deserialize(deserializer: Deserializer): Outer {
            const one = Inner1.deserialize(deserializer);
            const two = Inner2.deserialize(deserializer);
            const three = Inner3.deserialize(deserializer);
            return new Outer(one,two,three);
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

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public one: Tuple<[str, int32]>) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeStr(this.one[0]);
            serializer.serializeI32(this.one[1]);
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const field0 = deserializer.deserializeStr();
            const field1 = deserializer.deserializeI32();
            const one = [field0, field1] as [str, int32];
            return new MyStruct(one);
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

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public one: Tuple<[str, int32, uint16]>) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeStr(this.one[0]);
            serializer.serializeI32(this.one[1]);
            serializer.serializeU16(this.one[2]);
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const field0 = deserializer.deserializeStr();
            const field1 = deserializer.deserializeI32();
            const field2 = deserializer.deserializeU16();
            const one = [field0, field1, field2] as [str, int32, uint16];
            return new MyStruct(one);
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

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public one: Tuple<[str, int32, uint16, float32]>) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeStr(this.one[0]);
            serializer.serializeI32(this.one[1]);
            serializer.serializeU16(this.one[2]);
            serializer.serializeF32(this.one[3]);
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const field0 = deserializer.deserializeStr();
            const field1 = deserializer.deserializeI32();
            const field2 = deserializer.deserializeU16();
            const field3 = deserializer.deserializeF32();
            const one = [field0, field1, field2, field3] as [str, int32, uint16, float32];
            return new MyStruct(one);
        }
    }
    ");
}

/// Each tuple's elements get locals of their own, so a nested tuple and a
/// second tuple in the same type don't redeclare `field0` (#211).
#[test]
fn struct_with_a_nested_tuple_and_a_second_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        nested: (u8, (String, bool)),
        second: (u16, u32),
    }

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public nested: Tuple<[uint8, Tuple<[str, bool]>]>, public second: Tuple<[uint16, uint32]>) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeU8(this.nested[0]);
            serializer.serializeStr(this.nested[1][0]);
            serializer.serializeBool(this.nested[1][1]);
            serializer.serializeU16(this.second[0]);
            serializer.serializeU32(this.second[1]);
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const field0 = deserializer.deserializeU8();
            const field2 = deserializer.deserializeStr();
            const field3 = deserializer.deserializeBool();
            const field1 = [field2, field3] as [str, bool];
            const nested = [field0, field1] as [uint8, Tuple<[str, bool]>];
            const field4 = deserializer.deserializeU16();
            const field5 = deserializer.deserializeU32();
            const second = [field4, field5] as [uint16, uint32];
            return new MyStruct(nested,second);
        }
    }
    ");
}

/// A field named like a tuple element's local keeps its name, and the
/// element takes the next one free (#211).
#[test]
fn struct_with_a_tuple_beside_a_field_named_field0() {
    #[derive(Facet)]
    struct MyStruct {
        pair: (u8, u16),
        field0: bool,
    }

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public pair: Tuple<[uint8, uint16]>, public field0: bool) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeU8(this.pair[0]);
            serializer.serializeU16(this.pair[1]);
            serializer.serializeBool(this.field0);
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const field1 = deserializer.deserializeU8();
            const field2 = deserializer.deserializeU16();
            const pair = [field1, field2] as [uint8, uint16];
            const field0 = deserializer.deserializeBool();
            return new MyStruct(pair,field0);
        }
    }
    ");
}

/// A map's key and value are read in one callback, so a tuple key and a
/// tuple value take different locals (#211).
#[test]
fn struct_with_a_map_from_tuple_to_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        map: BTreeMap<(u8, u16), (String, bool)>,
    }

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public map: Map<Tuple<[uint8, uint16]>,Tuple<[str, bool]>>) {
        }

        public serialize(serializer: Serializer): void {
            serializeMap(this.map, serializer, (key, value, serializer) => {
                serializer.serializeU8(key[0]);
                serializer.serializeU16(key[1]);
                serializer.serializeStr(value[0]);
                serializer.serializeBool(value[1]);
            });
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const map = deserializeMap(deserializer, (deserializer) => {
                const field0 = deserializer.deserializeU8();
                const field1 = deserializer.deserializeU16();
                const key = [field0, field1] as [uint8, uint16];
                const field2 = deserializer.deserializeStr();
                const field3 = deserializer.deserializeBool();
                const value = [field2, field3] as [str, bool];
                return [key, value];
            });
            return new MyStruct(map);
        }
    }
    ");
}

/// A tuple variant's own `field0`, `field1` stay its property names, and a
/// tuple inside one takes the locals after them (#211).
#[test]
fn enum_with_a_tuple_variant_holding_a_tuple() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Pair((u8, bool), u16),
    }

    let actual = emit!(MyEnum as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type MyEnum =
        | { kind: "Pair"; field0: Tuple<[uint8, bool]>; field1: uint16 };

    export const myEnumPair = (field0: Tuple<[uint8, bool]>, field1: uint16): MyEnum => ({ kind: "Pair", field0, field1 });

    export function matchMyEnum<R>(value: MyEnum, cases: {
        Pair: (v: Extract<MyEnum, { kind: "Pair" }>) => R;
    }): R {
        return cases[value.kind as MyEnum["kind"]](value as never);
    }

    export function serializeMyEnum(value: MyEnum, serializer: Serializer): void {
        switch (value.kind) {
            case "Pair": {
                serializer.serializeVariantIndex(0);
                serializer.serializeU8(value.field0[0]);
                serializer.serializeBool(value.field0[1]);
                serializer.serializeU16(value.field1);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeMyEnum(deserializer: Deserializer): MyEnum {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                const field2 = deserializer.deserializeU8();
                const field3 = deserializer.deserializeBool();
                const field0 = [field2, field3] as [uint8, bool];
                const field1 = deserializer.deserializeU16();
                return { kind: "Pair", field0, field1 };
            }
            default: throw new Error("Unknown variant index for MyEnum: " + index);
        }
    }
    "#);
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

    let actual = emit!(EnumWithUnitVariants as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type EnumWithUnitVariants =
        | { kind: "Variant1" }
        | { kind: "Variant2" }
        | { kind: "Variant3" };

    export const enumWithUnitVariantsVariant1 = (): EnumWithUnitVariants => ({ kind: "Variant1" });

    export const enumWithUnitVariantsVariant2 = (): EnumWithUnitVariants => ({ kind: "Variant2" });

    export const enumWithUnitVariantsVariant3 = (): EnumWithUnitVariants => ({ kind: "Variant3" });

    export function matchEnumWithUnitVariants<R>(value: EnumWithUnitVariants, cases: {
        Variant1: (v: Extract<EnumWithUnitVariants, { kind: "Variant1" }>) => R;
        Variant2: (v: Extract<EnumWithUnitVariants, { kind: "Variant2" }>) => R;
        Variant3: (v: Extract<EnumWithUnitVariants, { kind: "Variant3" }>) => R;
    }): R {
        return cases[value.kind as EnumWithUnitVariants["kind"]](value as never);
    }

    export function serializeEnumWithUnitVariants(value: EnumWithUnitVariants, serializer: Serializer): void {
        switch (value.kind) {
            case "Variant1": {
                serializer.serializeVariantIndex(0);
                break;
            }
            case "Variant2": {
                serializer.serializeVariantIndex(1);
                break;
            }
            case "Variant3": {
                serializer.serializeVariantIndex(2);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeEnumWithUnitVariants(deserializer: Deserializer): EnumWithUnitVariants {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                return { kind: "Variant1" };
            }
            case 1: {
                return { kind: "Variant2" };
            }
            case 2: {
                return { kind: "Variant3" };
            }
            default: throw new Error("Unknown variant index for EnumWithUnitVariants: " + index);
        }
    }
    "#);
}

#[test]
fn enum_with_unit_struct_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        // TypeScript has the same emitted shape for unit and unit-struct variants.
        Variant1 {},
    }

    let actual = emit!(MyEnum as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type MyEnum =
        | { kind: "Variant1" };

    export const myEnumVariant1 = (): MyEnum => ({ kind: "Variant1" });

    export function matchMyEnum<R>(value: MyEnum, cases: {
        Variant1: (v: Extract<MyEnum, { kind: "Variant1" }>) => R;
    }): R {
        return cases[value.kind as MyEnum["kind"]](value as never);
    }

    export function serializeMyEnum(value: MyEnum, serializer: Serializer): void {
        switch (value.kind) {
            case "Variant1": {
                serializer.serializeVariantIndex(0);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeMyEnum(deserializer: Deserializer): MyEnum {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                return { kind: "Variant1" };
            }
            default: throw new Error("Unknown variant index for MyEnum: " + index);
        }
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

    let actual = emit!(MyEnum as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type MyEnum =
        | { kind: "Variant1"; value: str };

    export const myEnumVariant1 = (value: str): MyEnum => ({ kind: "Variant1", value });

    export function matchMyEnum<R>(value: MyEnum, cases: {
        Variant1: (v: Extract<MyEnum, { kind: "Variant1" }>) => R;
    }): R {
        return cases[value.kind as MyEnum["kind"]](value as never);
    }

    export function serializeMyEnum(value: MyEnum, serializer: Serializer): void {
        switch (value.kind) {
            case "Variant1": {
                serializer.serializeVariantIndex(0);
                serializer.serializeStr(value.value);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeMyEnum(deserializer: Deserializer): MyEnum {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                const value = deserializer.deserializeStr();
                return { kind: "Variant1", value };
            }
            default: throw new Error("Unknown variant index for MyEnum: " + index);
        }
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

    let actual = emit!(MyEnum as TypeScript with BincodePlugin).unwrap();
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

    export function serializeMyEnum(value: MyEnum, serializer: Serializer): void {
        switch (value.kind) {
            case "Variant1": {
                serializer.serializeVariantIndex(0);
                serializer.serializeStr(value.value);
                break;
            }
            case "Variant2": {
                serializer.serializeVariantIndex(1);
                serializer.serializeI32(value.value);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeMyEnum(deserializer: Deserializer): MyEnum {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                const value = deserializer.deserializeStr();
                return { kind: "Variant1", value };
            }
            case 1: {
                const value = deserializer.deserializeI32();
                return { kind: "Variant2", value };
            }
            default: throw new Error("Unknown variant index for MyEnum: " + index);
        }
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

    let actual = emit!(MyEnum as TypeScript with BincodePlugin).unwrap();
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

    export function serializeMyEnum(value: MyEnum, serializer: Serializer): void {
        switch (value.kind) {
            case "Variant1": {
                serializer.serializeVariantIndex(0);
                serializer.serializeStr(value.field0);
                serializer.serializeI32(value.field1);
                break;
            }
            case "Variant2": {
                serializer.serializeVariantIndex(1);
                serializer.serializeBool(value.field0);
                serializer.serializeF64(value.field1);
                serializer.serializeU8(value.field2);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeMyEnum(deserializer: Deserializer): MyEnum {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                const field0 = deserializer.deserializeStr();
                const field1 = deserializer.deserializeI32();
                return { kind: "Variant1", field0, field1 };
            }
            case 1: {
                const field0 = deserializer.deserializeBool();
                const field1 = deserializer.deserializeF64();
                const field2 = deserializer.deserializeU8();
                return { kind: "Variant2", field0, field1, field2 };
            }
            default: throw new Error("Unknown variant index for MyEnum: " + index);
        }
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

    let actual = emit!(MyEnum as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type MyEnum =
        | { kind: "Variant1"; field1: str; field2: int32 };

    export const myEnumVariant1 = (field1: str, field2: int32): MyEnum => ({ kind: "Variant1", field1, field2 });

    export function matchMyEnum<R>(value: MyEnum, cases: {
        Variant1: (v: Extract<MyEnum, { kind: "Variant1" }>) => R;
    }): R {
        return cases[value.kind as MyEnum["kind"]](value as never);
    }

    export function serializeMyEnum(value: MyEnum, serializer: Serializer): void {
        switch (value.kind) {
            case "Variant1": {
                serializer.serializeVariantIndex(0);
                serializer.serializeStr(value.field1);
                serializer.serializeI32(value.field2);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeMyEnum(deserializer: Deserializer): MyEnum {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                const field1 = deserializer.deserializeStr();
                const field2 = deserializer.deserializeI32();
                return { kind: "Variant1", field1, field2 };
            }
            default: throw new Error("Unknown variant index for MyEnum: " + index);
        }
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

    let actual = emit!(MyEnum as TypeScript with BincodePlugin).unwrap();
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

    export function serializeMyEnum(value: MyEnum, serializer: Serializer): void {
        switch (value.kind) {
            case "Unit": {
                serializer.serializeVariantIndex(0);
                break;
            }
            case "NewType": {
                serializer.serializeVariantIndex(1);
                serializer.serializeStr(value.value);
                break;
            }
            case "Tuple": {
                serializer.serializeVariantIndex(2);
                serializer.serializeStr(value.field0);
                serializer.serializeI32(value.field1);
                break;
            }
            case "Struct": {
                serializer.serializeVariantIndex(3);
                serializer.serializeBool(value.field);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeMyEnum(deserializer: Deserializer): MyEnum {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                return { kind: "Unit" };
            }
            case 1: {
                const value = deserializer.deserializeStr();
                return { kind: "NewType", value };
            }
            case 2: {
                const field0 = deserializer.deserializeStr();
                const field1 = deserializer.deserializeI32();
                return { kind: "Tuple", field0, field1 };
            }
            case 3: {
                const field = deserializer.deserializeBool();
                return { kind: "Struct", field };
            }
            default: throw new Error("Unknown variant index for MyEnum: " + index);
        }
    }
    "#);
}

#[test]
fn struct_with_vec_field_1() {
    #[derive(Facet)]
    struct MyStruct {
        items: Vec<String>,
        numbers: Vec<i32>,
        nested_items: Vec<Vec<String>>,
    }

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public items: Seq<str>, public numbers: Seq<int32>, public nested_items: Seq<Seq<str>>) {
        }

        public serialize(serializer: Serializer): void {
            serializeArray(this.items, serializer, (item, serializer) => {
                serializer.serializeStr(item);
            });
            serializeArray(this.numbers, serializer, (item, serializer) => {
                serializer.serializeI32(item);
            });
            serializeArray(this.nested_items, serializer, (item, serializer) => {
                serializeArray(item, serializer, (item, serializer) => {
                    serializer.serializeStr(item);
                });
            });
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const items = deserializeArray(deserializer, (deserializer) => {
                return deserializer.deserializeStr();
            });
            const numbers = deserializeArray(deserializer, (deserializer) => {
                return deserializer.deserializeI32();
            });
            const nested_items = deserializeArray(deserializer, (deserializer) => {
                return deserializeArray(deserializer, (deserializer) => {
                    return deserializer.deserializeStr();
                });
            });
            return new MyStruct(items,numbers,nested_items);
        }
    }
    ");
}

#[test]
fn struct_with_vec_field_2() {
    #[derive(Facet)]
    pub struct Child {
        name: String,
    }

    #[derive(Facet)]
    pub struct Parent {
        children: Vec<Vec<Child>>,
    }

    let actual = emit!(Parent as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class Child {
        constructor (public name: str) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeStr(this.name);
        }

        static deserialize(deserializer: Deserializer): Child {
            const name = deserializer.deserializeStr();
            return new Child(name);
        }
    }


    export class Parent {
        constructor (public children: Seq<Seq<Child>>) {
        }

        public serialize(serializer: Serializer): void {
            serializeArray(this.children, serializer, (item, serializer) => {
                serializeArray(item, serializer, (item, serializer) => {
                    item.serialize(serializer);
                });
            });
        }

        static deserialize(deserializer: Deserializer): Parent {
            const children = deserializeArray(deserializer, (deserializer) => {
                return deserializeArray(deserializer, (deserializer) => {
                    return Child.deserialize(deserializer);
                });
            });
            return new Parent(children);
        }
    }
    ");
}

#[test]
fn struct_with_option_field() {
    #[derive(Facet)]
    #[allow(clippy::struct_field_names, clippy::option_option)]
    struct MyStruct {
        simple: Option<String>,
        nested: Option<Option<i32>>,
        list: Option<Vec<bool>>,
        list_of_options: Vec<Option<bool>>,
    }

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public simple: Optional<str>, public nested: Optional<Optional<int32>>, public list: Optional<Seq<bool>>, public list_of_options: Seq<Optional<bool>>) {
        }

        public serialize(serializer: Serializer): void {
            serializeOption(this.simple, serializer, (value, serializer) => {
                serializer.serializeStr(value);
            });
            serializeOption(this.nested, serializer, (value, serializer) => {
                serializeOption(value, serializer, (value, serializer) => {
                    serializer.serializeI32(value);
                });
            });
            serializeOption(this.list, serializer, (value, serializer) => {
                serializeArray(value, serializer, (item, serializer) => {
                    serializer.serializeBool(item);
                });
            });
            serializeArray(this.list_of_options, serializer, (item, serializer) => {
                serializeOption(item, serializer, (value, serializer) => {
                    serializer.serializeBool(value);
                });
            });
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const simple = deserializeOption(deserializer, (deserializer) => {
                return deserializer.deserializeStr();
            });
            const nested = deserializeOption(deserializer, (deserializer) => {
                return deserializeOption(deserializer, (deserializer) => {
                    return deserializer.deserializeI32();
                });
            });
            const list = deserializeOption(deserializer, (deserializer) => {
                return deserializeArray(deserializer, (deserializer) => {
                    return deserializer.deserializeBool();
                });
            });
            const list_of_options = deserializeArray(deserializer, (deserializer) => {
                return deserializeOption(deserializer, (deserializer) => {
                    return deserializer.deserializeBool();
                });
            });
            return new MyStruct(simple,nested,list,list_of_options);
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

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public string_to_int: Map<str,int32>, public int_to_bool: Map<int32,bool>) {
        }

        public serialize(serializer: Serializer): void {
            serializeMap(this.string_to_int, serializer, (key, value, serializer) => {
                serializer.serializeStr(key);
                serializer.serializeI32(value);
            });
            serializeMap(this.int_to_bool, serializer, (key, value, serializer) => {
                serializer.serializeI32(key);
                serializer.serializeBool(value);
            });
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const string_to_int = deserializeMap(deserializer, (deserializer) => {
                const key = deserializer.deserializeStr();
                const value = deserializer.deserializeI32();
                return [key, value];
            });
            const int_to_bool = deserializeMap(deserializer, (deserializer) => {
                const key = deserializer.deserializeI32();
                const value = deserializer.deserializeBool();
                return [key, value];
            });
            return new MyStruct(string_to_int,int_to_bool);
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

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public optional_list: Optional<Seq<str>>, public list_of_optionals: Seq<Optional<int32>>, public map_to_list: Map<str,Seq<bool>>, public optional_map: Optional<Map<str,int32>>, public complex: Seq<Optional<Map<str,Seq<bool>>>>) {
        }

        public serialize(serializer: Serializer): void {
            serializeOption(this.optional_list, serializer, (value, serializer) => {
                serializeArray(value, serializer, (item, serializer) => {
                    serializer.serializeStr(item);
                });
            });
            serializeArray(this.list_of_optionals, serializer, (item, serializer) => {
                serializeOption(item, serializer, (value, serializer) => {
                    serializer.serializeI32(value);
                });
            });
            serializeMap(this.map_to_list, serializer, (key, value, serializer) => {
                serializer.serializeStr(key);
                serializeArray(value, serializer, (item, serializer) => {
                    serializer.serializeBool(item);
                });
            });
            serializeOption(this.optional_map, serializer, (value, serializer) => {
                serializeMap(value, serializer, (key, value, serializer) => {
                    serializer.serializeStr(key);
                    serializer.serializeI32(value);
                });
            });
            serializeArray(this.complex, serializer, (item, serializer) => {
                serializeOption(item, serializer, (value, serializer) => {
                    serializeMap(value, serializer, (key, value, serializer) => {
                        serializer.serializeStr(key);
                        serializeArray(value, serializer, (item, serializer) => {
                            serializer.serializeBool(item);
                        });
                    });
                });
            });
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const optional_list = deserializeOption(deserializer, (deserializer) => {
                return deserializeArray(deserializer, (deserializer) => {
                    return deserializer.deserializeStr();
                });
            });
            const list_of_optionals = deserializeArray(deserializer, (deserializer) => {
                return deserializeOption(deserializer, (deserializer) => {
                    return deserializer.deserializeI32();
                });
            });
            const map_to_list = deserializeMap(deserializer, (deserializer) => {
                const key = deserializer.deserializeStr();
                const value = deserializeArray(deserializer, (deserializer) => {
                    return deserializer.deserializeBool();
                });
                return [key, value];
            });
            const optional_map = deserializeOption(deserializer, (deserializer) => {
                return deserializeMap(deserializer, (deserializer) => {
                    const key = deserializer.deserializeStr();
                    const value = deserializer.deserializeI32();
                    return [key, value];
                });
            });
            const complex = deserializeArray(deserializer, (deserializer) => {
                return deserializeOption(deserializer, (deserializer) => {
                    return deserializeMap(deserializer, (deserializer) => {
                        const key = deserializer.deserializeStr();
                        const value = deserializeArray(deserializer, (deserializer) => {
                            return deserializer.deserializeBool();
                        });
                        return [key, value];
                    });
                });
            });
            return new MyStruct(optional_list,list_of_optionals,map_to_list,optional_map,complex);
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

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public fixed_array: ListTuple<[int32]>, public byte_array: ListTuple<[uint8]>, public string_array: ListTuple<[str]>) {
        }

        public serialize(serializer: Serializer): void {
            serializeTupleArray(this.fixed_array, serializer, (item, serializer) => {
                serializer.serializeI32(item[0]);
            });
            serializeTupleArray(this.byte_array, serializer, (item, serializer) => {
                serializer.serializeU8(item[0]);
            });
            serializeTupleArray(this.string_array, serializer, (item, serializer) => {
                serializer.serializeStr(item[0]);
            });
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const fixed_array = deserializeTupleArray(deserializer, 5, (deserializer) => {
                const item = deserializer.deserializeI32();
                return [item] as [int32];
            });
            const byte_array = deserializeTupleArray(deserializer, 32, (deserializer) => {
                const item = deserializer.deserializeU8();
                return [item] as [uint8];
            });
            const string_array = deserializeTupleArray(deserializer, 3, (deserializer) => {
                const item = deserializer.deserializeStr();
                return [item] as [str];
            });
            return new MyStruct(fixed_array,byte_array,string_array);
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

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public string_to_int: Map<str,int32>, public int_to_bool: Map<int32,bool>) {
        }

        public serialize(serializer: Serializer): void {
            serializeMap(this.string_to_int, serializer, (key, value, serializer) => {
                serializer.serializeStr(key);
                serializer.serializeI32(value);
            });
            serializeMap(this.int_to_bool, serializer, (key, value, serializer) => {
                serializer.serializeI32(key);
                serializer.serializeBool(value);
            });
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const string_to_int = deserializeMap(deserializer, (deserializer) => {
                const key = deserializer.deserializeStr();
                const value = deserializer.deserializeI32();
                return [key, value];
            });
            const int_to_bool = deserializeMap(deserializer, (deserializer) => {
                const key = deserializer.deserializeI32();
                const value = deserializer.deserializeBool();
                return [key, value];
            });
            return new MyStruct(string_to_int,int_to_bool);
        }
    }
    ");
}

#[test]
fn struct_with_nested_map_field() {
    #[derive(Facet)]
    struct MyStruct {
        map_to_list: HashMap<String, Vec<i32>>,
        list_to_map: Vec<HashMap<i32, String>>,
    }

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public map_to_list: Map<str,Seq<int32>>, public list_to_map: Seq<Map<int32,str>>) {
        }

        public serialize(serializer: Serializer): void {
            serializeMap(this.map_to_list, serializer, (key, value, serializer) => {
                serializer.serializeStr(key);
                serializeArray(value, serializer, (item, serializer) => {
                    serializer.serializeI32(item);
                });
            });
            serializeArray(this.list_to_map, serializer, (item, serializer) => {
                serializeMap(item, serializer, (key, value, serializer) => {
                    serializer.serializeI32(key);
                    serializer.serializeStr(value);
                });
            });
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const map_to_list = deserializeMap(deserializer, (deserializer) => {
                const key = deserializer.deserializeStr();
                const value = deserializeArray(deserializer, (deserializer) => {
                    return deserializer.deserializeI32();
                });
                return [key, value];
            });
            const list_to_map = deserializeArray(deserializer, (deserializer) => {
                return deserializeMap(deserializer, (deserializer) => {
                    const key = deserializer.deserializeI32();
                    const value = deserializer.deserializeStr();
                    return [key, value];
                });
            });
            return new MyStruct(map_to_list,list_to_map);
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

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public string_set: Seq<str>, public int_set: Seq<int32>) {
        }

        public serialize(serializer: Serializer): void {
            serializeSet(this.string_set, serializer, (item, serializer) => {
                serializer.serializeStr(item);
            });
            serializeSet(this.int_set, serializer, (item, serializer) => {
                serializer.serializeI32(item);
            });
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const string_set = deserializeSet(deserializer, (deserializer) => {
                return deserializer.deserializeStr();
            });
            const int_set = deserializeSet(deserializer, (deserializer) => {
                return deserializer.deserializeI32();
            });
            return new MyStruct(string_set,int_set);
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

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public string_set: Seq<str>, public int_set: Seq<int32>) {
        }

        public serialize(serializer: Serializer): void {
            serializeSet(this.string_set, serializer, (item, serializer) => {
                serializer.serializeStr(item);
            });
            serializeSet(this.int_set, serializer, (item, serializer) => {
                serializer.serializeI32(item);
            });
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const string_set = deserializeSet(deserializer, (deserializer) => {
                return deserializer.deserializeStr();
            });
            const int_set = deserializeSet(deserializer, (deserializer) => {
                return deserializer.deserializeI32();
            });
            return new MyStruct(string_set,int_set);
        }
    }
    ");
}

#[test]
fn struct_with_nested_set_field() {
    #[derive(Facet)]
    struct MyStruct {
        vec_of_sets: Vec<HashSet<String>>,
        set_of_ints: HashSet<i32>,
    }

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public vec_of_sets: Seq<Seq<str>>, public set_of_ints: Seq<int32>) {
        }

        public serialize(serializer: Serializer): void {
            serializeArray(this.vec_of_sets, serializer, (item, serializer) => {
                serializeSet(item, serializer, (item, serializer) => {
                    serializer.serializeStr(item);
                });
            });
            serializeSet(this.set_of_ints, serializer, (item, serializer) => {
                serializer.serializeI32(item);
            });
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const vec_of_sets = deserializeArray(deserializer, (deserializer) => {
                return deserializeSet(deserializer, (deserializer) => {
                    return deserializer.deserializeStr();
                });
            });
            const set_of_ints = deserializeSet(deserializer, (deserializer) => {
                return deserializer.deserializeI32();
            });
            return new MyStruct(vec_of_sets,set_of_ints);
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

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public boxed_string: str, public boxed_int: int32) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeStr(this.boxed_string);
            serializer.serializeI32(this.boxed_int);
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const boxed_string = deserializer.deserializeStr();
            const boxed_int = deserializer.deserializeI32();
            return new MyStruct(boxed_string,boxed_int);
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

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public rc_string: str, public rc_int: int32) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeStr(this.rc_string);
            serializer.serializeI32(this.rc_int);
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const rc_string = deserializer.deserializeStr();
            const rc_int = deserializer.deserializeI32();
            return new MyStruct(rc_string,rc_int);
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

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public arc_string: str, public arc_int: int32) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeStr(this.arc_string);
            serializer.serializeI32(this.arc_int);
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const arc_string = deserializer.deserializeStr();
            const arc_int = deserializer.deserializeI32();
            return new MyStruct(arc_string,arc_int);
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

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public vec_of_sets: Seq<Seq<str>>, public optional_btree: Optional<Map<str,int32>>, public boxed_vec: Seq<str>, public arc_option: Optional<str>, public array_of_boxes: ListTuple<[int32]>) {
        }

        public serialize(serializer: Serializer): void {
            serializeArray(this.vec_of_sets, serializer, (item, serializer) => {
                serializeSet(item, serializer, (item, serializer) => {
                    serializer.serializeStr(item);
                });
            });
            serializeOption(this.optional_btree, serializer, (value, serializer) => {
                serializeMap(value, serializer, (key, value, serializer) => {
                    serializer.serializeStr(key);
                    serializer.serializeI32(value);
                });
            });
            serializeArray(this.boxed_vec, serializer, (item, serializer) => {
                serializer.serializeStr(item);
            });
            serializeOption(this.arc_option, serializer, (value, serializer) => {
                serializer.serializeStr(value);
            });
            serializeTupleArray(this.array_of_boxes, serializer, (item, serializer) => {
                serializer.serializeI32(item[0]);
            });
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const vec_of_sets = deserializeArray(deserializer, (deserializer) => {
                return deserializeSet(deserializer, (deserializer) => {
                    return deserializer.deserializeStr();
                });
            });
            const optional_btree = deserializeOption(deserializer, (deserializer) => {
                return deserializeMap(deserializer, (deserializer) => {
                    const key = deserializer.deserializeStr();
                    const value = deserializer.deserializeI32();
                    return [key, value];
                });
            });
            const boxed_vec = deserializeArray(deserializer, (deserializer) => {
                return deserializer.deserializeStr();
            });
            const arc_option = deserializeOption(deserializer, (deserializer) => {
                return deserializer.deserializeStr();
            });
            const array_of_boxes = deserializeTupleArray(deserializer, 3, (deserializer) => {
                const item = deserializer.deserializeI32();
                return [item] as [int32];
            });
            return new MyStruct(vec_of_sets,optional_btree,boxed_vec,arc_option,array_of_boxes);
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

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public data: bytes, public name: str, public header: bytes) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeBytes(this.data);
            serializer.serializeStr(this.name);
            serializer.serializeBytes(this.header);
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const data = deserializer.deserializeBytes();
            const name = deserializer.deserializeStr();
            const header = deserializer.deserializeBytes();
            return new MyStruct(data,name,header);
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

    let actual = emit!(MyStruct as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class MyStruct {
        constructor (public data: bytes, public name: str, public header: bytes, public optional_bytes: Optional<Seq<uint8>>) {
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeBytes(this.data);
            serializer.serializeStr(this.name);
            serializer.serializeBytes(this.header);
            serializeOption(this.optional_bytes, serializer, (value, serializer) => {
                serializeArray(value, serializer, (item, serializer) => {
                    serializer.serializeU8(item);
                });
            });
        }

        static deserialize(deserializer: Deserializer): MyStruct {
            const data = deserializer.deserializeBytes();
            const name = deserializer.deserializeStr();
            const header = deserializer.deserializeBytes();
            const optional_bytes = deserializeOption(deserializer, (deserializer) => {
                return deserializeArray(deserializer, (deserializer) => {
                    return deserializer.deserializeU8();
                });
            });
            return new MyStruct(data,name,header,optional_bytes);
        }
    }
    ");
}

#[test]
fn keyword_fields_struct() {
    #[derive(Facet)]
    #[allow(clippy::struct_excessive_bools)]
    struct KeywordFields {
        r#default: String,
        r#in: i32,
        object: bool,
        import: bool,
    }

    let actual = emit!(KeywordFields as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @"


    export class KeywordFields {
        public default: str;
        public in: int32;
        public object: bool;
        public import: bool;

        constructor (default_: str, in_: int32, object: bool, import_: bool) {
            this.default = default_;
            this.in = in_;
            this.object = object;
            this.import = import_;
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeStr(this.default);
            serializer.serializeI32(this.in);
            serializer.serializeBool(this.object);
            serializer.serializeBool(this.import);
        }

        static deserialize(deserializer: Deserializer): KeywordFields {
            const default_ = deserializer.deserializeStr();
            const in_ = deserializer.deserializeI32();
            const object = deserializer.deserializeBool();
            const import_ = deserializer.deserializeBool();
            return new KeywordFields(default_,in_,object,import_);
        }
    }
    ");
}

#[test]
fn keyword_enum() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum KeywordEnum {
        Default,
        Switch(String),
        Where { r#in: i32, r#default: String },
    }

    let actual = emit!(KeywordEnum as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type KeywordEnum =
        | { kind: "Default" }
        | { kind: "Switch"; value: str }
        | { kind: "Where"; in: int32; default: str };

    export const keywordEnumDefault = (): KeywordEnum => ({ kind: "Default" });

    export const keywordEnumSwitch = (value: str): KeywordEnum => ({ kind: "Switch", value });

    export const keywordEnumWhere = (in_: int32, default_: str): KeywordEnum => ({ kind: "Where", in: in_, default: default_ });

    export function matchKeywordEnum<R>(value: KeywordEnum, cases: {
        Default: (v: Extract<KeywordEnum, { kind: "Default" }>) => R;
        Switch: (v: Extract<KeywordEnum, { kind: "Switch" }>) => R;
        Where: (v: Extract<KeywordEnum, { kind: "Where" }>) => R;
    }): R {
        return cases[value.kind as KeywordEnum["kind"]](value as never);
    }

    export function serializeKeywordEnum(value: KeywordEnum, serializer: Serializer): void {
        switch (value.kind) {
            case "Default": {
                serializer.serializeVariantIndex(0);
                break;
            }
            case "Switch": {
                serializer.serializeVariantIndex(1);
                serializer.serializeStr(value.value);
                break;
            }
            case "Where": {
                serializer.serializeVariantIndex(2);
                serializer.serializeI32(value.in);
                serializer.serializeStr(value.default);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeKeywordEnum(deserializer: Deserializer): KeywordEnum {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                return { kind: "Default" };
            }
            case 1: {
                const value = deserializer.deserializeStr();
                return { kind: "Switch", value };
            }
            case 2: {
                const in_ = deserializer.deserializeI32();
                const default_ = deserializer.deserializeStr();
                return { kind: "Where", in: in_, default: default_ };
            }
            default: throw new Error("Unknown variant index for KeywordEnum: " + index);
        }
    }
    "#);
}

/// A field whose wire name isn't an identifier is read and written as
/// `this["with-dash"]`, on a struct and on a struct variant, externally or
/// adjacently tagged (#197).
#[test]
fn non_identifier_field_names() {
    #[derive(Facet)]
    struct Renamed {
        plain: u8,
        #[facet(rename = "with-dash")]
        dashed: u8,
        r#default: bool,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Choice {
        Other {
            #[facet(rename = "with-dash")]
            dashed: u8,
            r#default: bool,
        },
    }

    #[derive(Facet)]
    #[facet(tag = "type", content = "content")]
    #[repr(C)]
    #[allow(unused)]
    enum Adjacent {
        Other {
            #[facet(rename = "with-dash")]
            dashed: u8,
        },
    }

    let actual = emit!(Renamed, Choice, Adjacent as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type Adjacent =
        | { type: "Other"; content: { "with-dash": uint8; } };

    export const adjacentOther = (with_dash: uint8): Adjacent => ({ type: "Other", content: { "with-dash": with_dash } });

    export function matchAdjacent<R>(value: Adjacent, cases: {
        Other: (v: Extract<Adjacent, { type: "Other" }>) => R;
    }): R {
        return cases[value.type as Adjacent["type"]](value as never);
    }

    export function serializeAdjacent(value: Adjacent, serializer: Serializer): void {
        switch (value.type) {
            case "Other": {
                serializer.serializeVariantIndex(0);
                serializer.serializeU8(value.content["with-dash"]);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).type);
        }
    }

    export function deserializeAdjacent(deserializer: Deserializer): Adjacent {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                const with_dash = deserializer.deserializeU8();
                return { type: "Other", content: { "with-dash": with_dash } };
            }
            default: throw new Error("Unknown variant index for Adjacent: " + index);
        }
    }


    export type Choice =
        | { kind: "Other"; "with-dash": uint8; default: bool };

    export const choiceOther = (with_dash: uint8, default_: bool): Choice => ({ kind: "Other", "with-dash": with_dash, default: default_ });

    export function matchChoice<R>(value: Choice, cases: {
        Other: (v: Extract<Choice, { kind: "Other" }>) => R;
    }): R {
        return cases[value.kind as Choice["kind"]](value as never);
    }

    export function serializeChoice(value: Choice, serializer: Serializer): void {
        switch (value.kind) {
            case "Other": {
                serializer.serializeVariantIndex(0);
                serializer.serializeU8(value["with-dash"]);
                serializer.serializeBool(value.default);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeChoice(deserializer: Deserializer): Choice {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                const with_dash = deserializer.deserializeU8();
                const default_ = deserializer.deserializeBool();
                return { kind: "Other", "with-dash": with_dash, default: default_ };
            }
            default: throw new Error("Unknown variant index for Choice: " + index);
        }
    }


    export class Renamed {
        public plain: uint8;
        public "with-dash": uint8;
        public default: bool;

        constructor (plain: uint8, with_dash: uint8, default_: bool) {
            this.plain = plain;
            this["with-dash"] = with_dash;
            this.default = default_;
        }

        public serialize(serializer: Serializer): void {
            serializer.serializeU8(this.plain);
            serializer.serializeU8(this["with-dash"]);
            serializer.serializeBool(this.default);
        }

        static deserialize(deserializer: Deserializer): Renamed {
            const plain = deserializer.deserializeU8();
            const with_dash = deserializer.deserializeU8();
            const default_ = deserializer.deserializeBool();
            return new Renamed(plain,with_dash,default_);
        }
    }
    "#);
}

/// The module for `[T; N]` in every nested position, with Bincode (#190).
#[test]
fn fixed_size_arrays_module() {
    insta::assert_snapshot!(super::tests::grid_module(vec![Arc::new(BincodePlugin)]), @r#"
    import type { Serializer, Deserializer } from "./serde";
    type bool = boolean;
    type int32 = number;
    type ListTuple<T extends any[]> = T[];
    type Optional<T> = T | null;
    type Seq<T> = T[];
    type str = string;
    type uint16 = number;
    type uint8 = number;

    function serializeArray<T>(
        value: T[],
        serializer: Serializer,
        serializeElement: (item: T, serializer: Serializer) => void,
    ): void {
        serializer.serializeLen(value.length);
        value.forEach((item) => {
            serializeElement(item, serializer);
        });
    }

    function deserializeArray<T>(
        deserializer: Deserializer,
        deserializeElement: (deserializer: Deserializer) => T,
    ): T[] {
        const length = deserializer.deserializeLen();
        const list: T[] = [];
        for (let i = 0; i < length; i++) {
            list.push(deserializeElement(deserializer));
        }
        return list;
    }

    function serializeMap<K, V>(
        value: Map<K, V>,
        serializer: Serializer,
        serializeEntry: (key: K, value: V, serializer: Serializer) => void,
    ): void {
        serializer.serializeLen(value.size);
        const offsets: number[] = [];
        for (const [k, v] of value.entries()) {
            offsets.push(serializer.getBufferOffset());
            serializeEntry(k, v, serializer);
        }
        serializer.sortMapEntries(offsets);
    }

    function deserializeMap<K, V>(
        deserializer: Deserializer,
        deserializeEntry: (deserializer: Deserializer) => [K, V],
    ): Map<K, V> {
        const length = deserializer.deserializeLen();
        const obj = new Map<K, V>();
        for (let i = 0; i < length; i++) {
            const [key, value] = deserializeEntry(deserializer);
            obj.set(key, value);
        }
        return obj;
    }

    function serializeOption<T>(
        value: T | null,
        serializer: Serializer,
        serializeElement: (value: T, serializer: Serializer) => void,
    ): void {
        if (value !== null) {
            serializer.serializeOptionTag(true);
            serializeElement(value, serializer);
        } else {
            serializer.serializeOptionTag(false);
        }
    }

    function deserializeOption<T>(
        deserializer: Deserializer,
        deserializeElement: (deserializer: Deserializer) => T,
    ): T | null {
        const tag = deserializer.deserializeOptionTag();
        if (!tag) {
            return null;
        } else {
            return deserializeElement(deserializer);
        }
    }

    function serializeTupleArray<T>(
        value: T[],
        serializer: Serializer,
        serializeElement: (item: T, serializer: Serializer) => void,
    ): void {
        value.forEach((item) => {
            serializeElement(item, serializer);
        });
    }

    function deserializeTupleArray<T>(
        deserializer: Deserializer,
        size: number,
        deserializeElement: (deserializer: Deserializer) => T,
    ): T[] {
        const list: T[] = [];
        for (let i = 0; i < size; i++) {
            list.push(deserializeElement(deserializer));
        }
        return list;
    }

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

    export function serializeCell(value: Cell, serializer: Serializer): void {
        switch (value.kind) {
            case "Empty": {
                serializer.serializeVariantIndex(0);
                break;
            }
            case "Filled": {
                serializer.serializeVariantIndex(1);
                serializeTupleArray(value.value, serializer, (item, serializer) => {
                    serializer.serializeU8(item[0]);
                });
                break;
            }
            case "Named": {
                serializer.serializeVariantIndex(2);
                serializeTupleArray(value.values, serializer, (item, serializer) => {
                    serializer.serializeStr(item[0]);
                });
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeCell(deserializer: Deserializer): Cell {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                return { kind: "Empty" };
            }
            case 1: {
                const value = deserializeTupleArray(deserializer, 2, (deserializer) => {
                    const item = deserializer.deserializeU8();
                    return [item] as [uint8];
                });
                return { kind: "Filled", value };
            }
            case 2: {
                const values = deserializeTupleArray(deserializer, 2, (deserializer) => {
                    const item = deserializer.deserializeStr();
                    return [item] as [str];
                });
                return { kind: "Named", values };
            }
            default: throw new Error("Unknown variant index for Cell: " + index);
        }
    }

    export class Grid {
        constructor (public cells: ListTuple<[uint8]>, public maybe: Optional<ListTuple<[uint16]>>, public rows: Seq<ListTuple<[int32]>>, public by_name: Map<str,ListTuple<[bool]>>, public nested: ListTuple<[ListTuple<[uint8]>]>, public cell: Cell) {
        }

        public serialize(serializer: Serializer): void {
            serializeTupleArray(this.cells, serializer, (item, serializer) => {
                serializer.serializeU8(item[0]);
            });
            serializeOption(this.maybe, serializer, (value, serializer) => {
                serializeTupleArray(value, serializer, (item, serializer) => {
                    serializer.serializeU16(item[0]);
                });
            });
            serializeArray(this.rows, serializer, (item, serializer) => {
                serializeTupleArray(item, serializer, (item, serializer) => {
                    serializer.serializeI32(item[0]);
                });
            });
            serializeMap(this.by_name, serializer, (key, value, serializer) => {
                serializer.serializeStr(key);
                serializeTupleArray(value, serializer, (item, serializer) => {
                    serializer.serializeBool(item[0]);
                });
            });
            serializeTupleArray(this.nested, serializer, (item, serializer) => {
                serializeTupleArray(item[0], serializer, (item, serializer) => {
                    serializer.serializeU8(item[0]);
                });
            });
            serializeCell(this.cell, serializer);
        }

        static deserialize(deserializer: Deserializer): Grid {
            const cells = deserializeTupleArray(deserializer, 4, (deserializer) => {
                const item = deserializer.deserializeU8();
                return [item] as [uint8];
            });
            const maybe = deserializeOption(deserializer, (deserializer) => {
                return deserializeTupleArray(deserializer, 2, (deserializer) => {
                    const item = deserializer.deserializeU16();
                    return [item] as [uint16];
                });
            });
            const rows = deserializeArray(deserializer, (deserializer) => {
                return deserializeTupleArray(deserializer, 3, (deserializer) => {
                    const item = deserializer.deserializeI32();
                    return [item] as [int32];
                });
            });
            const by_name = deserializeMap(deserializer, (deserializer) => {
                const key = deserializer.deserializeStr();
                const value = deserializeTupleArray(deserializer, 2, (deserializer) => {
                    const item = deserializer.deserializeBool();
                    return [item] as [bool];
                });
                return [key, value];
            });
            const nested = deserializeTupleArray(deserializer, 3, (deserializer) => {
                const item = deserializeTupleArray(deserializer, 2, (deserializer) => {
                    const item = deserializer.deserializeU8();
                    return [item] as [uint8];
                });
                return [item] as [ListTuple<[uint8]>];
            });
            const cell = deserializeCell(deserializer);
            return new Grid(cells,maybe,rows,by_name,nested,cell);
        }
    }
    "#);
}

/// A skipped variant between kept variants. The generated code reads the
/// declaration index, which Rust writes, and writes the position among the
/// kept variants, which Rust reads (#332).
#[test]
fn enum_with_a_skipped_unit_variant() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Level {
        Low,
        #[facet(skip)]
        Hidden,
        Mid,
        High,
    }

    let actual = emit!(Level as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type Level =
        | { kind: "Low" }
        | { kind: "Mid" }
        | { kind: "High" };

    export const levelLow = (): Level => ({ kind: "Low" });

    export const levelMid = (): Level => ({ kind: "Mid" });

    export const levelHigh = (): Level => ({ kind: "High" });

    export function matchLevel<R>(value: Level, cases: {
        Low: (v: Extract<Level, { kind: "Low" }>) => R;
        Mid: (v: Extract<Level, { kind: "Mid" }>) => R;
        High: (v: Extract<Level, { kind: "High" }>) => R;
    }): R {
        return cases[value.kind as Level["kind"]](value as never);
    }

    export function serializeLevel(value: Level, serializer: Serializer): void {
        switch (value.kind) {
            case "Low": {
                serializer.serializeVariantIndex(0);
                break;
            }
            case "Mid": {
                serializer.serializeVariantIndex(1);
                break;
            }
            case "High": {
                serializer.serializeVariantIndex(2);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeLevel(deserializer: Deserializer): Level {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                return { kind: "Low" };
            }
            case 2: {
                return { kind: "Mid" };
            }
            case 3: {
                return { kind: "High" };
            }
            default: throw new Error("Unknown variant index for Level: " + index);
        }
    }
    "#);
}

/// A skipped variant between kept variants of an enum with data (#332).
#[test]
fn enum_with_data_and_a_skipped_variant() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Message {
        Text(String),
        #[facet(skip)]
        Internal(u32),
        Point {
            x: u8,
            y: u8,
        },
        Count(u8),
    }

    let actual = emit!(Message as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type Message =
        | { kind: "Text"; value: str }
        | { kind: "Point"; x: uint8; y: uint8 }
        | { kind: "Count"; value: uint8 };

    export const messageText = (value: str): Message => ({ kind: "Text", value });

    export const messagePoint = (x: uint8, y: uint8): Message => ({ kind: "Point", x, y });

    export const messageCount = (value: uint8): Message => ({ kind: "Count", value });

    export function matchMessage<R>(value: Message, cases: {
        Text: (v: Extract<Message, { kind: "Text" }>) => R;
        Point: (v: Extract<Message, { kind: "Point" }>) => R;
        Count: (v: Extract<Message, { kind: "Count" }>) => R;
    }): R {
        return cases[value.kind as Message["kind"]](value as never);
    }

    export function serializeMessage(value: Message, serializer: Serializer): void {
        switch (value.kind) {
            case "Text": {
                serializer.serializeVariantIndex(0);
                serializer.serializeStr(value.value);
                break;
            }
            case "Point": {
                serializer.serializeVariantIndex(1);
                serializer.serializeU8(value.x);
                serializer.serializeU8(value.y);
                break;
            }
            case "Count": {
                serializer.serializeVariantIndex(2);
                serializer.serializeU8(value.value);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeMessage(deserializer: Deserializer): Message {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                const value = deserializer.deserializeStr();
                return { kind: "Text", value };
            }
            case 2: {
                const x = deserializer.deserializeU8();
                const y = deserializer.deserializeU8();
                return { kind: "Point", x, y };
            }
            case 3: {
                const value = deserializer.deserializeU8();
                return { kind: "Count", value };
            }
            default: throw new Error("Unknown variant index for Message: " + index);
        }
    }
    "#);
}

/// A skipped first variant, so that no kept variant has the index 0 (#332).
#[test]
fn enum_with_a_skipped_first_variant() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Mode {
        #[facet(skip)]
        Internal,
        On,
        Off,
    }

    let actual = emit!(Mode as TypeScript with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"


    export type Mode =
        | { kind: "On" }
        | { kind: "Off" };

    export const modeOn = (): Mode => ({ kind: "On" });

    export const modeOff = (): Mode => ({ kind: "Off" });

    export function matchMode<R>(value: Mode, cases: {
        On: (v: Extract<Mode, { kind: "On" }>) => R;
        Off: (v: Extract<Mode, { kind: "Off" }>) => R;
    }): R {
        return cases[value.kind as Mode["kind"]](value as never);
    }

    export function serializeMode(value: Mode, serializer: Serializer): void {
        switch (value.kind) {
            case "On": {
                serializer.serializeVariantIndex(0);
                break;
            }
            case "Off": {
                serializer.serializeVariantIndex(1);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeMode(deserializer: Deserializer): Mode {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 1: {
                return { kind: "On" };
            }
            case 2: {
                return { kind: "Off" };
            }
            default: throw new Error("Unknown variant index for Mode: " + index);
        }
    }
    "#);
}

#[test]
#[ignore = "#278"]
fn variant_name_with_quote_or_backslash_is_escaped() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Escaped {
        Unit,
        Struct { field: String },
    }

    let actual = super::tests::emit_renamed::<Escaped>(
        &[r#"Un"it"#, r"Str\uct"],
        None,
        &[Arc::new(BincodePlugin)],
    );
    insta::assert_snapshot!(actual, @r#"


    export type Escaped =
        | { kind: "Un\"it" }
        | { kind: "Str\\uct"; field: str };

    export const escapedUnIt = (): Escaped => ({ kind: "Un\"it" });

    export const escapedStrUct = (field: str): Escaped => ({ kind: "Str\\uct", field });

    export function matchEscaped<R>(value: Escaped, cases: {
        "Un\"it": (v: Extract<Escaped, { kind: "Un\"it" }>) => R;
        "Str\\uct": (v: Extract<Escaped, { kind: "Str\\uct" }>) => R;
    }): R {
        return cases[value.kind as Escaped["kind"]](value as never);
    }

    export function serializeEscaped(value: Escaped, serializer: Serializer): void {
        switch (value.kind) {
            case "Un\"it": {
                serializer.serializeVariantIndex(0);
                break;
            }
            case "Str\\uct": {
                serializer.serializeVariantIndex(1);
                serializer.serializeStr(value.field);
                break;
            }
            default: throw new Error("Unknown variant: " + (value as any).kind);
        }
    }

    export function deserializeEscaped(deserializer: Deserializer): Escaped {
        const index = deserializer.deserializeVariantIndex();
        switch (index) {
            case 0: {
                return { kind: "Un\"it" };
            }
            case 1: {
                const field = deserializer.deserializeStr();
                return { kind: "Str\\uct", field };
            }
            default: throw new Error("Unknown variant index for Escaped: " + index);
        }
    }
    "#);
}
