//! Plugin infrastructure for extending code generation.
//!
//! The `EmitterPlugin<L>` trait defines well-known extension points that
//! plugins can hook into to inject additional code at each stage of the
//! generation pipeline — imports, type annotations, protocol conformances,
//! method bodies, runtime files, and manifest dependencies.
//!
//! Each plugin is parameterized by a **language tag** `L` (e.g. `Kotlin`,
//! `Swift`), so the same plugin crate can provide different implementations
//! for each target language. For instance, a bincode plugin would implement
//! `EmitterPlugin<Kotlin>` and `EmitterPlugin<Swift>` separately, since the
//! generated serialization code differs between languages.
//!
//! Plugins are stored in the language tag as `Vec<Arc<dyn EmitterPlugin<L>>>`
//! and invoked by the emitter functions at each extension point. The plugin
//! list is built once when the language tag is constructed (typically in the
//! installer or generator) and shared immutably throughout the generation run.
//!
//! # Extension points
//!
//! | Method | When it's called | Example use |
//! |---|---|---|
//! | `name` | When an error message refers to the plugin | `BincodePlugin` |
//! | `module_of` | Before the hooks for a module and its types, to find out if the plugin belongs to that module | the type that the plugin writes code for |
//! | `imports` | Module header | `import kotlinx.serialization.*` |
//! | `type_annotations` | Before a type declaration | `@Serializable` |
//! | `type_conformances` | After the type name | `: KeyPathMutable<Foo>` |
//! | `has_type_body` | Before deciding to open `{ }` (Kotlin and C#) | tell emitter a body is needed |
//! | `type_body_preamble` | Start of type body, before variants | abstract method declarations |
//! | `type_body` | Inside the type body, after fields | `fun patching(...)` |
//! | `after_type` | After the closing brace of every top-level type | extension methods |
//! | `module_helpers` | After imports, before types | feature helper snippets |
//! | `module_footer` | After every type in the module | code that must follow the types |
//! | `module_declarations` | When the Kotlin emitter writes imports, when the C# generator checks for a type with the name of a plugin class, when the C# installer checks external mappings, and when the TypeScript generator checks for two values with one name | a `typealias` from `module_helpers`, a TypeScript function from `after_type` |
//! | `field_annotations` | Before a field declaration | `@SerialName("foo")` |
//! | `enum_variant_annotations` | Before each variant of a Kotlin `enum class` | `@SerialName("Variant1")` |
//! | `runtime_files` | During installation | serde/bincode runtime `.kt` files |
//! | `runtime_declarations` | When the C# installer or generator checks its input, before it writes anything | the CLR names of the runtime types |
//! | `companion_files` | During installation | an extra source file beside the module |
//! | `manifest_dependencies` | When writing the build manifest | `kotlinx-serialization-json` |
//! | `target_dependencies` | When writing the build manifest | `.product(name: "Shared", package: "Shared")` |
//! | `references` | Once per module, before its header is written | a format or a type that the plugin's output uses, so the module declares its aliases and helpers and imports its namespace |
//!
//! ## Where `after_type` fires
//!
//! `after_type` is called once for **every top-level container**, in all four
//! languages, with a top-level [`EmitContext`] (never a variant one):
//!
//! | Language | Call sites |
//! |---|---|
//! | Swift | after `public struct` / `indirect public enum` |
//! | Kotlin | after `data class`, `data object`, `enum class`, `sealed interface` |
//! | TypeScript | after `export class` and after the union type + helpers of an enum |
//! | C# | after `partial class`, `sealed record`, `public enum`, and the `abstract record` variant hierarchy |
//!
//! It is **not** called for the individual variants of an enum, so a plugin
//! that only wants to act on one container shape must say so — see
//! [`EmitterPlugin::after_type`].
//!
//! ## Where `companion_files` land
//!
//! A [`CompanionFile`] is a whole source file that belongs to the module but
//! does not fit in the module's own file. The generator renders the module
//! header in front of it (imports merged with the file's own, no module
//! helpers) and the installer writes it into the module's directory:
//!
//! | Language | Destination |
//! |---|---|
//! | Swift | `Sources/<Module>/<file_name>` |
//! | Kotlin | the module's package directory |
//! | C# | the module's namespace directory |
//! | TypeScript | — a module is a single file, so the hook is ignored |
//!
//! Unlike [`RuntimeFile`]s, companion files are written even when the serde
//! runtime comes from an external package.

use std::io;
#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
use std::sync::Arc;

use std::collections::BTreeMap;

#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
use super::code::{Code, code};
#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
use super::config::DeclaredFormat;
#[cfg(feature = "swift")]
use super::swift::indirect::Indirection;
use super::{CodeGeneratorConfig, Container, indent::IndentWrite, shape::Shape};
use crate::Registry;
#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
use crate::reflection::format::FormatHolder;
use crate::reflection::format::{Format, Named, QualifiedTypeName, VariantFormat};

// ---------------------------------------------------------------------------
// Context types passed to plugin methods
// ---------------------------------------------------------------------------

/// Full context for a plugin extension-point invocation.
///
/// Wraps the [`Container`] (the top-level type being emitted) together with
/// optional [`VariantInfo`] when the call site is inside a sealed-interface /
/// enum variant rather than a top-level type.
///
/// # Registry spelling and emitter spelling
///
/// The formats in an `EmitContext` (field types and variant payloads) are
/// already in emitter spelling. Do not requalify them again. The name of the
/// [`container`](Self::container) is in registry spelling. Write that name
/// bare where it is the name of the declaration. Requalify it once before you
/// write it as a type reference somewhere else. Also requalify it before you
/// give it to a helper such as
/// [`CodeGeneratorConfig::is_enum`](super::CodeGeneratorConfig::is_enum). For
/// the full rule, see the guide section
/// [Naming references correctly](crate::guide::plugins#naming-references-correctly).
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct EmitContext<'a> {
    /// The top-level container (struct or enum) being emitted.
    pub container: &'a Container<'a>,

    /// The fully-populated [`CodeGeneratorConfig`] for the current module.
    ///
    /// Available to plugins so they can read derived data (e.g.
    /// [`is_unit_enum`](CodeGeneratorConfig::is_unit_enum),
    /// [`has_feature`](CodeGeneratorConfig::has_feature), `external_packages`)
    /// without needing to cache it at construction time. Read the derived
    /// sets with the methods of `CodeGeneratorConfig`, because their fields
    /// become private in 0.23.
    pub config: &'a CodeGeneratorConfig,

    /// When the current emission site is a variant inside an enum /
    /// sealed interface, this carries the variant-specific details.
    /// `None` for top-level types.
    ///
    /// In a variant context, [`container`](Self::container) is the enum that
    /// owns the variant.
    pub variant: Option<VariantInfo<'a>>,

    /// The members of the structs that the Swift emitter stores in a box.
    /// Only the Swift emitter sets it.
    #[cfg(feature = "swift")]
    indirection: Option<&'a Indirection>,
}

impl<'a> EmitContext<'a> {
    /// Create a context for a top-level type (no variant).
    #[must_use]
    pub const fn top_level(container: &'a Container<'a>, config: &'a CodeGeneratorConfig) -> Self {
        Self {
            container,
            config,
            variant: None,
            #[cfg(feature = "swift")]
            indirection: None,
        }
    }

    /// Create a context for a variant inside a sealed interface / enum.
    #[must_use]
    pub const fn for_variant(
        container: &'a Container<'a>,
        config: &'a CodeGeneratorConfig,
        variant: VariantInfo<'a>,
    ) -> Self {
        Self {
            container,
            config,
            variant: Some(variant),
            #[cfg(feature = "swift")]
            indirection: None,
        }
    }

