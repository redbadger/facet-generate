package com.example

sealed interface AdvancedColors {
    data class str(
        val value: String,
    ) : AdvancedColors

    data class number(
        val value: Int,
    ) : AdvancedColors

    data class number_array(
        val value: List<Int>,
    ) : AdvancedColors

    data class reallyCoolType(
        val value: com.example.ItemDetailsFieldValue,
    ) : AdvancedColors
}

data object ItemDetailsFieldValue
