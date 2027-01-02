#![cfg(feature = "csharp")]
//! Runtime tests for C# bincode and JSON serialization.
//!
//! These tests generate C# code, serialize data in Rust with bincode or
//! `serde_json`, then run the generated C# code to deserialize, verify, and
//! re-serialize — checking that the bytes (for JSON, the values) roundtrip
//! correctly.
#![allow(
    clippy::use_self,
    reason = "A fixture names its own type, as user code does."
)]

use std::{
    fmt::Write as _,
    fs,
    io::Write as _,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use facet::Facet;
use facet_generate::{
    generation::{bincode::BincodePlugin, csharp, json::JsonPlugin},
    reflect,
};
use serde::Serialize;
use tempfile::tempdir;

pub mod common;

use common::{Choice, Test};

/// Turn a `.csproj` class library into an executable so `dotnet run` works.
fn make_executable(dir: &std::path::Path, package_name: &str) {
    let csproj_path = dir.join(format!("{package_name}.csproj"));
    let content = fs::read_to_string(&csproj_path).unwrap();
    let content = content.replace(
        "<TargetFramework>",
        "<OutputType>Exe</OutputType>\n    <TargetFramework>",
    );
    fs::write(&csproj_path, content).unwrap();
}

/// Runs the project in `dir`, and returns what it printed.
///
/// The build makes each nullable warning of the compiler an error, as
/// `dotnet_build_with` in `csharp_generation.rs` does, for the generated code
/// and for the test program. It does not make all warnings errors, because
/// the `NuGet` audit gives warnings that change with the date.
fn dotnet_run(dir: &std::path::Path) -> String {
    const TIMEOUT: Duration = Duration::from_secs(300);

    // Turn off MSBuild node reuse and the shared compiler server, so that
    // `dotnet` leaves no processes behind after the test. Leftover processes
    // are a suspect in crashes of concurrent `swift` processes on the Linux runner.
    let mut child = Command::new("dotnet")
        .arg("run")
        .args(["-nodeReuse:false", "-p:UseSharedCompilation=false"])
        .arg("-p:WarningsAsErrors=nullable")
        .current_dir(dir)
        .env("DOTNET_SKIP_FIRST_TIME_EXPERIENCE", "1")
        .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
        .env("DOTNET_NOLOGO", "1")
        .env("MSBUILDDISABLENODEREUSE", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let deadline = Instant::now() + TIMEOUT;
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }

        if Instant::now() >= deadline {
            let _ = child.kill();
            let output = child.wait_with_output().unwrap();
            panic!(
                "dotnet run timed out after {} seconds:\nstdout: {}\nstderr: {}",
                TIMEOUT.as_secs(),
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            );
        }

        thread::sleep(Duration::from_millis(100));
    }

    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "dotnet run failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    String::from_utf8(output.stdout).unwrap()
}