    /// Attaches the members that the Swift emitter stores in a box.
    #[cfg(feature = "swift")]
    #[must_use]
    pub(crate) const fn with_indirection(mut self, indirection: &'a Indirection) -> Self {
        self.indirection = Some(indirection);
        self
    }

    /// Whether the Swift emitter stores the member `member` of
    /// [`container`](Self::container) in a box.
    ///
    /// A Swift struct that holds itself by value, directly or through other
    /// structs, does not build. The box puts the member on the heap and breaks
    /// the cycle. It is a private `indirect enum` in the struct, and the public
    /// property of the member is computed from it. The emitter finds these members
    /// one time for the registry of the module.
    ///
    /// Give `member` in registry spelling, as [`fields`](Self::fields) does:
    /// the field name for a struct, `value` for a newtype struct, and
    /// `field0`, `field1` and so on for a tuple struct.
    ///
    /// The result is always `false` in a variant context, and in Kotlin,
    /// TypeScript and C#.
    ///
    /// # Swift
    ///
    /// Read and write the public property as you do for any other member. Two
    /// things are different:
    ///
    /// - Do not set the property in an initializer that you write, because Swift
    ///   rejects a computed property there. Call the memberwise initializer, as
    ///   in `self.init(id: id, next: next)`. Each generated struct has one.
    /// - The box is not `Codable`. So if a plugin adds `Codable` to a struct with
    ///   such a member, it must write `init(from:)` and `encode(to:)` itself.
    ///   Swift cannot synthesize them.
    #[must_use]
    #[allow(
        clippy::missing_const_for_fn,
        reason = "The function is `const` only without the `swift` feature, and a feature must not change the public API."
    )]
    pub fn is_indirect(&self, member: &str) -> bool {
        #[cfg(feature = "swift")]
        if self.variant.is_none()
            && let Some(indirection) = self.indirection
        {
            return indirection.needs_box(self.container.name, member);
        }
        #[cfg(not(feature = "swift"))]
        let _ = member;
        false
    }

    /// Whether this context represents a variant (as opposed to a top-level
    /// type).
    #[must_use]
    pub const fn is_variant(&self) -> bool {
        self.variant.is_some()
    }

    /// Convenience: the simple name of the entity being emitted, in registry
    /// spelling.
    ///
    /// For a top-level type, this is the name of the container. For a
    /// variant, it is [`VariantInfo::name`]. For the name that the Kotlin
    /// declaration of a variant has, read [`VariantInfo::identifier`].
    #[must_use]
    pub fn name(&self) -> &str {
        match &self.variant {
            Some(v) => v.name,
            None => &self.container.name.name,
        }
    }

    /// The variants of the container being emitted, keyed by declaration
    /// index, or `None` when the container is not an enum. The keys can have
    /// gaps where a variant is skipped.
    ///
    /// In a variant context, the container is the enum, so this gives all
    /// the variants of the enum. For the current variant, read
    /// [`variant`](Self::variant).
    #[must_use]
    pub const fn variants(&self) -> Option<&BTreeMap<u32, Named<VariantFormat>>> {
        match self.container.format {
            crate::reflection::format::ContainerFormat::Enum(
                crate::reflection::format::EnumFormat { variants, .. },
            ) => Some(variants),
            _ => None,
        }
    }

    /// Return the normalized fields for the current entity.
    ///
    /// This handles the different representations in the AST:
    ///
    /// - **Variant**: returns `variant.fields` directly (the caller already
    ///   normalized newtype → `[Named("value")]` etc.).
    /// - **`Struct`**: returns the struct's named fields.
    /// - **`NewTypeStruct`**: returns a single field named `"value"`.
    /// - **`TupleStruct`**: returns fields named `"field0"`, `"field1"`, …
    /// - **`UnitStruct`** / **`Enum`**: returns an empty slice.
    #[must_use]
    pub fn fields(&self) -> Vec<Named<Format>> {
        if let Some(v) = &self.variant {
            return v.fields.to_vec();
        }

        Shape::of_container(self.container.format).members()
    }
}

/// Details about the enum / sealed-interface variant currently being emitted.
///
/// Only the Kotlin emitter calls the plugin hooks for each variant, so only a
/// Kotlin plugin gets a `VariantInfo`. The Swift, TypeScript and C# emitters
/// set [`EmitContext::variant`] to `None`.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct VariantInfo<'a> {
    /// The variant's name in registry spelling (e.g. `"Ok"`, `"Err"`): the
    /// name that the Rust enum declares, or its `rename`. This is also the
    /// name that serde writes for the variant.
    pub name: &'a str,

    /// The name that the Kotlin declaration of the variant has.
    ///
    /// For a constant of an `enum class`, it is the upper-case constant, for
    /// example `VARIANT1` (see
    /// [`enum_constant_name`](super::kotlin::enum_constant_name)). For a
    /// class of a `sealed interface`, it is the class name, with each
    /// character that an identifier cannot hold replaced and a hard keyword
    /// in backticks, for example `` `in` `` (see
    /// [`nested_variant_class_name`](super::kotlin::nested_variant_class_name)).
    pub identifier: &'a str,

    /// The variant index that the generated code writes: the position of the
    /// variant among the variants that are not skipped. This is the index that
    /// serde's `Deserialize` reads.
    ///
    /// The generated code reads a different index: the key of the variant in
    /// [`EmitContext::variants`], which is its declaration index. The two
    /// differ after a skipped variant (see
    /// [`ContainerFormat::Enum`](crate::reflection::format::ContainerFormat::Enum)).
    pub index: usize,

    /// The variant's payload format, as the registry records it: `Unit`,
    /// `NewType`, `Tuple` or `Struct`.
    pub format: &'a VariantFormat,

    /// The members of the variant, as its generated class declares them.
    ///
    /// A unit variant has no members. A newtype variant has one member,
    /// `value`. A tuple variant has one member for each element, `field0`,
    /// `field1`, and so on. A struct variant has its fields.
    pub fields: &'a [Named<Format>],

    /// The name of the parent sealed interface / enum that owns this variant.
    /// It is the name of [`EmitContext::container`].
    pub parent_name: &'a str,
}

// ---------------------------------------------------------------------------
// The plugin trait
// ---------------------------------------------------------------------------

