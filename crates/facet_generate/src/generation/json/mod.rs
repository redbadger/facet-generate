//! Internal JSON plugin — provides JSON-specific imports, type annotations,
//! and items through the `EmitterPlugin` trait.
//!
//! This module is the counterpart to `super::bincode`. It lives inside the
//! core crate so it can share types and feature constants.
//!
//! # What the plugin handles
//!
//! | Extension point | What it provides |
//! |---|---|
//! | `check` | an error for a tuple of more than twelve elements (C#) |
//! | `imports` | `kotlinx.serialization.*` and runtime serializer imports (Kotlin), `import Serde` (Swift), `Facet.Runtime.Json` and `System.Text.Json` usings (C#), `import * as $json` (TypeScript) |
//! | `type_annotations` | `@Serializable`, naming the type's own serializer where it has one (Kotlin); `[JsonConverter]` naming the type's converter (C#) |
//! | `enum_variant_annotations` | `@SerialName("…")` with the variant's wire name (Kotlin) |
//! | `field_annotations` | `@SerialName("…")` (Kotlin), `[JsonPropertyName("…")]` (C#), with the wire name |
//! | `type_conformances` | `Codable` (Swift) |
//! | `type_body` | `val serialName` accessor for enum classes, and a nested `JsonSerializer` where needed (Kotlin); `CodingKeys`, `init(from:)` / `encode(to:)` where needed, and `jsonSerialize` / `jsonDeserialize` wrappers (Swift); `JsonSerialize` / `JsonDeserialize` wrappers (C#); static `toJson` / `fromJson` and `jsonSerialize` / `jsonDeserialize` on a class (TypeScript) |
//! | `type_items` | the type's `{Type}JsonConverter` (C#); an enum's `toJson{Enum}`, `fromJson{Enum}`, `jsonSerialize{Enum}` and `jsonDeserialize{Enum}` functions (TypeScript) |
//! | `module_items` | the serializers for `Bytes`, `UUID` and `BigInteger`, and the `Bytes` and `UUID` aliases (Kotlin); the `JsonCharConverter` class for a `char` (C#); the `char` adapter (Swift) |
//! | `runtime_files` | the serde runtime and `JsonCoding.kt` (Kotlin); `JsonCoding.swift` (Swift); the core and serde runtime, `JsonSerde.cs`, `JsonConverters.cs`, `JsonSyntax.cs` and `JsonEnum.cs` (C#); `serde/json.ts` (TypeScript) |
//! | `manifest_dependencies` | the `kotlinx-serialization-json` Gradle dependency (Kotlin) |
//!

#[cfg(feature = "kotlin")]
pub mod kotlin;

#[cfg(feature = "swift")]
pub mod swift;

#[cfg(feature = "typescript")]
pub mod typescript;

#[cfg(feature = "csharp")]
pub mod csharp;

/// JSON serialization plugin.
///
/// When added to a language tag's plugin list, it provides the
/// JSON-related imports, annotations, items, and manifest
/// dependencies for that language.
///
/// Each target language has its own `impl EmitterPlugin<Lang>` in a
/// submodule (e.g. [`kotlin`]).
#[derive(Debug, Clone)]
pub struct JsonPlugin;
