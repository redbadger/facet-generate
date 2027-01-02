//! Snapshot tests for the Swift emitter — **Bincode encoding**.
//!
//! Mirrors the structure of [`tests`](super::tests) but uses `BincodePlugin`
//! so that every generated type includes `Hashable` conformance, hand-written
//! `serialize`/`deserialize` methods, plus `bincodeSerialize`/`bincodeDeserialize`
//! convenience wrappers.
//!
//! These tests verify the byte-level serialization code that the emitter
//! produces: field ordering, nested `serialize`/`deserialize` calls for
//! user-defined types, collection functions (`serializeArray`, `deserializeMap`,
//! etc.), option encoding (`serializeOption`/`deserializeOption`), and the
//! `Serializer`/`Deserializer` protocol API surface.

#![allow(clippy::too_many_lines)]
#![allow(
    clippy::use_self,
    reason = "A fixture names its own type, as user code does."
)]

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
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct UnitStruct;

    let actual = emit!(UnitStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    /// line 1
    /// line 2
    public struct UnitStruct: Hashable, Equatable, Sendable {
        public init() {
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> UnitStruct {
            try deserializer.increase_container_depth()
            try deserializer.decrease_container_depth()
            return UnitStruct()
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> UnitStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

#[test]
fn unit_struct_2() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct UnitStruct {}

    let actual = emit!(UnitStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    /// line 1
    /// line 2
    public struct UnitStruct: Hashable, Equatable, Sendable {
        public init() {
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> UnitStruct {
            try deserializer.increase_container_depth()
            try deserializer.decrease_container_depth()
            return UnitStruct()
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> UnitStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

#[test]
fn newtype_struct() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct NewType(String);

    let actual = emit!(NewType as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    /// line 1
    /// line 2
    public struct NewType: Hashable, Equatable, Sendable {
        public var value: String

        public init(value: String) {
            self.value = value
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_str(value: self.value)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> NewType {
            try deserializer.increase_container_depth()
            let value = try deserializer.deserialize_str()
            try deserializer.decrease_container_depth()
            return NewType(value: value)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> NewType {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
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

    let actual = emit!(Skipped, MyEnum as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case gone
        case kept(UInt8)

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            case .gone:
                try serializer.serialize_variant_index(value: 0)
            case .kept(let x):
                try serializer.serialize_variant_index(value: 1)
                try serializer.serialize_u8(value: x)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyEnum {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            case 0:
                try deserializer.decrease_container_depth()
                return .gone
            case 1:
                let x = try deserializer.deserialize_u8()
                try deserializer.decrease_container_depth()
                return .kept(x)
            default: throw DeserializationError.invalidInput(issue: "Unknown variant index for MyEnum: \(index)")
            }
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyEnum {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }

    public struct Skipped: Hashable, Equatable, Sendable {
        public init() {
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Skipped {
            try deserializer.increase_container_depth()
            try deserializer.decrease_container_depth()
            return Skipped()
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Skipped {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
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

    let actual = emit!(Skipped, NoFields, MyEnum as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case kept(UInt8)
        case v
        case t
        case s

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            case .kept(let x):
                try serializer.serialize_variant_index(value: 0)
                try serializer.serialize_u8(value: x)
            case .v:
                try serializer.serialize_variant_index(value: 1)
            case .t:
                try serializer.serialize_variant_index(value: 2)
            case .s:
                try serializer.serialize_variant_index(value: 3)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyEnum {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            case 0:
                let x = try deserializer.deserialize_u8()
                try deserializer.decrease_container_depth()
                return .kept(x)
            case 1:
                try deserializer.decrease_container_depth()
                return .v
            case 2:
                try deserializer.decrease_container_depth()
                return .t
            case 3:
                try deserializer.decrease_container_depth()
                return .s
            default: throw DeserializationError.invalidInput(issue: "Unknown variant index for MyEnum: \(index)")
            }
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyEnum {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }

    public struct NoFields: Hashable, Equatable, Sendable {
        public init() {
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> NoFields {
            try deserializer.increase_container_depth()
            try deserializer.decrease_container_depth()
            return NoFields()
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> NoFields {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }

    public struct Skipped: Hashable, Equatable, Sendable {
        public init() {
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Skipped {
            try deserializer.increase_container_depth()
            try deserializer.decrease_container_depth()
            return Skipped()
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Skipped {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

#[test]
fn tuple_struct() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct TupleStruct(String, i32);

    let actual = emit!(TupleStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    /// line 1
    /// line 2
    public struct TupleStruct: Hashable, Equatable, Sendable {
        public var field0: String
        public var field1: Int32

        public init(field0: String, field1: Int32) {
            self.field0 = field0
            self.field1 = field1
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_str(value: self.field0)
            try serializer.serialize_i32(value: self.field1)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> TupleStruct {
            try deserializer.increase_container_depth()
            let field0 = try deserializer.deserialize_str()
            let field1 = try deserializer.deserialize_i32()
            try deserializer.decrease_container_depth()
            return TupleStruct(field0: field0, field1: field1)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> TupleStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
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

    let actual = emit!(StructWithFields as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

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

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_unit(value: self.unit)
            try serializer.serialize_unit(value: self.phantom)
            try serializer.serialize_bool(value: self.bool)
            try serializer.serialize_i8(value: self.i8)
            try serializer.serialize_i16(value: self.i16)
            try serializer.serialize_i32(value: self.i32)
            try serializer.serialize_i64(value: self.i64)
            try serializer.serialize_i128(value: self.i128)
            try serializer.serialize_u8(value: self.u8)
            try serializer.serialize_u16(value: self.u16)
            try serializer.serialize_u32(value: self.u32)
            try serializer.serialize_u64(value: self.u64)
            try serializer.serialize_u128(value: self.u128)
            try serializer.serialize_f32(value: self.f32)
            try serializer.serialize_f64(value: self.f64)
            try serializer.serializeChar(value: self.char)
            try serializer.serialize_str(value: self.string)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> StructWithFields {
            try deserializer.increase_container_depth()
            let unit = try deserializer.deserialize_unit()
            let phantom = try deserializer.deserialize_unit()
            let bool = try deserializer.deserialize_bool()
            let i8 = try deserializer.deserialize_i8()
            let i16 = try deserializer.deserialize_i16()
            let i32 = try deserializer.deserialize_i32()
            let i64 = try deserializer.deserialize_i64()
            let i128 = try deserializer.deserialize_i128()
            let u8 = try deserializer.deserialize_u8()
            let u16 = try deserializer.deserialize_u16()
            let u32 = try deserializer.deserialize_u32()
            let u64 = try deserializer.deserialize_u64()
            let u128 = try deserializer.deserialize_u128()
            let f32 = try deserializer.deserialize_f32()
            let f64 = try deserializer.deserialize_f64()
            let char = try deserializer.deserializeChar()
            let string = try deserializer.deserialize_str()
            try deserializer.decrease_container_depth()
            return StructWithFields(unit: unit, phantom: phantom, bool: bool, i8: i8, i16: i16, i32: i32, i64: i64, i128: i128, u8: u8, u16: u16, u32: u32, u64: u64, u128: u128, f32: f32, f64: f64, char: char, string: string)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> StructWithFields {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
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

    let actual = emit!(Outer as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    public struct Inner1: Hashable, Equatable, Sendable {
        public var field1: String

        public init(field1: String) {
            self.field1 = field1
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_str(value: self.field1)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Inner1 {
            try deserializer.increase_container_depth()
            let field1 = try deserializer.deserialize_str()
            try deserializer.decrease_container_depth()
            return Inner1(field1: field1)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Inner1 {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }

    public struct Inner2: Hashable, Equatable, Sendable {
        public var value: String

        public init(value: String) {
            self.value = value
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_str(value: self.value)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Inner2 {
            try deserializer.increase_container_depth()
            let value = try deserializer.deserialize_str()
            try deserializer.decrease_container_depth()
            return Inner2(value: value)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Inner2 {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }

    public struct Inner3: Hashable, Equatable, Sendable {
        public var field0: String
        public var field1: Int32

        public init(field0: String, field1: Int32) {
            self.field0 = field0
            self.field1 = field1
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_str(value: self.field0)
            try serializer.serialize_i32(value: self.field1)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Inner3 {
            try deserializer.increase_container_depth()
            let field0 = try deserializer.deserialize_str()
            let field1 = try deserializer.deserialize_i32()
            try deserializer.decrease_container_depth()
            return Inner3(field0: field0, field1: field1)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Inner3 {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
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

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try self.one.serialize(serializer: serializer)
            try self.two.serialize(serializer: serializer)
            try self.three.serialize(serializer: serializer)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Outer {
            try deserializer.increase_container_depth()
            let one = try Inner1.deserialize(deserializer: deserializer)
            let two = try Inner2.deserialize(deserializer: deserializer)
            let three = try Inner3.deserialize(deserializer: deserializer)
            try deserializer.decrease_container_depth()
            return Outer(one: one, two: two, three: three)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Outer {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

#[test]
fn struct_with_field_that_is_a_2_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        one: (String, i32),
    }

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Equatable, Sendable {
        public var one: (String, Int32)

        public init(one: (String, Int32)) {
            self.one = one
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_str(value: self.one.0)
            try serializer.serialize_i32(value: self.one.1)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let oneField0 = try deserializer.deserialize_str()
            let oneField1 = try deserializer.deserialize_i32()
            let one = (oneField0, oneField1)
            try deserializer.decrease_container_depth()
            return MyStruct(one: one)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }

        public static func == (lhs: MyStruct, rhs: MyStruct) -> Bool {
            return lhs.one == rhs.one
        }
    }
    "#);
}

#[test]
fn struct_with_field_that_is_a_3_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        one: (String, i32, u16),
    }

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Equatable, Sendable {
        public var one: (String, Int32, UInt16)

        public init(one: (String, Int32, UInt16)) {
            self.one = one
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_str(value: self.one.0)
            try serializer.serialize_i32(value: self.one.1)
            try serializer.serialize_u16(value: self.one.2)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let oneField0 = try deserializer.deserialize_str()
            let oneField1 = try deserializer.deserialize_i32()
            let oneField2 = try deserializer.deserialize_u16()
            let one = (oneField0, oneField1, oneField2)
            try deserializer.decrease_container_depth()
            return MyStruct(one: one)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }

        public static func == (lhs: MyStruct, rhs: MyStruct) -> Bool {
            return lhs.one == rhs.one
        }
    }
    "#);
}

#[test]
fn struct_with_field_that_is_a_4_tuple() {
    #[derive(Facet)]
    struct MyStruct {
        one: (String, i32, u16, f32),
    }

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Equatable, Sendable {
        public var one: (String, Int32, UInt16, Float)

        public init(one: (String, Int32, UInt16, Float)) {
            self.one = one
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_str(value: self.one.0)
            try serializer.serialize_i32(value: self.one.1)
            try serializer.serialize_u16(value: self.one.2)
            try serializer.serialize_f32(value: self.one.3)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let oneField0 = try deserializer.deserialize_str()
            let oneField1 = try deserializer.deserialize_i32()
            let oneField2 = try deserializer.deserialize_u16()
            let oneField3 = try deserializer.deserialize_f32()
            let one = (oneField0, oneField1, oneField2, oneField3)
            try deserializer.decrease_container_depth()
            return MyStruct(one: one)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }

        public static func == (lhs: MyStruct, rhs: MyStruct) -> Bool {
            return lhs.one == rhs.one
        }
    }
    "#);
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

    let actual = emit!(EnumWithUnitVariants as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    /// line one
    /// line two
    indirect public enum EnumWithUnitVariants: Hashable, Equatable, Sendable {
        /// variant one
        case variant1
        /// variant two
        case variant2
        /// variant three
        case variant3

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            case .variant1:
                try serializer.serialize_variant_index(value: 0)
            case .variant2:
                try serializer.serialize_variant_index(value: 1)
            case .variant3:
                try serializer.serialize_variant_index(value: 2)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> EnumWithUnitVariants {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            case 0:
                try deserializer.decrease_container_depth()
                return .variant1
            case 1:
                try deserializer.decrease_container_depth()
                return .variant2
            case 2:
                try deserializer.decrease_container_depth()
                return .variant3
            default: throw DeserializationError.invalidInput(issue: "Unknown variant index for EnumWithUnitVariants: \(index)")
            }
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> EnumWithUnitVariants {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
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
        Variant1 {},
    }

    let actual = emit!(MyEnum as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case variant1

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            case .variant1:
                try serializer.serialize_variant_index(value: 0)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyEnum {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            case 0:
                try deserializer.decrease_container_depth()
                return .variant1
            default: throw DeserializationError.invalidInput(issue: "Unknown variant index for MyEnum: \(index)")
            }
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyEnum {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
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

    let actual = emit!(MyEnum as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case variant1(String)

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            case .variant1(let x):
                try serializer.serialize_variant_index(value: 0)
                try serializer.serialize_str(value: x)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyEnum {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            case 0:
                let x = try deserializer.deserialize_str()
                try deserializer.decrease_container_depth()
                return .variant1(x)
            default: throw DeserializationError.invalidInput(issue: "Unknown variant index for MyEnum: \(index)")
            }
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyEnum {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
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

    let actual = emit!(MyEnum as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case variant1(String)
        case variant2(Int32)

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            case .variant1(let x):
                try serializer.serialize_variant_index(value: 0)
                try serializer.serialize_str(value: x)
            case .variant2(let x):
                try serializer.serialize_variant_index(value: 1)
                try serializer.serialize_i32(value: x)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyEnum {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            case 0:
                let x = try deserializer.deserialize_str()
                try deserializer.decrease_container_depth()
                return .variant1(x)
            case 1:
                let x = try deserializer.deserialize_i32()
                try deserializer.decrease_container_depth()
                return .variant2(x)
            default: throw DeserializationError.invalidInput(issue: "Unknown variant index for MyEnum: \(index)")
            }
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyEnum {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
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

    let actual = emit!(MyEnum as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case variant1(String, Int32)
        case variant2(Bool, Double, UInt8)

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            case .variant1(let x0, let x1):
                try serializer.serialize_variant_index(value: 0)
                try serializer.serialize_str(value: x0)
                try serializer.serialize_i32(value: x1)
            case .variant2(let x0, let x1, let x2):
                try serializer.serialize_variant_index(value: 1)
                try serializer.serialize_bool(value: x0)
                try serializer.serialize_f64(value: x1)
                try serializer.serialize_u8(value: x2)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyEnum {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            case 0:
                let x0 = try deserializer.deserialize_str()
                let x1 = try deserializer.deserialize_i32()
                try deserializer.decrease_container_depth()
                return .variant1(x0, x1)
            case 1:
                let x0 = try deserializer.deserialize_bool()
                let x1 = try deserializer.deserialize_f64()
                let x2 = try deserializer.deserialize_u8()
                try deserializer.decrease_container_depth()
                return .variant2(x0, x1, x2)
            default: throw DeserializationError.invalidInput(issue: "Unknown variant index for MyEnum: \(index)")
            }
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyEnum {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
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

    let actual = emit!(MyEnum as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case variant1(field1: String, field2: Int32)

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            case .variant1(let field1, let field2):
                try serializer.serialize_variant_index(value: 0)
                try serializer.serialize_str(value: field1)
                try serializer.serialize_i32(value: field2)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyEnum {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            case 0:
                let field1 = try deserializer.deserialize_str()
                let field2 = try deserializer.deserialize_i32()
                try deserializer.decrease_container_depth()
                return .variant1(field1: field1, field2: field2)
            default: throw DeserializationError.invalidInput(issue: "Unknown variant index for MyEnum: \(index)")
            }
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyEnum {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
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

    let actual = emit!(MyEnum as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    indirect public enum MyEnum: Hashable, Equatable, Sendable {
        case unit
        case newType(String)
        case tuple(String, Int32)
        case `struct`(field: Bool)

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            case .unit:
                try serializer.serialize_variant_index(value: 0)
            case .newType(let x):
                try serializer.serialize_variant_index(value: 1)
                try serializer.serialize_str(value: x)
            case .tuple(let x0, let x1):
                try serializer.serialize_variant_index(value: 2)
                try serializer.serialize_str(value: x0)
                try serializer.serialize_i32(value: x1)
            case .`struct`(let field):
                try serializer.serialize_variant_index(value: 3)
                try serializer.serialize_bool(value: field)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyEnum {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            case 0:
                try deserializer.decrease_container_depth()
                return .unit
            case 1:
                let x = try deserializer.deserialize_str()
                try deserializer.decrease_container_depth()
                return .newType(x)
            case 2:
                let x0 = try deserializer.deserialize_str()
                let x1 = try deserializer.deserialize_i32()
                try deserializer.decrease_container_depth()
                return .tuple(x0, x1)
            case 3:
                let field = try deserializer.deserialize_bool()
                try deserializer.decrease_container_depth()
                return .`struct`(field: field)
            default: throw DeserializationError.invalidInput(issue: "Unknown variant index for MyEnum: \(index)")
            }
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyEnum {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

/// A tuple in a payload stops Swift from making `==`, so the emitter writes
/// it, with one `case` for each kind of variant.
#[test]
fn enum_with_tuple_payloads_writes_equality() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Empty,
        Pair(u8, (u8, u16)),
        Named { pair: (u8, u16), label: String },
    }

    let actual = emit!(MyEnum as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum MyEnum: Equatable, Sendable {
        case empty
        case pair(UInt8, (UInt8, UInt16))
        case named(pair: (UInt8, UInt16), label: String)

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            case .empty:
                try serializer.serialize_variant_index(value: 0)
            case .pair(let x0, let x1):
                try serializer.serialize_variant_index(value: 1)
                try serializer.serialize_u8(value: x0)
                try serializer.serialize_u8(value: x1.0)
                try serializer.serialize_u16(value: x1.1)
            case .named(let pair, let label):
                try serializer.serialize_variant_index(value: 2)
                try serializer.serialize_u8(value: pair.0)
                try serializer.serialize_u16(value: pair.1)
                try serializer.serialize_str(value: label)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyEnum {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            case 0:
                try deserializer.decrease_container_depth()
                return .empty
            case 1:
                let x0 = try deserializer.deserialize_u8()
                let x1Field0 = try deserializer.deserialize_u8()
                let x1Field1 = try deserializer.deserialize_u16()
                let x1 = (x1Field0, x1Field1)
                try deserializer.decrease_container_depth()
                return .pair(x0, x1)
            case 2:
                let pairField0 = try deserializer.deserialize_u8()
                let pairField1 = try deserializer.deserialize_u16()
                let pair = (pairField0, pairField1)
                let label = try deserializer.deserialize_str()
                try deserializer.decrease_container_depth()
                return .named(pair: pair, label: label)
            default: throw DeserializationError.invalidInput(issue: "Unknown variant index for MyEnum: \(index)")
            }
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyEnum {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }

        public static func == (lhs: MyEnum, rhs: MyEnum) -> Bool {
            switch (lhs, rhs) {
            case (.empty, .empty): return true
            case (.pair(let l0, let l1), .pair(let r0, let r1)): return l0 == r0 && l1 == r1
            case (.named(pair: let l0, label: let l1), .named(pair: let r0, label: let r1)): return l0 == r0 && l1 == r1
            default: return false
            }
        }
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

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    public struct MyStruct: Hashable, Equatable, Sendable {
        public var items: [String]
        public var numbers: [Int32]
        public var nestedItems: [[String]]

        public init(items: [String], numbers: [Int32], nestedItems: [[String]]) {
            self.items = items
            self.numbers = numbers
            self.nestedItems = nestedItems
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializeArray(value: self.items, serializer: serializer) { item, serializer in
                try serializer.serialize_str(value: item)
            }
            try serializeArray(value: self.numbers, serializer: serializer) { item, serializer in
                try serializer.serialize_i32(value: item)
            }
            try serializeArray(value: self.nestedItems, serializer: serializer) { item, serializer in
                try serializeArray(value: item, serializer: serializer) { item, serializer in
                    try serializer.serialize_str(value: item)
                }
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let items = try deserializeArray(deserializer: deserializer) { deserializer in
                try deserializer.deserialize_str()
            }
            let numbers = try deserializeArray(deserializer: deserializer) { deserializer in
                try deserializer.deserialize_i32()
            }
            let nestedItems = try deserializeArray(deserializer: deserializer) { deserializer in
                try deserializeArray(deserializer: deserializer) { deserializer in
                    try deserializer.deserialize_str()
                }
            }
            try deserializer.decrease_container_depth()
            return MyStruct(items: items, numbers: numbers, nestedItems: nestedItems)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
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

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    public struct MyStruct: Hashable, Equatable, Sendable {
        public var optionalString: String?
        public var optionalNumber: Int32?
        public var optionalBool: Bool?

        public init(optionalString: String?, optionalNumber: Int32?, optionalBool: Bool?) {
            self.optionalString = optionalString
            self.optionalNumber = optionalNumber
            self.optionalBool = optionalBool
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializeOption(value: self.optionalString, serializer: serializer) { value, serializer in
                try serializer.serialize_str(value: value)
            }
            try serializeOption(value: self.optionalNumber, serializer: serializer) { value, serializer in
                try serializer.serialize_i32(value: value)
            }
            try serializeOption(value: self.optionalBool, serializer: serializer) { value, serializer in
                try serializer.serialize_bool(value: value)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let optionalString = try deserializeOption(deserializer: deserializer) { deserializer in
                try deserializer.deserialize_str()
            }
            let optionalNumber = try deserializeOption(deserializer: deserializer) { deserializer in
                try deserializer.deserialize_i32()
            }
            let optionalBool = try deserializeOption(deserializer: deserializer) { deserializer in
                try deserializer.deserialize_bool()
            }
            try deserializer.decrease_container_depth()
            return MyStruct(optionalString: optionalString, optionalNumber: optionalNumber, optionalBool: optionalBool)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

#[test]
fn struct_with_hashmap_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_to_int: HashMap<String, i32>,
        int_to_bool: HashMap<i32, bool>,
    }

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    public struct MyStruct: Hashable, Equatable, Sendable {
        public var stringToInt: [String: Int32]
        public var intToBool: [Int32: Bool]

        public init(stringToInt: [String: Int32], intToBool: [Int32: Bool]) {
            self.stringToInt = stringToInt
            self.intToBool = intToBool
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializeMap(value: self.stringToInt, serializer: serializer) { key, value, serializer in
                try serializer.serialize_str(value: key)
                try serializer.serialize_i32(value: value)
            }
            try serializeMap(value: self.intToBool, serializer: serializer) { key, value, serializer in
                try serializer.serialize_i32(value: key)
                try serializer.serialize_bool(value: value)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let stringToInt = try deserializeMap(deserializer: deserializer) { deserializer in
                let key = try deserializer.deserialize_str()
                let value = try deserializer.deserialize_i32()
                return (key, value)
            }
            let intToBool = try deserializeMap(deserializer: deserializer) { deserializer in
                let key = try deserializer.deserialize_i32()
                let value = try deserializer.deserialize_bool()
                return (key, value)
            }
            try deserializer.decrease_container_depth()
            return MyStruct(stringToInt: stringToInt, intToBool: intToBool)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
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

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    public struct MyStruct: Hashable, Equatable, Sendable {
        public var optionalList: [String]?
        public var listOfOptionals: [Int32?]
        public var mapToList: [String: [Bool]]
        public var optionalMap: [String: Int32]?
        public var complex: [[String: [Bool]]?]

        public init(optionalList: [String]?, listOfOptionals: [Int32?], mapToList: [String: [Bool]], optionalMap: [String: Int32]?, complex: [[String: [Bool]]?]) {
            self.optionalList = optionalList
            self.listOfOptionals = listOfOptionals
            self.mapToList = mapToList
            self.optionalMap = optionalMap
            self.complex = complex
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializeOption(value: self.optionalList, serializer: serializer) { value, serializer in
                try serializeArray(value: value, serializer: serializer) { item, serializer in
                    try serializer.serialize_str(value: item)
                }
            }
            try serializeArray(value: self.listOfOptionals, serializer: serializer) { item, serializer in
                try serializeOption(value: item, serializer: serializer) { value, serializer in
                    try serializer.serialize_i32(value: value)
                }
            }
            try serializeMap(value: self.mapToList, serializer: serializer) { key, value, serializer in
                try serializer.serialize_str(value: key)
                try serializeArray(value: value, serializer: serializer) { item, serializer in
                    try serializer.serialize_bool(value: item)
                }
            }
            try serializeOption(value: self.optionalMap, serializer: serializer) { value, serializer in
                try serializeMap(value: value, serializer: serializer) { key, value, serializer in
                    try serializer.serialize_str(value: key)
                    try serializer.serialize_i32(value: value)
                }
            }
            try serializeArray(value: self.complex, serializer: serializer) { item, serializer in
                try serializeOption(value: item, serializer: serializer) { value, serializer in
                    try serializeMap(value: value, serializer: serializer) { key, value, serializer in
                        try serializer.serialize_str(value: key)
                        try serializeArray(value: value, serializer: serializer) { item, serializer in
                            try serializer.serialize_bool(value: item)
                        }
                    }
                }
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let optionalList = try deserializeOption(deserializer: deserializer) { deserializer in
                try deserializeArray(deserializer: deserializer) { deserializer in
                    try deserializer.deserialize_str()
                }
            }
            let listOfOptionals = try deserializeArray(deserializer: deserializer) { deserializer in
                try deserializeOption(deserializer: deserializer) { deserializer in
                    try deserializer.deserialize_i32()
                }
            }
            let mapToList = try deserializeMap(deserializer: deserializer) { deserializer in
                let key = try deserializer.deserialize_str()
                let value = try deserializeArray(deserializer: deserializer) { deserializer in
                    try deserializer.deserialize_bool()
                }
                return (key, value)
            }
            let optionalMap = try deserializeOption(deserializer: deserializer) { deserializer in
                try deserializeMap(deserializer: deserializer) { deserializer in
                    let key = try deserializer.deserialize_str()
                    let value = try deserializer.deserialize_i32()
                    return (key, value)
                }
            }
            let complex = try deserializeArray(deserializer: deserializer) { deserializer in
                try deserializeOption(deserializer: deserializer) { deserializer in
                    try deserializeMap(deserializer: deserializer) { deserializer in
                        let key = try deserializer.deserialize_str()
                        let value = try deserializeArray(deserializer: deserializer) { deserializer in
                            try deserializer.deserialize_bool()
                        }
                        return (key, value)
                    }
                }
            }
            try deserializer.decrease_container_depth()
            return MyStruct(optionalList: optionalList, listOfOptionals: listOfOptionals, mapToList: mapToList, optionalMap: optionalMap, complex: complex)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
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

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    public struct MyStruct: Hashable, Equatable, Sendable {
        public var fixedArray: [Int32]
        public var byteArray: [UInt8]
        public var stringArray: [String]

        public init(fixedArray: [Int32], byteArray: [UInt8], stringArray: [String]) {
            self.fixedArray = fixedArray
            self.byteArray = byteArray
            self.stringArray = stringArray
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializeTupleArray(value: self.fixedArray, serializer: serializer) { item, serializer in
                try serializer.serialize_i32(value: item)
            }
            try serializeTupleArray(value: self.byteArray, serializer: serializer) { item, serializer in
                try serializer.serialize_u8(value: item)
            }
            try serializeTupleArray(value: self.stringArray, serializer: serializer) { item, serializer in
                try serializer.serialize_str(value: item)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let fixedArray = try deserializeTupleArray(deserializer: deserializer, size: 5) { deserializer in
                try deserializer.deserialize_i32()
            }
            let byteArray = try deserializeTupleArray(deserializer: deserializer, size: 32) { deserializer in
                try deserializer.deserialize_u8()
            }
            let stringArray = try deserializeTupleArray(deserializer: deserializer, size: 3) { deserializer in
                try deserializer.deserialize_str()
            }
            try deserializer.decrease_container_depth()
            return MyStruct(fixedArray: fixedArray, byteArray: byteArray, stringArray: stringArray)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

#[test]
fn struct_with_btreemap_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_to_int: BTreeMap<String, i32>,
        int_to_bool: BTreeMap<i32, bool>,
    }

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    public struct MyStruct: Hashable, Equatable, Sendable {
        public var stringToInt: [String: Int32]
        public var intToBool: [Int32: Bool]

        public init(stringToInt: [String: Int32], intToBool: [Int32: Bool]) {
            self.stringToInt = stringToInt
            self.intToBool = intToBool
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializeMap(value: self.stringToInt, serializer: serializer) { key, value, serializer in
                try serializer.serialize_str(value: key)
                try serializer.serialize_i32(value: value)
            }
            try serializeMap(value: self.intToBool, serializer: serializer) { key, value, serializer in
                try serializer.serialize_i32(value: key)
                try serializer.serialize_bool(value: value)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let stringToInt = try deserializeMap(deserializer: deserializer) { deserializer in
                let key = try deserializer.deserialize_str()
                let value = try deserializer.deserialize_i32()
                return (key, value)
            }
            let intToBool = try deserializeMap(deserializer: deserializer) { deserializer in
                let key = try deserializer.deserialize_i32()
                let value = try deserializer.deserialize_bool()
                return (key, value)
            }
            try deserializer.decrease_container_depth()
            return MyStruct(stringToInt: stringToInt, intToBool: intToBool)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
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

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    public struct MyStruct: Hashable, Equatable, Sendable {
        public var stringSet: Set<String>
        public var intSet: Set<Int32>

        public init(stringSet: Set<String>, intSet: Set<Int32>) {
            self.stringSet = stringSet
            self.intSet = intSet
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializeSet(value: self.stringSet, serializer: serializer) { item, serializer in
                try serializer.serialize_str(value: item)
            }
            try serializeSet(value: self.intSet, serializer: serializer) { item, serializer in
                try serializer.serialize_i32(value: item)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let stringSet = try deserializeSet(deserializer: deserializer) { deserializer in
                try deserializer.deserialize_str()
            }
            let intSet = try deserializeSet(deserializer: deserializer) { deserializer in
                try deserializer.deserialize_i32()
            }
            try deserializer.decrease_container_depth()
            return MyStruct(stringSet: stringSet, intSet: intSet)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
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

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    public struct MyStruct: Hashable, Equatable, Sendable {
        public var stringSet: Set<String>
        public var intSet: Set<Int32>

        public init(stringSet: Set<String>, intSet: Set<Int32>) {
            self.stringSet = stringSet
            self.intSet = intSet
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializeSet(value: self.stringSet, serializer: serializer) { item, serializer in
                try serializer.serialize_str(value: item)
            }
            try serializeSet(value: self.intSet, serializer: serializer) { item, serializer in
                try serializer.serialize_i32(value: item)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let stringSet = try deserializeSet(deserializer: deserializer) { deserializer in
                try deserializer.deserialize_str()
            }
            let intSet = try deserializeSet(deserializer: deserializer) { deserializer in
                try deserializer.deserialize_i32()
            }
            try deserializer.decrease_container_depth()
            return MyStruct(stringSet: stringSet, intSet: intSet)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

#[test]
fn struct_with_box_field() {
    #[derive(Facet)]
    #[allow(clippy::box_collection)]
    struct MyStruct {
        boxed_string: Box<String>,
        boxed_int: Box<i32>,
    }

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    public struct MyStruct: Hashable, Equatable, Sendable {
        public var boxedString: String
        public var boxedInt: Int32

        public init(boxedString: String, boxedInt: Int32) {
            self.boxedString = boxedString
            self.boxedInt = boxedInt
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_str(value: self.boxedString)
            try serializer.serialize_i32(value: self.boxedInt)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let boxedString = try deserializer.deserialize_str()
            let boxedInt = try deserializer.deserialize_i32()
            try deserializer.decrease_container_depth()
            return MyStruct(boxedString: boxedString, boxedInt: boxedInt)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

#[test]
fn struct_with_rc_field() {
    #[derive(Facet)]
    struct MyStruct {
        rc_string: Rc<String>,
        rc_int: Rc<i32>,
    }

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    public struct MyStruct: Hashable, Equatable, Sendable {
        public var rcString: String
        public var rcInt: Int32

        public init(rcString: String, rcInt: Int32) {
            self.rcString = rcString
            self.rcInt = rcInt
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_str(value: self.rcString)
            try serializer.serialize_i32(value: self.rcInt)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let rcString = try deserializer.deserialize_str()
            let rcInt = try deserializer.deserialize_i32()
            try deserializer.decrease_container_depth()
            return MyStruct(rcString: rcString, rcInt: rcInt)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

#[test]
fn struct_with_arc_field() {
    #[derive(Facet)]
    struct MyStruct {
        arc_string: Arc<String>,
        arc_int: Arc<i32>,
    }

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    public struct MyStruct: Hashable, Equatable, Sendable {
        public var arcString: String
        public var arcInt: Int32

        public init(arcString: String, arcInt: Int32) {
            self.arcString = arcString
            self.arcInt = arcInt
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_str(value: self.arcString)
            try serializer.serialize_i32(value: self.arcInt)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let arcString = try deserializer.deserialize_str()
            let arcInt = try deserializer.deserialize_i32()
            try deserializer.decrease_container_depth()
            return MyStruct(arcString: arcString, arcInt: arcInt)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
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

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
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

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializeArray(value: self.vecOfSets, serializer: serializer) { item, serializer in
                try serializeSet(value: item, serializer: serializer) { item, serializer in
                    try serializer.serialize_str(value: item)
                }
            }
            try serializeOption(value: self.optionalBtree, serializer: serializer) { value, serializer in
                try serializeMap(value: value, serializer: serializer) { key, value, serializer in
                    try serializer.serialize_str(value: key)
                    try serializer.serialize_i32(value: value)
                }
            }
            try serializeArray(value: self.boxedVec, serializer: serializer) { item, serializer in
                try serializer.serialize_str(value: item)
            }
            try serializeOption(value: self.arcOption, serializer: serializer) { value, serializer in
                try serializer.serialize_str(value: value)
            }
            try serializeTupleArray(value: self.arrayOfBoxes, serializer: serializer) { item, serializer in
                try serializer.serialize_i32(value: item)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let vecOfSets = try deserializeArray(deserializer: deserializer) { deserializer in
                try deserializeSet(deserializer: deserializer) { deserializer in
                    try deserializer.deserialize_str()
                }
            }
            let optionalBtree = try deserializeOption(deserializer: deserializer) { deserializer in
                try deserializeMap(deserializer: deserializer) { deserializer in
                    let key = try deserializer.deserialize_str()
                    let value = try deserializer.deserialize_i32()
                    return (key, value)
                }
            }
            let boxedVec = try deserializeArray(deserializer: deserializer) { deserializer in
                try deserializer.deserialize_str()
            }
            let arcOption = try deserializeOption(deserializer: deserializer) { deserializer in
                try deserializer.deserialize_str()
            }
            let arrayOfBoxes = try deserializeTupleArray(deserializer: deserializer, size: 3) { deserializer in
                try deserializer.deserialize_i32()
            }
            try deserializer.decrease_container_depth()
            return MyStruct(vecOfSets: vecOfSets, optionalBtree: optionalBtree, boxedVec: boxedVec, arcOption: arcOption, arrayOfBoxes: arrayOfBoxes)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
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

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    public struct MyStruct: Hashable, Equatable, Sendable {
        public var data: [UInt8]
        public var name: String
        public var header: [UInt8]

        public init(data: [UInt8], name: String, header: [UInt8]) {
            self.data = data
            self.name = name
            self.header = header
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_bytes(value: self.data)
            try serializer.serialize_str(value: self.name)
            try serializer.serialize_bytes(value: self.header)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let data = try deserializer.deserialize_bytes()
            let name = try deserializer.deserialize_str()
            let header = try deserializer.deserialize_bytes()
            try deserializer.decrease_container_depth()
            return MyStruct(data: data, name: name, header: header)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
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

    let actual = emit!(MyStruct as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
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

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_bytes(value: self.data)
            try serializer.serialize_str(value: self.name)
            try serializer.serialize_bytes(value: self.header)
            try serializeOption(value: self.optionalBytes, serializer: serializer) { value, serializer in
                try serializeArray(value: value, serializer: serializer) { item, serializer in
                    try serializer.serialize_u8(value: item)
                }
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> MyStruct {
            try deserializer.increase_container_depth()
            let data = try deserializer.deserialize_bytes()
            let name = try deserializer.deserialize_str()
            let header = try deserializer.deserialize_bytes()
            let optionalBytes = try deserializeOption(deserializer: deserializer) { deserializer in
                try deserializeArray(deserializer: deserializer) { deserializer in
                    try deserializer.deserialize_u8()
                }
            }
            try deserializer.decrease_container_depth()
            return MyStruct(data: data, name: name, header: header, optionalBytes: optionalBytes)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> MyStruct {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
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
        child: Vec<Child>,
    }

    let actual = emit!(Parent as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"
    public struct Parent: Hashable, Equatable, Sendable {
        public var child: [Test.Child]

        public init(child: [Test.Child]) {
            self.child = child
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializeArray(value: self.child, serializer: serializer) { item, serializer in
                try item.serialize(serializer: serializer)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Parent {
            try deserializer.increase_container_depth()
            let child = try deserializeArray(deserializer: deserializer) { deserializer in
                try Test.Child.deserialize(deserializer: deserializer)
            }
            try deserializer.decrease_container_depth()
            return Parent(child: child)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Parent {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }

    public struct Child: Hashable, Equatable, Sendable {
        public var test: String

        public init(test: String) {
            self.test = test
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_str(value: self.test)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Child {
            try deserializer.increase_container_depth()
            let test = try deserializer.deserialize_str()
            try deserializer.decrease_container_depth()
            return Child(test: test)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Child {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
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

    let actual = emit!(KeywordFields as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct KeywordFields: Hashable, Equatable, Sendable {
        public var `default`: String
        public var `in`: Int32
        public var object: Bool
        public var `import`: Bool

        public init(`default`: String, `in`: Int32, object: Bool, `import`: Bool) {
            self.`default` = `default`
            self.`in` = `in`
            self.object = object
            self.`import` = `import`
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_str(value: self.`default`)
            try serializer.serialize_i32(value: self.`in`)
            try serializer.serialize_bool(value: self.object)
            try serializer.serialize_bool(value: self.`import`)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> KeywordFields {
            try deserializer.increase_container_depth()
            let `default` = try deserializer.deserialize_str()
            let `in` = try deserializer.deserialize_i32()
            let object = try deserializer.deserialize_bool()
            let `import` = try deserializer.deserialize_bool()
            try deserializer.decrease_container_depth()
            return KeywordFields(default: `default`, in: `in`, object: object, import: `import`)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> KeywordFields {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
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

    let actual = emit!(KeywordEnum as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum KeywordEnum: Hashable, Equatable, Sendable {
        case `default`
        case `switch`(String)
        case `where`(`in`: Int32, `default`: String)

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            case .`default`:
                try serializer.serialize_variant_index(value: 0)
            case .`switch`(let x):
                try serializer.serialize_variant_index(value: 1)
                try serializer.serialize_str(value: x)
            case .`where`(let `in`, let `default`):
                try serializer.serialize_variant_index(value: 2)
                try serializer.serialize_i32(value: `in`)
                try serializer.serialize_str(value: `default`)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> KeywordEnum {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            case 0:
                try deserializer.decrease_container_depth()
                return .`default`
            case 1:
                let x = try deserializer.deserialize_str()
                try deserializer.decrease_container_depth()
                return .`switch`(x)
            case 2:
                let `in` = try deserializer.deserialize_i32()
                let `default` = try deserializer.deserialize_str()
                try deserializer.decrease_container_depth()
                return .`where`(in: `in`, default: `default`)
            default: throw DeserializationError.invalidInput(issue: "Unknown variant index for KeywordEnum: \(index)")
            }
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> KeywordEnum {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

/// A one-element tuple is declared, and written, as its element (#236).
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

    let actual = emit!(Singles as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct Singles: Equatable, Sendable {
        public var number: UInt8
        public var text: String
        public var list: [UInt8]
        public var maybeText: String?
        public var nested: (UInt8, UInt16)

        public init(number: UInt8, text: String, list: [UInt8], maybeText: String?, nested: (UInt8, UInt16)) {
            self.number = number
            self.text = text
            self.list = list
            self.maybeText = maybeText
            self.nested = nested
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_u8(value: self.number)
            try serializer.serialize_str(value: self.text)
            try serializeArray(value: self.list, serializer: serializer) { item, serializer in
                try serializer.serialize_u8(value: item)
            }
            try serializeOption(value: self.maybeText, serializer: serializer) { value, serializer in
                try serializer.serialize_str(value: value)
            }
            try serializer.serialize_u8(value: self.nested.0)
            try serializer.serialize_u16(value: self.nested.1)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Singles {
            try deserializer.increase_container_depth()
            let number = try deserializer.deserialize_u8()
            let text = try deserializer.deserialize_str()
            let list = try deserializeArray(deserializer: deserializer) { deserializer in
                try deserializer.deserialize_u8()
            }
            let maybeText = try deserializeOption(deserializer: deserializer) { deserializer in
                try deserializer.deserialize_str()
            }
            let nestedField0 = try deserializer.deserialize_u8()
            let nestedField1 = try deserializer.deserialize_u16()
            let nested = (nestedField0, nestedField1)
            try deserializer.decrease_container_depth()
            return Singles(number: number, text: text, list: list, maybeText: maybeText, nested: nested)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Singles {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }

        public static func == (lhs: Singles, rhs: Singles) -> Bool {
            return lhs.number == rhs.number
                && lhs.text == rhs.text
                && lhs.list == rhs.list
                && lhs.maybeText == rhs.maybeText
                && lhs.nested == rhs.nested
        }
    }
    "#);
}

// ---------------------------------------------------------------------------
// Value-type cycles and boxes (#309)
// ---------------------------------------------------------------------------

/// Two structs that hold each other by value, with an `Option` on one edge.
#[test]
fn cycle_through_a_second_struct() {
    #[derive(Facet)]
    struct A {
        name: String,
        b: Option<Box<B>>,
    }

    #[derive(Facet)]
    struct B {
        id: u32,
        a: A,
    }

    let actual = emit!(A as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct A: Hashable, Equatable, Sendable {
        public var name: String
        public var b: B? {
            get { switch _b { case .value(let value): return value } }
            set { _b = .value(newValue) }
        }
        private var _b: Box_b
        private indirect enum Box_b: Hashable, Equatable, Sendable {
            case value(B?)
        }

        public init(name: String, b: B?) {
            self.name = name
            self._b = .value(b)
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_str(value: self.name)
            try serializeOption(value: self.b, serializer: serializer) { value, serializer in
                try value.serialize(serializer: serializer)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> A {
            try deserializer.increase_container_depth()
            let name = try deserializer.deserialize_str()
            let b = try deserializeOption(deserializer: deserializer) { deserializer in
                try B.deserialize(deserializer: deserializer)
            }
            try deserializer.decrease_container_depth()
            return A(name: name, b: b)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> A {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }

    public struct B: Hashable, Equatable, Sendable {
        public var id: UInt32
        public var a: A {
            get { switch _a { case .value(let value): return value } }
            set { _a = .value(newValue) }
        }
        private var _a: Box_a
        private indirect enum Box_a: Hashable, Equatable, Sendable {
            case value(A)
        }

        public init(id: UInt32, a: A) {
            self.id = id
            self._a = .value(a)
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_u32(value: self.id)
            try self.a.serialize(serializer: serializer)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> B {
            try deserializer.increase_container_depth()
            let id = try deserializer.deserialize_u32()
            let a = try A.deserialize(deserializer: deserializer)
            try deserializer.decrease_container_depth()
            return B(id: id, a: a)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> B {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

/// A cycle through three structs, with an `Option` on one edge only.
#[test]
fn cycle_through_three_structs() {
    #[derive(Facet)]
    struct A {
        b: B,
    }

    #[derive(Facet)]
    struct B {
        c: C,
    }

    #[derive(Facet)]
    struct C {
        a: Option<Box<A>>,
    }

    let actual = emit!(A as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct A: Hashable, Equatable, Sendable {
        public var b: B {
            get { switch _b { case .value(let value): return value } }
            set { _b = .value(newValue) }
        }
        private var _b: Box_b
        private indirect enum Box_b: Hashable, Equatable, Sendable {
            case value(B)
        }

        public init(b: B) {
            self._b = .value(b)
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try self.b.serialize(serializer: serializer)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> A {
            try deserializer.increase_container_depth()
            let b = try B.deserialize(deserializer: deserializer)
            try deserializer.decrease_container_depth()
            return A(b: b)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> A {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }

    public struct B: Hashable, Equatable, Sendable {
        public var c: C {
            get { switch _c { case .value(let value): return value } }
            set { _c = .value(newValue) }
        }
        private var _c: Box_c
        private indirect enum Box_c: Hashable, Equatable, Sendable {
            case value(C)
        }

        public init(c: C) {
            self._c = .value(c)
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try self.c.serialize(serializer: serializer)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> B {
            try deserializer.increase_container_depth()
            let c = try C.deserialize(deserializer: deserializer)
            try deserializer.decrease_container_depth()
            return B(c: c)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> B {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }

    public struct C: Hashable, Equatable, Sendable {
        public var a: A? {
            get { switch _a { case .value(let value): return value } }
            set { _a = .value(newValue) }
        }
        private var _a: Box_a
        private indirect enum Box_a: Hashable, Equatable, Sendable {
            case value(A?)
        }

        public init(a: A?) {
            self._a = .value(a)
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializeOption(value: self.a, serializer: serializer) { value, serializer in
                try value.serialize(serializer: serializer)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> C {
            try deserializer.increase_container_depth()
            let a = try deserializeOption(deserializer: deserializer) { deserializer in
                try A.deserialize(deserializer: deserializer)
            }
            try deserializer.decrease_container_depth()
            return C(a: a)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> C {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

/// A struct that holds itself through a tuple field.
#[test]
fn cycle_through_a_tuple_field() {
    #[derive(Facet)]
    struct P {
        pair: (u8, Option<Box<P>>),
    }

    let actual = emit!(P as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct P: Equatable, Sendable {
        public var pair: (UInt8, P?) {
            get { switch _pair { case .value(let value): return value } }
            set { _pair = .value(newValue) }
        }
        private var _pair: Box_pair
        private indirect enum Box_pair: Sendable {
            case value((UInt8, P?))
        }

        public init(pair: (UInt8, P?)) {
            self._pair = .value(pair)
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_u8(value: self.pair.0)
            try serializeOption(value: self.pair.1, serializer: serializer) { value, serializer in
                try value.serialize(serializer: serializer)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> P {
            try deserializer.increase_container_depth()
            let pairField0 = try deserializer.deserialize_u8()
            let pairField1 = try deserializeOption(deserializer: deserializer) { deserializer in
                try P.deserialize(deserializer: deserializer)
            }
            let pair = (pairField0, pairField1)
            try deserializer.decrease_container_depth()
            return P(pair: pair)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> P {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }

        public static func == (lhs: P, rhs: P) -> Bool {
            return lhs.pair == rhs.pair
        }
    }
    "#);
}

/// Two structs that hold each other, one of them through a tuple field.
#[test]
fn cycle_through_a_tuple_field_and_a_second_struct() {
    #[derive(Facet)]
    struct Q {
        pair: (u8, Option<Box<R>>),
    }

    #[derive(Facet)]
    struct R {
        q: Q,
    }

    let actual = emit!(Q as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct Q: Equatable, Sendable {
        public var pair: (UInt8, R?) {
            get { switch _pair { case .value(let value): return value } }
            set { _pair = .value(newValue) }
        }
        private var _pair: Box_pair
        private indirect enum Box_pair: Sendable {
            case value((UInt8, R?))
        }

        public init(pair: (UInt8, R?)) {
            self._pair = .value(pair)
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_u8(value: self.pair.0)
            try serializeOption(value: self.pair.1, serializer: serializer) { value, serializer in
                try value.serialize(serializer: serializer)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Q {
            try deserializer.increase_container_depth()
            let pairField0 = try deserializer.deserialize_u8()
            let pairField1 = try deserializeOption(deserializer: deserializer) { deserializer in
                try R.deserialize(deserializer: deserializer)
            }
            let pair = (pairField0, pairField1)
            try deserializer.decrease_container_depth()
            return Q(pair: pair)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Q {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }

        public static func == (lhs: Q, rhs: Q) -> Bool {
            return lhs.pair == rhs.pair
        }
    }

    public struct R: Equatable, Sendable {
        public var q: Q {
            get { switch _q { case .value(let value): return value } }
            set { _q = .value(newValue) }
        }
        private var _q: Box_q
        private indirect enum Box_q: Equatable, Sendable {
            case value(Q)
        }

        public init(q: Q) {
            self._q = .value(q)
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try self.q.serialize(serializer: serializer)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> R {
            try deserializer.increase_container_depth()
            let q = try Q.deserialize(deserializer: deserializer)
            try deserializer.decrease_container_depth()
            return R(q: q)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> R {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

/// An enum is always `indirect`, so it breaks the cycle.
#[test]
fn cycle_broken_by_an_enum() {
    #[derive(Facet)]
    struct A {
        e: E,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum E {
        V(Box<A>),
    }

    let actual = emit!(A as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct A: Hashable, Equatable, Sendable {
        public var e: E

        public init(e: E) {
            self.e = e
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try self.e.serialize(serializer: serializer)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> A {
            try deserializer.increase_container_depth()
            let e = try E.deserialize(deserializer: deserializer)
            try deserializer.decrease_container_depth()
            return A(e: e)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> A {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }

    indirect public enum E: Hashable, Equatable, Sendable {
        case v(A)

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            case .v(let x):
                try serializer.serialize_variant_index(value: 0)
                try x.serialize(serializer: serializer)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> E {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            case 0:
                let x = try A.deserialize(deserializer: deserializer)
                try deserializer.decrease_container_depth()
                return .v(x)
            default: throw DeserializationError.invalidInput(issue: "Unknown variant index for E: \(index)")
            }
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> E {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

/// An array is on the heap, so it breaks the cycle.
#[test]
fn cycle_broken_by_a_vec() {
    #[derive(Facet)]
    struct T {
        children: Vec<T>,
    }

    let actual = emit!(T as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct T: Hashable, Equatable, Sendable {
        public var children: [T]

        public init(children: [T]) {
            self.children = children
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializeArray(value: self.children, serializer: serializer) { item, serializer in
                try item.serialize(serializer: serializer)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> T {
            try deserializer.increase_container_depth()
            let children = try deserializeArray(deserializer: deserializer) { deserializer in
                try T.deserialize(deserializer: deserializer)
            }
            try deserializer.decrease_container_depth()
            return T(children: children)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> T {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

/// A dictionary is on the heap, so it breaks the cycle.
#[test]
fn cycle_broken_by_a_map() {
    #[derive(Facet)]
    struct M {
        children: BTreeMap<String, M>,
    }

    let actual = emit!(M as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct M: Hashable, Equatable, Sendable {
        public var children: [String: M]

        public init(children: [String: M]) {
            self.children = children
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializeMap(value: self.children, serializer: serializer) { key, value, serializer in
                try serializer.serialize_str(value: key)
                try value.serialize(serializer: serializer)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> M {
            try deserializer.increase_container_depth()
            let children = try deserializeMap(deserializer: deserializer) { deserializer in
                let key = try deserializer.deserialize_str()
                let value = try M.deserialize(deserializer: deserializer)
                return (key, value)
            }
            try deserializer.decrease_container_depth()
            return M(children: children)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> M {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

/// A field whose type has the same name as its struct, in another namespace,
/// is not a cycle.
#[test]
fn same_name_in_another_namespace() {
    mod other {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[facet(fg::namespace = "other")]
        pub struct Foo {
            pub x: u8,
        }
    }

    #[derive(Facet)]
    struct Foo {
        other: other::Foo,
    }

    let actual = emit!(Foo as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct Foo: Hashable, Equatable, Sendable {
        public var other: Other.Foo

        public init(other: Other.Foo) {
            self.other = other
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try self.other.serialize(serializer: serializer)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Foo {
            try deserializer.increase_container_depth()
            let other = try Other.Foo.deserialize(deserializer: deserializer)
            try deserializer.decrease_container_depth()
            return Foo(other: other)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Foo {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }

    public struct Foo: Hashable, Equatable, Sendable {
        public var x: UInt8

        public init(x: UInt8) {
            self.x = x
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_u8(value: self.x)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Foo {
            try deserializer.increase_container_depth()
            let x = try deserializer.deserialize_u8()
            try deserializer.decrease_container_depth()
            return Foo(x: x)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Foo {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

/// A newtype struct and a tuple struct, each on a cycle through a second
/// struct.
#[test]
fn cycle_through_a_newtype_and_a_tuple_struct() {
    #[derive(Facet)]
    struct N(Option<Box<M>>);

    #[derive(Facet)]
    struct M {
        n: N,
    }

    #[derive(Facet)]
    struct S(u8, Option<Box<U>>);

    #[derive(Facet)]
    struct U {
        s: S,
    }

    let actual = emit!(N, S as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct M: Hashable, Equatable, Sendable {
        public var n: N {
            get { switch _n { case .value(let value): return value } }
            set { _n = .value(newValue) }
        }
        private var _n: Box_n
        private indirect enum Box_n: Hashable, Equatable, Sendable {
            case value(N)
        }

        public init(n: N) {
            self._n = .value(n)
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try self.n.serialize(serializer: serializer)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> M {
            try deserializer.increase_container_depth()
            let n = try N.deserialize(deserializer: deserializer)
            try deserializer.decrease_container_depth()
            return M(n: n)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> M {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }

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

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializeOption(value: self.value, serializer: serializer) { value, serializer in
                try value.serialize(serializer: serializer)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> N {
            try deserializer.increase_container_depth()
            let value = try deserializeOption(deserializer: deserializer) { deserializer in
                try M.deserialize(deserializer: deserializer)
            }
            try deserializer.decrease_container_depth()
            return N(value: value)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> N {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }

    public struct S: Hashable, Equatable, Sendable {
        public var field0: UInt8
        public var field1: U? {
            get { switch _field1 { case .value(let value): return value } }
            set { _field1 = .value(newValue) }
        }
        private var _field1: Box_field1
        private indirect enum Box_field1: Hashable, Equatable, Sendable {
            case value(U?)
        }

        public init(field0: UInt8, field1: U?) {
            self.field0 = field0
            self._field1 = .value(field1)
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_u8(value: self.field0)
            try serializeOption(value: self.field1, serializer: serializer) { value, serializer in
                try value.serialize(serializer: serializer)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> S {
            try deserializer.increase_container_depth()
            let field0 = try deserializer.deserialize_u8()
            let field1 = try deserializeOption(deserializer: deserializer) { deserializer in
                try U.deserialize(deserializer: deserializer)
            }
            try deserializer.decrease_container_depth()
            return S(field0: field0, field1: field1)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> S {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }

    public struct U: Hashable, Equatable, Sendable {
        public var s: S {
            get { switch _s { case .value(let value): return value } }
            set { _s = .value(newValue) }
        }
        private var _s: Box_s
        private indirect enum Box_s: Hashable, Equatable, Sendable {
            case value(S)
        }

        public init(s: S) {
            self._s = .value(s)
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try self.s.serialize(serializer: serializer)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> U {
            try deserializer.increase_container_depth()
            let s = try S.deserialize(deserializer: deserializer)
            try deserializer.decrease_container_depth()
            return U(s: s)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> U {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}

/// A struct that holds itself and a second struct in one tuple field. The
/// box of that field breaks both cycles, so the second struct gets no box, as in
/// 0.22.6.
#[test]
fn cycle_broken_by_a_field_that_holds_its_own_struct() {
    #[derive(Facet)]
    struct Node {
        link: (u8, Option<Box<Node>>, Option<Box<Edge>>),
    }

    #[derive(Facet)]
    struct Edge {
        weight: u32,
        to: Node,
    }

    let actual = emit!(Node as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct Edge: Equatable, Sendable {
        public var weight: UInt32
        public var to: Node

        public init(weight: UInt32, to: Node) {
            self.weight = weight
            self.to = to
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_u32(value: self.weight)
            try self.to.serialize(serializer: serializer)
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Edge {
            try deserializer.increase_container_depth()
            let weight = try deserializer.deserialize_u32()
            let to = try Node.deserialize(deserializer: deserializer)
            try deserializer.decrease_container_depth()
            return Edge(weight: weight, to: to)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Edge {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }

    public struct Node: Equatable, Sendable {
        public var link: (UInt8, Node?, Edge?) {
            get { switch _link { case .value(let value): return value } }
            set { _link = .value(newValue) }
        }
        private var _link: Box_link
        private indirect enum Box_link: Sendable {
            case value((UInt8, Node?, Edge?))
        }

        public init(link: (UInt8, Node?, Edge?)) {
            self._link = .value(link)
        }

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            try serializer.serialize_u8(value: self.link.0)
            try serializeOption(value: self.link.1, serializer: serializer) { value, serializer in
                try value.serialize(serializer: serializer)
            }
            try serializeOption(value: self.link.2, serializer: serializer) { value, serializer in
                try value.serialize(serializer: serializer)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Node {
            try deserializer.increase_container_depth()
            let linkField0 = try deserializer.deserialize_u8()
            let linkField1 = try deserializeOption(deserializer: deserializer) { deserializer in
                try Node.deserialize(deserializer: deserializer)
            }
            let linkField2 = try deserializeOption(deserializer: deserializer) { deserializer in
                try Edge.deserialize(deserializer: deserializer)
            }
            let link = (linkField0, linkField1, linkField2)
            try deserializer.decrease_container_depth()
            return Node(link: link)
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Node {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }

        public static func == (lhs: Node, rhs: Node) -> Bool {
            return lhs.link == rhs.link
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

    let actual = emit!(Level as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum Level: Hashable, Equatable, Sendable {
        case low
        case mid
        case high

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            case .low:
                try serializer.serialize_variant_index(value: 0)
            case .mid:
                try serializer.serialize_variant_index(value: 1)
            case .high:
                try serializer.serialize_variant_index(value: 2)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Level {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            case 0:
                try deserializer.decrease_container_depth()
                return .low
            case 2:
                try deserializer.decrease_container_depth()
                return .mid
            case 3:
                try deserializer.decrease_container_depth()
                return .high
            default: throw DeserializationError.invalidInput(issue: "Unknown variant index for Level: \(index)")
            }
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Level {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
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

    let actual = emit!(Message as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum Message: Hashable, Equatable, Sendable {
        case text(String)
        case point(x: UInt8, y: UInt8)
        case count(UInt8)

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            case .text(let x):
                try serializer.serialize_variant_index(value: 0)
                try serializer.serialize_str(value: x)
            case .point(let x, let y):
                try serializer.serialize_variant_index(value: 1)
                try serializer.serialize_u8(value: x)
                try serializer.serialize_u8(value: y)
            case .count(let x):
                try serializer.serialize_variant_index(value: 2)
                try serializer.serialize_u8(value: x)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Message {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            case 0:
                let x = try deserializer.deserialize_str()
                try deserializer.decrease_container_depth()
                return .text(x)
            case 2:
                let x = try deserializer.deserialize_u8()
                let y = try deserializer.deserialize_u8()
                try deserializer.decrease_container_depth()
                return .point(x: x, y: y)
            case 3:
                let x = try deserializer.deserialize_u8()
                try deserializer.decrease_container_depth()
                return .count(x)
            default: throw DeserializationError.invalidInput(issue: "Unknown variant index for Message: \(index)")
            }
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Message {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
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

    let actual = emit!(Mode as Swift with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum Mode: Hashable, Equatable, Sendable {
        case on
        case off

        public func serialize<S: Serializer>(serializer: S) throws {
            try serializer.increase_container_depth()
            switch self {
            case .on:
                try serializer.serialize_variant_index(value: 0)
            case .off:
                try serializer.serialize_variant_index(value: 1)
            }
            try serializer.decrease_container_depth()
        }

        public func bincodeSerialize() throws -> [UInt8] {
            let serializer = BincodeSerializer.init();
            try self.serialize(serializer: serializer)
            return serializer.get_bytes()
        }

        public static func deserialize<D: Deserializer>(deserializer: D) throws -> Mode {
            let index = try deserializer.deserialize_variant_index()
            try deserializer.increase_container_depth()
            switch index {
            case 1:
                try deserializer.decrease_container_depth()
                return .on
            case 2:
                try deserializer.decrease_container_depth()
                return .off
            default: throw DeserializationError.invalidInput(issue: "Unknown variant index for Mode: \(index)")
            }
        }

        public static func bincodeDeserialize(input: [UInt8]) throws -> Mode {
            let deserializer = BincodeDeserializer.init(input: input);
            let obj = try deserialize(deserializer: deserializer)
            if deserializer.get_buffer_offset() < input.count {
                throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
            }
            return obj
        }
    }
    "#);
}
