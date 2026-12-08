package com.example

/** This enum has a variant associated with unit data */
sealed interface EnumHasVoidType {
    data class hasAUnit(
        val value: Unit,
    ) : EnumHasVoidType
}

/** This struct has a unit field */
data class StructHasVoidType(
    val thisIsAUnit: Unit,
)
