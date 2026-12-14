#![cfg(feature = "kotlin")]
//! Runtime tests for Kotlin bincode and JSON serialization.
//!
//! These tests generate Kotlin code, serialize data in Rust with bincode or
//! `serde_json`, then compile and run the generated Kotlin code to
//! deserialize, verify field values, and re-serialize — checking that the
//! bytes (for JSON, the values) round-trip correctly.
//!
//! # Toolchain requirement
//!
//! `kotlinc` and `java` must be on `PATH`. The test compiles all generated
//! `.kt` sources (including the serde runtime) into a single JAR with
//! `kotlinc -include-runtime`, then runs the JVM entry-point with
//! `java -classpath`.
//!
//! The JSON test builds with `gradle` instead, since the generated code needs
//! kotlinx.serialization's compiler plugin and runtime.
//!
//! Unlike the compilation-only test in `kotlin_generation.rs`, this test
//! actually *executes* the generated serialization logic and verifies the
//! bytes produced by the Kotlin code match what Rust's `bincode` produces
//! for the same value.
#![allow(
    clippy::use_self,
    reason = "A fixture names its own type, as user code does."
)]

use std::{
    fmt::Write as _,
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    process::Command,
};

use facet_generate::generation::{bincode::BincodePlugin, json::JsonPlugin, kotlin};
use tempfile::tempdir;

pub mod common;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Collect all `.kt` files under `dir`, recursively.
fn collect_kt_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(collect_kt_files(&path));
            } else if path.extension().is_some_and(|e| e == "kt") {
                out.push(path);
            }
        }
    }
    out
}

/// Format a `&[u8]` as a Kotlin `byteArrayOf(…)` literal.
///
/// Kotlin `Byte` is signed, so values > 127 must be cast to their signed
/// equivalents (e.g. 255u8 → -1i8).
fn quote_bytes_kotlin(bytes: &[u8]) -> String {
    let elems: Vec<String> = bytes.iter().map(|&b| b.cast_signed().to_string()).collect();
    format!("byteArrayOf({})", elems.join(", "))
}

/// Whether `kotlinc` is on `PATH`, so that a test can skip gracefully when it
/// is not (e.g. Windows CI runners that have Gradle but not the standalone
/// kotlinc compiler).
fn kotlinc_available() -> bool {
    match Command::new("kotlinc").arg("-version").output() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            eprintln!("kotlinc not found on PATH — skipping runtime test");
            false
        }
        Err(e) => panic!("failed to probe kotlinc: {e}"),
        Ok(_) => true,
    }
}

