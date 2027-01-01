//! Snapshot tests for the Swift emitter — **JSON encoding**.
//!
//! Mirrors the structure of [`tests`](super::tests) but uses `JsonPlugin`, so
//! every generated type conforms to `Codable`, with explicit `CodingKeys` and,
//! where Swift's synthesized coding would not match `serde_json`, hand-written
//! `init(from:)` / `encode(to:)`, plus `jsonSerialize` / `jsonDeserialize`
//! convenience wrappers.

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

use facet::Facet;

use super::*;
use crate::{self as fg, emit, generation::json::JsonPlugin};

#[test]
fn unit_struct_1() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct UnitStruct;

    let actual = emit!(UnitStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @"

    /// line 1
    /// line 2
    public struct UnitStruct: Hashable, Equatable, Sendable, Codable {
        public init() {
        }

        public init(from decoder: Decoder) throws {
            if try decoder.singleValueContainer().decodeNil() {
                return
            }
            _ = try decoder.container(keyedBy: Serde.JsonKey.self)
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.singleValueContainer()
            try container.encodeNil()
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> UnitStruct {
            return try Serde.jsonDeserialize(UnitStruct.self, from: input)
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

    let actual = emit!(UnitStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @"

    /// line 1
    /// line 2
    public struct UnitStruct: Hashable, Equatable, Sendable, Codable {
        public init() {
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> UnitStruct {
            return try Serde.jsonDeserialize(UnitStruct.self, from: input)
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

    let actual = emit!(NewType as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @"

    /// line 1
    /// line 2
    public struct NewType: Hashable, Equatable, Sendable, Codable {
        public var value: String

        public init(value: String) {
            self.value = value
        }

        public init(from decoder: Decoder) throws {
            self.value = try decoder.singleValueContainer().decode(String.self)
        }

        public func encode(to encoder: Encoder) throws {
            var single0 = encoder.singleValueContainer()
            try single0.encode(self.value)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> NewType {
            return try Serde.jsonDeserialize(NewType.self, from: input)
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

    let actual = emit!(Skipped, MyEnum as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum MyEnum: Hashable, Equatable, Sendable, Codable {
        case gone
        case kept(UInt8)

        enum CodingKeys: String, CodingKey {
            case gone = "Gone"
            case kept = "Kept"
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            guard container.allKeys.count == 1, let key = container.allKeys.first else {
                throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "Expected exactly one variant of MyEnum"))
            }
            switch key {
            case .gone:
                let nested = try container.nestedUnkeyedContainer(forKey: .gone)
                self = .gone
                guard nested.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested, debugDescription: "Too many elements for MyEnum.Gone")
                }
            case .kept:
                self = .kept(
                    try container.decode(UInt8.self, forKey: .kept)
                )
            }
        }

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .gone:
                var container = encoder.container(keyedBy: CodingKeys.self)
                _ = container.nestedUnkeyedContainer(forKey: .gone)
            case .kept(let payload0):
                var container = encoder.container(keyedBy: CodingKeys.self)
                try container.encode(payload0, forKey: .kept)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyEnum {
            return try Serde.jsonDeserialize(MyEnum.self, from: input)
        }
    }

    public struct Skipped: Hashable, Equatable, Sendable, Codable {
        public init() {
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.unkeyedContainer()
            guard container.isAtEnd else {
                throw DecodingError.dataCorruptedError(in: container, debugDescription: "Too many elements for Skipped")
            }
        }

        public func encode(to encoder: Encoder) throws {
            _ = encoder.unkeyedContainer()
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Skipped {
            return try Serde.jsonDeserialize(Skipped.self, from: input)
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

    let actual = emit!(TupleStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    /// line 1
    /// line 2
    public struct TupleStruct: Hashable, Equatable, Sendable, Codable {
        public var field0: String
        public var field1: Int32

        public init(field0: String, field1: Int32) {
            self.field0 = field0
            self.field1 = field1
        }

        public init(from decoder: Decoder) throws {
            var container = try decoder.unkeyedContainer()
            self.field0 = try container.decode(String.self)
            self.field1 = try container.decode(Int32.self)
            guard container.isAtEnd else {
                throw DecodingError.dataCorruptedError(in: container, debugDescription: "Too many elements for TupleStruct")
            }
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.unkeyedContainer()
            try container.encode(self.field0)
            try container.encode(self.field1)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> TupleStruct {
            return try Serde.jsonDeserialize(TupleStruct.self, from: input)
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

    let actual = emit!(StructWithFields as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @"

    /// line 1
    /// line 2
    public struct StructWithFields: Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case unit
            case phantom
            case bool
            case i8
            case i16
            case i32
            case i64
            case i128
            case u8
            case u16
            case u32
            case u64
            case u128
            case f32
            case f64
            case char
            case string
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.unit = try container.decode(Serde.JsonUnit.self, forKey: .unit).value
            self.phantom = try container.decode(Serde.JsonUnit.self, forKey: .phantom).value
            self.bool = try container.decode(Bool.self, forKey: .bool)
            self.i8 = try container.decode(Int8.self, forKey: .i8)
            self.i16 = try container.decode(Int16.self, forKey: .i16)
            self.i32 = try container.decode(Int32.self, forKey: .i32)
            self.i64 = try container.decode(Int64.self, forKey: .i64)
            self.i128 = try container.decode(Int128.self, forKey: .i128)
            self.u8 = try container.decode(UInt8.self, forKey: .u8)
            self.u16 = try container.decode(UInt16.self, forKey: .u16)
            self.u32 = try container.decode(UInt32.self, forKey: .u32)
            self.u64 = try container.decode(UInt64.self, forKey: .u64)
            self.u128 = try container.decode(UInt128.self, forKey: .u128)
            self.f32 = try container.decode(Float.self, forKey: .f32)
            self.f64 = try container.decode(Double.self, forKey: .f64)
            self.char = try container.decode(Serde.JsonChar.Scalar.self, forKey: .char).value
            self.string = try container.decode(String.self, forKey: .string)
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(Serde.JsonUnit(), forKey: .unit)
            try container.encode(Serde.JsonUnit(), forKey: .phantom)
            try container.encode(self.bool, forKey: .bool)
            try container.encode(self.i8, forKey: .i8)
            try container.encode(self.i16, forKey: .i16)
            try container.encode(self.i32, forKey: .i32)
            try container.encode(self.i64, forKey: .i64)
            try container.encode(self.i128, forKey: .i128)
            try container.encode(self.u8, forKey: .u8)
            try container.encode(self.u16, forKey: .u16)
            try container.encode(self.u32, forKey: .u32)
            try container.encode(self.u64, forKey: .u64)
            try container.encode(self.u128, forKey: .u128)
            try container.encode(self.f32, forKey: .f32)
            try container.encode(self.f64, forKey: .f64)
            try container.encode(Serde.JsonChar.Scalar(self.char), forKey: .char)
            try container.encode(self.string, forKey: .string)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> StructWithFields {
            return try Serde.jsonDeserialize(StructWithFields.self, from: input)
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

    let actual = emit!(Outer as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct Inner1: Hashable, Equatable, Sendable, Codable {
        public var field1: String

        public init(field1: String) {
            self.field1 = field1
        }

        enum CodingKeys: String, CodingKey {
            case field1
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Inner1 {
            return try Serde.jsonDeserialize(Inner1.self, from: input)
        }
    }

    public struct Inner2: Hashable, Equatable, Sendable, Codable {
        public var value: String

        public init(value: String) {
            self.value = value
        }

        public init(from decoder: Decoder) throws {
            self.value = try decoder.singleValueContainer().decode(String.self)
        }

        public func encode(to encoder: Encoder) throws {
            var single0 = encoder.singleValueContainer()
            try single0.encode(self.value)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Inner2 {
            return try Serde.jsonDeserialize(Inner2.self, from: input)
        }
    }

    public struct Inner3: Hashable, Equatable, Sendable, Codable {
        public var field0: String
        public var field1: Int32

        public init(field0: String, field1: Int32) {
            self.field0 = field0
            self.field1 = field1
        }

        public init(from decoder: Decoder) throws {
            var container = try decoder.unkeyedContainer()
            self.field0 = try container.decode(String.self)
            self.field1 = try container.decode(Int32.self)
            guard container.isAtEnd else {
                throw DecodingError.dataCorruptedError(in: container, debugDescription: "Too many elements for Inner3")
            }
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.unkeyedContainer()
            try container.encode(self.field0)
            try container.encode(self.field1)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Inner3 {
            return try Serde.jsonDeserialize(Inner3.self, from: input)
        }
    }

    public struct Outer: Hashable, Equatable, Sendable, Codable {
        public var one: Inner1
        public var two: Inner2
        public var three: Inner3

        public init(one: Inner1, two: Inner2, three: Inner3) {
            self.one = one
            self.two = two
            self.three = three
        }

        enum CodingKeys: String, CodingKey {
            case one
            case two
            case three
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Outer {
            return try Serde.jsonDeserialize(Outer.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Equatable, Sendable, Codable {
        public var one: (String, Int32)

        public init(one: (String, Int32)) {
            self.one = one
        }

        enum CodingKeys: String, CodingKey {
            case one
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.one = try { () throws -> (String, Int32) in
                var nested0 = try container.nestedUnkeyedContainer(forKey: .one)
                let result0: (String, Int32) = (
                    try nested0.decode(String.self),
                    try nested0.decode(Int32.self)
                )
                guard nested0.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too many elements for (String, Int32)")
                }
                return result0
            }()
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            do {
                var nested0 = container.nestedUnkeyedContainer(forKey: .one)
                try nested0.encode(self.one.0)
                try nested0.encode(self.one.1)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Equatable, Sendable, Codable {
        public var one: (String, Int32, UInt16)

        public init(one: (String, Int32, UInt16)) {
            self.one = one
        }

        enum CodingKeys: String, CodingKey {
            case one
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.one = try { () throws -> (String, Int32, UInt16) in
                var nested0 = try container.nestedUnkeyedContainer(forKey: .one)
                let result0: (String, Int32, UInt16) = (
                    try nested0.decode(String.self),
                    try nested0.decode(Int32.self),
                    try nested0.decode(UInt16.self)
                )
                guard nested0.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too many elements for (String, Int32, UInt16)")
                }
                return result0
            }()
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            do {
                var nested0 = container.nestedUnkeyedContainer(forKey: .one)
                try nested0.encode(self.one.0)
                try nested0.encode(self.one.1)
                try nested0.encode(self.one.2)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Equatable, Sendable, Codable {
        public var one: (String, Int32, UInt16, Float)

        public init(one: (String, Int32, UInt16, Float)) {
            self.one = one
        }

        enum CodingKeys: String, CodingKey {
            case one
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.one = try { () throws -> (String, Int32, UInt16, Float) in
                var nested0 = try container.nestedUnkeyedContainer(forKey: .one)
                let result0: (String, Int32, UInt16, Float) = (
                    try nested0.decode(String.self),
                    try nested0.decode(Int32.self),
                    try nested0.decode(UInt16.self),
                    try nested0.decode(Float.self)
                )
                guard nested0.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too many elements for (String, Int32, UInt16, Float)")
                }
                return result0
            }()
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            do {
                var nested0 = container.nestedUnkeyedContainer(forKey: .one)
                try nested0.encode(self.one.0)
                try nested0.encode(self.one.1)
                try nested0.encode(self.one.2)
                try nested0.encode(self.one.3)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(EnumWithUnitVariants as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    /// line one
    /// line two
    indirect public enum EnumWithUnitVariants: Hashable, Equatable, Sendable, Codable {
        /// variant one
        case variant1
        /// variant two
        case variant2
        /// variant three
        case variant3

        enum CodingKeys: String, CodingKey {
            case variant1 = "Variant1"
            case variant2 = "Variant2"
            case variant3 = "Variant3"
        }

        public init(from decoder: Decoder) throws {
            if let container = try? decoder.singleValueContainer(), let name = try? container.decode(String.self) {
                switch name {
                case "Variant1":
                    self = .variant1
                case "Variant2":
                    self = .variant2
                case "Variant3":
                    self = .variant3
                default:
                    throw DecodingError.dataCorruptedError(in: container, debugDescription: "Unknown variant \(name) for EnumWithUnitVariants")
                }
                return
            }
            let container = try decoder.container(keyedBy: CodingKeys.self)
            guard container.allKeys.count == 1, let key = container.allKeys.first else {
                throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "Expected exactly one variant of EnumWithUnitVariants"))
            }
            switch key {
            case .variant1:
                self = .variant1
            case .variant2:
                self = .variant2
            case .variant3:
                self = .variant3
            }
        }

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .variant1:
                var container = encoder.singleValueContainer()
                try container.encode("Variant1")
            case .variant2:
                var container = encoder.singleValueContainer()
                try container.encode("Variant2")
            case .variant3:
                var container = encoder.singleValueContainer()
                try container.encode("Variant3")
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> EnumWithUnitVariants {
            return try Serde.jsonDeserialize(EnumWithUnitVariants.self, from: input)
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

    let actual = emit!(MyEnum as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum MyEnum: Hashable, Equatable, Sendable, Codable {
        case variant1

        enum CodingKeys: String, CodingKey {
            case variant1 = "Variant1"
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            guard container.allKeys.count == 1, let key = container.allKeys.first else {
                throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "Expected exactly one variant of MyEnum"))
            }
            switch key {
            case .variant1:
                _ = try container.nestedContainer(keyedBy: Serde.JsonKey.self, forKey: .variant1)
                self = .variant1
            }
        }

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .variant1:
                var container = encoder.container(keyedBy: CodingKeys.self)
                _ = container.nestedContainer(keyedBy: Serde.JsonKey.self, forKey: .variant1)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyEnum {
            return try Serde.jsonDeserialize(MyEnum.self, from: input)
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

    let actual = emit!(MyEnum as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum MyEnum: Hashable, Equatable, Sendable, Codable {
        case variant1(String)

        enum CodingKeys: String, CodingKey {
            case variant1 = "Variant1"
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            guard container.allKeys.count == 1, let key = container.allKeys.first else {
                throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "Expected exactly one variant of MyEnum"))
            }
            switch key {
            case .variant1:
                self = .variant1(
                    try container.decode(String.self, forKey: .variant1)
                )
            }
        }

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .variant1(let payload0):
                var container = encoder.container(keyedBy: CodingKeys.self)
                try container.encode(payload0, forKey: .variant1)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyEnum {
            return try Serde.jsonDeserialize(MyEnum.self, from: input)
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

    let actual = emit!(MyEnum as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum MyEnum: Hashable, Equatable, Sendable, Codable {
        case variant1(String)
        case variant2(Int32)

        enum CodingKeys: String, CodingKey {
            case variant1 = "Variant1"
            case variant2 = "Variant2"
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            guard container.allKeys.count == 1, let key = container.allKeys.first else {
                throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "Expected exactly one variant of MyEnum"))
            }
            switch key {
            case .variant1:
                self = .variant1(
                    try container.decode(String.self, forKey: .variant1)
                )
            case .variant2:
                self = .variant2(
                    try container.decode(Int32.self, forKey: .variant2)
                )
            }
        }

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .variant1(let payload0):
                var container = encoder.container(keyedBy: CodingKeys.self)
                try container.encode(payload0, forKey: .variant1)
            case .variant2(let payload0):
                var container = encoder.container(keyedBy: CodingKeys.self)
                try container.encode(payload0, forKey: .variant2)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyEnum {
            return try Serde.jsonDeserialize(MyEnum.self, from: input)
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

    let actual = emit!(MyEnum as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum MyEnum: Hashable, Equatable, Sendable, Codable {
        case variant1(String, Int32)
        case variant2(Bool, Double, UInt8)

        enum CodingKeys: String, CodingKey {
            case variant1 = "Variant1"
            case variant2 = "Variant2"
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            guard container.allKeys.count == 1, let key = container.allKeys.first else {
                throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "Expected exactly one variant of MyEnum"))
            }
            switch key {
            case .variant1:
                var nested = try container.nestedUnkeyedContainer(forKey: .variant1)
                self = .variant1(
                    try nested.decode(String.self),
                    try nested.decode(Int32.self)
                )
                guard nested.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested, debugDescription: "Too many elements for MyEnum.Variant1")
                }
            case .variant2:
                var nested = try container.nestedUnkeyedContainer(forKey: .variant2)
                self = .variant2(
                    try nested.decode(Bool.self),
                    try nested.decode(Double.self),
                    try nested.decode(UInt8.self)
                )
                guard nested.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested, debugDescription: "Too many elements for MyEnum.Variant2")
                }
            }
        }

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .variant1(let payload0, let payload1):
                var container = encoder.container(keyedBy: CodingKeys.self)
                var nested = container.nestedUnkeyedContainer(forKey: .variant1)
                try nested.encode(payload0)
                try nested.encode(payload1)
            case .variant2(let payload0, let payload1, let payload2):
                var container = encoder.container(keyedBy: CodingKeys.self)
                var nested = container.nestedUnkeyedContainer(forKey: .variant2)
                try nested.encode(payload0)
                try nested.encode(payload1)
                try nested.encode(payload2)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyEnum {
            return try Serde.jsonDeserialize(MyEnum.self, from: input)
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

    let actual = emit!(MyEnum as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum MyEnum: Hashable, Equatable, Sendable, Codable {
        case variant1(field1: String, field2: Int32)

        enum CodingKeys: String, CodingKey {
            case variant1 = "Variant1"
        }

        enum Variant1CodingKeys: String, CodingKey {
            case field1
            case field2
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            guard container.allKeys.count == 1, let key = container.allKeys.first else {
                throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "Expected exactly one variant of MyEnum"))
            }
            switch key {
            case .variant1:
                let nested = try container.nestedContainer(keyedBy: Variant1CodingKeys.self, forKey: .variant1)
                self = .variant1(
                    field1: try nested.decode(String.self, forKey: .field1),
                    field2: try nested.decode(Int32.self, forKey: .field2)
                )
            }
        }

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .variant1(let payload0, let payload1):
                var container = encoder.container(keyedBy: CodingKeys.self)
                var nested = container.nestedContainer(keyedBy: Variant1CodingKeys.self, forKey: .variant1)
                try nested.encode(payload0, forKey: .field1)
                try nested.encode(payload1, forKey: .field2)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyEnum {
            return try Serde.jsonDeserialize(MyEnum.self, from: input)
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

    let actual = emit!(MyEnum as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum MyEnum: Hashable, Equatable, Sendable, Codable {
        case unit
        case newType(String)
        case tuple(String, Int32)
        case `struct`(field: Bool)

        enum CodingKeys: String, CodingKey {
            case unit = "Unit"
            case newType = "NewType"
            case tuple = "Tuple"
            case `struct` = "Struct"
        }

        enum StructCodingKeys: String, CodingKey {
            case field
        }

        public init(from decoder: Decoder) throws {
            if let container = try? decoder.singleValueContainer(), let name = try? container.decode(String.self) {
                switch name {
                case "Unit":
                    self = .unit
                default:
                    throw DecodingError.dataCorruptedError(in: container, debugDescription: "Unknown variant \(name) for MyEnum")
                }
                return
            }
            let container = try decoder.container(keyedBy: CodingKeys.self)
            guard container.allKeys.count == 1, let key = container.allKeys.first else {
                throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "Expected exactly one variant of MyEnum"))
            }
            switch key {
            case .unit:
                self = .unit
            case .newType:
                self = .newType(
                    try container.decode(String.self, forKey: .newType)
                )
            case .tuple:
                var nested = try container.nestedUnkeyedContainer(forKey: .tuple)
                self = .tuple(
                    try nested.decode(String.self),
                    try nested.decode(Int32.self)
                )
                guard nested.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested, debugDescription: "Too many elements for MyEnum.Tuple")
                }
            case .`struct`:
                let nested = try container.nestedContainer(keyedBy: StructCodingKeys.self, forKey: .`struct`)
                self = .`struct`(
                    field: try nested.decode(Bool.self, forKey: .field)
                )
            }
        }

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .unit:
                var container = encoder.singleValueContainer()
                try container.encode("Unit")
            case .newType(let payload0):
                var container = encoder.container(keyedBy: CodingKeys.self)
                try container.encode(payload0, forKey: .newType)
            case .tuple(let payload0, let payload1):
                var container = encoder.container(keyedBy: CodingKeys.self)
                var nested = container.nestedUnkeyedContainer(forKey: .tuple)
                try nested.encode(payload0)
                try nested.encode(payload1)
            case .`struct`(let payload0):
                var container = encoder.container(keyedBy: CodingKeys.self)
                var nested = container.nestedContainer(keyedBy: StructCodingKeys.self, forKey: .`struct`)
                try nested.encode(payload0, forKey: .field)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyEnum {
            return try Serde.jsonDeserialize(MyEnum.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Hashable, Equatable, Sendable, Codable {
        public var items: [String]
        public var numbers: [Int32]
        public var nestedItems: [[String]]

        public init(items: [String], numbers: [Int32], nestedItems: [[String]]) {
            self.items = items
            self.numbers = numbers
            self.nestedItems = nestedItems
        }

        enum CodingKeys: String, CodingKey {
            case items
            case numbers
            case nestedItems = "nested_items"
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Hashable, Equatable, Sendable, Codable {
        public var optionalString: String?
        public var optionalNumber: Int32?
        public var optionalBool: Bool?

        public init(optionalString: String?, optionalNumber: Int32?, optionalBool: Bool?) {
            self.optionalString = optionalString
            self.optionalNumber = optionalNumber
            self.optionalBool = optionalBool
        }

        enum CodingKeys: String, CodingKey {
            case optionalString = "optional_string"
            case optionalNumber = "optional_number"
            case optionalBool = "optional_bool"
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.optionalString = try container.decodeIfPresent(String.self, forKey: .optionalString)
            self.optionalNumber = try container.decodeIfPresent(Int32.self, forKey: .optionalNumber)
            self.optionalBool = try container.decodeIfPresent(Bool.self, forKey: .optionalBool)
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.optionalString, forKey: .optionalString)
            try container.encode(self.optionalNumber, forKey: .optionalNumber)
            try container.encode(self.optionalBool, forKey: .optionalBool)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Hashable, Equatable, Sendable, Codable {
        public var stringToInt: [String: Int32]
        public var intToBool: [Int32: Bool]

        public init(stringToInt: [String: Int32], intToBool: [Int32: Bool]) {
            self.stringToInt = stringToInt
            self.intToBool = intToBool
        }

        enum CodingKeys: String, CodingKey {
            case stringToInt = "string_to_int"
            case intToBool = "int_to_bool"
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.stringToInt = try container.decode([String: Int32].self, forKey: .stringToInt)
            self.intToBool = try { () throws -> [Int32: Bool] in
                let nested0 = try container.nestedContainer(keyedBy: Serde.JsonKey.self, forKey: .intToBool)
                var result0: [Int32: Bool] = [:]
                for key0 in nested0.allKeys {
                    let mapKey0 = try Serde.jsonMapKey(key0.stringValue, as: Int32.self)
                    result0.updateValue(try nested0.decode(Bool.self, forKey: key0), forKey: mapKey0)
                }
                return result0
            }()
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.stringToInt, forKey: .stringToInt)
            do {
                var nested0 = container.nestedContainer(keyedBy: Serde.JsonKey.self, forKey: .intToBool)
                for (key0, value0) in self.intToBool {
                    let objectKey0 = Serde.JsonKey(try Serde.jsonMapKey(key0))
                    try nested0.encode(value0, forKey: objectKey0)
                }
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Hashable, Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case optionalList = "optional_list"
            case listOfOptionals = "list_of_optionals"
            case mapToList = "map_to_list"
            case optionalMap = "optional_map"
            case complex
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.optionalList = try container.decodeIfPresent([String].self, forKey: .optionalList)
            self.listOfOptionals = try container.decode([Int32?].self, forKey: .listOfOptionals)
            self.mapToList = try container.decode([String: [Bool]].self, forKey: .mapToList)
            self.optionalMap = try container.decodeIfPresent([String: Int32].self, forKey: .optionalMap)
            self.complex = try container.decode([[String: [Bool]]?].self, forKey: .complex)
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.optionalList, forKey: .optionalList)
            try container.encode(self.listOfOptionals, forKey: .listOfOptionals)
            try container.encode(self.mapToList, forKey: .mapToList)
            try container.encode(self.optionalMap, forKey: .optionalMap)
            try container.encode(self.complex, forKey: .complex)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Hashable, Equatable, Sendable, Codable {
        public var fixedArray: [Int32]
        public var byteArray: [UInt8]
        public var stringArray: [String]

        public init(fixedArray: [Int32], byteArray: [UInt8], stringArray: [String]) {
            self.fixedArray = fixedArray
            self.byteArray = byteArray
            self.stringArray = stringArray
        }

        enum CodingKeys: String, CodingKey {
            case fixedArray = "fixed_array"
            case byteArray = "byte_array"
            case stringArray = "string_array"
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.fixedArray = try { () throws -> [Int32] in
                var nested0 = try container.nestedUnkeyedContainer(forKey: .fixedArray)
                var result0: [Int32] = []
                for _ in 0..<5 {
                    guard !nested0.isAtEnd else {
                        throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too few elements for [Int32; 5]")
                    }
                    result0.append(try nested0.decode(Int32.self))
                }
                guard nested0.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too many elements for [Int32; 5]")
                }
                return result0
            }()
            self.byteArray = try { () throws -> [UInt8] in
                var nested0 = try container.nestedUnkeyedContainer(forKey: .byteArray)
                var result0: [UInt8] = []
                for _ in 0..<32 {
                    guard !nested0.isAtEnd else {
                        throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too few elements for [UInt8; 32]")
                    }
                    result0.append(try nested0.decode(UInt8.self))
                }
                guard nested0.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too many elements for [UInt8; 32]")
                }
                return result0
            }()
            self.stringArray = try { () throws -> [String] in
                var nested0 = try container.nestedUnkeyedContainer(forKey: .stringArray)
                var result0: [String] = []
                for _ in 0..<3 {
                    guard !nested0.isAtEnd else {
                        throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too few elements for [String; 3]")
                    }
                    result0.append(try nested0.decode(String.self))
                }
                guard nested0.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too many elements for [String; 3]")
                }
                return result0
            }()
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.fixedArray, forKey: .fixedArray)
            try container.encode(self.byteArray, forKey: .byteArray)
            try container.encode(self.stringArray, forKey: .stringArray)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Hashable, Equatable, Sendable, Codable {
        public var stringToInt: [String: Int32]
        public var intToBool: [Int32: Bool]

        public init(stringToInt: [String: Int32], intToBool: [Int32: Bool]) {
            self.stringToInt = stringToInt
            self.intToBool = intToBool
        }

        enum CodingKeys: String, CodingKey {
            case stringToInt = "string_to_int"
            case intToBool = "int_to_bool"
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.stringToInt = try container.decode([String: Int32].self, forKey: .stringToInt)
            self.intToBool = try { () throws -> [Int32: Bool] in
                let nested0 = try container.nestedContainer(keyedBy: Serde.JsonKey.self, forKey: .intToBool)
                var result0: [Int32: Bool] = [:]
                for key0 in nested0.allKeys {
                    let mapKey0 = try Serde.jsonMapKey(key0.stringValue, as: Int32.self)
                    result0.updateValue(try nested0.decode(Bool.self, forKey: key0), forKey: mapKey0)
                }
                return result0
            }()
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.stringToInt, forKey: .stringToInt)
            do {
                var nested0 = container.nestedContainer(keyedBy: Serde.JsonKey.self, forKey: .intToBool)
                for (key0, value0) in self.intToBool {
                    let objectKey0 = Serde.JsonKey(try Serde.jsonMapKey(key0))
                    try nested0.encode(value0, forKey: objectKey0)
                }
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Hashable, Equatable, Sendable, Codable {
        public var stringSet: Set<String>
        public var intSet: Set<Int32>

        public init(stringSet: Set<String>, intSet: Set<Int32>) {
            self.stringSet = stringSet
            self.intSet = intSet
        }

        enum CodingKeys: String, CodingKey {
            case stringSet = "string_set"
            case intSet = "int_set"
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Hashable, Equatable, Sendable, Codable {
        public var stringSet: Set<String>
        public var intSet: Set<Int32>

        public init(stringSet: Set<String>, intSet: Set<Int32>) {
            self.stringSet = stringSet
            self.intSet = intSet
        }

        enum CodingKeys: String, CodingKey {
            case stringSet = "string_set"
            case intSet = "int_set"
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Hashable, Equatable, Sendable, Codable {
        public var boxedString: String
        public var boxedInt: Int32

        public init(boxedString: String, boxedInt: Int32) {
            self.boxedString = boxedString
            self.boxedInt = boxedInt
        }

        enum CodingKeys: String, CodingKey {
            case boxedString = "boxed_string"
            case boxedInt = "boxed_int"
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Hashable, Equatable, Sendable, Codable {
        public var rcString: String
        public var rcInt: Int32

        public init(rcString: String, rcInt: Int32) {
            self.rcString = rcString
            self.rcInt = rcInt
        }

        enum CodingKeys: String, CodingKey {
            case rcString = "rc_string"
            case rcInt = "rc_int"
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Hashable, Equatable, Sendable, Codable {
        public var arcString: String
        public var arcInt: Int32

        public init(arcString: String, arcInt: Int32) {
            self.arcString = arcString
            self.arcInt = arcInt
        }

        enum CodingKeys: String, CodingKey {
            case arcString = "arc_string"
            case arcInt = "arc_int"
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Hashable, Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case vecOfSets = "vec_of_sets"
            case optionalBtree = "optional_btree"
            case boxedVec = "boxed_vec"
            case arcOption = "arc_option"
            case arrayOfBoxes = "array_of_boxes"
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.vecOfSets = try container.decode([Set<String>].self, forKey: .vecOfSets)
            self.optionalBtree = try container.decodeIfPresent([String: Int32].self, forKey: .optionalBtree)
            self.boxedVec = try container.decode([String].self, forKey: .boxedVec)
            self.arcOption = try container.decodeIfPresent(String.self, forKey: .arcOption)
            self.arrayOfBoxes = try { () throws -> [Int32] in
                var nested0 = try container.nestedUnkeyedContainer(forKey: .arrayOfBoxes)
                var result0: [Int32] = []
                for _ in 0..<3 {
                    guard !nested0.isAtEnd else {
                        throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too few elements for [Int32; 3]")
                    }
                    result0.append(try nested0.decode(Int32.self))
                }
                guard nested0.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too many elements for [Int32; 3]")
                }
                return result0
            }()
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.vecOfSets, forKey: .vecOfSets)
            try container.encode(self.optionalBtree, forKey: .optionalBtree)
            try container.encode(self.boxedVec, forKey: .boxedVec)
            try container.encode(self.arcOption, forKey: .arcOption)
            try container.encode(self.arrayOfBoxes, forKey: .arrayOfBoxes)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct MyStruct: Hashable, Equatable, Sendable, Codable {
        public var data: [UInt8]
        public var name: String
        public var header: [UInt8]

        public init(data: [UInt8], name: String, header: [UInt8]) {
            self.data = data
            self.name = name
            self.header = header
        }

        enum CodingKeys: String, CodingKey {
            case data
            case name
            case header
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Hashable, Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case data
            case name
            case header
            case optionalBytes = "optional_bytes"
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.data = try container.decode([UInt8].self, forKey: .data)
            self.name = try container.decode(String.self, forKey: .name)
            self.header = try container.decode([UInt8].self, forKey: .header)
            self.optionalBytes = try container.decodeIfPresent([UInt8].self, forKey: .optionalBytes)
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.data, forKey: .data)
            try container.encode(self.name, forKey: .name)
            try container.encode(self.header, forKey: .header)
            try container.encode(self.optionalBytes, forKey: .optionalBytes)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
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
        child: Child,
    }

    let actual = emit!(Parent as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct Parent: Hashable, Equatable, Sendable, Codable {
        public var child: Test.Child

        public init(child: Test.Child) {
            self.child = child
        }

        enum CodingKeys: String, CodingKey {
            case child
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Parent {
            return try Serde.jsonDeserialize(Parent.self, from: input)
        }
    }

    public struct Child: Hashable, Equatable, Sendable, Codable {
        public var test: String

        public init(test: String) {
            self.test = test
        }

        enum CodingKeys: String, CodingKey {
            case test
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Child {
            return try Serde.jsonDeserialize(Child.self, from: input)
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

    let actual = emit!(KeywordFields as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct KeywordFields: Hashable, Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case `default`
            case `in`
            case object
            case `import`
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> KeywordFields {
            return try Serde.jsonDeserialize(KeywordFields.self, from: input)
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

    let actual = emit!(KeywordEnum as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum KeywordEnum: Hashable, Equatable, Sendable, Codable {
        case `default`
        case `switch`(String)
        case `where`(`in`: Int32, `default`: String)

        enum CodingKeys: String, CodingKey {
            case `default` = "Default"
            case `switch` = "Switch"
            case `where` = "Where"
        }

        enum WhereCodingKeys: String, CodingKey {
            case `in`
            case `default`
        }

        public init(from decoder: Decoder) throws {
            if let container = try? decoder.singleValueContainer(), let name = try? container.decode(String.self) {
                switch name {
                case "Default":
                    self = .`default`
                default:
                    throw DecodingError.dataCorruptedError(in: container, debugDescription: "Unknown variant \(name) for KeywordEnum")
                }
                return
            }
            let container = try decoder.container(keyedBy: CodingKeys.self)
            guard container.allKeys.count == 1, let key = container.allKeys.first else {
                throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "Expected exactly one variant of KeywordEnum"))
            }
            switch key {
            case .`default`:
                self = .`default`
            case .`switch`:
                self = .`switch`(
                    try container.decode(String.self, forKey: .`switch`)
                )
            case .`where`:
                let nested = try container.nestedContainer(keyedBy: WhereCodingKeys.self, forKey: .`where`)
                self = .`where`(
                    in: try nested.decode(Int32.self, forKey: .`in`),
                    default: try nested.decode(String.self, forKey: .`default`)
                )
            }
        }

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .`default`:
                var container = encoder.singleValueContainer()
                try container.encode("Default")
            case .`switch`(let payload0):
                var container = encoder.container(keyedBy: CodingKeys.self)
                try container.encode(payload0, forKey: .`switch`)
            case .`where`(let payload0, let payload1):
                var container = encoder.container(keyedBy: CodingKeys.self)
                var nested = container.nestedContainer(keyedBy: WhereCodingKeys.self, forKey: .`where`)
                try nested.encode(payload0, forKey: .`in`)
                try nested.encode(payload1, forKey: .`default`)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> KeywordEnum {
            return try Serde.jsonDeserialize(KeywordEnum.self, from: input)
        }
    }
    "#);
}

#[test]
fn internally_tagged_enum() {
    #[derive(Facet)]
    struct Point {
        x: i32,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    #[facet(tag = "type")]
    enum MyEnum {
        Unit,
        Wrapped(Point),
        Scalar(u8),
        Struct { field: bool },
    }

    let actual = emit!(MyEnum as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum MyEnum: Hashable, Equatable, Sendable, Codable {
        case unit
        case wrapped(Point)
        case scalar(UInt8)
        case `struct`(field: Bool)

        enum StructCodingKeys: String, CodingKey {
            case field
        }

        public init(from decoder: Decoder) throws {
            let tagContainer = try decoder.container(keyedBy: Serde.JsonKey.self)
            let tag = try tagContainer.decode(String.self, forKey: Serde.JsonKey("type"))
            switch tag {
            case "Unit":
                self = .unit
            case "Wrapped":
                self = .wrapped(
                    try Point(from: Serde.jsonUntagged(decoder, tag: "type"))
                )
            case "Scalar":
                throw DecodingError.dataCorruptedError(forKey: Serde.JsonKey("type"), in: tagContainer, debugDescription: "MyEnum.Scalar cannot be internally tagged: its payload is not written as an object")
            case "Struct":
                let nested = try decoder.container(keyedBy: StructCodingKeys.self)
                self = .`struct`(
                    field: try nested.decode(Bool.self, forKey: .field)
                )
            default:
                throw DecodingError.dataCorruptedError(forKey: Serde.JsonKey("type"), in: tagContainer, debugDescription: "Unknown variant \(tag) for MyEnum")
            }
        }

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .unit:
                var tagContainer = encoder.container(keyedBy: Serde.JsonKey.self)
                try tagContainer.encode("Unit", forKey: Serde.JsonKey("type"))
            case .wrapped(let payload0):
                var tagContainer = encoder.container(keyedBy: Serde.JsonKey.self)
                try tagContainer.encode("Wrapped", forKey: Serde.JsonKey("type"))
                try payload0.encode(to: encoder)
            case .scalar:
                throw EncodingError.invalidValue(self, .init(codingPath: encoder.codingPath, debugDescription: "MyEnum.Scalar cannot be internally tagged: its payload is not written as an object"))
            case .`struct`(let payload0):
                var tagContainer = encoder.container(keyedBy: Serde.JsonKey.self)
                try tagContainer.encode("Struct", forKey: Serde.JsonKey("type"))
                var nested = encoder.container(keyedBy: StructCodingKeys.self)
                try nested.encode(payload0, forKey: .field)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyEnum {
            return try Serde.jsonDeserialize(MyEnum.self, from: input)
        }
    }

    public struct Point: Hashable, Equatable, Sendable, Codable {
        public var x: Int32

        public init(x: Int32) {
            self.x = x
        }

        enum CodingKeys: String, CodingKey {
            case x
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Point {
            return try Serde.jsonDeserialize(Point.self, from: input)
        }
    }
    "#);
}

/// Pins the payload kinds for which `is_object_like` guesses from the `Format`
/// alone. `serde_json` refuses a newtype struct over a primitive and a tuple
/// struct. It removes the tag before it reads a map. It writes a unit variant of
/// an externally tagged enum as `{"tag":…,"Variant":null}`.
#[test]
fn internally_tagged_enum_payload_kinds() {
    #[derive(Facet)]
    struct NewTypeOverPrimitive(u8);

    #[derive(Facet)]
    struct TupleStruct(u8, i16);

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum External {
        Plain,
        Wrapped(u8),
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum AllUnit {
        Low,
        High,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    #[facet(tag = "type")]
    enum MyEnum {
        Map(BTreeMap<String, u32>),
        NewTypeOverPrimitive(NewTypeOverPrimitive),
        TupleStruct(TupleStruct),
        External(External),
        AllUnit(AllUnit),
        Optional(Option<u8>),
    }

    let actual = emit!(MyEnum as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum AllUnit: Hashable, Equatable, Sendable, Codable {
        case low
        case high

        enum CodingKeys: String, CodingKey {
            case low = "Low"
            case high = "High"
        }

        public init(from decoder: Decoder) throws {
            if let container = try? decoder.singleValueContainer(), let name = try? container.decode(String.self) {
                switch name {
                case "Low":
                    self = .low
                case "High":
                    self = .high
                default:
                    throw DecodingError.dataCorruptedError(in: container, debugDescription: "Unknown variant \(name) for AllUnit")
                }
                return
            }
            let container = try decoder.container(keyedBy: CodingKeys.self)
            guard container.allKeys.count == 1, let key = container.allKeys.first else {
                throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "Expected exactly one variant of AllUnit"))
            }
            switch key {
            case .low:
                self = .low
            case .high:
                self = .high
            }
        }

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .low:
                var container = encoder.singleValueContainer()
                try container.encode("Low")
            case .high:
                var container = encoder.singleValueContainer()
                try container.encode("High")
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> AllUnit {
            return try Serde.jsonDeserialize(AllUnit.self, from: input)
        }
    }

    indirect public enum External: Hashable, Equatable, Sendable, Codable {
        case plain
        case wrapped(UInt8)

        enum CodingKeys: String, CodingKey {
            case plain = "Plain"
            case wrapped = "Wrapped"
        }

        public init(from decoder: Decoder) throws {
            if let container = try? decoder.singleValueContainer(), let name = try? container.decode(String.self) {
                switch name {
                case "Plain":
                    self = .plain
                default:
                    throw DecodingError.dataCorruptedError(in: container, debugDescription: "Unknown variant \(name) for External")
                }
                return
            }
            let container = try decoder.container(keyedBy: CodingKeys.self)
            guard container.allKeys.count == 1, let key = container.allKeys.first else {
                throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "Expected exactly one variant of External"))
            }
            switch key {
            case .plain:
                self = .plain
            case .wrapped:
                self = .wrapped(
                    try container.decode(UInt8.self, forKey: .wrapped)
                )
            }
        }

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .plain:
                var container = encoder.singleValueContainer()
                try container.encode("Plain")
            case .wrapped(let payload0):
                var container = encoder.container(keyedBy: CodingKeys.self)
                try container.encode(payload0, forKey: .wrapped)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> External {
            return try Serde.jsonDeserialize(External.self, from: input)
        }
    }

    indirect public enum MyEnum: Hashable, Equatable, Sendable, Codable {
        case map([String: UInt32])
        case newTypeOverPrimitive(NewTypeOverPrimitive)
        case tupleStruct(TupleStruct)
        case external(External)
        case allUnit(AllUnit)
        case optional(UInt8?)

        public init(from decoder: Decoder) throws {
            let tagContainer = try decoder.container(keyedBy: Serde.JsonKey.self)
            let tag = try tagContainer.decode(String.self, forKey: Serde.JsonKey("type"))
            switch tag {
            case "Map":
                self = .map(
                    try { () throws -> [String: UInt32] in
                        let nested0 = try decoder.container(keyedBy: Serde.JsonKey.self)
                        var result0: [String: UInt32] = [:]
                        for key0 in nested0.allKeys where key0.stringValue != "type" {
                            let mapKey0 = key0.stringValue
                            result0.updateValue(try nested0.decode(UInt32.self, forKey: key0), forKey: mapKey0)
                        }
                        return result0
                    }()
                )
            case "NewTypeOverPrimitive":
                throw DecodingError.dataCorruptedError(forKey: Serde.JsonKey("type"), in: tagContainer, debugDescription: "MyEnum.NewTypeOverPrimitive cannot be internally tagged: its payload is not written as an object")
            case "TupleStruct":
                throw DecodingError.dataCorruptedError(forKey: Serde.JsonKey("type"), in: tagContainer, debugDescription: "MyEnum.TupleStruct cannot be internally tagged: its payload is not written as an object")
            case "External":
                self = .external(
                    try External(from: Serde.jsonUntagged(decoder, tag: "type"))
                )
            case "AllUnit":
                self = .allUnit(
                    try AllUnit(from: Serde.jsonUntagged(decoder, tag: "type"))
                )
            case "Optional":
                throw DecodingError.dataCorruptedError(forKey: Serde.JsonKey("type"), in: tagContainer, debugDescription: "MyEnum.Optional cannot be internally tagged: its payload is not written as an object")
            default:
                throw DecodingError.dataCorruptedError(forKey: Serde.JsonKey("type"), in: tagContainer, debugDescription: "Unknown variant \(tag) for MyEnum")
            }
        }

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .map(let payload0):
                var tagContainer = encoder.container(keyedBy: Serde.JsonKey.self)
                try tagContainer.encode("Map", forKey: Serde.JsonKey("type"))
                try payload0.encode(to: encoder)
            case .newTypeOverPrimitive:
                throw EncodingError.invalidValue(self, .init(codingPath: encoder.codingPath, debugDescription: "MyEnum.NewTypeOverPrimitive cannot be internally tagged: its payload is not written as an object"))
            case .tupleStruct:
                throw EncodingError.invalidValue(self, .init(codingPath: encoder.codingPath, debugDescription: "MyEnum.TupleStruct cannot be internally tagged: its payload is not written as an object"))
            case .external(let payload0):
                var tagContainer = encoder.container(keyedBy: Serde.JsonKey.self)
                try tagContainer.encode("External", forKey: Serde.JsonKey("type"))
                switch payload0 {
                case .plain:
                    try tagContainer.encodeNil(forKey: Serde.JsonKey("Plain"))
                default:
                    try payload0.encode(to: encoder)
                }
            case .allUnit(let payload0):
                var tagContainer = encoder.container(keyedBy: Serde.JsonKey.self)
                try tagContainer.encode("AllUnit", forKey: Serde.JsonKey("type"))
                switch payload0 {
                case .low:
                    try tagContainer.encodeNil(forKey: Serde.JsonKey("Low"))
                case .high:
                    try tagContainer.encodeNil(forKey: Serde.JsonKey("High"))
                }
            case .optional:
                throw EncodingError.invalidValue(self, .init(codingPath: encoder.codingPath, debugDescription: "MyEnum.Optional cannot be internally tagged: its payload is not written as an object"))
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyEnum {
            return try Serde.jsonDeserialize(MyEnum.self, from: input)
        }
    }

    public struct NewTypeOverPrimitive: Hashable, Equatable, Sendable, Codable {
        public var value: UInt8

        public init(value: UInt8) {
            self.value = value
        }

        public init(from decoder: Decoder) throws {
            self.value = try decoder.singleValueContainer().decode(UInt8.self)
        }

        public func encode(to encoder: Encoder) throws {
            var single0 = encoder.singleValueContainer()
            try single0.encode(self.value)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> NewTypeOverPrimitive {
            return try Serde.jsonDeserialize(NewTypeOverPrimitive.self, from: input)
        }
    }

    public struct TupleStruct: Hashable, Equatable, Sendable, Codable {
        public var field0: UInt8
        public var field1: Int16

        public init(field0: UInt8, field1: Int16) {
            self.field0 = field0
            self.field1 = field1
        }

        public init(from decoder: Decoder) throws {
            var container = try decoder.unkeyedContainer()
            self.field0 = try container.decode(UInt8.self)
            self.field1 = try container.decode(Int16.self)
            guard container.isAtEnd else {
                throw DecodingError.dataCorruptedError(in: container, debugDescription: "Too many elements for TupleStruct")
            }
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.unkeyedContainer()
            try container.encode(self.field0)
            try container.encode(self.field1)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> TupleStruct {
            return try Serde.jsonDeserialize(TupleStruct.self, from: input)
        }
    }
    "#);
}

#[test]
fn adjacently_tagged_enum() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    #[facet(tag = "t", content = "c")]
    enum MyEnum {
        Unit,
        NewType(Option<char>),
        Tuple(u8, String),
        Struct { field: bool },
    }

    let actual = emit!(MyEnum as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum MyEnum: Hashable, Equatable, Sendable, Codable {
        case unit
        case newType(Character?)
        case tuple(UInt8, String)
        case `struct`(field: Bool)

        enum StructCodingKeys: String, CodingKey {
            case field
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: Serde.JsonKey.self)
            let tag = try container.decode(String.self, forKey: Serde.JsonKey("t"))
            switch tag {
            case "Unit":
                self = .unit
            case "NewType":
                self = .newType(
                    try { () throws -> Character? in
                        guard container.contains(Serde.JsonKey("c")), try !container.decodeNil(forKey: Serde.JsonKey("c")) else { return nil }
                        return try container.decode(Serde.JsonChar.Scalar.self, forKey: Serde.JsonKey("c")).value
                    }()
                )
            case "Tuple":
                var nested = try container.nestedUnkeyedContainer(forKey: Serde.JsonKey("c"))
                self = .tuple(
                    try nested.decode(UInt8.self),
                    try nested.decode(String.self)
                )
                guard nested.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested, debugDescription: "Too many elements for MyEnum.Tuple")
                }
            case "Struct":
                let nested = try container.nestedContainer(keyedBy: StructCodingKeys.self, forKey: Serde.JsonKey("c"))
                self = .`struct`(
                    field: try nested.decode(Bool.self, forKey: .field)
                )
            default:
                throw DecodingError.dataCorruptedError(forKey: Serde.JsonKey("t"), in: container, debugDescription: "Unknown variant \(tag) for MyEnum")
            }
        }

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .unit:
                var container = encoder.container(keyedBy: Serde.JsonKey.self)
                try container.encode("Unit", forKey: Serde.JsonKey("t"))
            case .newType(let payload0):
                var container = encoder.container(keyedBy: Serde.JsonKey.self)
                try container.encode("NewType", forKey: Serde.JsonKey("t"))
                if let value0 = payload0 {
                    try container.encode(Serde.JsonChar.Scalar(value0), forKey: Serde.JsonKey("c"))
                } else {
                    try container.encodeNil(forKey: Serde.JsonKey("c"))
                }
            case .tuple(let payload0, let payload1):
                var container = encoder.container(keyedBy: Serde.JsonKey.self)
                try container.encode("Tuple", forKey: Serde.JsonKey("t"))
                var nested = container.nestedUnkeyedContainer(forKey: Serde.JsonKey("c"))
                try nested.encode(payload0)
                try nested.encode(payload1)
            case .`struct`(let payload0):
                var container = encoder.container(keyedBy: Serde.JsonKey.self)
                try container.encode("Struct", forKey: Serde.JsonKey("t"))
                var nested = container.nestedContainer(keyedBy: StructCodingKeys.self, forKey: Serde.JsonKey("c"))
                try nested.encode(payload0, forKey: .field)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyEnum {
            return try Serde.jsonDeserialize(MyEnum.self, from: input)
        }
    }
    "#);
}

#[test]
fn struct_with_values_swift_codes_differently() {
    #[derive(Facet)]
    #[allow(clippy::option_option)]
    struct MyStruct {
        unit: (),
        letter: char,
        pair: (u8, Option<char>),
        by_int: BTreeMap<u32, Vec<()>>,
        big: u128,
        maybe: Option<Option<u8>>,
    }

    let actual = emit!(MyStruct as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct MyStruct: Sendable, Codable {
        public var unit: Void
        public var letter: Character
        public var pair: (UInt8, Character?)
        public var byInt: [UInt32: [Void]]
        public var big: UInt128
        public var maybe: UInt8??

        public init(unit: Void, letter: Character, pair: (UInt8, Character?), byInt: [UInt32: [Void]], big: UInt128, maybe: UInt8??) {
            self.unit = unit
            self.letter = letter
            self.pair = pair
            self.byInt = byInt
            self.big = big
            self.maybe = maybe
        }

        enum CodingKeys: String, CodingKey {
            case unit
            case letter
            case pair
            case byInt = "by_int"
            case big
            case maybe
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.unit = try container.decode(Serde.JsonUnit.self, forKey: .unit).value
            self.letter = try container.decode(Serde.JsonChar.Scalar.self, forKey: .letter).value
            self.pair = try { () throws -> (UInt8, Character?) in
                var nested0 = try container.nestedUnkeyedContainer(forKey: .pair)
                let result0: (UInt8, Character?) = (
                    try nested0.decode(UInt8.self),
                    try { () throws -> Character? in
                        guard try !nested0.decodeNil() else { return nil }
                        return try nested0.decode(Serde.JsonChar.Scalar.self).value
                    }()
                )
                guard nested0.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too many elements for (UInt8, Character?)")
                }
                return result0
            }()
            self.byInt = try { () throws -> [UInt32: [Void]] in
                let nested0 = try container.nestedContainer(keyedBy: Serde.JsonKey.self, forKey: .byInt)
                var result0: [UInt32: [Void]] = [:]
                for key0 in nested0.allKeys {
                    let mapKey0 = try Serde.jsonMapKey(key0.stringValue, as: UInt32.self)
                    result0.updateValue(try { () throws -> [Void] in
                        var nested1 = try nested0.nestedUnkeyedContainer(forKey: key0)
                        var result1: [Void] = []
                        while !nested1.isAtEnd {
                            result1.append(try nested1.decode(Serde.JsonUnit.self).value)
                        }
                        return result1
                    }(), forKey: mapKey0)
                }
                return result0
            }()
            self.big = try container.decode(UInt128.self, forKey: .big)
            self.maybe = try container.decodeIfPresent(UInt8?.self, forKey: .maybe)
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(Serde.JsonUnit(), forKey: .unit)
            try container.encode(Serde.JsonChar.Scalar(self.letter), forKey: .letter)
            do {
                var nested0 = container.nestedUnkeyedContainer(forKey: .pair)
                try nested0.encode(self.pair.0)
                if let value1 = self.pair.1 {
                    try nested0.encode(Serde.JsonChar.Scalar(value1))
                } else {
                    try nested0.encodeNil()
                }
            }
            do {
                var nested0 = container.nestedContainer(keyedBy: Serde.JsonKey.self, forKey: .byInt)
                for (key0, value0) in self.byInt {
                    let objectKey0 = Serde.JsonKey(try Serde.jsonMapKey(key0))
                    do {
                        var nested1 = nested0.nestedUnkeyedContainer(forKey: objectKey0)
                        for _ in value0 {
                            try nested1.encode(Serde.JsonUnit())
                        }
                    }
                }
            }
            try container.encode(self.big, forKey: .big)
            try container.encode(self.maybe, forKey: .maybe)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> MyStruct {
            return try Serde.jsonDeserialize(MyStruct.self, from: input)
        }
    }
    "#);
}

#[test]
fn recursive_struct() {
    #[derive(Facet)]
    struct Node {
        value: u32,
        next: Option<Box<Node>>,
    }

    let actual = emit!(Node as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct Node: Hashable, Equatable, Sendable, Codable {
        public var value: UInt32
        public var next: Node? {
            get { switch _next { case .value(let value): return value } }
            set { _next = .value(newValue) }
        }
        private var _next: Box_next
        private indirect enum Box_next: Hashable, Equatable, Sendable {
            case value(Node?)
        }

        public init(value: UInt32, next: Node?) {
            self.value = value
            self._next = .value(next)
        }

        enum CodingKeys: String, CodingKey {
            case value
            case next
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.value = try container.decode(UInt32.self, forKey: .value)
            self._next = .value(try container.decodeIfPresent(Node.self, forKey: .next))
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.value, forKey: .value)
            try container.encode(self.next, forKey: .next)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Node {
            return try Serde.jsonDeserialize(Node.self, from: input)
        }
    }
    ");
}

/// A one-element tuple is declared as its element but written as a
/// one-element array, as `serde_json` does (#357).
#[test]
fn one_element_tuples_are_one_element_arrays() {
    #[derive(Facet)]
    #[allow(dead_code)]
    struct Singles {
        number: (u8,),
        text: (String,),
        list: Vec<(u8,)>,
        maybe_text: Option<(String,)>,
        nested: ((u8,), u16),
    }

    let actual = emit!(Singles as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct Singles: Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case number
            case text
            case list
            case maybeText = "maybe_text"
            case nested
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.number = try { () throws -> UInt8 in
                var nested0 = try container.nestedUnkeyedContainer(forKey: .number)
                let result0: UInt8 = try nested0.decode(UInt8.self)
                guard nested0.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too many elements for (UInt8,)")
                }
                return result0
            }()
            self.text = try { () throws -> String in
                var nested0 = try container.nestedUnkeyedContainer(forKey: .text)
                let result0: String = try nested0.decode(String.self)
                guard nested0.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too many elements for (String,)")
                }
                return result0
            }()
            self.list = try { () throws -> [UInt8] in
                var nested0 = try container.nestedUnkeyedContainer(forKey: .list)
                var result0: [UInt8] = []
                while !nested0.isAtEnd {
                    result0.append(try { () throws -> UInt8 in
                        var nested1 = try nested0.nestedUnkeyedContainer()
                        let result1: UInt8 = try nested1.decode(UInt8.self)
                        guard nested1.isAtEnd else {
                            throw DecodingError.dataCorruptedError(in: nested1, debugDescription: "Too many elements for (UInt8,)")
                        }
                        return result1
                    }())
                }
                return result0
            }()
            self.maybeText = try { () throws -> String? in
                guard container.contains(.maybeText), try !container.decodeNil(forKey: .maybeText) else { return nil }
                return try { () throws -> String in
                    var nested1 = try container.nestedUnkeyedContainer(forKey: .maybeText)
                    let result1: String = try nested1.decode(String.self)
                    guard nested1.isAtEnd else {
                        throw DecodingError.dataCorruptedError(in: nested1, debugDescription: "Too many elements for (String,)")
                    }
                    return result1
                }()
            }()
            self.nested = try { () throws -> (UInt8, UInt16) in
                var nested0 = try container.nestedUnkeyedContainer(forKey: .nested)
                let result0: (UInt8, UInt16) = (
                    try { () throws -> UInt8 in
                        var nested1 = try nested0.nestedUnkeyedContainer()
                        let result1: UInt8 = try nested1.decode(UInt8.self)
                        guard nested1.isAtEnd else {
                            throw DecodingError.dataCorruptedError(in: nested1, debugDescription: "Too many elements for (UInt8,)")
                        }
                        return result1
                    }(),
                    try nested0.decode(UInt16.self)
                )
                guard nested0.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too many elements for (UInt8, UInt16)")
                }
                return result0
            }()
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            do {
                var nested0 = container.nestedUnkeyedContainer(forKey: .number)
                try nested0.encode(self.number)
            }
            do {
                var nested0 = container.nestedUnkeyedContainer(forKey: .text)
                try nested0.encode(self.text)
            }
            do {
                var nested0 = container.nestedUnkeyedContainer(forKey: .list)
                for item0 in self.list {
                    do {
                        var nested1 = nested0.nestedUnkeyedContainer()
                        try nested1.encode(item0)
                    }
                }
            }
            if let value0 = self.maybeText {
                do {
                    var nested1 = container.nestedUnkeyedContainer(forKey: .maybeText)
                    try nested1.encode(value0)
                }
            } else {
                try container.encodeNil(forKey: .maybeText)
            }
            do {
                var nested0 = container.nestedUnkeyedContainer(forKey: .nested)
                do {
                    var nested1 = nested0.nestedUnkeyedContainer()
                    try nested1.encode(self.nested.0)
                }
                try nested0.encode(self.nested.1)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Singles {
            return try Serde.jsonDeserialize(Singles.self, from: input)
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

/// An enum with no variants left throws when it decodes, and its `encode`
/// switches over no cases.
#[test]
fn enum_with_only_skipped_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Vacant {
        #[facet(skip)]
        Hidden,
    }

    let actual = emit!(Vacant as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    indirect public enum Vacant: Hashable, Equatable, Sendable, Codable {

        public init(from decoder: Decoder) throws {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "Vacant has no variants"))
        }

        public func encode(to encoder: Encoder) throws {
            switch self {}
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Vacant {
            return try Serde.jsonDeserialize(Vacant.self, from: input)
        }
    }
    "#);
}

// ---------------------------------------------------------------------------
// Value-type cycles and boxes (#309)
// ---------------------------------------------------------------------------
//
// A box is not `Codable`. So each struct with a member in a box gets
// hand-written `init(from:)` and `encode(to:)`.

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

    let actual = emit!(A as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct A: Hashable, Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case name
            case b
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.name = try container.decode(String.self, forKey: .name)
            self._b = .value(try container.decodeIfPresent(B.self, forKey: .b))
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.name, forKey: .name)
            try container.encode(self.b, forKey: .b)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> A {
            return try Serde.jsonDeserialize(A.self, from: input)
        }
    }

    public struct B: Hashable, Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case id
            case a
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self.id = try container.decode(UInt32.self, forKey: .id)
            self._a = .value(try container.decode(A.self, forKey: .a))
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.id, forKey: .id)
            try container.encode(self.a, forKey: .a)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> B {
            return try Serde.jsonDeserialize(B.self, from: input)
        }
    }
    ");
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

    let actual = emit!(A as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct A: Hashable, Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case b
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self._b = .value(try container.decode(B.self, forKey: .b))
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.b, forKey: .b)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> A {
            return try Serde.jsonDeserialize(A.self, from: input)
        }
    }

    public struct B: Hashable, Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case c
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self._c = .value(try container.decode(C.self, forKey: .c))
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.c, forKey: .c)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> B {
            return try Serde.jsonDeserialize(B.self, from: input)
        }
    }

    public struct C: Hashable, Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case a
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self._a = .value(try container.decodeIfPresent(A.self, forKey: .a))
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.a, forKey: .a)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> C {
            return try Serde.jsonDeserialize(C.self, from: input)
        }
    }
    ");
}

/// A struct that holds itself through a tuple field.
#[test]
fn cycle_through_a_tuple_field() {
    #[derive(Facet)]
    struct P {
        pair: (u8, Option<Box<P>>),
    }

    let actual = emit!(P as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct P: Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case pair
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self._pair = .value(try { () throws -> (UInt8, P?) in
                var nested0 = try container.nestedUnkeyedContainer(forKey: .pair)
                let result0: (UInt8, P?) = (
                    try nested0.decode(UInt8.self),
                    try nested0.decode(P?.self)
                )
                guard nested0.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too many elements for (UInt8, P?)")
                }
                return result0
            }())
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            do {
                var nested0 = container.nestedUnkeyedContainer(forKey: .pair)
                try nested0.encode(self.pair.0)
                try nested0.encode(self.pair.1)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> P {
            return try Serde.jsonDeserialize(P.self, from: input)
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

    let actual = emit!(Q as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct Q: Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case pair
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self._pair = .value(try { () throws -> (UInt8, R?) in
                var nested0 = try container.nestedUnkeyedContainer(forKey: .pair)
                let result0: (UInt8, R?) = (
                    try nested0.decode(UInt8.self),
                    try nested0.decode(R?.self)
                )
                guard nested0.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too many elements for (UInt8, R?)")
                }
                return result0
            }())
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            do {
                var nested0 = container.nestedUnkeyedContainer(forKey: .pair)
                try nested0.encode(self.pair.0)
                try nested0.encode(self.pair.1)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Q {
            return try Serde.jsonDeserialize(Q.self, from: input)
        }

        public static func == (lhs: Q, rhs: Q) -> Bool {
            return lhs.pair == rhs.pair
        }
    }

    public struct R: Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case q
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self._q = .value(try container.decode(Q.self, forKey: .q))
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.q, forKey: .q)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> R {
            return try Serde.jsonDeserialize(R.self, from: input)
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

    let actual = emit!(A as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct A: Hashable, Equatable, Sendable, Codable {
        public var e: E

        public init(e: E) {
            self.e = e
        }

        enum CodingKeys: String, CodingKey {
            case e
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> A {
            return try Serde.jsonDeserialize(A.self, from: input)
        }
    }

    indirect public enum E: Hashable, Equatable, Sendable, Codable {
        case v(A)

        enum CodingKeys: String, CodingKey {
            case v = "V"
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            guard container.allKeys.count == 1, let key = container.allKeys.first else {
                throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "Expected exactly one variant of E"))
            }
            switch key {
            case .v:
                self = .v(
                    try container.decode(A.self, forKey: .v)
                )
            }
        }

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .v(let payload0):
                var container = encoder.container(keyedBy: CodingKeys.self)
                try container.encode(payload0, forKey: .v)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> E {
            return try Serde.jsonDeserialize(E.self, from: input)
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

    let actual = emit!(T as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct T: Hashable, Equatable, Sendable, Codable {
        public var children: [T]

        public init(children: [T]) {
            self.children = children
        }

        enum CodingKeys: String, CodingKey {
            case children
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> T {
            return try Serde.jsonDeserialize(T.self, from: input)
        }
    }
    ");
}

/// A dictionary is on the heap, so it breaks the cycle.
#[test]
fn cycle_broken_by_a_map() {
    #[derive(Facet)]
    struct M {
        children: BTreeMap<String, M>,
    }

    let actual = emit!(M as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct M: Hashable, Equatable, Sendable, Codable {
        public var children: [String: M]

        public init(children: [String: M]) {
            self.children = children
        }

        enum CodingKeys: String, CodingKey {
            case children
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> M {
            return try Serde.jsonDeserialize(M.self, from: input)
        }
    }
    ");
}

/// A field whose type has the same name as its struct, in another namespace,
/// is not a cycle. So the struct has no member in a box, and its coding is
/// synthesized.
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

    let actual = emit!(Foo as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @"

    public struct Foo: Hashable, Equatable, Sendable, Codable {
        public var other: Other.Foo

        public init(other: Other.Foo) {
            self.other = other
        }

        enum CodingKeys: String, CodingKey {
            case other
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Foo {
            return try Serde.jsonDeserialize(Foo.self, from: input)
        }
    }

    public struct Foo: Hashable, Equatable, Sendable, Codable {
        public var x: UInt8

        public init(x: UInt8) {
            self.x = x
        }

        enum CodingKeys: String, CodingKey {
            case x
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Foo {
            return try Serde.jsonDeserialize(Foo.self, from: input)
        }
    }
    ");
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

    let actual = emit!(N, S as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct M: Hashable, Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case n
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self._n = .value(try container.decode(N.self, forKey: .n))
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.n, forKey: .n)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> M {
            return try Serde.jsonDeserialize(M.self, from: input)
        }
    }

    public struct N: Hashable, Equatable, Sendable, Codable {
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

        public init(from decoder: Decoder) throws {
            self._value = .value(try decoder.singleValueContainer().decode(M?.self))
        }

        public func encode(to encoder: Encoder) throws {
            var single0 = encoder.singleValueContainer()
            try single0.encode(self.value)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> N {
            return try Serde.jsonDeserialize(N.self, from: input)
        }
    }

    public struct S: Hashable, Equatable, Sendable, Codable {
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

        public init(from decoder: Decoder) throws {
            var container = try decoder.unkeyedContainer()
            self.field0 = try container.decode(UInt8.self)
            self._field1 = .value(try container.decode(U?.self))
            guard container.isAtEnd else {
                throw DecodingError.dataCorruptedError(in: container, debugDescription: "Too many elements for S")
            }
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.unkeyedContainer()
            try container.encode(self.field0)
            try container.encode(self.field1)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> S {
            return try Serde.jsonDeserialize(S.self, from: input)
        }
    }

    public struct U: Hashable, Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case s
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self._s = .value(try container.decode(S.self, forKey: .s))
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(self.s, forKey: .s)
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> U {
            return try Serde.jsonDeserialize(U.self, from: input)
        }
    }
    "#);
}

/// A struct that holds itself and a second struct in one tuple field. The
/// box of that field breaks both cycles, so the second struct gets no box, and
/// its coding is synthesized.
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

    let actual = emit!(Node as Swift with JsonPlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public struct Edge: Equatable, Sendable, Codable {
        public var weight: UInt32
        public var to: Node

        public init(weight: UInt32, to: Node) {
            self.weight = weight
            self.to = to
        }

        enum CodingKeys: String, CodingKey {
            case weight
            case to
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Edge {
            return try Serde.jsonDeserialize(Edge.self, from: input)
        }
    }

    public struct Node: Equatable, Sendable, Codable {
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

        enum CodingKeys: String, CodingKey {
            case link
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            self._link = .value(try { () throws -> (UInt8, Node?, Edge?) in
                var nested0 = try container.nestedUnkeyedContainer(forKey: .link)
                let result0: (UInt8, Node?, Edge?) = (
                    try nested0.decode(UInt8.self),
                    try nested0.decode(Node?.self),
                    try nested0.decode(Edge?.self)
                )
                guard nested0.isAtEnd else {
                    throw DecodingError.dataCorruptedError(in: nested0, debugDescription: "Too many elements for (UInt8, Node?, Edge?)")
                }
                return result0
            }())
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            do {
                var nested0 = container.nestedUnkeyedContainer(forKey: .link)
                try nested0.encode(self.link.0)
                try nested0.encode(self.link.1)
                try nested0.encode(self.link.2)
            }
        }

        public func jsonSerialize() throws -> [UInt8] {
            return try Serde.jsonSerialize(self)
        }

        public static func jsonDeserialize(input: [UInt8]) throws -> Node {
            return try Serde.jsonDeserialize(Node.self, from: input)
        }

        public static func == (lhs: Node, rhs: Node) -> Bool {
            return lhs.link == rhs.link
        }
    }
    "#);
}
