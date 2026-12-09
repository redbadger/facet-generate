package com.example

data class Bar(
    val value: String,
)

data class Foo(
    val bar: com.example.Bar,
)
