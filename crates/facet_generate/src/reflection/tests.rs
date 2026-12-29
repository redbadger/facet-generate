use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::Arc,
};

use chrono::{DateTime, Utc};

use super::*;
use crate::reflect;

#[test]
fn unit_struct() {
    #[derive(Facet)]
    struct MyUnitStruct;

    insta::assert_yaml_snapshot!(reflect!(MyUnitStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyUnitStruct
    : UNITSTRUCT: []
    ");
}

#[test]
fn unit_struct_with_doc() {
    /// This is a unit struct with a doc comment.
    /// And this is the second line of the doc comment.
    #[derive(Facet)]
    struct MyUnitStruct;

    insta::assert_yaml_snapshot!(reflect!(MyUnitStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyUnitStruct
    : UNITSTRUCT:
        - This is a unit struct with a doc comment.
        - And this is the second line of the doc comment.
    ");
}

#[test]
fn newtype_bool() {
    #[derive(Facet)]
    struct MyNewType(bool);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - BOOL
        - []
    ");
}

#[test]
fn newtype_unit() {
    #[derive(Facet)]
    struct MyNewType(());

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - UNIT
        - []
    ");
}

#[test]
fn newtype_static_str() {
    #[derive(Facet)]
    struct MyNewType(&'static str);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - STR
        - []
    ");
}

#[test]
fn newtype_u8() {
    #[derive(Facet)]
    struct MyNewType(u8);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - U8
        - []
    ");
}

#[test]
fn newtype_u16() {
    #[derive(Facet)]
    struct MyNewType(u16);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - U16
        - []
    ");
}

#[test]
fn newtype_u32() {
    #[derive(Facet)]
    struct MyNewType(u32);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - U32
        - []
    ");
}

#[test]
fn newtype_u64() {
    #[derive(Facet)]
    struct MyNewType(u64);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - U64
        - []
    ");
}

#[test]
fn newtype_u128() {
    #[derive(Facet)]
    struct MyNewType(u128);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - U128
        - []
    ");
}

#[test]
fn newtype_i8() {
    #[derive(Facet)]
    struct MyNewType(i8);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - I8
        - []
    ");
}

#[test]
fn newtype_i16() {
    #[derive(Facet)]
    struct MyNewType(i16);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - I16
        - []
    ");
}

#[test]
fn newtype_i32() {
    #[derive(Facet)]
    struct MyNewType(i32);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - I32
        - []
    ");
}

#[test]
fn newtype_i64() {
    #[derive(Facet)]
    struct MyNewType(i64);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - I64
        - []
    ");
}

#[test]
fn newtype_i128() {
    #[derive(Facet)]
    struct MyNewType(i128);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - I128
        - []
    ");
}

#[test]
fn newtype_f32() {
    #[derive(Facet)]
    struct MyNewType(f32);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - F32
        - []
    ");
}

#[test]
fn newtype_f64() {
    #[derive(Facet)]
    struct MyNewType(f64);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - F64
        - []
    ");
}

#[test]
fn newtype_char() {
    #[derive(Facet)]
    struct MyNewType(char);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - CHAR
        - []
    ");
}

#[test]
fn nested_newtype() {
    #[derive(Facet)]
    struct Inner(i32);

    #[derive(Facet)]
    struct MyNewType(Inner);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : NEWTYPESTRUCT:
        - I32
        - []
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - TYPENAME:
            namespace: ROOT
            name: Inner
        - []
    ");
}

#[test]
fn newtype_with_list() {
    #[derive(Facet)]
    struct MyNewType(Vec<i32>);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - SEQ: I32
        - []
    ");
}

#[test]
fn newtype_with_list_of_named_type() {
    #[derive(Facet)]
    struct Inner(i32);

    #[derive(Facet)]
    struct MyNewType(Vec<Inner>);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : NEWTYPESTRUCT:
        - I32
        - []
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - SEQ:
            TYPENAME:
              namespace: ROOT
              name: Inner
        - []
    ");
}

#[test]
fn newtype_with_nested_list() {
    #[derive(Facet)]
    struct MyNewType(Vec<Vec<i32>>);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - SEQ:
            SEQ: I32
        - []
    ");
}

#[test]
fn newtype_with_nested_list_of_named_type() {
    #[derive(Facet)]
    struct Inner(i32);

    #[derive(Facet)]
    struct MyNewType(Vec<Vec<Inner>>);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : NEWTYPESTRUCT:
        - I32
        - []
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - SEQ:
            SEQ:
              TYPENAME:
                namespace: ROOT
                name: Inner
        - []
    ");
}

#[test]
fn newtype_with_triple_nested_list_of_named_type() {
    #[derive(Facet)]
    struct Inner(i32);

    #[derive(Facet)]
    struct MyNewType(Vec<Vec<Vec<Inner>>>);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : NEWTYPESTRUCT:
        - I32
        - []
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - SEQ:
            SEQ:
              SEQ:
                TYPENAME:
                  namespace: ROOT
                  name: Inner
        - []
    ");
}

#[test]
fn newtype_with_tuple_array() {
    #[derive(Facet)]
    struct MyNewType([i32; 3]);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - TUPLEARRAY:
            CONTENT: I32
            SIZE: 3
        - []
    ");
}

#[test]
fn tuple_struct() {
    #[derive(Facet)]
    struct MyTupleStruct(u8, i32, bool);

    insta::assert_yaml_snapshot!(reflect!(MyTupleStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyTupleStruct
    : TUPLESTRUCT:
        - - U8
          - I32
          - BOOL
        - []
    ");
}

#[test]
fn tuple_struct_with_unit() {
    #[derive(Facet)]
    struct MyTupleStruct(u8, (), i32);

    insta::assert_yaml_snapshot!(reflect!(MyTupleStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyTupleStruct
    : TUPLESTRUCT:
        - - U8
          - UNIT
          - I32
        - []
    ");
}

#[test]
fn option_of_unit() {
    #[derive(Facet)]
    struct MyStruct {
        a: Option<()>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - OPTION: UNIT
              - []
        - []
    ");
}

#[test]
fn option_of_list() {
    #[derive(Facet)]
    struct MyStruct {
        a: Option<Vec<i32>>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - OPTION:
                  SEQ: I32
              - []
        - []
    ");
}

#[test]
fn option_of_nested_list() {
    #[derive(Facet)]
    struct MyStruct {
        a: Option<Vec<Vec<i32>>>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - OPTION:
                  SEQ:
                    SEQ: I32
              - []
        - []
    ");
}

#[test]
fn option_of_list_of_named_type() {
    #[derive(Facet)]
    struct Inner(i32);

    #[derive(Facet)]
    struct MyStruct {
        a: Option<Vec<Inner>>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : NEWTYPESTRUCT:
        - I32
        - []
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - OPTION:
                  SEQ:
                    TYPENAME:
                      namespace: ROOT
                      name: Inner
              - []
        - []
    ");
}

#[test]
fn list_of_options() {
    #[derive(Facet)]
    struct MyStruct {
        a: Vec<Option<i32>>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - SEQ:
                  OPTION: I32
              - []
        - []
    ");
}

#[test]
fn list_of_options_of_named_type() {
    #[derive(Facet)]
    struct Inner(i32);

    #[derive(Facet)]
    struct MyStruct {
        a: Vec<Option<Inner>>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : NEWTYPESTRUCT:
        - I32
        - []
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - SEQ:
                  OPTION:
                    TYPENAME:
                      namespace: ROOT
                      name: Inner
              - []
        - []
    ");
}

#[test]
fn nested_list_with_options() {
    #[derive(Facet)]
    struct MyStruct {
        a: Vec<Vec<Option<i32>>>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - SEQ:
                  SEQ:
                    OPTION: I32
              - []
        - []
    ");
}

#[test]
fn nested_tuple_struct_1() {
    #[derive(Facet)]
    struct Inner(i32);

    #[derive(Facet)]
    struct MyTupleStruct(Inner, u8);

    insta::assert_yaml_snapshot!(reflect!(MyTupleStruct).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : NEWTYPESTRUCT:
        - I32
        - []
    ? namespace: ROOT
      name: MyTupleStruct
    : TUPLESTRUCT:
        - - TYPENAME:
              namespace: ROOT
              name: Inner
          - U8
        - []
    ");
}

#[test]
fn nested_tuple_struct_2() {
    #[derive(Facet)]
    struct Inner(i32, u8, bool);

    #[derive(Facet)]
    struct MyTupleStruct(i32, Inner, u8);

    insta::assert_yaml_snapshot!(reflect!(MyTupleStruct).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : TUPLESTRUCT:
        - - I32
          - U8
          - BOOL
        - []
    ? namespace: ROOT
      name: MyTupleStruct
    : TUPLESTRUCT:
        - - I32
          - TYPENAME:
              namespace: ROOT
              name: Inner
          - U8
        - []
    ");
}

#[test]
fn struct_with_doc() {
    /// This is a doc comment
    #[derive(Facet)]
    /// and another doc comment
    struct MyStruct {
        a: u8,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - U8
              - []
        - - This is a doc comment
          - and another doc comment
    ");
}

#[test]
fn struct_with_field_doc() {
    #[derive(Facet)]
    struct MyStruct {
        /// This is a doc comment
        a: u8,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - U8
              - - This is a doc comment
        - []
    ");
}

#[test]
fn struct_with_static_str() {
    #[derive(Facet)]
    struct MyStruct {
        a: &'static str,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - STR
              - []
        - []
    ");
}

#[test]
fn struct_with_vec_of_u8() {
    #[derive(Facet)]
    struct MyStruct {
        a: Vec<u8>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - SEQ: U8
              - []
        - []
    ");
}

#[test]
fn struct_with_vec_of_u8_to_bytes() {
    #[derive(Facet)]
    struct MyStruct {
        #[facet(fg::bytes)]
        a: Vec<u8>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - BYTES
              - []
        - []
    ");
}

/// A `fg::bytes` field keeps its own doc comment, as a plain field does.
#[test]
fn struct_with_documented_bytes_field() {
    #[derive(Facet)]
    struct MyStruct {
        /// The raw bytes.
        #[facet(fg::bytes)]
        a: Vec<u8>,
        /// A plain number.
        b: u8,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - BYTES
              - - The raw bytes.
          - b:
              - U8
              - - A plain number.
        - []
    ");
}

#[test]
fn newtype_with_vec_of_u8_to_bytes() {
    #[derive(Facet)]
    struct MyStruct(#[facet(fg::bytes)] Vec<u8>);

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : NEWTYPESTRUCT:
        - BYTES
        - []
    ");
}

#[test]
fn newtype_with_fixed_array_to_bytes() {
    #[derive(Facet)]
    struct MyStruct(#[facet(fg::bytes)] [u8; 32]);

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : NEWTYPESTRUCT:
        - BYTES
        - []
    ");
}

#[test]
fn nested_newtype_transparent_with_vec_of_u8_to_bytes() {
    #[derive(Facet)]
    #[facet(transparent)]
    struct MyBytes(#[facet(fg::bytes)] Vec<u8>);
    #[derive(Facet)]
    struct MyWrapper(MyBytes);

    #[derive(Facet)]
    struct MyStruct {
        wrapper: MyWrapper,
        bytes: MyBytes,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - wrapper:
              - TYPENAME:
                  namespace: ROOT
                  name: MyWrapper
              - []
          - bytes:
              - BYTES
              - []
        - []
    ? namespace: ROOT
      name: MyWrapper
    : NEWTYPESTRUCT:
        - BYTES
        - []
    ");
}

#[test]
fn nested_newtype_transparent_with_str() {
    #[derive(Facet)]
    #[facet(transparent)]
    struct MyString(String);
    #[derive(Facet)]
    struct MyWrapper(MyString);

    #[derive(Facet)]
    struct MyStruct {
        wrapper: MyWrapper,
        str: MyString,
        opt: Option<MyString>,
        seq: Vec<MyString>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - wrapper:
              - TYPENAME:
                  namespace: ROOT
                  name: MyWrapper
              - []
          - str:
              - STR
              - []
          - opt:
              - OPTION: STR
              - []
          - seq:
              - SEQ: STR
              - []
        - []
    ? namespace: ROOT
      name: MyWrapper
    : NEWTYPESTRUCT:
        - STR
        - []
    ");
}

#[test]
fn nested_unit_enum() {
    #[derive(Facet)]
    #[repr(u8)]
    #[allow(dead_code)]
    enum MyUnit {
        A,
        B,
        C,
    }
    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum MyEnum {
        Struct { unit: MyUnit, opt: Option<MyUnit> },
        NewType(MyUnit),
        NewTypeOpt(Option<MyUnit>),
        Tuple(bool, Option<MyUnit>),
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            Struct:
              - STRUCT:
                  - unit:
                      - TYPENAME:
                          namespace: ROOT
                          name: MyUnit
                      - []
                  - opt:
                      - OPTION:
                          TYPENAME:
                            namespace: ROOT
                            name: MyUnit
                      - []
              - []
          1:
            NewType:
              - NEWTYPE:
                  TYPENAME:
                    namespace: ROOT
                    name: MyUnit
              - []
          2:
            NewTypeOpt:
              - NEWTYPE:
                  OPTION:
                    TYPENAME:
                      namespace: ROOT
                      name: MyUnit
              - []
          3:
            Tuple:
              - TUPLE:
                  - BOOL
                  - OPTION:
                      TYPENAME:
                        namespace: ROOT
                        name: MyUnit
              - []
        - EXTERNAL
        - []
    ? namespace: ROOT
      name: MyUnit
    : ENUM:
        - 0:
            A:
              - UNIT
              - []
          1:
            B:
              - UNIT
              - []
          2:
            C:
              - UNIT
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn nested_enum_newtype_transparent_with_vec_of_u8_to_bytes() {
    #[derive(Facet)]
    #[facet(transparent)]
    struct MyBytes(#[facet(fg::bytes)] Vec<u8>);
    #[derive(Facet)]
    struct MyWrapper(MyBytes);

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum MyEnum {
        VariantA,
        VariantB {
            wrapper: MyWrapper,
            bytes: MyBytes,
        },
        VariantC(MyBytes),
        VariantD {
            #[facet(fg::bytes)]
            bytes: Vec<u8>,
            array: Vec<u8>,
        },
        VariantE(#[facet(fg::bytes)] Vec<u8>),
        VariantF(#[facet(fg::bytes)] Vec<u8>, u32),
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            VariantA:
              - UNIT
              - []
          1:
            VariantB:
              - STRUCT:
                  - wrapper:
                      - TYPENAME:
                          namespace: ROOT
                          name: MyWrapper
                      - []
                  - bytes:
                      - BYTES
                      - []
              - []
          2:
            VariantC:
              - NEWTYPE: BYTES
              - []
          3:
            VariantD:
              - STRUCT:
                  - bytes:
                      - BYTES
                      - []
                  - array:
                      - SEQ: U8
                      - []
              - []
          4:
            VariantE:
              - NEWTYPE: BYTES
              - []
          5:
            VariantF:
              - TUPLE:
                  - BYTES
                  - U32
              - []
        - EXTERNAL
        - []
    ? namespace: ROOT
      name: MyWrapper
    : NEWTYPESTRUCT:
        - BYTES
        - []
    ");
}

#[test]
fn nested_enum_newtype_transparent_with_str() {
    #[derive(Facet)]
    #[facet(transparent)]
    struct MyString(String);
    #[derive(Facet)]
    struct MyWrapper(MyString);

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum MyEnum {
        VariantA,
        VariantB { wrapper: MyWrapper, str: MyString },
        VariantC(MyString),
        VariantD(MyString, u32),
        VariantE(Option<MyString>),
        VariantF { seq: Vec<MyString> },
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            VariantA:
              - UNIT
              - []
          1:
            VariantB:
              - STRUCT:
                  - wrapper:
                      - TYPENAME:
                          namespace: ROOT
                          name: MyWrapper
                      - []
                  - str:
                      - STR
                      - []
              - []
          2:
            VariantC:
              - NEWTYPE: STR
              - []
          3:
            VariantD:
              - TUPLE:
                  - STR
                  - U32
              - []
          4:
            VariantE:
              - NEWTYPE:
                  OPTION: STR
              - []
          5:
            VariantF:
              - STRUCT:
                  - seq:
                      - SEQ: STR
                      - []
              - []
        - EXTERNAL
        - []
    ? namespace: ROOT
      name: MyWrapper
    : NEWTYPESTRUCT:
        - STR
        - []
    ");
}

#[test]
fn nested_tuple_struct_with_vec_of_u8_to_bytes() {
    #[derive(Facet)]
    struct MyStruct(#[facet(fg::bytes)] Vec<u8>);
    #[derive(Facet)]
    struct MyWrapper(MyStruct);

    insta::assert_yaml_snapshot!(reflect!(MyWrapper).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : NEWTYPESTRUCT:
        - BYTES
        - []
    ? namespace: ROOT
      name: MyWrapper
    : NEWTYPESTRUCT:
        - TYPENAME:
            namespace: ROOT
            name: MyStruct
        - []
    ");
}

#[test]
fn struct_bytes_bytes() {
    #[derive(Facet)]
    struct MyStruct {
        #[facet(fg::bytes)]
        a: bytes::Bytes,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - BYTES
              - []
        - []
    ");
}

#[test]
fn struct_with_opt_vec_of_u8_to_bytes() {
    #[derive(Facet)]
    struct MyStruct {
        #[facet(fg::bytes)]
        a: Option<Vec<u8>>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - OPTION: BYTES
              - []
        - []
    ");
}

#[test]
fn struct_with_slice_of_u8() {
    #[derive(Facet)]
    struct MyStruct<'a> {
        a: &'a [u8],
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - SEQ: U8
              - []
        - []
    ");
}

#[test]
fn struct_with_slice_of_u8_to_bytes() {
    #[derive(Facet)]
    struct MyStruct<'a> {
        #[facet(fg::bytes)]
        a: &'a [u8],
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - BYTES
              - []
        - []
    ");
}

#[test]
fn struct_with_scalar_fields() {
    #[derive(Facet)]
    struct MyStruct {
        a: u8,
        b: i32,
        c: bool,
        d: (),
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - U8
              - []
          - b:
              - I32
              - []
          - c:
              - BOOL
              - []
          - d:
              - UNIT
              - []
        - []
    ");
}

#[test]
fn struct_with_tuple_field() {
    #[derive(Facet)]
    struct MyStruct {
        a: (u8, i32),
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - TUPLE:
                  - U8
                  - I32
              - []
        - []
    ");
}

#[test]
fn struct_with_option_fields() {
    #[derive(Facet)]
    struct Inner {
        a: Option<bool>,
        b: Option<u8>,
    }

    #[derive(Facet)]
    struct MyStruct {
        a: Option<Inner>,
        b: Option<u8>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : STRUCT:
        - - a:
              - OPTION: BOOL
              - []
          - b:
              - OPTION: U8
              - []
        - []
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - OPTION:
                  TYPENAME:
                    namespace: ROOT
                    name: Inner
              - []
          - b:
              - OPTION: U8
              - []
        - []
    ");
}

#[test]
fn struct_with_fields_of_newtypes_and_tuple_structs() {
    #[derive(Facet)]
    struct Inner1(i32);

    #[derive(Facet)]
    struct Inner2(i8, u32);

    #[derive(Facet)]
    struct MyStruct {
        a: Inner1,
        b: Inner2,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: Inner1
    : NEWTYPESTRUCT:
        - I32
        - []
    ? namespace: ROOT
      name: Inner2
    : TUPLESTRUCT:
        - - I8
          - U32
        - []
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - TYPENAME:
                  namespace: ROOT
                  name: Inner1
              - []
          - b:
              - TYPENAME:
                  namespace: ROOT
                  name: Inner2
              - []
        - []
    ");
}

#[test]
fn enum_with_unit_variants() {
    #[derive(Facet)]
    #[repr(u8)]
    #[allow(dead_code)]
    enum MyEnum {
        Variant1,
        Variant2,
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            Variant1:
              - UNIT
              - []
          1:
            Variant2:
              - UNIT
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn enum_with_newtype_variants() {
    #[derive(Facet)]
    #[repr(u8)]
    #[allow(dead_code)]
    enum MyEnum {
        Variant1(u8),
        Variant2(i32),
        Variant3(f64),
        Variant4(char),
        Variant5(String),
        Variant6(bool),
        Variant7(()),
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            Variant1:
              - NEWTYPE: U8
              - []
          1:
            Variant2:
              - NEWTYPE: I32
              - []
          2:
            Variant3:
              - NEWTYPE: F64
              - []
          3:
            Variant4:
              - NEWTYPE: CHAR
              - []
          4:
            Variant5:
              - NEWTYPE: STR
              - []
          5:
            Variant6:
              - NEWTYPE: BOOL
              - []
          6:
            Variant7:
              - NEWTYPE: UNIT
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn enum_with_newtype_variants_containing_user_defined_types() {
    #[derive(Facet)]
    struct Inner(i32);

    #[derive(Facet)]
    #[repr(u8)]
    #[allow(dead_code)]
    enum MyEnum {
        Variant1(Inner),
        Variant2(u8),
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : NEWTYPESTRUCT:
        - I32
        - []
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            Variant1:
              - NEWTYPE:
                  TYPENAME:
                    namespace: ROOT
                    name: Inner
              - []
          1:
            Variant2:
              - NEWTYPE: U8
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn enum_with_tuple_struct_variants() {
    #[derive(Facet)]
    #[repr(u8)]
    #[allow(dead_code)]
    enum MyEnum {
        Variant1(u8, i32, f64, char, String, bool, ()),
        Variant2(i8, u32),
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            Variant1:
              - TUPLE:
                  - U8
                  - I32
                  - F64
                  - CHAR
                  - STR
                  - BOOL
                  - UNIT
              - []
          1:
            Variant2:
              - TUPLE:
                  - I8
                  - U32
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn enum_with_tuple_variants_containing_user_defined_types() {
    #[derive(Facet)]
    struct Inner(i32);

    #[derive(Facet)]
    #[repr(u8)]
    #[allow(dead_code)]
    enum MyEnum {
        Variant1(Inner, u8),
        Variant2(i8, Inner),
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : NEWTYPESTRUCT:
        - I32
        - []
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            Variant1:
              - TUPLE:
                  - TYPENAME:
                      namespace: ROOT
                      name: Inner
                  - U8
              - []
          1:
            Variant2:
              - TUPLE:
                  - I8
                  - TYPENAME:
                      namespace: ROOT
                      name: Inner
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn enum_with_inline_struct_variants() {
    #[derive(Facet)]
    struct Inner {
        a: String,
    }
    #[derive(Facet)]
    #[repr(u8)]
    #[allow(dead_code)]
    enum MyEnum {
        Variant1 { a: Inner, b: u8, c: bool },
        Variant2(Inner),
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : STRUCT:
        - - a:
              - STR
              - []
        - []
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            Variant1:
              - STRUCT:
                  - a:
                      - TYPENAME:
                          namespace: ROOT
                          name: Inner
                      - []
                  - b:
                      - U8
                      - []
                  - c:
                      - BOOL
                      - []
              - []
          1:
            Variant2:
              - NEWTYPE:
                  TYPENAME:
                    namespace: ROOT
                    name: Inner
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn enum_with_struct_variants_mixed_types() {
    #[derive(Facet)]
    struct Inner(i32);

    #[derive(Facet)]
    #[repr(u8)]
    #[allow(dead_code)]
    enum MyEnum {
        Variant1 {
            a: Inner,
            b: u8,
            c: f32,
            d: String,
            e: char,
            f: bool,
            g: (),
        },
        Variant2 {
            x: i32,
            y: Inner,
        },
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : NEWTYPESTRUCT:
        - I32
        - []
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            Variant1:
              - STRUCT:
                  - a:
                      - TYPENAME:
                          namespace: ROOT
                          name: Inner
                      - []
                  - b:
                      - U8
                      - []
                  - c:
                      - F32
                      - []
                  - d:
                      - STR
                      - []
                  - e:
                      - CHAR
                      - []
                  - f:
                      - BOOL
                      - []
                  - g:
                      - UNIT
                      - []
              - []
          1:
            Variant2:
              - STRUCT:
                  - x:
                      - I32
                      - []
                  - y:
                      - TYPENAME:
                          namespace: ROOT
                          name: Inner
                      - []
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn enum_with_struct_variant() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    pub enum MyEnum {
        A,
        B(u64),
        C { x: u8 },
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            A:
              - UNIT
              - []
          1:
            B:
              - NEWTYPE: U64
              - []
          2:
            C:
              - STRUCT:
                  - x:
                      - U8
                      - []
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn only_opaque_fields_use_their_proxy() {
    #[derive(serde::Serialize)]
    struct Hidden(u32);

    #[derive(Facet, serde::Serialize)]
    struct Id(u32);

    impl From<&Hidden> for Id {
        fn from(value: &Hidden) -> Self {
            Self(value.0)
        }
    }

    impl From<Id> for Hidden {
        fn from(id: Id) -> Self {
            Self(id.0)
        }
    }

    impl From<&Id> for String {
        fn from(id: &Id) -> Self {
            id.0.to_string()
        }
    }

    impl TryFrom<String> for Id {
        type Error = std::num::ParseIntError;

        fn try_from(value: String) -> Result<Self, Self::Error> {
            value.parse().map(Self)
        }
    }

    #[derive(Facet, serde::Serialize)]
    #[facet(transparent)]
    struct Wrapped(#[facet(opaque, proxy = Id)] Hidden);

    #[derive(Facet, serde::Serialize)]
    struct Message(
        #[facet(opaque, proxy = Id)] Hidden,
        #[facet(proxy = String)] Id,
        Option<Vec<Wrapped>>,
    );

    #[derive(Facet, serde::Serialize)]
    #[facet(rename = "Message")]
    struct Wire(Id, Id, Option<Vec<Id>>);

    assert_eq!(
        reflect!(Option<Vec<Wrapped>>).unwrap(),
        reflect!(Id).unwrap()
    );
    assert_eq!(reflect!(Message).unwrap(), reflect!(Wire).unwrap());

    let message = Message(Hidden(7), Id(15), Some(vec![Wrapped(Hidden(42))]));
    let wire = Wire(Id(7), Id(15), Some(vec![Id(42)]));
    assert_eq!(
        serde_json::to_value(&message).unwrap(),
        serde_json::to_value(&wire).unwrap()
    );
    assert_eq!(
        bincode::serialize(&message).unwrap(),
        bincode::serialize(&wire).unwrap()
    );
}

#[test]
fn opaque_array_proxy_cannot_be_marked_as_bytes() {
    use crate as fg;

    struct Hidden([u8; 3]);

    impl From<&Hidden> for [u8; 3] {
        fn from(value: &Hidden) -> Self {
            value.0
        }
    }

    impl From<[u8; 3]> for Hidden {
        fn from(value: [u8; 3]) -> Self {
            Self(value)
        }
    }

    #[derive(Facet)]
    struct Packet(#[facet(opaque, proxy = [u8; 3], fg::bytes)] Hidden);

    assert!(matches!(
        reflect!(Packet),
        Err(Error::InvalidBytesField { .. })
    ));
}

/// A field with `#[facet(opaque, proxy = T)]` gives the same registry as a field of type `T`, in
/// each field position.
mod opaque_field_with_a_proxy {
    use super::*;
    use crate as fg;

    struct Hidden(u32);

    #[derive(Facet)]
    struct Id(u32);

    impl From<&Hidden> for Id {
        fn from(hidden: &Hidden) -> Self {
            Self(hidden.0)
        }
    }

    impl From<Id> for Hidden {
        fn from(id: Id) -> Self {
            Self(id.0)
        }
    }

    #[test]
    fn on_a_named_field() {
        #[derive(Facet)]
        struct Message {
            #[facet(opaque, proxy = Id)]
            id: Hidden,
            count: u8,
        }

        #[derive(Facet)]
        #[facet(rename = "Message")]
        struct Wire {
            id: Id,
            count: u8,
        }

        assert_eq!(reflect!(Message).unwrap(), reflect!(Wire).unwrap());
    }

    #[test]
    fn on_the_field_of_a_newtype_struct() {
        #[derive(Facet)]
        struct Message(#[facet(opaque, proxy = Id)] Hidden);

        #[derive(Facet)]
        #[facet(rename = "Message")]
        struct Wire(Id);

        assert_eq!(reflect!(Message).unwrap(), reflect!(Wire).unwrap());
    }

    #[test]
    fn on_the_fields_of_enum_variants() {
        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        enum Message {
            NewType(#[facet(opaque, proxy = Id)] Hidden),
            Struct {
                #[facet(opaque, proxy = Id)]
                id: Hidden,
            },
            Tuple(u8, #[facet(opaque, proxy = Id)] Hidden),
        }

        #[derive(Facet)]
        #[facet(rename = "Message")]
        #[repr(C)]
        #[allow(dead_code)]
        enum Wire {
            NewType(Id),
            Struct { id: Id },
            Tuple(u8, Id),
        }

        assert_eq!(reflect!(Message).unwrap(), reflect!(Wire).unwrap());
    }

    /// Reflection registers a type that only the proxy holds, here `Id`.
    #[test]
    fn that_is_a_collection() {
        struct HiddenIds(Option<Vec<Id>>);

        impl From<&HiddenIds> for Option<Vec<Id>> {
            fn from(hidden: &HiddenIds) -> Self {
                let ids = hidden.0.as_ref()?;
                Some(ids.iter().map(|id| Id(id.0)).collect())
            }
        }

        impl From<Option<Vec<Id>>> for HiddenIds {
            fn from(ids: Option<Vec<Id>>) -> Self {
                Self(ids)
            }
        }

        #[derive(Facet)]
        struct Message {
            #[facet(opaque, proxy = Option<Vec<Id>>)]
            ids: HiddenIds,
        }

        #[derive(Facet)]
        #[facet(rename = "Message")]
        struct Wire {
            ids: Option<Vec<Id>>,
        }

        assert_eq!(reflect!(Message).unwrap(), reflect!(Wire).unwrap());
    }

    /// `fg::namespace` on the field applies to the proxy.
    #[test]
    fn with_a_namespace() {
        #[derive(Facet)]
        struct Message {
            #[facet(opaque, proxy = Id, fg::namespace = "ids")]
            id: Hidden,
        }

        insta::assert_yaml_snapshot!(reflect!(Message).unwrap(), @"
        ? namespace: ROOT
          name: Message
        : STRUCT:
            - - id:
                  - TYPENAME:
                      namespace:
                        NAMED: ids
                      name: Id
                  - []
            - []
        ? namespace:
            NAMED: ids
          name: Id
        : NEWTYPESTRUCT:
            - U32
            - []
        ");
    }

    /// A field that is opaque only because of its type needs `opaque` as well as `proxy`.
    #[test]
    fn of_an_opaque_type() {
        #[derive(Facet)]
        #[facet(opaque)]
        struct OpaqueId(u32);

        impl From<&OpaqueId> for u32 {
            fn from(id: &OpaqueId) -> Self {
                id.0
            }
        }

        impl From<u32> for OpaqueId {
            fn from(id: u32) -> Self {
                Self(id)
            }
        }

        #[derive(Facet)]
        struct ProxyAlone {
            #[facet(proxy = u32)]
            id: OpaqueId,
        }

        #[derive(Facet)]
        struct Message {
            #[facet(opaque, proxy = u32)]
            id: OpaqueId,
        }

        #[derive(Facet)]
        #[facet(rename = "Message")]
        struct Wire {
            id: u32,
        }

        assert!(matches!(
            reflect!(ProxyAlone),
            Err(Error::OpaqueFieldNotSkipped { .. })
        ));
        assert_eq!(reflect!(Message).unwrap(), reflect!(Wire).unwrap());
    }
}

#[test]
fn struct_with_only_opaque() {
    struct WithoutFacet;
    #[derive(Facet)]
    struct WithFacet {
        #[facet(skip, opaque)]
        ignore: WithoutFacet,
    }

    insta::assert_yaml_snapshot!(reflect!(WithFacet).unwrap(), @"
    ? namespace: ROOT
      name: WithFacet
    : STRUCT:
        - []
        - []
    ");
}

#[test]
fn struct_variant_with_only_opaque() {
    struct WithoutFacet;
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum WithFacet {
        Ignore {
            #[facet(skip, opaque)]
            ignore: WithoutFacet,
        },
    }

    insta::assert_yaml_snapshot!(reflect!(WithFacet).unwrap(), @"
    ? namespace: ROOT
      name: WithFacet
    : ENUM:
        - 0:
            Ignore:
              - STRUCT: []
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn tuple_variant_with_only_opaque() {
    struct WithoutFacet;
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum WithFacet {
        Ignore(#[facet(skip, opaque)] WithoutFacet),
    }

    insta::assert_yaml_snapshot!(reflect!(WithFacet).unwrap(), @"
    ? namespace: ROOT
      name: WithFacet
    : ENUM:
        - 0:
            Ignore:
              - UNIT
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn struct_with_opaque() {
    struct WithoutFacet;
    #[derive(Facet)]
    struct WithFacet {
        normal_field: u32,
        #[facet(skip, opaque)]
        ignore: WithoutFacet,
    }

    insta::assert_yaml_snapshot!(reflect!(WithFacet).unwrap(), @"
    ? namespace: ROOT
      name: WithFacet
    : STRUCT:
        - - normal_field:
              - U32
              - []
        - []
    ");
}

#[test]
fn struct_variant_with_opaque() {
    struct WithoutFacet;
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum WithFacet {
        Ignore {
            normal_field: u32,
            #[facet(skip, opaque)]
            ignore: WithoutFacet,
        },
    }

    insta::assert_yaml_snapshot!(reflect!(WithFacet).unwrap(), @"
    ? namespace: ROOT
      name: WithFacet
    : ENUM:
        - 0:
            Ignore:
              - STRUCT:
                  - normal_field:
                      - U32
                      - []
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn tuple_variant_with_opaque() {
    struct WithoutFacet;
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum WithFacet {
        Ignore(String, #[facet(skip, opaque)] WithoutFacet),
    }

    insta::assert_yaml_snapshot!(reflect!(WithFacet).unwrap(), @"
    ? namespace: ROOT
      name: WithFacet
    : ENUM:
        - 0:
            Ignore:
              - TUPLE:
                  - STR
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn struct_with_skip_serializing() {
    #[derive(Facet)]
    struct MyStruct {
        a: u8,
        #[facet(skip)]
        b: u8,
        c: u8,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - U8
              - []
          - c:
              - U8
              - []
        - []
    ");
}

#[test]
fn tuple_struct_with_skip_serializing() {
    #[derive(Facet)]
    struct MyStruct(u8, #[facet(skip)] u16, u32);

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : TUPLESTRUCT:
        - - U8
          - U32
        - []
    ");
}

#[test]
fn enum_with_skip_serializing() {
    #[derive(Facet)]
    #[repr(u8)]
    #[allow(dead_code)]
    enum MyEnum {
        Variant1,
        #[facet(skip)]
        Variant2,
        Variant3,
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            Variant1:
              - UNIT
              - []
          2:
            Variant3:
              - UNIT
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn newtype_variant_with_skipped_payload_is_unit() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum MyEnum {
        Skipped(#[facet(skip)] u8),
        SkippedUnit(#[facet(skip)] ()),
        Unit(()),
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            Skipped:
              - UNIT
              - []
          1:
            SkippedUnit:
              - UNIT
              - []
          2:
            Unit:
              - NEWTYPE: UNIT
              - []
        - EXTERNAL
        - []
    ");
}

/// serde writes and reads a newtype variant with a skipped payload as a unit variant. The
/// generated code agrees with it only if the registry has a unit variant.
#[test]
fn newtype_variant_with_skipped_payload_agrees_with_serde() {
    #[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
    enum MyEnum {
        Skipped(#[serde(skip)] u8),
    }

    assert_eq!(
        serde_json::to_string(&MyEnum::Skipped(7)).unwrap(),
        r#""Skipped""#
    );
    assert_eq!(
        serde_json::from_str::<MyEnum>(r#""Skipped""#).unwrap(),
        MyEnum::Skipped(0)
    );
    assert!(serde_json::from_str::<MyEnum>(r#"{"Skipped":7}"#).is_err());
    // The variant index and no payload
    assert_eq!(
        bincode::serialize(&MyEnum::Skipped(7)).unwrap(),
        [0, 0, 0, 0]
    );
}

/// A payload that holds `()` behind a pointer or a transparent wrapper is a newtype of
/// `Format::Unit`, as a `()` payload is. The wrapper is not registered.
#[test]
fn newtype_variant_with_wrapped_unit_payload_is_newtype() {
    #[derive(Facet)]
    #[facet(transparent)]
    struct UnitWrapper(());

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum MyEnum {
        Unit(()),
        Boxed(Box<()>),
        Arced(Arc<()>),
        Rced(std::rc::Rc<()>),
        Wrapped(UnitWrapper),
        Borrowed(&'static ()),
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            Unit:
              - NEWTYPE: UNIT
              - []
          1:
            Boxed:
              - NEWTYPE: UNIT
              - []
          2:
            Arced:
              - NEWTYPE: UNIT
              - []
          3:
            Rced:
              - NEWTYPE: UNIT
              - []
          4:
            Wrapped:
              - NEWTYPE: UNIT
              - []
          5:
            Borrowed:
              - NEWTYPE: UNIT
              - []
        - EXTERNAL
        - []
    ");
}

/// serde writes a newtype variant whose payload holds `()` behind a pointer or a transparent
/// wrapper as it writes a `()` payload: as a newtype variant. The generated code agrees with it
/// only if the registry has a newtype variant.
#[test]
fn newtype_variant_with_wrapped_unit_payload_agrees_with_serde() {
    #[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
    #[serde(transparent)]
    struct UnitWrapper(());

    #[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
    enum MyEnum {
        Unit(()),
        Boxed(Box<()>),
        Wrapped(UnitWrapper),
    }

    #[derive(serde::Serialize)]
    enum Borrowed {
        Borrowed(&'static ()),
    }

    for (value, json, unit_json) in [
        (MyEnum::Unit(()), r#"{"Unit":null}"#, r#""Unit""#),
        (
            MyEnum::Boxed(Box::new(())),
            r#"{"Boxed":null}"#,
            r#""Boxed""#,
        ),
        (
            MyEnum::Wrapped(UnitWrapper(())),
            r#"{"Wrapped":null}"#,
            r#""Wrapped""#,
        ),
    ] {
        assert_eq!(serde_json::to_string(&value).unwrap(), json);
        assert_eq!(serde_json::from_str::<MyEnum>(json).unwrap(), value);
        // serde does not read the JSON of a unit variant as this newtype variant
        assert!(serde_json::from_str::<MyEnum>(unit_json).is_err());
    }
    assert_eq!(
        serde_json::to_string(&Borrowed::Borrowed(&())).unwrap(),
        r#"{"Borrowed":null}"#
    );
}

/// A newtype struct whose one field holds `()` behind a pointer is a newtype of `Format::Unit`,
/// as a newtype struct of `()` is.
#[test]
fn newtype_struct_with_boxed_unit_is_newtype_of_unit() {
    #[derive(Facet)]
    struct MyNewType(Box<()>);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - UNIT
        - []
    ");
}

/// `skip` on the one field of a newtype struct has no effect, on purpose. When serde serializes a
/// newtype struct, it ignores `#[serde(skip)]` on the field and writes the field. So the registry
/// keeps the field, and the generated code agrees with serde.
#[test]
fn newtype_struct_ignores_skip_on_its_field() {
    #[derive(Facet, serde::Serialize)]
    struct MyStruct(
        #[facet(skip)]
        #[serde(skip)]
        u8,
    );

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : NEWTYPESTRUCT:
        - U8
        - []
    ");

    assert_eq!(serde_json::to_string(&MyStruct(7)).unwrap(), "7");
    assert_eq!(bincode::serialize(&MyStruct(7)).unwrap(), [7]);
}

/// A newtype struct whose one field is opaque is an error when the type is added. serde always
/// writes the field of a newtype struct, so no generated type can agree with Rust.
#[test]
fn newtype_struct_with_opaque_field_is_an_error() {
    #[derive(Facet)]
    struct Op(#[facet(opaque)] std::time::Duration);

    #[derive(Facet)]
    struct Holder {
        op: Op,
    }

    let err = RegistryBuilder::new().add_type::<Op>().unwrap_err();
    insta::assert_snapshot!(err, @"problem reflecting type 'ROOT::Op': the one field of the newtype struct is `#[facet(opaque)]`, so the struct has no type to generate. serde always writes the field of a newtype struct, so the generated type can't leave it out. Mark the field `#[facet(opaque, proxy = T)]` to generate it as `T`, where `T` implements `Facet` and matches what serde writes. Or change the field to a type that can be generated. Or, to keep the struct out of the registry, mark each field that holds it `#[facet(skip)]`");

    // The error is the same if the struct is reached through a field.
    let err = RegistryBuilder::new().add_type::<Holder>().unwrap_err();
    insta::assert_snapshot!(err, @"problem reflecting type 'ROOT::Op': the one field of the newtype struct is `#[facet(opaque)]`, so the struct has no type to generate. serde always writes the field of a newtype struct, so the generated type can't leave it out. Mark the field `#[facet(opaque, proxy = T)]` to generate it as `T`, where `T` implements `Facet` and matches what serde writes. Or change the field to a type that can be generated. Or, to keep the struct out of the registry, mark each field that holds it `#[facet(skip)]`");
}

/// A tuple struct in which every field is skipped stays an empty `TupleStruct`, on purpose. serde
/// writes it as an empty sequence (`[]` in JSON), not as a unit struct (`null`).
#[test]
fn tuple_struct_with_every_field_skipped_stays_empty_tuple() {
    #[derive(Facet, serde::Serialize)]
    #[allow(dead_code)]
    struct MyStruct(
        #[facet(skip)]
        #[serde(skip)]
        u8,
        #[facet(skip)]
        #[serde(skip)]
        u16,
    );

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : TUPLESTRUCT:
        - []
        - []
    ");

    assert_eq!(serde_json::to_string(&MyStruct(1, 2)).unwrap(), "[]");
}

/// A tuple variant in which every field is skipped stays an empty `Tuple`, on purpose. serde
/// writes it with an empty sequence (`{"V":[]}` in JSON), not as a unit variant (`"V"`).
#[test]
fn tuple_variant_with_every_field_skipped_stays_empty_tuple() {
    #[derive(Facet, serde::Serialize)]
    #[repr(C)]
    #[allow(dead_code)]
    enum MyEnum {
        V(
            #[facet(skip)]
            #[serde(skip)]
            u8,
            #[facet(skip)]
            #[serde(skip)]
            u16,
        ),
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            V:
              - TUPLE: []
              - []
        - EXTERNAL
        - []
    ");

    assert_eq!(
        serde_json::to_string(&MyEnum::V(1, 2)).unwrap(),
        r#"{"V":[]}"#
    );
}

/// A struct with named fields, in which every field is skipped, must stay an empty `Struct`.
/// serde writes it as an empty map (`{}` in JSON), not as a unit struct (`null`) (#316).
#[test]
fn struct_with_every_field_skipped_stays_empty_struct() {
    #[derive(Facet)]
    #[allow(dead_code)]
    struct MyStruct {
        #[facet(skip)]
        a: u8,
        #[facet(skip)]
        b: u16,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - []
        - []
    ");
}

/// A struct with braces and no fields must be an empty `Struct`. serde writes it as an empty map
/// (`{}` in JSON), not as a unit struct (`null`) (#316).
#[test]
fn struct_with_no_fields_is_empty_struct() {
    #[derive(Facet)]
    struct MyStruct {}

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - []
        - []
    ");
}

/// A struct variant in which every field is skipped must stay an empty `Struct`. serde writes it
/// with an empty map (`{"V":{}}` in JSON), not as a unit variant (`"V"`) (#316).
#[test]
fn struct_variant_with_every_field_skipped_stays_empty_struct() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum MyEnum {
        V {
            #[facet(skip)]
            a: u8,
            #[facet(skip)]
            b: u16,
        },
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            V:
              - STRUCT: []
              - []
        - EXTERNAL
        - []
    ");
}

/// A tuple variant with no fields must be an empty `Tuple`, and a struct variant with no fields
/// an empty `Struct`. serde writes them with an empty sequence (`{"T":[]}`) and an empty map
/// (`{"S":{}}`), not as unit variants (#316).
#[test]
fn variants_with_no_fields_are_empty_tuple_and_struct() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum MyEnum {
        T(),
        S {},
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            T:
              - TUPLE: []
              - []
          1:
            S:
              - STRUCT: []
              - []
        - EXTERNAL
        - []
    ");
}

/// A real unit struct and a real unit variant stay unit forms. serde writes them as `null` and
/// `"U"` (#316).
#[test]
fn unit_struct_and_unit_variant_stay_unit() {
    #[derive(Facet)]
    struct MyUnit;

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum MyEnum {
        U,
        Kept(MyUnit),
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            U:
              - UNIT
              - []
          1:
            Kept:
              - NEWTYPE:
                  TYPENAME:
                    namespace: ROOT
                    name: MyUnit
              - []
        - EXTERNAL
        - []
    ? namespace: ROOT
      name: MyUnit
    : UNITSTRUCT: []
    ");
}

/// What serde writes for the shapes of #316, and what it rejects. The registry forms in the tests
/// above follow from these.
#[test]
fn serde_writes_empty_structs_and_variants() {
    #[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
    struct Skipped {
        #[serde(skip)]
        a: u8,
    }

    #[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
    struct NoFields {}

    #[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
    struct MyUnit;

    #[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
    enum MyEnum {
        U,
        V {
            #[serde(skip)]
            a: u8,
        },
        T(),
        S {},
    }

    assert_eq!(serde_json::to_string(&Skipped { a: 7 }).unwrap(), "{}");
    assert_eq!(serde_json::to_string(&NoFields {}).unwrap(), "{}");
    assert_eq!(serde_json::to_string(&MyUnit).unwrap(), "null");
    assert_eq!(serde_json::to_string(&MyEnum::U).unwrap(), r#""U""#);
    assert_eq!(
        serde_json::to_string(&MyEnum::V { a: 7 }).unwrap(),
        r#"{"V":{}}"#
    );
    assert_eq!(serde_json::to_string(&MyEnum::T()).unwrap(), r#"{"T":[]}"#);
    assert_eq!(serde_json::to_string(&MyEnum::S {}).unwrap(), r#"{"S":{}}"#);

    // serde rejects the unit forms for these shapes.
    assert!(serde_json::from_str::<Skipped>("null").is_err());
    assert!(serde_json::from_str::<NoFields>("null").is_err());
    assert!(serde_json::from_str::<MyEnum>(r#""V""#).is_err());
    assert!(serde_json::from_str::<MyEnum>(r#""T""#).is_err());
    assert!(serde_json::from_str::<MyEnum>(r#""S""#).is_err());

    // Each form has no bytes in Bincode, so only the variant index is written.
    for value in [MyEnum::U, MyEnum::V { a: 7 }, MyEnum::T(), MyEnum::S {}] {
        assert_eq!(bincode::serialize(&value).unwrap().len(), 4, "{value:?}");
    }
    assert_eq!(
        bincode::serialize(&Skipped { a: 7 }).unwrap(),
        Vec::<u8>::new()
    );
}

/// serde writes a `PhantomData` as it writes `()`: `null` in JSON and no bytes in Bincode. So the
/// registry must give a `PhantomData` as a unit, and not as a unit struct (#336).
#[test]
fn serde_writes_phantom_data_as_a_unit() {
    use std::marker::PhantomData;

    #[derive(Facet, serde::Serialize)]
    struct Holder {
        kept: u8,
        phantom: PhantomData<u8>,
    }

    #[derive(Facet, serde::Serialize)]
    struct A(PhantomData<u8>);

    #[derive(Facet, serde::Serialize)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Event {
        A(PhantomData<u8>),
        Tuple(u8, PhantomData<u8>),
        Struct { phantom: PhantomData<u8> },
    }

    let holder = Holder {
        kept: 7,
        phantom: PhantomData,
    };
    let tuple = Event::Tuple(7, PhantomData);
    let structure = Event::Struct {
        phantom: PhantomData,
    };

    assert_eq!(
        serde_json::to_string(&holder).unwrap(),
        r#"{"kept":7,"phantom":null}"#
    );
    assert_eq!(serde_json::to_string(&A(PhantomData)).unwrap(), "null");
    assert_eq!(
        serde_json::to_string(&Event::A(PhantomData)).unwrap(),
        r#"{"A":null}"#
    );
    assert_eq!(
        serde_json::to_string(&tuple).unwrap(),
        r#"{"Tuple":[7,null]}"#
    );
    assert_eq!(
        serde_json::to_string(&structure).unwrap(),
        r#"{"Struct":{"phantom":null}}"#
    );

    assert_eq!(bincode::serialize(&holder).unwrap(), [7]);
    assert_eq!(bincode::serialize(&A(PhantomData)).unwrap(), [0u8; 0]);
    assert_eq!(
        bincode::serialize(&Event::A(PhantomData)).unwrap(),
        [0, 0, 0, 0]
    );
    assert_eq!(bincode::serialize(&tuple).unwrap(), [1, 0, 0, 0, 7]);
    assert_eq!(bincode::serialize(&structure).unwrap(), [2, 0, 0, 0]);
}

#[test]
fn tuple_struct_and_variant_with_one_field_left_stay_tuples() {
    #[derive(Facet)]
    struct MyStruct(#[facet(skip)] u8, u16);

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum MyEnum {
        V(u8, #[facet(skip)] u16),
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct, MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            V:
              - TUPLE:
                  - U8
              - []
        - EXTERNAL
        - []
    ? namespace: ROOT
      name: MyStruct
    : TUPLESTRUCT:
        - - U16
        - []
    ");
}

#[test]
fn transparent() {
    #[derive(Facet)]
    #[facet(transparent)]
    struct Inner(i32);

    #[derive(Facet)]
    struct MyStruct {
        inner: Inner,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - inner:
              - I32
              - []
        - []
    ");
}

#[test]
fn map_of_string_and_bool() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Map(BTreeMap<String, bool>),
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            Map:
              - NEWTYPE:
                  MAP:
                    KEY: STR
                    VALUE: BOOL
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn set_of_string() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Set(BTreeSet<String>),
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            Set:
              - NEWTYPE:
                  SET: STR
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn test_fixed_issues() {
    // Test 1: Set types (previously caused panic due to Def::Set being unhandled)
    #[derive(Facet)]
    struct WithSet {
        set_field: BTreeSet<u32>,
    }

    // Test 2: Nested collections with sets
    #[derive(Facet)]
    #[repr(u8)]
    #[allow(unused)]
    enum EnumWithSet {
        SetVariant(HashSet<String>),
        Regular(u32),
    }

    // Test 3: Complex nested structures that could hit multiple problematic paths
    #[derive(Facet)]
    struct ComplexNested {
        sets: Vec<BTreeSet<String>>,
        optional_set: Option<HashSet<u64>>,
    }

    // This should not panic
    let registry = reflect!(WithSet, EnumWithSet, ComplexNested).unwrap();

    // Verify all types were processed
    assert!(!registry.is_empty());

    // The registry should contain our types
    let mut found_types = 0;
    for key in registry.keys() {
        if key.name.contains("WithSet")
            || key.name.contains("EnumWithSet")
            || key.name.contains("ComplexNested")
        {
            found_types += 1;
        }
    }
    assert!(found_types >= 3, "Should have processed all test types");
}

#[test]
fn sequence_and_map_types() {
    #[derive(Facet)]
    struct MyStruct {
        vec: Vec<String>,
        hash_map: HashMap<String, String>,
        hash_set: HashSet<String>,
        btree_map: BTreeMap<String, String>,
        btree_set: BTreeSet<String>,
    }

    insta::assert_yaml_snapshot!(&reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - vec:
              - SEQ: STR
              - []
          - hash_map:
              - MAP:
                  KEY: STR
                  VALUE: STR
              - []
          - hash_set:
              - SET: STR
              - []
          - btree_map:
              - MAP:
                  KEY: STR
                  VALUE: STR
              - []
          - btree_set:
              - SET: STR
              - []
        - []
    ");
}

#[test]
fn map_with_user_defined_types() {
    #[derive(Facet, Ord, PartialOrd, Eq, PartialEq)]
    struct UserId(u32);

    #[derive(Facet)]
    struct UserProfile {
        name: String,
        active: bool,
    }

    #[derive(Facet)]
    struct MyStruct {
        user_map: BTreeMap<UserId, UserProfile>,
        id_to_count: BTreeMap<i32, Vec<String>>,
        nested_map: BTreeMap<String, Option<u64>>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - user_map:
              - MAP:
                  KEY:
                    TYPENAME:
                      namespace: ROOT
                      name: UserId
                  VALUE:
                    TYPENAME:
                      namespace: ROOT
                      name: UserProfile
              - []
          - id_to_count:
              - MAP:
                  KEY: I32
                  VALUE:
                    SEQ: STR
              - []
          - nested_map:
              - MAP:
                  KEY: STR
                  VALUE:
                    OPTION: U64
              - []
        - []
    ? namespace: ROOT
      name: UserId
    : NEWTYPESTRUCT:
        - U32
        - []
    ? namespace: ROOT
      name: UserProfile
    : STRUCT:
        - - name:
              - STR
              - []
          - active:
              - BOOL
              - []
        - []
    ");
}

#[test]
fn complex_map() {
    #[derive(Facet)]
    #[repr(u8)]
    #[allow(dead_code)]
    enum ComplexMap {
        #[allow(clippy::zero_sized_map_values)]
        Map(BTreeMap<([u32; 2], [u8; 4]), ()>),
    }

    insta::assert_yaml_snapshot!(reflect!(ComplexMap).unwrap(), @"
    ? namespace: ROOT
      name: ComplexMap
    : ENUM:
        - 0:
            Map:
              - NEWTYPE:
                  MAP:
                    KEY:
                      TUPLE:
                        - TUPLEARRAY:
                            CONTENT: U32
                            SIZE: 2
                        - TUPLEARRAY:
                            CONTENT: U8
                            SIZE: 4
                    VALUE: UNIT
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn struct_with_box_of_t() {
    #[derive(Facet)]
    struct UserProfile {
        name: String,
        active: bool,
    }

    #[derive(Facet)]
    struct MyStruct {
        boxed: Box<UserProfile>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - boxed:
              - TYPENAME:
                  namespace: ROOT
                  name: UserProfile
              - []
        - []
    ? namespace: ROOT
      name: UserProfile
    : STRUCT:
        - - name:
              - STR
              - []
          - active:
              - BOOL
              - []
        - []
    ");
}

#[test]
fn struct_with_arc_of_t() {
    #[derive(Facet)]
    struct UserProfile {
        name: String,
        active: bool,
    }

    #[derive(Facet)]
    struct MyStruct {
        boxed: Arc<UserProfile>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - boxed:
              - TYPENAME:
                  namespace: ROOT
                  name: UserProfile
              - []
        - []
    ? namespace: ROOT
      name: UserProfile
    : STRUCT:
        - - name:
              - STR
              - []
          - active:
              - BOOL
              - []
        - []
    ");
}

#[test]
fn own_result_enum() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum HttpResult {
        Ok(HttpResponse),
        Err(HttpError),
    }

    #[derive(Facet)]
    struct HttpResponse {
        status: u16,
        headers: Vec<HttpHeader>,
        #[facet(fg::bytes)]
        body: Vec<u8>,
    }

    #[derive(Facet)]
    struct HttpHeader {
        name: String,
        value: String,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum HttpError {
        #[facet(skip)]
        Http {
            status: u16,
            message: String,
            body: Option<Vec<u8>>,
        },
        #[facet(skip)]
        Json(String),
        Url(String),
        Io(String),
        Timeout,
    }

    insta::assert_yaml_snapshot!(reflect!(HttpResult).unwrap(), @"
    ? namespace: ROOT
      name: HttpError
    : ENUM:
        - 2:
            Url:
              - NEWTYPE: STR
              - []
          3:
            Io:
              - NEWTYPE: STR
              - []
          4:
            Timeout:
              - UNIT
              - []
        - EXTERNAL
        - []
    ? namespace: ROOT
      name: HttpHeader
    : STRUCT:
        - - name:
              - STR
              - []
          - value:
              - STR
              - []
        - []
    ? namespace: ROOT
      name: HttpResponse
    : STRUCT:
        - - status:
              - U16
              - []
          - headers:
              - SEQ:
                  TYPENAME:
                    namespace: ROOT
                    name: HttpHeader
              - []
          - body:
              - BYTES
              - []
        - []
    ? namespace: ROOT
      name: HttpResult
    : ENUM:
        - 0:
            Ok:
              - NEWTYPE:
                  TYPENAME:
                    namespace: ROOT
                    name: HttpResponse
              - []
          1:
            Err:
              - NEWTYPE:
                  TYPENAME:
                    namespace: ROOT
                    name: HttpError
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn struct_rename() {
    #[derive(Facet)]
    #[facet(rename = "Effect")]
    struct EffectFfi {
        name: String,
        active: bool,
    }

    insta::assert_yaml_snapshot!(reflect!(EffectFfi).unwrap(), @"
    ? namespace: ROOT
      name: Effect
    : STRUCT:
        - - name:
              - STR
              - []
          - active:
              - BOOL
              - []
        - []
    ");
}

#[test]
fn enum_rename() {
    #[derive(Facet)]
    #[facet(rename = "Effect")]
    #[repr(C)]
    enum EffectFfi {
        One,
        Two,
    }

    insta::assert_yaml_snapshot!(reflect!(EffectFfi).unwrap(), @"
    ? namespace: ROOT
      name: Effect
    : ENUM:
        - 0:
            One:
              - UNIT
              - []
          1:
            Two:
              - UNIT
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn struct_rename_with_named_type() {
    #[derive(Facet)]
    #[facet(rename = "Effect")]
    struct EffectFfi {
        inner: String,
    }

    #[derive(Facet)]
    struct Request {
        id: u32,
        effect: EffectFfi,
    }

    insta::assert_yaml_snapshot!(reflect!(Request).unwrap(), @"
    ? namespace: ROOT
      name: Effect
    : STRUCT:
        - - inner:
              - STR
              - []
        - []
    ? namespace: ROOT
      name: Request
    : STRUCT:
        - - id:
              - U32
              - []
          - effect:
              - TYPENAME:
                  namespace: ROOT
                  name: Effect
              - []
        - []
    ");
}

#[test]
fn struct_field_rename() {
    #[derive(Facet)]
    struct Request {
        #[facet(rename = "id")]
        request_id: u32,
    }

    insta::assert_yaml_snapshot!(reflect!(Request).unwrap(), @"
    ? namespace: ROOT
      name: Request
    : STRUCT:
        - - id:
              - U32
              - []
        - []
    ");
}

#[test]
fn enum_variant_rename() {
    #[derive(Facet)]
    #[repr(C)]
    enum Effect {
        #[facet(rename = "Id")]
        RequestId,
    }

    insta::assert_yaml_snapshot!(reflect!(Effect).unwrap(), @"
    ? namespace: ROOT
      name: Effect
    : ENUM:
        - 0:
            Id:
              - UNIT
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn struct_field_rename_with_rename_all() {
    #[derive(Facet)]
    #[facet(rename_all = "camelCase")]
    struct Request {
        #[facet(rename = "id")]
        request_id: u32,
    }

    insta::assert_yaml_snapshot!(reflect!(Request).unwrap(), @"
    ? namespace: ROOT
      name: Request
    : STRUCT:
        - - id:
              - U32
              - []
        - []
    ");
}

#[test]
fn enum_variant_rename_with_rename_all() {
    #[derive(Facet)]
    #[facet(rename_all = "camelCase")]
    #[repr(C)]
    enum Effect {
        #[facet(rename = "Id")]
        RequestId,
    }

    insta::assert_yaml_snapshot!(reflect!(Effect).unwrap(), @"
    ? namespace: ROOT
      name: Effect
    : ENUM:
        - 0:
            Id:
              - UNIT
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn rename_all() {
    #[derive(Facet)]
    #[facet(rename_all = "camelCase")]
    struct Request {
        request_id: u32,
    }

    insta::assert_yaml_snapshot!(reflect!(Request).unwrap(), @"
    ? namespace: ROOT
      name: Request
    : STRUCT:
        - - requestId:
              - U32
              - []
        - []
    ");
}

#[test]
fn rename_all_enum() {
    #[derive(Facet)]
    #[facet(rename_all = "camelCase")]
    #[repr(C)]
    enum Effect {
        RequestId,
        SomeOtherVariant,
    }

    insta::assert_yaml_snapshot!(reflect!(Effect).unwrap(), @"
    ? namespace: ROOT
      name: Effect
    : ENUM:
        - 0:
            requestId:
              - UNIT
              - []
          1:
            someOtherVariant:
              - UNIT
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn rename_all_enum_with_variant_rename_override() {
    #[derive(Facet)]
    #[facet(rename_all = "camelCase")]
    #[repr(C)]
    enum Effect {
        #[facet(rename = "ID")]
        RequestId,
        SomeOtherVariant,
    }

    insta::assert_yaml_snapshot!(reflect!(Effect).unwrap(), @"
    ? namespace: ROOT
      name: Effect
    : ENUM:
        - 0:
            ID:
              - UNIT
              - []
          1:
            someOtherVariant:
              - UNIT
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn struct_field_rename_option() {
    #[derive(Facet)]
    struct Request {
        #[facet(rename = "id")]
        request_id: Option<u32>,
    }

    insta::assert_yaml_snapshot!(reflect!(Request).unwrap(), @"
    ? namespace: ROOT
      name: Request
    : STRUCT:
        - - id:
              - OPTION: U32
              - []
        - []
    ");
}

#[test]
fn struct_field_rename_vec() {
    #[derive(Facet)]
    struct Request {
        #[facet(rename = "ids")]
        request_ids: Vec<u32>,
    }

    insta::assert_yaml_snapshot!(reflect!(Request).unwrap(), @"
    ? namespace: ROOT
      name: Request
    : STRUCT:
        - - ids:
              - SEQ: U32
              - []
        - []
    ");
}

#[test]
fn struct_field_rename_named_type() {
    #[derive(Facet)]
    struct Inner {
        value: String,
    }

    #[derive(Facet)]
    struct Outer {
        #[facet(rename = "data")]
        inner_data: Inner,
    }

    insta::assert_yaml_snapshot!(reflect!(Outer).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ? namespace: ROOT
      name: Outer
    : STRUCT:
        - - data:
              - TYPENAME:
                  namespace: ROOT
                  name: Inner
              - []
        - []
    ");
}

#[test]
fn struct_multiple_field_renames() {
    #[derive(Facet)]
    struct Request {
        #[facet(rename = "request_id")]
        id: u32,
        #[facet(rename = "desc")]
        description: String,
        unchanged: bool,
    }

    insta::assert_yaml_snapshot!(reflect!(Request).unwrap(), @"
    ? namespace: ROOT
      name: Request
    : STRUCT:
        - - request_id:
              - U32
              - []
          - desc:
              - STR
              - []
          - unchanged:
              - BOOL
              - []
        - []
    ");
}

#[test]
fn struct_rename_combined_with_field_rename() {
    #[derive(Facet)]
    #[facet(rename = "Req")]
    struct Request {
        #[facet(rename = "id")]
        request_id: u32,
        name: String,
    }

    insta::assert_yaml_snapshot!(reflect!(Request).unwrap(), @"
    ? namespace: ROOT
      name: Req
    : STRUCT:
        - - id:
              - U32
              - []
          - name:
              - STR
              - []
        - []
    ");
}

#[test]
fn enum_struct_variant_field_rename() {
    #[derive(Facet)]
    #[repr(C)]
    enum Message {
        Info {
            #[facet(rename = "msg")]
            #[allow(unused)]
            message: String,
        },
    }

    insta::assert_yaml_snapshot!(reflect!(Message).unwrap(), @"
    ? namespace: ROOT
      name: Message
    : ENUM:
        - 0:
            Info:
              - STRUCT:
                  - msg:
                      - STR
                      - []
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn rename_all_multiple_fields() {
    #[derive(Facet)]
    #[facet(rename_all = "camelCase")]
    struct Config {
        request_id: u32,
        user_name: String,
        is_active: bool,
    }

    insta::assert_yaml_snapshot!(reflect!(Config).unwrap(), @"
    ? namespace: ROOT
      name: Config
    : STRUCT:
        - - requestId:
              - U32
              - []
          - userName:
              - STR
              - []
          - isActive:
              - BOOL
              - []
        - []
    ");
}

#[test]
fn self_referencing_type() {
    #[derive(Facet)]
    struct SimpleList(Option<Box<Self>>);

    insta::assert_debug_snapshot!(reflect!(SimpleList).unwrap(), @r#"
    {
        QualifiedTypeName {
            namespace: Root,
            name: "SimpleList",
        }: NewTypeStruct(
            Option(
                TypeName(
                    QualifiedTypeName {
                        namespace: Root,
                        name: "SimpleList",
                    },
                ),
            ),
            Doc(
                [],
            ),
        ),
    }
    "#);
}

#[test]
fn complex_self_referencing_type() {
    #[derive(Facet)]
    #[allow(clippy::vec_box)]
    struct Node {
        value: i32,
        children: Option<Vec<Box<Self>>>,
    }

    insta::assert_debug_snapshot!(reflect!(Node).unwrap(), @r#"
    {
        QualifiedTypeName {
            namespace: Root,
            name: "Node",
        }: Struct(
            [
                Named {
                    name: "value",
                    doc: Doc(
                        [],
                    ),
                    value: I32,
                },
                Named {
                    name: "children",
                    doc: Doc(
                        [],
                    ),
                    value: Option(
                        Seq(
                            TypeName(
                                QualifiedTypeName {
                                    namespace: Root,
                                    name: "Node",
                                },
                            ),
                        ),
                    ),
                },
            ],
            Doc(
                [],
            ),
        ),
    }
    "#);
}

#[test]
fn tree_struct_with_mutual_recursion() {
    #[derive(Facet)]
    struct Tree<T> {
        value: T,
        children: Vec<Self>,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Test {
        TreeWithMutualRecursion(Tree<Box<Self>>),
    }

    insta::assert_debug_snapshot!(reflect!(Test).unwrap(), @r#"
    {
        QualifiedTypeName {
            namespace: Root,
            name: "Test",
        }: Enum(
            EnumFormat {
                variants: {
                    0: Named {
                        name: "TreeWithMutualRecursion",
                        doc: Doc(
                            [],
                        ),
                        value: NewType(
                            TypeName(
                                QualifiedTypeName {
                                    namespace: Root,
                                    name: "Tree",
                                },
                            ),
                        ),
                    },
                },
                tagging: External,
                doc: Doc(
                    [],
                ),
            },
        ),
        QualifiedTypeName {
            namespace: Root,
            name: "Tree",
        }: Struct(
            [
                Named {
                    name: "value",
                    doc: Doc(
                        [],
                    ),
                    value: TypeName(
                        QualifiedTypeName {
                            namespace: Root,
                            name: "Test",
                        },
                    ),
                },
                Named {
                    name: "children",
                    doc: Doc(
                        [],
                    ),
                    value: Seq(
                        TypeName(
                            QualifiedTypeName {
                                namespace: Root,
                                name: "Tree",
                            },
                        ),
                    ),
                },
            ],
            Doc(
                [],
            ),
        ),
    }
    "#);
}

#[test]
fn tree_enum_with_mutual_recursion() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Tree<T> {
        Value(T),
    }

    #[derive(Facet)]
    struct Test {
        tree_with_mutual_recursion: Tree<Box<Self>>,
    }

    insta::assert_debug_snapshot!(reflect!(Test).unwrap(), @r#"
    {
        QualifiedTypeName {
            namespace: Root,
            name: "Test",
        }: Struct(
            [
                Named {
                    name: "tree_with_mutual_recursion",
                    doc: Doc(
                        [],
                    ),
                    value: TypeName(
                        QualifiedTypeName {
                            namespace: Root,
                            name: "Tree",
                        },
                    ),
                },
            ],
            Doc(
                [],
            ),
        ),
        QualifiedTypeName {
            namespace: Root,
            name: "Tree",
        }: Enum(
            EnumFormat {
                variants: {
                    0: Named {
                        name: "Value",
                        doc: Doc(
                            [],
                        ),
                        value: NewType(
                            TypeName(
                                QualifiedTypeName {
                                    namespace: Root,
                                    name: "Test",
                                },
                            ),
                        ),
                    },
                },
                tagging: External,
                doc: Doc(
                    [],
                ),
            },
        ),
    }
    "#);
}

// Reference type tests

#[test]
fn newtype_str_ref() {
    #[derive(Facet)]
    struct MyNewType<'a>(&'a str);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - STR
        - []
    ");
}

#[test]
fn struct_with_str_ref() {
    #[derive(Facet)]
    struct MyStruct<'a> {
        a: &'a str,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - STR
              - []
        - []
    ");
}

#[test]
fn newtype_slice_ref() {
    #[derive(Facet)]
    struct MyNewType<'a>(&'a [u8]);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - SEQ: U8
        - []
    ");
}

#[test]
fn struct_with_slice_ref() {
    #[derive(Facet)]
    struct MyStruct<'a> {
        a: &'a [u8],
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - SEQ: U8
              - []
        - []
    ");
}

#[test]
fn newtype_mut_ref() {
    #[derive(Facet)]
    struct MyNewType<'a>(&'a mut str);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - STR
        - []
    ");
}

#[test]
fn struct_with_mut_ref() {
    #[derive(Facet)]
    struct MyStruct<'a> {
        a: &'a mut [u8],
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - SEQ: U8
              - []
        - []
    ");
}

#[test]
fn newtype_struct_ref() {
    #[derive(Facet)]
    struct Inner {
        value: i32,
    }

    #[derive(Facet)]
    struct MyNewType<'a>(&'a Inner);

    insta::assert_yaml_snapshot!(reflect!(MyNewType).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : STRUCT:
        - - value:
              - I32
              - []
        - []
    ? namespace: ROOT
      name: MyNewType
    : NEWTYPESTRUCT:
        - TYPENAME:
            namespace: ROOT
            name: Inner
        - []
    ");
}

#[test]
fn struct_with_struct_ref() {
    #[derive(Facet)]
    struct Inner {
        value: i32,
    }

    #[derive(Facet)]
    struct MyStruct<'a> {
        a: &'a Inner,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : STRUCT:
        - - value:
              - I32
              - []
        - []
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - TYPENAME:
                  namespace: ROOT
                  name: Inner
              - []
        - []
    ");
}

#[test]
fn enum_with_ref_variants() {
    #[derive(Facet)]
    struct Inner {
        value: i32,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused, clippy::enum_variant_names)]
    enum MyEnum<'a> {
        StrRef(&'a str),
        SliceRef(&'a [u8]),
        StructRef(&'a Inner),
    }

    insta::assert_yaml_snapshot!(reflect!(MyEnum).unwrap(), @"
    ? namespace: ROOT
      name: Inner
    : STRUCT:
        - - value:
              - I32
              - []
        - []
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            StrRef:
              - NEWTYPE: STR
              - []
          1:
            SliceRef:
              - NEWTYPE:
                  SEQ: U8
              - []
          2:
            StructRef:
              - NEWTYPE:
                  TYPENAME:
                    namespace: ROOT
                    name: Inner
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn struct_with_vec_ref() {
    #[derive(Facet)]
    struct MyStruct<'a> {
        a: &'a Vec<i32>,
        b: &'a [Vec<String>],
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - SEQ: I32
              - []
          - b:
              - SEQ:
                  SEQ: STR
              - []
        - []
    ");
}

#[test]
fn references_with_options() {
    #[derive(Facet)]
    struct MyStruct<'a> {
        a: Option<&'a str>,
        b: &'a Option<String>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - OPTION: STR
              - []
          - b:
              - OPTION: STR
              - []
        - []
    ");
}

#[test]
fn tuple_struct_with_multiple_refs() {
    #[derive(Facet)]
    struct MyTupleStruct<'a>(&'a str, &'a [u8], &'a i32);

    insta::assert_yaml_snapshot!(reflect!(MyTupleStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyTupleStruct
    : TUPLESTRUCT:
        - - STR
          - SEQ: U8
          - I32
        - []
    ");
}

#[test]
fn struct_with_rc() {
    use std::rc::Rc;
    #[derive(Facet)]
    struct MyStruct {
        a: Rc<String>,
    }

    insta::assert_yaml_snapshot!(reflect!(MyStruct).unwrap(), @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - a:
              - STR
              - []
        - []
    ");
}

#[test]
fn enum_with_a_tuple_variant_that_is_itself_a_tuple() {
    #[derive(Facet)]
    #[repr(u8)]
    #[allow(dead_code)]
    enum MyEnum {
        Variant1((i32, u8)),
    }

    let registry = reflect!(MyEnum).unwrap();
    // An anonymous tuple is not a container, so the payload is the tuple itself.
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            Variant1:
              - NEWTYPE:
                  TUPLE:
                    - I32
                    - U8
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn enum_with_tuple_variant_of_user_types_in_a_mod() {
    mod api {
        use facet::Facet;

        #[derive(Facet)]
        pub struct Test1;

        #[derive(Facet)]
        pub struct Test2;
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        MyVariant(api::Test1, api::Test2),
    }

    let registry = reflect!(MyEnum).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            MyVariant:
              - TUPLE:
                  - TYPENAME:
                      namespace: ROOT
                      name: Test1
                  - TYPENAME:
                      namespace: ROOT
                      name: Test2
              - []
        - EXTERNAL
        - []
    ? namespace: ROOT
      name: Test1
    : UNITSTRUCT: []
    ? namespace: ROOT
      name: Test2
    : UNITSTRUCT: []
    ");
}

#[test]
fn enum_with_tuple_variant_of_lists_of_user_types() {
    use facet::Facet;

    #[derive(Facet)]
    pub struct Test1;

    #[derive(Facet)]
    pub struct Test2;

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        MyVariant(Vec<Test1>, Vec<Test2>),
    }

    let registry = reflect!(MyEnum).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            MyVariant:
              - TUPLE:
                  - SEQ:
                      TYPENAME:
                        namespace: ROOT
                        name: Test1
                  - SEQ:
                      TYPENAME:
                        namespace: ROOT
                        name: Test2
              - []
        - EXTERNAL
        - []
    ? namespace: ROOT
      name: Test1
    : UNITSTRUCT: []
    ? namespace: ROOT
      name: Test2
    : UNITSTRUCT: []
    ");
}

#[test]
fn enum_with_tuple_variant_of_option_of_user_types() {
    use facet::Facet;

    #[derive(Facet)]
    pub struct Test1;

    #[derive(Facet)]
    pub struct Test2;

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        MyVariant(Option<Test1>, Option<Test2>),
    }

    let registry = reflect!(MyEnum).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            MyVariant:
              - TUPLE:
                  - OPTION:
                      TYPENAME:
                        namespace: ROOT
                        name: Test1
                  - OPTION:
                      TYPENAME:
                        namespace: ROOT
                        name: Test2
              - []
        - EXTERNAL
        - []
    ? namespace: ROOT
      name: Test1
    : UNITSTRUCT: []
    ? namespace: ROOT
      name: Test2
    : UNITSTRUCT: []
    ");
}

#[test]
fn enum_with_tuple_variant_of_map_of_user_types() {
    use facet::Facet;

    #[derive(Facet)]
    pub struct Test1;

    #[derive(Facet)]
    pub struct Test2;

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    #[allow(clippy::zero_sized_map_values)]
    enum MyEnum {
        MyVariant(HashMap<String, Test1>, HashMap<String, Test2>),
    }

    let registry = reflect!(MyEnum).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            MyVariant:
              - TUPLE:
                  - MAP:
                      KEY: STR
                      VALUE:
                        TYPENAME:
                          namespace: ROOT
                          name: Test1
                  - MAP:
                      KEY: STR
                      VALUE:
                        TYPENAME:
                          namespace: ROOT
                          name: Test2
              - []
        - EXTERNAL
        - []
    ? namespace: ROOT
      name: Test1
    : UNITSTRUCT: []
    ? namespace: ROOT
      name: Test2
    : UNITSTRUCT: []
    ");
}

#[test]
fn enum_with_tuple_variant_of_set_of_user_types() {
    use facet::Facet;

    #[derive(Facet, PartialEq, Eq, Hash)]
    pub struct Test1;

    #[derive(Facet, PartialEq, Eq, Hash)]
    pub struct Test2;

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        MyVariant(HashSet<Test1>, HashSet<Test2>),
    }

    let registry = reflect!(MyEnum).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            MyVariant:
              - TUPLE:
                  - SET:
                      TYPENAME:
                        namespace: ROOT
                        name: Test1
                  - SET:
                      TYPENAME:
                        namespace: ROOT
                        name: Test2
              - []
        - EXTERNAL
        - []
    ? namespace: ROOT
      name: Test1
    : UNITSTRUCT: []
    ? namespace: ROOT
      name: Test2
    : UNITSTRUCT: []
    ");
}

#[test]
fn chrono_date_time() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum MyEnum {
        Date(DateTime<Utc>),
        Date2 { date: DateTime<Utc> },
    }

    #[derive(Facet)]
    struct MyStruct {
        field1: DateTime<Utc>,
        field2: MyEnum,
    }

    let registry = reflect!(MyStruct).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: MyEnum
    : ENUM:
        - 0:
            Date:
              - NEWTYPE: STR
              - []
          1:
            Date2:
              - STRUCT:
                  - date:
                      - STR
                      - []
              - []
        - EXTERNAL
        - []
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - field1:
              - STR
              - []
          - field2:
              - TYPENAME:
                  namespace: ROOT
                  name: MyEnum
              - []
        - []
    ");
}

#[test]
fn generics_supported_if_used_once() {
    #[derive(Facet)]
    struct SupportedGenerics<T> {
        field: T,
    }

    #[derive(Facet)]
    struct MyStruct {
        field1: SupportedGenerics<String>,
    }

    let registry = reflect!(MyStruct).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: MyStruct
    : STRUCT:
        - - field1:
              - TYPENAME:
                  namespace: ROOT
                  name: SupportedGenerics
              - []
        - []
    ? namespace: ROOT
      name: SupportedGenerics
    : STRUCT:
        - - field:
              - STR
              - []
        - []
    ");
}

/// TODO: Eventually we should support generics used more than once
#[test]
fn generics_unsupported_if_used_twice() {
    #[derive(Facet)]
    struct UnsupportedGenerics<T> {
        field: T,
    }

    #[derive(Facet)]
    struct MyStruct {
        field1: UnsupportedGenerics<String>,
        field2: UnsupportedGenerics<u16>,
    }

    let err = reflect!(MyStruct).unwrap_err();

    insta::assert_snapshot!(err, @"field `field2` of `MyStruct` uses `UnsupportedGenerics<u16>`, but the generic type is already used with different type arguments. Reflection generates one type for each generic type, so use it with one set of type arguments only");
    assert_eq!(
        err,
        Error::UnsupportedGenericType {
            container: Some("MyStruct".to_string()),
            field: Some("field2".to_string()),
            generic_type: "UnsupportedGenerics<u16>".to_string(),
        }
    );
}

/// A generic type in a nested container is reported with the innermost field that uses it,
/// not with the field of the outer type that reaches the container (#393).
#[test]
fn unsupported_generic_names_the_innermost_field() {
    #[derive(Facet)]
    struct Page<T> {
        item: T,
    }

    #[derive(Facet)]
    struct Inner {
        pages: Vec<Page<u32>>,
    }

    #[derive(Facet)]
    struct Outer {
        first: Page<String>,
        inner: Inner,
    }

    let err = reflect!(Outer).unwrap_err();

    assert_eq!(
        err,
        Error::UnsupportedGenericType {
            container: Some("Inner".to_string()),
            field: Some("pages".to_string()),
            generic_type: "Page<u32>".to_string(),
        }
    );
}

/// A generic type in the payload of a newtype variant is reported with the variant (#393).
#[test]
fn unsupported_generic_names_the_variant_payload() {
    #[derive(Facet)]
    struct Page<T> {
        item: T,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Event {
        Strings(Page<String>),
        Numbers(Page<u32>),
    }

    let err = reflect!(Event).unwrap_err();

    insta::assert_snapshot!(err, @"field `0` of `Event::Numbers` uses `Page<u32>`, but the generic type is already used with different type arguments. Reflection generates one type for each generic type, so use it with one set of type arguments only");
}

/// A generic type that `add_type` adds itself has no field to name (#393).
#[test]
fn unsupported_generic_added_itself_names_no_field() {
    #[derive(Facet)]
    struct Page<T> {
        item: T,
    }

    let err = reflect!(Page<String>, Page<u32>).unwrap_err();

    insta::assert_snapshot!(err, @"`Page<u32>` is added, but the generic type is already used with different type arguments. Reflection generates one type for each generic type, so use it with one set of type arguments only");
    assert_eq!(
        err,
        Error::UnsupportedGenericType {
            container: None,
            field: None,
            generic_type: "Page<u32>".to_string(),
        }
    );
}

/// A type that claims to be an integer with no fixed size. No integer type of Rust is unsized,
/// so only a hand-written `Facet` implementation such as this one gives such a shape.
struct UnsizedInteger;

// SAFETY: reflection only reads the shape. Nothing makes or reads a value of the type.
unsafe impl Facet<'_> for UnsizedInteger {
    const SHAPE: &'static Shape = &Shape::builder_for_unsized::<Self>("UnsizedInteger")
        .ty(Type::Primitive(PrimitiveType::Numeric(
            NumericType::Integer { signed: false },
        )))
        .def(Def::Scalar)
        .build();
}

/// An integer type with no fixed size is reported with the field that holds it (#393).
#[test]
fn unsized_integer_names_the_field() {
    #[derive(Facet)]
    struct Holder {
        counts: Vec<UnsizedInteger>,
    }

    let err = reflect!(Holder).unwrap_err();

    insta::assert_snapshot!(err, @"field `counts` of `Holder` has type `Vec<UnsizedInteger>`, which can't be generated because the integer type `UnsizedInteger` has no fixed size");
    assert_eq!(
        err,
        Error::LayoutUnsized {
            container: "Holder".to_string(),
            field: "counts".to_string(),
            field_type: "Vec<UnsizedInteger>".to_string(),
            shape: "UnsizedInteger".to_string(),
        }
    );
}

/// An integer type with no fixed size in the payload of a newtype variant is reported with the
/// variant (#393).
#[test]
fn unsized_integer_names_the_variant_payload() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Event {
        Count(UnsizedInteger),
    }

    let err = reflect!(Event).unwrap_err();

    insta::assert_snapshot!(err, @"field `0` of `Event::Count` has type `UnsizedInteger`, which can't be generated because the integer type `UnsizedInteger` has no fixed size");
}

/// `format_of` has no field to name, so an integer type with no fixed size is a
/// `ReflectionError`.
#[test]
fn format_of_unsized_integer_is_a_reflection_error() {
    let err = RegistryBuilder::new()
        .format_of::<UnsizedInteger>()
        .unwrap_err();

    insta::assert_snapshot!(err, @"problem reflecting type 'UnsizedInteger': the integer type has no fixed size, so it has no format");
}

// ---------------------------------------------------------------------------
// Two Rust types generating the same name
// ---------------------------------------------------------------------------

#[test]
fn duplicate_struct_names_in_root_error() {
    mod one {
        use facet::Facet;

        #[derive(Facet)]
        pub struct Delete {
            pub key: String,
        }
    }
    mod two {
        use facet::Facet;

        #[derive(Facet)]
        pub struct Delete {
            pub id: u32,
        }
    }

    #[derive(Facet)]
    struct Parent {
        a: one::Delete,
        b: two::Delete,
    }

    let err = reflect!(Parent).unwrap_err();

    insta::assert_snapshot!(err, @r#"two types generate as "Delete" in namespace "ROOT": `facet_generate::reflection::tests::one::Delete` and `facet_generate::reflection::tests::two::Delete`. Rename one with `#[facet(rename = "...")]` or give it its own namespace with `#[facet(fg::namespace = "...")]`"#);
}

#[test]
fn duplicate_enum_names_in_root_error() {
    mod one {
        use facet::Facet;

        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        pub enum Delete {
            ByKey(String),
        }
    }
    mod two {
        use facet::Facet;

        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        pub enum Delete {
            ById(u32),
        }
    }

    #[derive(Facet)]
    struct Parent {
        a: one::Delete,
        b: two::Delete,
    }

    let err = reflect!(Parent).unwrap_err();

    insta::assert_snapshot!(err, @r#"two types generate as "Delete" in namespace "ROOT": `facet_generate::reflection::tests::one::Delete` and `facet_generate::reflection::tests::two::Delete`. Rename one with `#[facet(rename = "...")]` or give it its own namespace with `#[facet(fg::namespace = "...")]`"#);
}

#[test]
fn duplicate_struct_and_enum_name_error() {
    mod one {
        use facet::Facet;

        #[derive(Facet)]
        pub struct Delete {
            pub key: String,
        }
    }
    mod two {
        use facet::Facet;

        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        pub enum Delete {
            ById(u32),
        }
    }

    #[derive(Facet)]
    struct Parent {
        a: two::Delete,
        b: one::Delete,
    }

    let err = reflect!(Parent).unwrap_err();

    insta::assert_snapshot!(err, @r#"two types generate as "Delete" in namespace "ROOT": `facet_generate::reflection::tests::two::Delete` and `facet_generate::reflection::tests::one::Delete`. Rename one with `#[facet(rename = "...")]` or give it its own namespace with `#[facet(fg::namespace = "...")]`"#);
}

#[test]
fn duplicate_names_registered_at_root_error() {
    mod one {
        use facet::Facet;

        #[derive(Facet)]
        pub struct Delete {
            pub key: String,
        }
    }
    mod two {
        use facet::Facet;

        #[derive(Facet)]
        pub struct Delete {
            pub id: u32,
        }
    }

    let err = RegistryBuilder::new()
        .add_type::<one::Delete>()
        .unwrap()
        .add_type::<two::Delete>()
        .unwrap_err();

    insta::assert_snapshot!(err, @r#"two types generate as "Delete" in namespace "ROOT": `facet_generate::reflection::tests::one::Delete` and `facet_generate::reflection::tests::two::Delete`. Rename one with `#[facet(rename = "...")]` or give it its own namespace with `#[facet(fg::namespace = "...")]`"#);
}

#[test]
fn duplicate_via_rename_error() {
    #[derive(Facet)]
    struct Foo {
        key: String,
    }

    #[derive(Facet)]
    #[facet(rename = "Foo")]
    struct Bar {
        id: u32,
    }

    #[derive(Facet)]
    struct Parent {
        a: Foo,
        b: Bar,
    }

    let err = reflect!(Parent).unwrap_err();

    insta::assert_snapshot!(err, @r#"two types generate as "Foo" in namespace "ROOT": `facet_generate::reflection::tests::Foo` and `facet_generate::reflection::tests::Bar`. Rename one with `#[facet(rename = "...")]` or give it its own namespace with `#[facet(fg::namespace = "...")]`"#);
}

#[test]
fn duplicate_via_type_tag_error() {
    #[derive(Facet)]
    struct Foo {
        key: String,
    }

    #[derive(Facet)]
    #[facet(type_tag = "Foo")]
    struct Bar {
        id: u32,
    }

    #[derive(Facet)]
    struct Parent {
        a: Foo,
        b: Bar,
    }

    let err = reflect!(Parent).unwrap_err();

    insta::assert_snapshot!(err, @r#"two types generate as "Foo" in namespace "ROOT": `facet_generate::reflection::tests::Foo` and `facet_generate::reflection::tests::Bar`. Rename one with `#[facet(rename = "...")]` or give it its own namespace with `#[facet(fg::namespace = "...")]`"#);
}

#[test]
fn rename_does_not_leak_to_same_named_type() {
    mod one {
        use facet::Facet;

        #[derive(Facet)]
        #[facet(rename = "DeleteA")]
        pub struct Delete {
            pub key: String,
        }
    }
    mod two {
        use facet::Facet;

        #[derive(Facet)]
        pub struct Delete {
            pub id: u32,
        }
    }

    #[derive(Facet)]
    struct Parent {
        a: one::Delete,
        b: two::Delete,
    }

    insta::assert_yaml_snapshot!(reflect!(Parent).unwrap(), @"
    ? namespace: ROOT
      name: Delete
    : STRUCT:
        - - id:
              - U32
              - []
        - []
    ? namespace: ROOT
      name: DeleteA
    : STRUCT:
        - - key:
              - STR
              - []
        - []
    ? namespace: ROOT
      name: Parent
    : STRUCT:
        - - a:
              - TYPENAME:
                  namespace: ROOT
                  name: DeleteA
              - []
          - b:
              - TYPENAME:
                  namespace: ROOT
                  name: Delete
              - []
        - []
    ");
}

#[test]
fn same_type_reached_twice_is_not_a_duplicate() {
    #[derive(Facet)]
    struct Child {
        value: String,
    }

    #[derive(Facet)]
    struct Parent {
        a: Child,
        b: Child,
        c: Option<Child>,
        d: Vec<Child>,
        e: Box<Child>,
    }

    insta::assert_yaml_snapshot!(reflect!(Parent).unwrap(), @"
    ? namespace: ROOT
      name: Child
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ? namespace: ROOT
      name: Parent
    : STRUCT:
        - - a:
              - TYPENAME:
                  namespace: ROOT
                  name: Child
              - []
          - b:
              - TYPENAME:
                  namespace: ROOT
                  name: Child
              - []
          - c:
              - OPTION:
                  TYPENAME:
                    namespace: ROOT
                    name: Child
              - []
          - d:
              - SEQ:
                  TYPENAME:
                    namespace: ROOT
                    name: Child
              - []
          - e:
              - TYPENAME:
                  namespace: ROOT
                  name: Child
              - []
        - []
    ");
}

#[test]
fn distinct_tuple_types_are_not_duplicates() {
    #[derive(Facet)]
    #[repr(u8)]
    #[allow(dead_code)]
    enum HasTuples {
        A((i32, u8)),
        B((String, bool)),
    }

    insta::assert_yaml_snapshot!(reflect!(HasTuples).unwrap(), @"
    ? namespace: ROOT
      name: HasTuples
    : ENUM:
        - 0:
            A:
              - NEWTYPE:
                  TUPLE:
                    - I32
                    - U8
              - []
          1:
            B:
              - NEWTYPE:
                  TUPLE:
                    - STR
                    - BOOL
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn generics_from_different_modules_with_same_name_error() {
    mod one {
        use facet::Facet;

        #[derive(Facet)]
        pub struct Foo<T> {
            pub field: T,
        }
    }
    mod two {
        use facet::Facet;

        #[derive(Facet)]
        pub struct Foo<U> {
            pub other: U,
        }
    }

    #[derive(Facet)]
    struct Parent {
        a: one::Foo<String>,
        b: two::Foo<u16>,
    }

    let err = reflect!(Parent).unwrap_err();

    insta::assert_snapshot!(err, @r#"two types generate as "Foo" in namespace "ROOT": `facet_generate::reflection::tests::one::Foo<String>` and `facet_generate::reflection::tests::two::Foo<u16>`. Rename one with `#[facet(rename = "...")]` or give it its own namespace with `#[facet(fg::namespace = "...")]`"#);
}

// ---------------------------------------------------------------------------
// format_of — the Format a field of a given type would receive
// ---------------------------------------------------------------------------

mod format_of {
    use facet::Facet;

    use crate as fg;
    use crate::reflection::{
        RegistryBuilder,
        format::{Format, Namespace, QualifiedTypeName},
    };

    #[derive(Facet)]
    #[facet(rename = "TheOtherName")]
    struct Renamed {
        field: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "other")]
    struct Namespaced {
        field: String,
    }

    #[derive(Facet)]
    struct Plain {
        field: String,
    }

    #[derive(Facet)]
    struct Holder {
        maybe: Option<Plain>,
    }

    #[test]
    fn renamed_struct_uses_the_new_name() {
        let builder = RegistryBuilder::new().add_type::<Renamed>().unwrap();

        assert_eq!(
            builder.format_of::<Renamed>().unwrap(),
            Format::TypeName(QualifiedTypeName::root("TheOtherName".to_string()))
        );
    }

    #[test]
    fn namespaced_struct_keeps_its_namespace() {
        let builder = RegistryBuilder::new().add_type::<Namespaced>().unwrap();

        assert_eq!(
            builder.format_of::<Namespaced>().unwrap(),
            Format::TypeName(QualifiedTypeName {
                namespace: Namespace::Named("other".to_string()),
                name: "Namespaced".to_string(),
            })
        );
    }

    #[test]
    fn unit_type_is_unit() {
        let builder = RegistryBuilder::new();

        assert_eq!(builder.format_of::<()>().unwrap(), Format::Unit);
    }

    #[test]
    fn option_of_a_struct_wraps_a_type_name() {
        let builder = RegistryBuilder::new().add_type::<Holder>().unwrap();

        assert_eq!(
            builder.format_of::<Option<Plain>>().unwrap(),
            Format::Option(Box::new(Format::TypeName(QualifiedTypeName::root(
                "Plain".to_string()
            ))))
        );
    }

    #[test]
    fn vec_of_u8_is_a_sequence_not_bytes() {
        // `#[facet(fg::bytes)]` is a property of a *field*, so a bare
        // `Vec<u8>` type is a sequence of bytes here.
        let builder = RegistryBuilder::new();

        assert_eq!(
            builder.format_of::<Vec<u8>>().unwrap(),
            Format::Seq(Box::new(Format::U8))
        );
    }

    #[test]
    fn a_type_that_was_never_added_is_named_from_its_own_attributes() {
        let builder = RegistryBuilder::new();

        assert_eq!(
            builder.format_of::<Namespaced>().unwrap(),
            Format::TypeName(QualifiedTypeName {
                namespace: Namespace::Named("other".to_string()),
                name: "Namespaced".to_string(),
            })
        );
    }
}

/// `#[facet(fg::bytes)]` on a field of a type that can't be bytes is an error, in each field
/// position (#305). The error names the container, the field and the field type.
mod bytes_misuse {
    use super::*;

    /// The message of the error that `add_type::<T>` returns.
    fn error_of<'a, T: Facet<'a>>() -> String {
        RegistryBuilder::new()
            .add_type::<T>()
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn on_a_named_field() {
        #[derive(Facet)]
        struct BytesBad {
            #[facet(fg::bytes)]
            n: u32,
        }

        insta::assert_snapshot!(error_of::<BytesBad>(), @"field `n` of `BytesBad` has `#[facet(fg::bytes)]`, but its type `u32` can't be bytes. The attribute applies to `Vec<u8>`, `&[u8]`, `[u8; N]`, `Bytes` and an `Option` of one of them. A transparent wrapper whose field has `fg::bytes` is bytes without the attribute. Remove the attribute or change the type of the field");
    }

    #[test]
    fn on_a_tuple_struct_field() {
        #[derive(Facet)]
        struct BytesBad(u8, #[facet(fg::bytes)] Vec<u16>);

        insta::assert_snapshot!(error_of::<BytesBad>(), @"field `1` of `BytesBad` has `#[facet(fg::bytes)]`, but its type `Vec<u16>` can't be bytes. The attribute applies to `Vec<u8>`, `&[u8]`, `[u8; N]`, `Bytes` and an `Option` of one of them. A transparent wrapper whose field has `fg::bytes` is bytes without the attribute. Remove the attribute or change the type of the field");
    }

    #[test]
    fn on_the_field_of_a_newtype_struct() {
        #[derive(Facet)]
        struct BytesBad(#[facet(fg::bytes)] String);

        insta::assert_snapshot!(error_of::<BytesBad>(), @"field `0` of `BytesBad` has `#[facet(fg::bytes)]`, but its type `String` can't be bytes. The attribute applies to `Vec<u8>`, `&[u8]`, `[u8; N]`, `Bytes` and an `Option` of one of them. A transparent wrapper whose field has `fg::bytes` is bytes without the attribute. Remove the attribute or change the type of the field");
    }

    #[test]
    fn on_a_struct_variant_field() {
        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        enum BytesBad {
            V {
                #[facet(fg::bytes)]
                n: Option<u32>,
            },
        }

        insta::assert_snapshot!(error_of::<BytesBad>(), @"field `n` of `BytesBad::V` has `#[facet(fg::bytes)]`, but its type `Option<u32>` can't be bytes. The attribute applies to `Vec<u8>`, `&[u8]`, `[u8; N]`, `Bytes` and an `Option` of one of them. A transparent wrapper whose field has `fg::bytes` is bytes without the attribute. Remove the attribute or change the type of the field");
    }

    #[test]
    fn on_a_tuple_variant_field() {
        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        enum BytesBad {
            V(u8, #[facet(fg::bytes)] u32),
        }

        insta::assert_snapshot!(error_of::<BytesBad>(), @"field `1` of `BytesBad::V` has `#[facet(fg::bytes)]`, but its type `u32` can't be bytes. The attribute applies to `Vec<u8>`, `&[u8]`, `[u8; N]`, `Bytes` and an `Option` of one of them. A transparent wrapper whose field has `fg::bytes` is bytes without the attribute. Remove the attribute or change the type of the field");
    }

    #[test]
    fn on_a_newtype_variant_payload() {
        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        enum BytesBad {
            V(#[facet(fg::bytes)] u32),
        }

        insta::assert_snapshot!(error_of::<BytesBad>(), @"field `0` of `BytesBad::V` has `#[facet(fg::bytes)]`, but its type `u32` can't be bytes. The attribute applies to `Vec<u8>`, `&[u8]`, `[u8; N]`, `Bytes` and an `Option` of one of them. A transparent wrapper whose field has `fg::bytes` is bytes without the attribute. Remove the attribute or change the type of the field");
    }

    /// The field of a transparent wrapper is read as bytes where a field holds the wrapper. If
    /// that field has the wrong type, the error names the wrapper and its field.
    #[test]
    fn on_the_field_of_a_transparent_wrapper() {
        #[derive(Facet)]
        #[facet(transparent)]
        struct Wrapper(#[facet(fg::bytes)] u32);

        #[derive(Facet)]
        struct Holder {
            wrapped: Wrapper,
        }

        insta::assert_snapshot!(error_of::<Holder>(), @"field `0` of `Wrapper` has `#[facet(fg::bytes)]`, but its type `u32` can't be bytes. The attribute applies to `Vec<u8>`, `&[u8]`, `[u8; N]`, `Bytes` and an `Option` of one of them. A transparent wrapper whose field has `fg::bytes` is bytes without the attribute. Remove the attribute or change the type of the field");
    }

    /// The attribute on a field whose type is a transparent wrapper is an error, also if the
    /// field of the wrapper has `fg::bytes`. Without the attribute, such a field is bytes.
    #[test]
    fn on_a_field_of_a_bytes_wrapper() {
        #[derive(Facet)]
        #[facet(transparent)]
        struct Wrapper(#[facet(fg::bytes)] Vec<u8>);

        #[derive(Facet)]
        struct Holder {
            #[facet(fg::bytes)]
            wrapped: Wrapper,
        }

        insta::assert_snapshot!(error_of::<Holder>(), @"field `wrapped` of `Holder` has `#[facet(fg::bytes)]`, but its type `Wrapper` can't be bytes. The attribute applies to `Vec<u8>`, `&[u8]`, `[u8; N]`, `Bytes` and an `Option` of one of them. A transparent wrapper whose field has `fg::bytes` is bytes without the attribute. Remove the attribute or change the type of the field");
    }

    /// Reflection does not read the attributes of a skipped field.
    #[test]
    fn on_a_skipped_field_is_not_read() {
        #[derive(Facet)]
        struct Holder {
            kept: u8,
            #[facet(skip, fg::bytes)]
            skipped: u32,
        }

        let registry = reflect!(Holder).unwrap();
        let ContainerFormat::Struct(fields, _) =
            &registry[&QualifiedTypeName::root("Holder".to_string())]
        else {
            panic!("not a struct");
        };
        let names: Vec<_> = fields.iter().map(|field| field.name.as_str()).collect();
        assert_eq!(names, ["kept"]);
    }
}

/// A transparent wrapper whose field has `#[facet(fg::bytes)]` is bytes wherever a type holds
/// it: directly, in an `Option`, a sequence, a map, a tuple or a `Box`, and through a chain of
/// wrappers (#341). If the field of the wrapper can't be bytes, each of these is an error.
mod bytes_through_wrappers {
    use std::collections::BTreeMap;

    use super::*;

    #[derive(Facet)]
    #[facet(transparent)]
    struct Wrapper(#[facet(fg::bytes)] Vec<u8>);

    #[derive(Facet)]
    #[facet(transparent)]
    struct Bad(#[facet(fg::bytes)] u32);

    /// The format of the field `name` of the struct `T`, which is in ROOT.
    fn field_of<'a, T: Facet<'a>>(name: &str) -> Format {
        let registry = RegistryBuilder::new()
            .add_type::<T>()
            .unwrap()
            .build()
            .unwrap();
        let ContainerFormat::Struct(fields, _) =
            &registry[&QualifiedTypeName::root(T::SHAPE.to_string())]
        else {
            panic!("not a struct");
        };
        fields
            .iter()
            .find(|field| field.name == name)
            .unwrap_or_else(|| panic!("no field `{name}`"))
            .value
            .clone()
    }

    /// The error that `add_type::<T>` returns.
    fn error_of<'a, T: Facet<'a>>() -> Error {
        RegistryBuilder::new().add_type::<T>().unwrap_err()
    }

    /// The error for the field `0` of `Bad`, which has `fg::bytes` on a `u32`.
    fn bad_field() -> Error {
        Error::InvalidBytesField {
            container: "Bad".to_string(),
            field: "0".to_string(),
            field_type: "u32".to_string(),
        }
    }

    fn option_of_bytes() -> Format {
        Format::Option(Box::new(Format::Bytes))
    }

    /// A field whose type is the wrapper is bytes.
    #[test]
    fn a_field_of_the_wrapper_is_bytes() {
        #[derive(Facet)]
        struct Holder {
            value: Wrapper,
        }

        assert_eq!(field_of::<Holder>("value"), Format::Bytes);
    }

    /// An `Option` of the wrapper is an `Option` of bytes.
    #[test]
    fn an_option_of_the_wrapper_is_an_option_of_bytes() {
        #[derive(Facet)]
        struct Holder {
            value: Option<Wrapper>,
        }

        assert_eq!(field_of::<Holder>("value"), option_of_bytes());
    }

    /// A sequence of the wrapper is a sequence of bytes.
    #[test]
    fn a_vec_of_the_wrapper_is_a_sequence_of_bytes() {
        #[derive(Facet)]
        struct Holder {
            value: Vec<Wrapper>,
        }

        assert_eq!(
            field_of::<Holder>("value"),
            Format::Seq(Box::new(Format::Bytes))
        );
    }

    /// The wrapper as the value of a map is bytes, in a `HashMap` and in a `BTreeMap`.
    #[test]
    fn the_wrapper_as_a_map_value_is_bytes() {
        #[derive(Facet)]
        struct Holder {
            hashed: HashMap<String, Wrapper>,
            sorted: BTreeMap<String, Wrapper>,
        }

        let expected = Format::Map {
            key: Box::new(Format::Str),
            value: Box::new(Format::Bytes),
        };
        assert_eq!(field_of::<Holder>("hashed"), expected);
        assert_eq!(field_of::<Holder>("sorted"), expected);
    }

    /// The wrapper as an element of a tuple is bytes.
    #[test]
    fn the_wrapper_in_a_tuple_is_bytes() {
        #[derive(Facet)]
        struct Holder {
            value: (u8, Wrapper),
        }

        assert_eq!(
            field_of::<Holder>("value"),
            Format::Tuple(vec![Format::U8, Format::Bytes])
        );
    }

    /// The wrapper in a `Box` is bytes.
    #[test]
    fn the_wrapper_in_a_box_is_bytes() {
        #[derive(Facet)]
        struct Holder {
            value: Box<Wrapper>,
        }

        assert_eq!(field_of::<Holder>("value"), Format::Bytes);
    }

    /// A chain of transparent wrappers is bytes if the innermost wrapper is bytes, directly and in
    /// an `Option`.
    #[test]
    fn a_chain_of_wrappers_is_bytes() {
        #[derive(Facet)]
        #[facet(transparent)]
        struct Outer(Wrapper);

        #[derive(Facet)]
        struct Holder {
            value: Outer,
            maybe: Option<Outer>,
        }

        assert_eq!(field_of::<Holder>("maybe"), option_of_bytes());
        assert_eq!(field_of::<Holder>("value"), Format::Bytes);
    }

    /// A wrapper whose field is an `Option` of bytes is an `Option` of bytes, directly and in a
    /// sequence.
    #[test]
    fn a_wrapper_of_an_option_of_bytes_is_an_option_of_bytes() {
        #[derive(Facet)]
        #[facet(transparent)]
        struct MaybeBytes(#[facet(fg::bytes)] Option<Vec<u8>>);

        #[derive(Facet)]
        struct Holder {
            value: MaybeBytes,
            many: Vec<MaybeBytes>,
        }

        assert_eq!(field_of::<Holder>("value"), option_of_bytes());
        assert_eq!(
            field_of::<Holder>("many"),
            Format::Seq(Box::new(option_of_bytes()))
        );
    }

    /// `format_of` gives bytes for an `Option` of the wrapper, as a field of that type has.
    #[test]
    fn format_of_an_option_of_the_wrapper_is_an_option_of_bytes() {
        let builder = RegistryBuilder::new();

        assert_eq!(
            builder.format_of::<Option<Wrapper>>().unwrap(),
            option_of_bytes()
        );
    }

    /// A field whose type is a wrapper that can't be bytes is an error.
    #[test]
    fn a_field_of_a_bad_wrapper_is_an_error() {
        #[derive(Facet)]
        struct Holder {
            value: Bad,
        }

        assert_eq!(error_of::<Holder>(), bad_field());
    }

    /// An `Option` of a wrapper that can't be bytes is an error.
    #[test]
    fn an_option_of_a_bad_wrapper_is_an_error() {
        #[derive(Facet)]
        struct Holder {
            value: Option<Bad>,
        }

        assert_eq!(error_of::<Holder>(), bad_field());
    }

    /// A wrapper that can't be bytes is an error when it is added itself, with no field that
    /// holds it.
    #[test]
    fn adding_a_bad_wrapper_is_an_error() {
        assert_eq!(error_of::<Bad>(), bad_field());
        assert_eq!(error_of::<Option<Bad>>(), bad_field());
    }

    /// A wrapper whose field has `fg::bytes` and `fg::namespace` is a namespace error, directly
    /// and in an `Option`. The namespace check comes first.
    #[test]
    fn a_namespace_on_the_field_of_a_bytes_wrapper_is_an_error() {
        #[derive(Facet)]
        #[facet(transparent)]
        struct Annotated(#[facet(fg::bytes, fg::namespace = "other")] Vec<u8>);

        #[derive(Facet)]
        struct Direct {
            value: Annotated,
        }

        #[derive(Facet)]
        struct Optional {
            value: Option<Annotated>,
        }

        let expected = Error::NamespaceOnTransparentField {
            wrapper: "Annotated".to_string(),
        };
        assert_eq!(error_of::<Optional>(), expected);
        assert_eq!(error_of::<Direct>(), expected);
    }

    /// The `fg::namespace` of a field is checked before the wrapper that the field holds. So a
    /// namespace that is not an identifier is the error, not the bytes field of the wrapper.
    #[test]
    fn the_namespace_of_a_field_is_checked_before_a_bad_wrapper() {
        #[derive(Facet)]
        struct Holder {
            #[facet(fg::namespace = "1bad")]
            value: Bad,
        }

        assert_eq!(
            error_of::<Holder>(),
            Error::InvalidNamespaceIdentifier {
                type_name: "Holder.value".to_string(),
                value: "1bad".to_string(),
            }
        );
    }
}

/// A field that is opaque (`#[facet(opaque)]` on the field or on its type) and not skipped is an
/// error, in each field position (#317). serde writes such a field, so the generated type can't
/// leave it out. A field that is opaque and skipped is left out.
mod opaque_field {
    use super::*;
    use crate::reflection::format::Doc;

    struct WithoutFacet;

    /// A type that is opaque to reflection through its own `#[facet(opaque)]`.
    #[derive(Facet)]
    #[facet(opaque)]
    #[allow(dead_code)]
    pub struct OpaqueType {
        pub value: u8,
    }

    /// The message of the error that `add_type::<T>` returns.
    fn error_of<'a, T: Facet<'a>>() -> String {
        RegistryBuilder::new()
            .add_type::<T>()
            .unwrap_err()
            .to_string()
    }

    /// The container `name` in ROOT, in the registry of `T`.
    fn root<'a, T: Facet<'a>>(name: &str) -> ContainerFormat {
        let mut registry = RegistryBuilder::new()
            .add_type::<T>()
            .unwrap()
            .build()
            .unwrap();
        registry
            .remove(&QualifiedTypeName::root(name.to_string()))
            .unwrap()
    }

    #[test]
    fn on_a_named_field_without_skip_is_an_error() {
        #[derive(Facet)]
        struct Holder {
            kept: u8,
            #[facet(opaque)]
            hidden: WithoutFacet,
        }

        insta::assert_snapshot!(error_of::<Holder>(), @"field `hidden` of `Holder` is opaque (`#[facet(opaque)]`) but not `#[facet(skip)]`. serde writes the field unless it has `#[serde(skip)]`, so the generated type can't leave it out. Mark the field `#[facet(skip, opaque)]` and `#[serde(skip)]` to leave it out on both sides. Or mark it `#[facet(opaque, proxy = T)]` to generate it as `T`, where `T` implements `Facet` and matches what serde writes. Or give it a type that is not opaque");
    }

    #[test]
    fn on_a_tuple_struct_field_without_skip_is_an_error() {
        #[derive(Facet)]
        struct Holder(u8, #[facet(opaque)] WithoutFacet);

        insta::assert_snapshot!(error_of::<Holder>(), @"field `1` of `Holder` is opaque (`#[facet(opaque)]`) but not `#[facet(skip)]`. serde writes the field unless it has `#[serde(skip)]`, so the generated type can't leave it out. Mark the field `#[facet(skip, opaque)]` and `#[serde(skip)]` to leave it out on both sides. Or mark it `#[facet(opaque, proxy = T)]` to generate it as `T`, where `T` implements `Facet` and matches what serde writes. Or give it a type that is not opaque");
    }

    #[test]
    fn on_a_struct_variant_field_without_skip_is_an_error() {
        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        enum Holder {
            V {
                kept: u8,
                #[facet(opaque)]
                hidden: WithoutFacet,
            },
        }

        insta::assert_snapshot!(error_of::<Holder>(), @"field `hidden` of `Holder::V` is opaque (`#[facet(opaque)]`) but not `#[facet(skip)]`. serde writes the field unless it has `#[serde(skip)]`, so the generated type can't leave it out. Mark the field `#[facet(skip, opaque)]` and `#[serde(skip)]` to leave it out on both sides. Or mark it `#[facet(opaque, proxy = T)]` to generate it as `T`, where `T` implements `Facet` and matches what serde writes. Or give it a type that is not opaque");
    }

    #[test]
    fn on_a_tuple_variant_field_without_skip_is_an_error() {
        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        enum Holder {
            V(u8, #[facet(opaque)] WithoutFacet),
        }

        insta::assert_snapshot!(error_of::<Holder>(), @"field `1` of `Holder::V` is opaque (`#[facet(opaque)]`) but not `#[facet(skip)]`. serde writes the field unless it has `#[serde(skip)]`, so the generated type can't leave it out. Mark the field `#[facet(skip, opaque)]` and `#[serde(skip)]` to leave it out on both sides. Or mark it `#[facet(opaque, proxy = T)]` to generate it as `T`, where `T` implements `Facet` and matches what serde writes. Or give it a type that is not opaque");
    }

    /// The case of #317: the variant became a unit variant, but serde writes the payload.
    #[test]
    fn on_a_newtype_variant_payload_without_skip_is_an_error() {
        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        enum Holder {
            Loaded(#[facet(opaque)] WithoutFacet),
            Done,
        }

        insta::assert_snapshot!(error_of::<Holder>(), @"field `0` of `Holder::Loaded` is opaque (`#[facet(opaque)]`) but not `#[facet(skip)]`. serde writes the field unless it has `#[serde(skip)]`, so the generated type can't leave it out. Mark the field `#[facet(skip, opaque)]` and `#[serde(skip)]` to leave it out on both sides. Or mark it `#[facet(opaque, proxy = T)]` to generate it as `T`, where `T` implements `Facet` and matches what serde writes. Or give it a type that is not opaque");
    }

    /// A field whose type has its own `#[facet(opaque)]` is opaque too, with no attribute on the
    /// field.
    #[test]
    fn of_an_opaque_type_without_skip_is_an_error() {
        #[derive(Facet)]
        struct Holder {
            hidden: OpaqueType,
        }

        insta::assert_snapshot!(error_of::<Holder>(), @"field `hidden` of `Holder` is opaque (`#[facet(opaque)]`) but not `#[facet(skip)]`. serde writes the field unless it has `#[serde(skip)]`, so the generated type can't leave it out. Mark the field `#[facet(skip, opaque)]` and `#[serde(skip)]` to leave it out on both sides. Or mark it `#[facet(opaque, proxy = T)]` to generate it as `T`, where `T` implements `Facet` and matches what serde writes. Or give it a type that is not opaque");
    }

    /// A field whose type holds an opaque type, at any depth, is opaque too. serde writes the
    /// field, so the rule is the same. Before, such a field gave a reference to a type that was
    /// never registered.
    #[test]
    fn that_holds_an_opaque_type_without_skip_is_an_error() {
        #[derive(Facet)]
        struct InOption {
            hidden: Option<OpaqueType>,
        }

        #[derive(Facet)]
        struct InVec(u8, Vec<OpaqueType>);

        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        enum InMap {
            V {
                hidden: HashMap<String, Box<OpaqueType>>,
            },
        }

        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        enum InTuple {
            V((u8, OpaqueType)),
        }

        insta::assert_snapshot!(error_of::<InOption>(), @"field `hidden` of `InOption` is opaque (`#[facet(opaque)]`) but not `#[facet(skip)]`. serde writes the field unless it has `#[serde(skip)]`, so the generated type can't leave it out. Mark the field `#[facet(skip, opaque)]` and `#[serde(skip)]` to leave it out on both sides. Or mark it `#[facet(opaque, proxy = T)]` to generate it as `T`, where `T` implements `Facet` and matches what serde writes. Or give it a type that is not opaque");
        insta::assert_snapshot!(error_of::<InVec>(), @"field `1` of `InVec` is opaque (`#[facet(opaque)]`) but not `#[facet(skip)]`. serde writes the field unless it has `#[serde(skip)]`, so the generated type can't leave it out. Mark the field `#[facet(skip, opaque)]` and `#[serde(skip)]` to leave it out on both sides. Or mark it `#[facet(opaque, proxy = T)]` to generate it as `T`, where `T` implements `Facet` and matches what serde writes. Or give it a type that is not opaque");
        insta::assert_snapshot!(error_of::<InMap>(), @"field `hidden` of `InMap::V` is opaque (`#[facet(opaque)]`) but not `#[facet(skip)]`. serde writes the field unless it has `#[serde(skip)]`, so the generated type can't leave it out. Mark the field `#[facet(skip, opaque)]` and `#[serde(skip)]` to leave it out on both sides. Or mark it `#[facet(opaque, proxy = T)]` to generate it as `T`, where `T` implements `Facet` and matches what serde writes. Or give it a type that is not opaque");
        insta::assert_snapshot!(error_of::<InTuple>(), @"field `0` of `InTuple::V` is opaque (`#[facet(opaque)]`) but not `#[facet(skip)]`. serde writes the field unless it has `#[serde(skip)]`, so the generated type can't leave it out. Mark the field `#[facet(skip, opaque)]` and `#[serde(skip)]` to leave it out on both sides. Or mark it `#[facet(opaque, proxy = T)]` to generate it as `T`, where `T` implements `Facet` and matches what serde writes. Or give it a type that is not opaque");
    }

    /// A transparent wrapper is replaced by the type it wraps. So a field that holds a wrapper
    /// with an opaque field is opaque.
    #[test]
    fn that_holds_a_transparent_wrapper_of_an_opaque_field_is_an_error() {
        #[derive(Facet)]
        #[facet(transparent)]
        struct Wrapper(#[facet(opaque)] WithoutFacet);

        #[derive(Facet)]
        struct Holder {
            wrapped: Wrapper,
        }

        insta::assert_snapshot!(error_of::<Holder>(), @"field `wrapped` of `Holder` is opaque (`#[facet(opaque)]`) but not `#[facet(skip)]`. serde writes the field unless it has `#[serde(skip)]`, so the generated type can't leave it out. Mark the field `#[facet(skip, opaque)]` and `#[serde(skip)]` to leave it out on both sides. Or mark it `#[facet(opaque, proxy = T)]` to generate it as `T`, where `T` implements `Facet` and matches what serde writes. Or give it a type that is not opaque");
    }

    /// The field of a newtype struct that holds an opaque type gives the error of #307, as an
    /// opaque field there does.
    #[test]
    fn that_holds_an_opaque_type_in_a_newtype_struct_is_the_newtype_error() {
        #[derive(Facet)]
        struct Op(Option<OpaqueType>);

        let err = RegistryBuilder::new().add_type::<Op>().unwrap_err();
        assert!(
            matches!(&err, Error::ReflectionError { type_name, .. } if type_name == "ROOT::Op"),
            "{err}"
        );
    }

    /// `format_of` an opaque type is an error, because the type has no format.
    #[test]
    fn format_of_an_opaque_type_is_an_error() {
        let builder = RegistryBuilder::new();

        insta::assert_snapshot!(builder.format_of::<Option<OpaqueType>>().unwrap_err(), @"problem reflecting type 'OpaqueType': the type is opaque (`#[facet(opaque)]`), so it has no format");
    }

    #[test]
    fn on_a_named_field_with_skip_is_left_out() {
        #[derive(Facet)]
        struct Holder {
            kept: u8,
            #[facet(skip, opaque)]
            hidden: WithoutFacet,
            #[facet(skip)]
            hidden_type: OpaqueType,
        }

        let ContainerFormat::Struct(fields, _) = root::<Holder>("Holder") else {
            panic!("not a struct");
        };
        let names: Vec<_> = fields.iter().map(|field| field.name.as_str()).collect();
        assert_eq!(names, ["kept"]);
    }

    #[test]
    fn on_a_tuple_struct_field_with_skip_is_left_out() {
        #[derive(Facet)]
        struct Holder(u8, #[facet(skip, opaque)] WithoutFacet);

        assert_eq!(
            root::<Holder>("Holder"),
            ContainerFormat::TupleStruct(vec![Format::U8], Doc::default()),
        );
    }

    #[test]
    fn on_variant_fields_with_skip_are_left_out() {
        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        enum Holder {
            Struct {
                kept: u8,
                #[facet(skip, opaque)]
                hidden: WithoutFacet,
            },
            Tuple(u8, #[facet(skip, opaque)] WithoutFacet),
            NewType(#[facet(skip, opaque)] WithoutFacet),
        }

        let ContainerFormat::Enum(EnumFormat { variants, .. }) = root::<Holder>("Holder") else {
            panic!("not an enum");
        };
        let VariantFormat::Struct(fields) = &variants[&0].value else {
            panic!("not a struct variant");
        };
        let names: Vec<_> = fields.iter().map(|field| field.name.as_str()).collect();
        assert_eq!(names, ["kept"]);
        assert_eq!(variants[&1].value, VariantFormat::Tuple(vec![Format::U8]));
        // serde writes a newtype variant with a skipped payload as a unit variant.
        assert_eq!(variants[&2].value, VariantFormat::Unit);
    }

    /// `skip` has no effect on the one field of a newtype struct, because serde writes that
    /// field. So an opaque field there is an error with `skip` too, with the error of #307.
    #[test]
    fn on_the_field_of_a_newtype_struct_with_skip_is_still_an_error() {
        #[derive(Facet)]
        struct Op(#[facet(skip, opaque)] WithoutFacet);

        let err = RegistryBuilder::new().add_type::<Op>().unwrap_err();
        assert!(matches!(err, Error::ReflectionError { .. }), "{err}");
    }

    /// Reflection does not read a skipped variant, so an opaque field in it needs no `skip` of
    /// its own. Crux has this form, for example `#[facet(skip)] Set(#[facet(opaque)] ...)`.
    #[test]
    fn in_a_skipped_variant_is_not_read() {
        #[derive(Facet)]
        #[repr(C)]
        #[allow(dead_code)]
        enum Event {
            Get,
            #[facet(skip)]
            Set(#[facet(opaque)] WithoutFacet),
            #[facet(skip)]
            Http {
                #[facet(opaque)]
                headers: WithoutFacet,
            },
            #[facet(skip)]
            Pair(u8, #[facet(opaque)] OpaqueType),
        }

        let ContainerFormat::Enum(EnumFormat { variants, .. }) = root::<Event>("Event") else {
            panic!("not an enum");
        };
        assert_eq!(variants.keys().copied().collect::<Vec<_>>(), [0]);
        assert_eq!(variants[&0].value, VariantFormat::Unit);
    }
}
