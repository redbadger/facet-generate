package com.example

sealed interface Test {
    data object AnonymousEmptyStruct: Test

    data object NoStruct: Test
}