/// A plugin that injects additional code at well-defined extension points
/// in the code-generation pipeline.
///
/// `L` is the **language tag** — e.g.
/// [`Kotlin`](super::kotlin::Kotlin),
/// [`Swift`](super::swift::Swift),
/// [`TypeScript`](super::typescript::TypeScript),
/// [`CSharp`](super::csharp::CSharp).
/// A plugin crate provides a separate `impl EmitterPlugin<L>` for each
/// language it supports.
///
/// All methods have default implementations, so plugins only need to override
/// the extension points they care about. Each default does nothing, except the
/// default of [`name`](EmitterPlugin::name), which gives the name of the type.
///
/// # Object safety
///
/// This trait is object-safe. Language tags store plugins as
/// `Arc<dyn EmitterPlugin<L>>` so that heterogeneous plugins can coexist in
/// the same list and the list is cheaply cloneable.
///
/// The writer-accepting methods receive `&mut dyn IndentWrite` (a trait
/// object) rather than a generic `W: IndentWrite`, which preserves object
/// safety. Plugins can call
/// [`indent()`](IndentWrite::indent) / [`unindent()`](IndentWrite::unindent)
/// and all [`Write`](io::Write) methods on this object. To write a block of
/// code, we recommend [`code!`](super::code::code) and
/// [`Code::write`](super::code::Code::write). The functions in the
/// [`indent`](super::indent) module, such as [`block`](super::indent::block),
/// take a `dyn IndentWrite` too.
///
/// # Names and formats from outside `EmitContext`
///
/// The formats in [`EmitContext`] are already in emitter spelling. Do not
/// requalify them again. A name or format that a plugin gets from anywhere
/// else is in registry spelling. Examples are:
///
/// - the name of the container, `ctx.container.name`
/// - a [`QualifiedTypeName`] that the plugin built
/// - a format from
///   [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of)
///
/// Pass such a name or format through the language's `requalify` or
/// `requalify_format` exactly once. Do this before the plugin writes the name
/// or format as a type reference. Also do it before the plugin gives the name
/// or format to a helper such as
/// [`CodeGeneratorConfig::is_enum`](super::CodeGeneratorConfig::is_enum).
/// Write the container's own name bare where it is the name of the
/// declaration. For the full rule, the functions of each language and the
/// result of a second call, see the guide section
/// [Naming references correctly](crate::guide::plugins#naming-references-correctly).
pub trait EmitterPlugin<L>: std::fmt::Debug {
    /// The name of this plugin in an error message.
    ///
    /// The default is the last segment of the path of the Rust type, without
    /// its type arguments. For example, it is `Foo` for `a::Foo<b::Bar>`. So
    /// `Foo<A>` and `Foo<B>` have the same name. If a message must tell them
    /// apart, override this method.
    ///
    /// # Examples
    ///
    /// The name of this plugin is in the error for a type that is not in the
    /// registry:
    ///
    /// **Error message**
    /// ```text
    /// plugin MyPlugin declares that module `shared` references `ROOT::Missing`, which is not a type in the registry
    /// ```
    fn name(&self) -> &str {
        short_type_name(std::any::type_name::<Self>())
    }

    /// The type to whose module this plugin belongs, or `None` if the plugin
    /// belongs to every module. Give the registry name of the type.
    ///
    /// If this hook returns a type, the hooks for a module and for a type are
    /// called only in the module that generates that type. So the plugin does
    /// not have to check in which module it is. To write into more than one
    /// module, but not into all of them, return `None` and ask
    /// [`CodeGeneratorConfig::generates`](super::CodeGeneratorConfig::generates).
    ///
    /// | Hooks | Called |
    /// |---|---|
    /// | [`imports`](Self::imports), [`module_helpers`](Self::module_helpers), [`module_footer`](Self::module_footer), [`module_declarations`](Self::module_declarations), [`references`](Self::references), [`companion_files`](Self::companion_files), [`target_dependencies`](Self::target_dependencies) | in the module of the type |
    /// | [`type_annotations`](Self::type_annotations), [`type_conformances`](Self::type_conformances), [`has_type_body`](Self::has_type_body), [`type_body_preamble`](Self::type_body_preamble), [`type_body`](Self::type_body), [`after_type`](Self::after_type), [`field_annotations`](Self::field_annotations), [`enum_variant_annotations`](Self::enum_variant_annotations) | for each type in the module of the type |
    /// | [`runtime_files`](Self::runtime_files), [`runtime_declarations`](Self::runtime_declarations), [`manifest_dependencies`](Self::manifest_dependencies) | for the package, whatever this hook returns |
    ///
    /// The hook must return the same type each time.
    ///
    /// # Errors from an installer
    ///
    /// An installer returns an error before it writes anything if the type is
    /// not in the registry, or if an external package supplies it:
    ///
    /// **Error message**
    /// ```text
    /// Kotlin: plugin `MyPlugin` belongs to the module of type `Missing` in the root namespace, which is not in the registry
    /// Kotlin: plugin `MyPlugin` belongs to the module of type `Row` in namespace "kit", which an external package supplies, so the plugin would not write anything
    /// ```
    ///
    /// # Without an installer
    ///
    /// A generator that you call directly calls the plugin only if its registry
    /// has the type. It has the registry of one module, so it cannot know
    /// whether the type is in another module or is missing. It does not return
    /// an error in either case.
    ///
    /// A language tag, such as [`Kotlin`](super::kotlin::Kotlin), does not
    /// read this hook. If you add a plugin to a tag and give the tag to an
    /// [`Emitter`](super::Emitter), the plugin is always called.
    ///
    /// # Examples
    ///
    /// **Rust**
    /// ```
    /// # #[cfg(feature = "kotlin")]
    /// # {
    /// use facet_generate::{
    ///     generation::{kotlin::Kotlin, plugin::EmitterPlugin},
    ///     reflection::format::QualifiedTypeName,
    /// };
    ///
    /// /// Writes the code for one effect type into the module of that type.
    /// #[derive(Debug)]
    /// struct HandlerPlugin {
    ///     effect: QualifiedTypeName,
    /// }
    ///
    /// impl EmitterPlugin<Kotlin> for HandlerPlugin {
    ///     fn module_of(&self) -> Option<&QualifiedTypeName> {
    ///         Some(&self.effect)
    ///     }
    /// }
    /// # }
    /// ```
    fn module_of(&self) -> Option<&QualifiedTypeName> {
        None
    }

    // ----- module-level hooks -----

    /// Extra import statements to include in the module header.
    ///
    /// Called once per module, before any types are emitted. The returned
    /// strings are merged with the language's built-in imports and
    /// deduplicated.
    ///
    /// # Swift
    ///
    /// In Swift, each string is a bare module name, such as `"Foundation"`.
    /// The Swift installer makes the target of a module depend on the `Serde`
    /// target only in one case. A plugin must return exactly `"Serde"` from
    /// this method for that module. If the code of a plugin uses a `Serde` type, the
    /// plugin must return `"Serde"` here. This applies to code from
    /// [`after_type`](Self::after_type), from a companion file and from all
    /// other hooks. A `"Serde"` in [`CompanionFile::imports`] alone does not
    /// add the dependency.
    ///
    /// # Examples
    ///
    /// ```text
    /// vec!["import kotlinx.serialization.Serializable".into()]
    /// ```
    fn imports(&self, _config: &CodeGeneratorConfig) -> Vec<String> {
        vec![]
    }

    /// Module-level helper code to emit after imports but before any type
    /// declarations.
    ///
    /// Use this for feature helper snippets (e.g. `ListOfT.kt`),
    /// type aliases, or other module-scoped declarations that types depend on.
    ///
    /// # Errors
    ///
    /// Returns an error if writing the helper code fails.
    fn module_helpers(
        &self,
        _w: &mut dyn IndentWrite,
        _config: &CodeGeneratorConfig,
    ) -> io::Result<()> {
        Ok(())
    }

    /// Module-level code to emit after every type declaration in the module.
    ///
    /// Called once per module, including a namespaced one, after the last
    /// type and after every [`after_type`](Self::after_type) output, in the
    /// order the plugins were registered. To write into the module of one type
    /// only, implement [`module_of`](Self::module_of).
    ///
    /// Use this for code that must follow the types it uses, such as a
    /// TypeScript class that can't be used before its declaration has run.
    ///
    /// The footer starts straight after the last type's closing line, with no
    /// blank line between them, so write a leading newline if you want one.
    /// The collision checks do not read the footer, as with
    /// [`after_type`](Self::after_type). Give the names that it declares at
    /// module scope in [`module_declarations`](Self::module_declarations), so
    /// that the checks see them.
    ///
    /// # Errors
    ///
    /// Returns an error if writing the footer fails.
    fn module_footer(
        &self,
        _w: &mut dyn IndentWrite,
        _config: &CodeGeneratorConfig,
    ) -> io::Result<()> {
        Ok(())
    }

