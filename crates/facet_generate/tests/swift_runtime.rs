#![cfg(feature = "swift")]
#![allow(
    clippy::use_self,
    reason = "A fixture names its own type, as user code does."
)]
// Copyright (c) Facebook, Inc. and its affiliates
// SPDX-License-Identifier: MIT OR Apache-2.0

pub mod common;

use common::{Choice, Test};
use facet_generate::generation::{
    CodeGeneratorConfig,
    bincode::BincodePlugin,
    indent::IndentWrite,
    json::JsonPlugin,
    plugin::{EmitContext, EmitterPlugin},
    swift,
};
use std::{
    fmt::Write as _,
    fs::File,
    io::{self, Write as _},
    path::Path,
    process::Command,
};

#[test]
fn test_swift_runtime_autotests() {
    let runtime_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime/swift");

    let status = Command::new("swift")
        .current_dir(runtime_path.to_str().unwrap())
        .arg("test")
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn test_swift_bincode_runtime_on_simple_data() {
    let dir = tempfile::tempdir().unwrap();
    let config = CodeGeneratorConfig::new("Testing".to_string());
    let registry = common::get_simple_registry();
    let mut installer =
        swift::Installer::new(config.module_name(), dir.path()).plugin(BincodePlugin);
    installer.install_module(&config, &registry).unwrap();
    installer.install_serde_runtime().unwrap();

    let reference = bincode::serialize(&Test {
        a: vec![4, 6],
        b: (-3, 5),
        c: Choice::C { x: 7 },
    })
    .unwrap();

    std::fs::create_dir_all(dir.path().join("Sources/main")).unwrap();
    let main_path = dir.path().join("Sources/main/main.swift");
    let mut main = File::create(main_path).unwrap();
    writeln!(
        main,
        r#"
import Serde
import Testing

var input : [UInt8] = [{0}]
let value = try Test.bincodeDeserialize(input: input)

let value2 = Test.init(
    a: [4, 6],
    b: (-3, 5),
    c: Choice.c(x: 7)
)
assert(value == value2, "value != value2")

let output = try value2.bincodeSerialize()
assert(input == output, "input != output")

input += [0]
do {{
    let _ = try Test.bincodeDeserialize(input: input)
    assertionFailure("Was expecting an error")
}}
catch {{}}

do {{
    let input2 : [UInt8] = [0, 1]
    let _ = try Test.bincodeDeserialize(input: input2)
    assertionFailure("Was expecting an error")
}}
catch {{}}
"#,
        reference
            .iter()
            .map(|x| format!("{x}"))
            .collect::<Vec<_>>()
            .join(", "),
    )
    .unwrap();

    let mut file = File::create(dir.path().join("Package.swift")).unwrap();
    write!(
        file,
        r#"// swift-tools-version:6.0

import PackageDescription

let package = Package(
    name: "Testing",
    platforms: [.macOS(.v15)],
    targets: [
        .target(
            name: "Serde",
            dependencies: []),
        .target(
            name: "Testing",
            dependencies: ["Serde"]),
        .target(
            name: "main",
            dependencies: ["Serde", "Testing"]
        ),
    ]
)
"#
    )
    .unwrap();

    let status = Command::new("swift")
        .current_dir(dir.path())
        .arg("run")
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn test_swift_bincode_runtime_on_supported_types() {
    let dir = tempfile::tempdir().unwrap();
    let config = CodeGeneratorConfig::new("Testing".to_string());
    let registry = common::get_swift_registry();
    let mut installer =
        swift::Installer::new(config.module_name(), dir.path()).plugin(BincodePlugin);
    installer.install_module(&config, &registry).unwrap();
    installer.install_serde_runtime().unwrap();

    std::fs::create_dir_all(dir.path().join("Sources/main")).unwrap();
    let main_path = dir.path().join("Sources/main/main.swift");
    let mut main = File::create(main_path).unwrap();

    let positive_encodings = common::get_swift_positive_samples()
        .iter()
        .map(|bytes| quote_bytes(bytes))
        .collect::<Vec<_>>()
        .join(", ");

    writeln!(
        main,
        r#"
import Serde
import Testing

let positive_inputs : [[UInt8]] = [{positive_encodings}]

for input in positive_inputs {{
    let value = try SwiftSerdeData.bincodeDeserialize(input: input)
    let output = try value.bincodeSerialize()
    assert(input == output, "input != output:\n  \(input)\n  \(output)")

    // Test self-equality by comparing serialized bytes.
    let value2 = try SwiftSerdeData.bincodeDeserialize(input: input)
    let output2 = try value2.bincodeSerialize()
    assert(input == output2, "Two deserializations of same input should re-serialize identically: \(input)")

    // Test simple mutations of the input.
    for i in 0..<min(40, input.count) {{
        var input3 = input
        input3[i] ^= 0x80
        if let value3 = try? SwiftSerdeData.bincodeDeserialize(input: input3) {{
            let output3 = try value3.bincodeSerialize()
            assert(output3 != input, "Modified input should round-trip to different bytes:\n  \(input)\n  \(input3)")
        }}
    }}

}}
"#,
    )
    .unwrap();

    let mut file = File::create(dir.path().join("Package.swift")).unwrap();
    write!(
        file,
        r#"// swift-tools-version:6.0

import PackageDescription

let package = Package(
    name: "Testing",
    platforms: [.macOS(.v15)],
    targets: [
        .target(
            name: "Serde",
            dependencies: []),
        .target(
            name: "Testing",
            dependencies: ["Serde"]),
        .target(
            name: "main",
            dependencies: ["Serde", "Testing"]
        ),
    ]
)
"#
    )
    .unwrap();

    let status = Command::new("swift")
        .current_dir(dir.path())
        .arg("run")
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn test_swift_bincode_runtime_on_uuid_data() {
    let dir = tempfile::tempdir().unwrap();
    let config = CodeGeneratorConfig::new("Testing".to_string());
    let registry = common::get_uuid_registry();
    let mut installer =
        swift::Installer::new(config.module_name(), dir.path()).plugin(BincodePlugin);
    installer.install_module(&config, &registry).unwrap();
    installer.install_serde_runtime().unwrap();

    let reference = common::get_uuid_reference_bytes();
    let id_str = common::UUID_ID.to_string();
    let parent_id_str = common::UUID_PARENT_ID.to_string();

    std::fs::create_dir_all(dir.path().join("Sources/main")).unwrap();
    let main_path = dir.path().join("Sources/main/main.swift");
    let mut main = File::create(main_path).unwrap();
    writeln!(
        main,
        r#"
import Foundation
import Serde
import Testing

let input: [UInt8] = [{bytes}]
let value = try UuidData.bincodeDeserialize(input: input)

let expectedId = UUID(uuidString: "{id}")!
let expectedParentId = UUID(uuidString: "{parent_id}")!
assert(value.id == expectedId, "id mismatch: \(value.id)")
assert(value.parentId == expectedParentId, "parentId mismatch: \(String(describing: value.parentId))")

let output = try value.bincodeSerialize()
assert(input == output, "roundtrip failed: \(input) != \(output)")

print("UUID roundtrip: PASSED")
"#,
        bytes = reference.iter().map(|x| format!("{x}")).collect::<Vec<_>>().join(", "),
        id = id_str,
        parent_id = parent_id_str,
    )
    .unwrap();

    let mut file = File::create(dir.path().join("Package.swift")).unwrap();
    write!(
        file,
        r#"// swift-tools-version:6.0

import PackageDescription

let package = Package(
    name: "Testing",
    platforms: [.macOS(.v15)],
    targets: [
        .target(
            name: "Serde",
            dependencies: []),
        .target(
            name: "Testing",
            dependencies: ["Serde"]),
        .target(
            name: "main",
            dependencies: ["Serde", "Testing"]
        ),
    ]
)
"#
    )
    .unwrap();

    let status = Command::new("swift")
        .current_dir(dir.path())
        .arg("run")
        .status()
        .unwrap();
    assert!(status.success());
}

fn quote_bytes(bytes: &[u8]) -> String {
    format!(
        "[{}]",
        bytes
            .iter()
            .map(|x| format!("{x}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// Round-trips a `kv::Entry`, which holds ROOT types (a struct, unit and data
/// enums, and an enum sharing its name with a `kv` struct), through the `Kv`
/// target, which names them from the root package's target (`Example.Shared`).
///
/// Only `kv` references ROOT: a ROOT type holding `kv::Entry` would make the
/// two targets depend on each other, which the installer rejects.
#[test]
fn test_swift_bincode_runtime_from_namespace_to_root() {
    use common::across_namespaces::to_root::{Level, Outcome, Presence, Shared, kv};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .generate(&common::across_namespaces::to_root::get_namespace_registry())
        .unwrap();

    let reference = bincode::serialize(&kv::Entry {
        shared: Shared { id: 7 },
        level: Level::High,
        outcome: Outcome::Score(42),
        status: Presence::Offline,
        local: kv::Presence { since: 9 },
    })
    .unwrap();

    std::fs::create_dir_all(dir.path().join("Sources/main")).unwrap();
    let mut main = File::create(dir.path().join("Sources/main/main.swift")).unwrap();
    writeln!(
        main,
        r#"
import Example
import Kv

let input: [UInt8] = [{bytes}]
let value = try Kv.Entry.bincodeDeserialize(input: input)

let expected = Kv.Entry(
    shared: Example.Shared(id: 7),
    level: Example.Level.high,
    outcome: Example.Outcome.score(42),
    status: Example.Presence.offline,
    local: Kv.Presence(since: 9)
)
assert(value == expected, "value mismatch: \(value)")

let output = try value.bincodeSerialize()
assert(input == output, "roundtrip failed: \(input) != \(output)")

print("Namespace to root roundtrip: PASSED")
"#,
        bytes = reference
            .iter()
            .map(|x| format!("{x}"))
            .collect::<Vec<_>>()
            .join(", "),
    )
    .unwrap();

    // The generated manifest, plus an executable target to run.
    let mut file = File::create(dir.path().join("Package.swift")).unwrap();
    write!(
        file,
        r#"// swift-tools-version:6.0

import PackageDescription

let package = Package(
    name: "Example",
    platforms: [.macOS(.v15)],
    targets: [
        .target(
            name: "Serde",
            dependencies: []),
        .target(
            name: "Example",
            dependencies: ["Serde"]),
        .target(
            name: "Kv",
            dependencies: ["Example", "Serde"]),
        .target(
            name: "main",
            dependencies: ["Example", "Kv"]
        ),
    ]
)
"#
    )
    .unwrap();

    let status = Command::new("swift")
        .current_dir(dir.path())
        .arg("run")
        .status()
        .unwrap();
    assert!(status.success());
}

/// `char`s of one to four UTF-8 bytes, in a sequence, an option and a map,
/// which Swift declares as `Character` (#213).
#[allow(clippy::unsafe_derive_deserialize)]
mod char_fixture {
    use std::collections::BTreeMap;

    use facet::Facet;
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct CharData {
        pub ascii: char,
        pub two_bytes: char,
        pub three_bytes: char,
        pub four_bytes: char,
        pub chars: Vec<char>,
        pub maybe_char: Option<char>,
        pub no_char: Option<char>,
        pub by_char: BTreeMap<char, char>,
        pub letter: Letter,
    }

    /// Nothing but a `char`, so that a value that isn't one is rejected by
    /// the `char` and not by what follows it.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Letter(pub char);

    /// The value the Swift side also builds, field for field.
    pub fn sample() -> CharData {
        CharData {
            ascii: 'a',
            two_bytes: 'é',
            three_bytes: '€',
            four_bytes: '🦀',
            chars: vec!['z', 'ß', '✓', '😀'],
            maybe_char: Some('🦀'),
            no_char: None,
            by_char: BTreeMap::from([('k', '🦀')]),
            letter: Letter('Ω'),
        }
    }

    /// The same value in Swift, as the generated types spell it, and
    /// `Character`s that are more than one Unicode scalar value: a letter and
    /// a combining accent, a flag, a line break and a skin-toned emoji.
    pub const SWIFT_SAMPLE: &str = r#"
let sample = CharData(
    ascii: "a",
    twoBytes: "é",
    threeBytes: "€",
    fourBytes: "🦀",
    chars: ["z", "ß", "✓", "😀"],
    maybeChar: "🦀",
    noChar: nil,
    byChar: ["k": "🦀"],
    letter: Letter(value: "Ω")
)
let notChars: [Character] = ["e\u{301}", "🇬🇧", "\r\n", "👍🏽"]
"#;
}

/// Round-trips `char`s of one to four UTF-8 bytes between Rust's `bincode`
/// and the generated Swift: Swift decodes Rust's bytes into the value it
/// builds itself and encodes both back into those bytes. A `Character` that
/// isn't exactly one Unicode scalar value isn't serialized, and bytes that
/// aren't the UTF-8 encoding of one aren't deserialized (#213).
#[test]
fn test_swift_bincode_runtime_on_chars() {
    use char_fixture::{CharData, SWIFT_SAMPLE, sample};

    // Rust's `bincode` writes a `char` as its UTF-8 bytes, with no length.
    assert_eq!(bincode::serialize(&'a').unwrap(), b"a");
    assert_eq!(bincode::serialize(&'🦀').unwrap(), "🦀".as_bytes());

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .generate(&facet_generate::reflect!(CharData).unwrap())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    run_swift_main(
        dir.path(),
        &format!(
            r#"
import Serde
import Example
{SWIFT_SAMPLE}
let input: [UInt8] = {input}
let value = try CharData.bincodeDeserialize(input: input)
precondition(value == sample, "decoded mismatch:\n  \(value)\n  \(sample)")
for output in [try value.bincodeSerialize(), try sample.bincodeSerialize()] {{
    precondition(output == input, "roundtrip failed:\n  \(input)\n  \(output)")
}}

for bad in notChars {{
    do {{
        _ = try Letter(value: bad).bincodeSerialize()
        fatalError("serialized a bad char: \(bad.unicodeScalars.map {{ $0.value }})")
    }} catch is SerializationError {{}}
}}

// Bytes that aren't the UTF-8 encoding of one: a continuation byte first, a
// byte UTF-8 never uses, a lead byte followed by something other than a
// continuation or by too few of them, overlong encodings, a surrogate, and a
// code point past U+10FFFF.
let notUtf8: [[UInt8]] = [
    [0x80],
    [0xff],
    [0xc3, 0x41],
    [0xf0, 0x9f],
    [0xc0, 0x80],
    [0xe0, 0x80, 0x80],
    [0xf0, 0x80, 0x80, 0x80],
    [0xed, 0xa0, 0x80],
    [0xf4, 0x90, 0x80, 0x80],
]
for bad in notUtf8 {{
    do {{
        _ = try Letter.bincodeDeserialize(input: bad)
        fatalError("deserialized a bad char: \(bad)")
    }} catch is DeserializationError {{}}
}}

print("Chars roundtrip: PASSED")
"#,
            input = quote_bytes(&reference),
        ),
    );
}

/// Round-trips a tuple nested in a tuple, alone and inside a list, an option,
/// a map's value, a `[T; N]` and an enum variant, between Rust's `bincode` and
/// the generated Swift: Swift decodes Rust's bytes and encodes them, and the
/// value it builds itself, back into those bytes. A type holding a list of
/// native tuples isn't `Equatable`, nor is a tuple of tuples, so the decoded
/// value is checked an element at a time.
#[test]
fn test_swift_bincode_runtime_on_nested_tuples() {
    use common::tuples::{SWIFT_SAMPLE, get_swift_registry, swift_sample};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .generate(&get_swift_registry())
        .unwrap();

    let reference = bincode::serialize(&swift_sample()).unwrap();

    run_swift_main(
        dir.path(),
        &format!(
            r#"
import Serde
import Example
{SWIFT_SAMPLE}
let input: [UInt8] = {input}
let value = try SwiftPairs.bincodeDeserialize(input: input)
precondition(value.nested.1.0 == "one", "tuple in a tuple: \(value.nested)")
precondition(value.deep.0.1.1 == 4, "tuple in a tuple in a tuple: \(value.deep)")
precondition(value.list[1].1.0 == "bc", "tuple in a tuple in a list: \(value.list)")
precondition(value.layered[0].1[0].1.0 == "l", "list of tuples in a tuple in a list: \(value.layered)")
precondition(value.maybe?.1.0 == "maybe", "tuple in a tuple in an option: \(String(describing: value.maybe))")
precondition(value.byPair[5]?.1.1 == 6, "tuple in a tuple as a map value: \(value.byPair)")
precondition(value.fixed[1].1.0 == 15, "tuple in a tuple in an array: \(value.fixed)")
guard case let .tuple(field0, _) = value.pairings[0], field0.1.0 == "t" else {{
    fatalError("tuple in a tuple in a variant: \(value.pairings)")
}}
for output in [try value.bincodeSerialize(), try sample.bincodeSerialize()] {{
    precondition(output == input, "roundtrip failed:\n  \(input)\n  \(output)")
}}

print("Nested tuples roundtrip: PASSED")
"#,
            input = quote_bytes(&reference),
        ),
    );
}

/// Round-trips tuple structs and a tuple variant with no fields left through
/// bincode between Rust and the generated Swift (#315).
#[test]
fn test_swift_bincode_runtime_on_empty_tuples() {
    use common::empty_tuples::{get_registry, sample};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    run_swift_main(
        dir.path(),
        &format!(
            r#"
import Serde
import Example

let input: [UInt8] = {input}
let value = try Holder.bincodeDeserialize(input: input)
let expected = Holder(empty: Empty(), skipped: Skipped(), variants: [.gone, .kept(7)])
precondition(value == expected, "mismatch: \(value)")
let empty = try Empty.bincodeDeserialize(input: [])
precondition(empty == Empty(), "empty tuple struct")
for output in [try value.bincodeSerialize(), try expected.bincodeSerialize()] {{
    precondition(output == input, "roundtrip failed:\n  \(input)\n  \(output)")
}}

print("Empty tuples roundtrip: PASSED")
"#,
            input = quote_bytes(&reference),
        ),
    );
}

/// Generates Swift with both plugins for a struct with every field skipped,
/// and for enums that mix unit variants with variants that have no fields
/// left. The code builds, and round-trips through bincode between Rust and
/// Swift (#316).
#[test]
fn test_swift_bincode_runtime_on_empty_structs_with_both_plugins() {
    use common::empty_structs::{get_registry, sample};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    run_swift_main(
        dir.path(),
        &format!(
            r#"
import Serde
import Example

let input: [UInt8] = {input}
let value = try Holder.bincodeDeserialize(input: input)
let output = try value.bincodeSerialize()
precondition(output == input, "roundtrip failed:\n  \(input)\n  \(output)")

print("Empty structs roundtrip: PASSED")
"#,
            input = quote_bytes(&reference),
        ),
    );
}

/// Round-trips a `PhantomData` field and payload through bincode between Rust
/// and the generated Swift. Rust writes no bytes for a `PhantomData`, so Swift
/// declares it as `()`, as it declares the `()` beside it (#336). A struct that
/// holds `()` is not `Equatable`, so the test compares the bytes.
#[test]
fn test_swift_bincode_runtime_on_phantom_data() {
    use common::phantom_data::{get_registry, sample};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    run_swift_main(
        dir.path(),
        &format!(
            r#"
import Serde
import Example

let input: [UInt8] = {input}
let value = try Holder.bincodeDeserialize(input: input)
let expected = Holder(unit: (), phantom: (), events: [.a(()), .kept(7)])
for output in [try value.bincodeSerialize(), try expected.bincodeSerialize()] {{
    precondition(output == input, "roundtrip failed:\n  \(input)\n  \(output)")
}}

print("PhantomData roundtrip: PASSED")
"#,
            input = quote_bytes(&reference),
        ),
    );
}

/// Round-trips a transparent wrapper whose field has `fg::bytes` through
/// bincode between Rust and the generated Swift, directly, in an `Optional`, in
/// an array and as a dictionary value (#341). Swift declares bytes and a
/// sequence of `u8` both as `[UInt8]`.
#[test]
fn test_swift_bincode_runtime_on_bytes_wrappers() {
    use common::bytes_wrappers::{get_registry, sample};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    run_swift_main(
        dir.path(),
        &format!(
            r#"
import Serde
import Example

let input: [UInt8] = {input}
let value = try Holder.bincodeDeserialize(input: input)
let expected = Holder(
    one: [1, 2, 255],
    some: [128],
    none: nil,
    many: [[], [0, 200]],
    named: ["a": [7]]
)
precondition(value == expected, "mismatch: \(value)")
for output in [try value.bincodeSerialize(), try expected.bincodeSerialize()] {{
    precondition(output == input, "roundtrip failed:\n  \(input)\n  \(output)")
}}

print("Bytes wrappers roundtrip: PASSED")
"#,
            input = quote_bytes(&reference),
        ),
    );
}

/// Reads the variants of enums with a skipped variant from Rust's bincode, and
/// writes them so that Rust reads them back. Rust writes the declaration index
/// and reads the position among the kept variants (#332).
#[test]
fn test_swift_bincode_runtime_on_skipped_variants() {
    use common::skipped_variants::{get_registry, rust_reads, rust_writes};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .generate(&get_registry())
        .unwrap();

    run_swift_main(
        dir.path(),
        &format!(
            r#"
import Serde
import Example

let rustWrites: [UInt8] = {rust_writes}
let rustReads: [UInt8] = {rust_reads}
let expected = Holder(
    levels: [.high, .low, .mid],
    messages: [.count(9), .text("t"), .point(x: 1, y: 2)],
    modes: [.off, .on]
)
let value = try Holder.bincodeDeserialize(input: rustWrites)
precondition(value == expected, "read Rust's bytes as: \(value)")
for output in [try value.bincodeSerialize(), try expected.bincodeSerialize()] {{
    precondition(output == rustReads, "wrote bytes that Rust does not read:\n  \(rustReads)\n  \(output)")
}}

print("Skipped variants: PASSED")
"#,
            rust_writes = quote_bytes(&rust_writes()),
            rust_reads = quote_bytes(&rust_reads()),
        ),
    );
}

/// Two structs that hold each other by value. Only the `Option` in `Head`
/// keeps the value finite, so Swift needs a box for a member of the cycle
/// (#309).
#[allow(clippy::unsafe_derive_deserialize)]
mod cross_recursion {
    use facet::Facet;
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Head {
        pub label: String,
        pub tail: Option<Box<Tail>>,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Tail {
        pub depth: u32,
        pub head: Head,
    }

    pub fn sample() -> Head {
        Head {
            label: "a".to_string(),
            tail: Some(Box::new(Tail {
                depth: 1,
                head: Head {
                    label: "b".to_string(),
                    tail: None,
                },
            })),
        }
    }
}

/// Round-trips two structs that hold each other by value through bincode
/// between Rust and the generated Swift (#309).
#[test]
fn test_swift_bincode_runtime_on_cross_recursion() {
    use cross_recursion::{Head, sample};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .generate(&facet_generate::reflect!(Head).unwrap())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    run_swift_main(
        dir.path(),
        &format!(
            r#"
import Serde
import Example

let input: [UInt8] = {input}
let value = try Head.bincodeDeserialize(input: input)
let expected = Head(label: "a", tail: Tail(depth: 1, head: Head(label: "b", tail: nil)))
precondition(value == expected, "mismatch: \(value)")
for output in [try value.bincodeSerialize(), try expected.bincodeSerialize()] {{
    precondition(output == input, "roundtrip failed:\n  \(input)\n  \(output)")
}}

print("Cross recursion roundtrip: PASSED")
"#,
            input = quote_bytes(&reference),
        ),
    );
}

/// A struct that holds itself and a second struct in one tuple field. The box
/// of that field breaks both cycles, so the second struct has no box and the
/// JSON plugin synthesizes its coding. This built with 0.22.6 and must still
/// build (#309).
#[allow(clippy::unsafe_derive_deserialize)]
mod cycle_broken_by_itself {
    use facet::Facet;
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Node {
        pub link: (u8, Option<Box<Node>>, Option<Box<Edge>>),
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Edge {
        pub weight: u32,
        pub to: Node,
    }

    pub fn sample() -> Node {
        Node {
            link: (
                1,
                Some(Box::new(Node {
                    link: (2, None, None),
                })),
                Some(Box::new(Edge {
                    weight: 3,
                    to: Node {
                        link: (4, None, None),
                    },
                })),
            ),
        }
    }
}

/// Round-trips a struct that holds itself and a second struct in one tuple
/// field through JSON between `serde_json` and the generated Swift (#309).
#[test]
fn test_swift_json_runtime_on_cycle_broken_by_itself() {
    use cycle_broken_by_itself::{Node, sample};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .generate(&facet_generate::reflect!(Node).unwrap())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();

    let outputs = run_swift_main(
        dir.path(),
        &format!(
            r#"
import Foundation
import Serde
import Example

let input: [UInt8] = {input}
let value = try Node.jsonDeserialize(input: input)
let expected = Node(link: (1, Node(link: (2, nil, nil)), Edge(weight: 3, to: Node(link: (4, nil, nil)))))
precondition(value == expected, "mismatch: \(value)")

print("JSON:" + String(decoding: try value.jsonSerialize(), as: UTF8.self))
print("JSON:" + String(decoding: try expected.jsonSerialize(), as: UTF8.self))
"#,
            input = quote_bytes(&reference),
        ),
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    for output in &outputs {
        let value: Node = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read Swift's JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
    }
}

/// Structs on a cycle that the box of a member breaks, in the
/// shapes whose generated JSON coding changed in 0.23 (#309). The box is
/// not `Codable`, so each struct with a member in a box needs hand-written
/// coding. The root `Foo` holds a struct with its name from another namespace.
/// That is not a cycle, so the coding of the root `Foo` is synthesized.
#[allow(clippy::unsafe_derive_deserialize)]
mod json_cycles {
    use facet::Facet;
    use facet_generate as fg;
    use serde::{Deserialize, Serialize};

    /// A cycle through three structs, with an `Option` on one edge only.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct First {
        pub second: Second,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Second {
        pub third: Third,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Third {
        pub first: Option<Box<First>>,
    }

    /// Two structs that hold each other, one of them through a tuple field.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Fore {
        pub pair: (u8, Option<Box<Aft>>),
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Aft {
        pub fore: Fore,
    }

    /// A newtype struct on a cycle through a second struct.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Link(pub Option<Box<Holder>>);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Holder {
        pub link: Link,
    }

    /// A tuple struct on a cycle through a second struct.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Couple(pub u8, pub Option<Box<Owner>>);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Owner {
        pub couple: Couple,
    }

    pub mod other {
        use super::{Deserialize, Facet, Serialize, fg};

        #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
        #[facet(fg::namespace = "other")]
        pub struct Foo {
            pub x: u8,
        }
    }

    /// A struct with a field of the type with its name in another namespace.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Foo {
        pub other: other::Foo,
    }

    pub fn first() -> First {
        First {
            second: Second {
                third: Third {
                    first: Some(Box::new(First {
                        second: Second {
                            third: Third { first: None },
                        },
                    })),
                },
            },
        }
    }

    pub fn fore() -> Fore {
        Fore {
            pair: (
                1,
                Some(Box::new(Aft {
                    fore: Fore { pair: (2, None) },
                })),
            ),
        }
    }

    pub fn link() -> Link {
        Link(Some(Box::new(Holder { link: Link(None) })))
    }

    pub fn couple() -> Couple {
        Couple(
            1,
            Some(Box::new(Owner {
                couple: Couple(2, None),
            })),
        )
    }

    pub const fn foo() -> Foo {
        Foo {
            other: other::Foo { x: 7 },
        }
    }
}

/// Reads `output`, which Swift wrote, as a `T`, and checks that it is
/// `expected`.
fn check_swift_json<T>(output: &str, expected: &T)
where
    T: serde::de::DeserializeOwned + std::fmt::Debug + PartialEq,
{
    let value: T = serde_json::from_str(output)
        .unwrap_or_else(|e| panic!("Rust could not read Swift's JSON: {e}\n{output}"));
    assert_eq!(&value, expected, "{output}");
}

/// Round-trips structs on a cycle that a box breaks, and a struct with
/// a field of the type with its name in another namespace, through JSON
/// between `serde_json` and the generated Swift. Each of these structs
/// builds only if its JSON coding agrees with the members that the emitter
/// stores in a box (#309).
#[test]
fn test_swift_json_runtime_on_value_type_cycles() {
    use cross_recursion::{Head, sample as head};
    use json_cycles::{Couple, First, Foo, Fore, Link, couple, first, foo, fore, link};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .generate(&facet_generate::reflect!(Head, First, Fore, Link, Couple, Foo).unwrap())
        .unwrap();

    let inputs = [
        serde_json::to_vec(&head()).unwrap(),
        serde_json::to_vec(&first()).unwrap(),
        serde_json::to_vec(&fore()).unwrap(),
        serde_json::to_vec(&link()).unwrap(),
        serde_json::to_vec(&couple()).unwrap(),
        serde_json::to_vec(&foo()).unwrap(),
    ];

    let outputs = run_swift_main(
        dir.path(),
        &format!(
            r#"
import Foundation
import Serde
import Example
import Other

/// Decodes `input` as a `T`, checks it, and prints the JSON of the decoded
/// value and of `expected`.
func roundTrip<T: Codable & Equatable>(_ type: T.Type, _ input: [UInt8], _ expected: T) throws {{
    let value = try JSONDecoder().decode(T.self, from: Data(input))
    precondition(value == expected, "mismatch: \(value)")
    for value in [value, expected] {{
        print("JSON:" + String(decoding: try JSONEncoder().encode(value), as: UTF8.self))
    }}
}}

try roundTrip(Head.self, {head}, Head(label: "a", tail: Tail(depth: 1, head: Head(label: "b", tail: nil))))
try roundTrip(First.self, {first}, First(second: Second(third: Third(first: First(second: Second(third: Third(first: nil)))))))
try roundTrip(Fore.self, {fore}, Fore(pair: (1, Aft(fore: Fore(pair: (2, nil))))))
try roundTrip(Link.self, {link}, Link(value: Holder(link: Link(value: nil))))
try roundTrip(Couple.self, {couple}, Couple(field0: 1, field1: Owner(couple: Couple(field0: 2, field1: nil))))
try roundTrip(Example.Foo.self, {foo}, Example.Foo(other: Other.Foo(x: 7)))
"#,
            head = quote_bytes(&inputs[0]),
            first = quote_bytes(&inputs[1]),
            fore = quote_bytes(&inputs[2]),
            link = quote_bytes(&inputs[3]),
            couple = quote_bytes(&inputs[4]),
            foo = quote_bytes(&inputs[5]),
        ),
    );

    assert_eq!(outputs.len(), 12, "{outputs:?}");
    for output in &outputs[0..2] {
        check_swift_json(output, &head());
    }
    for output in &outputs[2..4] {
        check_swift_json(output, &first());
    }
    for output in &outputs[4..6] {
        check_swift_json(output, &fore());
    }
    for output in &outputs[6..8] {
        check_swift_json(output, &link());
    }
    for output in &outputs[8..10] {
        check_swift_json(output, &couple());
    }
    for output in &outputs[10..12] {
        check_swift_json(output, &foo());
    }
}

/// Recursive structs in each shape that a Swift struct has. Each of them needs
/// a box for the member that holds the struct (#237).
#[allow(clippy::unsafe_derive_deserialize)]
mod boxed {
    use facet::Facet;
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Node {
        pub id: i32,
        pub next: Option<Box<Node>>,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Wrap(pub Option<Box<Wrap>>);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Pair(pub u8, pub Option<Box<Pair>>);

    /// A native tuple is not `Hashable` in Swift, and its `==` is not a
    /// conformance.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Link {
        pub pair: (Option<Box<Link>>, i32),
    }

    /// Each field is a keyword in Swift.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Scope {
        pub r#in: Option<Box<Scope>>,
        pub default: Option<Box<Scope>>,
    }

    /// A type with the name that the box of `Names::next` has, if it can.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[facet(rename = "Box_next")]
    pub struct BoxNext {
        pub on: bool,
    }

    /// The names in this struct are similar to names in the generated code.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Names {
        pub next: (BoxNext, Option<Box<Names>>),
        pub next_box: Option<Box<Names>>,
        pub box_next: BoxNext,
        pub value: Option<Box<Names>>,
        pub new_value: Option<Box<Names>>,
    }

    pub fn node() -> Node {
        Node {
            id: 1,
            next: Some(Box::new(Node { id: 2, next: None })),
        }
    }

    pub fn wrap() -> Wrap {
        Wrap(Some(Box::new(Wrap(None))))
    }

    pub fn pair() -> Pair {
        Pair(1, Some(Box::new(Pair(2, None))))
    }

    pub fn link() -> Link {
        Link {
            pair: (Some(Box::new(Link { pair: (None, 2) })), 1),
        }
    }

    pub fn scope() -> Scope {
        Scope {
            r#in: Some(Box::new(Scope {
                r#in: None,
                default: None,
            })),
            default: None,
        }
    }

    pub fn names() -> Names {
        let leaf = |on| Names {
            next: (BoxNext { on }, None),
            next_box: None,
            box_next: BoxNext { on },
            value: None,
            new_value: None,
        };
        Names {
            next: (BoxNext { on: true }, Some(Box::new(leaf(false)))),
            next_box: None,
            box_next: BoxNext { on: false },
            value: Some(Box::new(leaf(true))),
            new_value: None,
        }
    }

    /// The Swift declarations of the values that the functions of this module
    /// make.
    pub const SWIFT_VALUES: &str = r"
func leaf(_ on: Bool) -> Names {
    Names(next: (Box_next(on: on), nil), nextBox: nil, boxNext: Box_next(on: on), value: nil, newValue: nil)
}

let node = Node(id: 1, next: Node(id: 2, next: nil))
let wrap = Wrap(value: Wrap(value: nil))
let pair = Pair(field0: 1, field1: Pair(field0: 2, field1: nil))
let link = Link(pair: (Link(pair: (nil, 2)), 1))
let scope = Scope(in: Scope(in: nil, default: nil), default: nil)
let names = Names(next: (Box_next(on: true), leaf(false)), nextBox: nil, boxNext: Box_next(on: false), value: leaf(true), newValue: nil)
";
}

/// With no plugin, a recursive struct builds in the Swift 6 language mode. It
/// is compared, hashed and changed as a value, so a change to a copy does not
/// change the original (#237).
///
/// The test runs the package, because `swiftc -typecheck` accepts an
/// initializer that sets a computed property too early, and a build doesn't.
#[test]
fn test_swift_recursive_structs_are_values_with_no_plugin() {
    use boxed::{Link, Names, Node, Pair, Scope, Wrap};
    use cross_recursion::Head;

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .generate(&facet_generate::reflect!(Node, Head, Wrap, Pair, Link, Scope, Names).unwrap())
        .unwrap();

    let main = format!(
        r#"
import Example
{values}
let head = Head(label: "a", tail: Tail(depth: 1, head: Head(label: "b", tail: nil)))

func requireSendable<T: Sendable>(_: T.Type) {{}}
requireSendable(Node.self)
requireSendable(Head.self)
requireSendable(Tail.self)
requireSendable(Wrap.self)
requireSendable(Pair.self)
requireSendable(Link.self)
requireSendable(Scope.self)
requireSendable(Names.self)

/// Changes a copy of `original`, and checks that the copy is different, that
/// `original` is the same, and that the copy is equal again when `undo`
/// changes it back.
func checkEquatable<T: Equatable>(_ original: T, change: (inout T) -> Void, undo: (inout T) -> Void) {{
    let before = original
    var copy = original
    precondition(copy == original, "a copy is not equal: \(original)")
    change(&copy)
    precondition(copy != original, "a change is lost, or it changes the original: \(original)")
    precondition(original == before, "the original changed: \(original)")
    undo(&copy)
    precondition(copy == original, "the change cannot be undone: \(original)")
}}

func checkHashable<T: Hashable>(_ original: T, change: (inout T) -> Void, undo: (inout T) -> Void) {{
    checkEquatable(original, change: change, undo: undo)
    var copy = original
    precondition(copy.hashValue == original.hashValue, "equal values have different hashes")
    var set: Set = [original]
    change(&copy)
    precondition(!set.contains(copy), "the set contains a value that is not in it: \(copy)")
    set.insert(copy)
    undo(&copy)
    set.insert(copy)
    precondition(set.count == 2, "the set contains an equal value two times: \(set)")
}}

checkHashable(node, change: {{ $0.next?.id = 9 }}, undo: {{ $0.next?.id = 2 }})
checkHashable(node, change: {{ $0.next = nil }}, undo: {{ $0.next = Node(id: 2, next: nil) }})
checkHashable(head, change: {{ $0.tail?.head.label = "z" }}, undo: {{ $0.tail?.head.label = "b" }})
checkHashable(wrap, change: {{ $0.value?.value = Wrap(value: nil) }}, undo: {{ $0.value?.value = nil }})
checkHashable(pair, change: {{ $0.field1?.field0 = 9 }}, undo: {{ $0.field1?.field0 = 2 }})
checkHashable(scope, change: {{ $0.in?.default = scope }}, undo: {{ $0.in?.default = nil }})
checkEquatable(link, change: {{ $0.pair.0?.pair.1 = 9 }}, undo: {{ $0.pair.0?.pair.1 = 2 }})
checkEquatable(link, change: {{ $0.pair.1 = 9 }}, undo: {{ $0.pair.1 = 1 }})
checkEquatable(names, change: {{ $0.next.0.on = false }}, undo: {{ $0.next.0.on = true }})
checkEquatable(names, change: {{ $0.value?.boxNext.on = false }}, undo: {{ $0.value?.boxNext.on = true }})
checkEquatable(names, change: {{ $0.newValue = leaf(true) }}, undo: {{ $0.newValue = nil }})
checkEquatable(names, change: {{ $0.nextBox = leaf(true) }}, undo: {{ $0.nextBox = nil }})
"#,
        values = boxed::SWIFT_VALUES,
    );
    write_swift_main(dir.path(), &main);
    // The tools version selects the language mode.
    let manifest_path = dir.path().join("Package.swift");
    let manifest = std::fs::read_to_string(&manifest_path).unwrap();
    let (_, rest) = manifest.split_once('\n').unwrap();
    std::fs::write(
        &manifest_path,
        format!("// swift-tools-version: 6.0\n{rest}"),
    )
    .unwrap();

    run_swift_package(dir.path());
}

/// Round-trips recursive structs in each shape through bincode between Rust
/// and the generated Swift.
#[test]
fn test_swift_bincode_runtime_on_recursive_structs() {
    use boxed::{Link, Names, Node, Pair, Scope, Wrap, link, names, node, pair, scope, wrap};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .generate(&facet_generate::reflect!(Node, Wrap, Pair, Link, Scope, Names).unwrap())
        .unwrap();

    let mut main = format!("import Serde\nimport Example\n{}", boxed::SWIFT_VALUES);
    for (name, ty, bytes) in [
        ("node", "Node", bincode::serialize(&node()).unwrap()),
        ("wrap", "Wrap", bincode::serialize(&wrap()).unwrap()),
        ("pair", "Pair", bincode::serialize(&pair()).unwrap()),
        ("link", "Link", bincode::serialize(&link()).unwrap()),
        ("scope", "Scope", bincode::serialize(&scope()).unwrap()),
        ("names", "Names", bincode::serialize(&names()).unwrap()),
    ] {
        let input = quote_bytes(&bytes);
        write!(
            main,
            r#"
do {{
    let input: [UInt8] = {input}
    let value = try {ty}.bincodeDeserialize(input: input)
    precondition(value == {name}, "mismatch: \(value)")
    let output = try value.bincodeSerialize()
    precondition(output == input, "{ty}: the bytes are different: \(output)")
}}
"#
        )
        .unwrap();
    }
    run_swift_main(dir.path(), &main);
}

/// Round-trips recursive structs in each shape through JSON between
/// `serde_json` and the generated Swift.
///
/// The test doesn't round-trip a `Wrap`, because each of its values is `null` in JSON.
/// `test_swift_json_runtime_on_value_type_cycles` has a newtype struct with a
/// box.
#[test]
fn test_swift_json_runtime_on_recursive_structs() {
    use boxed::{Link, Names, Node, Pair, Scope, Wrap, link, names, node, pair, scope};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .generate(&facet_generate::reflect!(Node, Wrap, Pair, Link, Scope, Names).unwrap())
        .unwrap();

    let mut main = format!("import Serde\nimport Example\n{}", boxed::SWIFT_VALUES);
    for (name, ty, bytes) in [
        ("node", "Node", serde_json::to_vec(&node()).unwrap()),
        ("pair", "Pair", serde_json::to_vec(&pair()).unwrap()),
        ("link", "Link", serde_json::to_vec(&link()).unwrap()),
        ("scope", "Scope", serde_json::to_vec(&scope()).unwrap()),
        ("names", "Names", serde_json::to_vec(&names()).unwrap()),
    ] {
        let input = quote_bytes(&bytes);
        write!(
            main,
            r#"
do {{
    let input: [UInt8] = {input}
    let value = try {ty}.jsonDeserialize(input: input)
    precondition(value == {name}, "mismatch: \(value)")
    print("JSON:" + String(decoding: try value.jsonSerialize(), as: UTF8.self))
}}
"#
        )
        .unwrap();
    }

    let outputs = run_swift_main(dir.path(), &main);
    assert_eq!(outputs.len(), 5, "{outputs:?}");
    check_swift_json(&outputs[0], &node());
    check_swift_json(&outputs[1], &pair());
    check_swift_json(&outputs[2], &link());
    check_swift_json(&outputs[3], &scope());
    check_swift_json(&outputs[4], &names());
}

/// 128-bit integers in each position that the plugins code differently (#487).
#[allow(clippy::unsafe_derive_deserialize)]
mod wide {
    use std::collections::{BTreeMap, BTreeSet};

    use facet::Facet;
    use serde::{Deserialize, Serialize};

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Wide {
        pub signed: i128,
        pub unsigned: u128,
        pub all_signed: Vec<i128>,
        pub all_unsigned: Vec<u128>,
        pub some_signed: Option<i128>,
        pub some_unsigned: Option<u128>,
        pub no_signed: Option<i128>,
        pub options: Vec<Option<u128>>,
        pub fixed: [i128; 2],
        pub pair: (i128, u128),
        pub by_name: BTreeMap<String, i128>,
        /// One entry in each map and set, because Swift does not keep an order.
        pub by_signed: BTreeMap<i128, u128>,
        pub by_unsigned: BTreeMap<u128, i128>,
        pub set: BTreeSet<i128>,
        pub newtype: NewType,
        pub choices: Vec<Choice>,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct NewType(pub i128);

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Choice {
        Signed(i128),
        Both(i128, u128),
        Named { unsigned: u128 },
    }

    /// The low half of a value that has the same low half as another one.
    const LOW: i128 = 0x0102_0304_0506_0708;
    const HIGH: i128 = 1 << 64;

    /// The extremes, and pairs that are different in only one half.
    pub const SIGNED: [i128; 10] = [
        i128::MIN,
        i128::MAX,
        0,
        1,
        -1,
        -HIGH,
        HIGH + LOW,
        2 * HIGH + LOW,
        HIGH + LOW + 1,
        -HIGH - LOW,
    ];

    pub const UNSIGNED: [u128; 7] = [
        u128::MIN,
        u128::MAX,
        1,
        1 << 64,
        (1 << 64) + 7,
        (2 << 64) + 7,
        (1 << 64) + 8,
    ];

    pub fn wide() -> Wide {
        Wide {
            signed: i128::MIN,
            unsigned: u128::MAX,
            all_signed: SIGNED.to_vec(),
            all_unsigned: UNSIGNED.to_vec(),
            some_signed: Some(-1),
            some_unsigned: Some(0),
            no_signed: None,
            options: vec![Some(u128::MAX), None],
            fixed: [i128::MAX, i128::MIN],
            pair: (-HIGH, 1 << 64),
            by_name: BTreeMap::from([("min".to_string(), i128::MIN)]),
            by_signed: BTreeMap::from([(i128::MIN, u128::MAX)]),
            by_unsigned: BTreeMap::from([(u128::MAX, i128::MIN)]),
            set: BTreeSet::from([i128::MIN]),
            newtype: NewType(-HIGH - LOW),
            choices: vec![
                Choice::Signed(i128::MIN),
                Choice::Both(-1, u128::MAX),
                Choice::Named {
                    unsigned: u128::MAX,
                },
            ],
        }
    }

    /// Swift code that makes the value of [`wide`], and that uses the fields as
    /// integers of the standard library. The function `checkArithmetic` stops
    /// the program if a result is wrong.
    pub const SWIFT: &str = r#"
let low: Int128 = 0x0102_0304_0506_0708
let high: Int128 = 1 << 64
let unsignedHigh: UInt128 = 1 << 64
let allSigned: [Int128] = [
    .min, .max, 0, 1, -1, -high, high + low, 2 * high + low, high + low + 1, -high - low,
]
let allUnsigned: [UInt128] = [
    .min, .max, 1, unsignedHigh, unsignedHigh + 7, 2 * unsignedHigh + 7, unsignedHigh + 8,
]
let expected = Wide(
    signed: -170141183460469231731687303715884105728,
    unsigned: 340282366920938463463374607431768211455,
    allSigned: allSigned,
    allUnsigned: allUnsigned,
    someSigned: -1,
    someUnsigned: 0,
    noSigned: nil,
    options: [.max, nil],
    fixed: [.max, .min],
    pair: (-high, unsignedHigh),
    byName: ["min": .min],
    bySigned: [.min: .max],
    byUnsigned: [.max: .min],
    set: [.min],
    newtype: NewType(value: -high - low),
    choices: [.signed(.min), .both(-1, .max), .named(unsigned: .max)]
)

func checkArithmetic(_ value: Wide) {
    let signed: Swift.Int128 = value.signed
    let unsigned: Swift.UInt128 = value.unsigned
    precondition(signed + 1 == -Swift.Int128.max, "addition")
    precondition(unsigned / 2 == Swift.UInt128(Swift.Int128.max), "division")
    precondition(unsigned &+ 1 == 0, "addition with overflow")
    precondition(signed < 0 && value.allSigned.max() == Swift.Int128.max, "comparison")
    precondition(value.allSigned[6] - value.allSigned[8] == -1, "subtraction")
    precondition(value.allSigned[7] >> 64 == 2, "shift")
    precondition(Int(value.allUnsigned[2]) == 1, "conversion")
    precondition(String(unsigned) == "340282366920938463463374607431768211455", "description")
}
"#;
}

/// Sets the deployment target that the 128-bit integers of the Swift standard
/// library need.
fn wide_platforms() -> [String; 1] {
    [r#".macOS("15.0")"#.to_string()]
}

/// The fields are integers of the Swift standard library, and Swift writes the
/// bytes that Rust writes (#487).
#[test]
fn test_swift_bincode_runtime_on_128_bit_integers() {
    use wide::{SWIFT, Wide, wide};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(BincodePlugin)
        .platforms(&wide_platforms())
        .generate(&facet_generate::reflect!(Wide).unwrap())
        .unwrap();

    let input = quote_bytes(&bincode::serialize(&wide()).unwrap());
    let main = format!(
        r#"
import Example
{SWIFT}
let input: [UInt8] = {input}
let value = try Wide.bincodeDeserialize(input: input)
precondition(value == expected, "mismatch: \(value)")
checkArithmetic(value)
for (value, name) in [(value, "decoded"), (expected, "expected")] {{
    let output = try value.bincodeSerialize()
    precondition(output == input, "the bytes of the \(name) value are different: \(output)")
}}
"#
    );
    run_swift_main(dir.path(), &main);
}

/// The fields are integers of the Swift standard library. Swift reads the JSON
/// of `serde_json`, and `serde_json` reads the JSON of Swift (#487).
#[test]
fn test_swift_json_runtime_on_128_bit_integers() {
    use wide::{SWIFT, Wide, wide};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .platforms(&wide_platforms())
        .generate(&facet_generate::reflect!(Wide).unwrap())
        .unwrap();

    let input = quote_bytes(&serde_json::to_vec(&wide()).unwrap());
    let main = format!(
        r#"
import Example
import Serde
{SWIFT}
let value = try Wide.jsonDeserialize(input: {input})
precondition(value == expected, "mismatch: \(value)")
checkArithmetic(value)
print("JSON:" + String(decoding: try value.jsonSerialize(), as: UTF8.self))
print("JSON:" + String(decoding: try expected.jsonSerialize(), as: UTF8.self))

// A value out of range, a fraction and a string are not 128-bit integers.
for (json, name) in [
    ("170141183460469231731687303715884105728", "max + 1"),
    ("-170141183460469231731687303715884105729", "min - 1"),
    ("1.5", "a fraction"),
    ("\"1\"", "a string"),
] {{
    precondition((try? NewType.jsonDeserialize(input: Array(json.utf8))) == nil, "accepted \(name)")
}}
for (json, name) in [
    ("[340282366920938463463374607431768211456]", "max + 1"),
    ("[-1]", "a negative integer"),
] {{
    let value = try? jsonDeserialize([UInt128].self, from: Array(json.utf8))
    precondition(value == nil, "accepted \(name) as a UInt128")
}}
"#
    );
    let outputs = run_swift_main(dir.path(), &main);
    assert_eq!(outputs.len(), 2, "{outputs:?}");
    for output in &outputs {
        check_swift_json(output, &wide());
    }
}

/// The payload of an internally tagged newtype variant is read through the
/// decoder of the runtime that hides the tag, which must read 128-bit integers
/// too (#487).
///
/// Rust writes this JSON, but `serde` can't read a 128-bit integer from an
/// internally tagged enum. So the test compares the JSON of Swift as text.
#[test]
fn test_swift_json_runtime_internal_tagging_reads_128_bit_integers() {
    use std::collections::BTreeMap;

    use facet::Facet;
    use serde::Serialize;

    #[derive(Facet, Serialize)]
    struct Signed {
        value: i128,
    }

    #[derive(Facet, Serialize)]
    struct Unsigned {
        value: u128,
        maybe: Option<u128>,
    }

    #[derive(Facet, Serialize)]
    struct ByName(BTreeMap<String, i128>);

    #[derive(Facet, Serialize)]
    #[repr(C)]
    #[facet(tag = "type")]
    #[serde(tag = "type")]
    enum Tagged {
        Signed(Signed),
        Unsigned(Unsigned),
        ByName(ByName),
        Named { value: i128 },
    }

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .platforms(&wide_platforms())
        .generate(&facet_generate::reflect!(Tagged).unwrap())
        .unwrap();

    let mut main = "import Foundation\nimport Example\n".to_string();
    for (value, swift) in [
        (
            Tagged::Signed(Signed { value: i128::MIN }),
            ".signed(Signed(value: .min))",
        ),
        (
            Tagged::Unsigned(Unsigned {
                value: u128::MAX,
                maybe: Some(u128::MAX),
            }),
            ".unsigned(Unsigned(value: .max, maybe: .max))",
        ),
        (
            Tagged::ByName(ByName(BTreeMap::from([("min".to_string(), i128::MIN)]))),
            r#".byName(ByName(value: ["min": .min]))"#,
        ),
        (Tagged::Named { value: i128::MAX }, ".named(value: .max)"),
    ] {
        let input = quote_bytes(&serde_json::to_vec(&value).unwrap());
        write!(
            main,
            r#"
do {{
    let input: [UInt8] = {input}
    let expected: Tagged = {swift}
    let value = try Tagged.jsonDeserialize(input: input)
    precondition(value == expected, "mismatch: \(value)")
    // `JSONEncoder` doesn't keep the order of the keys.
    let parts = {{ (json: [UInt8]) in
        String(decoding: json, as: UTF8.self)
            .trimmingCharacters(in: ["{{", "}}"]).split(separator: ",").sorted()
    }}
    let output = try value.jsonSerialize()
    precondition(parts(output) == parts(input), "\(parts(output)) != \(parts(input))")
}}
"#
        )
        .unwrap();
    }
    run_swift_main(dir.path(), &main);
}

/// A plugin outside this crate, which makes each struct `Codable` with an object
/// for each shape. It writes the coding of a struct with a member in a box, and
/// Swift synthesizes the coding of every other struct.
///
/// It uses only the public API, and it sets the members with `self.init(...)`,
/// as the plugin guide recommends.
#[derive(Debug)]
struct CodablePlugin;

impl EmitterPlugin<swift::Swift> for CodablePlugin {
    fn type_conformances(&self, _ctx: &EmitContext) -> Vec<String> {
        vec!["Codable".to_string()]
    }

    fn type_body(&self, w: &mut dyn IndentWrite, ctx: &EmitContext) -> io::Result<()> {
        let fields = ctx.fields();
        if !fields.iter().any(|field| ctx.is_indirect(&field.name)) {
            return Ok(());
        }
        let names: Vec<String> = fields.iter().map(|f| swift::field_name(&f.name)).collect();

        writeln!(w, "\nenum CodingKeys: String, CodingKey {{")?;
        writeln!(w, "    case {}", names.join(", "))?;
        writeln!(w, "}}\n\npublic init(from decoder: Decoder) throws {{")?;
        writeln!(
            w,
            "    let container = try decoder.container(keyedBy: CodingKeys.self)"
        )?;
        for (name, field) in names.iter().zip(&fields) {
            let ty = swift::render_type(&field.value, ctx.config);
            writeln!(
                w,
                "    let {name} = try container.decode({ty}.self, forKey: .{name})"
            )?;
        }
        let arguments: Vec<String> = names
            .iter()
            .map(|name| format!("{}: {name}", name.trim_matches('`')))
            .collect();
        writeln!(w, "    self.init({})", arguments.join(", "))?;
        writeln!(w, "}}\n\npublic func encode(to encoder: Encoder) throws {{")?;
        writeln!(
            w,
            "    var container = encoder.container(keyedBy: CodingKeys.self)"
        )?;
        for name in &names {
            writeln!(w, "    try container.encode(self.{name}, forKey: .{name})")?;
        }
        writeln!(w, "}}")
    }
}

/// An initializer from a plugin outside this crate can set a member in a box
/// with `self.init(...)`, for a struct of each shape (#237).
#[test]
fn test_swift_custom_plugin_initializes_members_in_a_box() {
    use boxed::{Node, Pair, Scope, Wrap};
    use cross_recursion::Head;

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(CodablePlugin)
        .generate(&facet_generate::reflect!(Node, Head, Wrap, Pair, Scope).unwrap())
        .unwrap();

    run_swift_main(
        dir.path(),
        r#"
import Foundation
import Example

func roundTrip<T: Codable & Equatable>(_ value: T) throws {
    let data = try JSONEncoder().encode(value)
    let decoded = try JSONDecoder().decode(T.self, from: data)
    precondition(decoded == value, "mismatch: \(decoded)")
}

try roundTrip(Node(id: 1, next: Node(id: 2, next: nil)))
try roundTrip(Head(label: "a", tail: Tail(depth: 1, head: Head(label: "b", tail: nil))))
try roundTrip(Wrap(value: Wrap(value: nil)))
try roundTrip(Pair(field0: 1, field1: Pair(field0: 2, field1: nil)))
try roundTrip(Scope(in: Scope(in: nil, default: nil), default: nil))
"#,
    );
}

/// Types exercising every shape the JSON plugin encodes, whose JSON is
/// `serde_json`'s: the Swift side must read it and write JSON that reads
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
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Maps {
        pub by_string: BTreeMap<String, u32>,
        pub by_int: BTreeMap<u32, String>,
        pub by_negative: BTreeMap<i64, bool>,
        pub by_big: BTreeMap<u128, u8>,
        pub by_bool: BTreeMap<bool, u8>,
        pub by_char: BTreeMap<char, Vec<Option<char>>>,
        pub by_level: BTreeMap<Level, u8>,
        pub by_uuid: BTreeMap<uuid::Uuid, u8>,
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
        #[facet(rename = "renamed-variant")]
        #[serde(rename = "renamed-variant")]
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

    /// Recursive through an optional field, so Swift holds it in a box.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Tree {
        pub value: u32,
        pub left: Option<Box<Tree>>,
        pub right: Option<Box<Tree>>,
    }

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
        pub r#default: bool,
    }

    /// Holds `()` in a variant, so it is not `Equatable` in Swift.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Hollow {
        Nothing(()),
        Something(u8),
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct UnitStruct;

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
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

    /// The value the Swift side also builds, field for field.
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
                escaped: "quote \" backslash \\ slash / tab \t newline \n unicode ✓".to_string(),
            },
            bytes: vec![0, 1, 127, 128, 255],
            nested: Some(Some(5)),
            maybe_chars: vec![Some('x'), None],
            maps: Maps {
                by_string: BTreeMap::from([("one".to_string(), 1), ("two".to_string(), 2)]),
                by_int: BTreeMap::from([(1, "one".to_string()), (20, "twenty".to_string())]),
                by_negative: BTreeMap::from([(-5, true), (i64::MAX, false)]),
                by_big: BTreeMap::from([(u128::MAX, 1)]),
                by_bool: BTreeMap::from([(true, 1), (false, 0)]),
                by_char: BTreeMap::from([('k', vec![Some('v'), None])]),
                by_level: BTreeMap::from([(Level::Low, 1), (Level::High, 2)]),
                by_uuid: BTreeMap::from([(ID, 7)]),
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
                r#default: true,
            },
            unit: (),
            units: vec![(), ()],
            unit_struct: UnitStruct,
            newtype: NewType("wrapped".to_string()),
            tuple_struct: TupleStruct(7, -7),
            tuple: (1, 'q', None),
            nested_tuples: vec![(-1, (true, "yes".to_string()))],
            tuple_map: BTreeMap::from([("pair".to_string(), (1, 2))]),
            unit_values: BTreeMap::from([("a".to_string(), ()), ("b".to_string(), ())]),
            hollow: vec![Hollow::Nothing(()), Hollow::Something(3)],
            array: [1, 2, 3],
            set: BTreeSet::from([3, 1, 2]),
            id: ID,
            ids: vec![ID],
        }
    }

    /// The same value in Swift, as the generated types spell it.
    pub const SWIFT_SAMPLE: &str = r#"
func tree(_ value: UInt32, _ left: Tree?, _ right: Tree?) -> Tree {
    return Tree(value: value, left: left, right: right)
}
let id = UUID(uuidString: "550e8400-e29b-41d4-a716-446655440000")!
let sample = JsonData(
    big: Big(
        u128Max: UInt128.max,
        i128Min: Int128.min,
        i128Max: Int128.max,
        u128Small: 1000,
        i128Negative: -42,
        u64Max: UInt64.max,
        i64Min: Int64.min,
        i64Max: Int64.max
    ),
    floats: Floats(tenth: 0.1, pi: Double.pi, whole: 3.0, tiny: 1e-300, negative: -2.5, optional: nil),
    text: Text(ascii: "a", accented: "é", crab: "🦀", escaped: "quote \" backslash \\ slash / tab \t newline \n unicode ✓"),
    bytes: [0, 1, 127, 128, 255],
    nested: .some(.some(5)),
    maybeChars: ["x", nil],
    maps: Maps(
        byString: ["one": 1, "two": 2],
        byInt: [1: "one", 20: "twenty"],
        byNegative: [-5: true, Int64.max: false],
        byBig: [UInt128.max: 1],
        byBool: [true: 1, false: 0],
        byChar: ["k": ["v", nil]],
        byLevel: [.low: 1, .high: 2],
        byUuid: [id: 7]
    ),
    choices: [
        .unit,
        .newType("new"),
        .char("c"),
        .tuple(1, "t"),
        .struct(a: 1, bee: "b"),
        .struct(a: 2, bee: nil),
        .renamedVariant(-1),
        .nested(.nested(.unit)),
        .big(UInt128.max),
    ],
    levels: [.low, .high],
    internal: [.unit, .wrapped(Point(x: 1, y: -1)), .struct(x: 3, c: "z")],
    adjacent: [.unit, .newType(9), .newType(nil), .tuple(4, "four"), .struct(name: "adj")],
    tree: tree(1, tree(2, nil, nil), tree(3, tree(4, nil, nil), nil)),
    list: .cons(1, .cons(2, .nil)),
    renamed: Renamed(snakeCaseField: 1, explicit: 2, default: true),
    unit: (),
    units: [(), ()],
    unitStruct: UnitStruct(),
    newtype: NewType(value: "wrapped"),
    tupleStruct: TupleStruct(field0: 7, field1: -7),
    tuple: (1, "q", nil),
    nestedTuples: [(-1, (true, "yes"))],
    tupleMap: ["pair": (1, 2)],
    unitValues: ["a": (), "b": ()],
    hollow: [.nothing(()), .something(3)],
    array: [1, 2, 3],
    set: [3, 1, 2],
    id: id,
    ids: [id]
)
"#;
}

