package com.example

sealed interface AnonymousStructWithRename {
    data class list(
        val list: List<String>,
    ) : AnonymousStructWithRename

    data class longFieldNames(
        val someLongFieldName: String,
        val and: Boolean,
        val butOneMore: List<String>,
    ) : AnonymousStructWithRename

    data class kebabCase(
        val anotherList: List<String>,
        val camelCaseStringField: String,
        val somethingElse: Boolean,
    ) : AnonymousStructWithRename
}