    /// The names this plugin declares at module scope, such as a
    /// `typealias` or a class from [`module_helpers`](Self::module_helpers),
    /// [`after_type`](Self::after_type) or [`companion_files`](Self::companion_files).
    ///
    /// The Kotlin emitter leaves out any import of one of these names, from
    /// itself or any plugin, since an explicit import would hide the
    /// declaration.
    /// The C# installer checks these names when rejecting external CLR
    /// mappings that would bind to a local helper instead of an imported type.
    /// Before it writes anything, the C# generator rejects a module with a
    /// type of one of these names.
    /// Use plain CLR identifiers, with metadata arity for generic types;
    /// source escapes and formatting characters are not supported.
    ///
    /// # TypeScript
    ///
    /// In TypeScript, give the values (functions, constants and classes) that
    /// the plugin declares at module scope in
    /// [`after_type`](Self::after_type) and
    /// [`module_footer`](Self::module_footer), such as `serializeColor`
    /// beside an enum `Color`. Do not give the names that
    /// [`module_helpers`](Self::module_helpers) declares. The TypeScript
    /// generator reads those names from the code that the helpers write, so
    /// it would see each of them two times. Give each name one time. Before it writes anything, the generator rejects a
    /// module in which two of these values, a constructor function, a match
    /// function or a class have one name.
    fn module_declarations(&self, _config: &CodeGeneratorConfig) -> Vec<String> {
        vec![]
    }

    // ----- type-level hooks -----

    /// Annotations to emit immediately before a type declaration.
    ///
    /// Each string is written on its own line above the `data class` /
    /// `struct` / `enum` / etc. An empty string is ignored.
    ///
    /// Only the Kotlin and C# emitters call this hook.
    ///
    /// # Examples
    ///
    /// ```text
    /// vec!["@Serializable".into(), r#"@SerialName("Foo")"#.into()]
    /// ```
    fn type_annotations(&self, _ctx: &EmitContext) -> Vec<String> {
        vec![]
    }

    /// Protocol or interface conformances to append to the type declaration.
    ///
    /// The emitter joins these with `, ` and appends them after the type
    /// name (and any existing conformances). The separator and syntax
    /// (`: ` vs ` : ` vs nothing) are handled by the language emitter.
    ///
    /// Only the Swift and C# emitters call this hook.
    ///
    /// # Examples
    ///
    /// ```text
    /// vec!["KeyPathMutable<Foo>".into(), "Serializable".into()]
    /// ```
    fn type_conformances(&self, _ctx: &EmitContext) -> Vec<String> {
        vec![]
    }

    /// Whether this plugin needs a type body block `{ … }` for the given
    /// context.
    ///
    /// Only the Kotlin and C# emitters call this hook. For the declarations in
    /// this table, if **any** plugin returns `true`, the emitter calls
    /// [`type_body`](Self::type_body) on **every** plugin. If no plugin returns
    /// `true`, the emitter doesn't call `type_body` at all:
    ///
    /// | Language | Declarations that ask `has_type_body` |
    /// |---|---|
    /// | Kotlin | `data class`, `data object` (also a sealed interface's variants) |
    /// | C# | `partial class`, unit `sealed record` |
    ///
    /// So another plugin can cause a call to the `type_body` of a plugin that
    /// returned `false`. If a plugin must not write into a type, its
    /// `type_body` must check the type too.
    ///
    /// The other declarations always have a body. This applies to a Kotlin
    /// `enum class` and `sealed interface`, and to the C# `abstract record`
    /// of an enum with data. For these declarations, the emitter calls
    /// `type_body` on every plugin and does not ask this hook. Swift and
    /// TypeScript never call `has_type_body`. They call `type_body` for every
    /// `struct` and `enum` (Swift) and every `class` (TypeScript).
    ///
    /// So a plugin that writes into a struct in Kotlin or C# must also
    /// return `true` here for that struct. If it does not, and no other plugin
    /// returns `true`, the emitter does not call its `type_body`. The
    /// [plugin guide](crate::guide::plugins) has the full table
    /// ([#239](https://github.com/redbadger/facet-generate/issues/239)).
    ///
    /// The default returns `false`.
    fn has_type_body(&self, _ctx: &EmitContext) -> bool {
        false
    }

    /// Code at the very start of the type body, before any fields or
    /// variants are written.
    ///
    /// In Kotlin sealed interfaces this is where abstract method
    /// declarations (e.g. `fun serialize(serializer: Serializer)`) and
    /// convenience wrappers (e.g. `bincodeSerialize()`) go.
    ///
    /// Only the Kotlin emitter calls this hook. It calls it for every
    /// `sealed interface`, and does not ask
    /// [`has_type_body`](Self::has_type_body) first. It treats the output as
    /// it treats the output of [`type_body`](Self::type_body).
    ///
    /// # Errors
    ///
    /// Returns an error if writing the preamble code fails.
    fn type_body_preamble(&self, _w: &mut dyn IndentWrite, _ctx: &EmitContext) -> io::Result<()> {
        Ok(())
    }

    /// Extra code to emit inside the type body, after all fields / variants
    /// have been written but before the closing brace.
    ///
    /// Use this for methods, companion objects, nested types, etc.
    ///
    /// Start at the left margin, because the emitter indents the output to the
    /// correct level inside the type body. If the last line does not end with a
    /// newline, the emitter adds one. If the output has only whitespace, the
    /// emitter ignores it. The rest of each line does not change, also in a line
    /// that has only spaces.
    ///
    /// The C# emitter writes a blank line before the output of each plugin in a
    /// `partial class` that has properties, and in the `abstract record` of an
    /// enum that has variants. It does not write one for an output that it
    /// ignores.
    ///
    /// The emitters do not call this hook the same way in each language. For
    /// a Kotlin `data class` or `data object`, and for a C# `partial class` or
    /// unit `sealed record`, the emitter calls it on every plugin if the
    /// [`has_type_body`](Self::has_type_body) of any plugin returns `true`. Swift and
    /// TypeScript call it for each type with a body, and do not ask
    /// `has_type_body`. The [`has_type_body`](Self::has_type_body) docs give
    /// the table.
    ///
    /// # Errors
    ///
    /// Returns an error if writing the body code fails. The emitter returns
    /// the same error, and does not write any part of the type.
    fn type_body(&self, _w: &mut dyn IndentWrite, _ctx: &EmitContext) -> io::Result<()> {
        Ok(())
    }

    /// Extra code to emit after the type's closing brace.
    ///
    /// Use this for extension methods, free functions, or companion
    /// declarations that must appear outside the type.
    ///
    /// Called once for **every top-level container** in every language, with
    /// a top-level context (`ctx.is_variant()` is always `false`) — see the
    /// [module docs](self#where-after_type-fires) for the exact call sites.
    /// An implementation that is only meaningful for one container shape must
    /// therefore inspect `ctx.container.format` (or
    /// [`ctx.variants()`](EmitContext::variants)) and return `Ok(())` for the
    /// rest.
    ///
    /// # Errors
    ///
    /// Returns an error if writing the after-type code fails.
    fn after_type(&self, _w: &mut dyn IndentWrite, _ctx: &EmitContext) -> io::Result<()> {
        Ok(())
    }

    // ----- field-level hooks -----

