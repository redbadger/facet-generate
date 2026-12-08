package com.example

sealed interface MoreOptions {
    data class news(
        val value: Boolean,
    ) : MoreOptions

    data class exactly(
        val config: String,
    ) : MoreOptions

    data class built(
        val top: com.example.MoreOptions,
    ) : MoreOptions
}

sealed interface Options {
    data class red(
        val value: Boolean,
    ) : Options

    data class banana(
        val value: String,
    ) : Options

    data class vermont(
        val value: com.example.Options,
    ) : Options
}
