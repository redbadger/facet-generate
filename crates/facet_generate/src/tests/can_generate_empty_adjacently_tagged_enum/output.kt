package com.example

data object NamedEmptyStruct

sealed interface Test {
    data class NamedEmptyStruct(
        val value: com.example.NamedEmptyStruct,
    ) : Test

    data object AnonymousEmptyStruct: Test

    data object NoStruct: Test
}
