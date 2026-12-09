package com.example

data class ExplicitlyNamedStruct(
    val aField: String,
    val anotherField: UInt,
)

sealed interface SomeEnum {
    data object A: SomeEnum

    data class B(
        val field1: String,
    ) : SomeEnum

    data class C(
        val field1: UInt,
        val field2: Float,
    ) : SomeEnum

    data class D(
        val field3: Boolean? = null,
    ) : SomeEnum

    data class E(
        val value: com.example.ExplicitlyNamedStruct,
    ) : SomeEnum
}
