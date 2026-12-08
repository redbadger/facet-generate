package com.example

sealed interface SomeEnum {
    data class A(
        val field1: String,
    ) : SomeEnum

    data class B(
        val field1: UInt,
        val field2: Float,
    ) : SomeEnum

    data class C(
        val field3: Boolean? = null,
    ) : SomeEnum

    data class D(
        val value: UInt,
    ) : SomeEnum

    data class E(
        val value: com.example.SomeNamedStruct,
    ) : SomeEnum

    data class F(
        val value: com.example.SomeNamedStruct? = null,
    ) : SomeEnum
}

data class SomeNamedStruct(
    val aField: String,
    val anotherField: UInt,
)

sealed interface SomeResult {
    data class Ok(
        val value: UInt,
    ) : SomeResult

    data class Error(
        val value: String,
    ) : SomeResult
}
