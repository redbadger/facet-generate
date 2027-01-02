//! Bincode collection tests — `ObservableCollection<T>`, `HashSet<T>`,
//! `Dictionary<K,V>`, fixed-size arrays, nested generics.

#![allow(clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use facet::Facet;

use super::super::*;
use crate::{emit, generation::bincode::BincodePlugin};

#[test]
fn struct_with_vec_field() {
    #[derive(Facet)]
    struct MyStruct {
        items: Vec<String>,
        numbers: Vec<i32>,
        nested_items: Vec<Vec<String>>,
    }

    let actual = emit!(MyStruct as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class MyStruct : ObservableObject, IBincodeSerializable, IBincodeDeserializable<MyStruct> {
        [ObservableProperty]
        public required partial ObservableCollection<string> Items { get; set; }
        [ObservableProperty]
        public required partial ObservableCollection<int> Numbers { get; set; }
        [ObservableProperty]
        public required partial ObservableCollection<ObservableCollection<string>> NestedItems { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            BincodeContainers.SerializeCollection(Items, serializer, (item, s) => s.SerializeStr(item));
            BincodeContainers.SerializeCollection(Numbers, serializer, (item, s) => s.SerializeI32(item));
            BincodeContainers.SerializeCollection(NestedItems, serializer, (item, s) => BincodeContainers.SerializeCollection(item, s, (item, s) => s.SerializeStr(item)));
            serializer.DecreaseContainerDepth();
        }

        public static MyStruct Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var items = BincodeContainers.DeserializeList(deserializer, d => d.DeserializeStr());
            var numbers = BincodeContainers.DeserializeList(deserializer, d => d.DeserializeI32());
            var nestedItems = BincodeContainers.DeserializeList(deserializer, d => BincodeContainers.DeserializeList(d, d => d.DeserializeStr()));
            deserializer.DecreaseContainerDepth();
            return new MyStruct {
                Items = items,
                Numbers = numbers,
                NestedItems = nestedItems,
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
fn struct_with_option_field() {
    #[derive(Facet)]
    #[allow(clippy::struct_field_names)]
    struct MyStruct {
        optional_string: Option<String>,
        optional_number: Option<i32>,
        optional_bool: Option<bool>,
    }

    let actual = emit!(MyStruct as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class MyStruct : ObservableObject, IBincodeSerializable, IBincodeDeserializable<MyStruct> {
        [ObservableProperty]
        public partial string? OptionalString { get; set; }
        [ObservableProperty]
        public partial int? OptionalNumber { get; set; }
        [ObservableProperty]
        public partial bool? OptionalBool { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            BincodeContainers.SerializeOptionRef(OptionalString, serializer, (item, s) => s.SerializeStr(item));
            BincodeContainers.SerializeOption(OptionalNumber, serializer, (item, s) => s.SerializeI32(item));
            BincodeContainers.SerializeOption(OptionalBool, serializer, (item, s) => s.SerializeBool(item));
            serializer.DecreaseContainerDepth();
        }

        public static MyStruct Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var optionalString = BincodeContainers.DeserializeOptionRef(deserializer, d => d.DeserializeStr());
            var optionalNumber = BincodeContainers.DeserializeOption(deserializer, d => d.DeserializeI32());
            var optionalBool = BincodeContainers.DeserializeOption(deserializer, d => d.DeserializeBool());
            deserializer.DecreaseContainerDepth();
            return new MyStruct {
                OptionalString = optionalString,
                OptionalNumber = optionalNumber,
                OptionalBool = optionalBool,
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
fn struct_with_hashmap_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_to_int: HashMap<String, i32>,
        int_to_bool: HashMap<i32, bool>,
    }

    let actual = emit!(MyStruct as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class MyStruct : ObservableObject, IBincodeSerializable, IBincodeDeserializable<MyStruct> {
        [ObservableProperty]
        public required partial Dictionary<string, int> StringToInt { get; set; }
        [ObservableProperty]
        public required partial Dictionary<int, bool> IntToBool { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            BincodeContainers.SerializeMap(StringToInt, serializer, (item, s) => s.SerializeStr(item), (item, s) => s.SerializeI32(item));
            BincodeContainers.SerializeMap(IntToBool, serializer, (item, s) => s.SerializeI32(item), (item, s) => s.SerializeBool(item));
            serializer.DecreaseContainerDepth();
        }

        public static MyStruct Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var stringToInt = BincodeContainers.DeserializeMap(deserializer, d => d.DeserializeStr(), d => d.DeserializeI32());
            var intToBool = BincodeContainers.DeserializeMap(deserializer, d => d.DeserializeI32(), d => d.DeserializeBool());
            deserializer.DecreaseContainerDepth();
            return new MyStruct {
                StringToInt = stringToInt,
                IntToBool = intToBool,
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
fn struct_with_nested_generics() {
    #[derive(Facet)]
    struct MyStruct {
        optional_list: Option<Vec<String>>,
        list_of_optionals: Vec<Option<i32>>,
        map_to_list: HashMap<String, Vec<bool>>,
        optional_map: Option<HashMap<String, i32>>,
        complex: Vec<Option<HashMap<String, Vec<bool>>>>,
    }

    let actual = emit!(MyStruct as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class MyStruct : ObservableObject, IBincodeSerializable, IBincodeDeserializable<MyStruct> {
        [ObservableProperty]
        public partial ObservableCollection<string>? OptionalList { get; set; }
        [ObservableProperty]
        public required partial ObservableCollection<int?> ListOfOptionals { get; set; }
        [ObservableProperty]
        public required partial Dictionary<string, ObservableCollection<bool>> MapToList { get; set; }
        [ObservableProperty]
        public partial Dictionary<string, int>? OptionalMap { get; set; }
        [ObservableProperty]
        public required partial ObservableCollection<Dictionary<string, ObservableCollection<bool>>?> Complex { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            BincodeContainers.SerializeOptionRef(OptionalList, serializer, (item, s) => BincodeContainers.SerializeCollection(item, s, (item, s) => s.SerializeStr(item)));
            BincodeContainers.SerializeCollection(ListOfOptionals, serializer, (item, s) => BincodeContainers.SerializeOption(item, s, (item, s) => s.SerializeI32(item)));
            BincodeContainers.SerializeMap(MapToList, serializer, (item, s) => s.SerializeStr(item), (item, s) => BincodeContainers.SerializeCollection(item, s, (item, s) => s.SerializeBool(item)));
            BincodeContainers.SerializeOptionRef(OptionalMap, serializer, (item, s) => BincodeContainers.SerializeMap(item, s, (item, s) => s.SerializeStr(item), (item, s) => s.SerializeI32(item)));
            BincodeContainers.SerializeCollection(Complex, serializer, (item, s) => BincodeContainers.SerializeOptionRef(item, s, (item, s) => BincodeContainers.SerializeMap(item, s, (item, s) => s.SerializeStr(item), (item, s) => BincodeContainers.SerializeCollection(item, s, (item, s) => s.SerializeBool(item)))));
            serializer.DecreaseContainerDepth();
        }

        public static MyStruct Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var optionalList = BincodeContainers.DeserializeOptionRef(deserializer, d => BincodeContainers.DeserializeList(d, d => d.DeserializeStr()));
            var listOfOptionals = BincodeContainers.DeserializeList(deserializer, d => BincodeContainers.DeserializeOption(d, d => d.DeserializeI32()));
            var mapToList = BincodeContainers.DeserializeMap(deserializer, d => d.DeserializeStr(), d => BincodeContainers.DeserializeList(d, d => d.DeserializeBool()));
            var optionalMap = BincodeContainers.DeserializeOptionRef(deserializer, d => BincodeContainers.DeserializeMap(d, d => d.DeserializeStr(), d => d.DeserializeI32()));
            var complex = BincodeContainers.DeserializeList(deserializer, d => BincodeContainers.DeserializeOptionRef(d, d => BincodeContainers.DeserializeMap(d, d => d.DeserializeStr(), d => BincodeContainers.DeserializeList(d, d => d.DeserializeBool()))));
            deserializer.DecreaseContainerDepth();
            return new MyStruct {
                OptionalList = optionalList,
                ListOfOptionals = listOfOptionals,
                MapToList = mapToList,
                OptionalMap = optionalMap,
                Complex = complex,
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
fn struct_with_array_field() {
    #[derive(Facet)]
    #[allow(clippy::struct_field_names)]
    struct MyStruct {
        fixed_array: [i32; 5],
        byte_array: [u8; 32],
        string_array: [String; 3],
    }

    let actual = emit!(MyStruct as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class MyStruct : ObservableObject, IBincodeSerializable, IBincodeDeserializable<MyStruct> {
        [ObservableProperty]
        public required partial int[] FixedArray { get; set; }
        [ObservableProperty]
        public required partial byte[] ByteArray { get; set; }
        [ObservableProperty]
        public required partial string[] StringArray { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            BincodeContainers.SerializeArray(FixedArray, serializer, (item, s) => s.SerializeI32(item));
            BincodeContainers.SerializeArray(ByteArray, serializer, (item, s) => s.SerializeU8(item));
            BincodeContainers.SerializeArray(StringArray, serializer, (item, s) => s.SerializeStr(item));
            serializer.DecreaseContainerDepth();
        }

        public static MyStruct Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var fixedArray = BincodeContainers.DeserializeArray(deserializer, 5, d => d.DeserializeI32());
            var byteArray = BincodeContainers.DeserializeArray(deserializer, 32, d => d.DeserializeU8());
            var stringArray = BincodeContainers.DeserializeArray(deserializer, 3, d => d.DeserializeStr());
            deserializer.DecreaseContainerDepth();
            return new MyStruct {
                FixedArray = fixedArray,
                ByteArray = byteArray,
                StringArray = stringArray,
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
fn struct_with_btreemap_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_to_int: BTreeMap<String, i32>,
        int_to_bool: BTreeMap<i32, bool>,
    }

    let actual = emit!(MyStruct as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class MyStruct : ObservableObject, IBincodeSerializable, IBincodeDeserializable<MyStruct> {
        [ObservableProperty]
        public required partial Dictionary<string, int> StringToInt { get; set; }
        [ObservableProperty]
        public required partial Dictionary<int, bool> IntToBool { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            BincodeContainers.SerializeMap(StringToInt, serializer, (item, s) => s.SerializeStr(item), (item, s) => s.SerializeI32(item));
            BincodeContainers.SerializeMap(IntToBool, serializer, (item, s) => s.SerializeI32(item), (item, s) => s.SerializeBool(item));
            serializer.DecreaseContainerDepth();
        }

        public static MyStruct Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var stringToInt = BincodeContainers.DeserializeMap(deserializer, d => d.DeserializeStr(), d => d.DeserializeI32());
            var intToBool = BincodeContainers.DeserializeMap(deserializer, d => d.DeserializeI32(), d => d.DeserializeBool());
            deserializer.DecreaseContainerDepth();
            return new MyStruct {
                StringToInt = stringToInt,
                IntToBool = intToBool,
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
fn struct_with_hashset_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_set: HashSet<String>,
        int_set: HashSet<i32>,
    }

    let actual = emit!(MyStruct as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class MyStruct : ObservableObject, IBincodeSerializable, IBincodeDeserializable<MyStruct> {
        [ObservableProperty]
        public required partial HashSet<string> StringSet { get; set; }
        [ObservableProperty]
        public required partial HashSet<int> IntSet { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            BincodeContainers.SerializeCollection(StringSet, serializer, (item, s) => s.SerializeStr(item));
            BincodeContainers.SerializeCollection(IntSet, serializer, (item, s) => s.SerializeI32(item));
            serializer.DecreaseContainerDepth();
        }

        public static MyStruct Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var stringSet = BincodeContainers.DeserializeSet(deserializer, d => d.DeserializeStr());
            var intSet = BincodeContainers.DeserializeSet(deserializer, d => d.DeserializeI32());
            deserializer.DecreaseContainerDepth();
            return new MyStruct {
                StringSet = stringSet,
                IntSet = intSet,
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
fn struct_with_btreeset_field() {
    #[derive(Facet)]
    struct MyStruct {
        string_set: BTreeSet<String>,
        int_set: BTreeSet<i32>,
    }

    let actual = emit!(MyStruct as CSharp with BincodePlugin).unwrap();
    insta::assert_snapshot!(actual, @r#"

    public partial class MyStruct : ObservableObject, IBincodeSerializable, IBincodeDeserializable<MyStruct> {
        [ObservableProperty]
        public required partial HashSet<string> StringSet { get; set; }
        [ObservableProperty]
        public required partial HashSet<int> IntSet { get; set; }

        public void Serialize(ISerializer serializer)
        {
            serializer.IncreaseContainerDepth();
            BincodeContainers.SerializeCollection(StringSet, serializer, (item, s) => s.SerializeStr(item));
            BincodeContainers.SerializeCollection(IntSet, serializer, (item, s) => s.SerializeI32(item));
            serializer.DecreaseContainerDepth();
        }

        public static MyStruct Deserialize(IDeserializer deserializer)
        {
            deserializer.IncreaseContainerDepth();
            var stringSet = BincodeContainers.DeserializeSet(deserializer, d => d.DeserializeStr());
            var intSet = BincodeContainers.DeserializeSet(deserializer, d => d.DeserializeI32());
            deserializer.DecreaseContainerDepth();
            return new MyStruct {
                StringSet = stringSet,
                IntSet = intSet,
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

/// Nullable value types (e.g. `float?` from `Option<f32>`) use `BincodeContainers.SerializeOption`
/// which handles `.Value` unwrapping internally.
#[test]
fn option_value_type_needs_dot_value_for_serialize() {
    #[derive(Facet)]
    #[allow(clippy::struct_field_names)]
    struct HasOptionals {
        maybe_float: Option<f32>,
        maybe_double: Option<f64>,
        maybe_char: Option<char>,
        maybe_int: Option<i32>,
    }

    let actual = emit!(HasOptionals as CSharp with BincodePlugin).unwrap();
    assert!(
        actual.contains("BincodeContainers.SerializeOption(MaybeFloat, serializer,"),
        "float? should use BincodeContainers.SerializeOption\n{actual}"
    );
    assert!(
        actual.contains("BincodeContainers.SerializeOption(MaybeDouble, serializer,"),
        "double? should use BincodeContainers.SerializeOption\n{actual}"
    );
    // A `char` is a `string`, a reference type.
    assert!(
        actual.contains("BincodeContainers.SerializeOptionRef(MaybeChar, serializer,"),
        "string? should use BincodeContainers.SerializeOptionRef\n{actual}"
    );
    assert!(
        actual.contains("BincodeContainers.SerializeOption(MaybeInt, serializer,"),
        "int? should use BincodeContainers.SerializeOption\n{actual}"
    );
}

/// C# enums are value types even though they arrive in the format tree as
/// `Format::TypeName`. Optional C-style enums therefore need the nullable-value
/// option methods, including when the option is nested inside a collection.
#[test]
fn optional_c_style_enum_uses_nullable_value_methods() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum ContactGroup {
        Align,
        Partner,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum RecordChoice {
        Empty,
        Value(i32),
    }

    #[derive(Facet)]
    struct HasOptionalEnums {
        group: Option<ContactGroup>,
        groups: Vec<Option<ContactGroup>>,
        choice: Option<RecordChoice>,
    }

    let actual = emit!(HasOptionalEnums as CSharp with BincodePlugin).unwrap();

    assert!(
        actual.contains(
            "BincodeContainers.SerializeOption(Group, serializer, (item, s) => ContactGroupBincode.Serialize(item, s))"
        ),
        "optional C-style enum should use SerializeOption\n{actual}"
    );
    assert!(
        actual.contains(
            "BincodeContainers.DeserializeOption(deserializer, d => ContactGroupBincode.Deserialize(d))"
        ),
        "optional C-style enum should use DeserializeOption\n{actual}"
    );
    assert!(
        actual.contains(
            "BincodeContainers.SerializeCollection(Groups, serializer, (item, s) => BincodeContainers.SerializeOption(item, s, (item, s) => ContactGroupBincode.Serialize(item, s)))"
        ),
        "optional C-style enum in a collection should use SerializeOption\n{actual}"
    );
    assert!(
        actual.contains(
            "BincodeContainers.DeserializeList(deserializer, d => BincodeContainers.DeserializeOption(d, d => ContactGroupBincode.Deserialize(d)))"
        ),
        "optional C-style enum in a collection should use DeserializeOption\n{actual}"
    );
    assert!(
        actual.contains(
            "BincodeContainers.SerializeOptionRef(Choice, serializer, (item, s) => item.Serialize(s))"
        ),
        "record-based enum should retain reference option methods\n{actual}"
    );
    assert!(
        actual.contains(
            "BincodeContainers.DeserializeOptionRef(deserializer, d => RecordChoice.Deserialize(d))"
        ),
        "record-based enum should retain reference option methods\n{actual}"
    );
}

/// `Vec<Vec<T>>` deserialization generates nested loops that reuse `item` and `i`,
/// but C# does not allow shadowing locals in nested scopes.
#[test]
fn nested_seq_deserialization_uses_unique_variable_names() {
    #[derive(Facet)]
    struct Inner {
        x: u32,
    }

    #[derive(Facet)]
    struct HasNestedVec {
        nested: Vec<Vec<Inner>>,
    }

    let actual = emit!(HasNestedVec as CSharp with BincodePlugin).unwrap();
    // The inner loop must not reuse `i` or `item` from the outer loop.
    let i_decl_count = actual.matches("ulong i ").count();
    assert!(
        i_decl_count <= 1,
        "Found {i_decl_count} `ulong i` declarations — nested loops shadow `i`\n{actual}"
    );
}

/// Map deserialization declares `key` and `value` locals inside the loop body.
/// `value` collides with `var value = Deserialize(...)` in `BincodeDeserialize`.
#[test]
fn map_deserialization_uses_unique_variable_names() {
    #[derive(Facet)]
    struct HasMap {
        lookup: std::collections::BTreeMap<String, u32>,
    }

    let actual = emit!(HasMap as CSharp with BincodePlugin).unwrap();
    let value_decl_count = actual.matches("var value ").count();
    assert!(
        value_decl_count <= 1,
        "Found {value_decl_count} `var value` declarations — map loop `value` collides \
         with BincodeDeserialize outer `value`\n{actual}"
    );
}
