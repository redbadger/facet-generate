package com.example

sealed interface SomeEnum {
    data object A: SomeEnum

    data class C(
        val value: Int,
    ) : SomeEnum
}
