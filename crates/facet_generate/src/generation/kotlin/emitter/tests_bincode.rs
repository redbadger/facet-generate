//! Snapshot tests for the Kotlin emitter — **Bincode encoding**.
//!
//! Mirrors the structure of [`tests`](super::tests) but uses `BincodePlugin`
//! so that every generated type includes hand-written `serialize`/`deserialize`
//! methods plus `bincodeSerialize`/`bincodeDeserialize` convenience wrappers.
//!
//! These tests verify the byte-level serialization code that the emitter
//! produces: field ordering, nested `serialize`/`deserialize` calls for
//! user-defined types, collection functions (`serializeList`, `deserializeMap`,
//! etc.), option encoding (`serializeOptionTag`/`deserializeOptionTag`), and
//! the `Serializer`/`Deserializer` runtime API surface.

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
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct UnitStruct;

    let actual = emit!(UnitStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    /**
     * line 1
     * line 2
     */
    data object UnitStruct {
        fun serialize(serializer: Serializer) {}

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        fun deserialize(deserializer: Deserializer): UnitStruct {
            return UnitStruct
        }

        @Throws(DeserializationError::class)
        fun bincodeDeserialize(input: ByteArray?): UnitStruct {
            if (input == null) {
                throw DeserializationError("Cannot deserialize null array")
            }
            val deserializer = BincodeDeserializer(input)
            val value = deserialize(deserializer)
            if (deserializer.get_buffer_offset() < input.size) {
                throw DeserializationError("Some input bytes were not read")
            }
            return value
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

    let actual = emit!(UnitStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    /**
     * line 1
     * line 2
     */
    data object UnitStruct {
        fun serialize(serializer: Serializer) {}

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        fun deserialize(deserializer: Deserializer): UnitStruct {
            return UnitStruct
        }

        @Throws(DeserializationError::class)
        fun bincodeDeserialize(input: ByteArray?): UnitStruct {
            if (input == null) {
                throw DeserializationError("Cannot deserialize null array")
            }
            val deserializer = BincodeDeserializer(input)
            val value = deserialize(deserializer)
            if (deserializer.get_buffer_offset() < input.size) {
                throw DeserializationError("Some input bytes were not read")
            }
            return value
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

    let actual = emit!(NewType as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    /**
     * line 1
     * line 2
     */
    data class NewType(
        val value: String,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_str(value)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): NewType {
                deserializer.increase_container_depth()
                val value = deserializer.deserialize_str()
                deserializer.decrease_container_depth()
                return NewType(value)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): NewType {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(Skipped, MyEnum as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    sealed interface MyEnum {
        fun serialize(serializer: Serializer)

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        data object Gone: MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(0)
                serializer.decrease_container_depth()
            }

            fun deserialize(deserializer: Deserializer): Gone {
                return Gone
            }
        }

        data class Kept(
            val value: UByte,
        ) : MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(1)
                serializer.serialize_u8(value)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Kept {
                    deserializer.increase_container_depth()
                    val value = deserializer.deserialize_u8()
                    deserializer.decrease_container_depth()
                    return Kept(value)
                }
            }
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): MyEnum {
                val index = deserializer.deserialize_variant_index()
                return when (index) {
                    0 -> Gone.deserialize(deserializer)
                    1 -> Kept.deserialize(deserializer)
                    else -> throw DeserializationError("Unknown variant index for MyEnum: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyEnum {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }

    data object Skipped {
        fun serialize(serializer: Serializer) {}

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        fun deserialize(deserializer: Deserializer): Skipped {
            return Skipped
        }

        @Throws(DeserializationError::class)
        fun bincodeDeserialize(input: ByteArray?): Skipped {
            if (input == null) {
                throw DeserializationError("Cannot deserialize null array")
            }
            val deserializer = BincodeDeserializer(input)
            val value = deserialize(deserializer)
            if (deserializer.get_buffer_offset() < input.size) {
                throw DeserializationError("Some input bytes were not read")
            }
            return value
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

    let actual = emit!(Skipped, NoFields, MyEnum as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    sealed interface MyEnum {
        fun serialize(serializer: Serializer)

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        data class Kept(
            val value: UByte,
        ) : MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(0)
                serializer.serialize_u8(value)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Kept {
                    deserializer.increase_container_depth()
                    val value = deserializer.deserialize_u8()
                    deserializer.decrease_container_depth()
                    return Kept(value)
                }
            }
        }

        data object V: MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(1)
                serializer.decrease_container_depth()
            }

            fun deserialize(deserializer: Deserializer): V {
                return V
            }
        }

        data object T: MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(2)
                serializer.decrease_container_depth()
            }

            fun deserialize(deserializer: Deserializer): T {
                return T
            }
        }

        data object S: MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(3)
                serializer.decrease_container_depth()
            }

            fun deserialize(deserializer: Deserializer): S {
                return S
            }
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): MyEnum {
                val index = deserializer.deserialize_variant_index()
                return when (index) {
                    0 -> Kept.deserialize(deserializer)
                    1 -> V.deserialize(deserializer)
                    2 -> T.deserialize(deserializer)
                    3 -> S.deserialize(deserializer)
                    else -> throw DeserializationError("Unknown variant index for MyEnum: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyEnum {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }

    data object NoFields {
        fun serialize(serializer: Serializer) {}

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        fun deserialize(deserializer: Deserializer): NoFields {
            return NoFields
        }

        @Throws(DeserializationError::class)
        fun bincodeDeserialize(input: ByteArray?): NoFields {
            if (input == null) {
                throw DeserializationError("Cannot deserialize null array")
            }
            val deserializer = BincodeDeserializer(input)
            val value = deserialize(deserializer)
            if (deserializer.get_buffer_offset() < input.size) {
                throw DeserializationError("Some input bytes were not read")
            }
            return value
        }
    }

    data object Skipped {
        fun serialize(serializer: Serializer) {}

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        fun deserialize(deserializer: Deserializer): Skipped {
            return Skipped
        }

        @Throws(DeserializationError::class)
        fun bincodeDeserialize(input: ByteArray?): Skipped {
            if (input == null) {
                throw DeserializationError("Cannot deserialize null array")
            }
            val deserializer = BincodeDeserializer(input)
            val value = deserialize(deserializer)
            if (deserializer.get_buffer_offset() < input.size) {
                throw DeserializationError("Some input bytes were not read")
            }
            return value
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

    let actual = emit!(TupleStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    /**
     * line 1
     * line 2
     */
    data class TupleStruct(
        val field0: String,
        val field1: Int,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_str(field0)
            serializer.serialize_i32(field1)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): TupleStruct {
                deserializer.increase_container_depth()
                val field0 = deserializer.deserialize_str()
                val field1 = deserializer.deserialize_i32()
                deserializer.decrease_container_depth()
                return TupleStruct(field0, field1)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): TupleStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(StructWithFields as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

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
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_unit(unit)
            serializer.serialize_unit(phantom)
            serializer.serialize_bool(bool)
            serializer.serialize_i8(i8)
            serializer.serialize_i16(i16)
            serializer.serialize_i32(i32)
            serializer.serialize_i64(i64)
            serializer.serializeI128(i128)
            serializer.serialize_u8(u8)
            serializer.serialize_u16(u16)
            serializer.serialize_u32(u32)
            serializer.serialize_u64(u64)
            serializer.serializeU128(u128)
            serializer.serialize_f32(f32)
            serializer.serialize_f64(f64)
            serializer.serializeChar(char)
            serializer.serialize_str(string)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): StructWithFields {
                deserializer.increase_container_depth()
                val unit = deserializer.deserialize_unit()
                val phantom = deserializer.deserialize_unit()
                val bool = deserializer.deserialize_bool()
                val i8 = deserializer.deserialize_i8()
                val i16 = deserializer.deserialize_i16()
                val i32 = deserializer.deserialize_i32()
                val i64 = deserializer.deserialize_i64()
                val i128 = deserializer.deserializeI128()
                val u8 = deserializer.deserialize_u8()
                val u16 = deserializer.deserialize_u16()
                val u32 = deserializer.deserialize_u32()
                val u64 = deserializer.deserialize_u64()
                val u128 = deserializer.deserializeU128()
                val f32 = deserializer.deserialize_f32()
                val f64 = deserializer.deserialize_f64()
                val char = deserializer.deserializeChar()
                val string = deserializer.deserialize_str()
                deserializer.decrease_container_depth()
                return StructWithFields(unit, phantom, bool, i8, i16, i32, i64, i128, u8, u16, u32, u64, u128, f32, f64, char, string)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): StructWithFields {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(Outer as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class Inner1(
        val field1: String,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_str(field1)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): Inner1 {
                deserializer.increase_container_depth()
                val field1 = deserializer.deserialize_str()
                deserializer.decrease_container_depth()
                return Inner1(field1)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Inner1 {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }

    data class Inner2(
        val value: String,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_str(value)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): Inner2 {
                deserializer.increase_container_depth()
                val value = deserializer.deserialize_str()
                deserializer.decrease_container_depth()
                return Inner2(value)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Inner2 {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }

    data class Inner3(
        val field0: String,
        val field1: Int,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_str(field0)
            serializer.serialize_i32(field1)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): Inner3 {
                deserializer.increase_container_depth()
                val field0 = deserializer.deserialize_str()
                val field1 = deserializer.deserialize_i32()
                deserializer.decrease_container_depth()
                return Inner3(field0, field1)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Inner3 {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }

    data class Outer(
        val one: Inner1,
        val two: Inner2,
        val three: Inner3,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            one.serialize(serializer)
            two.serialize(serializer)
            three.serialize(serializer)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): Outer {
                deserializer.increase_container_depth()
                val one = Inner1.deserialize(deserializer)
                val two = Inner2.deserialize(deserializer)
                val three = Inner3.deserialize(deserializer)
                deserializer.decrease_container_depth()
                return Outer(one, two, three)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Outer {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val one: Pair<String, Int>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_str(one.first)
            serializer.serialize_i32(one.second)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val one = run {
                    val first = deserializer.deserialize_str()
                    val second = deserializer.deserialize_i32()
                    Pair(first, second)
                }
                deserializer.decrease_container_depth()
                return MyStruct(one)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val one: Triple<String, Int, UShort>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_str(one.first)
            serializer.serialize_i32(one.second)
            serializer.serialize_u16(one.third)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val one = run {
                    val first = deserializer.deserialize_str()
                    val second = deserializer.deserialize_i32()
                    val third = deserializer.deserialize_u16()
                    Triple(first, second, third)
                }
                deserializer.decrease_container_depth()
                return MyStruct(one)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val one: Tuple4<String, Int, UShort, Float>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_str(one.component1())
            serializer.serialize_i32(one.component2())
            serializer.serialize_u16(one.component3())
            serializer.serialize_f32(one.component4())
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val one = run {
                    val v0 = deserializer.deserialize_str()
                    val v1 = deserializer.deserialize_i32()
                    val v2 = deserializer.deserialize_u16()
                    val v3 = deserializer.deserialize_f32()
                    Tuple4(v0, v1, v2, v3)
                }
                deserializer.decrease_container_depth()
                return MyStruct(one)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(EnumWithUnitVariants as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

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

        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_variant_index(ordinal)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): EnumWithUnitVariants {
                deserializer.increase_container_depth()
                val index = deserializer.deserialize_variant_index()
                deserializer.decrease_container_depth()
                return when (index) {
                    0 -> VARIANT1
                    1 -> VARIANT2
                    2 -> VARIANT3
                    else -> throw DeserializationError("Unknown variant index for EnumWithUnitVariants: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): EnumWithUnitVariants {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyEnum as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    sealed interface MyEnum {
        fun serialize(serializer: Serializer)

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        data object Variant1: MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(0)
                serializer.decrease_container_depth()
            }

            fun deserialize(deserializer: Deserializer): Variant1 {
                return Variant1
            }
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): MyEnum {
                val index = deserializer.deserialize_variant_index()
                return when (index) {
                    0 -> Variant1.deserialize(deserializer)
                    else -> throw DeserializationError("Unknown variant index for MyEnum: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyEnum {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyEnum as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    sealed interface MyEnum {
        fun serialize(serializer: Serializer)

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        data class Variant1(
            val value: String,
        ) : MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(0)
                serializer.serialize_str(value)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Variant1 {
                    deserializer.increase_container_depth()
                    val value = deserializer.deserialize_str()
                    deserializer.decrease_container_depth()
                    return Variant1(value)
                }
            }
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): MyEnum {
                val index = deserializer.deserialize_variant_index()
                return when (index) {
                    0 -> Variant1.deserialize(deserializer)
                    else -> throw DeserializationError("Unknown variant index for MyEnum: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyEnum {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyEnum as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    sealed interface MyEnum {
        fun serialize(serializer: Serializer)

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        data class Variant1(
            val value: String,
        ) : MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(0)
                serializer.serialize_str(value)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Variant1 {
                    deserializer.increase_container_depth()
                    val value = deserializer.deserialize_str()
                    deserializer.decrease_container_depth()
                    return Variant1(value)
                }
            }
        }

        data class Variant2(
            val value: Int,
        ) : MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(1)
                serializer.serialize_i32(value)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Variant2 {
                    deserializer.increase_container_depth()
                    val value = deserializer.deserialize_i32()
                    deserializer.decrease_container_depth()
                    return Variant2(value)
                }
            }
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): MyEnum {
                val index = deserializer.deserialize_variant_index()
                return when (index) {
                    0 -> Variant1.deserialize(deserializer)
                    1 -> Variant2.deserialize(deserializer)
                    else -> throw DeserializationError("Unknown variant index for MyEnum: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyEnum {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyEnum as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    sealed interface MyEnum {
        fun serialize(serializer: Serializer)

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        data class Variant1(
            val field0: String,
            val field1: Int,
        ) : MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(0)
                serializer.serialize_str(field0)
                serializer.serialize_i32(field1)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Variant1 {
                    deserializer.increase_container_depth()
                    val field0 = deserializer.deserialize_str()
                    val field1 = deserializer.deserialize_i32()
                    deserializer.decrease_container_depth()
                    return Variant1(field0, field1)
                }
            }
        }

        data class Variant2(
            val field0: Boolean,
            val field1: Double,
            val field2: UByte,
        ) : MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(1)
                serializer.serialize_bool(field0)
                serializer.serialize_f64(field1)
                serializer.serialize_u8(field2)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Variant2 {
                    deserializer.increase_container_depth()
                    val field0 = deserializer.deserialize_bool()
                    val field1 = deserializer.deserialize_f64()
                    val field2 = deserializer.deserialize_u8()
                    deserializer.decrease_container_depth()
                    return Variant2(field0, field1, field2)
                }
            }
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): MyEnum {
                val index = deserializer.deserialize_variant_index()
                return when (index) {
                    0 -> Variant1.deserialize(deserializer)
                    1 -> Variant2.deserialize(deserializer)
                    else -> throw DeserializationError("Unknown variant index for MyEnum: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyEnum {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyEnum as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    sealed interface MyEnum {
        fun serialize(serializer: Serializer)

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        data class Variant1(
            val field1: String,
            val field2: Int,
        ) : MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(0)
                serializer.serialize_str(field1)
                serializer.serialize_i32(field2)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Variant1 {
                    deserializer.increase_container_depth()
                    val field1 = deserializer.deserialize_str()
                    val field2 = deserializer.deserialize_i32()
                    deserializer.decrease_container_depth()
                    return Variant1(field1, field2)
                }
            }
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): MyEnum {
                val index = deserializer.deserialize_variant_index()
                return when (index) {
                    0 -> Variant1.deserialize(deserializer)
                    else -> throw DeserializationError("Unknown variant index for MyEnum: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyEnum {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyEnum as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    sealed interface MyEnum {
        fun serialize(serializer: Serializer)

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        data object Unit: MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(0)
                serializer.decrease_container_depth()
            }

            fun deserialize(deserializer: Deserializer): Unit {
                return Unit
            }
        }

        data class NewType(
            val value: String,
        ) : MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(1)
                serializer.serialize_str(value)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): NewType {
                    deserializer.increase_container_depth()
                    val value = deserializer.deserialize_str()
                    deserializer.decrease_container_depth()
                    return NewType(value)
                }
            }
        }

        data class Tuple(
            val field0: String,
            val field1: Int,
        ) : MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(2)
                serializer.serialize_str(field0)
                serializer.serialize_i32(field1)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Tuple {
                    deserializer.increase_container_depth()
                    val field0 = deserializer.deserialize_str()
                    val field1 = deserializer.deserialize_i32()
                    deserializer.decrease_container_depth()
                    return Tuple(field0, field1)
                }
            }
        }

        data class Struct(
            val field: Boolean,
        ) : MyEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(3)
                serializer.serialize_bool(field)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Struct {
                    deserializer.increase_container_depth()
                    val field = deserializer.deserialize_bool()
                    deserializer.decrease_container_depth()
                    return Struct(field)
                }
            }
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): MyEnum {
                val index = deserializer.deserialize_variant_index()
                return when (index) {
                    0 -> Unit.deserialize(deserializer)
                    1 -> NewType.deserialize(deserializer)
                    2 -> Tuple.deserialize(deserializer)
                    3 -> Struct.deserialize(deserializer)
                    else -> throw DeserializationError("Unknown variant index for MyEnum: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyEnum {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val items: List<String>,
        val numbers: List<Int>,
        val nestedItems: List<List<String>>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            items.serialize(serializer) {
                serializer.serialize_str(it)
            }
            numbers.serialize(serializer) {
                serializer.serialize_i32(it)
            }
            nestedItems.serialize(serializer) { level1 ->
                level1.serialize(serializer) {
                    serializer.serialize_str(it)
                }
            }
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val items =
                    deserializer.deserializeListOf {
                        deserializer.deserialize_str()
                    }
                val numbers =
                    deserializer.deserializeListOf {
                        deserializer.deserialize_i32()
                    }
                val nestedItems =
                    deserializer.deserializeListOf {
                        deserializer.deserializeListOf {
                            deserializer.deserialize_str()
                        }
                    }
                deserializer.decrease_container_depth()
                return MyStruct(items, numbers, nestedItems)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }
    "#);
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

    let actual = emit!(Parent as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class Child(
        val name: String,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_str(name)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): Child {
                deserializer.increase_container_depth()
                val name = deserializer.deserialize_str()
                deserializer.decrease_container_depth()
                return Child(name)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Child {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }

    data class Parent(
        val children: List<List<Child>>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            children.serialize(serializer) { level1 ->
                level1.serialize(serializer) {
                    it.serialize(serializer)
                }
            }
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): Parent {
                deserializer.increase_container_depth()
                val children =
                    deserializer.deserializeListOf {
                        deserializer.deserializeListOf {
                            Child.deserialize(deserializer)
                        }
                    }
                deserializer.decrease_container_depth()
                return Parent(children)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Parent {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }
    "#);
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val simple: String? = null,
        val nested: Int?? = null,
        val list: List<Boolean>? = null,
        val listOfOptions: List<Boolean?>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            simple.serializeOptionOf(serializer) {
                serializer.serialize_str(it)
            }
            nested.serializeOptionOf(serializer) { level1 ->
                level1.serializeOptionOf(serializer) {
                    serializer.serialize_i32(it)
                }
            }
            list.serializeOptionOf(serializer) { level1 ->
                level1.serialize(serializer) {
                    serializer.serialize_bool(it)
                }
            }
            listOfOptions.serialize(serializer) { level1 ->
                level1.serializeOptionOf(serializer) {
                    serializer.serialize_bool(it)
                }
            }
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val simple =
                    deserializer.deserializeOptionOf {
                        deserializer.deserialize_str()
                    }
                val nested =
                    deserializer.deserializeOptionOf {
                        deserializer.deserializeOptionOf {
                            deserializer.deserialize_i32()
                        }
                    }
                val list =
                    deserializer.deserializeOptionOf {
                        deserializer.deserializeListOf {
                            deserializer.deserialize_bool()
                        }
                    }
                val listOfOptions =
                    deserializer.deserializeListOf {
                        deserializer.deserializeOptionOf {
                            deserializer.deserialize_bool()
                        }
                    }
                deserializer.decrease_container_depth()
                return MyStruct(simple, nested, list, listOfOptions)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val stringToInt: Map<String, Int>,
        val intToBool: Map<Int, Boolean>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            stringToInt.serialize(serializer) { key, value ->
                serializer.serialize_str(key)
                serializer.serialize_i32(value)
            }
            intToBool.serialize(serializer) { key, value ->
                serializer.serialize_i32(key)
                serializer.serialize_bool(value)
            }
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val stringToInt =
                    deserializer.deserializeMapOf {
                        val key = deserializer.deserialize_str()
                        val value = deserializer.deserialize_i32()
                        Pair(key, value)
                    }
                val intToBool =
                    deserializer.deserializeMapOf {
                        val key = deserializer.deserialize_i32()
                        val value = deserializer.deserialize_bool()
                        Pair(key, value)
                    }
                deserializer.decrease_container_depth()
                return MyStruct(stringToInt, intToBool)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val optionalList: List<String>? = null,
        val listOfOptionals: List<Int?>,
        val mapToList: Map<String, List<Boolean>>,
        val optionalMap: Map<String, Int>? = null,
        val complex: List<Map<String, List<Boolean>>?>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            optionalList.serializeOptionOf(serializer) { level1 ->
                level1.serialize(serializer) {
                    serializer.serialize_str(it)
                }
            }
            listOfOptionals.serialize(serializer) { level1 ->
                level1.serializeOptionOf(serializer) {
                    serializer.serialize_i32(it)
                }
            }
            mapToList.serialize(serializer) { key, value ->
                serializer.serialize_str(key)
                value.serialize(serializer) {
                    serializer.serialize_bool(it)
                }
            }
            optionalMap.serializeOptionOf(serializer) { level1 ->
                level1.serialize(serializer) { key, value ->
                    serializer.serialize_str(key)
                    serializer.serialize_i32(value)
                }
            }
            complex.serialize(serializer) { level1 ->
                level1.serializeOptionOf(serializer) { level2 ->
                    level2.serialize(serializer) { key, value ->
                        serializer.serialize_str(key)
                        value.serialize(serializer) {
                            serializer.serialize_bool(it)
                        }
                    }
                }
            }
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val optionalList =
                    deserializer.deserializeOptionOf {
                        deserializer.deserializeListOf {
                            deserializer.deserialize_str()
                        }
                    }
                val listOfOptionals =
                    deserializer.deserializeListOf {
                        deserializer.deserializeOptionOf {
                            deserializer.deserialize_i32()
                        }
                    }
                val mapToList =
                    deserializer.deserializeMapOf {
                        val key = deserializer.deserialize_str()
                        val value =
                            deserializer.deserializeListOf {
                                deserializer.deserialize_bool()
                            }
                        Pair(key, value)
                    }
                val optionalMap =
                    deserializer.deserializeOptionOf {
                        deserializer.deserializeMapOf {
                            val key = deserializer.deserialize_str()
                            val value = deserializer.deserialize_i32()
                            Pair(key, value)
                        }
                    }
                val complex =
                    deserializer.deserializeListOf {
                        deserializer.deserializeOptionOf {
                            deserializer.deserializeMapOf {
                                val key = deserializer.deserialize_str()
                                val value =
                                    deserializer.deserializeListOf {
                                        deserializer.deserialize_bool()
                                    }
                                Pair(key, value)
                            }
                        }
                    }
                deserializer.decrease_container_depth()
                return MyStruct(optionalList, listOfOptionals, mapToList, optionalMap, complex)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val fixedArray: List<Int>,
        val byteArray: List<UByte>,
        val stringArray: List<String>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            fixedArray.forEach {
                serializer.serialize_i32(it)
            }
            byteArray.forEach {
                serializer.serialize_u8(it)
            }
            stringArray.forEach {
                serializer.serialize_str(it)
            }
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val fixedArray = buildList(5) { repeat(5) { add(deserializer.deserialize_i32()) } }
                val byteArray = buildList(32) { repeat(32) { add(deserializer.deserialize_u8()) } }
                val stringArray = buildList(3) { repeat(3) { add(deserializer.deserialize_str()) } }
                deserializer.decrease_container_depth()
                return MyStruct(fixedArray, byteArray, stringArray)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val stringToInt: Map<String, Int>,
        val intToBool: Map<Int, Boolean>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            stringToInt.serialize(serializer) { key, value ->
                serializer.serialize_str(key)
                serializer.serialize_i32(value)
            }
            intToBool.serialize(serializer) { key, value ->
                serializer.serialize_i32(key)
                serializer.serialize_bool(value)
            }
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val stringToInt =
                    deserializer.deserializeMapOf {
                        val key = deserializer.deserialize_str()
                        val value = deserializer.deserialize_i32()
                        Pair(key, value)
                    }
                val intToBool =
                    deserializer.deserializeMapOf {
                        val key = deserializer.deserialize_i32()
                        val value = deserializer.deserialize_bool()
                        Pair(key, value)
                    }
                deserializer.decrease_container_depth()
                return MyStruct(stringToInt, intToBool)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }
    "#);
}

#[test]
fn struct_with_nested_map_field() {
    #[derive(Facet)]
    struct MyStruct {
        map_to_list: HashMap<String, Vec<i32>>,
        list_to_map: Vec<HashMap<i32, String>>,
    }

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val mapToList: Map<String, List<Int>>,
        val listToMap: List<Map<Int, String>>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            mapToList.serialize(serializer) { key, value ->
                serializer.serialize_str(key)
                value.serialize(serializer) {
                    serializer.serialize_i32(it)
                }
            }
            listToMap.serialize(serializer) { level1 ->
                level1.serialize(serializer) { key, value ->
                    serializer.serialize_i32(key)
                    serializer.serialize_str(value)
                }
            }
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val mapToList =
                    deserializer.deserializeMapOf {
                        val key = deserializer.deserialize_str()
                        val value =
                            deserializer.deserializeListOf {
                                deserializer.deserialize_i32()
                            }
                        Pair(key, value)
                    }
                val listToMap =
                    deserializer.deserializeListOf {
                        deserializer.deserializeMapOf {
                            val key = deserializer.deserialize_i32()
                            val value = deserializer.deserialize_str()
                            Pair(key, value)
                        }
                    }
                deserializer.decrease_container_depth()
                return MyStruct(mapToList, listToMap)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }
    "#);
}

/// A map key that is not a leaf is read on its own indented line.
#[test]
fn struct_with_map_field_with_a_list_key() {
    #[derive(Facet)]
    struct MyStruct {
        by_path: HashMap<Vec<i32>, String>,
    }

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val byPath: Map<List<Int>, String>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            byPath.serialize(serializer) { key, value ->
                key.serialize(serializer) {
                    serializer.serialize_i32(it)
                }
                serializer.serialize_str(value)
            }
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val byPath =
                    deserializer.deserializeMapOf {
                        val key =
                            deserializer.deserializeListOf {
                                deserializer.deserialize_i32()
                            }
                        val value = deserializer.deserialize_str()
                        Pair(key, value)
                    }
                deserializer.decrease_container_depth()
                return MyStruct(byPath)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val stringSet: Set<String>,
        val intSet: Set<Int>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            stringSet.serialize(serializer) {
                serializer.serialize_str(it)
            }
            intSet.serialize(serializer) {
                serializer.serialize_i32(it)
            }
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val stringSet =
                    deserializer.deserializeSetOf {
                        deserializer.deserialize_str()
                    }
                val intSet =
                    deserializer.deserializeSetOf {
                        deserializer.deserialize_i32()
                    }
                deserializer.decrease_container_depth()
                return MyStruct(stringSet, intSet)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val stringSet: Set<String>,
        val intSet: Set<Int>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            stringSet.serialize(serializer) {
                serializer.serialize_str(it)
            }
            intSet.serialize(serializer) {
                serializer.serialize_i32(it)
            }
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val stringSet =
                    deserializer.deserializeSetOf {
                        deserializer.deserialize_str()
                    }
                val intSet =
                    deserializer.deserializeSetOf {
                        deserializer.deserialize_i32()
                    }
                deserializer.decrease_container_depth()
                return MyStruct(stringSet, intSet)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }
    "#);
}

#[test]
fn struct_with_nested_set_field() {
    #[derive(Facet)]
    struct MyStruct {
        vec_of_sets: Vec<HashSet<String>>,
        set_of_ints: HashSet<i32>,
    }

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val vecOfSets: List<Set<String>>,
        val setOfInts: Set<Int>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            vecOfSets.serialize(serializer) { level1 ->
                level1.serialize(serializer) {
                    serializer.serialize_str(it)
                }
            }
            setOfInts.serialize(serializer) {
                serializer.serialize_i32(it)
            }
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val vecOfSets =
                    deserializer.deserializeListOf {
                        deserializer.deserializeSetOf {
                            deserializer.deserialize_str()
                        }
                    }
                val setOfInts =
                    deserializer.deserializeSetOf {
                        deserializer.deserialize_i32()
                    }
                deserializer.decrease_container_depth()
                return MyStruct(vecOfSets, setOfInts)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val boxedString: String,
        val boxedInt: Int,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_str(boxedString)
            serializer.serialize_i32(boxedInt)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val boxedString = deserializer.deserialize_str()
                val boxedInt = deserializer.deserialize_i32()
                deserializer.decrease_container_depth()
                return MyStruct(boxedString, boxedInt)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val rcString: String,
        val rcInt: Int,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_str(rcString)
            serializer.serialize_i32(rcInt)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val rcString = deserializer.deserialize_str()
                val rcInt = deserializer.deserialize_i32()
                deserializer.decrease_container_depth()
                return MyStruct(rcString, rcInt)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val arcString: String,
        val arcInt: Int,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_str(arcString)
            serializer.serialize_i32(arcInt)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val arcString = deserializer.deserialize_str()
                val arcInt = deserializer.deserialize_i32()
                deserializer.decrease_container_depth()
                return MyStruct(arcString, arcInt)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val vecOfSets: List<Set<String>>,
        val optionalBtree: Map<String, Int>? = null,
        val boxedVec: List<String>,
        val arcOption: String? = null,
        val arrayOfBoxes: List<Int>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            vecOfSets.serialize(serializer) { level1 ->
                level1.serialize(serializer) {
                    serializer.serialize_str(it)
                }
            }
            optionalBtree.serializeOptionOf(serializer) { level1 ->
                level1.serialize(serializer) { key, value ->
                    serializer.serialize_str(key)
                    serializer.serialize_i32(value)
                }
            }
            boxedVec.serialize(serializer) {
                serializer.serialize_str(it)
            }
            arcOption.serializeOptionOf(serializer) {
                serializer.serialize_str(it)
            }
            arrayOfBoxes.forEach {
                serializer.serialize_i32(it)
            }
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val vecOfSets =
                    deserializer.deserializeListOf {
                        deserializer.deserializeSetOf {
                            deserializer.deserialize_str()
                        }
                    }
                val optionalBtree =
                    deserializer.deserializeOptionOf {
                        deserializer.deserializeMapOf {
                            val key = deserializer.deserialize_str()
                            val value = deserializer.deserialize_i32()
                            Pair(key, value)
                        }
                    }
                val boxedVec =
                    deserializer.deserializeListOf {
                        deserializer.deserialize_str()
                    }
                val arcOption =
                    deserializer.deserializeOptionOf {
                        deserializer.deserialize_str()
                    }
                val arrayOfBoxes = buildList(3) { repeat(3) { add(deserializer.deserialize_i32()) } }
                deserializer.decrease_container_depth()
                return MyStruct(vecOfSets, optionalBtree, boxedVec, arcOption, arrayOfBoxes)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val data: Bytes,
        val name: String,
        val header: Bytes,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_bytes(data)
            serializer.serialize_str(name)
            serializer.serialize_bytes(header)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val data = deserializer.deserialize_bytes()
                val name = deserializer.deserialize_str()
                val header = deserializer.deserialize_bytes()
                deserializer.decrease_container_depth()
                return MyStruct(data, name, header)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(MyStruct as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class MyStruct(
        val data: Bytes,
        val name: String,
        val header: Bytes,
        val optionalBytes: List<UByte>? = null,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_bytes(data)
            serializer.serialize_str(name)
            serializer.serialize_bytes(header)
            optionalBytes.serializeOptionOf(serializer) { level1 ->
                level1.serialize(serializer) {
                    serializer.serialize_u8(it)
                }
            }
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): MyStruct {
                deserializer.increase_container_depth()
                val data = deserializer.deserialize_bytes()
                val name = deserializer.deserialize_str()
                val header = deserializer.deserialize_bytes()
                val optionalBytes =
                    deserializer.deserializeOptionOf {
                        deserializer.deserializeListOf {
                            deserializer.deserialize_u8()
                        }
                    }
                deserializer.decrease_container_depth()
                return MyStruct(data, name, header, optionalBytes)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): MyStruct {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(KeywordFields as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class KeywordFields(
        val default: String,
        val `in`: Int,
        val `object`: Boolean,
        val import: Boolean,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_str(default)
            serializer.serialize_i32(`in`)
            serializer.serialize_bool(`object`)
            serializer.serialize_bool(import)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): KeywordFields {
                deserializer.increase_container_depth()
                val default = deserializer.deserialize_str()
                val `in` = deserializer.deserialize_i32()
                val `object` = deserializer.deserialize_bool()
                val import = deserializer.deserialize_bool()
                deserializer.decrease_container_depth()
                return KeywordFields(default, `in`, `object`, import)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): KeywordFields {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(KeywordEnum as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    sealed interface KeywordEnum {
        fun serialize(serializer: Serializer)

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        data object Default: KeywordEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(0)
                serializer.decrease_container_depth()
            }

            fun deserialize(deserializer: Deserializer): Default {
                return Default
            }
        }

        data class Switch(
            val value: String,
        ) : KeywordEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(1)
                serializer.serialize_str(value)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Switch {
                    deserializer.increase_container_depth()
                    val value = deserializer.deserialize_str()
                    deserializer.decrease_container_depth()
                    return Switch(value)
                }
            }
        }

        data class Where(
            val `in`: Int,
            val default: String,
        ) : KeywordEnum {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(2)
                serializer.serialize_i32(`in`)
                serializer.serialize_str(default)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Where {
                    deserializer.increase_container_depth()
                    val `in` = deserializer.deserialize_i32()
                    val default = deserializer.deserialize_str()
                    deserializer.decrease_container_depth()
                    return Where(`in`, default)
                }
            }
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): KeywordEnum {
                val index = deserializer.deserialize_variant_index()
                return when (index) {
                    0 -> Default.deserialize(deserializer)
                    1 -> Switch.deserialize(deserializer)
                    2 -> Where.deserialize(deserializer)
                    else -> throw DeserializationError("Unknown variant index for KeywordEnum: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): KeywordEnum {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }
    "#);
}

/// A variant renamed to a name that is not a Kotlin identifier keeps that
/// name on the wire, while its class or constant is an identifier (#233).
#[test]
fn renamed_variants_that_are_not_identifiers() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Status {
        #[facet(rename = "on-hold")]
        OnHold,
        Done,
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
        #[facet(rename = "with space")]
        WithSpace,
    }

    let actual = emit!(Status, Event as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    sealed interface Event {
        fun serialize(serializer: Serializer)

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        data class on_hold(
            val value: UInt,
        ) : Event {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(0)
                serializer.serialize_u32(value)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): on_hold {
                    deserializer.increase_container_depth()
                    val value = deserializer.deserialize_u32()
                    deserializer.decrease_container_depth()
                    return on_hold(value)
                }
            }
        }

        data class in_review(
            val reviewerName: String,
        ) : Event {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(1)
                serializer.serialize_str(reviewerName)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): in_review {
                    deserializer.increase_container_depth()
                    val reviewerName = deserializer.deserialize_str()
                    deserializer.decrease_container_depth()
                    return in_review(reviewerName)
                }
            }
        }

        data object with_space: Event {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(2)
                serializer.decrease_container_depth()
            }

            fun deserialize(deserializer: Deserializer): with_space {
                return with_space
            }
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): Event {
                val index = deserializer.deserialize_variant_index()
                return when (index) {
                    0 -> on_hold.deserialize(deserializer)
                    1 -> in_review.deserialize(deserializer)
                    2 -> with_space.deserialize(deserializer)
                    else -> throw DeserializationError("Unknown variant index for Event: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Event {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }

    enum class Status {
        ON_HOLD,
        DONE;

        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_variant_index(ordinal)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): Status {
                deserializer.increase_container_depth()
                val index = deserializer.deserialize_variant_index()
                deserializer.decrease_container_depth()
                return when (index) {
                    0 -> ON_HOLD
                    1 -> DONE
                    else -> throw DeserializationError("Unknown variant index for Status: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Status {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }
    "#);
}

/// A one-element tuple is declared, and read, as its element (#236).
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

    let actual = emit!(Singles as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    data class Singles(
        val number: UByte,
        val text: String,
        val list: List<UByte>,
        val maybeText: String? = null,
        val nested: Pair<UByte, UShort>,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_u8(number)
            serializer.serialize_str(text)
            list.serialize(serializer) { level1 ->
                serializer.serialize_u8(level1)
            }
            maybeText.serializeOptionOf(serializer) { level1 ->
                serializer.serialize_str(level1)
            }
            serializer.serialize_u8(nested.first)
            serializer.serialize_u16(nested.second)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): Singles {
                deserializer.increase_container_depth()
                val number = deserializer.deserialize_u8()
                val text = deserializer.deserialize_str()
                val list =
                    deserializer.deserializeListOf {
                        deserializer.deserialize_u8()
                    }
                val maybeText =
                    deserializer.deserializeOptionOf {
                        deserializer.deserialize_str()
                    }
                val nested = run {
                    val first = deserializer.deserialize_u8()
                    val second = deserializer.deserialize_u16()
                    Pair(first, second)
                }
                deserializer.decrease_container_depth()
                return Singles(number, text, list, maybeText, nested)
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Singles {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }
    "#);
}

/// A declaration named `Throws` shadows `kotlin.jvm.Throws` for the whole
/// package, so the `deserialize` function of each enum writes the annotation
/// fully qualified.
#[test]
fn declared_throws_qualifies_the_annotation_on_enums() {
    #[derive(Facet)]
    #[facet(rename = "Throws")]
    struct MyThrows {
        text: String,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Color {
        Red,
        Green,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Shape {
        Circle(u32),
        Square(MyThrows),
    }

    let actual = emit!(Color, Shape as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    enum class Color {
        RED,
        GREEN;

        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_variant_index(ordinal)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            @kotlin.jvm.Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): Color {
                deserializer.increase_container_depth()
                val index = deserializer.deserialize_variant_index()
                deserializer.decrease_container_depth()
                return when (index) {
                    0 -> RED
                    1 -> GREEN
                    else -> throw DeserializationError("Unknown variant index for Color: $index")
                }
            }

            @kotlin.jvm.Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Color {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }

    sealed interface Shape {
        fun serialize(serializer: Serializer)

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        data class Circle(
            val value: UInt,
        ) : Shape {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(0)
                serializer.serialize_u32(value)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Circle {
                    deserializer.increase_container_depth()
                    val value = deserializer.deserialize_u32()
                    deserializer.decrease_container_depth()
                    return Circle(value)
                }
            }
        }

        data class Square(
            val value: Throws,
        ) : Shape {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(1)
                value.serialize(serializer)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Square {
                    deserializer.increase_container_depth()
                    val value = Throws.deserialize(deserializer)
                    deserializer.decrease_container_depth()
                    return Square(value)
                }
            }
        }

        companion object {
            @kotlin.jvm.Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): Shape {
                val index = deserializer.deserialize_variant_index()
                return when (index) {
                    0 -> Circle.deserialize(deserializer)
                    1 -> Square.deserialize(deserializer)
                    else -> throw DeserializationError("Unknown variant index for Shape: $index")
                }
            }

            @kotlin.jvm.Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Shape {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }

    data class Throws(
        val text: String,
    ) {
        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_str(text)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            fun deserialize(deserializer: Deserializer): Throws {
                deserializer.increase_container_depth()
                val text = deserializer.deserialize_str()
                deserializer.decrease_container_depth()
                return Throws(text)
            }

            @kotlin.jvm.Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Throws {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(Level as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    enum class Level {
        LOW,
        MID,
        HIGH;

        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_variant_index(ordinal)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): Level {
                deserializer.increase_container_depth()
                val index = deserializer.deserialize_variant_index()
                deserializer.decrease_container_depth()
                return when (index) {
                    0 -> LOW
                    2 -> MID
                    3 -> HIGH
                    else -> throw DeserializationError("Unknown variant index for Level: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Level {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(Message as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    sealed interface Message {
        fun serialize(serializer: Serializer)

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        data class Text(
            val value: String,
        ) : Message {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(0)
                serializer.serialize_str(value)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Text {
                    deserializer.increase_container_depth()
                    val value = deserializer.deserialize_str()
                    deserializer.decrease_container_depth()
                    return Text(value)
                }
            }
        }

        data class Point(
            val x: UByte,
            val y: UByte,
        ) : Message {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(1)
                serializer.serialize_u8(x)
                serializer.serialize_u8(y)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Point {
                    deserializer.increase_container_depth()
                    val x = deserializer.deserialize_u8()
                    val y = deserializer.deserialize_u8()
                    deserializer.decrease_container_depth()
                    return Point(x, y)
                }
            }
        }

        data class Count(
            val value: UByte,
        ) : Message {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(2)
                serializer.serialize_u8(value)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Count {
                    deserializer.increase_container_depth()
                    val value = deserializer.deserialize_u8()
                    deserializer.decrease_container_depth()
                    return Count(value)
                }
            }
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): Message {
                val index = deserializer.deserialize_variant_index()
                return when (index) {
                    0 -> Text.deserialize(deserializer)
                    2 -> Point.deserialize(deserializer)
                    3 -> Count.deserialize(deserializer)
                    else -> throw DeserializationError("Unknown variant index for Message: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Message {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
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

    let actual = emit!(Mode as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    enum class Mode {
        ON,
        OFF;

        fun serialize(serializer: Serializer) {
            serializer.increase_container_depth()
            serializer.serialize_variant_index(ordinal)
            serializer.decrease_container_depth()
        }

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): Mode {
                deserializer.increase_container_depth()
                val index = deserializer.deserialize_variant_index()
                deserializer.decrease_container_depth()
                return when (index) {
                    1 -> ON
                    2 -> OFF
                    else -> throw DeserializationError("Unknown variant index for Mode: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Mode {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }
    "#);
}

/// The class of a `sealed interface` variant has the escaped identifier of the
/// variant: a character that an identifier cannot hold is replaced, and a hard
/// keyword is in backticks. Its `deserialize` constructs that class, and the
/// `deserialize` of the interface calls it (#396).
#[test]
fn sealed_interface_with_variant_names_that_need_escapes() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Event {
        #[facet(rename = "on-hold")]
        OnHold(u32),
        #[facet(rename = "in review")]
        InReview { reviewer: String },
        #[facet(rename = "in")]
        In(u8, bool),
        #[facet(rename = "2fa")]
        TwoFactor,
    }

    let actual = emit!(Event as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    sealed interface Event {
        fun serialize(serializer: Serializer)

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        data class on_hold(
            val value: UInt,
        ) : Event {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(0)
                serializer.serialize_u32(value)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): on_hold {
                    deserializer.increase_container_depth()
                    val value = deserializer.deserialize_u32()
                    deserializer.decrease_container_depth()
                    return on_hold(value)
                }
            }
        }

        data class in_review(
            val reviewer: String,
        ) : Event {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(1)
                serializer.serialize_str(reviewer)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): in_review {
                    deserializer.increase_container_depth()
                    val reviewer = deserializer.deserialize_str()
                    deserializer.decrease_container_depth()
                    return in_review(reviewer)
                }
            }
        }

        data class `in`(
            val field0: UByte,
            val field1: Boolean,
        ) : Event {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(2)
                serializer.serialize_u8(field0)
                serializer.serialize_bool(field1)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): `in` {
                    deserializer.increase_container_depth()
                    val field0 = deserializer.deserialize_u8()
                    val field1 = deserializer.deserialize_bool()
                    deserializer.decrease_container_depth()
                    return `in`(field0, field1)
                }
            }
        }

        data object _2fa: Event {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(3)
                serializer.decrease_container_depth()
            }

            fun deserialize(deserializer: Deserializer): _2fa {
                return _2fa
            }
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): Event {
                val index = deserializer.deserialize_variant_index()
                return when (index) {
                    0 -> on_hold.deserialize(deserializer)
                    1 -> in_review.deserialize(deserializer)
                    2 -> `in`.deserialize(deserializer)
                    3 -> _2fa.deserialize(deserializer)
                    else -> throw DeserializationError("Unknown variant index for Event: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Event {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }
    "#);
}

/// The class of a variant named like its enum has a trailing underscore, and
/// `deserialize` uses that name (#303). The variant index does not change.
#[test]
fn variants_named_like_their_data_enum_take_an_underscore() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Effect {
        Effect(u32),
        Other(String),
    }

    let actual = emit!(Effect as Kotlin with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    sealed interface Effect {
        fun serialize(serializer: Serializer)

        fun bincodeSerialize(): ByteArray {
            val serializer = BincodeSerializer()
            serialize(serializer)
            return serializer.get_bytes()
        }

        data class Effect_(
            val value: UInt,
        ) : Effect {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(0)
                serializer.serialize_u32(value)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Effect_ {
                    deserializer.increase_container_depth()
                    val value = deserializer.deserialize_u32()
                    deserializer.decrease_container_depth()
                    return Effect_(value)
                }
            }
        }

        data class Other(
            val value: String,
        ) : Effect {
            override fun serialize(serializer: Serializer) {
                serializer.increase_container_depth()
                serializer.serialize_variant_index(1)
                serializer.serialize_str(value)
                serializer.decrease_container_depth()
            }

            companion object {
                fun deserialize(deserializer: Deserializer): Other {
                    deserializer.increase_container_depth()
                    val value = deserializer.deserialize_str()
                    deserializer.decrease_container_depth()
                    return Other(value)
                }
            }
        }

        companion object {
            @Throws(DeserializationError::class)
            fun deserialize(deserializer: Deserializer): Effect {
                val index = deserializer.deserialize_variant_index()
                return when (index) {
                    0 -> Effect_.deserialize(deserializer)
                    1 -> Other.deserialize(deserializer)
                    else -> throw DeserializationError("Unknown variant index for Effect: $index")
                }
            }

            @Throws(DeserializationError::class)
            fun bincodeDeserialize(input: ByteArray?): Effect {
                if (input == null) {
                    throw DeserializationError("Cannot deserialize null array")
                }
                val deserializer = BincodeDeserializer(input)
                val value = deserialize(deserializer)
                if (deserializer.get_buffer_offset() < input.size) {
                    throw DeserializationError("Some input bytes were not read")
                }
                return value
            }
        }
    }
    "#);
}
