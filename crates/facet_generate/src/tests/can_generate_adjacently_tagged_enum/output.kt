package com.example

/** Enum comment */
sealed interface AdvancedColors {
    data object Unit: AdvancedColors

    /** This is a case comment */
    data class Str(
        val value: String,
    ) : AdvancedColors

    data class Number(
        val value: Int,
    ) : AdvancedColors

    data class UnsignedNumber(
        val value: UInt,
    ) : AdvancedColors

    data class NumberArray(
        val value: List<Int>,
    ) : AdvancedColors

    data class TestWithAnonymousStruct(
        val a: UInt,
        val b: UInt,
    ) : AdvancedColors

    /** Comment on the last element */
    data class TestWithExplicitlyNamedStruct(
        val value: com.example.ExplicitlyNamedStruct,
    ) : AdvancedColors
}

sealed interface AdvancedColors2 {
    /** This is a case comment */
    data class str(
        val value: String,
    ) : AdvancedColors2

    data class number(
        val value: Int,
    ) : AdvancedColors2

    data class number_array(
        val value: List<Int>,
    ) : AdvancedColors2

    /** Comment on the last element */
    data class really_cool_type(
        val value: com.example.ExplicitlyNamedStruct,
    ) : AdvancedColors2
}

/** Struct comment */
data class ExplicitlyNamedStruct(
    /** Field comment */
    val a: UInt,
    val b: UInt,
)