    /// Annotations to emit before an individual field declaration.
    ///
    /// Called once per field in a struct or data class. The `ctx`
    /// parameter provides context about the enclosing type. An empty string
    /// is ignored.
    ///
    /// Only the Kotlin and C# emitters call this hook. In C#, the emitter
    /// writes the annotations above a partial property, so an attribute that
    /// is valid only on a field does not compile.
    ///
    /// # Examples
    ///
    /// ```text
    /// vec![r#"@SerialName("myField")"#.into()]
    /// ```
    fn field_annotations(&self, _field: &Named<Format>, _ctx: &EmitContext) -> Vec<String> {
        vec![]
    }

    /// Inline annotations to prepend to an `enum class` variant declaration.
    ///
    /// Called for each all-unit variant inside an `enum class`. Unlike
    /// [`type_annotations`](Self::type_annotations), these are rendered on
    /// the **same line** as the uppercased variant name, e.g.:
    ///
    /// ```text
    /// @SerialName("Variant1") VARIANT1,
    /// ```
    ///
    /// The returned strings are space-joined and written immediately before
    /// the variant name, with a trailing space separator. An empty string is
    /// ignored.
    ///
    /// The `ctx` parameter is the context of the variant. Its
    /// [`variant`](EmitContext::variant) is always `Some`, and its
    /// [`VariantInfo::name`] is the variant's name as the Rust enum declares
    /// it, not the upper-case Kotlin constant. Its
    /// [`container`](EmitContext::container) is the enum itself, so
    /// [`EmitContext::variants`] gives all the variants of the enum.
    ///
    /// # Examples
    ///
    /// ```text
    /// vec![r#"@SerialName("Variant1")"#.into()]
    /// ```
    fn enum_variant_annotations(&self, _ctx: &EmitContext) -> Vec<String> {
        vec![]
    }

    // ----- installation hooks -----

    /// Runtime support files to install alongside the generated code.
    ///
    /// Called by the installer after code generation. Each [`RuntimeFile`]
    /// describes a file to write into the output directory.
    ///
    /// # External `serde` package
    ///
    /// If the installer has an external package for the `serde` namespace, it
    /// writes the runtime files of no plugin. This applies to every plugin,
    /// including a third-party plugin, and to every language. The external
    /// package must then supply each runtime that the attached plugins need.
    /// The installer does not check this. If a runtime is missing, the
    /// generated project does not build.
    fn runtime_files(&self) -> Vec<RuntimeFile> {
        vec![]
    }

    /// Full CLR names of the types declared by [`runtime_files`](Self::runtime_files).
    ///
    /// C# only: the installer uses this metadata to reject external namespace
    /// mappings that would bind to a local runtime type. Report each runtime
    /// type, including additional types sharing a file. Generic names use CLR
    /// metadata arity (for example, ``Vendor.Runtime.Reader`1``).
    /// Names use plain CLR identifiers, not source escapes or formatting characters.
    /// The installer ignores these declarations when external `serde`
    /// suppresses runtime installation.
    fn runtime_declarations(&self) -> Vec<String> {
        vec![]
    }

    /// Extra source files to write **beside the generated module file**.
    ///
    /// Unlike [`runtime_files`](Self::runtime_files) — which installers skip
    /// when the serde runtime is provided by an external package — a companion
    /// file is written whenever the module itself is, because it is part of the
    /// module rather than of the shared runtime.
    ///
    /// The generator renders the module's own header (package / namespace
    /// declaration and imports, merged with
    /// [`CompanionFile::imports`]) in front of
    /// [`CompanionFile::contents`]; module helpers are *not* repeated, since
    /// they are already declared in the module file and would collide.
    ///
    /// Only Swift, Kotlin and C# write companion files — TypeScript emits a
    /// single file per module and ignores this hook.
    fn companion_files(&self, _config: &CodeGeneratorConfig) -> Vec<CompanionFile> {
        vec![]
    }

    /// Extra dependency entries for the package manifest.
    ///
    /// If two plugins return the same entry, the installer writes it one time.
    ///
    /// The format of each string is language-specific — a Gradle dependency
    /// line for Kotlin, a `NuGet` `<PackageReference ... />` element for C#, an
    /// SPM `.package(...)` entry (unindented) for Swift, or a `package.json`
    /// dependency pair for TypeScript.
    ///
    /// # Examples
    ///
    /// ```text
    /// // Kotlin
    /// vec![r#"implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.9.0")"#.into()]
    /// // Swift
    /// vec![".package(\n    path: \"../Shared\"\n)".into()]
    /// // C#
    /// vec![r#"<PackageReference Include="Acme.Contracts" Version="2.4.1" />"#.into()]
    /// // TypeScript
    /// vec![r#""shared": "file:../pkg""#.into()]
    /// ```
    fn manifest_dependencies(&self) -> Vec<String> {
        vec![]
    }

    /// Extra dependency edges for the generated module's build target.
    ///
    /// Swift only: each string is written verbatim into the SPM target's
    /// `dependencies:` array, so it must be a valid `Target.Dependency`
    /// expression.
    ///
    /// Called once per module, with that module's config — a type in a
    /// namespace is generated into a module of its own, and each gets its own
    /// SPM target. If only the module of one type needs the dependency, implement
    /// [`module_of`](Self::module_of). Contrast
    /// [`manifest_dependencies`](Self::manifest_dependencies), which takes no
    /// config because the manifest's `dependencies:` are the *package*'s and
    /// are asked for once.
    ///
    /// # Examples
    ///
    /// ```text
    /// vec![r#".product(name: "Shared", package: "Shared")"#.into()]
    /// ```
    fn target_dependencies(&self, _config: &CodeGeneratorConfig) -> Vec<String> {
        vec![]
    }

    /// The formats and the types that this plugin's output uses in the module,
    /// in addition to those of the module's own types.
    ///
    /// The generator declares some items only for the formats that the
    /// module uses. Examples are the TypeScript type aliases (`Optional`,
    /// `uint64`), some imports, and the `BincodePlugin` helpers
    /// (`serializeOption`, `serializeOptionOf`). If the code of a plugin uses
    /// a format that no type of the module uses, these items are missing.
    /// Then the code does not compile. Return such a format here. The
    /// generator then treats it as if a type of the module had a field of
    /// that format. So the module gets the declarations that the format needs
    /// in each language.
    ///
    /// The checks of the generator also read each format as the format of a
    /// field of the module. So the items that the format adds take part in
    /// the checks for two names that are the same. If the target language
    /// cannot declare a format, generation fails with an
    /// [`InvalidInput`](io::ErrorKind::InvalidInput) error that names the
    /// plugin and the module. Examples are a Kotlin tuple with more elements
    /// than the serde runtime has, a C# `Option<Option<T>>`, and a Swift set
    /// whose element type is not `Hashable`.
    ///
    /// Return each format in **registry spelling**, as
    /// [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of)
    /// gives it. Do not requalify it.
    ///
    /// # Types
    ///
    /// Each type name in a format is a reference that the module makes, as if
    /// one of its own types had a field of that type. To declare only a type,
    /// return a [`Format::TypeName`]. The name must be a type in the registry,
    /// or generation fails with an
    /// [`InvalidInput`](io::ErrorKind::InvalidInput) error that gives the
    /// [`name`](Self::name) of the plugin and the type.
    ///
    /// The plugin does not add the import or the target dependency itself. Do
    /// not also return them from [`imports`](Self::imports) or
    /// [`target_dependencies`](Self::target_dependencies):
    ///
    /// | Language | What a reference into another module adds |
    /// |---|---|
    /// | Swift | the `import` of that module's target, and a dependency on it in `Package.swift`, which takes part in the check that the targets form no cycle |
    /// | TypeScript | `import * as Ns from "<path>"` |
    /// | Kotlin, C# | nothing, because they write fully qualified names |
    ///
    /// A reference to a type in the module itself adds nothing.
    ///
    /// # Use in the plugin
    ///
    /// Before the plugin renders or serializes the format, it must requalify a
    /// copy of the format. Use the `requalify_format` function of the target
    /// language (for example `typescript::requalify_format`). We recommend
    /// that one function gives the formats to both this hook and the code
    /// that uses them. Then the two lists cannot differ.
    ///
    /// The generator calls this hook once for each module, with the config of
    /// that module. To return formats for one module only, implement
    /// [`module_of`](Self::module_of). The config holds everything that comes
    /// from the module's registry, but not the formats and the types that the
    /// plugins declare.
    ///
    /// # Examples
    ///
    /// ```text
    /// // The plugin writes code that serializes an `Option<u64>` and refers to
    /// // the type `Presence` of the namespace `kit`.
    /// vec![
    ///     Format::Option(Box::new(Format::U64)),
    ///     Format::TypeName(QualifiedTypeName::namespaced("kit".into(), "Presence".into())),
    /// ]
    /// ```
    fn references(&self, _config: &CodeGeneratorConfig) -> Vec<Format> {
        vec![]
    }
}

