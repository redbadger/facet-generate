package com.example

data class FooBar(
    val foo: UInt? = null,
    val bar: com.example.OptionalU16,
)

data class OptionalU16(
    val value: UShort? = null,
)
