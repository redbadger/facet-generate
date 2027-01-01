package com.example

data object CustomType

data class Types(
    val s: String,
    val staticS: String,
    val int8: Byte,
    val float: Float,
    val double: Double,
    val array: List<String>,
    val fixedLengthArray: List<String>,
    val dictionary: Map<String, Int>,
    val optionalDictionary: Map<String, Int>? = null,
    val customType: com.example.CustomType,
)