/// The last segment of the path `type_name`, as [`std::any::type_name`] gives
/// it, without the type arguments of that segment.
///
/// A `::` in brackets belongs to a type argument, an array or a tuple, so it
/// does not start a segment. The `>` of a `->` does not close a bracket. A type
/// that a method declares can have a path that starts with a bracket, such as
/// `<a::Foo as b::Trait>::method::Local`.
fn short_type_name(type_name: &str) -> &str {
    let (mut start, mut end) = (0, type_name.len());
    let mut depth = 0_usize;
    let mut previous = ' ';
    for (index, c) in type_name.char_indices() {
        match c {
            '<' | '(' | '[' | '{' => {
                if c == '<' && depth == 0 && index > start {
                    end = index;
                }
                depth += 1;
            }
            '>' if previous == '-' => {}
            '>' | ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ':' if previous == ':' && depth == 0 => {
                start = index + 1;
                end = type_name.len();
            }
            _ => {}
        }
        previous = c;
    }
    &type_name[start..end]
}

// ---------------------------------------------------------------------------
// Requalify
// ---------------------------------------------------------------------------

/// How a language's emitter spells a reference to a type.
///
/// The emitter writes each type reference in its *emitter spelling*, which
/// can differ from the registry spelling. The formats in [`EmitContext`] are
/// already in emitter spelling. A name that the plugin gets from a different
/// place is in registry spelling, and the plugin must respell it exactly once.
/// The [plugin guide](crate::guide::plugins) tells when.
///
/// Each language has two free functions for this, for example
/// [`csharp::requalify`](crate::generation::csharp::requalify) and
/// [`csharp::requalify_format`](crate::generation::csharp::requalify_format).
/// This trait gives the same functions on the language tag (`Swift`, `Kotlin`,
/// `TypeScript`, `CSharp`), and adds
/// [`requalify_enums`](Self::requalify_enums), which respells the enum sets of
/// a config. Use the trait when code that is generic over the language
/// must respell a name, for example a plugin that implements
/// [`EmitterPlugin<L>`](EmitterPlugin) for each language with one generic
/// function.
///
/// If the C# generator has external namespace mappings, do not use the C#
/// implementation of this trait. Use these methods of a
/// [`CSharpConfig`](crate::generation::csharp::CSharpConfig) with the same
/// mappings instead:
/// [`requalify`](crate::generation::csharp::CSharpConfig::requalify),
/// [`requalify_format`](crate::generation::csharp::CSharpConfig::requalify_format)
/// and [`requalify_enums`](crate::generation::csharp::CSharpConfig::requalify_enums).
/// The C# implementation uses the root-package rules without mappings, as the
/// free C# functions do. So for a name in a mapped namespace, it gives a
/// different spelling from the generator.
///
/// # Testing a single hook
///
/// To test one hook without the generator, give it what the generator gives
/// it. Respell the enum sets of the config with
/// [`requalify_enums`](Self::requalify_enums), and each type reference in the
/// registry with [`requalify`](Self::requalify). Then build the context with
/// [`EmitContext::top_level`]. Take the config of the module from
/// [`module::split`](crate::generation::module::split), so that its enum sets
/// also hold the enums of the other modules.
///
/// **Rust**
/// ```rust
/// # #[cfg(feature = "swift")]
/// # {
/// use facet_generate::{
///     Registry,
///     generation::{
///         CodeGeneratorConfig, Container, module,
///         plugin::{EmitContext, Requalify},
///         swift::Swift,
///     },
///     reflection::format::{
///         ContainerFormat, EnumFormat, Doc, EnumTagging, Format, FormatHolder as _, Named,
///         QualifiedTypeName, VariantFormat,
///     },
/// };
///
/// /// The config and registry for one hook call, respelled for `L` as the
/// /// generator respells them.
/// fn respell<L: Requalify>(
///     config: &CodeGeneratorConfig,
///     registry: &Registry,
/// ) -> (CodeGeneratorConfig, Registry) {
///     let mut config = config.clone();
///     config.update_from(registry);
///     L::requalify_enums(&mut config, registry);
///
///     let mut registry = registry.clone();
///     for format in registry.values_mut() {
///         format
///             .visit_mut(&mut |format| {
///                 if let Format::TypeName(name) = format {
///                     *name = L::requalify(&config, name);
///                 }
///             });
///     }
///     (config, registry)
/// }
///
/// // The module `kit` of the package `SharedTypes` has a struct `Row`, with a
/// // field of the ROOT enum `Event`.
/// let event = QualifiedTypeName::root("Event".to_string());
/// let row = QualifiedTypeName::namespaced("kit".to_string(), "Row".to_string());
/// let unit = Named {
///     name: "Increment".to_string(),
///     doc: Doc::new(),
///     value: VariantFormat::Unit,
/// };
/// let field = Named {
///     name: "event".to_string(),
///     doc: Doc::new(),
///     value: Format::TypeName(event.clone()),
/// };
/// let registry = Registry::from([
///     (
///         event.clone(),
///         ContainerFormat::Enum(EnumFormat {
///             variants: [(0, unit)].into(),
///             tagging: EnumTagging::External,
///             doc: Doc::new(),
///         }),
///     ),
///     (row.clone(), ContainerFormat::Struct(vec![field], Doc::new())),
/// ]);
///
/// // Split the registry into modules, and configure `kit` as the Swift
/// // installer does.
/// let modules = module::split("SharedTypes", &registry);
/// let (kit, module) = modules
///     .iter()
///     .find(|(module, _)| module.config().module_name() == "kit")
///     .expect("the registry has the module `kit`");
/// let config = kit.config().clone().with_root_package("SharedTypes");
///
/// let (config, module) = respell::<Swift>(&config, module);
/// let container = Container::from((&row, &module[&row]));
/// let ctx = EmitContext::top_level(&container, &config);
///
/// // The field type and the enum set use the emitter spelling.
/// let respelled = QualifiedTypeName::namespaced("SharedTypes".to_string(), "Event".to_string());
/// let ContainerFormat::Struct(fields, _) = ctx.container.format else {
///     unreachable!()
/// };
/// assert_eq!(fields[0].value, Format::TypeName(respelled.clone()));
/// assert!(ctx.config.is_unit_enum(&respelled));
/// # }
/// ```
pub trait Requalify {
    /// The spelling that the emitter gives a reference to `name`, a type name
    /// in registry spelling, from the module that `config` describes.
    ///
    /// The language's free `requalify` function does the same, for example
    /// [`swift::requalify`](crate::generation::swift::requalify). Apply it
    /// exactly once to each name.
    fn requalify(config: &CodeGeneratorConfig, name: &QualifiedTypeName) -> QualifiedTypeName;

