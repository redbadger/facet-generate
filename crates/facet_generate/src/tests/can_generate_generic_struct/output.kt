package com.example

sealed interface EnumUsingGenericStruct {
    data class VariantA(
        val value: com.example.GenericStruct,
    ) : EnumUsingGenericStruct

    data class VariantB(
        val value: com.example.GenericStructUsingGenericStruct,
    ) : EnumUsingGenericStruct
}

data class GenericStruct(
    val fieldA: String,
    val fieldB: List<Float>,
)

data class GenericStructUsingGenericStruct(
    val structField: com.example.GenericStruct,
    val secondStructField: List<Float>,
)
