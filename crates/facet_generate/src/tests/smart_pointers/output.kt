package com.example

/** This is a comment. */
sealed interface BoxyColors {
    data object Red: BoxyColors

    data object Blue: BoxyColors

    data class Green(
        val value: String,
    ) : BoxyColors
}

/** This is a comment. */
data class CowyColors(
    val lifetime: String,
)
