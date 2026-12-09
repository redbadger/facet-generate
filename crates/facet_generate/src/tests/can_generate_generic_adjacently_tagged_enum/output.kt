package com.example

sealed interface GenericEnum {
    data class VariantA(
        val value: String,
    ) : GenericEnum

    data class VariantB(
        val value: Short,
    ) : GenericEnum
}

sealed interface GenericEnumUsingGenericEnum {
    data class VariantC(
        val value: com.example.GenericEnum,
    ) : GenericEnumUsingGenericEnum

    data class VariantD(
        val value: Map<String, String>,
    ) : GenericEnumUsingGenericEnum
}

sealed interface GenericEnumsUsingStructVariants {
    data class VariantF(
        val action: String,
    ) : GenericEnumsUsingStructVariants

    data class VariantG(
        val action: String,
        val response: UInt,
    ) : GenericEnumsUsingStructVariants

    data class VariantH(
        val nonGeneric: Int,
    ) : GenericEnumsUsingStructVariants

    data class VariantI(
        val vec: List<String>,
        val action: com.example.MyType,
    ) : GenericEnumsUsingStructVariants
}

data class MyType(
    val field1: String,
    val field2: UInt,
)

data class StructUsingGenericEnum(
    val enumField: com.example.GenericEnum,
    val enumUsingEnum: com.example.GenericEnumUsingGenericEnum,
    val structVariants: com.example.GenericEnumsUsingStructVariants,
)
