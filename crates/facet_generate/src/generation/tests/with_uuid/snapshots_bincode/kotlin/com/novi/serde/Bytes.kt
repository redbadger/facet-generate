// Copyright (c) Zefchain Labs, Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0

package com.novi.serde

/**
 * A wrapper around a `ByteArray` that compares by content.
 *
 * A `ByteArray` compares by reference. This class compares the bytes that it
 * holds, as Rust compares a `Vec<u8>`. Two `Bytes` with the same content are
 * equal and have the same hash code. So a data class, a set or a map key that
 * holds `Bytes` compares the bytes.
 *
 * Do not change the `ByteArray` after you use it in a set or as a map key.
 * The hash code then changes, and the set or map does not find it.
 */
class Bytes(val content: ByteArray) {
    override fun equals(other: Any?): Boolean =
        this === other || (other is Bytes && content.contentEquals(other.content))

    override fun hashCode(): Int = content.contentHashCode()

    override fun toString(): String = content.contentToString()

    companion object {
        fun empty(): Bytes = Bytes(ByteArray(0))

        fun valueOf(content: ByteArray): Bytes = Bytes(content)
    }
}

/**
 * Compares the content of two `Bytes`. This is the same as `==`.
 */
fun Bytes.contentEquals(other: Bytes): Boolean =
    this.content.contentEquals(other.content)

/**
 * Gives the hash code of the content. This is the same as `hashCode()`.
 */
fun Bytes.contentHashCode(): Int =
    content.contentHashCode()
