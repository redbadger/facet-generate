package com.example

sealed interface AdvancedEnum {
    data object unitVariant: AdvancedEnum

    data class A(
        val field1: String,
    ) : AdvancedEnum

    data class otherAnonymousStruct(
        val field1: UInt,
        val field2: Float,
    ) : AdvancedEnum

    data class B(
        val field3: Boolean? = null,
    ) : AdvancedEnum
}
