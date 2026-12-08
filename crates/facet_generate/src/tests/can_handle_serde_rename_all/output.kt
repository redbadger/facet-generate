package com.example

/** This is a Person struct with camelCase rename */
data class Person(
    val firstName: String,
    val lastName: String,
    val age: UByte,
    val extraSpecialField1: Int,
    val extraSpecialField2: List<String>? = null,
)

/** This is a Person2 struct with `SCREAMING_SNAKE_CASE` rename */
data class Person2(
    val firstName: String,
    val lastName: String,
    val age: UByte,
)
