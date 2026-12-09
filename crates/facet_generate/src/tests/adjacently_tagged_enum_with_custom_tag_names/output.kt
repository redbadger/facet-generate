package com.example

sealed interface AdvancedColors {
    data class Str(
        val value: String,
    ) : AdvancedColors

    data class Number(
        val value: Int,
    ) : AdvancedColors

    data class NumberArray(
        val value: List<Int>,
    ) : AdvancedColors

    data class ReallyCoolType(
        val value: com.example.ItemDetailsFieldValue,
    ) : AdvancedColors

    data class ArrayReallyCoolType(
        val value: List<com.example.ItemDetailsFieldValue>,
    ) : AdvancedColors

    data class DictionaryReallyCoolType(
        val value: Map<String, com.example.ItemDetailsFieldValue>,
    ) : AdvancedColors
}

data class ItemDetailsFieldValue(
    val hello: String,
)
