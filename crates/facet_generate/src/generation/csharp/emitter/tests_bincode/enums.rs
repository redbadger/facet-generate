//! Bincode enum tests — unit-only enums (`{EnumName}Bincode` static helper)
//! and mixed-variant enums (`abstract record` hierarchy with `partial record`
//! overrides).

#![allow(clippy::too_many_lines)]

use facet::Facet;

use super::super::*;
use crate::{emit, generation::bincode::BincodePlugin};

#[test]
fn struct_variant_with_csharp_keyword_fields_escapes_deserialize_locals() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum KeywordVariant {
        Values { event: bool, lock: bool },
    }

    let actual = emit!(KeywordVariant as CSharp with BincodePlugin).unwrap();

    assert!(
        actual.contains("var @event = deserializer.DeserializeBool();"),
        "{actual}"
    );
    assert!(
        actual.contains("var @lock = deserializer.DeserializeBool();"),
        "{actual}"
    );
    assert!(
        actual.contains("return new Values(@event, @lock);"),
        "{actual}"
    );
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

    let actual = emit!(EnumWithUnitVariants as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public enum EnumWithUnitVariants {
        Variant1,
        Variant2,
        Variant3
    }

    /// <summary>
    /// Bincode serialization helpers for <see cref="EnumWithUnitVariants"/>.
    /// </summary>
    public static class EnumWithUnitVariantsBincode {
        public static void Serialize(EnumWithUnitVariants value, ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeVariantIndex((uint)value);
            serializer.DecreaseContainerDepth();
        }

        public static EnumWithUnitVariants Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            deserializer.DecreaseContainerDepth();
            return index switch
            {
                0 => EnumWithUnitVariants.Variant1,
                1 => EnumWithUnitVariants.Variant2,
                2 => EnumWithUnitVariants.Variant3,
                _ => throw new DeserializationError("Unknown variant index for EnumWithUnitVariants: " + index),
            }
            ;
        }

        public static byte[] BincodeSerialize(EnumWithUnitVariants value)
        {
            var serializer = new BincodeSerializer();
            Serialize(value, serializer);
            return serializer.GetBytes();
        }

        public static EnumWithUnitVariants BincodeDeserialize(byte[] input)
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
fn enum_with_unit_struct_variants() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Variant1 {},
    }

    let actual = emit!(MyEnum as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record MyEnum : IFacetSerializable, IFacetDeserializable<MyEnum> {
        public sealed partial record Variant1() : MyEnum;

        public abstract void Serialize(ISerializer serializer);

        private static MyEnum DeserializeVariant1(IDeserializer deserializer)
        {
            return new Variant1();
        }

        public sealed partial record Variant1
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.DecreaseContainerDepth();
            }

        }
        public static MyEnum Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            MyEnum value = index switch
            {
                0 => DeserializeVariant1(deserializer),
                _ => throw new DeserializationError("Unknown variant index for MyEnum: " + index),
            }
            ;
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

    let actual = emit!(MyEnum as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record MyEnum : IFacetSerializable, IFacetDeserializable<MyEnum> {
        public sealed partial record Variant1(string Value) : MyEnum;

        public abstract void Serialize(ISerializer serializer);

        private static MyEnum DeserializeVariant1(IDeserializer deserializer)
        {
            var value = deserializer.DeserializeStr();
            return new Variant1(value);
        }

        public sealed partial record Variant1
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.SerializeStr(Value);
                serializer.DecreaseContainerDepth();
            }

        }
        public static MyEnum Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            MyEnum value = index switch
            {
                0 => DeserializeVariant1(deserializer),
                _ => throw new DeserializationError("Unknown variant index for MyEnum: " + index),
            }
            ;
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

    let actual = emit!(MyEnum as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record MyEnum : IFacetSerializable, IFacetDeserializable<MyEnum> {
        public sealed partial record Variant1(string Value) : MyEnum;

        public sealed partial record Variant2(int Value) : MyEnum;

        public abstract void Serialize(ISerializer serializer);

        private static MyEnum DeserializeVariant1(IDeserializer deserializer)
        {
            var value = deserializer.DeserializeStr();
            return new Variant1(value);
        }

        public sealed partial record Variant1
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.SerializeStr(Value);
                serializer.DecreaseContainerDepth();
            }

        }
        private static MyEnum DeserializeVariant2(IDeserializer deserializer)
        {
            var value = deserializer.DeserializeI32();
            return new Variant2(value);
        }

        public sealed partial record Variant2
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(1);
                serializer.SerializeI32(Value);
                serializer.DecreaseContainerDepth();
            }

        }
        public static MyEnum Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            MyEnum value = index switch
            {
                0 => DeserializeVariant1(deserializer),
                1 => DeserializeVariant2(deserializer),
                _ => throw new DeserializationError("Unknown variant index for MyEnum: " + index),
            }
            ;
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

    let actual = emit!(MyEnum as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record MyEnum : IFacetSerializable, IFacetDeserializable<MyEnum> {
        public sealed partial record Variant1(string Field0, int Field1) : MyEnum;

        public sealed partial record Variant2(bool Field0, double Field1, byte Field2) : MyEnum;

        public abstract void Serialize(ISerializer serializer);

        private static MyEnum DeserializeVariant1(IDeserializer deserializer)
        {
            var field0 = deserializer.DeserializeStr();
            var field1 = deserializer.DeserializeI32();
            return new Variant1(field0, field1);
        }

        public sealed partial record Variant1
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.SerializeStr(Field0);
                serializer.SerializeI32(Field1);
                serializer.DecreaseContainerDepth();
            }

        }
        private static MyEnum DeserializeVariant2(IDeserializer deserializer)
        {
            var field0 = deserializer.DeserializeBool();
            var field1 = deserializer.DeserializeF64();
            var field2 = deserializer.DeserializeU8();
            return new Variant2(field0, field1, field2);
        }

        public sealed partial record Variant2
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(1);
                serializer.SerializeBool(Field0);
                serializer.SerializeF64(Field1);
                serializer.SerializeU8(Field2);
                serializer.DecreaseContainerDepth();
            }

        }
        public static MyEnum Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            MyEnum value = index switch
            {
                0 => DeserializeVariant1(deserializer),
                1 => DeserializeVariant2(deserializer),
                _ => throw new DeserializationError("Unknown variant index for MyEnum: " + index),
            }
            ;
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

    let actual = emit!(MyEnum as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record MyEnum : IFacetSerializable, IFacetDeserializable<MyEnum> {
        public sealed partial record Variant1(string Field1, int Field2) : MyEnum;

        public abstract void Serialize(ISerializer serializer);

        private static MyEnum DeserializeVariant1(IDeserializer deserializer)
        {
            var field1 = deserializer.DeserializeStr();
            var field2 = deserializer.DeserializeI32();
            return new Variant1(field1, field2);
        }

        public sealed partial record Variant1
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.SerializeStr(Field1);
                serializer.SerializeI32(Field2);
                serializer.DecreaseContainerDepth();
            }

        }
        public static MyEnum Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            MyEnum value = index switch
            {
                0 => DeserializeVariant1(deserializer),
                _ => throw new DeserializationError("Unknown variant index for MyEnum: " + index),
            }
            ;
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

    let actual = emit!(MyEnum as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record MyEnum : IFacetSerializable, IFacetDeserializable<MyEnum> {
        public sealed partial record Unit() : MyEnum;

        public sealed partial record NewType(string Value) : MyEnum;

        public sealed partial record Tuple(string Field0, int Field1) : MyEnum;

        public sealed partial record Struct(bool Field) : MyEnum;

        public abstract void Serialize(ISerializer serializer);

        private static MyEnum DeserializeUnit(IDeserializer deserializer)
        {
            return new Unit();
        }

        public sealed partial record Unit
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.DecreaseContainerDepth();
            }

        }
        private static MyEnum DeserializeNewType(IDeserializer deserializer)
        {
            var value = deserializer.DeserializeStr();
            return new NewType(value);
        }

        public sealed partial record NewType
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(1);
                serializer.SerializeStr(Value);
                serializer.DecreaseContainerDepth();
            }

        }
        private static MyEnum DeserializeTuple(IDeserializer deserializer)
        {
            var field0 = deserializer.DeserializeStr();
            var field1 = deserializer.DeserializeI32();
            return new Tuple(field0, field1);
        }

        public sealed partial record Tuple
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(2);
                serializer.SerializeStr(Field0);
                serializer.SerializeI32(Field1);
                serializer.DecreaseContainerDepth();
            }

        }
        private static MyEnum DeserializeStruct(IDeserializer deserializer)
        {
            var field = deserializer.DeserializeBool();
            return new Struct(field);
        }

        public sealed partial record Struct
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(3);
                serializer.SerializeBool(Field);
                serializer.DecreaseContainerDepth();
            }

        }
        public static MyEnum Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            MyEnum value = index switch
            {
                0 => DeserializeUnit(deserializer),
                1 => DeserializeNewType(deserializer),
                2 => DeserializeTuple(deserializer),
                3 => DeserializeStruct(deserializer),
                _ => throw new DeserializationError("Unknown variant index for MyEnum: " + index),
            }
            ;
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
    "#);
}