fn quote_bytes(bytes: &[u8]) -> String {
    format!(
        "new byte[] {{ {} }}",
        bytes
            .iter()
            .map(|x| format!("{x}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

#[path = "csharp_runtime/external_packages.rs"]
mod external_packages;

#[test]
fn test_csharp_bincode_runtime_with_keyword_fields() {
    #[derive(Facet, Serialize)]
    #[allow(clippy::struct_excessive_bools)]
    struct KeywordFields {
        event: bool,
        lock: bool,
        class: bool,
        namespace: bool,
    }

    let registry = reflect!(KeywordFields).unwrap();
    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example.Testing", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();

    let reference = bincode::serialize(&KeywordFields {
        event: true,
        lock: false,
        class: true,
        namespace: false,
    })
    .unwrap();

    make_executable(&dir, "Example.Testing");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Linq;
using Example.Testing;

byte[] input = {bytes};
var value = KeywordFields.BincodeDeserialize(input);

if (!value.Event || value.Lock || !value.Class || value.Namespace)
    throw new Exception("Keyword field values did not deserialize correctly");
if (!input.SequenceEqual(value.BincodeSerialize()))
    throw new Exception("Keyword field roundtrip failed");
"#,
            bytes = quote_bytes(&reference),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

#[test]
fn test_csharp_bincode_runtime_on_optional_c_style_enums() {
    #[derive(Facet, Serialize)]
    #[repr(C)]
    #[allow(dead_code)]
    enum ContactGroup {
        Align,
        Partner,
    }

    #[derive(Facet, Serialize)]
    struct ContactFilter {
        group: Option<ContactGroup>,
        groups: Vec<Option<ContactGroup>>,
    }

    let registry = reflect!(ContactFilter).unwrap();
    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example.Testing", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();

    let samples = [
        ContactFilter {
            group: None,
            groups: vec![],
        },
        ContactFilter {
            group: Some(ContactGroup::Align),
            groups: vec![None, Some(ContactGroup::Align)],
        },
        ContactFilter {
            group: Some(ContactGroup::Partner),
            groups: vec![Some(ContactGroup::Partner), None],
        },
    ];
    let inputs = samples
        .iter()
        .map(|sample| quote_bytes(&bincode::serialize(sample).unwrap()))
        .collect::<Vec<_>>()
        .join(",\n        ");

    make_executable(&dir, "Example.Testing");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Linq;
using Example.Testing;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

byte[][] inputs = new byte[][] {{
        {inputs}
}};

for (int i = 0; i < inputs.Length; i++)
{{
    byte[] input = inputs[i];
    var value = ContactFilter.BincodeDeserialize(input);

    switch (i)
    {{
        case 0:
            Assert(value.Group is null, "None group should remain null");
            Assert(value.Groups.Count == 0, "None sample should have no groups");
            break;
        case 1:
            Assert(value.Group.HasValue && value.Group.Value == ContactGroup.Align, "Align group should roundtrip");
            Assert(value.Groups.Count == 2, "Align sample should have two groups");
            Assert(value.Groups[0] is null, "first nested group should remain null");
            Assert(value.Groups[1] == ContactGroup.Align, "nested Align should roundtrip");
            break;
        case 2:
            Assert(value.Group.HasValue && value.Group.Value == ContactGroup.Partner, "Partner group should roundtrip");
            Assert(value.Groups.Count == 2, "Partner sample should have two groups");
            Assert(value.Groups[0] == ContactGroup.Partner, "nested Partner should roundtrip");
            Assert(value.Groups[1] is null, "last nested group should remain null");
            break;
    }}

    Assert(input.SequenceEqual(value.BincodeSerialize()), $"sample {{i}} did not roundtrip");
}}

Console.WriteLine("Optional C-style enum roundtrip: PASSED");
"#,
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

#[test]
fn test_csharp_bincode_runtime_on_uuid_data() {
    let registry = common::get_uuid_registry();
    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example.Testing", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();

    let reference = common::get_uuid_reference_bytes();
    let id_str = common::UUID_ID.to_string();
    let parent_id_str = common::UUID_PARENT_ID.to_string();

    make_executable(&dir, "Example.Testing");

    let program_path = dir.join("Program.cs");
    let mut program = std::fs::File::create(program_path).unwrap();
    writeln!(
        program,
        r#"using System;
using System.Linq;
using Example.Testing;
using Facet.Runtime.Serde;
using Facet.Runtime.Bincode;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

byte[] input = {bytes};
var value = UuidData.BincodeDeserialize(input);

Assert(value.Id == new Guid("{id}"), $"Id should be {id}, got {{value.Id}}");
Assert(value.ParentId == new Guid("{parent_id}"), $"ParentId should be {parent_id}, got {{value.ParentId}}");

var output = value.BincodeSerialize();
Assert(input.SequenceEqual(output), $"Roundtrip failed: {{input.Length}} bytes in, {{output.Length}} bytes out");

Console.WriteLine("UUID roundtrip: PASSED");
"#,
        bytes = quote_bytes(&reference),
        id = id_str,
        parent_id = parent_id_str,
    )
    .unwrap();

    dotnet_run(&dir);
}

#[test]
fn test_csharp_bincode_runtime_on_simple_data() {
    let registry = common::get_simple_registry();
    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example.Testing", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();

    let reference = bincode::serialize(&Test {
        a: vec![4, 6],
        b: (-3, 5),
        c: Choice::C { x: 7 },
    })
    .unwrap();

    make_executable(&dir, "Example.Testing");

    let program_path = dir.join("Program.cs");
    let mut program = fs::File::create(program_path).unwrap();
    writeln!(
        program,
        r#"using System;
using System.Linq;
using Example.Testing;
using Facet.Runtime.Serde;
using Facet.Runtime.Bincode;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

byte[] input = {0};
var value = Test.BincodeDeserialize(input);

// Verify deserialized values
Assert(value.A.Count == 2, "A should have 2 elements");
Assert(value.A[0] == 4, "A[0] should be 4");
Assert(value.A[1] == 6, "A[1] should be 6");
Assert(value.B == (-3L, 5UL), "B should be (-3, 5)");
Assert(value.C is Choice.C, "C should be Choice.C variant");
var c = (Choice.C)value.C;
Assert(c.X == 7, "C.X should be 7");

// Roundtrip: re-serialize and check bytes match
var output = value.BincodeSerialize();
Assert(input.SequenceEqual(output), "Roundtrip failed: serialized bytes don't match");

// Verify error on extra bytes
byte[] tooLong = input.Concat(new byte[] {{ 0 }}).ToArray();
try
{{
    Test.BincodeDeserialize(tooLong);
    Assert(false, "Should have thrown on extra bytes");
}}
catch (DeserializationError)
{{
    // expected
}}

// Verify error on completely invalid bytes
try
{{
    Test.BincodeDeserialize(new byte[] {{ 0, 1 }});
    Assert(false, "Should have thrown on invalid bytes");
}}
catch (Exception)
{{
    // expected — may be DeserializationError or EndOfStreamException
}}

Console.WriteLine("Simple data roundtrip: PASSED");
"#,
        quote_bytes(&reference),
    )
    .unwrap();

    dotnet_run(&dir);
}

/// `char`s, which C# declares as `string` so that one outside the BMP fits,
/// of one to four UTF-8 bytes, in a sequence, an option and a map (#213).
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

    /// The value the C# side also builds, field for field.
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

    /// The same value in C#, as the generated types spell it.
    pub const CSHARP_SAMPLE: &str = r#"
static CharData Sample() => new CharData
{
    Ascii = "a",
    TwoBytes = "é",
    ThreeBytes = "€",
    FourBytes = "🦀",
    Chars = new ObservableCollection<string> { "z", "ß", "✓", "😀" },
    MaybeChar = "🦀",
    NoChar = null,
    ByChar = new Dictionary<string, string> { ["k"] = "🦀" },
    Letter = new Letter { Value = "Ω" },
};

// Strings that aren't exactly one Unicode scalar value: none, two, a letter
// and a combining accent, lone or reversed surrogates, and null.
static string?[] NotChars() => new string?[]
{
    "", "ab", "🦀🦀", "e\u0301", "\uD83E", "\uDD80", "\uD83Ea", "\uDD80\uD83E", null,
};
"#;
}

/// Round-trips `char`s of one to four UTF-8 bytes between Rust's `bincode` and
/// the generated C#: C# decodes Rust's bytes into the value it builds itself
/// and encodes both back into those bytes. A string that isn't exactly one
/// Unicode scalar value isn't serialized, and bytes that aren't the UTF-8
/// encoding of one aren't deserialized (#213).
#[test]
fn test_csharp_bincode_runtime_on_chars() {
    use char_fixture::{CSHARP_SAMPLE, CharData, sample};

    // Rust's `bincode` writes a `char` as its UTF-8 bytes, with no length.
    assert_eq!(bincode::serialize(&'a').unwrap(), b"a");
    assert_eq!(bincode::serialize(&'🦀').unwrap(), "🦀".as_bytes());

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example.Testing", &dir)
        .plugin(BincodePlugin)
        .generate(&reflect!(CharData).unwrap())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    make_executable(&dir, "Example.Testing");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using Example.Testing;
using Facet.Runtime.Serde;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}
{CSHARP_SAMPLE}
byte[] input = {bytes};
var value = CharData.BincodeDeserialize(input);
var sample = Sample();

Assert(value.Ascii == "a" && value.TwoBytes == "é" && value.ThreeBytes == "€" && value.FourBytes == "🦀", "chars");
Assert(value.Chars.SequenceEqual(sample.Chars), "Vec<char>");
Assert(value.MaybeChar == "🦀" && value.NoChar is null, "Option<char>");
Assert(value.ByChar.Count == 1 && value.ByChar["k"] == "🦀", "BTreeMap<char, char>");
Assert(value.Letter.Value == "Ω", "newtype of a char");

foreach (var output in new[] {{ value.BincodeSerialize(), sample.BincodeSerialize() }})
{{
    Assert(input.SequenceEqual(output), $"roundtrip failed: {{string.Join(", ", output)}}");
}}

foreach (var bad in NotChars())
{{
    try
    {{
        new Letter {{ Value = bad! }}.BincodeSerialize();
        Assert(false, $"serialized a bad char: {{bad}}");
    }}
    catch (SerializationError)
    {{
    }}
}}

// Bytes that aren't the UTF-8 encoding of one: a continuation byte first, a
// byte UTF-8 never uses, a lead byte followed by something other than a
// continuation, overlong encodings, a surrogate, and a code point past
// U+10FFFF.
foreach (var bad in new byte[][]
{{
    new byte[] {{ 0x80 }},
    new byte[] {{ 0xff }},
    new byte[] {{ 0xc3, 0x41 }},
    new byte[] {{ 0xc0, 0x80 }},
    new byte[] {{ 0xe0, 0x80, 0x80 }},
    new byte[] {{ 0xf0, 0x80, 0x80, 0x80 }},
    new byte[] {{ 0xed, 0xa0, 0x80 }},
    new byte[] {{ 0xf4, 0x90, 0x80, 0x80 }},
}})
{{
    try
    {{
        Letter.BincodeDeserialize(bad);
        Assert(false, $"deserialized a bad char: {{string.Join(", ", bad)}}");
    }}
    catch (DeserializationError)
    {{
    }}
}}
// Nor are too few of them, which the runtime rejects as it does any truncated
// input.
var truncated = false;
try
{{
    Letter.BincodeDeserialize(new byte[] {{ 0xf0, 0x9f }});
}}
catch (Exception)
{{
    truncated = true;
}}
Assert(truncated, "deserialized a truncated char");

Console.WriteLine("Chars roundtrip: PASSED");
"#,
            bytes = quote_bytes(&reference),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

/// Round-trips values across a namespaced module and the root one: the ROOT
/// `App` holds a `kv::Entry`, which holds ROOT types (a struct, unit and data
/// enums, and an enum sharing its name with a `kv` struct). Each module names
/// the other's types from the root package (`Company.Models.Shared`,
/// `Company.Models.Kv.Entry`), and a unit enum through its static class.
#[test]
fn test_csharp_bincode_runtime_across_root_and_namespace() {
    use common::across_namespaces::to_root::{App, Level, Outcome, Presence, Shared, kv};

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Company.Models", &dir)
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

    make_executable(&dir, "Company.Models");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Linq;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

static void AssertEntry(Company.Models.Kv.Entry entry, string context)
{{
    Assert(entry.Shared.Id == 7, context + ": Shared.Id should be 7");
    Assert(entry.Level == Company.Models.Level.High, context + ": Level should be High");
    Assert(entry.Outcome is Company.Models.Outcome.Score {{ Value: 42 }}, context + ": Outcome should be Score(42)");
    Assert(entry.Status == Company.Models.Presence.Offline, context + ": Status should be Offline");
    Assert(entry.Local.Since == 9, context + ": Local.Since should be 9");
}}

// kv -> ROOT: a namespaced type deserializing ROOT types
byte[] entryBytes = {entry_bytes};
var entry = Company.Models.Kv.Entry.BincodeDeserialize(entryBytes);
AssertEntry(entry, "entry");
Assert(entryBytes.SequenceEqual(entry.BincodeSerialize()), "entry did not roundtrip");

// ROOT -> kv -> ROOT
byte[] appBytes = {app_bytes};
var app = Company.Models.App.BincodeDeserialize(appBytes);
AssertEntry(app.Entry, "app.Entry");
Assert(app.Shared.Id == 3, "app.Shared.Id should be 3");
Assert(appBytes.SequenceEqual(app.BincodeSerialize()), "app did not roundtrip");

Console.WriteLine("Root and namespace roundtrip: PASSED");
"#,
            entry_bytes = quote_bytes(&entry_bytes),
            app_bytes = quote_bytes(&app_bytes),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

/// The repro of redbadger/facet-generate#174 round trips: a variant named like
/// the type it holds, and a property named like a sibling variant, which the
/// variant's record declares again to hide the nested record it inherits.
#[test]
fn test_csharp_bincode_runtime_on_variants_named_like_types_or_properties() {
    #[derive(Facet, Serialize)]
    struct Presence {
        x: u32,
    }

    #[derive(Facet, Serialize)]
    #[repr(C)]
    enum Event {
        Presence(Presence),
        Seen { presence: u32, other: Presence },
    }

    #[derive(Facet, Serialize)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Shape {
        Value { x: u32 },
        Wrap(u32),
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&reflect!(Event, Shape).unwrap())
        .unwrap();

    let presence = bincode::serialize(&Event::Presence(Presence { x: 5 })).unwrap();
    let seen = bincode::serialize(&Event::Seen {
        presence: 3,
        other: Presence { x: 4 },
    })
    .unwrap();
    let wrap = bincode::serialize(&Shape::Wrap(9)).unwrap();

    make_executable(&dir, "Example");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Linq;
using Example;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

byte[] presenceBytes = {presence};
var presence = Event.BincodeDeserialize(presenceBytes);
Assert(presence is Event.Presence {{ Value.X: 5 }}, "Presence(Presence {{ x: 5 }})");
Assert(presenceBytes.SequenceEqual(presence.BincodeSerialize()), "Presence did not roundtrip");

byte[] seenBytes = {seen};
var seen = Event.BincodeDeserialize(seenBytes);
Assert(seen is Event.Seen {{ Presence: 3, Other.X: 4 }}, "Seen {{ presence: 3, other: Presence {{ x: 4 }} }}");
Assert(seenBytes.SequenceEqual(seen.BincodeSerialize()), "Seen did not roundtrip");

byte[] wrapBytes = {wrap};
var wrap = Shape.BincodeDeserialize(wrapBytes);
Assert(wrap is Shape.Wrap {{ Value: 9 }}, "Wrap(9)");
Assert(wrapBytes.SequenceEqual(wrap.BincodeSerialize()), "Wrap did not roundtrip");

Console.WriteLine("Variants named like types or properties roundtrip: PASSED");
"#,
            presence = quote_bytes(&presence),
            seen = quote_bytes(&seen),
            wrap = quote_bytes(&wrap),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

/// Variants with a property named like the variant round trip (#193): the
/// record renames the property with a trailing underscore.
#[test]
fn test_csharp_bincode_runtime_on_variants_named_like_their_own_properties() {
    #[derive(Facet, Serialize)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Event {
        Presence { presence: u32, status: u8 },
        Status { status: u8 },
        Value(u32),
        Field0(u32, u32),
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&reflect!(Event).unwrap())
        .unwrap();

    let presence = bincode::serialize(&Event::Presence {
        presence: 3,
        status: 4,
    })
    .unwrap();
    let status = bincode::serialize(&Event::Status { status: 5 }).unwrap();
    let value = bincode::serialize(&Event::Value(6)).unwrap();
    let field0 = bincode::serialize(&Event::Field0(7, 8)).unwrap();

    make_executable(&dir, "Example");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Linq;
using Example;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

byte[] presenceBytes = {presence};
var presence = Event.BincodeDeserialize(presenceBytes);
Assert(presence is Event.Presence {{ Presence_: 3, Status: 4 }}, "Presence {{ presence: 3, status: 4 }}");
Assert(presenceBytes.SequenceEqual(presence.BincodeSerialize()), "Presence did not roundtrip");

byte[] statusBytes = {status};
var status = Event.BincodeDeserialize(statusBytes);
Assert(status is Event.Status {{ Status_: 5 }}, "Status {{ status: 5 }}");
Assert(statusBytes.SequenceEqual(status.BincodeSerialize()), "Status did not roundtrip");

byte[] valueBytes = {value};
var value = Event.BincodeDeserialize(valueBytes);
Assert(value is Event.Value {{ Value_: 6 }}, "Value(6)");
Assert(valueBytes.SequenceEqual(value.BincodeSerialize()), "Value did not roundtrip");

byte[] field0Bytes = {field0};
var field0 = Event.BincodeDeserialize(field0Bytes);
Assert(field0 is Event.Field0 {{ Field0_: 7, Field1: 8 }}, "Field0(7, 8)");
Assert(field0Bytes.SequenceEqual(field0.BincodeSerialize()), "Field0 did not roundtrip");

Console.WriteLine("Variants named like their own properties roundtrip: PASSED");
"#,
            presence = quote_bytes(&presence),
            status = quote_bytes(&status),
            value = quote_bytes(&value),
            field0 = quote_bytes(&field0),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

/// Data enums with a variant named like the enum round trip (#270): the
/// variant's record takes a trailing underscore, and its variant index does
/// not change.
#[test]
fn test_csharp_bincode_runtime_on_variants_named_like_their_data_enum() {
    #[derive(Facet, Serialize)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Event {
        Other,
        Event(u32),
    }

    #[derive(Facet, Serialize)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Holder {
        Holder { holder: u32 },
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&reflect!(Event, Holder).unwrap())
        .unwrap();

    let event = bincode::serialize(&Event::Event(6)).unwrap();
    let holder = bincode::serialize(&Holder::Holder { holder: 7 }).unwrap();

    make_executable(&dir, "Example");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Linq;
using Example;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

byte[] eventBytes = {event};
var @event = Event.BincodeDeserialize(eventBytes);
Assert(@event is Event.Event_ {{ Value: 6 }}, "Event(6)");
Assert(eventBytes.SequenceEqual(@event.BincodeSerialize()), "Event did not roundtrip");

byte[] holderBytes = {holder};
var holder = Holder.BincodeDeserialize(holderBytes);
Assert(holder is Holder.Holder_ {{ Holder: 7 }}, "Holder {{ holder: 7 }}");
Assert(holderBytes.SequenceEqual(holder.BincodeSerialize()), "Holder did not roundtrip");

Console.WriteLine("Variants named like their data enum roundtrip: PASSED");
"#,
            event = quote_bytes(&event),
            holder = quote_bytes(&holder),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

/// Data enums with a variant named like the enum round trip through JSON
/// (#270). The C# record is `Event_`, but the JSON tag is still the Rust
/// name `"Event"`.
#[test]
#[allow(clippy::unsafe_derive_deserialize)]
fn test_csharp_json_runtime_on_variants_named_like_their_data_enum() {
    #[derive(Facet, Serialize, serde::Deserialize, Debug, PartialEq)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Event {
        Other,
        Event(u32),
    }

    #[derive(Facet, Serialize, serde::Deserialize, Debug, PartialEq)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Holder {
        Holder { holder: u32 },
    }

    #[derive(Facet, Serialize, serde::Deserialize, Debug, PartialEq)]
    struct Both {
        event: Event,
        holder: Holder,
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&reflect!(Both).unwrap())
        .unwrap();

    let sample = Both {
        event: Event::Event(6),
        holder: Holder::Holder { holder: 7 },
    };
    let reference = serde_json::to_vec(&sample).unwrap();

    let outputs = run_csharp_json_program(
        &dir,
        "Example",
        r#"using System;
using System.IO;
using Example;

static void Assert(bool condition, string message)
{
    if (!condition) throw new Exception("Assertion failed: " + message);
}

var value = Both.JsonDeserialize(File.ReadAllText("input.json"));
Assert(value.Event is Event.Event_ { Value: 6 }, "Event(6)");
Assert(value.Holder is Holder.Holder_ { Holder: 7 }, "Holder { holder: 7 }");

var built = new Both { Event = new Event.Event_(6), Holder = new Holder.Holder_(7) };
Console.WriteLine("JSON:" + value.JsonSerialize());
Console.WriteLine("JSON:" + built.JsonSerialize());
"#,
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    assert_eq!(
        expected,
        serde_json::json!({"event": {"Event": 6}, "holder": {"Holder": {"holder": 7}}})
    );
    for output in &outputs {
        let value: Both = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read C#'s JSON: {e}\n{output}"));
        assert_eq!(value, sample, "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// Structs with a property named like the struct round trip (#268): the
/// class renames the property with a trailing underscore.
#[test]
fn test_csharp_bincode_runtime_on_structs_named_like_their_own_properties() {
    #[derive(Facet, Serialize)]
    struct Keys {
        keys: Vec<String>,
        next_cursor: u64,
    }

    #[derive(Facet, Serialize)]
    struct Value(u32);

    #[derive(Facet, Serialize)]
    struct Field1(u32, u32);

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&reflect!(Keys, Value, Field1).unwrap())
        .unwrap();

    let keys = bincode::serialize(&Keys {
        keys: vec!["a".to_string(), "b".to_string()],
        next_cursor: 3,
    })
    .unwrap();
    let value = bincode::serialize(&Value(4)).unwrap();
    let field1 = bincode::serialize(&Field1(5, 6)).unwrap();

    make_executable(&dir, "Example");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Linq;
using Example;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

byte[] keysBytes = {keys};
var keys = Keys.BincodeDeserialize(keysBytes);
Assert(keys.Keys_.SequenceEqual(new[] {{ "a", "b" }}) && keys.NextCursor == 3, "Keys {{ keys: [a, b], next_cursor: 3 }}");
Assert(keysBytes.SequenceEqual(keys.BincodeSerialize()), "Keys did not roundtrip");

byte[] valueBytes = {value};
var value = Value.BincodeDeserialize(valueBytes);
Assert(value.Value_ == 4, "Value(4)");
Assert(valueBytes.SequenceEqual(value.BincodeSerialize()), "Value did not roundtrip");

byte[] field1Bytes = {field1};
var field1 = Field1.BincodeDeserialize(field1Bytes);
Assert(field1.Field0 == 5 && field1.Field1_ == 6, "Field1(5, 6)");
Assert(field1Bytes.SequenceEqual(field1.BincodeSerialize()), "Field1 did not roundtrip");

Console.WriteLine("Structs named like their own properties roundtrip: PASSED");
"#,
            keys = quote_bytes(&keys),
            value = quote_bytes(&value),
            field1 = quote_bytes(&field1),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

/// Tuples of eight to twelve elements round trip (#212). Past seven, a C#
/// `ValueTuple` nests the rest of its elements in its `TRest`, which the
/// elements are read from and written to in order.
#[test]
fn test_csharp_bincode_runtime_on_long_tuples() {
    use common::long_tuples::{CSHARP_SAMPLE, get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    make_executable(&dir, "Example");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using Example;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}
{CSHARP_SAMPLE}
byte[] input = {bytes};
var value = LongTuples.BincodeDeserialize(input);

Assert(value.Eight.Item8 == 8, "eighth element");
Assert(value.Nine.Item9 == "nine", "ninth element");
Assert(value.Twelve.Item12 == "twelve", "twelfth element");
Assert(value.Nested.Item8.Item6 == "s8" && value.Nested.Item9 == 9, "8-tuple as the eighth element");
Assert(value.NestedLast.Item12.Item9.SequenceEqual(new byte[] {{ 8, 9 }}), "9-tuple as the twelfth element");
Assert(value.Choices[3] is LongChoice.Named {{ Twelve.Item12: "x" }}, "12-tuple in a variant");
Assert(input.SequenceEqual(value.BincodeSerialize()), "decoded value did not roundtrip");
Assert(input.SequenceEqual(Sample().BincodeSerialize()), "sample did not serialize as Rust does");

Console.WriteLine("Long tuples roundtrip: PASSED");
"#,
            bytes = quote_bytes(&reference),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

/// A tuple nested in a tuple, alone and inside a list, an option, a map, a
/// `[T; N]` and an enum variant, round trips. Bincode read a tuple inside a
/// list, an option, a map or an array in a lambda that expected its elements
/// not to be tuples themselves, and panicked at generation on one that was.
#[test]
fn test_csharp_bincode_runtime_on_nested_tuples() {
    use common::tuples::{CSHARP_SAMPLE, get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    make_executable(&dir, "Example");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using Example;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}
{CSHARP_SAMPLE}
byte[] input = {bytes};
var value = Pairs.BincodeDeserialize(input);

Assert(value.Nested.Item2.Item1 == "one", "tuple in a tuple");
Assert(value.List[1].Item2.Item1 == "bc", "tuple in a tuple in a list");
Assert(value.Layered[0].Item2[0].Item2.Item1 == "l", "list of tuples in a tuple in a list");
Assert(value.Maybe?.Item2.Item1 == "maybe", "tuple in a tuple in an option");
Assert(value.ByPair[(4, 5)].Item2.Item2 == 6, "tuple in a tuple as a map value");
Assert(value.Fixed[1].Item2.Item1 == 15, "tuple in a tuple in an array");
Assert(value.Pairings[0] is Pairing.Tuple {{ Field0.Item2.Item1: "t" }}, "tuple in a tuple in a variant");
Assert(input.SequenceEqual(value.BincodeSerialize()), "decoded value did not roundtrip");
Assert(input.SequenceEqual(Sample().BincodeSerialize()), "sample did not serialize as Rust does");

Console.WriteLine("Nested tuples roundtrip: PASSED");
"#,
            bytes = quote_bytes(&reference),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

#[test]
#[ignore = "too slow for now, let's fix it later"]
fn test_csharp_bincode_runtime_on_supported_types() {
    let registry = common::get_registry();
    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example.Testing", &dir)
        .plugin(BincodePlugin)
        .generate(&registry)
        .unwrap();

    let positive_encodings = common::get_positive_samples()
        .iter()
        .map(|bytes| quote_bytes(bytes))
        .collect::<Vec<_>>()
        .join(",\n        ");

    make_executable(&dir, "Example.Testing");

    let program_path = dir.join("Program.cs");
    let mut program = fs::File::create(program_path).unwrap();
    writeln!(
        program,
        r#"using System;
using System.Linq;
using Example.Testing;
using Facet.Runtime.Serde;
using Facet.Runtime.Bincode;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

byte[][] positiveInputs = new byte[][] {{
        {positive_encodings}
}};

int passed = 0;
for (int i = 0; i < positiveInputs.Length; i++)
{{
    byte[] input = positiveInputs[i];
    var value = SerdeData.BincodeDeserialize(input);
    var output = value.BincodeSerialize();
    Assert(
        input.SequenceEqual(output),
        $"Roundtrip failed for sample {{i}}: input length={{input.Length}}, output length={{output.Length}}"
    );

    // Self-equality via byte comparison: deserialize twice, serialize both,
    // check bytes match. (C# partial classes lack structural Equals, so we
    // compare serialized bytes instead.)
    var value2 = SerdeData.BincodeDeserialize(input);
    var output2 = value2.BincodeSerialize();
    Assert(
        output.SequenceEqual(output2),
        $"Self-equality (via bytes) failed for sample {{i}}"
    );

    // Mutation testing: flip the high bit of each byte (up to 40) and verify
    // that deserialization either fails or produces a different value.
    for (int j = 0; j < Math.Min(40, input.Length); j++)
    {{
        byte[] mutated = (byte[])input.Clone();
        mutated[j] ^= 0x80;
        try
        {{
            var mutatedValue = SerdeData.BincodeDeserialize(mutated);
            var mutatedOutput = mutatedValue.BincodeSerialize();
            Assert(
                !input.SequenceEqual(mutatedOutput),
                $"Mutated byte {{j}} should give different serialized output for sample {{i}}"
            );
        }}
        catch (Exception)
        {{
            // Deserialization failure on mutated input is acceptable
        }}
    }}

    passed++;
}}

Console.WriteLine($"Supported types roundtrip + mutation: {{passed}}/{{positiveInputs.Length}} PASSED");
"#,
    )
    .unwrap();

    dotnet_run(&dir);
}

// ---------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------

/// Types exercising every shape the JSON plugin encodes, whose JSON is
/// `serde_json`'s: the C# side must read it and write JSON that reads back to
/// the same Rust value.
///
/// The Kotlin runtime test's fixture, but for what C# cannot hold,
/// `Option<Option<T>>` (C# has no `T??`), and for a `char` outside the Basic
/// Multilingual Plane, which the `char` test covers. It adds the variants of
/// #174 and #193.
#[allow(
    clippy::unsafe_derive_deserialize,
    clippy::struct_field_names,
    clippy::zero_sized_map_values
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
        pub maybe: Option<u32>,
        pub maybe_chars: Vec<Option<char>>,
        pub maps: Maps,
        pub choices: Vec<Choice>,
        pub levels: Vec<Level>,
        pub modes: Vec<Mode>,
        pub internal: Vec<Internal>,
        pub adjacent: Vec<Adjacent>,
        pub events: Vec<Event>,
        pub signals: Vec<Signal>,
        pub keys: Keys,
        pub tree: Tree,
        pub list: HashSet,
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
        pub symbol: char,
        pub escaped: String,
        #[facet(rename = "$ref")]
        #[serde(rename = "$ref")]
        pub reference: String,
    }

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

    /// Variants named like a type they hold, and like a sibling's property
    /// (#174).
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Event {
        Presence(Presence),
        Seen { presence: u32, other: Presence },
        Value,
        Wrap(u32),
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Presence {
        pub x: u32,
    }

    /// Variants with a property named like the variant, which C# renames
    /// `Presence_`, `Value_` and `Field0_`, keeping the wire names (#193).
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum Signal {
        Presence { presence: u32 },
        Value(u32),
        Field0(u8, u8),
    }

    /// A struct with a property named like the struct, which C# renames
    /// `Keys_`, keeping the wire name (#268).
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Keys {
        pub keys: Vec<String>,
    }

    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    pub struct Tree {
        pub value: u32,
        pub left: Option<Box<Tree>>,
        pub right: Option<Box<Tree>>,
    }

    /// Shadows .NET's `HashSet`, which the `set` field is.
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Eq)]
    #[repr(C)]
    pub enum HashSet {
        Nil,
        Cons(u32, Box<HashSet>),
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

    /// The value the C# side also builds, field for field.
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
                symbol: '✓',
                escaped: "quote \" backslash \\ slash / tab \t newline \n dollar $x crab 🦀"
                    .to_string(),
                reference: "#/defs".to_string(),
            },
            bytes: vec![0, 1, 127, 128, 255],
            maybe: Some(5),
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
            events: vec![
                Event::Presence(Presence { x: 5 }),
                Event::Seen {
                    presence: 3,
                    other: Presence { x: 4 },
                },
                Event::Value,
                Event::Wrap(9),
            ],
            signals: vec![
                Signal::Presence { presence: 7 },
                Signal::Value(8),
                Signal::Field0(1, 2),
            ],
            keys: Keys {
                keys: vec!["k".to_string()],
            },
            tree: tree(
                1,
                Some(tree(2, None, None)),
                Some(tree(3, Some(tree(4, None, None)), None)),
            ),
            list: HashSet::Cons(1, Box::new(HashSet::Cons(2, Box::new(HashSet::Nil)))),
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

    /// The same value in C#, as the generated types spell it.
    pub const CSHARP_SAMPLE: &str = r##"
static Tree MakeTree(uint value, Tree? left, Tree? right) =>
    new Tree { Value = value, Left = left, Right = right };

static JsonData Sample()
{
    var id = new Guid("550e8400-e29b-41d4-a716-446655440000");
    return new JsonData
    {
        Big = new Big
        {
            U128Max = UInt128.MaxValue,
            I128Min = Int128.MinValue,
            I128Max = Int128.MaxValue,
            U128Small = 1000u,
            I128Negative = -42,
            U64Max = ulong.MaxValue,
            I64Min = long.MinValue,
            I64Max = long.MaxValue,
            ByBig = new Dictionary<UInt128, byte> { [UInt128.MaxValue] = 1 },
            MaybeBig = Int128.MinValue,
        },
        Floats = new Floats { Tenth = 0.1f, Pi = Math.PI, Whole = 3.0, Tiny = 1e-300, Negative = -2.5f, Optional = null },
        Text = new Text
        {
            Ascii = "a",
            Accented = "é",
            Symbol = "✓",
            Escaped = "quote \" backslash \\ slash / tab \t newline \n dollar $x crab 🦀",
            Ref = "#/defs",
        },
        Bytes = new byte[] { 0, 1, 127, 128, 255 },
        Maybe = 5,
        MaybeChars = new ObservableCollection<string?> { "x", null },
        Maps = new Maps
        {
            ByString = new Dictionary<string, uint> { ["one"] = 1, ["two"] = 2 },
            ByInt = new Dictionary<uint, string> { [1] = "one", [20] = "twenty" },
            ByNegative = new Dictionary<long, bool> { [-5] = true, [long.MaxValue] = false },
            ByBool = new Dictionary<bool, byte> { [false] = 0, [true] = 1 },
            ByChar = new Dictionary<string, ObservableCollection<string?>> { ["k"] = new ObservableCollection<string?> { "v", null } },
            ByLevel = new Dictionary<Level, byte> { [Level.Low] = 1, [Level.High] = 2 },
            ByUuid = new Dictionary<Guid, byte> { [id] = 7 },
            ByNewtype = new Dictionary<NewType, byte> { [new NewType { Value = "key" }] = 3 },
        },
        Choices = new ObservableCollection<Choice>
        {
            new Choice.Unit(),
            new Choice.NewType("new"),
            new Choice.Char("c"),
            new Choice.Tuple(1, "t"),
            new Choice.Struct(1, "b"),
            new Choice.Struct(2, null),
            new Choice.Other(-1),
            new Choice.Nested(new Choice.Nested(new Choice.Unit())),
            new Choice.Big(UInt128.MaxValue),
        },
        Levels = new ObservableCollection<Level> { Level.Low, Level.High },
        Modes = new ObservableCollection<Mode> { Mode.Fast, Mode.Slow },
        Internal = new ObservableCollection<Internal>
        {
            new Internal.Unit(),
            new Internal.Wrapped(new Point { X = 1, Y = -1 }),
            new Internal.Struct(3, "z"),
        },
        Adjacent = new ObservableCollection<Adjacent>
        {
            new Adjacent.Unit(),
            new Adjacent.NewType(9),
            new Adjacent.NewType(null),
            new Adjacent.Tuple(4, "four"),
            new Adjacent.Struct("adj"),
        },
        Events = new ObservableCollection<Event>
        {
            new Event.Presence(new Presence { X = 5 }),
            new Event.Seen(3, new Presence { X = 4 }),
            new Event.Value(),
            new Event.Wrap(9),
        },
        Signals = new ObservableCollection<Signal>
        {
            new Signal.Presence(7),
            new Signal.Value(8),
            new Signal.Field0(1, 2),
        },
        Keys = new Keys { Keys_ = new ObservableCollection<string> { "k" } },
        Tree = MakeTree(1, MakeTree(2, null, null), MakeTree(3, MakeTree(4, null, null), null)),
        List = new Example.HashSet.Cons(1, new Example.HashSet.Cons(2, new Example.HashSet.Nil())),
        Renamed = new Renamed { SnakeCaseField = 1, Explicit = 2, WithDash = 3, Default = true },
        Unit = default,
        Units = new ObservableCollection<Unit> { default, default },
        UnitStruct = new UnitStruct(),
        Newtype = new NewType { Value = "wrapped" },
        TupleStruct = new TupleStruct { Field0 = 7, Field1 = -7 },
        Pair = (8, "eight"),
        Tuple = (1, "q", null),
        NestedTuples = new ObservableCollection<(sbyte, (bool, string))> { (-1, (true, "yes")) },
        TupleMap = new Dictionary<string, (byte, byte)> { ["pair"] = (1, 2) },
        UnitValues = new Dictionary<string, Unit> { ["a"] = default, ["b"] = default },
        Hollow = new ObservableCollection<Hollow> { new Hollow.Empty(default), new Hollow.Something(3) },
        Array = new ushort[] { 1, 2, 3 },
        Set = new System.Collections.Generic.HashSet<uint> { 1, 2, 3 },
        Id = id,
        Ids = new ObservableCollection<Guid> { id },
    };
}
"##;
}

/// Writes `program` as the `Program.cs` of the project the installer
/// generated in `dir`, with `input.json` beside it holding `input`, runs it,
/// and returns what it printed on lines starting `JSON:`, without that prefix.
fn run_csharp_json_program(
    dir: &std::path::Path,
    package: &str,
    program: &str,
    input: &[u8],
) -> Vec<String> {
    make_executable(dir, package);
    fs::write(dir.join("Program.cs"), program).unwrap();
    fs::write(dir.join("input.json"), input).unwrap();
    dotnet_run(dir)
        .lines()
        .filter_map(|line| line.strip_prefix("JSON:").map(str::to_string))
        .collect()
}

/// Round-trips JSON between `serde_json` and the generated C#, both ways: C#
/// decodes what Rust wrote into the value it builds itself, and Rust decodes
/// what C# wrote — re-encoding the decoded value, and encoding the value it
/// built — back into the original.
///
/// The generated classes compare by reference, so the C# side compares the
/// decoded value with its own by the JSON it writes for each. C#'s JSON is
/// compared with Rust's by value, not byte for byte: the two spell some
/// floats and escapes differently (`1E-300` for `1e-300`, `"` for `\"`).
#[test]
fn test_csharp_json_runtime_round_trips_with_serde_json() {
    use json_fixture::{CSHARP_SAMPLE, JsonData, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&reflect!(JsonData).unwrap())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();

    let outputs = run_csharp_json_program(
        &dir,
        "Example",
        &format!(
            r##"using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using System.Text.Json;
using Example;
using Facet.Runtime.Json;
using Facet.Runtime.Serde;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

static bool Rejects<T>(string input)
{{
    try
    {{
        JsonSerde.Deserialize<T>(input);
        return false;
    }}
    catch (Exception)
    {{
        return true;
    }}
}}
{CSHARP_SAMPLE}
var input = File.ReadAllText("input.json");
var value = JsonData.JsonDeserialize(input);
var sample = Sample();

Assert(value.Big.U128Max == UInt128.MaxValue, "u128 max");
Assert(value.Big.I128Min == Int128.MinValue, "i128 min");
Assert(value.Big.U64Max == ulong.MaxValue, "u64 max");
Assert(value.Text.Ref == "#/defs", "$ref");
Assert(value.Text.Escaped == sample.Text.Escaped, "escaped text");
Assert(value.Bytes.AsSpan().SequenceEqual(sample.Bytes), "bytes");
Assert(value.Choices[4] is Choice.Struct {{ A: 1, Bee: "b" }}, "struct variant");
Assert(value.Events[1] is Event.Seen {{ Presence: 3, Other.X: 4 }}, "variant named like a type");
Assert(value.Signals[0] is Signal.Presence {{ Presence_: 7 }}, "property named like its variant");
Assert(value.Signals[2] is Signal.Field0 {{ Field0_: 1, Field1: 2 }}, "element named like its variant");
Assert(value.Keys.Keys_.Single() == "k", "property named like its struct");
Assert(value.Maps.ByNewtype.Keys.Single().Value == "key", "newtype key");
Assert(value.JsonSerialize() == sample.JsonSerialize(), $"decoded mismatch:\n  {{value.JsonSerialize()}}\n  {{sample.JsonSerialize()}}");

// No options are needed: each type names its converter.
Assert(JsonSerializer.Serialize(sample) == sample.JsonSerialize(), "default options");

// The registry records `struct EmptyStruct {{}}`, which Rust writes as `{{}}`,
// as a unit struct, so that reads too.
Assert(JsonSerde.Deserialize<UnitStruct>("{{}}") is not null, "unit struct from {{}}");

// Keys a type does not have are ignored, as Rust ignores them.
Assert(JsonSerde.Deserialize<Point>("{{\"x\": 1, \"extra\": [true], \"y\": 2}}") is {{ X: 1, Y: 2 }}, "unknown key");

Console.WriteLine("JSON:" + value.JsonSerialize());
Console.WriteLine("JSON:" + sample.JsonSerialize());

// Malformed and truncated input is rejected.
foreach (var bad in new[] {{ "", "{{}}", "[]", "null", input[..^1] }})
{{
    Assert(Rejects<JsonData>(bad), "accepted bad input: " + bad);
}}
// So is a variant the enum does not have, or one missing its payload.
foreach (var bad in new[] {{ "\"Missing\"", "\"NewType\"", "{{\"Unit\": null, \"Tuple\": [1, \"t\"]}}", "{{\"Tuple\": [1]}}" }})
{{
    Assert(Rejects<Choice>(bad), "accepted bad variant: " + bad);
}}
foreach (var bad in new[] {{ "{{\"kind\": \"Missing\"}}", "{{}}", "\"Fast\"" }})
{{
    Assert(Rejects<Mode>(bad), "accepted bad internally tagged variant: " + bad);
}}
// And a field missing, or out of range.
Assert(Rejects<Point>("{{\"x\": 1}}"), "accepted a missing field");
Assert(Rejects<Point>("{{\"x\": 1, \"y\": 2147483648}}"), "accepted an out-of-range field");
"##
        ),
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: JsonData = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read C#'s JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
        // Rust ignores keys it does not know, so compare the JSON itself too.
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// Round-trips `char`s of one to four UTF-8 bytes through JSON between
/// `serde_json` and the generated C#, both ways, as values and as object keys.
/// A string that isn't exactly one Unicode scalar value is neither read nor
/// written, as `serde_json` reads none (#213).
#[test]
fn test_csharp_json_runtime_on_chars() {
    use char_fixture::{CSHARP_SAMPLE, CharData, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example.Testing", &dir)
        .plugin(JsonPlugin)
        .generate(&reflect!(CharData).unwrap())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();
    // `serde_json` rejects a string of two scalar values for a `char`.
    assert!(serde_json::from_str::<char_fixture::Letter>(r#""e\u0301""#).is_err());

    let outputs = run_csharp_json_program(
        &dir,
        "Example.Testing",
        &format!(
            r#"using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;
using System.Text.Json;
using Example.Testing;
using Facet.Runtime.Json;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

static bool Rejects<T>(string input)
{{
    try
    {{
        JsonSerde.Deserialize<T>(input);
        return false;
    }}
    catch (JsonException)
    {{
        return true;
    }}
}}
{CSHARP_SAMPLE}
var input = File.ReadAllText("input.json");
var value = CharData.JsonDeserialize(input);
var sample = Sample();

Assert(value.Ascii == "a" && value.TwoBytes == "é" && value.ThreeBytes == "€" && value.FourBytes == "🦀", "chars");
Assert(value.Chars.SequenceEqual(sample.Chars), "Vec<char>");
Assert(value.MaybeChar == "🦀" && value.NoChar is null, "Option<char>");
Assert(value.ByChar.Count == 1 && value.ByChar["k"] == "🦀", "BTreeMap<char, char>");
Assert(value.Letter.Value == "Ω", "newtype of a char");
Assert(value.JsonSerialize() == sample.JsonSerialize(), $"decoded mismatch:\n  {{value.JsonSerialize()}}\n  {{sample.JsonSerialize()}}");

Console.WriteLine("JSON:" + value.JsonSerialize());
Console.WriteLine("JSON:" + sample.JsonSerialize());

foreach (var bad in NotChars())
{{
    try
    {{
        new Letter {{ Value = bad! }}.JsonSerialize();
        Assert(false, $"wrote a bad char: {{bad}}");
    }}
    catch (JsonException)
    {{
    }}
    try
    {{
        var badKey = Sample();
        badKey.ByChar = new Dictionary<string, string> {{ [bad ?? ""] = "v" }};
        badKey.JsonSerialize();
        Assert(false, $"wrote a bad char key: {{bad}}");
    }}
    catch (JsonException)
    {{
    }}
}}
// JSON strings that aren't one: none, two, a letter and a combining accent,
// and a lone surrogate.
foreach (var bad in new[] {{ "\"\"", "\"ab\"", "\"🦀🦀\"", "\"e\\u0301\"", "\"\\ud83e\"" }})
{{
    Assert(Rejects<Letter>(bad), $"read a bad char: {{bad}}");
    Assert(Rejects<CharData>(input.Replace("\"k\":", bad + ":")), $"read a bad char key: {{bad}}");
}}
// Nor is anything but a string.
foreach (var bad in new[] {{ "null", "1", "[\"a\"]" }})
{{
    Assert(Rejects<Letter>(bad), $"read a bad char: {{bad}}");
}}
"#
        ),
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    for output in &outputs {
        let value: CharData = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read C#'s JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
    }
}

/// Round-trips an `App`, which holds a `kv::Entry`, which holds ROOT types,
/// through JSON between `serde_json` and the generated C#, whose namespaces
/// name each other's types (and so reach their converters) from the root
/// package.
#[test]
fn test_csharp_json_runtime_across_root_and_namespace() {
    use common::across_namespaces::to_root::{App, Level, Outcome, Presence, Shared, kv};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Company.Models", &dir)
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

    let outputs = run_csharp_json_program(
        &dir,
        "Company.Models",
        r#"using System;
using System.IO;

static void Assert(bool condition, string message)
{
    if (!condition) throw new Exception("Assertion failed: " + message);
}

var expected = new Company.Models.App
{
    Entry = new Company.Models.Kv.Entry
    {
        Shared = new Company.Models.Shared { Id = 7 },
        Level = Company.Models.Level.High,
        Outcome = new Company.Models.Outcome.Score(42),
        Status = Company.Models.Presence.Offline,
        Local = new Company.Models.Kv.Presence { Since = ulong.MaxValue },
    },
    Shared = new Company.Models.Shared { Id = 3 },
};
var app = Company.Models.App.JsonDeserialize(File.ReadAllText("input.json"));
Assert(app.Entry.Outcome is Company.Models.Outcome.Score { Value: 42 }, "outcome");
Assert(app.Entry.Local.Since == ulong.MaxValue, "local");
Assert(app.JsonSerialize() == expected.JsonSerialize(), "app mismatch: " + app.JsonSerialize());
Console.WriteLine("JSON:" + app.JsonSerialize());
Console.WriteLine("JSON:" + expected.JsonSerialize());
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

/// Round-trips tuples of eight to twelve elements through JSON between
/// `serde_json` and the generated C# (#212), each a flat array of its elements
/// as Rust writes it, though a C# `ValueTuple` nests those past the seventh in
/// its `TRest`.
#[test]
fn test_csharp_json_runtime_on_long_tuples() {
    use common::long_tuples::{CSHARP_SAMPLE, LongTuples, get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();

    let outputs = run_csharp_json_program(
        &dir,
        "Example",
        &format!(
            r#"using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;
using Example;
using Facet.Runtime.Json;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

static bool Rejects<T>(string input)
{{
    try
    {{
        JsonSerde.Deserialize<T>(input);
        return false;
    }}
    catch (Exception)
    {{
        return true;
    }}
}}
{CSHARP_SAMPLE}
var value = LongTuples.JsonDeserialize(File.ReadAllText("input.json"));
var sample = Sample();

Assert(value.Eight.Item8 == 8, "eighth element");
Assert(value.Nine.Item9 == "nine", "ninth element");
Assert(value.Twelve.Item12 == "twelve", "twelfth element");
Assert(value.Nested.Item8.Item6 == "s8" && value.Nested.Item9 == 9, "8-tuple as the eighth element");
Assert(value.NestedLast.Item12.Item9.SequenceEqual(new byte[] {{ 8, 9 }}), "9-tuple as the twelfth element");
Assert(value.Choices[3] is LongChoice.Named {{ Twelve.Item12: "x" }}, "12-tuple in a variant");
Assert(value.JsonSerialize() == sample.JsonSerialize(), $"decoded mismatch:\n  {{value.JsonSerialize()}}\n  {{sample.JsonSerialize()}}");

// An 8-tuple is one array of eight, not seven and an array of the rest.
Assert(Rejects<LongChoice>("{{\"Wrapped\": [1, -2, 3, -4, true, \"s\", 0.5, [8]]}}"), "accepted a nested eighth element");
Assert(Rejects<LongChoice>("{{\"Wrapped\": [1, -2, 3, -4, true, \"s\", 0.5]}}"), "accepted seven elements");
Assert(Rejects<LongChoice>("{{\"Wrapped\": [1, -2, 3, -4, true, \"s\", 0.5, 8, 9]}}"), "accepted nine elements");

Console.WriteLine("JSON:" + value.JsonSerialize());
Console.WriteLine("JSON:" + sample.JsonSerialize());
"#
        ),
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: LongTuples = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read C#'s JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// One-element tuples, bare and inside a list, an option, a tuple, a map and
/// enum variants, round trip through bincode, which writes one as its element
/// (#236). C# declares `(u8,)` as `byte`, as Swift and Kotlin do.
#[test]
fn test_csharp_bincode_runtime_on_one_element_tuples() {
    use common::single_tuples::{get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    make_executable(&dir, "Example");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Linq;
using Example;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

byte[] input = {bytes};
var value = Singles.BincodeDeserialize(input);

byte number = value.Number;
Assert(number == 5, "number");
Assert(value.Text == "five", "text");
Assert(value.List.SequenceEqual(new byte[] {{ 1, 2 }}), "list");
Assert(value.MaybeText == "maybe", "maybe text");
Assert(value.MaybeNumber == null, "maybe number");
Assert(value.Nested == (3, 515), "nested");
Assert(value.ByKey["b"] == 2, "map");
Assert(value.Variants[0] is Solo.Wrapped {{ Value: 6 }}, "newtype variant");
Assert(value.Variants[1] is Solo.Tuple {{ Field0: "t", Field1: 7 }}, "tuple variant");
Assert(value.Variants[2] is Solo.Struct {{ One: true }}, "struct variant");
Assert(input.SequenceEqual(value.BincodeSerialize()), "decoded value did not roundtrip");

Console.WriteLine("One-element tuples roundtrip: PASSED");
"#,
            bytes = quote_bytes(&reference),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

/// One-element tuples round trip through JSON, which writes one as a
/// one-element array, as `serde_json` does (#236).
#[test]
fn test_csharp_json_runtime_on_one_element_tuples() {
    use common::single_tuples::{Singles, get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();

    let outputs = run_csharp_json_program(
        &dir,
        "Example",
        r#"using System;
using System.IO;
using System.Linq;
using Example;
using Facet.Runtime.Json;

static void Assert(bool condition, string message)
{
    if (!condition) throw new Exception("Assertion failed: " + message);
}

static bool Rejects<T>(string input)
{
    try
    {
        JsonSerde.Deserialize<T>(input);
        return false;
    }
    catch (Exception)
    {
        return true;
    }
}

var value = Singles.JsonDeserialize(File.ReadAllText("input.json"));

Assert(value.Number == 5, "number");
Assert(value.Text == "five", "text");
Assert(value.List.SequenceEqual(new byte[] { 1, 2 }), "list");
Assert(value.MaybeText == "maybe", "maybe text");
Assert(value.MaybeNumber == null, "maybe number");
Assert(value.Nested == (3, 515), "nested");
Assert(value.ByKey["b"] == 2, "map");
Assert(value.Variants[0] is Solo.Wrapped { Value: 6 }, "newtype variant");
Assert(value.Variants[2] is Solo.Struct { One: true }, "struct variant");

// A one-element tuple is an array of one, not the element itself.
Assert(Rejects<Solo>("{\"Wrapped\": 6}"), "accepted a bare element");
Assert(Rejects<Solo>("{\"Wrapped\": [6, 7]}"), "accepted two elements");

Console.WriteLine("JSON:" + value.JsonSerialize());
"#,
        &reference,
    );

    assert_eq!(outputs.len(), 1, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    let output = &outputs[0];
    let value: Singles = serde_json::from_str(output)
        .unwrap_or_else(|e| panic!("Rust could not read C#'s JSON: {e}\n{output}"));
    assert_eq!(value, sample(), "{output}");
    let actual: serde_json::Value = serde_json::from_str(output).unwrap();
    assert_eq!(actual, expected, "{output}");
}

/// Tuple structs and a tuple variant with no fields left round trip through
/// Bincode, which writes nothing for each (#315).
#[test]
fn test_csharp_bincode_runtime_on_empty_tuples() {
    use common::empty_tuples::{get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    make_executable(&dir, "Example");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Collections.ObjectModel;
using System.Linq;
using Example;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

byte[] input = {bytes};
var value = Holder.BincodeDeserialize(input);
Assert(value.Empty is not null, "empty tuple struct");
Assert(value.Skipped is not null, "skipped tuple struct");
Assert(value.Variants.Count == 2, "variants");
Assert(value.Variants[0] is Remnant.Gone, "empty tuple variant");
Assert(value.Variants[1] is Remnant.Kept {{ Value: 7 }}, "newtype variant");
Assert(input.SequenceEqual(value.BincodeSerialize()), "decoded value did not roundtrip");

var expected = new Holder
{{
    Empty = new Empty(),
    Skipped = new Skipped(),
    Variants = new ObservableCollection<Remnant> {{ new Remnant.Gone(), new Remnant.Kept(7) }},
}};
Assert(input.SequenceEqual(expected.BincodeSerialize()), "built value did not serialize to Rust's bytes");

Console.WriteLine("Empty tuples roundtrip: PASSED");
"#,
            bytes = quote_bytes(&reference),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

/// A `PhantomData` field and payload round trip through Bincode, which writes
/// no bytes for a `PhantomData`. So C# declares each as `Unit`, as it declares
/// the `()` beside it (#336).
#[test]
fn test_csharp_bincode_runtime_on_phantom_data() {
    use common::phantom_data::{get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    make_executable(&dir, "Example");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Collections.ObjectModel;
using System.Linq;
using Example;
using Facet.Runtime.Serde;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

byte[] input = {bytes};
var value = Holder.BincodeDeserialize(input);
Assert(value.Events.Count == 2, "events");
Assert(value.Events[0] is Event.A, "PhantomData variant");
Assert(value.Events[1] is Event.Kept {{ Value: 7 }}, "newtype variant");
// `default` is a value of any type, so this checks that each is a `Unit`.
Unit[] units = {{ value.Unit, value.Phantom, ((Event.A)value.Events[0]).Value }};
Assert(units.Length == 3, "units");
Assert(input.SequenceEqual(value.BincodeSerialize()), "decoded value did not roundtrip");

var expected = new Holder
{{
    Unit = default,
    Phantom = default,
    Events = new ObservableCollection<Event> {{ new Event.A(default), new Event.Kept(7) }},
}};
Assert(input.SequenceEqual(expected.BincodeSerialize()), "built value did not serialize to Rust's bytes");

Console.WriteLine("PhantomData roundtrip: PASSED");
"#,
            bytes = quote_bytes(&reference),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

/// Reads the variants of enums with a skipped variant from Rust's bincode, and
/// writes them so that Rust reads them back. Rust writes the declaration index
/// and reads the position among the kept variants (#332). `Level` and `Mode`
/// are unit-only enums, which C# declares as an `enum`.
#[test]
fn test_csharp_bincode_runtime_on_skipped_variants() {
    use common::skipped_variants::{get_registry, rust_reads, rust_writes};

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&get_registry())
        .unwrap();

    make_executable(&dir, "Example");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Collections.ObjectModel;
using System.Linq;
using Example;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

byte[] rustWrites = {rust_writes};
byte[] rustReads = {rust_reads};

var value = Holder.BincodeDeserialize(rustWrites);
Assert(value.Levels.SequenceEqual(new[] {{ Level.High, Level.Low, Level.Mid }}), "levels");
Assert(value.Messages.Count == 3, "messages");
Assert(value.Messages[0] is Message.Count {{ Value: 9 }}, "Count");
Assert(value.Messages[1] is Message.Text {{ Value: "t" }}, "Text");
Assert(value.Messages[2] is Message.Point {{ X: 1, Y: 2 }}, "Point");
Assert(value.Modes.SequenceEqual(new[] {{ Mode.Off, Mode.On }}), "modes");
Assert(rustReads.SequenceEqual(value.BincodeSerialize()), "decoded value wrote bytes that Rust does not read");

var expected = new Holder
{{
    Levels = new ObservableCollection<Level> {{ Level.High, Level.Low, Level.Mid }},
    Messages = new ObservableCollection<Message> {{ new Message.Count(9), new Message.Text("t"), new Message.Point(1, 2) }},
    Modes = new ObservableCollection<Mode> {{ Mode.Off, Mode.On }},
}};
Assert(rustReads.SequenceEqual(expected.BincodeSerialize()), "built value wrote bytes that Rust does not read");

Console.WriteLine("Skipped variants: PASSED");
"#,
            rust_writes = quote_bytes(&rust_writes()),
            rust_reads = quote_bytes(&rust_reads()),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

/// Tuple structs and a tuple variant with no fields left round trip through
/// JSON, which writes each as `[]`, as `serde_json` does (#315).
#[test]
fn test_csharp_json_runtime_on_empty_tuples() {
    use common::empty_tuples::{Holder, get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();

    let outputs = run_csharp_json_program(
        &dir,
        "Example",
        r#"using System;
using System.Collections.ObjectModel;
using System.IO;
using Example;
using Facet.Runtime.Json;

static void Assert(bool condition, string message)
{
    if (!condition) throw new Exception("Assertion failed: " + message);
}

static bool Rejects<T>(string input)
{
    try
    {
        JsonSerde.Deserialize<T>(input);
        return false;
    }
    catch (Exception)
    {
        return true;
    }
}

var value = Holder.JsonDeserialize(File.ReadAllText("input.json"));
Assert(value.Empty is not null, "empty tuple struct");
Assert(value.Skipped is not null, "skipped tuple struct");
Assert(value.Variants.Count == 2, "variants");
Assert(value.Variants[0] is Remnant.Gone, "empty tuple variant");
Assert(value.Variants[1] is Remnant.Kept { Value: 7 }, "newtype variant");

// An empty tuple is `[]`, not `{}` or `null`.
foreach (var bad in new[] { "{}", "null", "[1]" })
{
    Assert(Rejects<Empty>(bad), "accepted bad empty tuple: " + bad);
}

var expected = new Holder
{
    Empty = new Empty(),
    Skipped = new Skipped(),
    Variants = new ObservableCollection<Remnant> { new Remnant.Gone(), new Remnant.Kept(7) },
};
Console.WriteLine("JSON:" + value.JsonSerialize());
Console.WriteLine("JSON:" + expected.JsonSerialize());
"#,
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: Holder = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read C#'s JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// Generates C# with both plugins for a struct with every field skipped, and
/// for enums that mix unit variants with variants that have no fields left.
/// The code builds, and round-trips through Bincode between Rust and C#
/// (#316).
#[test]
fn test_csharp_bincode_runtime_on_empty_structs_with_both_plugins() {
    use common::empty_structs::{get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    run_csharp_json_program(
        &dir,
        "Example",
        &format!(
            r#"using System;
using System.Linq;
using Example;

byte[] input = {bytes};
var value = Holder.BincodeDeserialize(input);
if (!input.SequenceEqual(value.BincodeSerialize()))
    throw new Exception("decoded value did not roundtrip");

Console.WriteLine("Empty structs roundtrip: PASSED");
"#,
            bytes = quote_bytes(&reference),
        ),
        b"",
    );
}

/// The generated C# writes a struct with every field skipped, and variants
/// with no fields left, as `serde_json` does: `{}`, `{"V":{}}`, `{"T":[]}` and
/// `{"S":{}}`. It also reads what `serde_json` writes for them (#316).
#[test]
fn test_csharp_json_runtime_on_empty_structs() {
    use common::empty_structs::{check_json_outputs, get_registry, reference_json};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let outputs = run_csharp_json_program(
        &dir,
        "Example",
        r#"using System;
using System.IO;
using Example;

Console.WriteLine("JSON:" + new Skipped().JsonSerialize());

var value = Holder.JsonDeserialize(File.ReadAllText("input.json"));
Console.WriteLine("JSON:" + value.JsonSerialize());
"#,
        &reference_json(),
    );

    check_json_outputs(&outputs);
}

/// Generates C# for `registry`. Then, for each case, checks that C# reads the
/// input of the correct length and rejects each input of a wrong length, as
/// `serde_json` does.
fn check_csharp_json_lengths(registry: &facet_generate::Registry, cases: &[common::LengthCase]) {
    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(registry)
        .unwrap();

    let mut checks = String::new();
    for case in cases {
        case.check_serde_json();
        let ty = case.type_name;
        writeln!(checks, "JsonSerde.Deserialize<{ty}>({:?});", case.good).unwrap();
        for bad in case.bad {
            writeln!(checks,
                "try {{ JsonSerde.Deserialize<{ty}>({bad:?}); accepted.Add({:?}); }} catch (Exception) {{ }}",
                format!("{ty} from {bad}")
            )
.unwrap();
        }
    }

    // Each `JSON:` line is a bad input that C# read.
    let outputs = run_csharp_json_program(
        &dir,
        "Example",
        &format!(
            r#"using System;
using System.Collections.Generic;
using Example;
using Facet.Runtime.Json;

var accepted = new List<string>();
{checks}
foreach (var input in accepted)
{{
    Console.WriteLine("JSON:" + input);
}}
"#
        ),
        b"",
    );
    assert!(outputs.is_empty(), "C# read bad input: {outputs:#?}");
}

/// C# rejects a tuple struct, a tuple variant and a tuple field read from a
/// JSON array that is too long, as `serde_json` does (#325).
#[test]
fn test_csharp_json_runtime_rejects_tuples_that_are_too_long() {
    use common::tuple_lengths::{cases, get_registry};

    check_csharp_json_lengths(&get_registry(), &cases());
}

/// C# rejects a fixed-size array read from a JSON array that is too short or
/// too long, as `serde_json` does (#356).
#[test]
fn test_csharp_json_runtime_rejects_fixed_size_arrays_of_the_wrong_length() {
    use common::array_lengths::{cases, get_registry};

    check_csharp_json_lengths(&get_registry(), &cases());
}

/// A `PhantomData` field and payload round trip through JSON, which writes
/// `null` for a `PhantomData`, as `serde_json` does. So C# declares each as
/// `Unit`, as it declares the `()` beside it (#336).
#[test]
fn test_csharp_json_runtime_on_phantom_data() {
    use common::phantom_data::{Holder, get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();

    let outputs = run_csharp_json_program(
        &dir,
        "Example",
        r#"using System;
using System.Collections.ObjectModel;
using System.IO;
using Example;
using Facet.Runtime.Json;
using Facet.Runtime.Serde;

static void Assert(bool condition, string message)
{
    if (!condition) throw new Exception("Assertion failed: " + message);
}

var value = Holder.JsonDeserialize(File.ReadAllText("input.json"));
Assert(value.Events.Count == 2, "events");
Assert(value.Events[0] is Event.A, "PhantomData variant");
Assert(value.Events[1] is Event.Kept { Value: 7 }, "newtype variant");
// `default` is a value of any type, so this checks that each is a `Unit`.
Unit[] units = { value.Unit, value.Phantom, ((Event.A)value.Events[0]).Value };
Assert(units.Length == 3, "units");

var expected = new Holder
{
    Unit = default,
    Phantom = default,
    Events = new ObservableCollection<Event> { new Event.A(default), new Event.Kept(7) },
};
Console.WriteLine("JSON:" + value.JsonSerialize());
Console.WriteLine("JSON:" + expected.JsonSerialize());
"#,
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: Holder = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read C#'s JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// A transparent wrapper whose field has `fg::bytes` round trips through
/// Bincode. C# declares the wrapper as `byte[]` directly, in an `Option`, in an
/// `ObservableCollection` and as a dictionary value (#341). A `byte[]` compares
/// by reference, so the test compares the bytes.
#[test]
fn test_csharp_bincode_runtime_on_bytes_wrappers() {
    use common::bytes_wrappers::{get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = bincode::serialize(&sample()).unwrap();

    make_executable(&dir, "Example");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using Example;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

byte[] input = {bytes};
var value = Holder.BincodeDeserialize(input);
Assert(input.SequenceEqual(value.BincodeSerialize()), "decoded value did not roundtrip");

var expected = new Holder
{{
    One = new byte[] {{ 1, 2, 255 }},
    Some = new byte[] {{ 128 }},
    None = null,
    Many = new ObservableCollection<byte[]> {{ new byte[] {{ }}, new byte[] {{ 0, 200 }} }},
    Named = new Dictionary<string, byte[]> {{ ["a"] = new byte[] {{ 7 }} }},
}};
Assert(input.SequenceEqual(expected.BincodeSerialize()), "built value did not serialize to Rust's bytes");

Console.WriteLine("Bytes wrappers roundtrip: PASSED");
"#,
            bytes = quote_bytes(&reference),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

/// A transparent wrapper whose field has `fg::bytes` round trips through JSON,
/// as `serde_json` writes it. C# declares the wrapper as `byte[]` directly, in
/// an `Option`, in an `ObservableCollection` and as a dictionary value (#341).
/// A `byte[]` compares by reference, so Rust compares the JSON.
#[test]
fn test_csharp_json_runtime_on_bytes_wrappers() {
    use common::bytes_wrappers::{Holder, get_registry, sample};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&get_registry())
        .unwrap();

    let reference = serde_json::to_vec(&sample()).unwrap();

    let outputs = run_csharp_json_program(
        &dir,
        "Example",
        r#"using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using Example;

var value = Holder.JsonDeserialize(File.ReadAllText("input.json"));
var expected = new Holder
{
    One = new byte[] { 1, 2, 255 },
    Some = new byte[] { 128 },
    None = null,
    Many = new ObservableCollection<byte[]> { new byte[] { }, new byte[] { 0, 200 } },
    Named = new Dictionary<string, byte[]> { ["a"] = new byte[] { 7 } },
};
Console.WriteLine("JSON:" + value.JsonSerialize());
Console.WriteLine("JSON:" + expected.JsonSerialize());
"#,
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: Holder = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read C#'s JSON: {e}\n{output}"));
        assert_eq!(value, sample(), "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// A newtype over an `Option` can be a map key (#399). `serde_json` writes a
/// `Some` key as the key that it holds and rejects a `None` key. It reads each
/// key as `Some`, also `""` and `"null"`. The generated C# does the same.
///
/// A key type that holds itself through an option, such as
/// `SimpleList(Option<Box<SimpleList>>)`, can only recurse. `serde_json`
/// cannot write such a key, and it overflows the stack when it reads one. C#
/// throws a `JsonException` for the read, so that part of the test does not
/// compare with Rust.
#[test]
#[allow(clippy::unsafe_derive_deserialize)]
fn test_csharp_json_runtime_on_newtypes_over_options_as_map_keys() {
    use std::collections::BTreeMap;

    #[derive(Facet, Serialize, serde::Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct Name(Option<String>);

    #[derive(Facet, Serialize, serde::Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct Id(Option<u32>);

    #[derive(Facet, Serialize, serde::Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct SimpleList(Option<Box<SimpleList>>);

    #[derive(Facet, Serialize, serde::Deserialize, Debug, PartialEq)]
    #[allow(clippy::struct_field_names)]
    struct Keys {
        by_name: BTreeMap<Name, u8>,
        by_id: BTreeMap<Id, u8>,
        by_list: BTreeMap<SimpleList, u8>,
    }

    let sample = Keys {
        by_name: BTreeMap::from([
            (Name(Some(String::new())), 1),
            (Name(Some("a".to_string())), 2),
            (Name(Some("null".to_string())), 3),
        ]),
        by_id: BTreeMap::from([(Id(Some(7)), 4)]),
        by_list: BTreeMap::new(),
    };
    assert!(serde_json::to_string(&BTreeMap::from([(Name(None), 1)])).is_err());
    assert!(serde_json::to_string(&BTreeMap::from([(SimpleList(None), 1)])).is_err());

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&reflect!(Keys).unwrap())
        .unwrap();

    let reference = serde_json::to_vec(&sample).unwrap();

    let outputs = run_csharp_json_program(
        &dir,
        "Example",
        r#"using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using Example;

static void Throws(string expected, Action action)
{
    try
    {
        action();
    }
    catch (JsonException e) when (e.Message.Contains(expected))
    {
        return;
    }
    throw new Exception($"Expected a JsonException with `{expected}`");
}

static Keys Empty() => new Keys { ByName = new(), ById = new(), ByList = new() };

var input = File.ReadAllText("input.json");
var value = Keys.JsonDeserialize(input);
var expected = new Keys
{
    ByName = new Dictionary<Name, byte>
    {
        [new Name { Value = "" }] = 1,
        [new Name { Value = "a" }] = 2,
        [new Name { Value = "null" }] = 3,
    },
    ById = new Dictionary<Id, byte> { [new Id { Value = 7 }] = 4 },
    ByList = new Dictionary<SimpleList, byte>(),
};

var noName = Empty();
noName.ByName[new Name { Value = null }] = 1;
Throws("key must be a string", () => noName.JsonSerialize());
var noId = Empty();
noId.ById[new Id { Value = null }] = 1;
Throws("key must be a string", () => noId.JsonSerialize());
var list = Empty();
list.ByList[new SimpleList { Value = new SimpleList { Value = null } }] = 1;
Throws("key must be a string", () => list.JsonSerialize());
var listJson = "{\"by_name\":{},\"by_id\":{},\"by_list\":{\"a\":1}}";
Throws("can only recurse", () => Keys.JsonDeserialize(listJson));
Throws("can only recurse", () => Keys.JsonDeserialize(listJson));

Console.WriteLine("JSON:" + value.JsonSerialize());
Console.WriteLine("JSON:" + expected.JsonSerialize());
Console.WriteLine("JSON:" + Keys.JsonDeserialize(input).JsonSerialize());
"#,
        &reference,
    );

    assert_eq!(outputs.len(), 3, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: Keys = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read C#'s JSON: {e}\n{output}"));
        assert_eq!(value, sample, "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

/// A data enum whose Rust name is not in `UpperCamelCase` round trips through
/// Bincode (#289). The record is `MyEvent`, and its Bincode methods return
/// `MyEvent` too.
#[test]
fn test_csharp_bincode_runtime_on_a_data_enum_with_a_snake_case_name() {
    #[derive(Facet, Serialize)]
    #[facet(rename = "my_event")]
    #[repr(C)]
    #[allow(dead_code)]
    enum Event {
        Started(u32),
        Stopped,
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");

    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&reflect!(Event).unwrap())
        .unwrap();

    let started = bincode::serialize(&Event::Started(6)).unwrap();

    make_executable(&dir, "Example");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Linq;
using Example;

static void Assert(bool condition, string message)
{{
    if (!condition) throw new Exception("Assertion failed: " + message);
}}

byte[] startedBytes = {started};
MyEvent started = MyEvent.BincodeDeserialize(startedBytes);
Assert(started is MyEvent.Started {{ Value: 6 }}, "Started(6)");
Assert(startedBytes.SequenceEqual(started.BincodeSerialize()), "Started did not roundtrip");

Console.WriteLine("Data enum with a snake case name roundtrips: PASSED");
"#,
            started = quote_bytes(&started),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

/// Wire names that hold LINE SEPARATOR (U+2028) or PARAGRAPH SEPARATOR
/// (U+2029) build and round trip through JSON (#290). C# reads both
/// characters as new lines, so the generated literals write them as Unicode
/// escapes. A `#[facet(rename)]` can hold these characters only as raw
/// characters in the source, so the test puts them in the registry.
#[test]
#[allow(clippy::unsafe_derive_deserialize)]
fn test_csharp_json_runtime_on_wire_names_with_line_and_paragraph_separators() {
    use facet_generate::reflection::format::{ContainerFormat, EnumFormat, QualifiedTypeName};

    #[derive(Facet, Serialize, serde::Deserialize, Debug, PartialEq)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Mark {
        #[serde(rename = "End\u{2029}")]
        End,
    }

    #[derive(Facet, Serialize, serde::Deserialize, Debug, PartialEq)]
    struct Text {
        #[serde(rename = "a\u{2028}b")]
        line: u8,
        mark: Mark,
    }

    let mut registry = reflect!(Text).unwrap();
    let Some(ContainerFormat::Struct(fields, _)) =
        registry.get_mut(&QualifiedTypeName::root("Text".to_string()))
    else {
        panic!("expected the struct `Text`");
    };
    fields[0].name = "a\u{2028}b".to_string();
    let Some(ContainerFormat::Enum(EnumFormat { variants, .. })) =
        registry.get_mut(&QualifiedTypeName::root("Mark".to_string()))
    else {
        panic!("expected the enum `Mark`");
    };
    variants.get_mut(&0).unwrap().name = "End\u{2029}".to_string();

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&registry)
        .unwrap();

    let sample = Text {
        line: 5,
        mark: Mark::End,
    };
    let reference = serde_json::to_vec(&sample).unwrap();

    let outputs = run_csharp_json_program(
        &dir,
        "Example",
        r#"using System;
using System.IO;
using Example;

static void Assert(bool condition, string message)
{
    if (!condition) throw new Exception("Assertion failed: " + message);
}

var value = Text.JsonDeserialize(File.ReadAllText("input.json"));
Assert(value.AB == 5, "line");
Assert(value.Mark == Mark.End, "mark");

var built = new Text { AB = 5, Mark = Mark.End };
Console.WriteLine("JSON:" + value.JsonSerialize());
Console.WriteLine("JSON:" + built.JsonSerialize());
"#,
        &reference,
    );

    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let expected: serde_json::Value = serde_json::from_slice(&reference).unwrap();
    for output in &outputs {
        let value: Text = serde_json::from_str(output)
            .unwrap_or_else(|e| panic!("Rust could not read C#'s JSON: {e}\n{output}"));
        assert_eq!(value, sample, "{output}");
        let actual: serde_json::Value = serde_json::from_str(output).unwrap();
        assert_eq!(actual, expected, "{output}");
    }
}

// ---------------------------------------------------------------------------
// Deep equality (#347).
//
// C# compares a `byte[]`, a collection, an array or a tuple that holds one by
// reference. A variant record compares such a field by content with a
// comparer from `StructuralEquality`. A `HashSet` or `Dictionary` that a
// deserializer makes finds such a key by content too.
// ---------------------------------------------------------------------------

mod deep_equality_fixture {
    use std::collections::{BTreeMap, BTreeSet};

    use facet::Facet;
    use facet_generate as fg;
    use serde::Serialize;

    /// Bytes. C# declares this wrapper as `byte[]` (#341).
    #[derive(Facet, Serialize, Debug, PartialEq, Eq, PartialOrd, Ord, Clone)]
    #[facet(transparent)]
    #[serde(transparent)]
    pub struct Blob(#[facet(fg::bytes)] pub Vec<u8>);

    /// One variant for each field type that C# compares by reference.
    /// `Plain` has no such field, so the equality that C# generates compares
    /// it.
    #[derive(Facet, Serialize)]
    #[repr(C)]
    #[allow(dead_code)]
    pub enum Deep {
        Raw {
            #[facet(fg::bytes)]
            data: Vec<u8>,
        },
        Wrapped(Blob),
        Items(Vec<u32>),
        Members(BTreeSet<u32>),
        Blobs(BTreeSet<Blob>),
        Entries(BTreeMap<String, Blob>),
        MaybeRaw(Option<Blob>),
        Pair((u8, Blob)),
        MaybePair(Option<(u8, Blob)>),
        NoPair(Option<(u8, Blob)>),
        Eight((u8, u8, u8, u8, u8, u8, u8, Blob)),
        Long((u8, u8, u8, u8, u8, u8, u8, u8, Blob)),
        Fixed([u16; 3]),
        Plain {
            id: u32,
            name: String,
        },
    }

    /// The values that the C# side builds in `Build()`, in the same order.
    pub fn samples() -> Vec<Deep> {
        vec![
            Deep::Raw {
                data: vec![1, 2, 255],
            },
            Deep::Wrapped(Blob(vec![3, 4])),
            Deep::Items(vec![1, 2]),
            Deep::Members(BTreeSet::from([1, 2])),
            Deep::Blobs(BTreeSet::from([Blob(vec![1, 2]), Blob(vec![3])])),
            Deep::Entries(BTreeMap::from([
                ("a".to_string(), Blob(vec![7])),
                ("b".to_string(), Blob(vec![8])),
            ])),
            Deep::MaybeRaw(Some(Blob(vec![128]))),
            Deep::Pair((3, Blob(vec![4]))),
            Deep::MaybePair(Some((3, Blob(vec![4])))),
            Deep::NoPair(None),
            Deep::Eight((1, 2, 3, 4, 5, 6, 7, Blob(vec![8]))),
            Deep::Long((1, 2, 3, 4, 5, 6, 7, 8, Blob(vec![9]))),
            Deep::Fixed([1, 2, 3]),
            Deep::Plain {
                id: 1,
                name: "one".to_string(),
            },
        ]
    }

    /// C# that builds the samples twice with new arrays and collections
    /// (`Build`, with the set and map items in a different order), and a
    /// value with different content for each (`Other`).
    pub const CSHARP_SAMPLES: &str = r#"
static Deep[] Build(bool reversed) => new Deep[]
{
    new Deep.Raw(new byte[] { 1, 2, 255 }),
    new Deep.Wrapped(new byte[] { 3, 4 }),
    new Deep.Items(new ObservableCollection<uint> { 1, 2 }),
    new Deep.Members(reversed ? new HashSet<uint> { 2, 1 } : new HashSet<uint> { 1, 2 }),
    new Deep.Blobs(reversed
        ? new HashSet<byte[]> { new byte[] { 3 }, new byte[] { 1, 2 } }
        : new HashSet<byte[]> { new byte[] { 1, 2 }, new byte[] { 3 } }),
    new Deep.Entries(reversed
        ? new Dictionary<string, byte[]> { ["b"] = new byte[] { 8 }, ["a"] = new byte[] { 7 } }
        : new Dictionary<string, byte[]> { ["a"] = new byte[] { 7 }, ["b"] = new byte[] { 8 } }),
    new Deep.MaybeRaw(new byte[] { 128 }),
    new Deep.Pair((3, new byte[] { 4 })),
    new Deep.MaybePair((3, new byte[] { 4 })),
    new Deep.NoPair(null),
    new Deep.Eight((1, 2, 3, 4, 5, 6, 7, new byte[] { 8 })),
    new Deep.Long((1, 2, 3, 4, 5, 6, 7, 8, new byte[] { 9 })),
    new Deep.Fixed(new ushort[] { 1, 2, 3 }),
    new Deep.Plain(1, "one"),
};

static Deep[] Other() => new Deep[]
{
    new Deep.Raw(new byte[] { 1, 2, 254 }),
    new Deep.Wrapped(new byte[] { 3 }),
    new Deep.Items(new ObservableCollection<uint> { 2, 1 }),
    new Deep.Members(new HashSet<uint> { 1, 3 }),
    new Deep.Blobs(new HashSet<byte[]> { new byte[] { 1, 2 }, new byte[] { 4 } }),
    new Deep.Entries(new Dictionary<string, byte[]> { ["a"] = new byte[] { 7 }, ["b"] = new byte[] { 9 } }),
    new Deep.MaybeRaw(null),
    new Deep.Pair((3, new byte[] { 5 })),
    new Deep.MaybePair(null),
    new Deep.NoPair((3, new byte[] { 4 })),
    new Deep.Eight((1, 2, 3, 4, 5, 6, 7, new byte[] { 9 })),
    new Deep.Long((1, 2, 3, 4, 5, 6, 7, 8, new byte[] { 10 })),
    new Deep.Fixed(new ushort[] { 1, 2, 4 }),
    new Deep.Plain(2, "one"),
};

// Each check that fails adds a line, so that one run shows every case.
var failures = new List<string>();
void Check(bool condition, string message)
{
    if (!condition) failures.Add(message);
}

void CheckEqual(Deep a, Deep b, string what)
{
    var name = a.GetType().Name;
    Check(a.Equals(b), $"{name}: {what} is not Equals");
    Check(a == b, $"{name}: {what} is not ==");
    Check(a.GetHashCode() == b.GetHashCode(), $"{name}: {what} has a different hash");
}

void ThrowIfFailed()
{
    if (failures.Count > 0)
        throw new Exception($"{failures.Count} deep equality checks failed:\n" + string.Join("\n", failures));
}
"#;

    /// Sets and maps with keys that C# declares as `byte[]`, a collection
    /// or a tuple that holds `byte[]`.
    #[derive(Facet, Serialize)]
    pub struct Keyed {
        pub blobs: BTreeSet<Blob>,
        pub lists: BTreeSet<Vec<u32>>,
        pub pairs: BTreeSet<(u8, Blob)>,
    }

    /// Maps by the same keys. `serde_json` writes only string map keys, so
    /// only Bincode uses this type.
    #[derive(Facet, Serialize)]
    pub struct Indexed {
        pub sets: Keyed,
        pub by_blob: BTreeMap<Blob, u32>,
        pub by_list: BTreeMap<Vec<u32>, u32>,
        pub by_pair: BTreeMap<(u8, Blob), u32>,
    }

    pub fn keyed() -> Keyed {
        Keyed {
            blobs: BTreeSet::from([Blob(vec![1, 2]), Blob(vec![3])]),
            lists: BTreeSet::from([vec![1, 2], vec![3]]),
            pairs: BTreeSet::from([(3, Blob(vec![4]))]),
        }
    }

    pub fn indexed() -> Indexed {
        Indexed {
            sets: keyed(),
            by_blob: BTreeMap::from([(Blob(vec![1, 2]), 5)]),
            by_list: BTreeMap::from([(vec![1, 2], 6)]),
            by_pair: BTreeMap::from([((3, Blob(vec![4])), 7)]),
        }
    }

    /// C# that looks up each key of `keyed()` with a new key of equal
    /// content.
    pub const CSHARP_SET_CHECKS: &str = r#"
var failures = new List<string>();
void Check(bool condition, string message)
{
    if (!condition) failures.Add(message);
}

void CheckSets(Keyed sets, string source)
{
    Check(sets.Blobs.Count == 2, $"{source}: set of bytes has {sets.Blobs.Count} items");
    Check(sets.Blobs.Contains(new byte[] { 1, 2 }), $"{source}: set of bytes does not contain equal bytes");
    Check(!sets.Blobs.Contains(new byte[] { 1 }), $"{source}: set of bytes contains different bytes");
    Check(sets.Lists.Contains(new ObservableCollection<uint> { 1, 2 }), $"{source}: set of lists does not contain an equal list");
    Check(sets.Pairs.Contains((3, new byte[] { 4 })), $"{source}: set of tuples does not contain an equal tuple");

    // Each set has a comparer that is equal to the element comparer of
    // `StructuralEquality.Set`, so that comparer uses the set directly.
    Check(sets.Blobs.Comparer.Equals(Facet.Runtime.Serde.StructuralEquality.Bytes),
        $"{source}: set of bytes has another comparer");
    Check(sets.Lists.Comparer.Equals(Facet.Runtime.Serde.StructuralEquality.List(EqualityComparer<uint>.Default)),
        $"{source}: set of lists has another comparer");
    Check(sets.Pairs.Comparer.Equals(Facet.Runtime.Serde.StructuralEquality.Tuple(
            EqualityComparer<byte>.Default, Facet.Runtime.Serde.StructuralEquality.Bytes)),
        $"{source}: set of tuples has another comparer");
}

void ThrowIfFailed()
{
    if (failures.Count > 0)
        throw new Exception($"{failures.Count} lookups failed:\n" + string.Join("\n", failures));
}
"#;
}

/// Two variant records with equal content are equal and have equal hashes,
/// when they are built separately and when they are decoded from Bincode and
/// JSON. Two with different content are not equal (#347).
#[test]
fn test_csharp_runtime_on_variant_records_with_deep_fields() {
    use deep_equality_fixture::{CSHARP_SAMPLES, Deep, samples};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .plugin(JsonPlugin)
        .generate(&reflect!(Deep).unwrap())
        .unwrap();

    let bincode_inputs = samples()
        .iter()
        .map(|sample| quote_bytes(&bincode::serialize(sample).unwrap()))
        .collect::<Vec<_>>()
        .join(",\n    ");
    let json_inputs = samples()
        .iter()
        .map(|sample| serde_json::to_string(sample).unwrap())
        .collect::<Vec<_>>()
        .join("\n");

    run_csharp_json_program(
        &dir,
        "Example",
        &format!(
            r#"using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;
using Example;
{CSHARP_SAMPLES}
var built = Build(false);
var again = Build(true);
var other = Other();
var fromBincode = new byte[][]
{{
    {bincode_inputs}
}}.Select(Deep.BincodeDeserialize).ToArray();
var fromJson = File.ReadAllLines("input.json").Select(Deep.JsonDeserialize).ToArray();

if (built.Length != other.Length || built.Length != fromBincode.Length || built.Length != fromJson.Length)
    throw new Exception("the C# and Rust samples have different lengths");

for (var i = 0; i < built.Length; i++)
{{
    CheckEqual(built[i], built[i], "the same value");
    CheckEqual(built[i], again[i], "a value with equal content");
    CheckEqual(fromBincode[i], built[i], "the Bincode value");
    CheckEqual(fromJson[i], built[i], "the JSON value");
    Check(!built[i].Equals(other[i]), $"{{built[i].GetType().Name}}: a value with different content is Equals");
    Check(built[i] != other[i], $"{{built[i].GetType().Name}}: a value with different content is ==");
}}

ThrowIfFailed();
Console.WriteLine("Deep equality of variant records: PASSED");
"#
        ),
        json_inputs.as_bytes(),
    );
}

/// The `HashSet`s and `Dictionary`s that the Bincode deserializer makes find
/// a `byte[]`, list or tuple key by its content (#347).
#[test]
fn test_csharp_bincode_runtime_on_sets_and_maps_with_deep_keys() {
    use deep_equality_fixture::{CSHARP_SET_CHECKS, Indexed, indexed};

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(BincodePlugin)
        .generate(&reflect!(Indexed).unwrap())
        .unwrap();

    let reference = bincode::serialize(&indexed()).unwrap();

    make_executable(&dir, "Example");
    fs::write(
        dir.join("Program.cs"),
        format!(
            r#"using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using Example;
{CSHARP_SET_CHECKS}
byte[] input = {bytes};
var value = Indexed.BincodeDeserialize(input);
CheckSets(value.Sets, "Bincode");

Check(value.ByBlob.TryGetValue(new byte[] {{ 1, 2 }}, out var byBlob) && byBlob == 5, "map by bytes does not find equal bytes");
Check(!value.ByBlob.ContainsKey(new byte[] {{ 1 }}), "map by bytes finds different bytes");
Check(value.ByList.TryGetValue(new ObservableCollection<uint> {{ 1, 2 }}, out var byList) && byList == 6, "map by lists does not find an equal list");
Check(value.ByPair.TryGetValue((3, new byte[] {{ 4 }}), out var byPair) && byPair == 7, "map by tuples does not find an equal tuple");

ThrowIfFailed();
Console.WriteLine("Bincode sets and maps with deep keys: PASSED");
"#,
            bytes = quote_bytes(&reference),
        ),
    )
    .unwrap();

    dotnet_run(&dir);
}

/// The `HashSet`s that the JSON deserializer makes find a `byte[]`, list or
/// tuple element by its content (#347). `serde_json` cannot write a map whose
/// keys are not strings, so this test has no maps.
#[test]
fn test_csharp_json_runtime_on_sets_with_deep_elements() {
    use deep_equality_fixture::{CSHARP_SET_CHECKS, Keyed, keyed};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&reflect!(Keyed).unwrap())
        .unwrap();

    let reference = serde_json::to_vec(&keyed()).unwrap();

    run_csharp_json_program(
        &dir,
        "Example",
        &format!(
            r#"using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using Example;
{CSHARP_SET_CHECKS}
var value = Keyed.JsonDeserialize(File.ReadAllText("input.json"));
CheckSets(value, "JSON");

ThrowIfFailed();
Console.WriteLine("JSON sets with deep elements: PASSED");
"#
        ),
        &reference,
    );
}

/// `StructuralEquality` compares a set or a map that the user makes with the
/// default comparer by content, also when the set holds two arrays with equal
/// bytes. A variant field whose type is a generated class still compares by
/// identity, because a class compares by reference (#350).
#[test]
fn test_csharp_structural_equality_on_user_sets_and_class_fields() {
    #[derive(Facet)]
    struct Inner {
        value: u32,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(dead_code)]
    enum Shell {
        Held(Inner),
        HeldList(Vec<Inner>),
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");
    csharp::Installer::new("Example", &dir)
        .generate(&reflect!(Shell).unwrap())
        .unwrap();

    make_executable(&dir, "Example");
    fs::write(
        dir.join("Program.cs"),
        r#"using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using Example;
using Facet.Runtime.Serde;

var failures = new List<string>();
void Check(bool condition, string message)
{
    if (!condition) failures.Add(message);
}

// Sets of bytes that the user makes, with the default comparer.
var left = new HashSet<byte[]> { new byte[] { 1, 2 }, new byte[] { 3 } };
var right = new HashSet<byte[]> { new byte[] { 3 }, new byte[] { 1, 2 } };
var twice = new HashSet<byte[]> { new byte[] { 1, 2 }, new byte[] { 1, 2 }, new byte[] { 3 } };
var different = new HashSet<byte[]> { new byte[] { 1, 2 }, new byte[] { 4 } };
var sets = StructuralEquality.Set(StructuralEquality.Bytes);
Check(!left.SetEquals(right), "the default comparer finds bytes by content");
Check(sets.Equals(left, right), "sets with equal bytes are not equal");
Check(sets.GetHashCode(left) == sets.GetHashCode(right), "sets with equal bytes have different hashes");
Check(sets.Equals(left, twice), "a set that holds equal bytes twice is not equal");
Check(sets.GetHashCode(left) == sets.GetHashCode(twice), "a set that holds equal bytes twice has a different hash");
Check(!sets.Equals(left, different), "sets with different bytes are equal");
Check(new HashSet<byte[]>(StructuralEquality.Bytes) { new byte[] { 1, 2 } }.Contains(new byte[] { 1, 2 }),
    "a set with the Bytes comparer does not find equal bytes");

// A map by bytes that the user makes, with the default comparer.
var maps = StructuralEquality.Map(StructuralEquality.Bytes, EqualityComparer<int>.Default);
var byBytes = new Dictionary<byte[], int> { [new byte[] { 1 }] = 1, [new byte[] { 2 }] = 2 };
var byEqualBytes = new Dictionary<byte[], int> { [new byte[] { 2 }] = 2, [new byte[] { 1 }] = 1 };
Check(maps.Equals(byBytes, byEqualBytes), "maps with equal entries are not equal");
Check(maps.GetHashCode(byBytes) == maps.GetHashCode(byEqualBytes), "maps with equal entries have different hashes");
Check(!maps.Equals(byBytes, new Dictionary<byte[], int> { [new byte[] { 1 }] = 1, [new byte[] { 2 }] = 3 }),
    "maps with different values are equal");

// A class compares by reference, so a variant with a class field compares
// that field by identity.
var inner = new Inner { Value = 1 };
var equalInner = new Inner { Value = 1 };
Check(new Shell.Held(inner).Equals(new Shell.Held(inner)), "the same class instance is not equal");
Check(!new Shell.Held(inner).Equals(new Shell.Held(equalInner)), "a class with equal content is equal");
Check(new Shell.HeldList(new ObservableCollection<Inner> { inner }).Equals(new Shell.HeldList(new ObservableCollection<Inner> { inner })),
    "lists of the same class instance are not equal");
Check(!new Shell.HeldList(new ObservableCollection<Inner> { inner }).Equals(new Shell.HeldList(new ObservableCollection<Inner> { equalInner })),
    "lists of classes with equal content are equal");

if (failures.Count > 0)
    throw new Exception($"{failures.Count} checks failed:\n" + string.Join("\n", failures));
Console.WriteLine("Structural equality on user sets and class fields: PASSED");
"#,
    )
    .unwrap();

    dotnet_run(&dir);
}

/// The C# program of
/// [`test_csharp_structural_equality_fast_path_on_sets_and_maps`]. A
/// comparison that uses a set or a dictionary directly allocates nothing, and
/// a comparison that copies one allocates, so the program measures the bytes
/// that each comparison allocates.
const FAST_PATH_PROGRAM: &str = r#"using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using Facet.Runtime.Serde;

var failures = new List<string>();
void Check(bool condition, string message)
{
    if (!condition) failures.Add(message);
}

// The bytes that `action` allocates, after one call to warm it up.
long Allocated(Action action)
{
    action();
    var before = GC.GetAllocatedBytesForCurrentThread();
    action();
    return GC.GetAllocatedBytesForCurrentThread() - before;
}

// Comparers that factories make with equal arguments are equal.
var bytes = StructuralEquality.Bytes;
var uints = EqualityComparer<uint>.Default;
Check(StructuralEquality.List(bytes).Equals(StructuralEquality.List(bytes)), "List comparers are not equal");
Check(StructuralEquality.List(bytes).GetHashCode() == StructuralEquality.List(bytes).GetHashCode(), "List comparers have different hashes");
Check(StructuralEquality.Array(uints).Equals(StructuralEquality.Array(uints)), "Array comparers are not equal");
Check(StructuralEquality.Set(bytes).Equals(StructuralEquality.Set(bytes)), "Set comparers are not equal");
Check(StructuralEquality.Map(bytes, uints).Equals(StructuralEquality.Map(bytes, uints)), "Map comparers are not equal");
Check(StructuralEquality.Nullable(StructuralEquality.Tuple(bytes, uints)).Equals(StructuralEquality.Nullable(StructuralEquality.Tuple(bytes, uints))),
    "Nullable comparers are not equal");
Check(StructuralEquality.NullableRef(bytes).Equals(StructuralEquality.NullableRef(bytes)), "NullableRef comparers are not equal");
Check(StructuralEquality.Tuple(bytes, uints).Equals(StructuralEquality.Tuple(bytes, uints)), "Tuple comparers are not equal");
Check(StructuralEquality.Tuple(bytes, uints).GetHashCode() == StructuralEquality.Tuple(bytes, uints).GetHashCode(),
    "Tuple comparers have different hashes");
Check(StructuralEquality.Tuple(uints, uints, uints, uints, uints, uints, uints, StructuralEquality.Tuple(bytes))
        .Equals(StructuralEquality.Tuple(uints, uints, uints, uints, uints, uints, uints, StructuralEquality.Tuple(bytes))),
    "Tuple comparers of eight elements are not equal");
Check(!StructuralEquality.List(bytes).Equals(StructuralEquality.List(EqualityComparer<byte[]>.Default)),
    "List comparers with different element comparers are equal");
Check(!StructuralEquality.Tuple(bytes, uints).Equals(StructuralEquality.Tuple(EqualityComparer<byte[]>.Default, uints)),
    "Tuple comparers with different element comparers are equal");

// Sets of bytes: with the element comparer (fast), with the default comparer
// and bytes of equal content twice (slow), and one of each.
var sets = StructuralEquality.Set(bytes);
var fast = new HashSet<byte[]>(bytes) { new byte[] { 1, 2 }, new byte[] { 3 } };
var fastAgain = new HashSet<byte[]>(bytes) { new byte[] { 3 }, new byte[] { 1, 2 } };
var slow = new HashSet<byte[]> { new byte[] { 1, 2 }, new byte[] { 1, 2 }, new byte[] { 3 } };
var slowAgain = new HashSet<byte[]> { new byte[] { 3 }, new byte[] { 1, 2 } };
var fastOther = new HashSet<byte[]>(bytes) { new byte[] { 1, 2 }, new byte[] { 4 } };
var slowOther = new HashSet<byte[]> { new byte[] { 1, 2 }, new byte[] { 4 } };
foreach (var (a, b, what) in new[] { (fast, fastAgain, "fast"), (slow, slowAgain, "slow"), (fast, slow, "mixed"), (slow, fast, "mixed, reversed") })
{
    Check(sets.Equals(a, b), $"{what} sets with equal bytes are not equal");
    Check(sets.GetHashCode(a) == sets.GetHashCode(b), $"{what} sets with equal bytes have different hashes");
}
foreach (var (a, b, what) in new[] { (fast, fastOther, "fast"), (slow, slowOther, "slow"), (fast, slowOther, "mixed"), (slow, fastOther, "mixed, reversed") })
{
    Check(!sets.Equals(a, b), $"{what} sets with different bytes are equal");
}
var sizes = new HashSet<byte[]>(bytes) { new byte[] { 1, 2 } };
Check(!sets.Equals(fast, sizes) && !sets.Equals(sizes, slow), "sets of different sizes are equal");

// A set that uses an equal comparer, not the same instance, uses the fast
// path, as a set that a deserializer makes does.
var lists = StructuralEquality.Set(StructuralEquality.List(bytes));
var listsLeft = new HashSet<ObservableCollection<byte[]>>(StructuralEquality.List(bytes)) { new() { new byte[] { 1 } } };
var listsRight = new HashSet<ObservableCollection<byte[]>>(StructuralEquality.List(bytes)) { new() { new byte[] { 1 } } };
Check(lists.Equals(listsLeft, listsRight), "sets of lists with equal comparers are not equal");
Check(Allocated(() => lists.Equals(listsLeft, listsRight)) == 0, "sets with equal comparers are copied");
Check(Allocated(() => lists.GetHashCode(listsLeft)) == 0, "the hash of a set with an equal comparer copies it");

Check(Allocated(() => sets.Equals(fast, fastAgain)) == 0, "Equals copies sets that use the element comparer");
Check(Allocated(() => sets.GetHashCode(fast)) == 0, "GetHashCode copies a set that uses the element comparer");
Check(Allocated(() => sets.Equals(slow, slowAgain)) > 0, "Equals does not copy sets that use another comparer");

// The default comparer of a set of numbers is the comparer that the
// generated code gives it. The default comparer of a set of strings is not
// always `EqualityComparer<string>.Default`, so only its result is checked.
var strings = StructuralEquality.Set(EqualityComparer<string>.Default);
var stringsLeft = new HashSet<string> { "a", "b" };
var stringsRight = new HashSet<string> { "b", "a" };
Check(strings.Equals(stringsLeft, stringsRight), "sets of strings are not equal");
var numbers = StructuralEquality.Set(uints);
var numbersLeft = new HashSet<uint> { 1, 2 };
var numbersRight = new HashSet<uint> { 2, 1 };
Check(numbers.Equals(numbersLeft, numbersRight), "sets of numbers are not equal");
Check(Allocated(() => numbers.Equals(numbersLeft, numbersRight)) == 0, "sets of numbers with the default comparer are copied");

// Maps by bytes: fast, slow (bytes of equal content twice, where the first
// entry counts), and one of each.
var maps = StructuralEquality.Map(bytes, uints);
var fastMap = new Dictionary<byte[], uint>(bytes) { [new byte[] { 1 }] = 1, [new byte[] { 2 }] = 2 };
var fastMapAgain = new Dictionary<byte[], uint>(bytes) { [new byte[] { 2 }] = 2, [new byte[] { 1 }] = 1 };
var slowMap = new Dictionary<byte[], uint> { [new byte[] { 1 }] = 1, [new byte[] { 2 }] = 2, [new byte[] { 1 }] = 9 };
var slowMapAgain = new Dictionary<byte[], uint> { [new byte[] { 2 }] = 2, [new byte[] { 1 }] = 1 };
var fastMapOther = new Dictionary<byte[], uint>(bytes) { [new byte[] { 1 }] = 1, [new byte[] { 2 }] = 3 };
var slowMapOther = new Dictionary<byte[], uint> { [new byte[] { 1 }] = 1, [new byte[] { 2 }] = 3 };
foreach (var (a, b, what) in new[] { (fastMap, fastMapAgain, "fast"), (slowMap, slowMapAgain, "slow"), (fastMap, slowMap, "mixed"), (slowMap, fastMap, "mixed, reversed") })
{
    Check(maps.Equals(a, b), $"{what} maps with equal entries are not equal");
    Check(maps.GetHashCode(a) == maps.GetHashCode(b), $"{what} maps with equal entries have different hashes");
}
foreach (var (a, b, what) in new[] { (fastMap, fastMapOther, "fast"), (slowMap, slowMapOther, "slow"), (fastMap, slowMapOther, "mixed"), (slowMap, fastMapOther, "mixed, reversed") })
{
    Check(!maps.Equals(a, b), $"{what} maps with different values are equal");
}
Check(Allocated(() => maps.Equals(fastMap, fastMapAgain)) == 0, "Equals copies maps that use the key comparer");
Check(Allocated(() => maps.GetHashCode(fastMap)) == 0, "GetHashCode copies a map that uses the key comparer");
Check(Allocated(() => maps.Equals(slowMap, slowMapAgain)) > 0, "Equals does not copy maps that use another comparer");

var byName = StructuralEquality.Map(EqualityComparer<string>.Default, StructuralEquality.Bytes);
var byNameLeft = new Dictionary<string, byte[]> { ["a"] = new byte[] { 1 } };
var byNameRight = new Dictionary<string, byte[]> { ["a"] = new byte[] { 1 } };
Check(byName.Equals(byNameLeft, byNameRight), "maps by strings are not equal");

if (failures.Count > 0)
    throw new Exception($"{failures.Count} checks failed:\n" + string.Join("\n", failures));
Console.WriteLine("Structural equality fast path on sets and maps: PASSED");
"#;

/// `StructuralEquality.Set` and `Map` use a set or a dictionary directly when
/// its comparer is equal to the element or key comparer, and copy it
/// otherwise. Both paths, and a pair with one of each, give the same result.
/// Two comparers that a factory makes with equal arguments are equal, so a
/// set that a deserializer makes with a new comparer uses the fast path (#347).
#[test]
fn test_csharp_structural_equality_fast_path_on_sets_and_maps() {
    #[derive(Facet)]
    struct Anchor {
        value: u32,
    }

    let dir = tempdir().unwrap();
    let dir = dir.path().to_path_buf().join("testing");
    csharp::Installer::new("Example", &dir)
        .generate(&reflect!(Anchor).unwrap())
        .unwrap();

    make_executable(&dir, "Example");
    fs::write(dir.join("Program.cs"), FAST_PATH_PROGRAM).unwrap();

    dotnet_run(&dir);
}

/// The cases of [`common::internal_payloads`] that the C# program runs.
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

/// Generates C# for [`common::internal_payloads::Tagged`], and runs a program
/// that writes and reads each case of [`INTERNAL_PAYLOAD_CASES`]. Returns what
/// it printed, for [`common::internal_payloads::check_outputs`].
///
/// The generated classes compare by reference, so the program compares a
/// value that it reads with its own value by the JSON that it writes for each.
fn run_csharp_internal_payloads() -> String {
    use common::internal_payloads::{Tagged, inputs};

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&reflect!(Tagged).unwrap())
        .unwrap();

    let input = serde_json::to_vec(&inputs(INTERNAL_PAYLOAD_CASES)).unwrap();
    let outputs = run_csharp_json_program(
        &dir,
        "Example",
        r#"using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using Example;

static string Line(string text) => text.Replace("\n", " ").Replace("\r", " ");

var inputs = JsonDocument.Parse(File.ReadAllText("input.json")).RootElement;
var values = new List<(string, Tagged)>
{
    ("Fields", new Tagged.Fields(new Point { X = 1, Y = -1 })),
    ("Map", new Tagged.Map(new Dictionary<string, uint> { ["a"] = 1 })),
    ("StringMap", new Tagged.StringMap(new Dictionary<string, string> { ["a"] = "b" })),
    ("NewTypeOverMap", new Tagged.NewTypeOverMap(new NewTypeOverMap { Value = new Dictionary<string, string> { ["a"] = "b" } })),
    ("NewTypeOverIntMap", new Tagged.NewTypeOverIntMap(new NewTypeOverIntMap { Value = new Dictionary<string, uint> { ["a"] = 1 } })),
    ("NewTypeOverPrimitive", new Tagged.NewTypeOverPrimitive(new NewTypeOverPrimitive { Value = 5 })),
    ("TupleStruct", new Tagged.TupleStruct(new TupleStruct { Field0 = 1, Field1 = -1 })),
    ("ExternalPlain", new Tagged.External(new External.Plain())),
    ("ExternalWrapped", new Tagged.External(new External.Wrapped(3))),
    ("AllUnit", new Tagged.AllUnit(AllUnit.High)),
    ("NewTypeOverExternal", new Tagged.NewTypeOverExternal(new NewTypeOverExternal { Value = new External.Plain() })),
    ("NewTypeOverNewTypeOverExternal", new Tagged.NewTypeOverNewTypeOverExternal(new NewTypeOverNewTypeOverExternal { Value = new NewTypeOverExternal { Value = new External.Plain() } })),
    ("NewTypeOverAllUnit", new Tagged.NewTypeOverAllUnit(new NewTypeOverAllUnit { Value = AllUnit.High })),
};
foreach (var (name, value) in values)
{
    string encoded;
    try { encoded = value.JsonSerialize(); }
    catch (Exception e) { encoded = "THROWS " + e.Message; }
    Console.WriteLine($"JSON:ENC:{name}:{Line(encoded)}");
    var input = inputs.GetProperty(name).GetString()!;
    string decoded;
    try
    {
        var read = Tagged.JsonDeserialize(input);
        string again;
        try { again = read.JsonSerialize(); }
        catch (Exception e) { again = "THROWS " + e.Message; }
        decoded = again == encoded ? "EQUAL" : "DIFFERENT " + again;
    }
    catch (Exception e) { decoded = "THROWS " + e.Message; }
    Console.WriteLine($"JSON:DEC:{name}:{Line(decoded)}");
}
"#,
        &input,
    );
    outputs.join("\n")
}

/// The generated C# writes and reads each newtype payload of an internally
/// tagged enum that it agrees on with `serde_json`, as `serde_json` does.
#[test]
fn test_csharp_json_runtime_internal_tagging_agrees_with_serde_json() {
    common::internal_payloads::check_outputs(
        "C#",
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
        &run_csharp_internal_payloads(),
    );
}

/// In an internally tagged enum, `serde_json` writes a unit variant of an
/// externally tagged enum as `{"type":"External","Plain":null}`, not as the
/// variant name alone. C# writes and reads the same JSON.
#[test]
fn test_csharp_json_runtime_internal_tagging_round_trips_external_unit_variants() {
    common::internal_payloads::check_outputs(
        "C#",
        &["ExternalPlain", "AllUnit"],
        &run_csharp_internal_payloads(),
    );
}

/// In an internally tagged enum, `serde_json` writes a unit variant of an
/// externally tagged enum in a newtype struct payload as
/// `{"type":"NewTypeOverExternal","Plain":null}`. C# writes and reads the same
/// JSON.
#[test]
fn test_csharp_json_runtime_internal_tagging_round_trips_newtype_over_external_unit_variants() {
    common::internal_payloads::check_outputs(
        "C#",
        &["NewTypeOverExternal"],
        &run_csharp_internal_payloads(),
    );
}

/// `serde_json` writes a unit variant of an externally tagged enum in a newtype
/// struct over a newtype struct payload as
/// `{"type":"NewTypeOverNewTypeOverExternal","Plain":null}`. C# writes and
/// reads the same JSON.
#[test]
fn test_csharp_json_runtime_internal_tagging_round_trips_nested_newtype_unit_variants() {
    common::internal_payloads::check_outputs(
        "C#",
        &["NewTypeOverNewTypeOverExternal"],
        &run_csharp_internal_payloads(),
    );
}

/// `serde_json` writes a variant of an enum with only unit variants in a
/// newtype struct payload as `{"type":"NewTypeOverAllUnit","High":null}`. C#
/// writes and reads the same JSON.
#[test]
fn test_csharp_json_runtime_internal_tagging_round_trips_newtype_over_all_unit_variants() {
    common::internal_payloads::check_outputs(
        "C#",
        &["NewTypeOverAllUnit"],
        &run_csharp_internal_payloads(),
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
        .unwrap_or_else(|| panic!("C# printed no {prefix}\n{outputs:?}"))
}

/// Generates C# for [`common::internal_unit_payloads::Tagged`], and runs a
/// program that writes each case, reads the JSON that `serde_json` writes for
/// it, and reads the JSON with a field in addition to the tag. Returns the
/// lines that the program printed: `ENC:NAME:…`, `DEC:NAME:…` and
/// `EXTRA:NAME:…`.
///
/// Each case writes the tag alone, so a comparison by the JSON that C# writes
/// cannot tell the cases apart. The program compares the case of a value that
/// it reads, and prints `EQUAL` if the case is correct.
fn run_csharp_internal_unit_payloads() -> Vec<String> {
    use common::internal_unit_payloads::Tagged;

    let dir = tempdir().unwrap();
    let dir = dir.path().join("testing");
    csharp::Installer::new("Example", &dir)
        .plugin(JsonPlugin)
        .generate(&reflect!(Tagged).unwrap())
        .unwrap();

    run_csharp_json_program(
        &dir,
        "Example",
        r#"using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using Example;
using Facet.Runtime.Serde;

static string Line(string text) => text.Replace("\n", " ").Replace("\r", " ");

static bool Same(string name, Tagged value) => (name, value) switch
{
    ("Bare", Tagged.Bare) or ("Wrapped", Tagged.Wrapped) or ("Nested", Tagged.Nested) => true,
    _ => false,
};

static string Read(string name, string json)
{
    try
    {
        var read = Tagged.JsonDeserialize(json);
        return Same(name, read) ? "EQUAL" : "DIFFERENT " + read;
    }
    catch (Exception e) { return "THROWS " + e.Message; }
}

var inputs = JsonDocument.Parse(File.ReadAllText("input.json")).RootElement;
var values = new List<(string, Tagged)>
{
    ("Bare", new Tagged.Bare(new Unit())),
    ("Wrapped", new Tagged.Wrapped(new NewTypeOverUnit { Value = new Unit() })),
    ("Nested", new Tagged.Nested(new NewTypeOverNewTypeOverUnit { Value = new NewTypeOverUnit { Value = new Unit() } })),
};
foreach (var (name, value) in values)
{
    string encoded;
    try { encoded = value.JsonSerialize(); }
    catch (Exception e) { encoded = "THROWS " + e.Message; }
    Console.WriteLine($"JSON:ENC:{name}:{Line(encoded)}");
    var input = inputs.GetProperty(name);
    Console.WriteLine($"JSON:DEC:{name}:{Line(Read(name, input.GetProperty("reference").GetString()!))}");
    Console.WriteLine($"JSON:EXTRA:{name}:{Line(Read(name, input.GetProperty("extra").GetString()!))}");
}
"#,
        &internal_unit_payload_inputs(),
    )
}

/// In an internally tagged enum, `serde_json` writes a newtype variant that
/// holds `()`, directly or in a chain of newtype structs, as the tag alone:
/// `{"type":"Bare"}`. C# writes the same JSON (#447).
#[test]
fn test_csharp_json_runtime_internal_tagging_writes_unit_payloads() {
    use common::internal_unit_payloads::{Tagged, value};

    let outputs = run_csharp_internal_unit_payloads();
    let mut failures = Vec::new();
    for name in ["Bare", "Wrapped", "Nested"] {
        let encoded = output_line(&outputs, "ENC", name);
        let expected = serde_json::to_value(value(name)).unwrap();
        let same = serde_json::from_str::<Tagged>(encoded).is_ok_and(|v| v == value(name))
            && serde_json::from_str::<serde_json::Value>(encoded).is_ok_and(|v| v == expected);
        if !same {
            failures.push(format!("{name}: C# wrote {encoded}, expected {expected}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// C# reads the JSON that `serde_json` writes for a newtype variant of an
/// internally tagged enum that holds `()`, directly or in a chain of newtype
/// structs (#447).
#[test]
fn test_csharp_json_runtime_internal_tagging_reads_unit_payloads() {
    use common::internal_unit_payloads::value;

    let outputs = run_csharp_internal_unit_payloads();
    let mut failures = Vec::new();
    for name in ["Bare", "Wrapped", "Nested"] {
        let reference = serde_json::to_string(&value(name)).unwrap();
        let read = output_line(&outputs, "DEC", name);
        if read != "EQUAL" {
            failures.push(format!("{name}: C# read {reference} as {read}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// `serde_json` does not read a newtype variant that holds `()` from an object
/// that has a field in addition to the tag. C# does not read it either.
#[test]
fn test_csharp_json_runtime_internal_tagging_rejects_unit_payloads_with_other_fields() {
    use common::internal_unit_payloads::{Tagged, extra_field_inputs};

    let outputs = run_csharp_internal_unit_payloads();
    for (name, extra) in extra_field_inputs() {
        assert!(serde_json::from_str::<Tagged>(extra).is_err(), "{name}");
        let read = output_line(&outputs, "EXTRA", name);
        assert!(
            read.starts_with("THROWS"),
            "{name}: C# read {extra}: {read}"
        );
    }
}
