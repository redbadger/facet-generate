//! Cross-language expect-file tests.
//!
//! Each sub-module defines one or more Rust types annotated with
//! `#[derive(Facet)]` and invokes the [`test!`] macro, listing the types and
//! target languages (e.g. `test! { MyStruct for kotlin, swift, typescript, csharp }`).
//! The macro reflects the types, runs the full [`CodeGenerator`] pipeline for each
//! language with no plugins, and compares the output against checked-in expect
//! files (`output.kt`, `output.swift`, `output.ts`, `output.cs`) sitting next to
//! the `mod.rs`.
//!
//! Every test names **all** four languages. A language is left out only for a
//! known fault, which a `// FAULT: <languages>: <reason>` line above the
//! `test!` names. [`every_fixture_runs_for_every_language`] checks this.
//!
//! A language that has a known fault can also stay in the `test!` with an
//! ignore reason, for example `typescript = "#278"`. Its test then has
//! `#[ignore = "#278"]`, and its expect file holds the correct output. Run it
//! with `--run-ignored only` to see the fault.
//!
//! Expect files are managed by the [`expect_test`](https://docs.rs/expect_test)
//! crate — running tests with `UPDATE_EXPECT=1` regenerates them.
//!
//! This module is gated on `#[cfg(all(test, feature = "generate"))]` (see
//! `lib.rs`).

use std::path::{Path, PathBuf};

use expect_test::ExpectFile;

use crate::{Registry, generation::CodeGenerator};

/// The result of a test in this module: any error fails the test.
pub(crate) type Result<T = (), E = Box<dyn std::error::Error>> = std::result::Result<T, E>;

mod adjacently_tagged_enum_with_custom_tag_names;
mod anonymous_struct_with_rename;
mod can_generate_adjacently_tagged_enum;
mod can_generate_adjacently_tagged_enum_with_skipped_variants;
mod can_generate_anonymous_struct_with_skipped_fields;
mod can_generate_empty_adjacently_tagged_enum;
mod can_generate_empty_externally_tagged_enum;
mod can_generate_empty_internally_tagged_enum;
mod can_generate_externally_tagged_enum;
mod can_generate_generic_adjacently_tagged_enum;
mod can_generate_generic_struct;
mod can_generate_internally_tagged_enum;
mod can_generate_simple_struct_with_a_comment;
mod can_generate_slice_of_user_type;
mod can_generate_struct_with_skipped_fields;
mod can_generate_unit_enum;
mod can_generate_unit_structs;
mod can_handle_anonymous_struct;
mod can_handle_quote_in_serde_rename;
mod can_handle_serde_rename_all;
mod can_handle_serde_rename_on_top_level;
mod can_handle_space_in_serde_rename;
mod can_handle_unit_type;
mod can_recognize_types_inside_modules;
mod generate_types;
mod generate_types_shadowing_builtins;
mod generate_types_with_keywords;
mod generates_empty_structs_and_initializers;
mod kebab_case_rename;
mod recursive_adjacently_tagged_enum_decorator;
mod smart_pointers;
mod test_adjacently_tagged_enum_case_name_support;
mod test_generate_char;
mod test_internally_tagged_enum_case_name_support;
mod test_optional_type_alias;
mod test_serde_iso8601;
mod test_type_alias;
mod test_uuid;
mod unit_enum_is_properly_named_with_serde_overrides;
mod use_correct_integer_types;

/// Returns the absolute path to the directory containing the current source file.
#[macro_export]
macro_rules! source_dir {
    () => {
        $crate::tests::source_dir_from_file(file!())
    };
}

pub fn source_dir_from_file(file: &str) -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let file_path = Path::new(file);
    let crate_prefix = file_path
        .ancestors()
        .find(|a| !a.as_os_str().is_empty() && manifest_dir.ends_with(a))
        .unwrap();
    manifest_dir
        .join(file_path.strip_prefix(crate_prefix).unwrap())
        .parent()
        .unwrap()
        .to_path_buf()
}

fn check<'a, L: CodeGenerator<'a>>(
    registry: &Registry,
    mut lang: L,
    expect: &ExpectFile,
) -> Result<()> {
    let mut output: Vec<u8> = Vec::new();

    lang.write_output(&mut output, registry)?;

    let actual = String::from_utf8(output)?;
    expect.assert_eq(&actual);

    Ok(())
}

/// The languages that every fixture runs for, and the extension of each
/// language's expect file.
const LANGUAGES: [(&str, &str); 4] = [
    ("kotlin", "kt"),
    ("swift", "swift"),
    ("typescript", "ts"),
    ("csharp", "cs"),
];