/// When a field references a C-style enum (all unit variants), bincode
/// serialize must call `{Enum}Bincode.Serialize(val, serializer)` rather than
/// `val.Serialize(serializer)`, because C# enums have no instance methods.
/// Deserialization must similarly use `{Enum}Bincode.Deserialize(deserializer)`.
#[test]
fn c_style_enum_field_uses_static_bincode_helpers() {
    #[derive(Facet)]
    #[allow(dead_code)]
    #[repr(C)]
    enum Color {
        Red,
        Green,
        Blue,
    }

    #[derive(Facet)]
    struct Painted {
        color: Color,
    }

    let actual = emit!(Painted as CSharp with BincodePlugin).unwrap();
    assert!(
        actual.contains("ColorBincode.Serialize(Color, serializer)"),
        "c-style enum serialize should dispatch to static helper\n{actual}"
    );
    assert!(
        actual.contains("ColorBincode.Deserialize(deserializer)"),
        "c-style enum deserialize should dispatch to static helper\n{actual}"
    );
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

    let actual = emit!(KeywordEnum as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record KeywordEnum : IFacetSerializable, IFacetDeserializable<KeywordEnum> {
        public sealed partial record Default() : KeywordEnum;

        public sealed partial record Switch(string Value) : KeywordEnum;

        public sealed partial record Where(int In, string Default) : KeywordEnum {
            public new string Default { get; init; } = Default;
        }

        public abstract void Serialize(ISerializer serializer);

        private static KeywordEnum DeserializeDefault(IDeserializer deserializer)
        {
            return new Default();
        }

        public sealed partial record Default
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.DecreaseContainerDepth();
            }

        }
        private static KeywordEnum DeserializeSwitch(IDeserializer deserializer)
        {
            var value = deserializer.DeserializeStr();
            return new Switch(value);
        }

        public sealed partial record Switch
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(1);
                serializer.SerializeStr(Value);
                serializer.DecreaseContainerDepth();
            }

        }
        private static KeywordEnum DeserializeWhere(IDeserializer deserializer)
        {
            var @in = deserializer.DeserializeI32();
            var @default = deserializer.DeserializeStr();
            return new Where(@in, @default);
        }

        public sealed partial record Where
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(2);
                serializer.SerializeI32(In);
                serializer.SerializeStr(Default);
                serializer.DecreaseContainerDepth();
            }

        }
        public static KeywordEnum Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            KeywordEnum value = index switch
            {
                0 => DeserializeDefault(deserializer),
                1 => DeserializeSwitch(deserializer),
                2 => DeserializeWhere(deserializer),
                _ => throw new DeserializationError("Unknown variant index for KeywordEnum: " + index),
            }
            ;
            deserializer.DecreaseContainerDepth();
            return value;
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static KeywordEnum BincodeDeserialize(byte[] input)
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