    /// Respells every type name in `format` with
    /// [`requalify`](Self::requalify).
    ///
    /// The language's free `requalify_format` function does the same, for
    /// example [`swift::requalify_format`](crate::generation::swift::requalify_format).
    /// Apply it exactly once, to a format in registry spelling.
    fn requalify_format(config: &CodeGeneratorConfig, format: &mut Format);

    /// Respells the enum sets of `config` with [`requalify`](Self::requalify),
    /// as the generator does before it emits the module whose registry is
    /// `registry`.
    ///
    /// [`CodeGeneratorConfig::is_enum`] and
    /// [`is_unit_enum`](CodeGeneratorConfig::is_unit_enum) take a name in
    /// emitter spelling. When the generator calls a plugin, the config in
    /// [`EmitContext`] is already respelled. Use this function only when you
    /// call a hook without the generator, for example to test one hook with an
    /// [`EmitContext`] that you build yourself. Then respell each type
    /// reference in the registry with [`requalify`](Self::requalify) too.
    ///
    /// Call it exactly once, after [`CodeGeneratorConfig::update_from`], with
    /// the module's registry in registry spelling. In Swift, a second call
    /// changes nothing. In Kotlin, TypeScript and C#, a second call gives
    /// wrong names.
    ///
    /// Take `config` from [`module::split`](crate::generation::module::split).
    /// Then the enum sets also hold the enums of the other modules. A config
    /// from [`CodeGeneratorConfig::new`] holds only the enums of the registry
    /// that you give to `update_from`.
    ///
    /// A type that `registry` declares keeps the spelling of a local type. Thus
    /// the enum sets agree with the module's own declarations, also where
    /// another module has a type with the same emitter spelling.
    ///
    /// For C# with external namespace mappings, use
    /// [`CSharpConfig::requalify_enums`](crate::generation::csharp::CSharpConfig::requalify_enums)
    /// with the same mappings. This trait method uses the root-package rules
    /// without mappings.
    fn requalify_enums(config: &mut CodeGeneratorConfig, registry: &Registry) {
        config.requalify_enums(registry, Self::requalify);
    }
}

/// Rewrites every type reference in `holder` with `requalify`.
///
/// Each language calls it with its own `requalify` rule.
#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
pub(crate) fn requalify_type_names(
    holder: &mut impl FormatHolder,
    requalify: impl Fn(&QualifiedTypeName) -> QualifiedTypeName,
) {
    holder.visit_mut(&mut |format| {
        if let Format::TypeName(qualified_name) = format {
            *qualified_name = requalify(qualified_name);
        }
    });
}

/// Rewrites every type reference in `registry` with `requalify`, and returns
/// a new registry.
#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
pub(crate) fn requalify_registry(
    registry: &Registry,
    requalify: impl Fn(&QualifiedTypeName) -> QualifiedTypeName,
) -> Registry {
    let mut requalified = registry.clone();
    for container_format in requalified.values_mut() {
        requalify_type_names(container_format, &requalify);
    }
    requalified
}

// ---------------------------------------------------------------------------
// RuntimeFile
// ---------------------------------------------------------------------------

/// A file to be written into the output directory during installation.
///
/// Returned by [`EmitterPlugin::runtime_files`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct RuntimeFile {
    /// Path relative to the installation root directory.
    ///
    /// For example, `"com/novi/serde/Serializer.kt"` or
    /// `"Sources/Serde/Serializer.swift"`.
    pub relative_path: String,

    /// The raw file contents.
    pub contents: Vec<u8>,
}

impl RuntimeFile {
    /// Create a runtime file at `relative_path` with `contents`.
    #[must_use]
    pub fn new(relative_path: impl Into<String>, contents: impl Into<Vec<u8>>) -> Self {
        Self {
            relative_path: relative_path.into(),
            contents: contents.into(),
        }
    }
}

// ---------------------------------------------------------------------------
// CompanionFile
// ---------------------------------------------------------------------------

/// A source file written next to the generated module file, sharing the
/// module's package / namespace.
///
/// Returned by [`EmitterPlugin::companion_files`] and rendered by the language
/// generator, which prepends the module header (see
/// [`companion_files`](EmitterPlugin::companion_files)).
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct CompanionFile {
    /// File name, including the extension — e.g. `"FfiBridge.swift"`.
    ///
    /// The installer writes it into the same directory as the module file, so
    /// this is a bare name, not a path. When two plugins ask for the same file
    /// name, the first one wins.
    pub file_name: String,

    /// Imports needed by [`contents`](Self::contents) on top of the module's
    /// own imports.
    ///
    /// Each string takes the same shape as [`EmitterPlugin::imports`] for the
    /// language: a bare module name in Swift (`"Foundation"`), a whole
    /// `import` line in Kotlin (`"import com.example.CoreFfi"`), and a whole
    /// `using` directive in C# (`"using Example.Shared;"`).
    ///
    /// In Kotlin, the import of a class replaces a module import of a class
    /// with the same name, because Kotlin rejects two such imports. The
    /// generator takes a name that starts with an upper-case letter as the
    /// name of a class. So an upper-case function also replaces a module
    /// import of a class with the same name. To keep the module import,
    /// import the function with an alias (`as`).
    pub imports: Vec<String>,

    /// The body of the file, written after the header.
    ///
    /// In Kotlin, the `import` lines at the top of the body go into the
    /// header with [`imports`](Self::imports). Only blank lines and `//`
    /// comments can come before them. The header writes each import without
    /// its trailing `;` and its `//` comment.
    pub contents: String,
}

