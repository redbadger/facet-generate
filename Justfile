# Use powershell on Windows to avoid Git Bash's `link.exe` shadowing MSVC's linker

set windows-shell := ["pwsh", "-c"]

# Extract the workspace version from Cargo.toml
version := `grep -m1 '^version' crates/facet_generate/Cargo.toml | sed 's/version = "\(.*\)"/\1/'`
attrs-version := `grep -m1 '^version' crates/facet-generate-attrs/Cargo.toml | sed 's/version = "\(.*\)"/\1/'`
macros-version := `grep -m1 '^version' crates/facet-generate-macros/Cargo.toml | sed 's/version = "\(.*\)"/\1/'`

# The test binaries that compile and run generated code with an external
# toolchain. Windows skips them, and CI runs each one in its own job.
toolchain-tests := "binary(~csharp) | binary(~swift) | binary(~kotlin)"

# default target for local development
default: dev

# builds all crates
build:
    @echo '{{ style("command") }}build:{{ NORMAL }}'
    cargo build --all-features

clean:
    @echo '{{ style("command") }}clean:{{ NORMAL }}'
    cargo clean
    rm -rf crates/facet_generate/runtime/swift/.build

# runs tests (nextest doesn't run doctests, so they run separately)
#
# The generated C# targets .NET 10. `DOTNET_ROLL_FORWARD=Major` lets the C#
# tests run on a later .NET when .NET 10 is not installed. CI does not use
# this recipe on Linux or macOS (see `test-suite`), and it installs .NET 10.
# A value already set in the environment takes precedence.
[unix]
[env("DOTNET_ROLL_FORWARD", env("DOTNET_ROLL_FORWARD", "Major"))]
test:
    @echo '{{ style("command") }}test:{{ NORMAL }}'
    cargo nextest run --all-features
    cargo test --doc --all-features

# Windows skips the tests that compile and run generated Kotlin, Swift and C#.
# The generated code is byte-identical whichever host produced it, and the
# Linux jobs compile and run it on every push. So the Windows job only checks
# the generator itself on Windows. The toolchains are also very slow there:
# Gradle runs around twelve times slower than on Linux, and the Swift compile
# tests took over half an hour in total, with single tests up to five minutes.
# `kotlin_runtime` also needs `kotlinc`, which is not on a Windows runner's PATH.
[windows]
test:
    @echo '{{ style("command") }}test: (Kotlin, Swift and C# toolchain tests skipped on Windows){{ NORMAL }}'
    cargo nextest run --all-features -E 'not ({{ toolchain-tests }})'
    cargo test --doc --all-features

# Each Linux CI job runs one part of the tests, so that each job needs only
# one toolchain. `rest` is every test that needs no Kotlin, Swift or C#
# toolchain, and it also runs the doc tests. The four parts together run each
# test once.

# runs one part of the tests: csharp, swift, kotlin or rest
test-suite suite:
    @echo '{{ style("command") }}test-suite {{ suite }}:{{ NORMAL }}'
    cargo nextest run --all-features -E '{{ if suite == "csharp" { "binary(~csharp)" } else if suite == "swift" { "binary(~swift)" } else if suite == "kotlin" { "binary(~kotlin)" } else if suite == "rest" { "not (" + toolchain-tests + ")" } else { error("unknown suite `" + suite + "`: use csharp, swift, kotlin or rest") } }}'
    {{ if suite == "rest" { "cargo test --doc --all-features" } else { "" } }}

# runs Swift runtime tests (macOS and Linux only)
[unix]
swift-test:
    @echo '{{ style("command") }}swift-test:{{ NORMAL }}'
    swift test --package-path crates/facet_generate/runtime/swift

[windows]
swift-test:
    @echo '{{ style("command") }}swift-test: skipped on Windows{{ NORMAL }}'

# runs tests with snapshot review (interactive, for local dev; see `test`
# for `DOTNET_ROLL_FORWARD`)
[env("DOTNET_ROLL_FORWARD", env("DOTNET_ROLL_FORWARD", "Major"))]
test-review:
    @echo '{{ style("command") }}test-review:{{ NORMAL }}'
    cargo insta test --review --test-runner nextest --all-features

# auto-fix formatting issues
fix:
    @echo '{{ style("command") }}fix:{{ NORMAL }}'
    cargo fmt --all

# validate formatting and lint (strict, no auto-fix)
check:
    @echo '{{ style("command") }}check:{{ NORMAL }}'
    cargo fmt --all -- --check
    cargo clippy --all-targets -- --no-deps -Dwarnings

# The `check` recipe builds with every feature, so it does not see an item
# that only some languages use. This recipe runs clippy with each language
# feature alone, and with no feature, to find such an item. It also runs the
# doc tests with each of these feature sets, so that each example builds
# with only the languages that are enabled.