/// A property of a variant's nested record is in scope in the variant's
/// `Serialize` override, where one named like a helper class hides it, but
/// not in the base record's static `Deserialize{Variant}`, where a static call
/// on a type stays bare (#159).
#[test]
fn variant_property_named_like_a_helper_class_qualifies_calls_on_it() {
    #[derive(Facet)]
    struct Presence {
        x: u32,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Mood {
        Happy,
        Sad,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Event {
        Seen { presence: u32, other: Presence },
        Moody { mood_bincode: u32, mood: Mood },
    }

    let actual = emit!(Event as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record Event : IFacetSerializable, IFacetDeserializable<Event> {
        public sealed partial record Seen(uint Presence, Presence Other) : Event;

        public sealed partial record Moody(uint MoodBincode, Mood Mood) : Event;

        public abstract void Serialize(ISerializer serializer);

        private static Event DeserializeSeen(IDeserializer deserializer)
        {
            var presence = deserializer.DeserializeU32();
            var other = Presence.Deserialize(deserializer);
            return new Seen(presence, other);
        }

        public sealed partial record Seen
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.SerializeU32(Presence);
                Other.Serialize(serializer);
                serializer.DecreaseContainerDepth();
            }

        }
        private static Event DeserializeMoody(IDeserializer deserializer)
        {
            var moodBincode = deserializer.DeserializeU32();
            var mood = MoodBincode.Deserialize(deserializer);
            return new Moody(moodBincode, mood);
        }

        public sealed partial record Moody
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(1);
                serializer.SerializeU32(MoodBincode);
                global::Test.MoodBincode.Serialize(Mood, serializer);
                serializer.DecreaseContainerDepth();
            }

        }
        public static Event Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            Event value = index switch
            {
                0 => DeserializeSeen(deserializer),
                1 => DeserializeMoody(deserializer),
                _ => throw new DeserializationError("Unknown variant index for Event: " + index),
            }
            ;
            deserializer.DecreaseContainerDepth();
            return value;
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Event BincodeDeserialize(byte[] input)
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

    public enum Mood {
        Happy,
        Sad
    }

    /// <summary>
    /// Bincode serialization helpers for <see cref="Mood"/>.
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
            }
            ;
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

    public partial class Presence : ObservableObject, IFacetSerializable, IFacetDeserializable<Presence> {
        [ObservableProperty]
        private uint _x;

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

/// Inside a variant hierarchy a variant's name hides a type of the same name
/// (#174). The payload of `Presence(Presence)` is written through its
/// `global::` name, since bare it would mean the variant itself (CS8910).
#[test]
fn newtype_variant_named_like_its_payload_type_qualifies_the_type() {
    #[derive(Facet)]
    struct Presence {
        x: u32,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Event {
        Presence(Presence),
    }

    let actual = emit!(Event as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record Event : IFacetSerializable, IFacetDeserializable<Event> {
        public sealed partial record Presence(global::Test.Presence Value) : Event;

        public abstract void Serialize(ISerializer serializer);

        private static Event DeserializePresence(IDeserializer deserializer)
        {
            var value = global::Test.Presence.Deserialize(deserializer);
            return new Presence(value);
        }

        public sealed partial record Presence
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                Value.Serialize(serializer);
                serializer.DecreaseContainerDepth();
            }

        }
        public static Event Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            Event value = index switch
            {
                0 => DeserializePresence(deserializer),
                _ => throw new DeserializationError("Unknown variant index for Event: " + index),
            }
            ;
            deserializer.DecreaseContainerDepth();
            return value;
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Event BincodeDeserialize(byte[] input)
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

    public partial class Presence : ObservableObject, IFacetSerializable, IFacetDeserializable<Presence> {
        [ObservableProperty]
        private uint _x;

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

/// A sibling variant's name hides a type too, however deep in the field's
/// type it appears, so `Presence` there would mean the variant `Event.Presence`
/// (#174).
#[test]
fn struct_variant_field_of_a_type_named_like_a_sibling_variant_qualifies_the_type() {
    #[derive(Facet)]
    struct Presence {
        x: u32,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Event {
        Presence {
            x: u32,
        },
        Seen {
            other: Presence,
            others: Vec<Option<Presence>>,
        },
    }

    let actual = emit!(Event as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record Event : IFacetSerializable, IFacetDeserializable<Event> {
        public sealed partial record Presence(uint X) : Event;

        public sealed partial record Seen(global::Test.Presence Other, ObservableCollection<global::Test.Presence?> Others) : Event {
            private static readonly global::System.Collections.Generic.IEqualityComparer<ObservableCollection<global::Test.Presence?>> _comparer1 = StructuralEquality.List(global::System.Collections.Generic.EqualityComparer<global::Test.Presence?>.Default);

            public bool Equals(Seen? other) =>
                other is not null
                && base.Equals(other)
                && global::System.Collections.Generic.EqualityComparer<global::Test.Presence>.Default.Equals(Other, other.Other)
                && _comparer1.Equals(Others, other.Others);

            public override int GetHashCode() {
                var hash = new global::System.HashCode();
                hash.Add(base.GetHashCode());
                hash.Add(Other);
                hash.Add(Others, _comparer1);
                return hash.ToHashCode();
            }
        }

        public abstract void Serialize(ISerializer serializer);

        private static Event DeserializePresence(IDeserializer deserializer)
        {
            var x = deserializer.DeserializeU32();
            return new Presence(x);
        }

        public sealed partial record Presence
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.SerializeU32(X);
                serializer.DecreaseContainerDepth();
            }

        }
        private static Event DeserializeSeen(IDeserializer deserializer)
        {
            var other = global::Test.Presence.Deserialize(deserializer);
            var others = FacetHelpers.DeserializeList(deserializer, d => FacetHelpers.DeserializeOptionRef(d, d => global::Test.Presence.Deserialize(d)));
            return new Seen(other, others);
        }

        public sealed partial record Seen
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(1);
                Other.Serialize(serializer);
                FacetHelpers.SerializeCollection(Others, serializer, (item, s) => FacetHelpers.SerializeOptionRef(item, s, (item, s) => item.Serialize(s)));
                serializer.DecreaseContainerDepth();
            }

        }
        public static Event Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            Event value = index switch
            {
                0 => DeserializePresence(deserializer),
                1 => DeserializeSeen(deserializer),
                _ => throw new DeserializationError("Unknown variant index for Event: " + index),
            }
            ;
            deserializer.DecreaseContainerDepth();
            return value;
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Event BincodeDeserialize(byte[] input)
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

    public partial class Presence : ObservableObject, IFacetSerializable, IFacetDeserializable<Presence> {
        [ObservableProperty]
        private uint _x;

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

/// A positional property named like a sibling variant is declared again with
/// `new`, so it hides the inherited nested record rather than colliding with
/// it (CS8866, #174).
#[test]
fn struct_variant_field_named_like_a_sibling_variant_redeclares_the_property() {
    #[derive(Facet)]
    struct Presence {
        x: u32,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Event {
        Presence(Presence),
        Seen { presence: u32, other: Presence },
    }

    let actual = emit!(Event as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record Event : IFacetSerializable, IFacetDeserializable<Event> {
        public sealed partial record Presence(global::Test.Presence Value) : Event;

        public sealed partial record Seen(uint Presence, global::Test.Presence Other) : Event {
            public new uint Presence { get; init; } = Presence;
        }

        public abstract void Serialize(ISerializer serializer);

        private static Event DeserializePresence(IDeserializer deserializer)
        {
            var value = global::Test.Presence.Deserialize(deserializer);
            return new Presence(value);
        }

        public sealed partial record Presence
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                Value.Serialize(serializer);
                serializer.DecreaseContainerDepth();
            }

        }
        private static Event DeserializeSeen(IDeserializer deserializer)
        {
            var presence = deserializer.DeserializeU32();
            var other = global::Test.Presence.Deserialize(deserializer);
            return new Seen(presence, other);
        }

        public sealed partial record Seen
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(1);
                serializer.SerializeU32(Presence);
                Other.Serialize(serializer);
                serializer.DecreaseContainerDepth();
            }

        }
        public static Event Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            Event value = index switch
            {
                0 => DeserializePresence(deserializer),
                1 => DeserializeSeen(deserializer),
                _ => throw new DeserializationError("Unknown variant index for Event: " + index),
            }
            ;
            deserializer.DecreaseContainerDepth();
            return value;
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Event BincodeDeserialize(byte[] input)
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

    public partial class Presence : ObservableObject, IFacetSerializable, IFacetDeserializable<Presence> {
        [ObservableProperty]
        private uint _x;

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

/// The same for the properties a newtype and a tuple variant name
/// themselves: `Value` beside a variant `Value`, and `Field0` beside a variant
/// `Field0` (CS8866, #174).
#[test]
fn newtype_and_tuple_variant_properties_named_like_a_sibling_variant_are_redeclared() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Shape {
        Value { x: u32 },
        Wrap(u32),
        Pair(u32, u32),
        Field0,
    }

    let actual = emit!(Shape as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record Shape : IFacetSerializable, IFacetDeserializable<Shape> {
        public sealed partial record Value(uint X) : Shape;

        public sealed partial record Wrap(uint Value) : Shape {
            public new uint Value { get; init; } = Value;
        }

        public sealed partial record Pair(uint Field0, uint Field1) : Shape {
            public new uint Field0 { get; init; } = Field0;
        }

        public sealed partial record Field0() : Shape;

        public abstract void Serialize(ISerializer serializer);

        private static Shape DeserializeValue(IDeserializer deserializer)
        {
            var x = deserializer.DeserializeU32();
            return new Value(x);
        }

        public sealed partial record Value
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.SerializeU32(X);
                serializer.DecreaseContainerDepth();
            }

        }
        private static Shape DeserializeWrap(IDeserializer deserializer)
        {
            var value = deserializer.DeserializeU32();
            return new Wrap(value);
        }

        public sealed partial record Wrap
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(1);
                serializer.SerializeU32(Value);
                serializer.DecreaseContainerDepth();
            }

        }
        private static Shape DeserializePair(IDeserializer deserializer)
        {
            var field0 = deserializer.DeserializeU32();
            var field1 = deserializer.DeserializeU32();
            return new Pair(field0, field1);
        }

        public sealed partial record Pair
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(2);
                serializer.SerializeU32(Field0);
                serializer.SerializeU32(Field1);
                serializer.DecreaseContainerDepth();
            }

        }
        private static Shape DeserializeField0(IDeserializer deserializer)
        {
            return new Field0();
        }

        public sealed partial record Field0
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(3);
                serializer.DecreaseContainerDepth();
            }

        }
        public static Shape Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            Shape value = index switch
            {
                0 => DeserializeValue(deserializer),
                1 => DeserializeWrap(deserializer),
                2 => DeserializePair(deserializer),
                3 => DeserializeField0(deserializer),
                _ => throw new DeserializationError("Unknown variant index for Shape: " + index),
            }
            ;
            deserializer.DecreaseContainerDepth();
            return value;
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Shape BincodeDeserialize(byte[] input)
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

