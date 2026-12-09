package com.example

/** This is a comment. */
data class ArcyColors(
    val blue: String,
    val green: List<String>,
)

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

/** This is a comment. */
data class RcyColors(
    val blue: List<String>,
    val green: String,
)