# lint and run the doc tests with each language feature alone, and with no features
check-features:
    @echo '{{ style("command") }}check-features:{{ NORMAL }}'
    cargo clippy -p facet_generate --all-targets --no-default-features -- --no-deps -Dwarnings
    cargo test -p facet_generate --doc --no-default-features
    cargo clippy -p facet_generate --all-targets --no-default-features --features kotlin -- --no-deps -Dwarnings
    cargo test -p facet_generate --doc --no-default-features --features kotlin
    cargo clippy -p facet_generate --all-targets --no-default-features --features swift -- --no-deps -Dwarnings
    cargo test -p facet_generate --doc --no-default-features --features swift
    cargo clippy -p facet_generate --all-targets --no-default-features --features typescript -- --no-deps -Dwarnings
    cargo test -p facet_generate --doc --no-default-features --features typescript
    cargo clippy -p facet_generate --all-targets --no-default-features --features csharp -- --no-deps -Dwarnings
    cargo test -p facet_generate --doc --no-default-features --features csharp

# local development: fix, check, build, test with snapshot review
dev: fix check build test-review

# builds documentation and fails on warnings
docs:
    @echo '{{ style("command") }}docs:{{ NORMAL }}'
    cargo rustdoc --all-features -p facet-generate-attrs -- -D warnings
    cargo rustdoc --all-features -p facet-generate-macros -- -D warnings
    cargo rustdoc --all-features -p facet_generate -- -D warnings

# CI pipeline: check, build, test (matches .github/workflows/build.yaml)
ci: check check-features docs build test swift-test

update-rust-deps:
    @echo '{{ style("command") }}update-rust-deps:{{ NORMAL }}'
    cargo update
    cargo upgrade --incompatible allow
    cargo update

# Release flow:
#
#   1. bump the version in the crate's Cargo.toml, and date the CHANGELOG
#      section (`## [x.y.z] - unreleased` -> `## [x.y.z] - <date>`)
#   2. `just ci`, then commit the bump and push it to `main`
#   3. create the GitHub release, which creates the tag for you:
#        gh release create "facet-generate-v<version>" --target <commit> \
#          --notes-file <the CHANGELOG section>
#      or, when releasing without a GitHub release, `just tag`
#   4. `just publish`
#
# `facet_generate` depends on an exact version of `facet-generate-macros`. If
# the macro crate has a change since its last release, or if a hidden item that
# `code!` expands to has one, then in step 1 also bump the macro crate and its
# version in the root Cargo.toml. Before step 4, run `just publish-macros` and
# `just tag-macros`, because crates.io must have that version first.
#
# Tagging is deliberately not part of `publish`: `gh release create` already
# creates the tag, so doing it in `publish` too fails the whole recipe after
# the irreversible upload has already happened. Keeping them separate means
# `publish` behaves the same whichever order you release in.

# publish the main crate to crates.io
# Note: run `cargo login` first if you haven't already
publish:
    @echo '{{ style("command") }}publish v{{ version }}:{{ NORMAL }}'
    cargo publish -p facet_generate

# publish the attribute macro crate independently (only needed when it changes)
# Note: run `cargo login` first if you haven't already
publish-attrs:
    @echo '{{ style("command") }}publish facet-generate-attrs v{{ attrs-version }}:{{ NORMAL }}'
    cargo publish -p facet-generate-attrs

# publish the `code!` macro crate, before the main crate (only needed when it changes)
# Note: run `cargo login` first if you haven't already
publish-macros:
    @echo '{{ style("command") }}publish facet-generate-macros v{{ macros-version }}:{{ NORMAL }}'
    cargo publish -p facet-generate-macros

# tag git HEAD and push the tag (unnecessary if a GitHub release made it; HEAD is `@-` under jj)
tag:
    @echo '{{ style("command") }}tag facet-generate-v{{ version }}:{{ NORMAL }}'
    git tag -a "facet-generate-v{{ version }}" -m "Release facet-generate v{{ version }}"
    git push origin "facet-generate-v{{ version }}"

# as `tag`, for the independently versioned attribute macro crate
tag-attrs:
    @echo '{{ style("command") }}tag facet-generate-attrs-v{{ attrs-version }}:{{ NORMAL }}'
    git tag -a "facet-generate-attrs-v{{ attrs-version }}" -m "Release facet-generate-attrs v{{ attrs-version }}"
    git push origin "facet-generate-attrs-v{{ attrs-version }}"

# as `tag`, for the independently versioned `code!` macro crate
tag-macros:
    @echo '{{ style("command") }}tag facet-generate-macros-v{{ macros-version }}:{{ NORMAL }}'
    git tag -a "facet-generate-macros-v{{ macros-version }}" -m "Release facet-generate-macros v{{ macros-version }}"
    git push origin "facet-generate-macros-v{{ macros-version }}"