/// A property named like its own variant would be a member named like its
/// enclosing type (CS0542), so it takes a trailing underscore (#193). Here
/// `Presence`'s `presence`, the newtype `Value`'s `Value` and the tuple
/// `Field0`'s `Field0`; `Presence`'s `Status` is only named like a sibling,
/// so it is declared again with `new`, as before.
#[test]
fn variants_with_a_property_named_like_the_variant_rename_it() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Event {
        Presence { presence: u32, status: u8 },
        Status { status: u8 },
        Value(u32),
        Field0(u32, u32),
    }

    let actual = emit!(Event as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record Event : IFacetSerializable, IFacetDeserializable<Event> {
        public sealed partial record Presence(uint Presence_, byte Status) : Event {
            public new byte Status { get; init; } = Status;
        }

        public sealed partial record Status(byte Status_) : Event;

        public sealed partial record Value(uint Value_) : Event;

        public sealed partial record Field0(uint Field0_, uint Field1) : Event;

        public abstract void Serialize(ISerializer serializer);

        private static Event DeserializePresence(IDeserializer deserializer)
        {
            var presence = deserializer.DeserializeU32();
            var status = deserializer.DeserializeU8();
            return new Presence(presence, status);
        }

        public sealed partial record Presence
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.SerializeU32(Presence_);
                serializer.SerializeU8(Status);
                serializer.DecreaseContainerDepth();
            }

        }
        private static Event DeserializeStatus(IDeserializer deserializer)
        {
            var status = deserializer.DeserializeU8();
            return new Status(status);
        }

        public sealed partial record Status
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(1);
                serializer.SerializeU8(Status_);
                serializer.DecreaseContainerDepth();
            }

        }
        private static Event DeserializeValue(IDeserializer deserializer)
        {
            var value = deserializer.DeserializeU32();
            return new Value(value);
        }

        public sealed partial record Value
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(2);
                serializer.SerializeU32(Value_);
                serializer.DecreaseContainerDepth();
            }

        }
        private static Event DeserializeField0(IDeserializer deserializer)
        {
            var field0 = deserializer.DeserializeU32();
            var field1 = deserializer.DeserializeU32();
            return new Field0(field0, field1);
        }

        public sealed partial record Field0
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(3);
                serializer.SerializeU32(Field0_);
                serializer.SerializeU32(Field1);
                serializer.DecreaseContainerDepth();
            }

        }
        public static Event Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            Event value = index switch
            {
                0 => DeserializePresence(deserializer),
                1 => DeserializeStatus(deserializer),
                2 => DeserializeValue(deserializer),
                3 => DeserializeField0(deserializer),
                _ => throw new DeserializationError("Unknown variant index for Event: " + index),
            }
            ;
            deserializer.DecreaseContainerDepth();
            return value;
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Event BincodeDeserialize(byte[] input)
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

