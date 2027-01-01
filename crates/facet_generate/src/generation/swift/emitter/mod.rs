//! AST-to-Swift source rendering.
//!
//! This module implements [`Emitter<Swift>`](super::super::Emitter) for each
//! node type in the format AST, turning abstract type descriptions into
//! idiomatic Swift code.
//!
//! # Emitter implementations
//!
//! | AST node | Swift output |
//! |---|---|
//! | [`Module`] | `import` statements, feature helpers |
//! | [`Container`] | `public struct` or `indirect public enum` |
//! | [`Format`] | Inline type expression (`Int32`, `[String]`, `Set<T>`, …) |
//! | [`Doc`] | `///` doc comments, written by [`write_doc`](crate::generation::swift::write_doc); the docs of a struct variant's fields go in a `- Parameters:` list on its case |
//!
//! # Swift type mapping
//!
//! The [`Format`] emitter maps Rust/reflection types to Swift equivalents —
//! for example `I32` → `Int32`, `Seq(T)` → `[T]`, `Option(T)` → `T?`,
//! `Map(K,V)` → `[K: V]`, tuples of any size → native `(A, B)` (always).
//!
//! # Encoding-dependent output
//!
//! The [`Swift`] language tag carries a list of [`EmitterPlugin`]s. All
//! encoding-specific behaviour is delegated to those plugins — the emitter
//! itself contains no encoding checks. For example:
//!
//! - `BincodePlugin` supplies `serialize` / `deserialize` methods and
//!   `bincodeSerialize` / `bincodeDeserialize` wrappers.
//! - `JsonPlugin` adds a `Codable` conformance (through
//!   [`EmitterPlugin::type_conformances`], which the emitter appends after
//!   `Sendable`), the coding members `serde_json`'s format needs, and
//!   `jsonSerialize` / `jsonDeserialize` wrappers.
//! - With no plugins, only type declarations are emitted, with the same
//!   conformances, boxes and `==` as with a plugin that adds nothing.
//!
//! # Feature helpers
//!
//! The bincode feature helpers (`serializeArray`, `serializeOption`, etc.) are
//! inlined in `BincodePlugin` (`generation/bincode/swift.rs`).
//! They are emitted via the [`EmitterPlugin::module_helpers`] hook when the
//! corresponding [`Feature`] flag is set by
//! [`CodeGeneratorConfig::update_from`].
//!
//! # Hashable / Equatable
//!
//! A type whose fields are all [`Hashable`](https://developer.apple.com/documentation/swift/hashable)
//! declares `: Hashable` conformance, so it can be a `Set` element or a
//! `Dictionary` key. A native tuple of two or more elements, `()`, and a type
//! that holds one of them are not `Hashable`. A dictionary is `Hashable` when
//! its keys and values are. Generation fails if a `Set` element or a `Map` key
//! is not `Hashable`. The installer and the generator check this before they
//! write anything, and the emitter checks it again as it writes each type.
//!
//! # Recursive structs
//!
//! A struct that holds itself by value has an infinite size, so the emitter
//! stores a member on each such cycle in a box. The box is a private `indirect
//! enum` in the struct, and the public property is computed from it. An enum is
//! always `indirect`, so it does not need a box.
//!
//! # Sendable
//!
//! Each struct and enum declares [`Sendable`](https://developer.apple.com/documentation/swift/sendable),
//! after `Hashable` and `Equatable`. The conformance does not depend on the
//! fields, because each type expression that the emitter writes is `Sendable`,
//! including a native tuple and `Void`. A type from an external package is
//! assumed to be `Sendable`.

use super::{
    code,
    naming::{self, builtin},
};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    io::Result,
    sync::Arc,
};

use heck::ToLowerCamelCase as _;

use heck::ToUpperCamelCase as _;

use crate::generation::{CodeGeneratorConfig, Feature};
use crate::{
    Registry,
    generation::{
        Container, Emitter,
        code::{Code, code},
        doc_comment,
        indent::IndentWrite,
        invalid,
        module::Module,
        plugin::{self, EmitContext, EmitterPlugin},
        shape::{Shape, container_doc},
        swift::{
            conformance::{self, Conformance, NOT_HASHABLE},
            generator::SwiftCodeGenerator,
            indirect::Indirection,
        },
    },
    reflection::format::{Doc, Format, Named, Namespace, QualifiedTypeName, VariantFormat},
};

