package com.example

sealed interface AdjacentlyTaggedEnum {
    data class Some_Variant(
        val variantField: Boolean,
    ) : AdjacentlyTaggedEnum
}

sealed interface ExternallyTaggedEnum {
    data class Some_Variant(
        val variantField: Boolean,
    ) : ExternallyTaggedEnum
}

sealed interface InternallyTaggedEnum {
    data class Some_Variant(
        val variantField: Boolean,
    ) : InternallyTaggedEnum
}