/// A data enum's variant named like the enum becomes the record `Event_`
/// (CS0542, #270). Its `Deserialize` method and its `partial record` take the
/// new name too, and the variant index does not change.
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

    let actual = emit!(Event as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record Event : IFacetSerializable, IFacetDeserializable<Event> {
        public sealed partial record Event_(uint Value) : Event;

        public sealed partial record Other() : Event;

        public abstract void Serialize(ISerializer serializer);

        private static Event DeserializeEvent_(IDeserializer deserializer)
        {
            var value = deserializer.DeserializeU32();
            return new Event_(value);
        }

        public sealed partial record Event_
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.SerializeU32(Value);
                serializer.DecreaseContainerDepth();
            }

        }
        private static Event DeserializeOther(IDeserializer deserializer)
        {
            return new Other();
        }

        public sealed partial record Other
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(1);
                serializer.DecreaseContainerDepth();
            }

        }
        public static Event Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            Event value = index switch
            {
                0 => DeserializeEvent_(deserializer),
                1 => DeserializeOther(deserializer),
                _ => throw new DeserializationError("Unknown variant index for Event: " + index),
            }
            ;
            deserializer.DecreaseContainerDepth();
            return value;
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Event BincodeDeserialize(byte[] input)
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
    let actual = emit!(Holder as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record Holder : IFacetSerializable, IFacetDeserializable<Holder> {
        public sealed partial record Holder_(uint Holder) : Holder;

        public abstract void Serialize(ISerializer serializer);

        private static Holder DeserializeHolder_(IDeserializer deserializer)
        {
            var holder = deserializer.DeserializeU32();
            return new Holder_(holder);
        }

        public sealed partial record Holder_
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.SerializeU32(Holder);
                serializer.DecreaseContainerDepth();
            }

        }
        public static Holder Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            Holder value = index switch
            {
                0 => DeserializeHolder_(deserializer),
                _ => throw new DeserializationError("Unknown variant index for Holder: " + index),
            }
            ;
            deserializer.DecreaseContainerDepth();
            return value;
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Holder BincodeDeserialize(byte[] input)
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
    let actual = emit!(Signal as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record Signal : IFacetSerializable, IFacetDeserializable<Signal> {
        public sealed partial record Signal_() : Signal;

        public sealed partial record Level(byte Value) : Signal;

        public abstract void Serialize(ISerializer serializer);

        private static Signal DeserializeSignal_(IDeserializer deserializer)
        {
            return new Signal_();
        }

        public sealed partial record Signal_
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.DecreaseContainerDepth();
            }

        }
        private static Signal DeserializeLevel(IDeserializer deserializer)
        {
            var value = deserializer.DeserializeU8();
            return new Level(value);
        }

        public sealed partial record Level
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(1);
                serializer.SerializeU8(Value);
                serializer.DecreaseContainerDepth();
            }

        }
        public static Signal Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            Signal value = index switch
            {
                0 => DeserializeSignal_(deserializer),
                1 => DeserializeLevel(deserializer),
                _ => throw new DeserializationError("Unknown variant index for Signal: " + index),
            }
            ;
            deserializer.DecreaseContainerDepth();
            return value;
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Signal BincodeDeserialize(byte[] input)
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