/// Language tag for Swift code generation.
///
/// Carries the module's [`CodeGeneratorConfig`], the plugins that add
/// serialization code, and the sets of type names that conform to `Hashable`
/// and `Equatable` respectively, in the spelling the emitter sees. Both sets
/// are decided by a preprocessing pass over the whole registry when the
/// [`Installer`](crate::generation::swift::Installer) generates the module,
/// and over the module's own registry otherwise. It also carries the members
/// of the module's structs that need a box.
///
/// [`new`](Self::new) starts with no plugins; the installer adds its own with
/// [`with_plugin`](Self::with_plugin).
#[derive(Debug, Clone)]
pub struct Swift {
    /// The code-generator configuration for the current module.
    pub(crate) config: CodeGeneratorConfig,
    /// Qualified names of every type whose conformance was decided; any
    /// other type (one from an external package, or absent from the
    /// registry) is assumed to conform to both protocols.
    pub(crate) decided_types: BTreeSet<QualifiedTypeName>,
    /// Decided types that conform to `Hashable`.
    pub(crate) hashable_types: BTreeSet<QualifiedTypeName>,
    /// Decided types that synthesize or manually implement `Equatable`
    /// conformance.
    pub(crate) equatable_types: BTreeSet<QualifiedTypeName>,
    /// The members of the module's structs that need a box, in registry
    /// spelling.
    pub(crate) indirection: Arc<Indirection>,
    pub(crate) plugins: Vec<Arc<dyn EmitterPlugin<Self>>>,
}

impl Swift {
    /// Create a Swift language tag with computed type sets and an empty plugin
    /// list. Plugins are added with [`with_plugin`](Self::with_plugin), as the
    /// installer does for each plugin it was given.
    ///
    /// The `hashable_types` and `equatable_types` sets are computed from
    /// `registry` via fixed-point analysis and are unrelated to plugin
    /// selection. A type absent from `registry`, or in the namespace of one of
    /// the config's external packages, is assumed to conform to both.
    ///
    /// The members that need a box are also found in `registry`.
    #[must_use]
    pub fn new(config: &CodeGeneratorConfig, registry: &Registry) -> Self {
        Self::decided_by(
            config,
            &Conformance::of(registry, config.external_packages()),
            Arc::new(Indirection::of(registry)),
        )
    }

    /// Create a Swift language tag whose type sets come from `conformance`,
    /// decided over a registry that may be wider than this module's (the
    /// whole one, when the installer generates the module), respelled the way
    /// the generator rewrites this module's type references. `indirection`
    /// gives the members that need a box, found in this module's registry.
    pub(crate) fn decided_by(
        config: &CodeGeneratorConfig,
        conformance: &Conformance,
        indirection: Arc<Indirection>,
    ) -> Self {
        let respell = |set: &BTreeSet<QualifiedTypeName>| -> BTreeSet<QualifiedTypeName> {
            set.iter()
                .map(|name| SwiftCodeGenerator::requalify(config, name))
                .collect()
        };
        Self {
            config: config.clone(),
            decided_types: respell(&conformance.decided),
            hashable_types: respell(&conformance.hashable),
            equatable_types: respell(&conformance.equatable),
            indirection,
            plugins: vec![],
        }
    }

    /// The plugin context of the top-level type `container`. It carries the
    /// members that need a box.
    fn context<'a>(&'a self, container: &'a Container<'a>) -> EmitContext<'a> {
        EmitContext::top_level(container, &self.config).with_indirection(&self.indirection)
    }

    /// Whether the type `name` (in the emitter's spelling) conforms to
    /// `Hashable`.
    fn is_hashable_type(&self, name: &QualifiedTypeName) -> bool {
        !self.decided_types.contains(name) || self.hashable_types.contains(name)
    }

    /// Whether the type `name` (in the emitter's spelling) conforms to
    /// `Equatable`.
    fn is_equatable_type(&self, name: &QualifiedTypeName) -> bool {
        !self.decided_types.contains(name) || self.equatable_types.contains(name)
    }

    /// Access the code-generator configuration.
    #[must_use]
    pub const fn config(&self) -> &CodeGeneratorConfig {
        &self.config
    }

    /// Access the plugin list.
    #[must_use]
    pub fn plugins(&self) -> &[Arc<dyn EmitterPlugin<Self>>] {
        &self.plugins
    }

    /// Add a plugin to this language tag (builder-style).
    ///
    /// The tag always calls `plugin`. It does not read
    /// [`module_of`](EmitterPlugin::module_of).
    #[must_use]
    pub fn with_plugin(mut self, plugin: Arc<dyn EmitterPlugin<Self>>) -> Self {
        self.plugins.push(plugin);
        self
    }

    /// Append clones of `plugins` to this language tag, in order.
    #[must_use]
    pub(crate) fn with_plugins(mut self, plugins: &[Arc<dyn EmitterPlugin<Self>>]) -> Self {
        self.plugins.extend(plugins.iter().cloned());
        self
    }
}