/// Writes `main_swift` as the `main` target of the package the installer
/// generated in `dir`, runs it, and returns what it printed on lines starting
/// `JSON:`, without that prefix.
fn run_swift_main(dir: &Path, main_swift: &str) -> Vec<String> {
    write_swift_main(dir, main_swift);
    run_swift_package(dir)
}

/// Runs the `main` target of the package in `dir`, and returns what it printed
/// on lines that start with `JSON:`, without that prefix.
fn run_swift_package(dir: &Path) -> Vec<String> {
    let output = Command::new("swift")
        .current_dir(dir)
        .args(["run", "--disable-index-store", "main"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "swift run failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("JSON:").map(str::to_string))
        .collect()
}

/// Writes `main_swift` as the `main` target of the package the installer
/// generated in `dir`.
fn write_swift_main(dir: &Path, main_swift: &str) {
    std::fs::create_dir_all(dir.join("Sources/main")).unwrap();
    std::fs::write(dir.join("Sources/main/main.swift"), main_swift).unwrap();

    // Add an executable target, depending on every library target, to the
    // generated manifest.
    let manifest_path = dir.join("Package.swift");
    let manifest = std::fs::read_to_string(&manifest_path).unwrap();
    let libraries: Vec<String> = std::fs::read_dir(dir.join("Sources"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != "main")
        .map(|name| format!(r#""{name}""#))
        .collect();
    let main_target = format!(
        "targets: [\n        .executableTarget(name: \"main\", dependencies: [{}]),",
        libraries.join(", ")
    );
    // The package's `targets:` comes after the library product's.
    let at = manifest.rfind("targets: [").unwrap();
    let manifest = format!(
        "{}{main_target}{}",
        &manifest[..at],
        &manifest[at + "targets: [".len()..]
    );
    std::fs::write(&manifest_path, manifest).unwrap();
}

/// Round-trips JSON between `serde_json` and the generated Swift, both ways:
/// Swift decodes what Rust wrote into the value it builds itself, and Rust
/// decodes what Swift wrote — re-encoding the decoded value, and encoding the
/// value it built — back into the original.
#[test]
fn test_swift_json_runtime_round_trips_with_serde_json() {
    use json_fixture::{JsonData, SWIFT_SAMPLE, sample};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .platforms(&wide_platforms())
        .generate(&facet_generate::reflect!(JsonData).unwrap())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();

    let outputs = run_swift_main(
        dir.path(),
        &format!(
            r#"
import Foundation
import Serde
import Example
{SWIFT_SAMPLE}
let input: [UInt8] = {input}
let value = try JsonData.jsonDeserialize(input: input)
// `JsonData` holds `()` and tuples, so it is not `Equatable`: compare its
// fields.
func check(_ same: Bool, _ field: String) {{
    if !same {{ fatalError("decoded \(field) mismatch:\n  \(value)\n  \(sample)") }}
}}
check(value.big == sample.big, "big")
check(value.floats == sample.floats, "floats")
check(value.text == sample.text, "text")
check(value.bytes == sample.bytes, "bytes")
check(value.nested == sample.nested, "nested")
check(value.maybeChars == sample.maybeChars, "maybeChars")
check(value.maps == sample.maps, "maps")
check(value.choices == sample.choices, "choices")
check(value.levels == sample.levels, "levels")
check(value.internal == sample.internal, "internal")
check(value.adjacent == sample.adjacent, "adjacent")
check(value.tree == sample.tree, "tree")
check(value.list == sample.list, "list")
check(value.renamed == sample.renamed, "renamed")
check(value.units.count == 2, "units")
check(value.unitStruct == sample.unitStruct, "unitStruct")
// The registry records `struct EmptyStruct {{}}`, which Rust writes as `{{}}`,
// as a unit struct.
check((try? UnitStruct.jsonDeserialize(input: Array("{{}}".utf8))) != nil, "unit struct from {{}}")
check(value.newtype == sample.newtype, "newtype")
check(value.tupleStruct == sample.tupleStruct, "tupleStruct")
check(value.tuple == sample.tuple, "tuple")
check(value.nestedTuples.count == 1 && value.nestedTuples[0].0 == -1 && value.nestedTuples[0].1 == (true, "yes"), "nestedTuples")
check(value.tupleMap.count == 1 && value.tupleMap["pair"]! == (1, 2), "tupleMap")
check(value.unitValues.keys.sorted() == ["a", "b"], "unitValues")
if case .nothing = value.hollow[0], case .something(3) = value.hollow[1], value.hollow.count == 2 {{}} else {{
    check(false, "hollow")
}}
check(value.array == sample.array, "array")
check(value.set == sample.set, "set")
check(value.id == sample.id && value.ids == sample.ids, "ids")

print("JSON:" + String(decoding: try value.jsonSerialize(), as: UTF8.self))
print("JSON:" + String(decoding: try sample.jsonSerialize(), as: UTF8.self))

// Malformed and truncated input is rejected.
for bad in ["", "{{}}", "[]", String(decoding: input.dropLast(), as: UTF8.self)] {{
    if (try? JsonData.jsonDeserialize(input: Array(bad.utf8))) != nil {{
        fatalError("accepted bad input: \(bad)")
    }}
}}
"#,
            input = quote_bytes(&reference),
        ),
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    for output in &outputs {
        let value: JsonData = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read Swift's JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
    }
}

/// Round-trips tuple structs and a tuple variant with no fields left through
/// JSON between `serde_json` and the generated Swift, which writes each as
/// `[]`, as Rust does (#315).
#[test]
fn test_swift_json_runtime_on_empty_tuples() {
    use common::empty_tuples::{Holder, get_registry, sample};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();

    let outputs = run_swift_main(
        dir.path(),
        &format!(
            r#"
import Foundation
import Serde
import Example

let input: [UInt8] = {input}
let value = try Holder.jsonDeserialize(input: input)
let expected = Holder(empty: Empty(), skipped: Skipped(), variants: [.gone, .kept(7)])
precondition(value == expected, "mismatch: \(value)")

// An empty tuple is `[]`, not `{{}}` or `null`.
for bad in ["{{}}", "null"] {{
    if (try? Empty.jsonDeserialize(input: Array(bad.utf8))) != nil {{
        fatalError("accepted bad empty tuple: \(bad)")
    }}
}}

print("JSON:" + String(decoding: try value.jsonSerialize(), as: UTF8.self))
print("JSON:" + String(decoding: try expected.jsonSerialize(), as: UTF8.self))
"#,
            input = quote_bytes(&reference),
        ),
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: Holder = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read Swift's JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// The generated Swift writes a struct with every field skipped, and variants
/// with no fields left, as `serde_json` does: `{}`, `{"V":{}}`, `{"T":[]}` and
/// `{"S":{}}`. It also reads what `serde_json` writes for them (#316).
#[test]
fn test_swift_json_runtime_on_empty_structs() {
    use common::empty_structs::{check_json_outputs, get_registry, reference_json};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let outputs = run_swift_main(
        dir.path(),
        &format!(
            r#"
import Foundation
import Serde
import Example

print("JSON:" + String(decoding: try Skipped().jsonSerialize(), as: UTF8.self))

let input: [UInt8] = {input}
let value = try Holder.jsonDeserialize(input: input)
print("JSON:" + String(decoding: try value.jsonSerialize(), as: UTF8.self))
"#,
            input = quote_bytes(&reference_json()),
        ),
    );

    check_json_outputs(&outputs);
}

/// Generates Swift for `registry`. Then, for each case, checks that Swift reads
/// the input of the correct length and rejects each input of a wrong length,
/// as `serde_json` does.
fn check_swift_json_lengths(registry: &facet_generate::Registry, cases: &[common::LengthCase]) {
    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .generate(registry)
        .unwrap();

    let mut checks = String::new();
    for case in cases {
        case.check_serde_json();
        let ty = case.type_name;
        writeln!(
            checks,
            "_ = try {ty}.jsonDeserialize(input: Array({:?}.utf8))",
            case.good
        )
        .unwrap();
        for bad in case.bad {
            writeln!(
                checks,
                "if (try? {ty}.jsonDeserialize(input: Array({bad:?}.utf8))) != nil {{ accepted.append({:?}) }}",
                format!("{ty} from {bad}")
            )
            .unwrap();
        }
    }

    // Each `JSON:` line is a bad input that Swift read.
    let outputs = run_swift_main(
        dir.path(),
        &format!(
            r#"
import Foundation
import Serde
import Example

var accepted: [String] = []
{checks}
for input in accepted {{
    print("JSON:" + input)
}}
"#
        ),
    );
    assert!(outputs.is_empty(), "Swift read bad input: {outputs:#?}");
}

/// Swift rejects a tuple struct, a tuple variant and a tuple field read from
/// a JSON array that is too long, as `serde_json` does (#325).
#[test]
fn test_swift_json_runtime_rejects_tuples_that_are_too_long() {
    use common::tuple_lengths::{cases, get_registry};

    check_swift_json_lengths(&get_registry(), &cases());
}

/// Swift rejects a fixed-size array read from a JSON array that is too short
/// or too long, as `serde_json` does (#356).
#[test]
fn test_swift_json_runtime_rejects_fixed_size_arrays_of_the_wrong_length() {
    use common::array_lengths::{cases, get_registry};

    check_swift_json_lengths(&get_registry(), &cases());
}

/// Round-trips one-element tuples through JSON between `serde_json` and the
/// generated Swift. Swift declares `(u8,)` as `UInt8`, but writes it as a
/// one-element array, as `serde_json` does (#357).
#[test]
fn test_swift_json_runtime_on_one_element_tuples() {
    use common::single_tuples::{Singles, get_registry, sample};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();
    // `serde_json` reads a one-element tuple only from an array of one.
    for bad in [r#"{"Wrapped":6}"#, r#"{"Wrapped":[6,7]}"#] {
        assert!(serde_json::from_str::<common::single_tuples::Solo>(bad).is_err());
    }

    let outputs = run_swift_main(
        dir.path(),
        &format!(
            r##"
import Foundation
import Serde
import Example

let expected = Singles(
    number: 5,
    text: "five",
    list: [1, 2],
    maybeText: "maybe",
    maybeNumber: nil,
    nested: (3, 515),
    byKey: ["a": 1, "b": 2],
    variants: [.wrapped(6), .tuple("t", 7), .struct(one: true)]
)
// Write first, and flush, so that the output shows the JSON even if a read
// fails.
print("JSON:" + String(decoding: try expected.jsonSerialize(), as: UTF8.self))
fflush(stdout)

let input: [UInt8] = {input}
let value = try Singles.jsonDeserialize(input: input)
print("JSON:" + String(decoding: try value.jsonSerialize(), as: UTF8.self))

// A one-element tuple is an array of one, not the element itself.
for bad in [#"{{"Wrapped":6}}"#, #"{{"Wrapped":[6,7]}}"#] {{
    if (try? Solo.jsonDeserialize(input: Array(bad.utf8))) != nil {{
        fatalError("accepted bad variant: \(bad)")
    }}
}}
"##,
            input = quote_bytes(&reference),
        ),
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: Singles = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read Swift's JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// Round-trips a `PhantomData` field and payload through JSON between
/// `serde_json` and the generated Swift. Rust writes `null` for a
/// `PhantomData`, so Swift declares it as `()`, as it declares the `()` beside
/// it (#336).
#[test]
fn test_swift_json_runtime_on_phantom_data() {
    use common::phantom_data::{Holder, get_registry, sample};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();

    let outputs = run_swift_main(
        dir.path(),
        &format!(
            r#"
import Foundation
import Serde
import Example

let input: [UInt8] = {input}
let value = try Holder.jsonDeserialize(input: input)
let expected = Holder(unit: (), phantom: (), events: [.a(()), .kept(7)])

print("JSON:" + String(decoding: try value.jsonSerialize(), as: UTF8.self))
print("JSON:" + String(decoding: try expected.jsonSerialize(), as: UTF8.self))
"#,
            input = quote_bytes(&reference),
        ),
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: Holder = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read Swift's JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// Round-trips a transparent wrapper whose field has `fg::bytes` through JSON
/// between `serde_json` and the generated Swift, directly, in an `Optional`, in
/// an array and as a dictionary value (#341). Swift declares bytes and a
/// sequence of `u8` both as `[UInt8]`.
#[test]
fn test_swift_json_runtime_on_bytes_wrappers() {
    use common::bytes_wrappers::{Holder, get_registry, sample};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();

    let outputs = run_swift_main(
        dir.path(),
        &format!(
            r#"
import Foundation
import Serde
import Example

let input: [UInt8] = {input}
let value = try Holder.jsonDeserialize(input: input)
let expected = Holder(
    one: [1, 2, 255],
    some: [128],
    none: nil,
    many: [[], [0, 200]],
    named: ["a": [7]]
)
precondition(value == expected, "mismatch: \(value)")

print("JSON:" + String(decoding: try value.jsonSerialize(), as: UTF8.self))
print("JSON:" + String(decoding: try expected.jsonSerialize(), as: UTF8.self))
"#,
            input = quote_bytes(&reference),
        ),
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: Holder = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read Swift's JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// Round-trips `char`s of one to four UTF-8 bytes through JSON between
/// `serde_json` and the generated Swift, both ways, as values and as object
/// keys. A `Character` or JSON string that isn't exactly one Unicode scalar
/// value is neither written nor read, as `serde_json` reads none (#213).
#[test]
fn test_swift_json_runtime_on_chars() {
    use char_fixture::{CharData, SWIFT_SAMPLE, sample};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .generate(&facet_generate::reflect!(CharData).unwrap())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();
    // `serde_json` rejects a string of two scalar values for a `char`.
    assert!(serde_json::from_str::<char_fixture::Letter>(r#""e\u0301""#).is_err());

    let outputs = run_swift_main(
        dir.path(),
        &format!(
            r#"
import Foundation
import Serde
import Example
{SWIFT_SAMPLE}
let input: [UInt8] = {input}
let value = try CharData.jsonDeserialize(input: input)
precondition(value == sample, "decoded mismatch:\n  \(value)\n  \(sample)")

print("JSON:" + String(decoding: try value.jsonSerialize(), as: UTF8.self))
print("JSON:" + String(decoding: try sample.jsonSerialize(), as: UTF8.self))

for bad in notChars {{
    if (try? Letter(value: bad).jsonSerialize()) != nil {{
        fatalError("wrote a bad char: \(bad.unicodeScalars.map {{ $0.value }})")
    }}
    var badKey = sample
    badKey.byChar = [bad: "v"]
    if (try? badKey.jsonSerialize()) != nil {{
        fatalError("wrote a bad char key: \(bad.unicodeScalars.map {{ $0.value }})")
    }}
}}

// JSON strings that aren't one: none, two, a letter and a combining accent,
// and a flag.
let text = String(decoding: input, as: UTF8.self)
for bad in ["\"\"", "\"ab\"", "\"e\\u0301\"", "\"🇬🇧\""] {{
    if (try? Letter.jsonDeserialize(input: Array(bad.utf8))) != nil {{
        fatalError("read a bad char: \(bad)")
    }}
    let badKey = text.replacingOccurrences(of: "\"k\":", with: bad + ":")
    precondition(badKey != text, "no key to replace")
    if (try? CharData.jsonDeserialize(input: Array(badKey.utf8))) != nil {{
        fatalError("read a bad char key: \(bad)")
    }}
}}
// Nor is anything but a string.
for bad in ["null", "1", "[\"a\"]"] {{
    if (try? Letter.jsonDeserialize(input: Array(bad.utf8))) != nil {{
        fatalError("read a bad char: \(bad)")
    }}
}}
"#,
            input = quote_bytes(&reference),
        ),
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    for output in &outputs {
        let value: CharData = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read Swift's JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
    }
}

/// Round-trips a `kv::Entry`, which holds ROOT types, through JSON between
/// `serde_json` and the `Kv` target, which names them from the root package's
/// target (`Example.Shared`).
#[test]
fn test_swift_json_runtime_from_namespace_to_root() {
    use common::across_namespaces::to_root::{Level, Outcome, Presence, Shared, kv};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .generate(&common::across_namespaces::to_root::get_namespace_registry())
        .unwrap();

    let entries = [
        kv::Entry {
            shared: Shared { id: 7 },
            level: Level::High,
            outcome: Outcome::Score(42),
            status: Presence::Offline,
            local: kv::Presence { since: 9 },
        },
        kv::Entry {
            shared: Shared { id: 0 },
            level: Level::Low,
            outcome: Outcome::Missing,
            status: Presence::Online,
            local: kv::Presence { since: u64::MAX },
        },
    ];
    let references: Vec<Vec<u8>> = entries
        .iter()
        .map(|entry| serde_json::to_vec(entry).unwrap())
        .collect();

    let outputs = run_swift_main(
        dir.path(),
        &format!(
            r#"
import Example
import Kv

let inputs: [[UInt8]] = [{inputs}]
let expected = [
    Kv.Entry(
        shared: Example.Shared(id: 7),
        level: Example.Level.high,
        outcome: Example.Outcome.score(42),
        status: Example.Presence.offline,
        local: Kv.Presence(since: 9)
    ),
    Kv.Entry(
        shared: Example.Shared(id: 0),
        level: Example.Level.low,
        outcome: Example.Outcome.missing,
        status: Example.Presence.online,
        local: Kv.Presence(since: UInt64.max)
    ),
]
for (input, expected) in zip(inputs, expected) {{
    let value = try Kv.Entry.jsonDeserialize(input: input)
    assert(value == expected, "value mismatch: \(value)")
    print("JSON:" + String(decoding: try value.jsonSerialize(), as: UTF8.self))
    print("JSON:" + String(decoding: try expected.jsonSerialize(), as: UTF8.self))
}}
"#,
            inputs = references
                .iter()
                .map(|r| quote_bytes(r))
                .collect::<Vec<_>>()
                .join(", "),
        ),
    );

    assert_eq!(outputs.len(), 4, "{outputs:?}");
    for (output, reference) in outputs.iter().zip(references.iter().flat_map(|r| [r, r])) {
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        let expected: serde_json::Value = serde_json::from_slice(reference).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// The `main.swift` that encodes or decodes one case. `main encode NAME`
/// prints `JSON:` and the JSON of the case's value. `main decode NAME JSON`
/// decodes `JSON` and prints `EQUAL` if the result is the case's value.
/// When Swift throws, `main` prints `THROWS:` and the error.
const INTERNAL_PAYLOADS_MAIN: &str = r#"
import Foundation
import Serde
import Example

let point = Point(x: 1, y: -1)
let values: [String: Tagged] = [
    "Fields": .fields(point),
    "Map": .map(["a": 1]),
    "StringMap": .stringMap(["a": "b"]),
    "Unit": .unit(UnitStruct()),
    "Empty": .empty(Empty()),
    "NewTypeOverStruct": .newTypeOverStruct(NewTypeOverStruct(value: point)),
    "NewTypeOverPrimitive": .newTypeOverPrimitive(NewTypeOverPrimitive(value: 5)),
    "TupleStruct": .tupleStruct(TupleStruct(field0: 1, field1: -1)),
    "NewTypeOverMap": .newTypeOverMap(NewTypeOverMap(value: ["a": "b"])),
    "NewTypeOverIntMap": .newTypeOverIntMap(NewTypeOverIntMap(value: ["a": 1])),
    "OptionalSome": .optional(point),
    "OptionalNone": .optional(nil),
    "Primitive": .primitive(5),
    "InternalPlain": .internal(.plain),
    "InternalFields": .internal(.fields(n: 3)),
    "AdjacentPlain": .adjacent(.plain),
    "AdjacentWrapped": .adjacent(.wrapped(3)),
    "ExternalPlain": .external(.plain),
    "ExternalWrapped": .external(.wrapped(3)),
    "AllUnit": .allUnit(.high),
    "NewTypeOverExternal": .newTypeOverExternal(NewTypeOverExternal(value: .plain)),
    "NewTypeOverNewTypeOverExternal": .newTypeOverNewTypeOverExternal(
        NewTypeOverNewTypeOverExternal(value: NewTypeOverExternal(value: .plain))),
    "NewTypeOverAllUnit": .newTypeOverAllUnit(NewTypeOverAllUnit(value: .high)),
]
let args = CommandLine.arguments
let value = values[args[2]]!
do {
    if args[1] == "encode" {
        print("JSON:" + String(decoding: try value.jsonSerialize(), as: UTF8.self))
    } else {
        let decoded = try Tagged.jsonDeserialize(input: Array(args[3].utf8))
        print(decoded == value ? "EQUAL" : "DIFFERENT:\(decoded)")
    }
} catch {
    print("THROWS:\(error)")
}
"#;

/// The built `main` of [`INTERNAL_PAYLOADS_MAIN`].
struct InternalPayloads {
    _dir: tempfile::TempDir,
    main: std::path::PathBuf,
}

impl InternalPayloads {
    fn build() -> Self {
        use common::internal_payloads::Tagged;

        let dir = tempfile::tempdir().unwrap();
        swift::Installer::new("Example", dir.path())
            .plugin(JsonPlugin)
            .generate(&facet_generate::reflect!(Tagged).unwrap())
            .unwrap();
        write_swift_main(dir.path(), INTERNAL_PAYLOADS_MAIN);
        let output = Command::new("swift")
            .current_dir(dir.path())
            .args(["build", "--disable-index-store", "--product", "main"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "swift build failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        let main = dir.path().join(".build/debug/main");
        Self { _dir: dir, main }
    }

    /// Runs `main` with `args`, and returns what it printed. A crash fails the
    /// test.
    fn run(&self, args: &[&str]) -> String {
        let output = Command::new(&self.main).args(args).output().unwrap();
        assert!(
            output.status.success(),
            "main {args:?} failed ({}):\nstdout: {}\nstderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    }

    /// Checks that Swift reads the JSON that `serde_json` writes for the case
    /// `name`, and that it writes the same JSON.
    fn check_round_trip(&self, name: &str) {
        let value = common::internal_payloads::value(name);
        let reference = serde_json::to_string(&value).unwrap();
        assert_eq!(
            self.run(&["decode", name, &reference]),
            "EQUAL",
            "{name}: {reference}"
        );

        let output = self.run(&["encode", name]);
        let json = output
            .strip_prefix("JSON:")
            .unwrap_or_else(|| panic!("{name}: Swift did not write JSON: {output}"));
        let actual: serde_json::Value = serde_json::from_str(json).unwrap();
        let expected: serde_json::Value = serde_json::from_str(&reference).unwrap();
        assert_eq!(actual, expected, "{name}");
    }

    /// Checks that `serde_json` and Swift both refuse to write the case `name`,
    /// and that Swift refuses to read `input`.
    fn check_rejected(&self, name: &str, input: &str) {
        let value = common::internal_payloads::value(name);
        assert!(serde_json::to_string(&value).is_err(), "{name}");
        let output = self.run(&["encode", name]);
        assert!(
            output.starts_with("THROWS:"),
            "{name}: Swift wrote {output}"
        );
        let output = self.run(&["decode", name, input]);
        assert!(
            output.starts_with("THROWS:"),
            "{name}: Swift read {input}: {output}"
        );
    }
}

/// Round-trips each newtype variant of an internally tagged enum whose payload
/// is written as an object, between `serde_json` and the generated Swift.
#[test]
fn test_swift_json_runtime_internal_tagging_round_trips_object_payloads() {
    let payloads = InternalPayloads::build();
    for name in [
        "Fields",
        "Unit",
        "Empty",
        "NewTypeOverStruct",
        "InternalPlain",
        "InternalFields",
        "AdjacentPlain",
        "AdjacentWrapped",
        "ExternalWrapped",
    ] {
        payloads.check_round_trip(name);
    }
}

/// Swift refuses an internally tagged `Option` or primitive payload, as
/// `serde_json` does.
#[test]
fn test_swift_json_runtime_internal_tagging_rejects_option_and_primitive_payloads() {
    let payloads = InternalPayloads::build();
    payloads.check_rejected("OptionalSome", r#"{"type":"Optional","x":1,"y":-1}"#);
    payloads.check_rejected("OptionalNone", r#"{"type":"Optional"}"#);
    payloads.check_rejected("Primitive", r#"{"type":"Primitive"}"#);
}

/// `serde_json` removes the tag before it reads a map payload, so the tag is not
/// an entry of the map. Swift reads the same entries.
#[test]
fn test_swift_json_runtime_internal_tagging_round_trips_map_payloads() {
    let payloads = InternalPayloads::build();
    payloads.check_round_trip("StringMap");
    payloads.check_round_trip("Map");
}

/// `serde_json` refuses to write a newtype struct over a primitive. Swift
/// writes the tag and loses the payload.
#[test]
fn test_swift_json_runtime_internal_tagging_rejects_newtype_over_primitive_payloads() {
    let payloads = InternalPayloads::build();
    payloads.check_rejected("NewTypeOverPrimitive", r#"{"type":"NewTypeOverPrimitive"}"#);
}

/// `serde_json` refuses to write a tuple struct. Swift crashes when it asks
/// for an unkeyed container after the keyed container of the tag.
#[test]
fn test_swift_json_runtime_internal_tagging_rejects_tuple_struct_payloads() {
    let payloads = InternalPayloads::build();
    payloads.check_rejected("TupleStruct", r#"{"type":"TupleStruct"}"#);
}

/// In an internally tagged enum, `serde_json` writes a unit variant of an
/// externally tagged enum as `{"type":"External","Plain":null}`, not as the
/// variant name alone. Swift writes and reads the same JSON.
#[test]
fn test_swift_json_runtime_internal_tagging_round_trips_external_unit_variants() {
    let payloads = InternalPayloads::build();
    payloads.check_round_trip("ExternalPlain");
    payloads.check_round_trip("AllUnit");
}

/// In an internally tagged enum, `serde_json` writes a unit variant of an
/// externally tagged enum in a newtype struct payload as
/// `{"type":"NewTypeOverExternal","Plain":null}`. Swift writes and reads the
/// same JSON.
#[test]
fn test_swift_json_runtime_internal_tagging_round_trips_newtype_over_external_unit_variants() {
    let payloads = InternalPayloads::build();
    payloads.check_round_trip("NewTypeOverExternal");
}

/// `serde_json` writes a unit variant of an externally tagged enum in a newtype
/// struct over a newtype struct payload as
/// `{"type":"NewTypeOverNewTypeOverExternal","Plain":null}`. Swift writes and
/// reads the same JSON.
#[test]
fn test_swift_json_runtime_internal_tagging_round_trips_nested_newtype_unit_variants() {
    let payloads = InternalPayloads::build();
    payloads.check_round_trip("NewTypeOverNewTypeOverExternal");
}

/// `serde_json` writes a variant of an enum with only unit variants in a
/// newtype struct payload as `{"type":"NewTypeOverAllUnit","High":null}`. Swift
/// writes and reads the same JSON.
#[test]
fn test_swift_json_runtime_internal_tagging_round_trips_newtype_over_all_unit_variants() {
    let payloads = InternalPayloads::build();
    payloads.check_round_trip("NewTypeOverAllUnit");
}

/// `serde_json` writes the entries of a newtype struct over a map into the
/// object of the tag, and leaves the tag out when it reads them. Swift reads
/// the same entries.
#[test]
fn test_swift_json_runtime_internal_tagging_round_trips_newtype_over_map_payloads() {
    let payloads = InternalPayloads::build();
    payloads.check_round_trip("NewTypeOverMap");
    payloads.check_round_trip("NewTypeOverIntMap");
}

/// Generates Swift for [`common::internal_unit_payloads::Tagged`], and runs a
/// program that writes each case, reads the JSON that `serde_json` writes for
/// it, and reads the JSON with a field in addition to the tag. Returns the
/// lines that the program printed: `ENC:NAME:…`, `DEC:NAME:…` and
/// `EXTRA:NAME:…`.
///
/// The Swift enum is not `Equatable`, so the program compares the case of a
/// value that it reads, and prints `EQUAL` if the case is correct.
fn run_swift_internal_unit_payloads() -> Vec<String> {
    use common::internal_unit_payloads::{Tagged, extra_field_inputs, value};

    let dir = tempfile::tempdir().unwrap();
    swift::Installer::new("Example", dir.path())
        .plugin(JsonPlugin)
        .generate(&facet_generate::reflect!(Tagged).unwrap())
        .unwrap();

    let literal = |json: &str| serde_json::to_string(json).unwrap();
    let mut inputs = String::new();
    for (name, extra) in extra_field_inputs() {
        let reference = serde_json::to_string(&value(name)).unwrap();
        writeln!(
            inputs,
            "    ({}, {}, {}),",
            literal(name),
            literal(&reference),
            literal(extra)
        )
        .unwrap();
    }

    run_swift_main(
        dir.path(),
        &format!(
            r#"
import Foundation
import Serde
import Example

let values: [String: Tagged] = [
    "Bare": .bare(()),
    "Wrapped": .wrapped(NewTypeOverUnit(value: ())),
    "Nested": .nested(NewTypeOverNewTypeOverUnit(value: NewTypeOverUnit(value: ()))),
]
func same(_ name: String, _ value: Tagged) -> Bool {{
    switch (name, value) {{
    case ("Bare", .bare), ("Wrapped", .wrapped), ("Nested", .nested): return true
    default: return false
    }}
}}
func read(_ name: String, _ json: String) -> String {{
    do {{
        let value = try Tagged.jsonDeserialize(input: Array(json.utf8))
        return same(name, value) ? "EQUAL" : "DIFFERENT \(value)"
    }} catch {{
        return "THROWS \(error)"
    }}
}}
let cases: [(String, String, String)] = [
{inputs}]
for (name, reference, extra) in cases {{
    do {{
        print("JSON:ENC:\(name):" + String(decoding: try values[name]!.jsonSerialize(), as: UTF8.self))
    }} catch {{
        print("JSON:ENC:\(name):THROWS \(error)")
    }}
    print("JSON:DEC:\(name):" + read(name, reference))
    print("JSON:EXTRA:\(name):" + read(name, extra))
}}
"#
        ),
    )
}

/// The line that starts `KIND:NAME:` in `outputs`, without that prefix.
fn output_line<'a>(outputs: &'a [String], kind: &str, name: &str) -> &'a str {
    let prefix = format!("{kind}:{name}:");
    outputs
        .iter()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("Swift printed no {prefix}\n{outputs:?}"))
}

/// In an internally tagged enum, `serde_json` writes a newtype variant that
/// holds `()`, directly or in a chain of newtype structs, as the tag alone:
/// `{"type":"Bare"}`. Swift writes the same JSON (#369).
#[test]
fn test_swift_json_runtime_internal_tagging_writes_unit_payloads() {
    use common::internal_unit_payloads::{Tagged, value};

    let outputs = run_swift_internal_unit_payloads();
    let mut failures = Vec::new();
    for name in ["Bare", "Wrapped", "Nested"] {
        let encoded = output_line(&outputs, "ENC", name);
        let expected = serde_json::to_value(value(name)).unwrap();
        let same = serde_json::from_str::<Tagged>(encoded).is_ok_and(|v| v == value(name))
            && serde_json::from_str::<serde_json::Value>(encoded).is_ok_and(|v| v == expected);
        if !same {
            failures.push(format!(
                "{name}: Swift wrote {encoded}, expected {expected}"
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Swift reads the JSON that `serde_json` writes for a newtype variant of an
/// internally tagged enum that holds `()`, directly or in a chain of newtype
/// structs (#369).
#[test]
fn test_swift_json_runtime_internal_tagging_reads_unit_payloads() {
    use common::internal_unit_payloads::value;

    let outputs = run_swift_internal_unit_payloads();
    let mut failures = Vec::new();
    for name in ["Bare", "Wrapped", "Nested"] {
        let reference = serde_json::to_string(&value(name)).unwrap();
        let read = output_line(&outputs, "DEC", name);
        if read != "EQUAL" {
            failures.push(format!("{name}: Swift read {reference} as {read}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// `serde_json` does not read a newtype variant that holds `()` from an object
/// that has a field in addition to the tag. Swift does not read it either.
#[test]
fn test_swift_json_runtime_internal_tagging_rejects_unit_payloads_with_other_fields() {
    use common::internal_unit_payloads::{Tagged, extra_field_inputs};

    let outputs = run_swift_internal_unit_payloads();
    for (name, extra) in extra_field_inputs() {
        assert!(serde_json::from_str::<Tagged>(extra).is_err(), "{name}");
        let read = output_line(&outputs, "EXTRA", name);
        assert!(
            read.starts_with("THROWS"),
            "{name}: Swift read {extra}: {read}"
        );
    }
}
