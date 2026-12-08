package com.example

/** Enum keeping track of who autofilled a field */
sealed interface AutofilledBy {
    /** This field was autofilled by us */
    data class Us(
        /** The UUID for the fill */
        val uuid: String,
    ) : AutofilledBy

    /** Something else autofilled this field */
    data class SomethingElse(
        /** The UUID for the fill */
        val uuid: String,
        /** Some other thing */
        val thing: Int,
    ) : AutofilledBy
}

/** This is a comment (yareek sameek wuz here) */
sealed interface EnumWithManyVariants {
    data object UnitVariant: EnumWithManyVariants

    data class TupleVariantString(
        val value: String,
    ) : EnumWithManyVariants

    data class AnonVariant(
        val uuid: String,
    ) : EnumWithManyVariants

    data class TupleVariantInt(
        val value: Int,
    ) : EnumWithManyVariants

    data object AnotherUnitVariant: EnumWithManyVariants

    data class AnotherAnonVariant(
        val uuid: String,
        val thing: Int,
    ) : EnumWithManyVariants
}