/// Compile every `.kt` file under `dir` (generated types, serde runtime and
/// a top-level `Main.kt`) into a single self-contained JAR, and run it.
fn compile_and_run(dir: &Path) {
    let jar_path = dir.join("test.jar");
    let kt_files = collect_kt_files(dir);

    let status = Command::new("kotlinc")
        .args(&kt_files)
        .arg("-include-runtime")
        .arg("-d")
        .arg(&jar_path)
        .current_dir(dir)
        .status()
        .unwrap();
    assert!(status.success(), "kotlinc compilation failed");

    // `Main.kt` in the default package compiles to the JVM class `MainKt`.
    let status = Command::new("java")
        .arg("-classpath")
        .arg(&jar_path)
        .arg("MainKt")
        .current_dir(dir)
        .status()
        .unwrap();
    assert!(status.success(), "round-trip test failed");
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn test_kotlin_bincode_runtime_on_uuid_data() {
    if !kotlinc_available() {
        return;
    }

    let registry = common::get_uuid_registry();
    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    // Generate the Kotlin source + serde/bincode runtime files.
    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();

    let reference = common::get_uuid_reference_bytes();
    let id_str = common::UUID_ID.to_string();
    let parent_id_str = common::UUID_PARENT_ID.to_string();

    // Write a top-level Main.kt (default package → JVM class `MainKt`).
    let main_path = dir.join("Main.kt");
    let mut main_file = fs::File::create(&main_path).unwrap();
    writeln!(
        main_file,
        r#"import com.example.testing.UuidData
import java.util.UUID

fun main() {{
    val input = {bytes}
    val value = UuidData.bincodeDeserialize(input)

    check(value.id == UUID.fromString("{id}")) {{
        "id mismatch: ${{value.id}}"
    }}
    check(value.parentId == UUID.fromString("{parent_id}")) {{
        "parentId mismatch: ${{value.parentId}}"
    }}

    val output = value.bincodeSerialize()
    check(input.contentEquals(output)) {{
        "roundtrip failed:\n  input  = ${{input.toList()}}\n  output = ${{output.toList()}}"
    }}

    println("UUID roundtrip: PASSED")
}}
"#,
        bytes = quote_bytes_kotlin(&reference),
        id = id_str,
        parent_id = parent_id_str,
    )
    .unwrap();

    compile_and_run(&dir);
}

/// Round-trips values across a namespaced module and the root one: the ROOT
/// `App` holds a `kv::Entry`, which holds ROOT types (a struct, unit and data
/// enums, and an enum sharing its name with a `kv` struct). Each module names
/// the other's types from the root package (`com.example.testing.Shared`,
/// `com.example.testing.kv.Entry`).
#[test]
fn test_kotlin_bincode_runtime_across_root_and_namespace() {
    use common::across_namespaces::to_root::{App, Level, Outcome, Presence, Shared, kv};

    if !kotlinc_available() {
        return;
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(BincodePlugin)
        .generate(&common::across_namespaces::to_root::get_registry())
        .unwrap();

    let entry = kv::Entry {
        shared: Shared { id: 7 },
        level: Level::High,
        outcome: Outcome::Score(42),
        status: Presence::Offline,
        local: kv::Presence { since: 9 },
    };
    let entry_bytes = bincode::serialize(&entry).unwrap();
    let app_bytes = bincode::serialize(&App {
        entry,
        shared: Shared { id: 3 },
    })
    .unwrap();

    fs::write(
        dir.join("Main.kt"),
        format!(
            r#"import com.example.testing.App
import com.example.testing.Level
import com.example.testing.Outcome
import com.example.testing.Presence
import com.example.testing.Shared
import com.example.testing.kv.Entry

fun main() {{
    val expected = Entry(
        Shared(7u),
        Level.HIGH,
        Outcome.Score(42u),
        Presence.OFFLINE,
        com.example.testing.kv.Presence(9UL),
    )

    // kv -> ROOT: a namespaced type deserializing ROOT types
    val entryBytes = {entry_bytes}
    val entry = Entry.bincodeDeserialize(entryBytes)
    check(entry == expected) {{ "entry mismatch: $entry" }}
    check(entryBytes.contentEquals(entry.bincodeSerialize())) {{ "entry did not roundtrip" }}

    // ROOT -> kv -> ROOT
    val appBytes = {app_bytes}
    val app = App.bincodeDeserialize(appBytes)
    check(app == App(expected, Shared(3u))) {{ "app mismatch: $app" }}
    check(appBytes.contentEquals(app.bincodeSerialize())) {{ "app did not roundtrip" }}

    println("Root and namespace roundtrip: PASSED")
}}
"#,
            entry_bytes = quote_bytes_kotlin(&entry_bytes),
            app_bytes = quote_bytes_kotlin(&app_bytes),
        ),
    )
    .unwrap();

    compile_and_run(&dir);
}

/// Types whose bincode the Kotlin runtime once could not write (#127):
/// 128-bit integers, declared as `BigInteger`; `char`s, declared as `String`
/// so that one outside the BMP fits; and fixed-size arrays, which bincode
/// writes with no length prefix. Sequences and maps of `()` are here too.
#[allow(clippy::zero_sized_map_values)]
mod bincode_fixture {
    use std::collections::BTreeMap;

    use facet::Facet;
    use serde::Serialize;

    #[derive(Facet, Serialize)]
    pub struct BincodeData {
        pub u128_max: u128,
        pub u128_zero: u128,
        pub i128_min: i128,
        pub i128_max: i128,
        pub i128_zero: i128,
        pub i128_minus_one: i128,
        pub by_big: BTreeMap<u128, i128>,
        pub maybe_big: Option<i128>,
        pub ascii: char,
        pub two_bytes: char,
        pub three_bytes: char,
        pub four_bytes: char,
        pub chars: Vec<char>,
        pub maybe_char: Option<char>,
        pub units: Vec<()>,
        pub unit_values: BTreeMap<String, ()>,
        pub array: [u16; 3],
        pub nested_array: [[u8; 2]; 2],
        pub letter: Letter,
    }

    /// Nothing but a `char`, so that bytes that do not encode one are
    /// rejected by the `char` and not by what follows it.
    #[derive(Facet, Serialize)]
    pub struct Letter(pub char);

    /// The value the Kotlin side also builds, field for field.
    pub fn sample() -> BincodeData {
        BincodeData {
            u128_max: u128::MAX,
            u128_zero: 0,
            i128_min: i128::MIN,
            i128_max: i128::MAX,
            i128_zero: 0,
            i128_minus_one: -1,
            by_big: BTreeMap::from([(0, -1), (u128::MAX, i128::MIN)]),
            maybe_big: Some(i128::MAX),
            ascii: 'a',
            two_bytes: 'é',
            three_bytes: '€',
            four_bytes: '🦀',
            chars: vec!['z', 'ß', '✓', '😀'],
            maybe_char: Some('🦀'),
            units: vec![(), (), ()],
            unit_values: BTreeMap::from([("a".to_string(), ()), ("b".to_string(), ())]),
            array: [1, 2, u16::MAX],
            nested_array: [[1, 2], [3, u8::MAX]],
            letter: Letter('Ω'),
        }
    }

    /// The same value in Kotlin, as the generated types spell it.
    pub const KOTLIN_SAMPLE: &str = r#"
val u128Max = BigInteger("340282366920938463463374607431768211455")
val i128Min = BigInteger("-170141183460469231731687303715884105728")
val i128Max = BigInteger("170141183460469231731687303715884105727")

val sample = BincodeData(
    u128Max = u128Max,
    u128Zero = BigInteger.ZERO,
    i128Min = i128Min,
    i128Max = i128Max,
    i128Zero = BigInteger.ZERO,
    i128MinusOne = BigInteger.ONE.negate(),
    byBig = mapOf(BigInteger.ZERO to BigInteger.ONE.negate(), u128Max to i128Min),
    maybeBig = i128Max,
    ascii = "a",
    twoBytes = "é",
    threeBytes = "€",
    fourBytes = "🦀",
    chars = listOf("z", "ß", "✓", "😀"),
    maybeChar = "🦀",
    units = listOf(Unit, Unit, Unit),
    unitValues = mapOf("a" to Unit, "b" to Unit),
    array = listOf(1u, 2u, UShort.MAX_VALUE),
    nestedArray = listOf(listOf(1u, 2u), listOf(3u, UByte.MAX_VALUE)),
    letter = Letter("Ω"),
)
"#;
}

/// Round-trips 128-bit integers at their extremes, `char`s of one to four
/// UTF-8 bytes, fixed-size arrays and sequences and maps of `()` between
/// Rust's `bincode` and the generated Kotlin: Kotlin decodes Rust's bytes
/// into the value it builds itself and encodes both back into those bytes.
/// Values bincode cannot represent are rejected both ways (#127).
#[test]
fn test_kotlin_bincode_runtime_on_big_integers_chars_and_units() {
    use bincode_fixture::{BincodeData, KOTLIN_SAMPLE, sample};

    if !kotlinc_available() {
        return;
    }

    // Rust's `bincode` writes a `char` as its UTF-8 bytes, with no length.
    assert_eq!(bincode::serialize(&'a').unwrap(), b"a");
    assert_eq!(bincode::serialize(&'🦀').unwrap(), "🦀".as_bytes());

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(BincodePlugin)
        .generate(&facet_generate::reflect!(BincodeData).unwrap())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    fs::write(
        dir.join("Main.kt"),
        format!(
            r#"import com.example.testing.BincodeData
import com.example.testing.Letter
import com.novi.serde.DeserializationError
import com.novi.serde.SerializationError
import java.math.BigInteger
{KOTLIN_SAMPLE}
fun main() {{
    val input = {bytes}
    val value = BincodeData.bincodeDeserialize(input)
    check(value == sample) {{ "decoded mismatch:\n  $value\n  $sample" }}

    for (output in listOf(value.bincodeSerialize(), sample.bincodeSerialize())) {{
        check(input.contentEquals(output)) {{
            "roundtrip failed:\n  input  = ${{input.toList()}}\n  output = ${{output.toList()}}"
        }}
    }}

    // A `BigInteger` out of range of the Rust integer is not serialized.
    val two = BigInteger.valueOf(2)
    for (bad in listOf(
        sample.copy(u128Max = u128Max + BigInteger.ONE),
        sample.copy(u128Zero = BigInteger.ONE.negate()),
        sample.copy(i128Min = i128Min - BigInteger.ONE),
        sample.copy(i128Max = i128Max + BigInteger.ONE),
        sample.copy(maybeBig = two.pow(200)),
    )) {{
        val error = runCatching {{ bad.bincodeSerialize() }}.exceptionOrNull()
        check(error is SerializationError) {{ "serialized an out-of-range integer: $error" }}
    }}
    // Nor is a `String` that is not exactly one Unicode scalar value: none,
    // two, a letter and a combining accent, or lone or reversed surrogates.
    for (bad in listOf("", "ab", "🦀🦀", "e" + 0x301.toChar(), "\uD83E", "\uDD80", "\uD83Ea", "\uDD80\uD83E")) {{
        val error = runCatching {{ Letter(bad).bincodeSerialize() }}.exceptionOrNull()
        check(error is SerializationError) {{ "serialized a bad char ${{bad.toList()}}: $error" }}
    }}

    // Nor are bytes that are not the UTF-8 encoding of one: a continuation
    // byte first, a byte UTF-8 never uses, a lead byte followed by something
    // other than a continuation or by too few of them, overlong encodings, a
    // surrogate, and a code point past U+10FFFF.
    for (bad in listOf(
        byteArrayOf(0x80.toByte()),
        byteArrayOf(0xff.toByte()),
        byteArrayOf(0xc3.toByte(), 0x41),
        byteArrayOf(0xf0.toByte(), 0x9f.toByte()),
        byteArrayOf(0xc0.toByte(), 0x80.toByte()),
        byteArrayOf(0xe0.toByte(), 0x80.toByte(), 0x80.toByte()),
        byteArrayOf(0xed.toByte(), 0xa0.toByte(), 0x80.toByte()),
        byteArrayOf(0xf4.toByte(), 0x90.toByte(), 0x80.toByte(), 0x80.toByte()),
    )) {{
        val error = runCatching {{ Letter.bincodeDeserialize(bad) }}.exceptionOrNull()
        check(error is DeserializationError) {{ "deserialized a bad char ${{bad.toList()}}: $error" }}
    }}

    println("Big integers, chars and units roundtrip: PASSED")
}}
"#,
            bytes = quote_bytes_kotlin(&reference),
        ),
    )
    .unwrap();

    compile_and_run(&dir);
}

/// Round-trips tuples of four to twelve elements, as the runtime's `Tuple4`
/// to `Tuple12`, through bincode between Rust and the generated Kotlin
/// (#129).
#[test]
fn test_kotlin_bincode_runtime_on_wide_tuples() {
    if !kotlinc_available() {
        return;
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(BincodePlugin)
        .generate(&common::get_wide_tuples_registry())
        .unwrap();

    let reference = bincode::serialize(&common::wide_tuples_sample()).unwrap();

    fs::write(
        dir.join("Main.kt"),
        format!(
            r#"import com.example.testing.WideTuples
import com.novi.serde.Tuple12
import com.novi.serde.Tuple4

fun main() {{
    val input = {bytes}
    val value = WideTuples.bincodeDeserialize(input)

    val four = Tuple4<UByte, Int, String, Boolean>(1u, -2, "three", true)
    check(value.four == four) {{ "four mismatch: ${{value.four}}" }}
    val twelve = Tuple12<UByte, UShort, UInt, ULong, Byte, Short, Int, Long, Float, Double, Boolean, String>(
        1u, 2u, 3u, ULong.MAX_VALUE, -5, -6, -7, Long.MIN_VALUE, 2.5f, -0.25, true, "twelve",
    )
    check(value.twelve == twelve) {{ "twelve mismatch: ${{value.twelve}}" }}

    val output = value.bincodeSerialize()
    check(input.contentEquals(output)) {{
        "roundtrip failed:\n  input  = ${{input.toList()}}\n  output = ${{output.toList()}}"
    }}

    println("Wide tuples roundtrip: PASSED")
}}
"#,
            bytes = quote_bytes_kotlin(&reference),
        ),
    )
    .unwrap();

    compile_and_run(&dir);
}

/// Round-trips a tuple nested in a tuple, alone and inside a list, an option,
/// a map, a `[T; N]` and an enum variant, through bincode between Rust and the
/// generated Kotlin.
#[test]
fn test_kotlin_bincode_runtime_on_nested_tuples() {
    if !kotlinc_available() {
        return;
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(BincodePlugin)
        .generate(&common::tuples::get_registry())
        .unwrap();

    let reference = bincode::serialize(&common::tuples::sample()).unwrap();

    fs::write(
        dir.join("Main.kt"),
        format!(
            r#"import com.example.testing.Pairing
import com.example.testing.Pairs

fun main() {{
    val input = {bytes}
    val value = Pairs.bincodeDeserialize(input)

    check(value.nested == Pair(1.toUByte(), Pair("one", true))) {{ "nested mismatch: ${{value.nested}}" }}
    check(value.layered[0].second[0].second.first == "l") {{ "layered mismatch: ${{value.layered}}" }}
    check(value.maybe?.second?.first == "maybe") {{ "maybe mismatch: ${{value.maybe}}" }}
    check(value.byPair[Pair(4.toUByte(), 5.toUShort())]?.second?.second == 6.toUByte()) {{ "map mismatch: ${{value.byPair}}" }}
    val tuple = value.pairings[0] as Pairing.Tuple
    check(tuple.field0.second.first == "t") {{ "variant mismatch: $tuple" }}

    val output = value.bincodeSerialize()
    check(input.contentEquals(output)) {{
        "roundtrip failed:\n  input  = ${{input.toList()}}\n  output = ${{output.toList()}}"
    }}

    println("Nested tuples roundtrip: PASSED")
}}
"#,
            bytes = quote_bytes_kotlin(&reference),
        ),
    )
    .unwrap();

    compile_and_run(&dir);
}

/// Round-trips variants and fields renamed with a hyphen or a space through
/// bincode between Rust and the generated Kotlin, which names them
/// `ON_HOLD`, `on_hold` and `firstName` (#233).
#[test]
fn test_kotlin_bincode_runtime_on_renames_that_are_not_identifiers() {
    if !kotlinc_available() {
        return;
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(BincodePlugin)
        .generate(&common::renames::get_registry())
        .unwrap();

    let reference = bincode::serialize(&common::renames::sample()).unwrap();

    fs::write(
        dir.join("Main.kt"),
        format!(
            r#"import com.example.testing.Event
import com.example.testing.Status
import com.example.testing.Ticket

fun main() {{
    val input = {bytes}
    val value = Ticket.bincodeDeserialize(input)

    val expected = Ticket(
        firstName = "Ada",
        withSpace = true,
        status = Status.ON_HOLD,
        statuses = listOf(Status.ON_HOLD, Status.WITH_SPACE, Status.DONE),
        events = listOf(Event.on_hold(7u), Event.in_review("Grace"), Event.with_space),
    )
    check(value == expected) {{ "mismatch: $value" }}

    val output = value.bincodeSerialize()
    check(input.contentEquals(output)) {{
        "roundtrip failed:\n  input  = ${{input.toList()}}\n  output = ${{output.toList()}}"
    }}

    println("Renames roundtrip: PASSED")
}}
"#,
            bytes = quote_bytes_kotlin(&reference),
        ),
    )
    .unwrap();

    compile_and_run(&dir);
}

/// Round-trips tuple structs and a tuple variant with no fields left through
/// bincode between Rust and the generated Kotlin, which declares each as a
/// `data object` (#315).
#[test]
fn test_kotlin_bincode_runtime_on_empty_tuples() {
    if !kotlinc_available() {
        return;
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(BincodePlugin)
        .generate(&common::empty_tuples::get_registry())
        .unwrap();

    let reference = bincode::serialize(&common::empty_tuples::sample()).unwrap();

    fs::write(
        dir.join("Main.kt"),
        format!(
            r#"import com.example.testing.Empty
import com.example.testing.Holder
import com.example.testing.Remnant
import com.example.testing.Skipped

fun main() {{
    val input = {bytes}
    val value = Holder.bincodeDeserialize(input)

    val expected = Holder(Empty, Skipped, listOf(Remnant.Gone, Remnant.Kept(7u)))
    check(value == expected) {{ "mismatch: $value" }}
    check(Empty.bincodeDeserialize(byteArrayOf()) == Empty) {{ "empty tuple struct" }}

    for (output in listOf(value.bincodeSerialize(), expected.bincodeSerialize())) {{
        check(input.contentEquals(output)) {{
            "roundtrip failed:\n  input  = ${{input.toList()}}\n  output = ${{output.toList()}}"
        }}
    }}

    println("Empty tuples roundtrip: PASSED")
}}
"#,
            bytes = quote_bytes_kotlin(&reference),
        ),
    )
    .unwrap();

    compile_and_run(&dir);
}

/// Generates Kotlin with both plugins for a struct with every field skipped,
/// and for enums that mix unit variants with variants that have no fields
/// left. The code builds, and round-trips through bincode between Rust and
/// Kotlin (#316).
#[test]
fn test_kotlin_bincode_runtime_on_empty_structs_with_both_plugins() {
    use common::empty_structs::{get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(BincodePlugin)
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    // The JSON plugin needs kotlinx.serialization, so this builds with Gradle.
    run_kotlin_json_main(
        &dir,
        &format!(
            r#"import com.example.testing.Holder

fun main() {{
    val input = {bytes}
    val value = Holder.bincodeDeserialize(input)
    val output = value.bincodeSerialize()
    check(input.contentEquals(output)) {{
        "roundtrip failed:\n  input  = ${{input.toList()}}\n  output = ${{output.toList()}}"
    }}

    println("Empty structs roundtrip: PASSED")
}}
"#,
            bytes = quote_bytes_kotlin(&reference),
        ),
        b"",
    );
}

/// Round-trips a `PhantomData` field and payload through bincode between Rust
/// and the generated Kotlin. Rust writes no bytes for a `PhantomData`, so
/// Kotlin declares it as `Unit`, as it declares the `()` beside it (#336).
#[test]
fn test_kotlin_bincode_runtime_on_phantom_data() {
    if !kotlinc_available() {
        return;
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(BincodePlugin)
        .generate(&common::phantom_data::get_registry())
        .unwrap();

    let reference = bincode::serialize(&common::phantom_data::sample()).unwrap();

    fs::write(
        dir.join("Main.kt"),
        format!(
            r#"import com.example.testing.Event
import com.example.testing.Holder

fun main() {{
    val input = {bytes}
    val value = Holder.bincodeDeserialize(input)

    val expected = Holder(Unit, Unit, listOf(Event.A(Unit), Event.Kept(7u)))
    check(value == expected) {{ "mismatch: $value" }}

    for (output in listOf(value.bincodeSerialize(), expected.bincodeSerialize())) {{
        check(input.contentEquals(output)) {{
            "roundtrip failed:\n  input  = ${{input.toList()}}\n  output = ${{output.toList()}}"
        }}
    }}

    println("PhantomData roundtrip: PASSED")
}}
"#,
            bytes = quote_bytes_kotlin(&reference),
        ),
    )
    .unwrap();

    compile_and_run(&dir);
}

/// Round-trips a transparent wrapper whose field has `fg::bytes` through
/// bincode between Rust and the generated Kotlin. Kotlin declares the wrapper
/// as `Bytes` directly, in an `Option`, in a `List` and as a map value (#341).
#[test]
fn test_kotlin_bincode_runtime_on_bytes_wrappers() {
    if !kotlinc_available() {
        return;
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(BincodePlugin)
        .generate(&common::bytes_wrappers::get_registry())
        .unwrap();

    let reference = bincode::serialize(&common::bytes_wrappers::sample()).unwrap();

    fs::write(
        dir.join("Main.kt"),
        format!(
            r#"import com.example.testing.Holder
import com.novi.serde.Bytes

fun main() {{
    val input = {bytes}
    val value = Holder.bincodeDeserialize(input)

    val expected = Holder(
        Bytes(byteArrayOf(1, 2, -1)),
        Bytes(byteArrayOf(-128)),
        null,
        listOf(Bytes(byteArrayOf()), Bytes(byteArrayOf(0, -56))),
        mapOf("a" to Bytes(byteArrayOf(7))),
    )
    check(value == expected) {{ "mismatch:\n  $value\n  $expected" }}

    for (output in listOf(value.bincodeSerialize(), expected.bincodeSerialize())) {{
        check(input.contentEquals(output)) {{
            "roundtrip failed:\n  input  = ${{input.toList()}}\n  output = ${{output.toList()}}"
        }}
    }}

    println("Bytes wrappers roundtrip: PASSED")
}}
"#,
            bytes = quote_bytes_kotlin(&reference),
        ),
    )
    .unwrap();

    compile_and_run(&dir);
}

/// Bytes in each position where Kotlin compares them: a field, a set element
/// and a map key. Rust compares a `Vec<u8>` by its content in each of them.
mod bytes_equality {
    use std::collections::{BTreeMap, BTreeSet};

    use facet::Facet;
    use facet_generate::{self as fg, Registry, reflect};
    use serde::Serialize;

    #[derive(Facet, Serialize)]
    pub struct Keyed {
        #[facet(fg::bytes)]
        pub data: Vec<u8>,
        pub set: BTreeSet<Key>,
        pub map: BTreeMap<Key, u32>,
    }

    #[derive(Facet, Serialize, PartialEq, Eq, PartialOrd, Ord)]
    #[facet(transparent)]
    #[serde(transparent)]
    pub struct Key(#[facet(fg::bytes)] pub Vec<u8>);

    pub fn get_registry() -> Registry {
        reflect!(Keyed).unwrap()
    }

    pub fn sample() -> Keyed {
        Keyed {
            data: vec![1, 2, 255],
            set: BTreeSet::from([Key(vec![3]), Key(vec![4, 5])]),
            map: BTreeMap::from([(Key(vec![6]), 7), (Key(vec![8, 9]), 10)]),
        }
    }
}

/// Generates the `bytes_equality` types, and runs `body` in a Kotlin `main`.
/// In `body`, `input` holds Rust's bincode of the sample, `value` holds what
/// Kotlin reads from it, and `expected` holds the sample that Kotlin builds.
fn run_bytes_equality_main(body: &str) {
    if !kotlinc_available() {
        return;
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(BincodePlugin)
        .generate(&bytes_equality::get_registry())
        .unwrap();

    let reference = bincode::serialize(&bytes_equality::sample()).unwrap();

    fs::write(
        dir.join("Main.kt"),
        format!(
            r"import com.example.testing.Keyed
import com.novi.serde.Bytes

fun main() {{
    val input = {bytes}
    val value = Keyed.bincodeDeserialize(input)
    val expected = Keyed(
        Bytes(byteArrayOf(1, 2, -1)),
        setOf(Bytes(byteArrayOf(3)), Bytes(byteArrayOf(4, 5))),
        mapOf(Bytes(byteArrayOf(6)) to 7u, Bytes(byteArrayOf(8, 9)) to 10u),
    )
{body}
}}
",
            bytes = quote_bytes_kotlin(&reference),
        ),
    )
    .unwrap();

    compile_and_run(&dir);
}

/// Round-trips bytes as a field, as set elements and as map keys through
/// bincode between Rust and the generated Kotlin.
#[test]
fn test_kotlin_bincode_runtime_on_bytes_in_sets_and_map_keys() {
    run_bytes_equality_main(
        r#"
    for (output in listOf(value.bincodeSerialize(), expected.bincodeSerialize())) {
        check(input.contentEquals(output)) {
            "roundtrip failed:\n  input  = ${input.toList()}\n  output = ${output.toList()}"
        }
    }
    println("Bytes in sets and map keys roundtrip: PASSED")"#,
    );
}

/// Two `Bytes` with the same content are equal and have the same hash code,
/// as two equal `Vec<u8>` are in Rust. So a data class that holds `Bytes` is
/// equal to a copy that holds the same bytes.
#[test]
fn test_kotlin_bytes_equal_by_content() {
    run_bytes_equality_main(
        r#"
    val one = Bytes(byteArrayOf(1, 2, -1))
    val other = Bytes(byteArrayOf(1, 2, -1))
    check(one == other) { "equal bytes are not equal: $one, $other" }
    check(one.hashCode() == other.hashCode()) { "equal bytes have different hash codes: $one, $other" }
    check(one != Bytes(byteArrayOf(1, 2))) { "different bytes are equal" }
    check(one.toString() == "[1, 2, -1]") { "toString: $one" }

    check(value == expected) { "mismatch:\n  $value\n  $expected" }
    check(value.hashCode() == expected.hashCode()) { "equal values have different hash codes" }
    println("Bytes equality: PASSED")"#,
    );
}

/// A set of `Bytes` holds each content once, and finds an element by its
/// content, as a `BTreeSet<Vec<u8>>` does in Rust.
#[test]
fn test_kotlin_bytes_set_finds_elements_by_content() {
    run_bytes_equality_main(
        r#"
    val set = setOf(Bytes(byteArrayOf(3)), Bytes(byteArrayOf(3)))
    check(set.size == 1) { "a set holds equal bytes more than once: $set" }
    check(Bytes(byteArrayOf(4, 5)) in value.set) { "set does not contain [4, 5]: ${value.set}" }
    check(value.set == expected.set) { "set mismatch:\n  ${value.set}\n  ${expected.set}" }
    println("Bytes set: PASSED")"#,
    );
}

/// A map with `Bytes` keys finds a value by a key with the same content, as a
/// `BTreeMap<Vec<u8>, _>` does in Rust.
#[test]
fn test_kotlin_bytes_map_finds_keys_by_content() {
    run_bytes_equality_main(
        r#"
    check(value.map[Bytes(byteArrayOf(8, 9))] == 10u) { "no value for key [8, 9]: ${value.map}" }
    val map = mapOf(Bytes(byteArrayOf(6)) to 1u, Bytes(byteArrayOf(6)) to 2u)
    check(map.size == 1) { "a map holds equal keys more than once: $map" }
    check(value.map == expected.map) { "map mismatch:\n  ${value.map}\n  ${expected.map}" }
    println("Bytes map: PASSED")"#,
    );
}

/// Reads the variants of enums with a skipped variant from Rust's bincode, and
/// writes them so that Rust reads them back. Rust writes the declaration index
/// and reads the position among the kept variants (#332).
#[test]
fn test_kotlin_bincode_runtime_on_skipped_variants() {
    use common::skipped_variants::{get_registry, rust_reads, rust_writes};

    if !kotlinc_available() {
        return;
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(BincodePlugin)
        .generate(&get_registry())
        .unwrap();

    fs::write(
        dir.join("Main.kt"),
        format!(
            r#"import com.example.testing.Holder
import com.example.testing.Level
import com.example.testing.Message
import com.example.testing.Mode

fun main() {{
    val rustWrites = {rust_writes}
    val rustReads = {rust_reads}
    val expected = Holder(
        levels = listOf(Level.HIGH, Level.LOW, Level.MID),
        messages = listOf(Message.Count(9u), Message.Text("t"), Message.Point(1u, 2u)),
        modes = listOf(Mode.OFF, Mode.ON),
    )
    val value = Holder.bincodeDeserialize(rustWrites)
    check(value == expected) {{ "read Rust's bytes as: $value" }}

    for (output in listOf(value.bincodeSerialize(), expected.bincodeSerialize())) {{
        check(rustReads.contentEquals(output)) {{
            "wrote bytes that Rust does not read:\n  ${{rustReads.toList()}}\n  ${{output.toList()}}"
        }}
    }}

    println("Skipped variants: PASSED")
}}
"#,
            rust_writes = quote_bytes_kotlin(&rust_writes()),
            rust_reads = quote_bytes_kotlin(&rust_reads()),
        ),
    )
    .unwrap();

    compile_and_run(&dir);
}

// ---------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------

/// Types exercising every shape the JSON plugin encodes, whose JSON is
/// `serde_json`'s: the Kotlin side must read it and write JSON that reads
/// back to the same Rust value.
#[allow(
    clippy::unsafe_derive_deserialize,
    clippy::struct_field_names,
    clippy::zero_sized_map_values,
    clippy::option_option
)]
mod json_fixture {
    use std::collections::{BTreeMap, BTreeSet};

    use facet::Facet;
    use facet_generate as fg;
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq)]
    pub struct JsonData {
        pub big: Big,
        pub floats: Floats,
        pub text: Text,
        #[facet(fg::bytes)]
        pub bytes: Vec<u8>,
        pub nested: Option<Option<u32>>,
        pub maybe_chars: Vec<Option<char>>,
        pub maps: Maps,
        pub choices: Vec<Choice>,
        pub levels: Vec<Level>,
        pub modes: Vec<Mode>,
        pub internal: Vec<Internal>,
        pub adjacent: Vec<Adjacent>,
        pub tree: Tree,
        pub list: List,
        pub renamed: Renamed,
        pub unit: (),
        pub units: Vec<()>,
        pub unit_struct: UnitStruct,
        pub newtype: NewType,
        pub tuple_struct: TupleStruct,
        pub pair: (u8, String),
        pub tuple: (u32, char, Option<String>),
        pub nested_tuples: Vec<(i8, (bool, String))>,
        pub tuple_map: BTreeMap<String, (u8, u8)>,
        pub unit_values: BTreeMap<String, ()>,
        pub hollow: Vec<Hollow>,
        pub array: [u16; 3],
        pub set: BTreeSet<u32>,
        pub id: uuid::Uuid,
        pub ids: Vec<uuid::Uuid>,
    }

    /// Holds 128-bit integers, so it has its own serializer.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Big {
        pub u128_max: u128,
        pub i128_min: i128,
        pub i128_max: i128,
        pub u128_small: u128,
        pub i128_negative: i128,
        pub u64_max: u64,
        pub i64_min: i64,
        pub i64_max: i64,
        pub by_big: BTreeMap<u128, u8>,
        pub maybe_big: Option<i128>,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq)]
    pub struct Floats {
        pub tenth: f32,
        pub pi: f64,
        pub whole: f64,
        pub tiny: f64,
        pub negative: f32,
        pub optional: Option<f64>,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Text {
        pub ascii: char,
        pub accented: char,
        pub crab: char,
        pub escaped: String,
        #[facet(rename = "$ref")]
        #[serde(rename = "$ref")]
        pub reference: String,
    }

    /// Every field is one kotlinx writes the way Rust does, so the compiler
    /// plugin's serializer writes it.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Maps {
        pub by_string: BTreeMap<String, u32>,
        pub by_int: BTreeMap<u32, String>,
        pub by_negative: BTreeMap<i64, bool>,
        pub by_bool: BTreeMap<bool, u8>,
        pub by_char: BTreeMap<char, Vec<Option<char>>>,
        pub by_level: BTreeMap<Level, u8>,
        pub by_uuid: BTreeMap<uuid::Uuid, u8>,
        pub by_newtype: BTreeMap<NewType, u8>,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Choice {
        Unit,
        NewType(String),
        Char(char),
        Tuple(u8, char),
        Struct {
            a: u32,
            #[facet(rename = "bee")]
            #[serde(rename = "bee")]
            b: Option<String>,
        },
        #[facet(rename = "Other")]
        #[serde(rename = "Other")]
        Renamed(i16),
        Nested(Box<Choice>),
        Big(u128),
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
    #[repr(C)]
    pub enum Level {
        Low,
        #[facet(rename = "HIGH")]
        #[serde(rename = "HIGH")]
        High,
    }

    /// Unit variants only, but internally tagged, so not a bare string.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    #[facet(tag = "kind")]
    #[serde(tag = "kind")]
    pub enum Mode {
        Fast,
        Slow,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    #[facet(tag = "type")]
    #[serde(tag = "type")]
    pub enum Internal {
        Unit,
        Wrapped(Point),
        Struct { x: i32, c: char },
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    #[facet(tag = "t", content = "c")]
    #[serde(tag = "t", content = "c")]
    pub enum Adjacent {
        Unit,
        NewType(Option<u8>),
        Tuple(u8, String),
        Struct { name: String },
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Tree {
        pub value: u32,
        pub left: Option<Box<Tree>>,
        pub right: Option<Box<Tree>>,
    }

    /// Shadows Kotlin's `List`.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum List {
        Nil,
        Cons(u32, Box<List>),
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[facet(rename_all = "camelCase")]
    #[serde(rename_all = "camelCase")]
    pub struct Renamed {
        pub snake_case_field: u8,
        #[facet(rename = "explicit")]
        #[serde(rename = "explicit")]
        pub other_field: u8,
        #[facet(rename = "with-dash")]
        #[serde(rename = "with-dash")]
        pub dashed: u8,
        pub r#default: bool,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Hollow {
        Empty(()),
        Something(u8),
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct UnitStruct;

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
    pub struct NewType(pub String);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct TupleStruct(pub u8, pub i16);

    pub const ID: uuid::Uuid = uuid::uuid!("550e8400-e29b-41d4-a716-446655440000");

    fn tree(value: u32, left: Option<Tree>, right: Option<Tree>) -> Tree {
        Tree {
            value,
            left: left.map(Box::new),
            right: right.map(Box::new),
        }
    }

    /// The value the Kotlin side also builds, field for field.
    #[allow(clippy::too_many_lines)]
    pub fn sample() -> JsonData {
        JsonData {
            big: Big {
                u128_max: u128::MAX,
                i128_min: i128::MIN,
                i128_max: i128::MAX,
                u128_small: 1000,
                i128_negative: -42,
                u64_max: u64::MAX,
                i64_min: i64::MIN,
                i64_max: i64::MAX,
                by_big: BTreeMap::from([(u128::MAX, 1)]),
                maybe_big: Some(i128::MIN),
            },
            floats: Floats {
                tenth: 0.1,
                pi: std::f64::consts::PI,
                whole: 3.0,
                tiny: 1e-300,
                negative: -2.5,
                optional: None,
            },
            text: Text {
                ascii: 'a',
                accented: 'é',
                crab: '🦀',
                escaped: "quote \" backslash \\ slash / tab \t newline \n dollar $x unicode ✓"
                    .to_string(),
                reference: "#/defs".to_string(),
            },
            bytes: vec![0, 1, 127, 128, 255],
            nested: Some(Some(5)),
            maybe_chars: vec![Some('x'), None],
            maps: Maps {
                by_string: BTreeMap::from([("one".to_string(), 1), ("two".to_string(), 2)]),
                by_int: BTreeMap::from([(1, "one".to_string()), (20, "twenty".to_string())]),
                by_negative: BTreeMap::from([(-5, true), (i64::MAX, false)]),
                by_bool: BTreeMap::from([(false, 0), (true, 1)]),
                by_char: BTreeMap::from([('k', vec![Some('v'), None])]),
                by_level: BTreeMap::from([(Level::Low, 1), (Level::High, 2)]),
                by_uuid: BTreeMap::from([(ID, 7)]),
                by_newtype: BTreeMap::from([(NewType("key".to_string()), 3)]),
            },
            choices: vec![
                Choice::Unit,
                Choice::NewType("new".to_string()),
                Choice::Char('c'),
                Choice::Tuple(1, 't'),
                Choice::Struct {
                    a: 1,
                    b: Some("b".to_string()),
                },
                Choice::Struct { a: 2, b: None },
                Choice::Renamed(-1),
                Choice::Nested(Box::new(Choice::Nested(Box::new(Choice::Unit)))),
                Choice::Big(u128::MAX),
            ],
            levels: vec![Level::Low, Level::High],
            modes: vec![Mode::Fast, Mode::Slow],
            internal: vec![
                Internal::Unit,
                Internal::Wrapped(Point { x: 1, y: -1 }),
                Internal::Struct { x: 3, c: 'z' },
            ],
            adjacent: vec![
                Adjacent::Unit,
                Adjacent::NewType(Some(9)),
                Adjacent::NewType(None),
                Adjacent::Tuple(4, "four".to_string()),
                Adjacent::Struct {
                    name: "adj".to_string(),
                },
            ],
            tree: tree(
                1,
                Some(tree(2, None, None)),
                Some(tree(3, Some(tree(4, None, None)), None)),
            ),
            list: List::Cons(1, Box::new(List::Cons(2, Box::new(List::Nil)))),
            renamed: Renamed {
                snake_case_field: 1,
                other_field: 2,
                dashed: 3,
                r#default: true,
            },
            unit: (),
            units: vec![(), ()],
            unit_struct: UnitStruct,
            newtype: NewType("wrapped".to_string()),
            tuple_struct: TupleStruct(7, -7),
            pair: (8, "eight".to_string()),
            tuple: (1, 'q', None),
            nested_tuples: vec![(-1, (true, "yes".to_string()))],
            tuple_map: BTreeMap::from([("pair".to_string(), (1, 2))]),
            unit_values: BTreeMap::from([("a".to_string(), ()), ("b".to_string(), ())]),
            hollow: vec![Hollow::Empty(()), Hollow::Something(3)],
            array: [1, 2, 3],
            set: BTreeSet::from([1, 2, 3]),
            id: ID,
            ids: vec![ID],
        }
    }

    /// The same value in Kotlin, as the generated types spell it.
    pub const KOTLIN_SAMPLE: &str = r##"
fun tree(value: UInt, left: Tree?, right: Tree?) = Tree(value, left, right)

val id: java.util.UUID = java.util.UUID.fromString("550e8400-e29b-41d4-a716-446655440000")
val u128Max = BigInteger("340282366920938463463374607431768211455")
val i128Min = BigInteger("-170141183460469231731687303715884105728")

val sample = JsonData(
    big = Big(
        u128Max = u128Max,
        i128Min = i128Min,
        i128Max = BigInteger("170141183460469231731687303715884105727"),
        u128Small = BigInteger.valueOf(1000),
        i128Negative = BigInteger.valueOf(-42),
        u64Max = ULong.MAX_VALUE,
        i64Min = Long.MIN_VALUE,
        i64Max = Long.MAX_VALUE,
        byBig = mapOf(u128Max to 1u),
        maybeBig = i128Min,
    ),
    floats = Floats(tenth = 0.1f, pi = Math.PI, whole = 3.0, tiny = 1e-300, negative = -2.5f, optional = null),
    text = Text(
        ascii = "a",
        accented = "é",
        crab = "🦀",
        escaped = "quote \" backslash \\ slash / tab \t newline \n dollar \$x unicode ✓",
        ref = "#/defs",
    ),
    bytes = com.novi.serde.Bytes(byteArrayOf(0, 1, 127, -128, -1)),
    nested = 5u,
    maybeChars = listOf("x", null),
    maps = Maps(
        byString = mapOf("one" to 1u, "two" to 2u),
        byInt = mapOf(1u to "one", 20u to "twenty"),
        byNegative = mapOf(-5L to true, Long.MAX_VALUE to false),
        byBool = mapOf(false to 0u, true to 1u),
        byChar = mapOf("k" to listOf("v", null)),
        byLevel = mapOf(Level.LOW to 1u, Level.HIGH to 2u),
        byUuid = mapOf(id to 7u),
        byNewtype = mapOf(NewType("key") to 3u),
    ),
    choices = listOf(
        Choice.Unit,
        Choice.NewType("new"),
        Choice.Char("c"),
        Choice.Tuple(1u, "t"),
        Choice.Struct(a = 1u, bee = "b"),
        Choice.Struct(a = 2u, bee = null),
        Choice.Other(-1),
        Choice.Nested(Choice.Nested(Choice.Unit)),
        Choice.Big(u128Max),
    ),
    levels = listOf(Level.LOW, Level.HIGH),
    modes = listOf(Mode.FAST, Mode.SLOW),
    internal = listOf(Internal.Unit, Internal.Wrapped(Point(1, -1)), Internal.Struct(3, "z")),
    adjacent = listOf(
        Adjacent.Unit,
        Adjacent.NewType(9u),
        Adjacent.NewType(null),
        Adjacent.Tuple(4u, "four"),
        Adjacent.Struct("adj"),
    ),
    tree = tree(1u, tree(2u, null, null), tree(3u, tree(4u, null, null), null)),
    list = com.example.List.Cons(1u, com.example.List.Cons(2u, com.example.List.Nil)),
    renamed = Renamed(snakeCaseField = 1u, explicit = 2u, withDash = 3u, default = true),
    unit = Unit,
    units = listOf(Unit, Unit),
    unitStruct = UnitStruct,
    newtype = NewType("wrapped"),
    tupleStruct = TupleStruct(7u, -7),
    pair = Pair(8u, "eight"),
    tuple = Triple(1u, "q", null),
    nestedTuples = listOf(Pair(-1, Pair(true, "yes"))),
    tupleMap = mapOf("pair" to Pair(1u, 2u)),
    unitValues = mapOf("a" to Unit, "b" to Unit),
    hollow = listOf(Hollow.Empty(Unit), Hollow.Something(3u)),
    array = listOf(1u, 2u, 3u),
    set = setOf(1u, 2u, 3u),
    id = id,
    ids = listOf(id),
)
"##;
}

/// Turns the Kotlin sources the installer generated in `dir` into a Gradle
/// project whose `runMain` task runs `main_kt` with `input.json` beside it
/// holding `input`, runs it, and returns what it printed on lines starting
/// `JSON:`, without that prefix.
///
/// Gradle, not `kotlinc`, because the JSON plugin's code needs
/// kotlinx.serialization's compiler plugin and runtime.
fn run_kotlin_json_main(dir: &Path, main_kt: &str, input: &[u8]) -> Vec<String> {
    let source_set = dir.join("src/main/kotlin");
    fs::create_dir_all(&source_set).unwrap();
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name == "src" || name == "build.gradle.kts" {
            continue;
        }
        fs::rename(entry.path(), source_set.join(&name)).unwrap();
    }
    fs::write(source_set.join("Main.kt"), main_kt).unwrap();
    fs::write(dir.join("input.json"), input).unwrap();

    let manifest = dir.join("build.gradle.kts");
    let mut contents = fs::read_to_string(&manifest).unwrap();
    // Pin the JVM target, so the build does not fail with "Inconsistent
    // JVM-target compatibility" on a JDK newer than Kotlin supports.
    contents.push_str(
        r#"
java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
        allWarningsAsErrors.set(true)
    }
}

tasks.register<JavaExec>("runMain") {
    classpath = sourceSets["main"].runtimeClasspath
    mainClass.set("MainKt")
    workingDir = projectDir
}
"#,
    );
    fs::write(&manifest, contents).unwrap();

    let output = Command::new("gradle")
        .args(["--configuration-cache", "--quiet", "runMain"])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "gradle runMain failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("JSON:").map(str::to_string))
        .collect()
}

/// Round-trips JSON between `serde_json` and the generated Kotlin, both ways:
/// Kotlin decodes what Rust wrote into the value it builds itself, and Rust
/// decodes what Kotlin wrote — re-encoding the decoded value, and encoding the
/// value it built — back into the original.
///
/// Kotlin's JSON is compared with Rust's by value, not byte for byte: the two
/// spell some floats differently (`1.0E-300` for `1e-300`), and Kotlin writes
/// a set in its own order.
#[test]
fn test_kotlin_json_runtime_round_trips_with_serde_json() {
    use json_fixture::{JsonData, KOTLIN_SAMPLE, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    kotlin::Installer::new("com.example", &dir)
        .plugin(JsonPlugin)
        .generate(&facet_generate::reflect!(JsonData).unwrap())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();

    let outputs = run_kotlin_json_main(
        &dir,
        &format!(
            r#"import com.example.*
import java.io.File
import java.math.BigInteger
import kotlinx.serialization.json.Json
{KOTLIN_SAMPLE}
fun main() {{
    val input = File("input.json").readText()
    val value = Json.decodeFromString(JsonData.serializer(), input)

    check(value == sample) {{ "decoded mismatch:\n  $value\n  $sample" }}

    // The registry records `struct EmptyStruct {{}}`, which Rust writes as
    // `{{}}`, as a unit struct, so that reads too.
    check(Json.decodeFromString(UnitStruct.serializer(), "{{}}") == UnitStruct) {{ "unit struct from {{}}" }}

    println("JSON:" + Json.encodeToString(JsonData.serializer(), value))
    println("JSON:" + Json.encodeToString(JsonData.serializer(), sample))

    // Malformed and truncated input is rejected.
    for (bad in listOf("", "{{}}", "[]", input.dropLast(1))) {{
        val accepted = runCatching {{ Json.decodeFromString(JsonData.serializer(), bad) }}.isSuccess
        check(!accepted) {{ "accepted bad input: $bad" }}
    }}
    // So is a variant the enum does not have, or one missing its payload.
    for (bad in listOf("\"Missing\"", "\"NewType\"", "{{\"Unit\": null, \"Tuple\": [1, \"t\"]}}")) {{
        val accepted = runCatching {{ Json.decodeFromString(Choice.serializer(), bad) }}.isSuccess
        check(!accepted) {{ "accepted bad variant: $bad" }}
    }}
}}
"#
        ),
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: JsonData = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read Kotlin's JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
        // Rust ignores keys it does not know, so compare the JSON itself too.
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// Round-trips an `App`, which holds a `kv::Entry`, which holds ROOT types,
/// through JSON between `serde_json` and the generated Kotlin, whose modules
/// name each other's types (and so their serializers) from the root package.
#[test]
fn test_kotlin_json_runtime_across_root_and_namespace() {
    use common::across_namespaces::to_root::{App, Level, Outcome, Presence, Shared, kv};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(JsonPlugin)
        .generate(&common::across_namespaces::to_root::get_registry())
        .unwrap();

    let app = App {
        entry: kv::Entry {
            shared: Shared { id: 7 },
            level: Level::High,
            outcome: Outcome::Score(42),
            status: Presence::Offline,
            local: kv::Presence { since: u64::MAX },
        },
        shared: Shared { id: 3 },
    };
    let reference = serde_json::to_vec(&app).unwrap();

    let outputs = run_kotlin_json_main(
        &dir,
        r#"import com.example.testing.App
import com.example.testing.Level
import com.example.testing.Outcome
import com.example.testing.Presence
import com.example.testing.Shared
import com.example.testing.kv.Entry
import java.io.File
import kotlinx.serialization.json.Json

fun main() {
    val expected = App(
        Entry(
            Shared(7u),
            Level.HIGH,
            Outcome.Score(42u),
            Presence.OFFLINE,
            com.example.testing.kv.Presence(ULong.MAX_VALUE),
        ),
        Shared(3u),
    )
    val app = Json.decodeFromString(App.serializer(), File("input.json").readText())
    check(app == expected) { "app mismatch: $app" }
    println("JSON:" + Json.encodeToString(App.serializer(), app))
    println("JSON:" + Json.encodeToString(App.serializer(), expected))
}
"#,
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// Round-trips tuples of four to twelve elements, as the runtime's `Tuple4`
/// to `Tuple12`, through JSON between `serde_json` and the generated Kotlin,
/// which writes each as an array (#129).
#[test]
fn test_kotlin_json_runtime_on_wide_tuples() {
    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(JsonPlugin)
        .generate(&common::get_wide_tuples_registry())
        .unwrap();

    let reference = serde_json::to_vec(&common::wide_tuples_sample()).unwrap();

    let outputs = run_kotlin_json_main(
        &dir,
        r#"import com.example.testing.WideTuples
import com.novi.serde.JsonTuple4Serializer
import com.novi.serde.Tuple12
import com.novi.serde.Tuple4
import java.io.File
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.Json

fun main() {
    val value = Json.decodeFromString(WideTuples.serializer(), File("input.json").readText())

    val four = Tuple4<UByte, Int, String, Boolean>(1u, -2, "three", true)
    check(value.four == four) { "four mismatch: ${value.four}" }
    val twelve = Tuple12<UByte, UShort, UInt, ULong, Byte, Short, Int, Long, Float, Double, Boolean, String>(
        1u, 2u, 3u, ULong.MAX_VALUE, -5, -6, -7, Long.MIN_VALUE, 2.5f, -0.25, true, "twelve",
    )
    check(value.twelve == twelve) { "twelve mismatch: ${value.twelve}" }

    // An array of the wrong length is not a 4-tuple.
    val fourSerializer = JsonTuple4Serializer(
        UByte.serializer(), Int.serializer(), String.serializer(), Boolean.serializer(),
    )
    for (bad in listOf("[1, -2, \"three\"]", "[1, -2, \"three\", true, 5]", "{}")) {
        val accepted = runCatching { Json.decodeFromString(fourSerializer, bad) }.isSuccess
        check(!accepted) { "accepted bad 4-tuple: $bad" }
    }

    println("JSON:" + Json.encodeToString(WideTuples.serializer(), value))
}
"#,
        &reference,
    );

    assert_eq!(outputs.len(), 1, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    let output = &outputs[0];
    let value: common::WideTuples = serde_json::from_str(output)
        .unwrap_or_else(|e| panic!("Rust could not read Kotlin's JSON: {e}\n{output}"));
    assert_eq!(value, common::wide_tuples_sample(), "{output}");
    let actual: serde_json::Value = serde_json::from_str(output).unwrap();
    assert_eq!(actual, expected, "{output}");
}

/// Round-trips variants and fields renamed with a hyphen or a space through
/// JSON between `serde_json` and the generated Kotlin, which keeps each
/// rename as the wire name of its `ON_HOLD`, `on_hold` or `firstName` (#233).
#[test]
fn test_kotlin_json_runtime_on_renames_that_are_not_identifiers() {
    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(JsonPlugin)
        .generate(&common::renames::get_registry())
        .unwrap();

    let reference = serde_json::to_vec(&common::renames::sample()).unwrap();

    let outputs = run_kotlin_json_main(
        &dir,
        r#"import com.example.testing.Event
import com.example.testing.Status
import com.example.testing.Ticket
import java.io.File
import kotlinx.serialization.json.Json

fun main() {
    val expected = Ticket(
        firstName = "Ada",
        withSpace = true,
        status = Status.ON_HOLD,
        statuses = listOf(Status.ON_HOLD, Status.WITH_SPACE, Status.DONE),
        events = listOf(Event.on_hold(7u), Event.in_review("Grace"), Event.with_space),
    )
    val value = Json.decodeFromString(Ticket.serializer(), File("input.json").readText())
    check(value == expected) { "mismatch: $value" }
    check(Status.ON_HOLD.serialName == "on-hold") { "serialName: ${Status.ON_HOLD.serialName}" }
    println("JSON:" + Json.encodeToString(Ticket.serializer(), value))
    println("JSON:" + Json.encodeToString(Ticket.serializer(), expected))
}
"#,
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: common::renames::Ticket = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read Kotlin's JSON: {e}\n{output}"));
        assert_eq!(value, common::renames::sample(), "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// Round-trips tuple structs and a tuple variant with no fields left through
/// JSON between `serde_json` and the generated Kotlin. Each is a `data
/// object`, and its JSON is `[]`, as Rust writes it (#315).
#[test]
fn test_kotlin_json_runtime_on_empty_tuples() {
    use common::empty_tuples::{Holder, get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();

    let outputs = run_kotlin_json_main(
        &dir,
        r#"import com.example.testing.Empty
import com.example.testing.Holder
import com.example.testing.Remnant
import com.example.testing.Skipped
import java.io.File
import kotlinx.serialization.json.Json

fun main() {
    val expected = Holder(Empty, Skipped, listOf(Remnant.Gone, Remnant.Kept(7u)))
    val value = Json.decodeFromString(Holder.serializer(), File("input.json").readText())
    check(value == expected) { "mismatch: $value" }

    // An empty tuple is `[]`, not `{}` or `null`.
    for (bad in listOf("{}", "null", "[1]")) {
        val accepted = runCatching { Json.decodeFromString(Empty.serializer(), bad) }.isSuccess
        check(!accepted) { "accepted bad empty tuple: $bad" }
    }

    println("JSON:" + Json.encodeToString(Holder.serializer(), value))
    println("JSON:" + Json.encodeToString(Holder.serializer(), expected))
}
"#,
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: Holder = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read Kotlin's JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// The generated Kotlin writes a struct with every field skipped, and variants
/// with no fields left, as `serde_json` does: `{}`, `{"V":{}}`, `{"T":[]}` and
/// `{"S":{}}`. It also reads what `serde_json` writes for them (#316).
#[test]
fn test_kotlin_json_runtime_on_empty_structs() {
    use common::empty_structs::{check_json_outputs, get_registry, reference_json};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let outputs = run_kotlin_json_main(
        &dir,
        r#"import com.example.testing.Holder
import com.example.testing.Skipped
import java.io.File
import kotlinx.serialization.json.Json

fun main() {
    println("JSON:" + Json.encodeToString(Skipped.serializer(), Skipped))

    val value = Json.decodeFromString(Holder.serializer(), File("input.json").readText())
    println("JSON:" + Json.encodeToString(Holder.serializer(), value))
}
"#,
        &reference_json(),
    );

    check_json_outputs(&outputs);
}

/// Generates Kotlin for `registry`. Then, for each case, checks that Kotlin
/// reads the input of the correct length and rejects each input of a wrong
/// length, as `serde_json` does.
fn check_kotlin_json_lengths(registry: &facet_generate::Registry, cases: &[common::LengthCase]) {
    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(JsonPlugin)
        .generate(registry)
        .unwrap();

    let mut imports = String::new();
    let mut checks = String::new();
    for case in cases {
        case.check_serde_json();
        let ty = case.type_name;
        writeln!(imports, "import com.example.testing.{ty}").unwrap();
        writeln!(
            checks,
            "    Json.decodeFromString({ty}.serializer(), {:?})",
            case.good
        )
        .unwrap();
        for bad in case.bad {
            writeln!(checks,
                "    if (runCatching {{ Json.decodeFromString({ty}.serializer(), {bad:?}) }}.isSuccess) accepted.add({:?})",
                format!("{ty} from {bad}")
            )
.unwrap();
        }
    }

    // Each `JSON:` line is a bad input that Kotlin read.
    let outputs = run_kotlin_json_main(
        &dir,
        &format!(
            r#"{imports}import kotlinx.serialization.json.Json

fun main() {{
    val accepted = mutableListOf<String>()
{checks}
    for (input in accepted) {{
        println("JSON:" + input)
    }}
}}
"#
        ),
        b"",
    );
    assert!(outputs.is_empty(), "Kotlin read bad input: {outputs:#?}");
}

/// Kotlin rejects a tuple struct, a tuple variant and a tuple field read from
/// a JSON array that is too long, as `serde_json` does (#325).
#[test]
fn test_kotlin_json_runtime_rejects_tuples_that_are_too_long() {
    use common::tuple_lengths::{cases, get_registry};

    check_kotlin_json_lengths(&get_registry(), &cases());
}

/// Kotlin rejects a fixed-size array read from a JSON array that is too short
/// or too long, as `serde_json` does (#356).
#[test]
fn test_kotlin_json_runtime_rejects_fixed_size_arrays_of_the_wrong_length() {
    use common::array_lengths::{cases, get_registry};

    check_kotlin_json_lengths(&get_registry(), &cases());
}

/// Round-trips one-element tuples through JSON between `serde_json` and the
/// generated Kotlin. Kotlin declares `(u8,)` as `UByte`, but writes it as a
/// one-element array, as `serde_json` does (#357).
#[test]
fn test_kotlin_json_runtime_on_one_element_tuples() {
    use common::single_tuples::{Singles, Solo, get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();
    // `serde_json` reads a one-element tuple only from an array of one.
    for bad in [r#"{"Wrapped":6}"#, r#"{"Wrapped":[6,7]}"#] {
        assert!(serde_json::from_str::<Solo>(bad).is_err());
    }

    let outputs = run_kotlin_json_main(
        &dir,
        r#"import com.example.testing.Singles
import com.example.testing.Solo
import java.io.File
import kotlinx.serialization.json.Json

fun main() {
    val expected = Singles(
        number = 5u,
        text = "five",
        list = listOf(1u, 2u),
        maybeText = "maybe",
        maybeNumber = null,
        nested = Pair(3u, 515u),
        byKey = mapOf("a" to 1u, "b" to 2u),
        variants = listOf(Solo.Wrapped(6u), Solo.Tuple("t", 7u), Solo.Struct(true)),
    )
    // Write first, so that the output shows the JSON even if a read fails.
    println("JSON:" + Json.encodeToString(Singles.serializer(), expected))

    val value = Json.decodeFromString(Singles.serializer(), File("input.json").readText())
    check(value == expected) { "decoded mismatch: $value" }
    println("JSON:" + Json.encodeToString(Singles.serializer(), value))

    // A one-element tuple is an array of one, not the element itself.
    for (bad in listOf("{\"Wrapped\":6}", "{\"Wrapped\":[6,7]}")) {
        val accepted = runCatching { Json.decodeFromString(Solo.serializer(), bad) }.isSuccess
        check(!accepted) { "accepted bad variant: $bad" }
    }
}
"#,
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: Singles = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read Kotlin's JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// Kotlin declares `Option<(Option<u8>,)>` as `UByte?`, so it cannot tell
/// `None` from `Some((None,))` (#359). It still reads and writes `None` as
/// `null`, and a value as an array of one.
#[test]
fn test_kotlin_json_runtime_on_an_optional_one_element_tuple_of_an_option() {
    #[derive(facet::Facet, serde::Serialize)]
    struct Maybe {
        value: Option<(Option<u8>,)>,
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(JsonPlugin)
        .generate(&facet_generate::reflect!(Maybe).unwrap())
        .unwrap();

    let none = serde_json::to_string(&Maybe { value: None }).unwrap();
    let some = serde_json::to_string(&Maybe {
        value: Some((Some(4),)),
    })
    .unwrap();
    assert_eq!(none, r#"{"value":null}"#);
    assert_eq!(some, r#"{"value":[4]}"#);

    let outputs = run_kotlin_json_main(
        &dir,
        r#"import com.example.testing.Maybe
import kotlinx.serialization.json.Json

fun main() {
    println("JSON:" + Json.encodeToString(Maybe.serializer(), Maybe(null)))
    println("JSON:" + Json.encodeToString(Maybe.serializer(), Maybe(4u)))
    check(Json.decodeFromString(Maybe.serializer(), "{\"value\":null}") == Maybe(null))
    check(Json.decodeFromString(Maybe.serializer(), "{\"value\":[4]}") == Maybe(4u))
    // Rust's `Some((None,))` reads as `null`, the only value Kotlin has for it.
    check(Json.decodeFromString(Maybe.serializer(), "{\"value\":[null]}") == Maybe(null))
}
"#,
        b"",
    );

    assert_eq!(outputs, [none, some]);
}

/// Round-trips a `PhantomData` field and payload through JSON between
/// `serde_json` and the generated Kotlin. Rust writes `null` for a
/// `PhantomData`, so Kotlin declares it as `Unit`, as it declares the `()`
/// beside it (#336).
#[test]
fn test_kotlin_json_runtime_on_phantom_data() {
    use common::phantom_data::{Holder, get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();

    let outputs = run_kotlin_json_main(
        &dir,
        r#"import com.example.testing.Event
import com.example.testing.Holder
import java.io.File
import kotlinx.serialization.json.Json

fun main() {
    val expected = Holder(Unit, Unit, listOf(Event.A(Unit), Event.Kept(7u)))
    val value = Json.decodeFromString(Holder.serializer(), File("input.json").readText())
    check(value == expected) { "mismatch: $value" }

    println("JSON:" + Json.encodeToString(Holder.serializer(), value))
    println("JSON:" + Json.encodeToString(Holder.serializer(), expected))
}
"#,
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: Holder = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read Kotlin's JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// Round-trips a transparent wrapper whose field has `fg::bytes` through JSON
/// between `serde_json` and the generated Kotlin. Kotlin declares the wrapper
/// as `Bytes` directly, in an `Option`, in a `List` and as a map value (#341).
#[test]
fn test_kotlin_json_runtime_on_bytes_wrappers() {
    use common::bytes_wrappers::{Holder, get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    kotlin::Installer::new("com.example.testing", &dir)
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();

    let outputs = run_kotlin_json_main(
        &dir,
        r#"import com.example.testing.Holder
import com.novi.serde.Bytes
import java.io.File
import kotlinx.serialization.json.Json

fun main() {
    val expected = Holder(
        Bytes(byteArrayOf(1, 2, -1)),
        Bytes(byteArrayOf(-128)),
        null,
        listOf(Bytes(byteArrayOf()), Bytes(byteArrayOf(0, -56))),
        mapOf("a" to Bytes(byteArrayOf(7))),
    )
    val value = Json.decodeFromString(Holder.serializer(), File("input.json").readText())
    check(value == expected) { "mismatch:\n  $value\n  $expected" }

    println("JSON:" + Json.encodeToString(Holder.serializer(), value))
    println("JSON:" + Json.encodeToString(Holder.serializer(), expected))
}
"#,
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: Holder = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read Kotlin's JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// The cases of [`common::internal_payloads`] that the Kotlin program runs.
const INTERNAL_PAYLOAD_CASES: &[&str] = &[
    "Fields",
    "Map",
    "StringMap",
    "NewTypeOverMap",
    "NewTypeOverIntMap",
    "NewTypeOverPrimitive",
    "TupleStruct",
    "ExternalPlain",
    "ExternalWrapped",
    "AllUnit",
    "NewTypeOverExternal",
    "NewTypeOverNewTypeOverExternal",
    "NewTypeOverAllUnit",
];

/// Generates Kotlin for [`common::internal_payloads::Tagged`], and runs a
/// program that writes and reads each case of [`INTERNAL_PAYLOAD_CASES`].
/// Returns what it printed, for [`common::internal_payloads::check_outputs`].
fn run_kotlin_internal_payloads() -> String {
    use common::internal_payloads::{Tagged, inputs};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    kotlin::Installer::new("com.example", &dir)
        .plugin(JsonPlugin)
        .generate(&facet_generate::reflect!(Tagged).unwrap())
        .unwrap();

    let input = serde_json::to_vec(&inputs(INTERNAL_PAYLOAD_CASES)).unwrap();
    let outputs = run_kotlin_json_main(
        &dir,
        r#"import com.example.*
import java.io.File
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

fun line(text: String): String = text.replace("\n", " ")

fun main() {
    val inputs = Json.parseToJsonElement(File("input.json").readText()).jsonObject
    val values: List<Pair<String, Tagged>> = listOf(
        "Fields" to Tagged.Fields(Point(1, -1)),
        "Map" to Tagged.Map(mapOf("a" to 1u)),
        "StringMap" to Tagged.StringMap(mapOf("a" to "b")),
        "NewTypeOverMap" to Tagged.NewTypeOverMap(NewTypeOverMap(mapOf("a" to "b"))),
        "NewTypeOverIntMap" to Tagged.NewTypeOverIntMap(NewTypeOverIntMap(mapOf("a" to 1u))),
        "NewTypeOverPrimitive" to Tagged.NewTypeOverPrimitive(NewTypeOverPrimitive(5u.toUByte())),
        "TupleStruct" to Tagged.TupleStruct(TupleStruct(1u.toUByte(), (-1).toShort())),
        "ExternalPlain" to Tagged.External(External.Plain),
        "ExternalWrapped" to Tagged.External(External.Wrapped(3u.toUByte())),
        "AllUnit" to Tagged.AllUnit(AllUnit.HIGH),
        "NewTypeOverExternal" to Tagged.NewTypeOverExternal(NewTypeOverExternal(External.Plain)),
        "NewTypeOverNewTypeOverExternal" to Tagged.NewTypeOverNewTypeOverExternal(
            NewTypeOverNewTypeOverExternal(NewTypeOverExternal(External.Plain)),
        ),
        "NewTypeOverAllUnit" to Tagged.NewTypeOverAllUnit(NewTypeOverAllUnit(AllUnit.HIGH)),
    )
    for ((name, value) in values) {
        val encoded = try {
            Json.encodeToString(Tagged.serializer(), value)
        } catch (e: Exception) {
            "THROWS ${e.message}"
        }
        println("JSON:ENC:$name:" + line(encoded))
        val input = inputs.getValue(name).jsonPrimitive.content
        val decoded = try {
            val read = Json.decodeFromString(Tagged.serializer(), input)
            if (read == value) "EQUAL" else "DIFFERENT $read"
        } catch (e: Exception) {
            "THROWS ${e.message}"
        }
        println("JSON:DEC:$name:" + line(decoded))
    }
}
"#,
        &input,
    );
    outputs.join("\n")
}

/// The generated Kotlin writes and reads each newtype payload of an internally
/// tagged enum that it agrees on with `serde_json`, as `serde_json` does.
#[test]
fn test_kotlin_json_runtime_internal_tagging_agrees_with_serde_json() {
    common::internal_payloads::check_outputs(
        "Kotlin",
        &[
            "Fields",
            "Map",
            "StringMap",
            "NewTypeOverMap",
            "NewTypeOverIntMap",
            "NewTypeOverPrimitive",
            "TupleStruct",
            "ExternalWrapped",
        ],
        &run_kotlin_internal_payloads(),
    );
}

/// In an internally tagged enum, `serde_json` writes a unit variant of an
/// externally tagged enum as `{"type":"External","Plain":null}`, not as the
/// variant name alone. Kotlin writes and reads the same JSON.
#[test]
fn test_kotlin_json_runtime_internal_tagging_round_trips_external_unit_variants() {
    common::internal_payloads::check_outputs(
        "Kotlin",
        &["ExternalPlain", "AllUnit"],
        &run_kotlin_internal_payloads(),
    );
}

/// In an internally tagged enum, `serde_json` writes a unit variant of an
/// externally tagged enum in a newtype struct payload as
/// `{"type":"NewTypeOverExternal","Plain":null}`. Kotlin writes and reads the
/// same JSON.
#[test]
fn test_kotlin_json_runtime_internal_tagging_round_trips_newtype_over_external_unit_variants() {
    common::internal_payloads::check_outputs(
        "Kotlin",
        &["NewTypeOverExternal"],
        &run_kotlin_internal_payloads(),
    );
}

/// `serde_json` writes a unit variant of an externally tagged enum in a newtype
/// struct over a newtype struct payload as
/// `{"type":"NewTypeOverNewTypeOverExternal","Plain":null}`. Kotlin writes and
/// reads the same JSON.
#[test]
fn test_kotlin_json_runtime_internal_tagging_round_trips_nested_newtype_unit_variants() {
    common::internal_payloads::check_outputs(
        "Kotlin",
        &["NewTypeOverNewTypeOverExternal"],
        &run_kotlin_internal_payloads(),
    );
}

/// `serde_json` writes a variant of an enum with only unit variants in a
/// newtype struct payload as `{"type":"NewTypeOverAllUnit","High":null}`.
/// Kotlin writes and reads the same JSON.
#[test]
fn test_kotlin_json_runtime_internal_tagging_round_trips_newtype_over_all_unit_variants() {
    common::internal_payloads::check_outputs(
        "Kotlin",
        &["NewTypeOverAllUnit"],
        &run_kotlin_internal_payloads(),
    );
}

/// For each case of [`common::internal_unit_payloads`], the JSON that
/// `serde_json` writes, and the JSON with a field in addition to the tag:
/// `{"Bare": {"reference": …, "extra": …}, …}`.
fn internal_unit_payload_inputs() -> Vec<u8> {
    use common::internal_unit_payloads::{extra_field_inputs, value};

    let inputs: serde_json::Map<String, serde_json::Value> = extra_field_inputs()
        .into_iter()
        .map(|(name, extra)| {
            let reference = serde_json::to_string(&value(name)).unwrap();
            (
                name.to_string(),
                serde_json::json!({ "reference": reference, "extra": extra }),
            )
        })
        .collect();
    serde_json::to_vec(&inputs).unwrap()
}

/// The line that starts `KIND:NAME:` in `outputs`, without that prefix.
fn output_line<'a>(outputs: &'a [String], kind: &str, name: &str) -> &'a str {
    let prefix = format!("{kind}:{name}:");
    outputs
        .iter()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("Kotlin printed no {prefix}\n{outputs:?}"))
}

/// Generates Kotlin for [`common::internal_unit_payloads::Tagged`], and runs a
/// program that writes each case, reads the JSON that `serde_json` writes for
/// it, and reads the JSON with a field in addition to the tag. Returns the
/// lines that the program printed: `ENC:NAME:…`, `DEC:NAME:…` and
/// `EXTRA:NAME:…`.
fn run_kotlin_internal_unit_payloads() -> Vec<String> {
    use common::internal_unit_payloads::Tagged;

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    kotlin::Installer::new("com.example", &dir)
        .plugin(JsonPlugin)
        .generate(&facet_generate::reflect!(Tagged).unwrap())
        .unwrap();

    run_kotlin_json_main(
        &dir,
        r#"import com.example.*
import java.io.File
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

fun line(text: String): String = text.replace("\n", " ")

fun read(value: Tagged, json: String): String = try {
    val read = Json.decodeFromString(Tagged.serializer(), json)
    if (read == value) "EQUAL" else "DIFFERENT $read"
} catch (e: Exception) {
    "THROWS ${e.message}"
}

fun main() {
    val inputs = Json.parseToJsonElement(File("input.json").readText()).jsonObject
    val values: List<Pair<String, Tagged>> = listOf(
        "Bare" to Tagged.Bare(Unit),
        "Wrapped" to Tagged.Wrapped(NewTypeOverUnit(Unit)),
        "Nested" to Tagged.Nested(NewTypeOverNewTypeOverUnit(NewTypeOverUnit(Unit))),
    )
    for ((name, value) in values) {
        val encoded = try {
            Json.encodeToString(Tagged.serializer(), value)
        } catch (e: Exception) {
            "THROWS ${e.message}"
        }
        println("JSON:ENC:$name:" + line(encoded))
        val input = inputs.getValue(name).jsonObject
        println("JSON:DEC:$name:" + line(read(value, input.getValue("reference").jsonPrimitive.content)))
        println("JSON:EXTRA:$name:" + line(read(value, input.getValue("extra").jsonPrimitive.content)))
    }
}
"#,
        &internal_unit_payload_inputs(),
    )
}

/// In an internally tagged enum, `serde_json` writes a newtype variant that
/// holds `()`, directly or in a chain of newtype structs, as the tag alone:
/// `{"type":"Bare"}`. Kotlin writes the same JSON (#447).
#[test]
fn test_kotlin_json_runtime_internal_tagging_writes_unit_payloads() {
    use common::internal_unit_payloads::{Tagged, value};

    let outputs = run_kotlin_internal_unit_payloads();
    let mut failures = Vec::new();
    for name in ["Bare", "Wrapped", "Nested"] {
        let encoded = output_line(&outputs, "ENC", name);
        let expected = serde_json::to_value(value(name)).unwrap();
        let same = serde_json::from_str::<Tagged>(encoded).is_ok_and(|v| v == value(name))
            && serde_json::from_str::<serde_json::Value>(encoded).is_ok_and(|v| v == expected);
        if !same {
            failures.push(format!(
                "{name}: Kotlin wrote {encoded}, expected {expected}"
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Kotlin reads the JSON that `serde_json` writes for a newtype variant of an
/// internally tagged enum that holds `()`, directly or in a chain of newtype
/// structs (#447).
#[test]
#[ignore = "#447"]
fn test_kotlin_json_runtime_internal_tagging_reads_unit_payloads() {
    use common::internal_unit_payloads::value;

    let outputs = run_kotlin_internal_unit_payloads();
    let mut failures = Vec::new();
    for name in ["Bare", "Wrapped", "Nested"] {
        let reference = serde_json::to_string(&value(name)).unwrap();
        let read = output_line(&outputs, "DEC", name);
        if read != "EQUAL" {
            failures.push(format!("{name}: Kotlin read {reference} as {read}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// `serde_json` does not read a newtype variant that holds `()` from an object
/// that has a field in addition to the tag. Kotlin does not read it either.
#[test]
fn test_kotlin_json_runtime_internal_tagging_rejects_unit_payloads_with_other_fields() {
    use common::internal_unit_payloads::{Tagged, extra_field_inputs};

    let outputs = run_kotlin_internal_unit_payloads();
    for (name, extra) in extra_field_inputs() {
        assert!(serde_json::from_str::<Tagged>(extra).is_err(), "{name}");
        let read = output_line(&outputs, "EXTRA", name);
        assert!(
            read.starts_with("THROWS"),
            "{name}: Kotlin read {extra}: {read}"
        );
    }
}

/// A map key that can be `null` (#400): an option, or a newtype struct that
/// wraps one. `serde_json` writes a `Some` key as the key that it holds and
/// rejects a `None` key. It reads each key as `Some`, also `""` and `"null"`.
/// The generated Kotlin does the same, in a map that the type's
/// `JsonSerializer` writes and in a map that a newtype struct wraps.
///
/// The test has no key type that holds itself through an option, such as
/// `SimpleList(Option<Box<SimpleList>>)`. Kotlin cannot make the serializer
/// of such a type, as a key or as a value.
#[test]
#[allow(clippy::too_many_lines, clippy::unsafe_derive_deserialize)]
fn test_kotlin_json_runtime_on_map_keys_that_can_be_null() {
    use std::collections::BTreeMap;

    use facet::Facet;
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct Name(Option<String>);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct Id(Option<u32>);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct Alias(Name);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq)]
    struct Wrapped(BTreeMap<Name, u8>);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq)]
    struct Keys {
        by_name: BTreeMap<Name, u8>,
        by_id: BTreeMap<Id, u8>,
        by_alias: BTreeMap<Alias, u8>,
        by_option: BTreeMap<Option<String>, u8>,
        wrapped: Wrapped,
    }

    let sample = Keys {
        by_name: BTreeMap::from([
            (Name(Some(String::new())), 1),
            (Name(Some("a".to_string())), 2),
            (Name(Some("null".to_string())), 3),
        ]),
        by_id: BTreeMap::from([(Id(Some(7)), 4)]),
        by_alias: BTreeMap::from([(Alias(Name(Some("b".to_string()))), 5)]),
        by_option: BTreeMap::from([(Some(String::new()), 6), (Some("null".to_string()), 7)]),
        wrapped: Wrapped(BTreeMap::from([(Name(Some("null".to_string())), 8)])),
    };
    for error in [
        serde_json::to_string(&BTreeMap::from([(Name(None), 1)])),
        serde_json::to_string(&BTreeMap::from([(Id(None), 1)])),
        serde_json::to_string(&BTreeMap::from([(Alias(Name(None)), 1)])),
        serde_json::to_string(&BTreeMap::from([(None::<String>, 1)])),
    ] {
        assert!(
            error
                .unwrap_err()
                .to_string()
                .contains("key must be a string")
        );
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    kotlin::Installer::new("com.example", &dir)
        .plugin(JsonPlugin)
        .generate(&facet_generate::reflect!(Keys).unwrap())
        .unwrap();

    let reference = serde_json::to_vec(&sample).unwrap();

    let outputs = run_kotlin_json_main(
        &dir,
        r#"import com.example.*
import java.io.File
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json

fun throws(expected: String, block: () -> Unit) {
    val error = runCatching(block).exceptionOrNull()
    check(error is SerializationException && error.message!!.contains(expected)) {
        "expected a SerializationException with `$expected`, got $error"
    }
}

fun keys(
    byName: Map<Name, UByte> = mapOf(),
    byId: Map<Id, UByte> = mapOf(),
    byAlias: Map<Alias, UByte> = mapOf(),
    byOption: Map<String?, UByte> = mapOf(),
    wrapped: Map<Name, UByte> = mapOf(),
) = Keys(byName, byId, byAlias, byOption, Wrapped(wrapped))

fun main() {
    val input = File("input.json").readText()
    val value = Json.decodeFromString(Keys.serializer(), input)
    val expected = keys(
        byName = mapOf(Name("") to 1u, Name("a") to 2u, Name("null") to 3u),
        byId = mapOf(Id(7u) to 4u),
        byAlias = mapOf(Alias(Name("b")) to 5u),
        byOption = mapOf("" to 6u, "null" to 7u),
        wrapped = mapOf(Name("null") to 8u),
    )
    check(value == expected) { "decoded mismatch:\n  $value\n  $expected" }

    // A `None` key is an error, as in Rust.
    for (bad in listOf(
        keys(byName = mapOf(Name(null) to 1u)),
        keys(byId = mapOf(Id(null) to 1u)),
        keys(byAlias = mapOf(Alias(Name(null)) to 1u)),
        keys(byOption = mapOf(null to 1u)),
        keys(wrapped = mapOf(Name(null) to 1u)),
    )) {
        throws("key must be a string") { Json.encodeToString(Keys.serializer(), bad) }
    }

    // A newtype struct over a map is written through the streaming encoder.
    val wrapped = Wrapped(mapOf(Name("null") to 8u, Name("") to 9u))
    val wrappedJson = """{"null":8,"":9}"""
    check(Json.encodeToString(Wrapped.serializer(), wrapped) == wrappedJson) { "wrapped write" }
    check(Json.decodeFromString(Wrapped.serializer(), wrappedJson) == wrapped) { "wrapped read" }
    throws("key must be a string") {
        Json.encodeToString(Wrapped.serializer(), Wrapped(mapOf(Name(null) to 1u)))
    }

    // A key that is not a `u32` is an error, as in Rust.
    for (bad in listOf("x", "-1", "4294967296", "null")) {
        val json = """{"by_name":{},"by_id":{"$bad":1},"by_alias":{},"by_option":{},"wrapped":{}}"""
        val read = runCatching { Json.decodeFromString(Keys.serializer(), json) }
        check(read.exceptionOrNull() is SerializationException) { "read the key $bad as $read" }
    }

    println("JSON:" + Json.encodeToString(Keys.serializer(), value))
    println("JSON:" + Json.encodeToString(Keys.serializer(), expected))
}
"#,
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: Keys = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read Kotlin's JSON: {e}\n{output}"));
        assert_eq!(value, sample, "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
    for bad in ["x", "-1", "4294967296", "null"] {
        let json = format!(
            r#"{{"by_name":{{}},"by_id":{{"{bad}":1}},"by_alias":{{}},"by_option":{{}},"wrapped":{{}}}}"#
        );
        assert!(serde_json::from_str::<Keys>(&json).is_err(), "{bad}");
    }
}
