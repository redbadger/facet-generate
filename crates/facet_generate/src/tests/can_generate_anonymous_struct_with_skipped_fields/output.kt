package com.example

sealed interface SomeEnum {
    data class AnonymousStruct(
        val all: Boolean,
    ) : SomeEnum
}