/// Each subdirectory of `src/tests` is a fixture that runs for all four
/// languages. A fixture fails this test if it has no `mod` line here, if its
/// `mod.rs` has no `test!` call, if the `test!` call leaves out a language that
/// no `// FAULT:` line names, or if it has an `output.*` file for a language
/// that the `test!` call does not name.
#[test]
fn every_fixture_runs_for_every_language() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests");
    let declared: Vec<String> = std::fs::read_to_string(dir.join("mod.rs"))?
        .lines()
        .filter_map(|line| line.strip_prefix("mod ")?.strip_suffix(';'))
        .map(str::to_string)
        .collect();

    let mut problems = Vec::new();
    let mut fixtures: Vec<_> = std::fs::read_dir(&dir)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<_>>()?;
    fixtures.retain(|path| path.is_dir());
    fixtures.sort();

    for path in fixtures {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !declared.contains(&name) {
            problems.push(format!("{name}: no `mod {name};` line in src/tests/mod.rs"));
        }

        let source = std::fs::read_to_string(path.join("mod.rs"))?;
        let faults: Vec<&str> = source
            .lines()
            .filter_map(|line| line.trim().strip_prefix("// FAULT:"))
            .filter_map(|rest| rest.split_once(':'))
            .flat_map(|(languages, _)| languages.split(','))
            .map(str::trim)
            .collect();
        let code: String = source
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let Some(call) = code.split_once("test!").map(|(_, rest)| rest) else {
            problems.push(format!("{name}: no `test!` call"));
            continue;
        };
        let call = call.split_once('}').map_or(call, |(call, _)| call);
        let named: Vec<&str> = call
            .split_once(" for ")
            .map(|(_, languages)| {
                languages
                    .split(',')
                    .map(|language| language.split_once('=').map_or(language, |(name, _)| name))
                    .map(str::trim)
                    .collect()
            })
            .unwrap_or_default();

        for (language, extension) in LANGUAGES {
            if !named.contains(&language) && !faults.contains(&language) {
                problems.push(format!(
                    "{name}: `test!` does not name {language}, and no `// FAULT:` line names it"
                ));
            }
            if !named.contains(&language) && path.join(format!("output.{extension}")).exists() {
                problems.push(format!(
                    "{name}: has output.{extension}, but `test!` does not name {language}"
                ));
            }
        }
    }

    assert!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

/// Register the given types and output code for the given languages.
/// e.g.
/// ```rust
/// test! {
///    UnitStruct, AnotherType for kotlin, swift, typescript, csharp
/// }
/// ```
///
/// A language can carry an ignore reason, which puts `#[ignore = "<reason>"]`
/// on the test of that language:
/// ```rust
/// test! {
///    Colors for kotlin, swift, typescript = "#278", csharp
/// }
/// ```
#[macro_export]
macro_rules! test {
    ($($ty:ident),* for $($language:ident $(= $reason:literal)?),*) => {
        mod tests {
            use $crate::{tests::check, test};
            use super::*;

            use $crate::tests::Result;
            use expect_test::expect_file;
            use $crate::{
                Registry,
                generation::{CodeGenerator, CodeGeneratorConfig},
                reflection::RegistryBuilder,
            };
            use $crate::generation::{$($language),*};

            fn registry() -> Registry {
                RegistryBuilder::new()
                    $(.add_type::<$ty>().unwrap())*
                    .build()
                    .unwrap()
            }

            $(
                #[test]
                $(#[ignore = $reason])?
                fn $language() -> Result<()> {
                    let package_name = test!(@package $language).to_string();
                    let cfg = CodeGeneratorConfig::new(package_name);
                    let generator = <test!(@gen $language) as CodeGenerator>::new(&cfg);
                    let expect = expect_file!(test!(@out $language));

                    check(&registry(), generator, &expect)
                }
            )*
        }
    };

    (@package kotlin) => { "com.example" };
    (@package swift) => { "ExamplePackage" };
    (@package typescript) => { "example_package" };
    (@package csharp) => { "Example" };

    (@out kotlin) => { "output.kt" };
    (@out swift) => { "output.swift" };
    (@out typescript) => { "output.ts" };
    (@out csharp) => { "output.cs" };

    (@gen kotlin) => { kotlin::KotlinCodeGenerator };
    (@gen swift) => { swift::SwiftCodeGenerator };
    (@gen typescript) => { typescript::TypeScriptCodeGenerator };
    (@gen csharp) => { csharp::CSharpCodeGenerator };
}