// ---------------------------------------------------------------------------
// Equatable helpers
// ---------------------------------------------------------------------------

fn is_equatable_auto(format: &Format, lang: &Swift) -> bool {
    conformance::is_equatable_auto(format, &|name| lang.is_equatable_type(name))
}

// ---------------------------------------------------------------------------
// Module emitter
// ---------------------------------------------------------------------------

/// Write the module header — the `import` lines for external namespaces and
/// for every plugin, merged with `extra_imports` (bare Swift module names).
///
/// Shared by [`Module`]'s emitter and by the generator when it renders a
/// plugin's companion file, which needs the same header but none of the module
/// helpers (they are declared once, in the module file).
///
/// # Errors
///
/// Returns an error if writing to `w` fails.
pub(crate) fn write_module_header<W: IndentWrite>(
    w: &mut W,
    config: &CodeGeneratorConfig,
    lang: &Swift,
    extra_imports: &[String],
) -> Result<()> {
    let mut imports = base_imports(config);

    // Plugin imports (e.g. `import Serde`).
    for plugin in lang.plugins() {
        imports.extend(plugin.imports(config));
    }

    imports.extend(extra_imports.iter().cloned());

    imports.sort();
    imports.dedup();
    for import in &imports {
        writeln!(w, "import {import}")?;
    }

    Ok(())
}

/// The modules a module imports whatever its plugins: each external namespace,
/// and `Foundation` for `UUID` (#191).
pub(crate) fn base_imports(config: &CodeGeneratorConfig) -> Vec<String> {
    let mut imports: Vec<String> = config
        .external_definitions()
        .keys()
        .map(|ns| ns.to_upper_camel_case())
        .collect();
    if config.has_feature(Feature::Uuid) {
        imports.push("Foundation".to_string());
    }
    imports
}