impl CompanionFile {
    /// Create a companion file called `file_name`, with the extra `imports`
    /// and the body `contents`.
    #[must_use]
    pub fn new(
        file_name: impl Into<String>,
        imports: Vec<String>,
        contents: impl Into<String>,
    ) -> Self {
        Self {
            file_name: file_name.into(),
            imports,
            contents: contents.into(),
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers for calling plugin lists
// ---------------------------------------------------------------------------

/// Invoke a string-returning plugin method across all plugins and collect
/// the results into a single `Vec`.
///
/// Avoids repetitive `iter().flat_map().collect()` at every call site.
#[cfg(any(feature = "kotlin", feature = "typescript", feature = "csharp"))]
pub(crate) fn collect_from_plugins<L, F>(plugins: &[Arc<dyn EmitterPlugin<L>>], f: F) -> Vec<String>
where
    F: Fn(&dyn EmitterPlugin<L>) -> Vec<String>,
{
    plugins.iter().flat_map(|p| f(p.as_ref())).collect()
}

/// The plugins that write into the module whose registry is `registry`: those
/// that belong to every module, and those that belong to the module of a type
/// of `registry` (see [`EmitterPlugin::module_of`]).
///
/// This function reads the registry and not the namespace of the module,
/// because a caller of a generator can give the config any name.
#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
pub(crate) fn plugins_of_module<L>(
    plugins: &[Arc<dyn EmitterPlugin<L>>],
    registry: &Registry,
) -> Vec<Arc<dyn EmitterPlugin<L>>> {
    plugins
        .iter()
        .filter(|plugin| {
            plugin
                .module_of()
                .is_none_or(|name| registry.contains_key(name))
        })
        .cloned()
        .collect()
}

/// The entries of every plugin for the package manifest, in order, each one
/// time. The same kind of plugin can be added for each of two modules, and
/// then both plugins return the same entry.
#[cfg(any(feature = "swift", feature = "kotlin"))]
pub(crate) fn manifest_dependencies<L>(plugins: &[Arc<dyn EmitterPlugin<L>>]) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    plugins
        .iter()
        .flat_map(|plugin| plugin.manifest_dependencies())
        .filter(|entry| seen.insert(entry.clone()))
        .collect()
}

/// Fails if a plugin belongs to the module of a type for which the installer
/// does not generate a module (see [`EmitterPlugin::module_of`]). The type is
/// not in the registry, or an external package supplies it.
///
/// `modules` are the modules split from the registry, and `language` is the
/// language name at the start of the message.
#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
pub(crate) fn check_modules_of_plugins<L>(
    language: &str,
    plugins: &[Arc<dyn EmitterPlugin<L>>],
    modules: &BTreeMap<super::module::Module, Registry>,
    external_packages: &super::ExternalPackages,
) -> io::Result<()> {
    for plugin in plugins {
        let Some(name) = plugin.module_of() else {
            continue;
        };
        let module = modules
            .iter()
            .find(|(_, registry)| registry.contains_key(name))
            .map(|(module, _)| module);
        let reason = match module {
            None => "which is not in the registry",
            Some(module) if super::install::is_external(external_packages, module.config()) => {
                "which an external package supplies, so the plugin would not write anything"
            }
            Some(_) => continue,
        };
        return Err(super::invalid(format!(
            "{language}: plugin `{}` belongs to the module of {}, {reason}",
            plugin.name(),
            super::collision::TypeName(name)
        )));
    }
    Ok(())
}

/// The references that the plugins declare for one module, with
/// [`references`](EmitterPlugin::references).
#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
#[derive(Debug, Default)]
pub(crate) struct PluginReferences {
    /// Each type name in the formats that the plugins declare, in registry
    /// spelling.
    pub(crate) types: Vec<QualifiedTypeName>,
    /// The formats that the plugins declare, in registry spelling, each with
    /// the plugin that declares it.
    pub(crate) formats: Vec<DeclaredFormat>,
}

/// Collect the [`references`](EmitterPlugin::references) of every plugin for the
/// module `config` describes. Each type name in a format is a referenced type.
/// The function checks that each type is in the registry.
///
/// The function asks each plugin before it changes `config`, so each hook
/// sees the config that comes from the registry only.
///
/// # Errors
///
/// Returns an [`InvalidInput`](io::ErrorKind::InvalidInput) error for the
/// first name that is not a registered type.
#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
pub(crate) fn collect_references<L>(
    plugins: &[Arc<dyn EmitterPlugin<L>>],
    config: &CodeGeneratorConfig,
) -> io::Result<PluginReferences> {
    let mut references = PluginReferences::default();
    for plugin in plugins {
        for format in plugin.references(config) {
            let mut names = Vec::new();
            format.visit(&mut |f| {
                if let Format::TypeName(name) = f {
                    names.push(name.clone());
                }
            });
            for name in names {
                if !config.registry_type_names().contains(&name) {
                    return Err(crate::generation::invalid(format!(
                        "plugin {plugin} declares that module `{module}` references \
                         `{name}`, which is not a type in the registry",
                        plugin = plugin.name(),
                        module = config.module_name(),
                    )));
                }
                references.types.push(name);
            }
            references.formats.push(DeclaredFormat {
                plugin: plugin.name().to_string(),
                format,
            });
        }
    }
    Ok(references)
}

/// Collect the companion files of every plugin, rendering each one's header
/// with `write_header` (which receives the file's extra imports and returns the
/// rendered module header).
///
/// The first plugin to claim a file name wins; later plugins asking for the
/// same name are ignored.
///
/// # Errors
///
/// Returns an error if rendering a header fails.
#[cfg(any(feature = "swift", feature = "csharp"))]
pub(crate) fn render_companion_files<L, F>(
    plugins: &[Arc<dyn EmitterPlugin<L>>],
    config: &CodeGeneratorConfig,
    mut write_header: F,
) -> io::Result<Vec<CompanionFile>>
where
    F: FnMut(&[String]) -> io::Result<String>,
{
    render_companion_files_with(plugins, config, |file| {
        let header = write_header(&file.imports)?;
        Ok(join_header(&header, &file.contents))
    })
}

/// Collect the companion files of every plugin, as
/// [`render_companion_files`] does, but let `render` make each file's final
/// contents from the file that the plugin returns.
///
/// # Errors
///
/// Returns an error if `render` fails.
#[cfg(any(feature = "kotlin", feature = "swift", feature = "csharp"))]
pub(crate) fn render_companion_files_with<L, F>(
    plugins: &[Arc<dyn EmitterPlugin<L>>],
    config: &CodeGeneratorConfig,
    mut render: F,
) -> io::Result<Vec<CompanionFile>>
where
    F: FnMut(&CompanionFile) -> io::Result<String>,
{
    let mut seen = std::collections::BTreeSet::new();
    let mut files = Vec::new();

    for plugin in plugins {
        for file in plugin.companion_files(config) {
            if !seen.insert(file.file_name.clone()) {
                continue;
            }
            let contents = render(&file)?;
            files.push(CompanionFile {
                file_name: file.file_name,
                imports: file.imports,
                contents,
            });
        }
    }

    Ok(files)
}

/// Join a rendered module header and a companion file's body, separated by a
/// single blank line and terminated by a newline.
#[cfg(any(feature = "kotlin", feature = "swift", feature = "csharp"))]
pub(crate) fn join_header(header: &str, body: &str) -> String {
    let header = header.trim_end();
    let body = body.trim_start_matches('\n');

    let mut contents = if header.is_empty() {
        body.to_string()
    } else {
        format!("{header}\n\n{body}")
    };

    if !contents.ends_with('\n') {
        contents.push('\n');
    }

    contents
}

/// Check whether *any* plugin in the list returns `true` for a predicate.
#[cfg(any(feature = "kotlin", feature = "csharp"))]
pub(crate) fn any_plugin<L, F>(plugins: &[Arc<dyn EmitterPlugin<L>>], f: F) -> bool
where
    F: Fn(&dyn EmitterPlugin<L>) -> bool,
{
    plugins.iter().any(|p| f(p.as_ref()))
}

/// The output of one hook of every plugin, in order, to insert in a
/// [`code!`](super::code::code) block. The output of each plugin starts on a new
/// line. An output that has only whitespace is ignored.
///
/// # Errors
///
/// Returns the first error of a hook.
#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
pub(crate) fn hook_output<L, F>(plugins: &[Arc<dyn EmitterPlugin<L>>], hook: F) -> io::Result<Code>
where
    F: Fn(&dyn EmitterPlugin<L>, &mut dyn IndentWrite) -> io::Result<()>,
{
    let mut outputs = Vec::new();
    for plugin in plugins {
        let output = Code::from_writer(|w| hook(plugin.as_ref(), w))?;
        if !output.as_str().trim().is_empty() {
            outputs.push(output);
        }
    }
    Ok(code! { $outputs })
}

/// The [`type_annotations`](EmitterPlugin::type_annotations) of every plugin
/// for the type `ctx` describes. A hole puts each one on its own line.
#[cfg(any(feature = "kotlin", feature = "csharp"))]
pub(crate) fn type_annotations<L>(
    plugins: &[Arc<dyn EmitterPlugin<L>>],
    ctx: &EmitContext,
) -> Vec<Code> {
    collect_from_plugins(plugins, |p| p.type_annotations(ctx))
        .into_iter()
        .map(Code::raw)
        .collect()
}
