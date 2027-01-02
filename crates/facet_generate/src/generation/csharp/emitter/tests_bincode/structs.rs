//! Bincode struct tests — unit/newtype/tuple/regular structs with
//! `ISerializer`/`IDeserializer` methods.

#![allow(clippy::too_many_lines)]

use facet::Facet;

use super::super::*;
use crate::{self as fg, emit, generation::bincode::BincodePlugin};

#[test]
fn struct_with_csharp_keyword_fields_escapes_deserialize_locals() {
    #[derive(Facet)]
    #[allow(clippy::struct_excessive_bools)]
    struct KeywordFields {
        event: bool,
        lock: bool,
        class: bool,
        namespace: bool,
    }

    let actual = emit!(KeywordFields as CSharp with BincodePlugin).unwrap();

    for (keyword, property) in [
        ("event", "Event"),
        ("lock", "Lock"),
        ("class", "Class"),
        ("namespace", "Namespace"),
    ] {
        assert!(
            actual.contains(&format!("var @{keyword} = deserializer.DeserializeBool();")),
            "missing escaped declaration for {keyword}:\n{actual}"
        );
        assert!(
            actual.contains(&format!("{property} = @{keyword},")),
            "missing escaped reference for {keyword}:\n{actual}"
        );
    }
}

#[test]
fn unit_struct() {
    /// line 1
    #[derive(Facet)]
    /// line 2
    struct UnitStruct;

    let actual = emit!(UnitStruct as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    /// <summary>
    /// line 1
    /// line 2
    /// </summary>
    public sealed record UnitStruct : IBincodeSerializable, IBincodeDeserializable<UnitStruct> {
        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.DecreaseContainerDepth();
        }

        public static UnitStruct Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            deserializer.DecreaseContainerDepth();
            return new UnitStruct();
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static UnitStruct BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }
    "#);
}

#[test]
fn newtype_struct() {
    #[derive(Facet)]
    struct NewType(String);

    let actual = emit!(NewType as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class NewType : ObservableObject, IBincodeSerializable, IBincodeDeserializable<NewType> {
        [ObservableProperty]
        public required partial string Value { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeStr(Value);
            serializer.DecreaseContainerDepth();
        }

        public static NewType Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var value = deserializer.DeserializeStr();
            deserializer.DecreaseContainerDepth();
            return new NewType {
                Value = value,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static NewType BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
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

    let actual = emit!(Skipped, MyEnum as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record MyEnum : IBincodeSerializable, IBincodeDeserializable<MyEnum> {
        public sealed partial record Gone() : MyEnum;

        public sealed partial record Kept(byte Value) : MyEnum;

        public abstract void Serialize(ISerializer serializer);

        private static MyEnum DeserializeGone(IDeserializer deserializer)
        {
            return new Gone();
        }

        public sealed partial record Gone
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.DecreaseContainerDepth();
            }
        }

        private static MyEnum DeserializeKept(IDeserializer deserializer)
        {
            var value = deserializer.DeserializeU8();
            return new Kept(value);
        }

        public sealed partial record Kept
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(1);
                serializer.SerializeU8(Value);
                serializer.DecreaseContainerDepth();
            }
        }

        public static MyEnum Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            MyEnum value = index switch
            {
                0 => DeserializeGone(deserializer),
                1 => DeserializeKept(deserializer),
                _ => throw new DeserializationError("Unknown variant index for MyEnum: " + index),
            };
            deserializer.DecreaseContainerDepth();
            return value;
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static MyEnum BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }

    public partial class Skipped : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Skipped> {
        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.DecreaseContainerDepth();
        }

        public static Skipped Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            deserializer.DecreaseContainerDepth();
            return new Skipped();
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Skipped BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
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

    let actual = emit!(Skipped, NoFields, MyEnum as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record MyEnum : IBincodeSerializable, IBincodeDeserializable<MyEnum> {
        public sealed partial record Kept(byte Value) : MyEnum;

        public sealed partial record V() : MyEnum;

        public sealed partial record T() : MyEnum;

        public sealed partial record S() : MyEnum;

        public abstract void Serialize(ISerializer serializer);

        private static MyEnum DeserializeKept(IDeserializer deserializer)
        {
            var value = deserializer.DeserializeU8();
            return new Kept(value);
        }

        public sealed partial record Kept
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.SerializeU8(Value);
                serializer.DecreaseContainerDepth();
            }
        }

        private static MyEnum DeserializeV(IDeserializer deserializer)
        {
            return new V();
        }

        public sealed partial record V
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(1);
                serializer.DecreaseContainerDepth();
            }
        }

        private static MyEnum DeserializeT(IDeserializer deserializer)
        {
            return new T();
        }

        public sealed partial record T
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(2);
                serializer.DecreaseContainerDepth();
            }
        }

        private static MyEnum DeserializeS(IDeserializer deserializer)
        {
            return new S();
        }

        public sealed partial record S
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(3);
                serializer.DecreaseContainerDepth();
            }
        }

        public static MyEnum Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            MyEnum value = index switch
            {
                0 => DeserializeKept(deserializer),
                1 => DeserializeV(deserializer),
                2 => DeserializeT(deserializer),
                3 => DeserializeS(deserializer),
                _ => throw new DeserializationError("Unknown variant index for MyEnum: " + index),
            };
            deserializer.DecreaseContainerDepth();
            return value;
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static MyEnum BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }

    public sealed record NoFields : IBincodeSerializable, IBincodeDeserializable<NoFields> {
        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.DecreaseContainerDepth();
        }

        public static NoFields Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            deserializer.DecreaseContainerDepth();
            return new NoFields();
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static NoFields BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }

    public sealed record Skipped : IBincodeSerializable, IBincodeDeserializable<Skipped> {
        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.DecreaseContainerDepth();
        }

        public static Skipped Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            deserializer.DecreaseContainerDepth();
            return new Skipped();
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Skipped BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }
    "#);
}