/// The record of a data enum is declared with its name in `UpperCamelCase`, so
/// the Bincode methods return that name, not the Rust name (#289). The enum
/// `my_event` is the record `MyEvent`.
#[test]
fn data_enum_with_a_snake_case_name_returns_the_record_name() {
    #[derive(Facet)]
    #[facet(rename = "my_event")]
    #[repr(C)]
    #[allow(unused)]
    enum Event {
        Started(u32),
        Stopped,
    }

    let actual = emit!(Event as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record MyEvent : IFacetSerializable, IFacetDeserializable<MyEvent> {
        public sealed partial record Started(uint Value) : MyEvent;

        public sealed partial record Stopped() : MyEvent;

        public abstract void Serialize(ISerializer serializer);

        private static MyEvent DeserializeStarted(IDeserializer deserializer)
        {
            var value = deserializer.DeserializeU32();
            return new Started(value);
        }

        public sealed partial record Started
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.SerializeU32(Value);
                serializer.DecreaseContainerDepth();
            }

        }
        private static MyEvent DeserializeStopped(IDeserializer deserializer)
        {
            return new Stopped();
        }

        public sealed partial record Stopped
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(1);
                serializer.DecreaseContainerDepth();
            }

        }
        public static MyEvent Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            MyEvent value = index switch
            {
                0 => DeserializeStarted(deserializer),
                1 => DeserializeStopped(deserializer),
                _ => throw new DeserializationError("Unknown variant index for MyEvent: " + index),
            }
            ;
            deserializer.DecreaseContainerDepth();
            return value;
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static MyEvent BincodeDeserialize(byte[] input)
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

    let actual = emit!(Level as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public enum Level {
        Low,
        Mid,
        High
    }

    /// <summary>
    /// Bincode serialization helpers for <see cref="Level"/>.
    /// </summary>
    public static class LevelBincode {
        public static void Serialize(Level value, ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeVariantIndex((uint)value);
            serializer.DecreaseContainerDepth();
        }

        public static Level Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            deserializer.DecreaseContainerDepth();
            return index switch
            {
                0 => Level.Low,
                2 => Level.Mid,
                3 => Level.High,
                _ => throw new DeserializationError("Unknown variant index for Level: " + index),
            }
            ;
        }

        public static byte[] BincodeSerialize(Level value)
        {
            var serializer = new BincodeSerializer();
            Serialize(value, serializer);
            return serializer.GetBytes();
        }

        public static Level BincodeDeserialize(byte[] input)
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

    let actual = emit!(Message as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public abstract record Message : IFacetSerializable, IFacetDeserializable<Message> {
        public sealed partial record Text(string Value) : Message;

        public sealed partial record Point(byte X, byte Y) : Message;

        public sealed partial record Count(byte Value) : Message;

        public abstract void Serialize(ISerializer serializer);

        private static Message DeserializeText(IDeserializer deserializer)
        {
            var value = deserializer.DeserializeStr();
            return new Text(value);
        }

        public sealed partial record Text
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(0);
                serializer.SerializeStr(Value);
                serializer.DecreaseContainerDepth();
            }

        }
        private static Message DeserializePoint(IDeserializer deserializer)
        {
            var x = deserializer.DeserializeU8();
            var y = deserializer.DeserializeU8();
            return new Point(x, y);
        }

        public sealed partial record Point
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(1);
                serializer.SerializeU8(X);
                serializer.SerializeU8(Y);
                serializer.DecreaseContainerDepth();
            }

        }
        private static Message DeserializeCount(IDeserializer deserializer)
        {
            var value = deserializer.DeserializeU8();
            return new Count(value);
        }

        public sealed partial record Count
        {
            public override void Serialize(ISerializer serializer)
            {
                serializer.IncreaseContainerDepth();
                serializer.SerializeVariantIndex(2);
                serializer.SerializeU8(Value);
                serializer.DecreaseContainerDepth();
            }

        }
        public static Message Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            Message value = index switch
            {
                0 => DeserializeText(deserializer),
                2 => DeserializePoint(deserializer),
                3 => DeserializeCount(deserializer),
                _ => throw new DeserializationError("Unknown variant index for Message: " + index),
            }
            ;
            deserializer.DecreaseContainerDepth();
            return value;
        }

        public byte[] BincodeSerialize()
        {
            var serializer = new BincodeSerializer();
            Serialize(serializer);
            return serializer.GetBytes();
        }

        public static Message BincodeDeserialize(byte[] input)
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

    let actual = emit!(Mode as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public enum Mode {
        On,
        Off
    }

    /// <summary>
    /// Bincode serialization helpers for <see cref="Mode"/>.
    /// </summary>
    public static class ModeBincode {
        public static void Serialize(Mode value, ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            serializer.SerializeVariantIndex((uint)value);
            serializer.DecreaseContainerDepth();
        }

        public static Mode Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var index = deserializer.DeserializeVariantIndex();
            deserializer.DecreaseContainerDepth();
            return index switch
            {
                1 => Mode.On,
                2 => Mode.Off,
                _ => throw new DeserializationError("Unknown variant index for Mode: " + index),
            }
            ;
        }

        public static byte[] BincodeSerialize(Mode value)
        {
            var serializer = new BincodeSerializer();
            Serialize(value, serializer);
            return serializer.GetBytes();
        }

        public static Mode BincodeDeserialize(byte[] input)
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
