package com.example

data object OtherType

/** This is a comment. */
data class PersonTwo(
    val name: String,
    val age: UByte,
    val extraSpecialFieldOne: Int,
    val extraSpecialFieldTwo: List<String>? = null,
    val nonStandardDataType: com.example.OtherType,
    val nonStandardDataTypeInArray: List<com.example.OtherType>? = null,
)