#[test]
fn tuple_struct() {
    #[derive(Facet)]
    struct TupleStruct(String, i32);

    let actual = emit!(TupleStruct as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class TupleStruct : ObservableObject, IBincodeSerializable, IBincodeDeserializable<TupleStruct> {
        [ObservableProperty]
        public required partial string Field0 { get; set; }
        [ObservableProperty]
        public required partial int Field1 { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeStr(Field0);
            serializer.SerializeI32(Field1);
            serializer.DecreaseContainerDepth();
        }

        public static TupleStruct Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var field0 = deserializer.DeserializeStr();
            var field1 = deserializer.DeserializeI32();
            deserializer.DecreaseContainerDepth();
            return new TupleStruct {
                Field0 = field0,
                Field1 = field1,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static TupleStruct BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }
    "#);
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

    let actual = emit!(StructWithFields as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class StructWithFields : ObservableObject, IBincodeSerializable, IBincodeDeserializable<StructWithFields> {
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

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeUnit(Unit);
            serializer.SerializeUnit(Phantom);
            serializer.SerializeBool(Bool);
            serializer.SerializeI8(I8);
            serializer.SerializeI16(I16);
            serializer.SerializeI32(I32);
            serializer.SerializeI64(I64);
            serializer.SerializeI128(I128);
            serializer.SerializeU8(U8);
            serializer.SerializeU16(U16);
            serializer.SerializeU32(U32);
            serializer.SerializeU64(U64);
            serializer.SerializeU128(U128);
            serializer.SerializeF32(F32);
            serializer.SerializeF64(F64);
            CharSerde.Serialize(Char, serializer);
            serializer.SerializeStr(String);
            serializer.DecreaseContainerDepth();
        }

        public static StructWithFields Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var unit = deserializer.DeserializeUnit();
            var phantom = deserializer.DeserializeUnit();
            var @bool = deserializer.DeserializeBool();
            var i8 = deserializer.DeserializeI8();
            var i16 = deserializer.DeserializeI16();
            var i32 = deserializer.DeserializeI32();
            var i64 = deserializer.DeserializeI64();
            var i128 = deserializer.DeserializeI128();
            var u8 = deserializer.DeserializeU8();
            var u16 = deserializer.DeserializeU16();
            var u32 = deserializer.DeserializeU32();
            var u64 = deserializer.DeserializeU64();
            var u128 = deserializer.DeserializeU128();
            var f32 = deserializer.DeserializeF32();
            var f64 = deserializer.DeserializeF64();
            var @char = CharSerde.Deserialize(deserializer);
            var @string = deserializer.DeserializeStr();
            deserializer.DecreaseContainerDepth();
            return new StructWithFields {
                Unit = unit,
                Phantom = phantom,
                Bool = @bool,
                I8 = i8,
                I16 = i16,
                I32 = i32,
                I64 = i64,
                I128 = i128,
                U8 = u8,
                U16 = u16,
                U32 = u32,
                U64 = u64,
                U128 = u128,
                F32 = f32,
                F64 = f64,
                Char = @char,
                String = @string,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static StructWithFields BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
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

    let actual = emit!(Outer as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class Inner1 : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Inner1> {
        [ObservableProperty]
        public required partial string Field1 { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeStr(Field1);
            serializer.DecreaseContainerDepth();
        }

        public static Inner1 Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var field1 = deserializer.DeserializeStr();
            deserializer.DecreaseContainerDepth();
            return new Inner1 {
                Field1 = field1,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Inner1 BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }

    public partial class Inner2 : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Inner2> {
        [ObservableProperty]
        public required partial string Value { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeStr(Value);
            serializer.DecreaseContainerDepth();
        }

        public static Inner2 Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var value = deserializer.DeserializeStr();
            deserializer.DecreaseContainerDepth();
            return new Inner2 {
                Value = value,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Inner2 BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }

    public partial class Inner3 : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Inner3> {
        [ObservableProperty]
        public required partial string Field0 { get; set; }
        [ObservableProperty]
        public required partial int Field1 { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeStr(Field0);
            serializer.SerializeI32(Field1);
            serializer.DecreaseContainerDepth();
        }

        public static Inner3 Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var field0 = deserializer.DeserializeStr();
            var field1 = deserializer.DeserializeI32();
            deserializer.DecreaseContainerDepth();
            return new Inner3 {
                Field0 = field0,
                Field1 = field1,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Inner3 BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }

    public partial class Outer : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Outer> {
        [ObservableProperty]
        public required partial Inner1 One { get; set; }
        [ObservableProperty]
        public required partial Inner2 Two { get; set; }
        [ObservableProperty]
        public required partial Inner3 Three { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            One.Serialize(serializer);
            Two.Serialize(serializer);
            Three.Serialize(serializer);
            serializer.DecreaseContainerDepth();
        }

        public static Outer Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var one = Inner1.Deserialize(deserializer);
            var two = Inner2.Deserialize(deserializer);
            var three = Inner3.Deserialize(deserializer);
            deserializer.DecreaseContainerDepth();
            return new Outer {
                One = one,
                Two = two,
                Three = three,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Outer BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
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

    let actual = emit!(MyStruct as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class MyStruct : ObservableObject, IBincodeSerializable, IBincodeDeserializable<MyStruct> {
        [ObservableProperty]
        public required partial (string, int) One { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeStr(One.Item1);
            serializer.SerializeI32(One.Item2);
            serializer.DecreaseContainerDepth();
        }

        public static MyStruct Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var one_item1 = deserializer.DeserializeStr();
            var one_item2 = deserializer.DeserializeI32();
            var one = (one_item1, one_item2);
            deserializer.DecreaseContainerDepth();
            return new MyStruct {
                One = one,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static MyStruct BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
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

    let actual = emit!(MyStruct as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class MyStruct : ObservableObject, IBincodeSerializable, IBincodeDeserializable<MyStruct> {
        [ObservableProperty]
        public required partial (string, int, ushort) One { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeStr(One.Item1);
            serializer.SerializeI32(One.Item2);
            serializer.SerializeU16(One.Item3);
            serializer.DecreaseContainerDepth();
        }

        public static MyStruct Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var one_item1 = deserializer.DeserializeStr();
            var one_item2 = deserializer.DeserializeI32();
            var one_item3 = deserializer.DeserializeU16();
            var one = (one_item1, one_item2, one_item3);
            deserializer.DecreaseContainerDepth();
            return new MyStruct {
                One = one,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static MyStruct BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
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

    let actual = emit!(MyStruct as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class MyStruct : ObservableObject, IBincodeSerializable, IBincodeDeserializable<MyStruct> {
        [ObservableProperty]
        public required partial (string, int, ushort, float) One { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeStr(One.Item1);
            serializer.SerializeI32(One.Item2);
            serializer.SerializeU16(One.Item3);
            serializer.SerializeF32(One.Item4);
            serializer.DecreaseContainerDepth();
        }

        public static MyStruct Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var one_item1 = deserializer.DeserializeStr();
            var one_item2 = deserializer.DeserializeI32();
            var one_item3 = deserializer.DeserializeU16();
            var one_item4 = deserializer.DeserializeF32();
            var one = (one_item1, one_item2, one_item3, one_item4);
            deserializer.DecreaseContainerDepth();
            return new MyStruct {
                One = one,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static MyStruct BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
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

    let actual = emit!(MyStruct as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class MyStruct : ObservableObject, IBincodeSerializable, IBincodeDeserializable<MyStruct> {
        [ObservableProperty]
        public required partial byte[] Data { get; set; }
        [ObservableProperty]
        public required partial string Name { get; set; }
        [ObservableProperty]
        public required partial byte[] Header { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeBytes(Data);
            serializer.SerializeStr(Name);
            serializer.SerializeBytes(Header);
            serializer.DecreaseContainerDepth();
        }

        public static MyStruct Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var data = deserializer.DeserializeBytes();
            var name = deserializer.DeserializeStr();
            var header = deserializer.DeserializeBytes();
            deserializer.DecreaseContainerDepth();
            return new MyStruct {
                Data = data,
                Name = name,
                Header = header,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static MyStruct BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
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

    let actual = emit!(MyStruct as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class MyStruct : ObservableObject, IBincodeSerializable, IBincodeDeserializable<MyStruct> {
        [ObservableProperty]
        public required partial byte[] Data { get; set; }
        [ObservableProperty]
        public required partial string Name { get; set; }
        [ObservableProperty]
        public required partial byte[] Header { get; set; }
        [ObservableProperty]
        public partial ObservableCollection<byte>? OptionalBytes { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeBytes(Data);
            serializer.SerializeStr(Name);
            serializer.SerializeBytes(Header);
            BincodeContainers.SerializeOptionRef(OptionalBytes, serializer, (item, s) => BincodeContainers.SerializeCollection(item, s, (item, s) => s.SerializeU8(item)));
            serializer.DecreaseContainerDepth();
        }

        public static MyStruct Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var data = deserializer.DeserializeBytes();
            var name = deserializer.DeserializeStr();
            var header = deserializer.DeserializeBytes();
            var optionalBytes = BincodeContainers.DeserializeOptionRef(deserializer, d => BincodeContainers.DeserializeList(d, d => d.DeserializeU8()));
            deserializer.DecreaseContainerDepth();
            return new MyStruct {
                Data = data,
                Name = name,
                Header = header,
                OptionalBytes = optionalBytes,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static MyStruct BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }
    "#);
}

/// A property named like a type hides it from a static call in the class's
/// static `Deserialize` (CS0120) unless its type is that type, so the call
/// goes through the type's `global::` qualified name (#159).
#[test]
fn property_named_like_a_type_qualifies_static_calls_on_it() {
    #[derive(Facet)]
    struct Presence {
        x: u32,
    }

    #[derive(Facet)]
    struct Card {
        presence: Vec<Presence>,
    }

    #[derive(Facet)]
    struct Badge {
        presence: u32,
        other: Presence,
    }

    let actual = emit!(Card, Badge as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class Badge : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Badge> {
        [ObservableProperty]
        public required partial uint Presence { get; set; }
        [ObservableProperty]
        public required partial Presence Other { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeU32(Presence);
            Other.Serialize(serializer);
            serializer.DecreaseContainerDepth();
        }

        public static Badge Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var presence = deserializer.DeserializeU32();
            var other = global::Test.Presence.Deserialize(deserializer);
            deserializer.DecreaseContainerDepth();
            return new Badge {
                Presence = presence,
                Other = other,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Badge BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }

    public partial class Card : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Card> {
        [ObservableProperty]
        public required partial ObservableCollection<Presence> Presence { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            BincodeContainers.SerializeCollection(Presence, serializer, (item, s) => item.Serialize(s));
            serializer.DecreaseContainerDepth();
        }

        public static Card Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var presence = BincodeContainers.DeserializeList(deserializer, d => global::Test.Presence.Deserialize(d));
            deserializer.DecreaseContainerDepth();
            return new Card {
                Presence = presence,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Card BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }

    public partial class Presence : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Presence> {
        [ObservableProperty]
        public required partial uint X { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeU32(X);
            serializer.DecreaseContainerDepth();
        }

        public static Presence Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var x = deserializer.DeserializeU32();
            deserializer.DecreaseContainerDepth();
            return new Presence {
                X = x,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Presence BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }
    "#);
}

/// A property of the type it's named after needs no qualification — C#'s
/// "Color Color" rule lets the name mean the type — and stays bare.
#[test]
fn property_named_after_its_own_type_leaves_static_calls_bare() {
    #[derive(Facet)]
    struct Presence {
        x: u32,
    }

    #[derive(Facet)]
    struct Card {
        presence: Presence,
    }

    #[derive(Facet)]
    struct Pass {
        presence: Option<Presence>,
    }

    let actual = emit!(Card, Pass as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class Card : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Card> {
        [ObservableProperty]
        public required partial Presence Presence { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            Presence.Serialize(serializer);
            serializer.DecreaseContainerDepth();
        }

        public static Card Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var presence = Presence.Deserialize(deserializer);
            deserializer.DecreaseContainerDepth();
            return new Card {
                Presence = presence,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Card BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }

    public partial class Pass : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Pass> {
        [ObservableProperty]
        public partial Presence? Presence { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            BincodeContainers.SerializeOptionRef(Presence, serializer, (item, s) => item.Serialize(s));
            serializer.DecreaseContainerDepth();
        }

        public static Pass Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var presence = BincodeContainers.DeserializeOptionRef(deserializer, d => Presence.Deserialize(d));
            deserializer.DecreaseContainerDepth();
            return new Pass {
                Presence = presence,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Pass BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }

    public partial class Presence : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Presence> {
        [ObservableProperty]
        public required partial uint X { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeU32(X);
            serializer.DecreaseContainerDepth();
        }

        public static Presence Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var x = deserializer.DeserializeU32();
            deserializer.DecreaseContainerDepth();
            return new Presence {
                X = x,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Presence BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }
    "#);
}

/// A property named like a static class (`{Enum}Bincode`, `BincodeContainers`,
/// `UuidSerde`) hides it, in `Serialize` as well as `Deserialize`.
#[test]
fn property_named_like_a_static_class_qualifies_calls_on_it() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Mood {
        Happy,
        Sad,
    }

    #[derive(Facet)]
    struct Tally {
        mood_bincode: u32,
        mood: Mood,
        bincode_containers: Vec<u32>,
        uuid_serde: u32,
        id: uuid::Uuid,
    }

    let actual = emit!(Tally as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public enum Mood {
        Happy,
        Sad
    }

    /// <summary>
    /// Reads and writes <see cref="Mood"/> in the Bincode format.
    /// </summary>
    public static class MoodBincode {
        public static void Serialize(Mood value, ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeVariantIndex((uint)value);
            serializer.DecreaseContainerDepth();
        }

        public static Mood Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            deserializer.DecreaseContainerDepth();
            return index switch
            {
                0 => Mood.Happy,
                1 => Mood.Sad,
                _ => throw new DeserializationError("Unknown variant index for Mood: " + index),
            };
        }

        public static byte[] BincodeSerialize(Mood value)
        {
            var serializer = new BincodeSerializer();
            Serialize(value, serializer);
            return serializer.GetBytes();
        }

        public static Mood BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }

    public partial class Tally : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Tally> {
        [ObservableProperty]
        public required partial uint MoodBincode { get; set; }
        [ObservableProperty]
        public required partial Mood Mood { get; set; }
        [ObservableProperty]
        public required partial ObservableCollection<uint> BincodeContainers { get; set; }
        [ObservableProperty]
        public required partial uint UuidSerde { get; set; }
        [ObservableProperty]
        public required partial Guid Id { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeU32(MoodBincode);
            global::Test.MoodBincode.Serialize(Mood, serializer);
            global::Facet.Runtime.Bincode.BincodeContainers.SerializeCollection(BincodeContainers, serializer, (item, s) => s.SerializeU32(item));
            serializer.SerializeU32(UuidSerde);
            global::Test.UuidSerde.Serialize(Id, serializer);
            serializer.DecreaseContainerDepth();
        }

        public static Tally Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var moodBincode = deserializer.DeserializeU32();
            var mood = global::Test.MoodBincode.Deserialize(deserializer);
            var bincodeContainers = global::Facet.Runtime.Bincode.BincodeContainers.DeserializeList(deserializer, d => d.DeserializeU32());
            var uuidSerde = deserializer.DeserializeU32();
            var id = global::Test.UuidSerde.Deserialize(deserializer);
            deserializer.DecreaseContainerDepth();
            return new Tally {
                MoodBincode = moodBincode,
                Mood = mood,
                BincodeContainers = bincodeContainers,
                UuidSerde = uuidSerde,
                Id = id,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Tally BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }
    "#);
}

/// A one-element tuple is written as its element, as Rust's bincode does
/// (#236).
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

    let actual = emit!(Singles as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class Singles : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Singles> {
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

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeU8(Number);
            serializer.SerializeStr(Text);
            BincodeContainers.SerializeCollection(List, serializer, (item, s) => s.SerializeU8(item));
            BincodeContainers.SerializeOptionRef(MaybeText, serializer, (item, s) => s.SerializeStr(item));
            serializer.SerializeU8(Nested.Item1);
            serializer.SerializeU16(Nested.Item2);
            serializer.DecreaseContainerDepth();
        }

        public static Singles Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var number = deserializer.DeserializeU8();
            var text = deserializer.DeserializeStr();
            var list = BincodeContainers.DeserializeList(deserializer, d => d.DeserializeU8());
            var maybeText = BincodeContainers.DeserializeOptionRef(deserializer, d => d.DeserializeStr());
            var nested_item1 = deserializer.DeserializeU8();
            var nested_item2 = deserializer.DeserializeU16();
            var nested = (nested_item1, nested_item2);
            deserializer.DecreaseContainerDepth();
            return new Singles {
                Number = number,
                Text = text,
                List = list,
                MaybeText = maybeText,
                Nested = nested,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Singles BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }
    "#);
}

/// A property named like its struct would be a member named like its
/// enclosing type (CS0542), so it takes a trailing underscore (#268): the
/// backing field `_keys_` makes the property `Keys_`. The newtype `Value`'s
/// `Value` and the tuple `Field1`'s `Field1` are renamed the same way, and the
/// other properties are unchanged.
#[test]
fn structs_with_a_property_named_like_the_struct_rename_it() {
    #[derive(Facet)]
    struct Keys {
        keys: Vec<String>,
        next_cursor: u64,
    }

    #[derive(Facet)]
    struct Value(u32);

    #[derive(Facet)]
    struct Field1(u32, u32);

    let actual = emit!(Keys, Value, Field1 as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class Field1 : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Field1> {
        [ObservableProperty]
        public required partial uint Field0 { get; set; }
        [ObservableProperty]
        public required partial uint Field1_ { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeU32(Field0);
            serializer.SerializeU32(Field1_);
            serializer.DecreaseContainerDepth();
        }

        public static Field1 Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var field0 = deserializer.DeserializeU32();
            var field1 = deserializer.DeserializeU32();
            deserializer.DecreaseContainerDepth();
            return new Field1 {
                Field0 = field0,
                Field1_ = field1,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Field1 BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }

    public partial class Keys : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Keys> {
        [ObservableProperty]
        public required partial ObservableCollection<string> Keys_ { get; set; }
        [ObservableProperty]
        public required partial ulong NextCursor { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            BincodeContainers.SerializeCollection(Keys_, serializer, (item, s) => s.SerializeStr(item));
            serializer.SerializeU64(NextCursor);
            serializer.DecreaseContainerDepth();
        }

        public static Keys Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var keys = BincodeContainers.DeserializeList(deserializer, d => d.DeserializeStr());
            var nextCursor = deserializer.DeserializeU64();
            deserializer.DecreaseContainerDepth();
            return new Keys {
                Keys_ = keys,
                NextCursor = nextCursor,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Keys BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }

    public partial class Value : ObservableObject, IBincodeSerializable, IBincodeDeserializable<Value> {
        [ObservableProperty]
        public required partial uint Value_ { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeU32(Value_);
            serializer.DecreaseContainerDepth();
        }

        public static Value Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var value = deserializer.DeserializeU32();
            deserializer.DecreaseContainerDepth();
            return new Value {
                Value_ = value,
            };
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Value BincodeDeserialize(byte[] input)
        {
            if (input is null)
            {
                throw new DeserializationError("Cannot deserialize null array");
            }
            var deserializer = new BincodeDeserializer(input);
            var value = Deserialize(deserializer);
            if (deserializer.GetBufferOffset() < input.Length)
            {
                throw new DeserializationError("Some input bytes were not read");
            }
            return value;
        }
    }
    "#);
}