impl Emitter<Swift> for Module {
    fn write<W: IndentWrite>(&self, w: &mut W, lang: &Swift) -> Result<()> {
        write_module_header(w, self.config(), lang, &[])?;

        // Plugin module helpers (feature snippets).
        for plugin in lang.plugins() {
            plugin.module_helpers(w, self.config())?;
        }

        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Container emitter
// ---------------------------------------------------------------------------

impl Emitter<Swift> for Container<'_> {
    fn write<W: IndentWrite>(&self, w: &mut W, lang: &Swift) -> Result<()> {
        let Container { format, .. } = self;
        let doc = container_doc(format);
        let declaration = match Shape::of_container(format) {
            Shape::Enum(variants) => enum_(self, variants, doc, lang)?,
            shape => struct_(self, &shape.members(), doc, lang)?,
        };
        declaration.write(w)?;

        // Plugin after-type hook — fires once per top-level type, after its
        // closing brace. Never called for individual enum cases.
        let ctx = lang.context(self);
        for plugin in lang.plugins() {
            plugin.after_type(w, &ctx)?;
        }

        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Public helpers for plugin authors
// ---------------------------------------------------------------------------

/// Render `format` as the Swift type expression the emitter would use for a
/// property of that type — for example `Int32`, `[String]`, `Foo?`,
/// `[String: Bar]`, or `Other.Child` for a type in another namespace.
///
/// The type names in `format` must be in the emitter's spelling: a format
/// from [`EmitContext`] already is, and a name a plugin knows from elsewhere
/// goes through [`requalify`] first.
///
/// `config` supplies the current module name, which decides whether a
/// namespaced type is qualified.
///
/// # Panics
///
/// Panics if `format` is one Swift cannot express: a `Set` whose element type,
/// or a `Map` whose key type, does not conform to `Hashable`, such as a native
/// tuple or `()`. The installer and the generator reject the same formats with
/// an error, so such a registry never reaches code generation.
#[must_use]
pub fn render_type(format: &Format, config: &CodeGeneratorConfig) -> String {
    // Only the generator decides which types conform to `Hashable`, so each
    // named type counts as one that does.
    type_text(format, config, &|_| true).expect("Swift type expression is not renderable")
}

/// As [`render_type`], but an error if `format` needs a type to be `Hashable`
/// and `lang` knows that it is not.
///
/// # Errors
///
/// Returns an error if Swift cannot express `format`.
fn type_expression(format: &Format, lang: &Swift) -> Result<String> {
    type_text(format, &lang.config, &|name| lang.is_hashable_type(name))
}

/// The text that [`write_type`] writes.
fn type_text(
    format: &Format,
    config: &CodeGeneratorConfig,
    is_hashable_type: conformance::Conforms,
) -> Result<String> {
    let mut buf = Vec::new();
    {
        let mut w = crate::generation::indent::IndentedWriter::new(
            &mut buf,
            crate::generation::indent::IndentConfig::Space(0),
        );
        write_type(&mut w, format, config, is_hashable_type)?;
    }
    Ok(String::from_utf8(buf).expect("type expression should be valid UTF-8"))
}

/// The spelling the emitter gives a reference to `name`, a type name in
/// registry spelling, from the module `config` describes.
///
/// Before emitting a module the generator rewrites every type reference in its
/// registry with this rule: a ROOT type seen from a namespaced module is
/// qualified with the root package, whose target it lives in (`Root/Event` →
/// `Named("SharedTypes")/Event`, rendered `SharedTypes.Event`, inside `kv`
/// under root package `SharedTypes`). Only when the config knows the root
/// package ([`CodeGeneratorConfig::parent`], which the installer sets);
/// otherwise, and in the root module itself, and for every namespaced type,
/// the name is unchanged — [`render_type`] decides how a namespaced type is
/// written (bare in its own module, `Other.Child` elsewhere).
///
/// # Registry spelling and emitter spelling
///
/// The formats a plugin receives through [`EmitContext`] are already
/// requalified. A name a plugin knows from elsewhere is in registry spelling —
/// the key of the [`container`](EmitContext::container) being emitted, a name
/// the plugin built itself, or a type name inside a format from
/// [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of) —
/// and must go through `requalify` (a whole format through
/// [`requalify_format`]) before it is passed to [`render_type`],
/// [`write_serialize_value`](crate::generation::bincode::swift::write_serialize_value),
/// [`CodeGeneratorConfig::is_enum`] /
/// [`is_unit_enum`](CodeGeneratorConfig::is_unit_enum), or any other function
/// that expects the emitter's spelling. Without it, a ROOT type named from a
/// namespaced module is written bare, and a same-named type of the module's
/// own captures it.
///
/// To requalify every type name inside a format, use [`requalify_format`].
///
/// Unlike the other languages' `requalify`, Swift's happens to be idempotent
/// (it only ever produces a namespaced name, which it leaves alone), but it is
/// still meant to be applied once, to a registry-spelled name.
#[must_use]
pub fn requalify(config: &CodeGeneratorConfig, name: &QualifiedTypeName) -> QualifiedTypeName {
    super::generator::SwiftCodeGenerator::requalify(config, name)
}

/// Requalifies every type name in `format` with [`requalify`], as the
/// generator does to each container of the module before emitting it.
///
/// Apply it exactly once, to a format in registry spelling such as one from
/// [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of).
/// The formats in [`EmitContext`] are already requalified; requalifying one
/// again happens to change nothing in Swift, but does in the other languages.
///
/// ```
/// use facet_generate::{
///     generation::{CodeGeneratorConfig, swift},
///     reflection::format::{Format, QualifiedTypeName},
/// };
///
/// let config = CodeGeneratorConfig::new("kv".to_string()).with_root_package("SharedTypes");
///
/// let event = QualifiedTypeName::root("Event".to_string());
/// let mut format = Format::Option(Box::new(Format::TypeName(event)));
/// swift::requalify_format(&config, &mut format);
///
/// assert_eq!(swift::render_type(&format, &config), "SharedTypes.Event?");
/// ```
pub fn requalify_format(config: &CodeGeneratorConfig, format: &mut Format) {
    super::generator::SwiftCodeGenerator::requalify_type_names(config, format);
}

impl crate::generation::plugin::Requalify for Swift {
    fn requalify(config: &CodeGeneratorConfig, name: &QualifiedTypeName) -> QualifiedTypeName {
        requalify(config, name)
    }

    fn requalify_format(config: &CodeGeneratorConfig, format: &mut Format) {
        requalify_format(config, format);
    }
}

/// The Swift `case` name the emitter gives to an enum variant.
///
/// Variant names are lower-camel-cased (`NotFound` → `notFound`) and Swift
/// keywords are escaped with backticks (`Default` → `` `default` ``),
/// matching the emitter.
#[must_use]
pub fn case_name(variant_name: &str) -> String {
    super::naming::case_identifier(variant_name)
}

/// The format that the Swift case of a variant declares. A tuple or struct
/// variant with no members is a case without associated values, as a unit
/// variant is, because Swift rejects a case with an empty list of associated
/// values.
pub(crate) fn case_format(format: &VariantFormat) -> &VariantFormat {
    if Shape::of_variant(format).is_empty() {
        &VariantFormat::Unit
    } else {
        format
    }
}

/// The Swift property name the emitter gives to a struct field, a
/// struct-variant field, or a tuple/newtype member.
///
/// Field names are lower-camel-cased (`not_found` → `notFound`) and Swift
/// keywords are escaped with backticks (`default` → `` `default` ``).
///
/// Plugins that emit a property access, a parameter label, or a binding
/// derived from a field name should route it through this so the result
/// matches the emitter.
#[must_use]
pub fn field_name(name: &str) -> String {
    super::naming::field_identifier(name)
}

/// Escapes an identifier when it is a Swift keyword, by wrapping it in
/// backticks.
///
/// Backticks are pure quoting: the identifier's spelling is unchanged, so an
/// escaped name is interchangeable with the bare one everywhere except the
/// source text. Already-escaped identifiers are returned unchanged.
#[must_use]
pub fn escape_identifier(identifier: &str) -> Cow<'_, str> {
    super::naming::RULES.escape(identifier)
}

// ---------------------------------------------------------------------------
// Format emitter
// ---------------------------------------------------------------------------

/// Renders a type reference for display: same-module and root-namespace types
/// emit a bare name, while external namespaces are prefixed with the namespace
/// in `UpperCamelCase` (e.g. `Other.Child`).
fn render_type_name(qtn: &QualifiedTypeName, config: &CodeGeneratorConfig) -> String {
    match &qtn.namespace {
        Namespace::Root => qtn.name.clone(),
        Namespace::Named(ns) if ns == config.module_name() => qtn.name.clone(),
        Namespace::Named(ns) => format!("{}.{}", heck::AsUpperCamelCase(ns), qtn.name),
    }
}

impl Emitter<Swift> for Format {
    fn write<W: IndentWrite>(&self, w: &mut W, lang: &Swift) -> Result<()> {
        write_type(w, self, &lang.config, &|name| lang.is_hashable_type(name))
    }
}

/// Writes `format` as a Swift type expression. The [`Emitter`] of a [`Format`]
/// and [`render_type`] both use it.
///
/// `is_hashable_type` says whether a type, in the emitter's spelling, conforms
/// to `Hashable`. A `Set` element or a `Map` key that does not is an error.
fn write_type<W: IndentWrite>(
    w: &mut W,
    format: &Format,
    config: &CodeGeneratorConfig,
    is_hashable_type: conformance::Conforms,
) -> Result<()> {
    match format {
        Format::TypeName(qualified_type_name) => {
            write!(w, "{}", render_type_name(qualified_type_name, config))
        }
        Format::Unit => write!(w, "{}", builtin("Void", config)),
        Format::Bool => write!(w, "{}", builtin("Bool", config)),
        Format::I8 => write!(w, "{}", builtin("Int8", config)),
        Format::I16 => write!(w, "{}", builtin("Int16", config)),
        Format::I32 => write!(w, "{}", builtin("Int32", config)),
        Format::I64 => write!(w, "{}", builtin("Int64", config)),
        Format::I128 => write!(w, "{}", builtin("Int128", config)),
        Format::U8 => write!(w, "{}", builtin("UInt8", config)),
        Format::U16 => write!(w, "{}", builtin("UInt16", config)),
        Format::U32 => write!(w, "{}", builtin("UInt32", config)),
        Format::U64 => write!(w, "{}", builtin("UInt64", config)),
        Format::U128 => write!(w, "{}", builtin("UInt128", config)),
        Format::F32 => write!(w, "{}", builtin("Float", config)),
        Format::F64 => write!(w, "{}", builtin("Double", config)),
        Format::Char => write!(w, "{}", builtin("Character", config)),
        Format::Str => write!(w, "{}", builtin("String", config)),
        Format::Bytes => write!(w, "[{}]", builtin("UInt8", config)),
        Format::Uuid => write!(w, "{}", builtin("UUID", config)),

        Format::Option(format) => {
            write_type(w, format, config, is_hashable_type)?;
            write!(w, "?")
        }
        Format::Seq(format)
        | Format::TupleArray {
            content: format,
            size: _,
        } => {
            write!(w, "[")?;
            write_type(w, format, config, is_hashable_type)?;
            write!(w, "]")
        }
        Format::Set(format) => {
            if !conformance::is_hashable(format, is_hashable_type) {
                return Err(invalid(format!(
                    "Set element type is not Hashable in Swift; {NOT_HASHABLE}"
                )));
            }
            write!(w, "{}<", builtin("Set", config))?;
            write_type(w, format, config, is_hashable_type)?;
            write!(w, ">")
        }
        Format::Map { key, value } => {
            if !conformance::is_hashable(key, is_hashable_type) {
                return Err(invalid(format!(
                    "Map key type is not Hashable in Swift; {NOT_HASHABLE}"
                )));
            }
            // Swift requires K: Hashable for [K: V] to compile, but V need not be Hashable.
            // If the containing type requires Hashable, that is gated by the all_hashable check.
            write!(w, "[")?;
            write_type(w, key, config, is_hashable_type)?;
            write!(w, ": ")?;
            write_type(w, value, config, is_hashable_type)?;
            write!(w, "]")
        }
        Format::Tuple(formats) => {
            let len = formats.len();
            if len == 1 {
                write_type(w, &formats[0], config, is_hashable_type)
            } else {
                write!(w, "(")?;
                for (i, format) in formats.iter().enumerate() {
                    if i > 0 {
                        write!(w, ", ")?;
                    }
                    write_type(w, format, config, is_hashable_type)?;
                }
                write!(w, ")")
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Fields and variants
// ---------------------------------------------------------------------------

/// A `public var` property declaration.
fn property(field: &Named<Format>, lang: &Swift) -> Result<Code> {
    let doc = code::doc(field.doc.comments());
    let name = code::field_name(&field.name);
    let ty = Code::raw(type_expression(&field.value, lang)?);

    Ok(code! {
        $doc
        public var $name: $ty
    })
}

/// A `public var` property whose value is in a box on the heap, which gives a
/// recursive struct a finite size. The property is computed. It reads and
/// writes a private property, whose type is a private `indirect enum`.
///
/// The enum conforms to `Hashable` and `Equatable` only if its value does.
fn boxed_property(field: &Named<Format>, lang: &Swift) -> Result<Code> {
    let doc = code::doc(field.doc.comments());
    let name = code::field_name(&field.name);
    let ty = Code::raw(type_expression(&field.value, lang)?);
    let storage = Code::raw(naming::storage_identifier(&field.name));
    let box_type = Code::raw(naming::box_identifier(&field.name, &lang.config));

    let mut implements = vec![];
    if conformance::is_hashable(&field.value, &|name| lang.is_hashable_type(name)) {
        implements.push(builtin("Hashable", &lang.config));
    }
    if is_equatable_auto(&field.value, lang) {
        implements.push(builtin("Equatable", &lang.config));
    }
    implements.push(builtin("Sendable", &lang.config));
    let conformances = conformance_list(implements);

    Ok(code! {
        $doc
        public var $name: $ty {
            get { switch $storage { case .value(let value): return value } }
            set { $storage = .value(newValue) }
        }
        private var $storage: $box_type
        private indirect enum $box_type$conformances {
            case value($ty)
        }
    })
}

/// The statement of an initializer that gives the member `member` its first
/// value, `value`.
///
/// If the member is in a box (`is_boxed`), the statement sets its storage. An
/// initializer can't set a computed property before all the storage has a
/// value.
pub(crate) fn initialize(member: &str, is_boxed: bool, value: &Code) -> Code {
    if is_boxed {
        let storage = Code::raw(naming::storage_identifier(member));
        code! { self.$storage = .value($value) }
    } else {
        let name = code::field_name(member);
        code! { self.$name = $value }
    }
}

/// The `name: Type` of each field, for the parameters of an initializer or the
/// associated values of a case.
fn parameters(fields: &[Named<Format>], lang: &Swift) -> Result<Vec<Code>> {
    fields
        .iter()
        .map(|field| {
            let name = code::field_name(&field.name);
            let ty = Code::raw(type_expression(&field.value, lang)?);
            Ok(code! { $name: $ty })
        })
        .collect()
}

/// The `case` declaration of a variant. The docs of a struct variant's fields
/// go in a `- Parameters:` list.
fn enum_case(variant: &Named<VariantFormat>, lang: &Swift) -> Result<Code> {
    let doc = code::doc(variant.doc.comments());
    let parameter_docs = parameter_docs(variant)?;
    let name = code::case_name(&variant.name);
    let values = match &variant.value {
        VariantFormat::Unit => vec![],
        VariantFormat::NewType(format) => vec![Code::raw(type_expression(format, lang)?)],
        VariantFormat::Tuple(formats) => formats
            .iter()
            .map(|format| type_expression(format, lang).map(Code::raw))
            .collect::<Result<_>>()?,
        VariantFormat::Struct(fields) => parameters(fields, lang)?,
    };
    // Swift rejects a case with an empty list of associated values.
    let values = code! { $(values ", ") }.with_prefix("(").with_suffix(")");

    Ok(code! {
        $doc
        $parameter_docs
        case $name$values
    })
}

/// The `- Parameters:` list of a struct variant, or an empty value for another
/// variant or if no field has a doc.
fn parameter_docs(variant: &Named<VariantFormat>) -> Result<Code> {
    let VariantFormat::Struct(fields) = &variant.value else {
        return Ok(Code::default());
    };
    let names: Vec<String> = fields
        .iter()
        .map(|field| field.name.to_lower_camel_case())
        .collect();
    let params: Vec<(&str, &[String])> = names
        .iter()
        .zip(fields)
        .map(|(name, field)| (name.as_str(), field.doc.comments()))
        .collect();
    let separate = !doc_comment::is_blank(variant.doc.comments());

    Code::from_writer(|w| super::doc::write_parameters(w, &params, separate))
}

// ---------------------------------------------------------------------------
// Doc emitter
// ---------------------------------------------------------------------------

impl Emitter<Swift> for Doc {
    fn write<W: IndentWrite>(&self, w: &mut W, _lang: &Swift) -> Result<()> {
        super::doc::write_doc(w, self.comments())
    }
}

// ---------------------------------------------------------------------------
// struct_ — emits a public struct
// ---------------------------------------------------------------------------

/// Emit a `public struct` with optional `Hashable` / `Equatable` conformance,
/// `Sendable` conformance, a memberwise initializer, and (via plugins)
/// `serialize` / `deserialize` methods.
fn struct_(
    container: &Container<'_>,
    fields: &[Named<Format>],
    doc: &Doc,
    lang: &Swift,
) -> Result<Code> {
    let all_hashable = conformance::fields_are_hashable(fields.iter().map(|f| &f.value), &|name| {
        lang.is_hashable_type(name)
    });
    let all_equatable_auto = fields.iter().all(|f| is_equatable_auto(&f.value, lang));
    let all_can_eq = conformance::fields_are_equatable(fields.iter().map(|f| &f.value), &|name| {
        lang.is_equatable_type(name)
    });

    let mut implements = vec![];

    if all_hashable {
        implements.push(builtin("Hashable", &lang.config));
    }
    if all_equatable_auto || all_can_eq {
        implements.push(builtin("Equatable", &lang.config));
    }
    implements.push(builtin("Sendable", &lang.config));
    let ctx = lang.context(container);
    let implements = with_plugin_conformances(implements, &ctx, lang);

    let doc = code::doc(doc.comments());
    let name = code::type_name(&container.name.name);
    let conformances = conformance_list(implements);
    let properties = fields
        .iter()
        .map(|field| {
            if ctx.is_indirect(&field.name) {
                boxed_property(field, lang)
            } else {
                property(field, lang)
            }
        })
        .collect::<Result<Vec<_>>>()?;
    let parameters = parameters(fields, lang)?;
    let assignments: Vec<Code> = fields
        .iter()
        .map(|field| {
            let name = code::field_name(&field.name);
            initialize(&field.name, ctx.is_indirect(&field.name), &name)
        })
        .collect();
    let body = plugin::hook_output(lang.plugins(), |plugin, w| plugin.type_body(w, &ctx))?;
    // A manual `==`, for when Swift can't synthesize one (because one or more
    // fields are native tuples) but each field can still be compared with
    // Swift's built-in tuple `==` operator.
    let equality =
        (!all_hashable && !all_equatable_auto && all_can_eq).then(|| struct_eq(&name, fields));

    Ok(code! {
        $doc
        public struct $name$conformances {
            $properties

            public init($(parameters ", ")) {
                $assignments
            }
            $body

            $equality
        }
    })
}

/// The `==` of a struct, which compares each field. Each `&&` line is one level
/// in from `return`.
fn struct_eq(name: &Code, fields: &[Named<Format>]) -> Code {
    let mut comparisons = fields.iter().map(|field| {
        let name = code::field_name(&field.name);
        code! { lhs.$name == rhs.$name }
    });
    let first = comparisons.next().unwrap_or_else(|| code! { true });
    let others: Vec<Code> = comparisons.map(|c| c.with_prefix("&& ")).collect();

    code! {
        public static func == (lhs: $name, rhs: $name) -> Bool {
            return $first
                $others
        }
    }
}

// ---------------------------------------------------------------------------
// enum_ — emits an indirect public enum
// ---------------------------------------------------------------------------

/// Emit an `indirect public enum` with optional `Hashable` / `Equatable`
/// conformance, `Sendable` conformance, case declarations, and (via plugins)
/// `serialize` / `deserialize` methods.
fn enum_(
    container: &Container<'_>,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    doc: &Doc,
    lang: &Swift,
) -> Result<Code> {
    let hashable = |name: &QualifiedTypeName| lang.is_hashable_type(name);
    let equatable = |name: &QualifiedTypeName| lang.is_equatable_type(name);
    let all_hashable =
        conformance::variants_are_hashable(variants.values().map(|v| &v.value), &hashable);
    let all_equatable_auto = variants
        .values()
        .all(|v| conformance::variant_is_equatable_auto(&v.value, &equatable));
    let all_can_eq =
        conformance::variants_are_equatable(variants.values().map(|v| &v.value), &equatable);

    let mut implements = vec![];

    if all_hashable {
        implements.push(builtin("Hashable", &lang.config));
    }
    if all_equatable_auto || all_can_eq {
        implements.push(builtin("Equatable", &lang.config));
    }
    implements.push(builtin("Sendable", &lang.config));
    let ctx = lang.context(container);
    let implements = with_plugin_conformances(implements, &ctx, lang);

    let doc = code::doc(doc.comments());
    let name = code::type_name(&container.name.name);
    let conformances = conformance_list(implements);
    let cases = variants
        .values()
        .map(|variant| enum_case(variant, lang))
        .collect::<Result<Vec<_>>>()?;
    let body = plugin::hook_output(lang.plugins(), |plugin, w| plugin.type_body(w, &ctx))?;
    // A manual `==`, for when Swift can't synthesize one.
    let equality =
        (!all_hashable && !all_equatable_auto && all_can_eq).then(|| enum_eq(&name, variants));

    Ok(code! {
        $doc
        indirect public enum $name$conformances {
            $cases
            $body

            $equality
        }
    })
}

/// The `==` of an enum, which compares the associated values of equal cases.
fn enum_eq(name: &Code, variants: &BTreeMap<u32, Named<VariantFormat>>) -> Code {
    let cases: Vec<Code> = variants
        .values()
        .map(|variant| {
            let name = code::case_name(&variant.name);
            match case_format(&variant.value) {
                VariantFormat::Unit => code! {
                    case (.$name, .$name): return true
                },
                VariantFormat::NewType(_) => code! {
                    case (.$name(let l), .$name(let r)): return l == r
                },
                VariantFormat::Tuple(formats) => {
                    members_eq(&name, &vec![Code::default(); formats.len()])
                }
                VariantFormat::Struct(fields) => {
                    let labels: Vec<Code> = fields
                        .iter()
                        .map(|field| code::field_name(&field.name).with_suffix(": "))
                        .collect();
                    members_eq(&name, &labels)
                }
            }
        })
        .collect();

    code! {
        public static func == (lhs: $name, rhs: $name) -> Bool {
            switch (lhs, rhs) {
            $cases
            default: return false
            }
        }
    }
}

/// The arm of [`enum_eq`] for a case with one associated value for each of
/// `labels`. A label is empty, or it ends with `: `.
fn members_eq(name: &Code, labels: &[Code]) -> Code {
    let (mut left, mut right, mut comparisons) = (vec![], vec![], vec![]);
    for (i, label) in labels.iter().enumerate() {
        left.push(code! { $(label)let l$i });
        right.push(code! { $(label)let r$i });
        comparisons.push(code! { l$i == r$i });
    }

    code! {
        case (.$name($(left ", ")), .$name($(right ", "))): return $(comparisons " && ")
    }
}

// ---------------------------------------------------------------------------
// Utility
// ---------------------------------------------------------------------------

/// `implements` followed by every plugin's
/// [`type_conformances`](EmitterPlugin::type_conformances), without repeats.
fn with_plugin_conformances<'a>(
    implements: Vec<Cow<'a, str>>,
    ctx: &EmitContext,
    lang: &Swift,
) -> Vec<Cow<'a, str>> {
    let mut implements = implements;
    for plugin in lang.plugins() {
        for conformance in plugin.type_conformances(ctx) {
            if !implements.iter().any(|c| *c == conformance) {
                implements.push(Cow::Owned(conformance));
            }
        }
    }
    implements
}

/// The `: A, B` after the name of a type, or an empty value if there are no
/// conformances.
fn conformance_list(implements: Vec<Cow<'_, str>>) -> Code {
    let implements: Vec<Code> = implements.into_iter().map(Code::raw).collect();
    code! { $(implements ", ") }.with_prefix(": ")
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_bincode;
#[cfg(test)]
mod tests_hooks;
#[cfg(test)]
mod tests_json;
