//! AST-to-Kotlin source rendering.
//!
//! This module implements [`Emitter<Kotlin>`](super::super::Emitter) for each
//! node type in the format AST, turning abstract type descriptions into
//! idiomatic Kotlin code.
//!
//! # Emitter implementations
//!
//! | AST node | Kotlin output |
//! |---|---|
//! | [`Module`] | `package` declaration, `import` statements |
//! | [`Container`] | `data class`, `data object`, `sealed interface`, or `enum class` |
//! | [`Named<Format>`](Named) | A single `val` property declaration |
//! | [`Format`] | An inline type expression (`Int`, `List<String>`, `Pair<A, B>`, …) |
//! | [`Doc`] | `KDoc` `/** ... */` comments, made by [`code::doc`] |
//! | `(Named<VariantFormat>, VariantContext)` | An enum/sealed-interface variant |
//!
//! # Kotlin type mapping
//!
//! The [`Format`] emitter maps Rust/reflection types to Kotlin equivalents —
//! for example `I32` → `Int`, `Seq(T)` → `List<T>`, `Option(T)` → `T?`,
//! tuples of size 2/3 → `Pair`/`Triple`, and tuples of 4 to
//! [`MAX_TUPLE_LEN`] elements to the serde runtime's `Tuple4<…>` to
//! `Tuple12<…>`.
//!
//! # Plugin-dependent output
//!
//! The [`Kotlin`] language tag carries a list of [`EmitterPlugin`]s. All
//! encoding-specific behaviour is delegated to those plugins — the emitter
//! itself contains no encoding checks. For example:
//!
//! - `JsonPlugin` supplies `@Serializable` type annotations, `@SerialName`
//!   annotations on properties (through
//!   [`EmitterPlugin::field_annotations`]) and on all-unit enum class
//!   variants, and a nested `JsonSerializer` for the types whose JSON the
//!   compiler plugin would not write the way Rust does.
//! - `BincodePlugin` supplies `serialize` / `deserialize` methods and
//!   convenience `bincodeSerialize` / `bincodeDeserialize` wrappers.
//! - With no plugins, only plain type declarations are emitted.
//!
//! # Items of the plugins
//!
//! The functions that the bincode code calls (`List<T>.serialize`,
//! `Set<T>.serialize`, and so on) and the `buildList` polyfill for Kotlin < 1.6.0
//! are items of `BincodePlugin` (`generation/bincode/kotlin.rs`). The
//! `KSerializer`s for `Bytes`, `UUID` and `BigInteger` are items of `JsonPlugin`
//! (`generation/json/kotlin.rs`). The plugins return them from
//! [`EmitterPlugin::module_items`], and the generator writes them at the end of
//! the module.

use std::{collections::BTreeMap, io::Result, string::ToString, sync::Arc};

use super::{
    code,
    naming::{self, builtin},
};
use crate::{
    Registry,
    generation::{
        CodeGeneratorConfig, Container, Emitter, Feature,
        code::{Code, code},
        indent::IndentWrite,
        module::Module,
        plugin::{self, EmitContext, EmitterPlugin, VariantInfo, collect_code},
        plugin_items::{LanguageTag, PluginItem},
        shape::{Shape, container_doc},
    },
    reflection::format::{Doc, Format, Named, QualifiedTypeName, VariantFormat},
};

/// Language tag for Kotlin code generation.
///
/// Passed as the `L` parameter to every [`Emitter<L>`](super::super::Emitter)
/// call. Carries a plugin list that controls all encoding-specific behaviour.
#[derive(Debug, Clone)]
pub struct Kotlin {
    pub(crate) config: CodeGeneratorConfig,
    pub(crate) plugins: Vec<Arc<dyn EmitterPlugin<Self>>>,
    /// The items that the plugins add to the module.
    items: Arc<[PluginItem]>,
}

impl Kotlin {
    /// Create a Kotlin language tag with no default plugins.
    ///
    /// Use [`with_plugin`](Self::with_plugin) to attach plugins.
    #[must_use]
    pub fn new(config: &CodeGeneratorConfig, _registry: &Registry) -> Self {
        Self {
            config: config.clone(),
            plugins: vec![],
            items: Arc::default(),
        }
    }

    /// Access the generator config.
    #[must_use]
    pub const fn config(&self) -> &CodeGeneratorConfig {
        &self.config
    }

    /// Add a plugin to this language tag, returning the modified tag.
    ///
    /// Plugins are invoked in the order they are added.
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

    /// Sets the items that the plugins add to the module. The module header
    /// leaves out an import that would hide one of them.
    #[must_use]
    pub(crate) fn with_items(mut self, items: &Arc<[PluginItem]>) -> Self {
        self.items = Arc::clone(items);
        self
    }

    /// Access the plugin list.
    #[must_use]
    pub fn plugins(&self) -> &[Arc<dyn EmitterPlugin<Self>>] {
        &self.plugins
    }
}

impl LanguageTag for Kotlin {
    fn plugins(&self) -> &[Arc<dyn EmitterPlugin<Self>>] {
        &self.plugins
    }

    fn context<'a>(&'a self, container: &'a Container<'a>) -> EmitContext<'a> {
        EmitContext::top_level(container, &self.config)
    }
}

/// Write the module header — the `package` declaration and the sorted,
/// deduplicated `import` lines (feature-driven, plugin-provided, and the
/// caller's `extra_imports`, each a whole `import …` line), less any that
/// would hide an item of a plugin (see
/// [`is_hidden_by_import`](PluginItem::is_hidden_by_import)).
///
/// Both the emitter of [`Module`] and the generator, for the file of an item, use
/// it.
///
/// # Errors
///
/// Returns an error if writing to `w` fails.
pub(crate) fn write_module_header<W: IndentWrite>(
    w: &mut W,
    config: &CodeGeneratorConfig,
    lang: &Kotlin,
    extra_imports: &[String],
) -> Result<()> {
    let module_name = config.module_name();

    writeln!(w, "package {module_name}")?;
    writeln!(w)?;

    // --- Imports ---
    // Language-level imports that are NOT driven by plugins stay here.
    // Bincode imports are now provided by BincodePlugin::imports().
    let mut imports: Vec<String> = vec![];

    // `import java.math.BigInteger` is needed regardless of plugins, including
    // when no plugin runs. Plugin-specific BigInt imports (JSON KSerializer,
    // Bincode Int128) are added by their respective plugins.
    if config.has_feature(Feature::BigInt) {
        imports.push("import java.math.BigInteger".to_string());
    }

    // The emitter, not a plugin, imports `UUID`, so that it's in scope with
    // no plugin (#191). JSON's `UUID` alias drops it below.
    if config.has_feature(Feature::Uuid) {
        imports.push("import java.util.UUID".to_string());
    }

    // --- Plugin imports ---
    for plugin in lang.plugins() {
        imports.extend(plugin.imports(config));
    }

    // Compare imports without a `;` or a `//` comment, so that
    // `import a.B;` and `import a.B` are one import.
    for import in &mut imports {
        *import = normalize_import(import);
    }
    let extra_imports: Vec<String> = extra_imports.iter().map(|i| normalize_import(i)).collect();

    // Kotlin rejects two imports of classes with the same name (#135), so an
    // extra import of a class replaces a module import of that name. Two
    // imported functions with one name are valid overloads, and a `*` import
    // brings in no name, so these stay.
    //
    // An import line does not show if it names a class or a function. This
    // code takes a name that starts with an upper-case letter as a class.
    // Both imports have the same name, so both names start with the same
    // letter, and a check of the module import adds nothing. So an
    // upper-case function, such as Compose's `androidx.compose.material.Text`,
    // also replaces a module import of a class `Text`. To keep the module
    // import, import the function with an alias (`import … as MaterialText`).
    let extra_classes: Vec<&str> = extra_imports
        .iter()
        .map(|import| imported_name(import))
        .filter(|name| name.starts_with(char::is_uppercase))
        .collect();
    imports.retain(|import| !extra_classes.contains(&imported_name(import)));
    imports.extend(extra_imports.iter().cloned());

    // An import outranks a declaration in the same package, so drop any
    // import of a name a plugin declares, such as JSON's `UUID` and `Bytes`
    // aliases. Bincode then uses those aliases, which are the same types (#204).
    imports.retain(|import| {
        !lang
            .items
            .iter()
            .any(|item| item.is_hidden_by_import() && imported_name(import) == item.name())
    });

    imports.sort_unstable();
    imports.dedup();
    if !imports.is_empty() {
        for import in imports {
            writeln!(w, "{import}")?;
        }
        writeln!(w)?;
    }

    Ok(())
}

/// An `import …` line without a `//` comment, a trailing `;` or the
/// whitespace around them.
fn normalize_import(line: &str) -> String {
    let code = line.split_once("//").map_or(line, |(code, _)| code);
    code.trim().trim_end_matches(';').trim_end().to_string()
}

/// The name an `import …` line brings into scope: its alias, or the last
/// segment of its path.
fn imported_name(import: &str) -> &str {
    let import = import.trim_start_matches("import ").trim();
    match import.split_once(" as ") {
        Some((_, alias)) => alias.trim(),
        None => import.rsplit('.').next().unwrap_or(import),
    }
}

impl Emitter<Kotlin> for Module {
    fn write<W: IndentWrite>(&self, w: &mut W, lang: &Kotlin) -> Result<()> {
        write_module_header(w, self.config(), lang, &[])
    }
}

impl Emitter<Kotlin> for Container<'_> {
    fn write<W: IndentWrite>(&self, w: &mut W, lang: &Kotlin) -> Result<()> {
        let Container {
            name: QualifiedTypeName { namespace: _, name },
            format,
            ..
        } = self;
        let name = &code::type_name(name);
        let shape = Shape::of_container(format);
        let doc = container_doc(format);
        let declaration = match shape {
            Shape::Enum(variants) if shape.all_unit() => {
                enum_class(name, variants, doc, lang, self)?
            }
            Shape::Enum(variants) => sealed_interface(name, variants, doc, lang, self)?,
            _ if shape.is_empty() => data_object(name, Site::TopLevel(self), doc, lang)?,
            _ => data_class(name, Site::TopLevel(self), &shape.members(), doc, lang)?,
        };
        declaration.write(w)
    }
}

impl Emitter<Kotlin> for Named<Format> {
    fn write<W: IndentWrite>(&self, w: &mut W, lang: &Kotlin) -> Result<()> {
        property(self, &[], lang).write(w)
    }
}

/// A `val` property declaration, preceded on its line by `annotations`.
fn property(field: &Named<Format>, annotations: &[Code], lang: &Kotlin) -> Code {
    let doc = code::doc(field.doc.comments());
    let annotations = inline_annotations(annotations);
    let name = code::field_name(&field.name);
    let ty = code::render_type(&field.value, &lang.config);
    // Only a top-level `Option` has a default.
    let default = matches!(field.value, Format::Option(_)).then(|| Code::raw(" = null"));

    code! {
        $doc
        $(annotations)val $name: $ty$default,
    }
}

impl Emitter<Kotlin> for Doc {
    fn write<W: IndentWrite>(&self, w: &mut W, _lang: &Kotlin) -> Result<()> {
        super::doc::write_doc(w, self.comments())
    }
}

/// Tells a variant emitter whether it is being written inside a
/// `sealed interface` or an `enum class`, since the Kotlin syntax differs.
#[derive(Clone)]
pub enum VariantContext<'a> {
    /// Variant inside a `sealed interface` (at least one variant has data) —
    /// carries the enum's container and the variant's zero-based position
    /// (used as the bincode discriminant).
    SealedInterface {
        container: &'a Container<'a>,
        index: usize,
    },
    /// Variant inside an `enum class` (all-unit variants only) — carries the
    /// enum's container and the variant's position among the variants that
    /// are not skipped.
    EnumClass {
        container: &'a Container<'a>,
        position: usize,
    },
}

impl Emitter<Kotlin> for (&Named<VariantFormat>, &VariantContext<'_>) {
    fn write<W: IndentWrite>(&self, w: &mut W, lang: &Kotlin) -> Result<()> {
        let (variant, context) = *self;
        match *context {
            // The caller ends the line, with a `,` or a `;`.
            VariantContext::EnumClass {
                container,
                position,
            } => {
                let constant = enum_constant(variant, container, position, lang);
                write!(w, "{}", constant.as_str())
            }
            VariantContext::SealedInterface { container, index } => {
                sealed_variant(variant, container, index, lang)?.write(w)
            }
        }
    }
}

/// A constant of an `enum class`, without the `,` or `;` that ends it.
fn enum_constant(
    variant: &Named<VariantFormat>,
    container: &Container,
    position: usize,
    lang: &Kotlin,
) -> Code {
    let Named {
        name,
        doc,
        value: format,
    } = variant;
    assert!(
        matches!(format, VariantFormat::Unit),
        "an enum class has only unit variants"
    );
    let identifier = &naming::constant_identifier(name);
    let ctx = EmitContext::for_variant(
        container,
        &lang.config,
        VariantInfo {
            name,
            identifier,
            index: position,
            format,
            fields: &[],
            parent_name: &container.name.name,
        },
    );

    let doc = code::doc(doc.comments());
    let annotations = inline_annotations(&collect_code(lang.plugins(), |p| {
        p.enum_variant_annotations(&ctx)
    }));
    let name = Code::raw(identifier);

    code! {
        $doc
        $annotations$name
    }
}

/// The `data class` or `data object` of a variant of a `sealed interface`.
fn sealed_variant(
    variant: &Named<VariantFormat>,
    container: &Container,
    index: usize,
    lang: &Kotlin,
) -> Result<Code> {
    let Named {
        name,
        doc,
        value: format,
    } = variant;
    let identifier = &code::variant_class_name(&container.name.name, name);
    let site = Site::Variant {
        container,
        name,
        index,
        format,
    };

    // A variant with no members, such as a tuple variant whose fields are all
    // skipped, is a `data object`, as a unit variant is: a `data class` needs
    // a parameter.
    let shape = Shape::of_variant(format);
    if shape.is_empty() {
        data_object(identifier, site, doc, lang)
    } else {
        data_class(identifier, site, &shape.members(), doc, lang)
    }
}

// ---------------------------------------------------------------------------
// Public helpers for plugin authors
// ---------------------------------------------------------------------------

/// The spelling the emitter gives a reference to `name`, a type name in
/// registry spelling, from the module `config` describes.
///
/// Before emitting a module the generator rewrites every type reference in its
/// registry to a full package path with this rule, which roots every
/// namespace at the root package (the parent the installer nested the module
/// under, or the module itself):
///
/// - a namespace with an external package whose location is a path is
///   qualified with that path (`Named("other")/Row` with path `com.acme` →
///   `Named("com.acme.other")/Row`);
/// - a type of the module's own namespace is qualified with the module
///   (`Named("kit")/Row` → `Named("com.example.kit")/Row` inside
///   `com.example.kit`);
/// - a type of any other namespace is qualified with the root package
///   (`Named("kit")/Row` → `Named("com.example.kit")/Row` inside
///   `com.example` or `com.example.kv`), even when the root package ends in
///   that namespace's name (`Named("kv")/Entry` → `Named("com.kv.kv")/Entry`
///   inside the root module `com.kv`) — which namespace is the module's own
///   comes from its config, not from its name;
/// - a ROOT type is qualified with the root package (`Root/Event` →
///   `Named("com.example")/Event`, rendered `com.example.Event`).
///
/// # Registry spelling and emitter spelling
///
/// The formats a plugin receives through [`EmitContext`] are already
/// requalified. A name a plugin knows from elsewhere is in registry spelling —
/// the key of the [`container`](EmitContext::container) being emitted, a name
/// the plugin built itself, or a type name inside a format from
/// [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of) —
/// and must go through `requalify` (a whole format through
/// [`requalify_format`]) before it is passed to [`code::render_type`],
/// [`serialize_value`](crate::generation::bincode::kotlin::serialize_value),
/// [`CodeGeneratorConfig::is_enum`] /
/// [`is_unit_enum`](CodeGeneratorConfig::is_unit_enum), or any other function
/// that expects the emitter's spelling.
///
/// To requalify every type name inside a format, use [`requalify_format`].
///
/// Apply it once, to a registry-spelled name: it is not idempotent. A second
/// pass roots an already-qualified path at the root package again
/// (`com.example.com.example.Event`).
#[must_use]
pub fn requalify(config: &CodeGeneratorConfig, name: &QualifiedTypeName) -> QualifiedTypeName {
    super::generator::KotlinCodeGenerator::requalify(config, name)
}

/// Requalifies every type name in `format` with [`requalify`], as the
/// generator does to each container of the module before emitting it.
///
/// Apply it exactly once, to a format in registry spelling such as one from
/// [`RegistryBuilder::format_of`](crate::reflection::RegistryBuilder::format_of).
/// The formats in [`EmitContext`] are already requalified; requalifying one
/// again nests the root package (`com.example.com.example.Event`).
///
/// ```
/// use facet_generate::{
///     generation::{CodeGeneratorConfig, kotlin},
///     reflection::format::{Format, QualifiedTypeName},
/// };
///
/// let config = CodeGeneratorConfig::new("kv".to_string()).with_parent("com.example");
///
/// let event = QualifiedTypeName::root("Event".to_string());
/// let mut format = Format::Option(Box::new(Format::TypeName(event)));
/// kotlin::requalify_format(&config, &mut format);
///
/// assert_eq!(kotlin::code::render_type(&format, &config).as_str(), "com.example.Event?");
/// ```
pub fn requalify_format(config: &CodeGeneratorConfig, format: &mut Format) {
    super::generator::KotlinCodeGenerator::requalify_type_names(config, format);
}

impl crate::generation::plugin::Requalify for Kotlin {
    fn requalify(config: &CodeGeneratorConfig, name: &QualifiedTypeName) -> QualifiedTypeName {
        requalify(config, name)
    }

    fn requalify_format(config: &CodeGeneratorConfig, format: &mut Format) {
        requalify_format(config, format);
    }
}

/// The most elements a tuple the generated code holds can have: the serde
/// runtime's tuple types go up to `Tuple12`. That is as far as `facet`
/// reflects a tuple too (with its `tuples-12` feature, and to four without),
/// and as far as the standard library implements traits such as `PartialEq`
/// and `Debug` for one, so only a hand-built registry has a longer tuple.
pub(crate) const MAX_TUPLE_LEN: usize = 12;

/// Reject a registry holding a tuple longer than [`MAX_TUPLE_LEN`], which the
/// generated code would name as a `TupleN` the serde runtime does not have.
/// The check also reads the formats that the plugins declare in `config`.
///
/// Run before anything is written, so a failing registry produces no output.
/// A tuple struct or a tuple variant can have any number of fields: the
/// generated code declares a class for each.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`](std::io::ErrorKind::InvalidInput)
/// naming the first type that holds such a tuple. If no type holds one, the
/// error names the first plugin that declares one, and the module.
pub(crate) fn check_tuple_sizes(registry: &Registry, config: &CodeGeneratorConfig) -> Result<()> {
    use crate::generation::tuple_size;

    let limit = format!("the serde runtime's tuple types stop at `Tuple{MAX_TUPLE_LEN}`");
    tuple_size::check_tuple_sizes(registry, "Kotlin", MAX_TUPLE_LEN, &limit)?;
    tuple_size::check_declared_tuple_sizes(config, "Kotlin", MAX_TUPLE_LEN, &limit)
}

/// Reject a registry in which two variants of one enum, or two fields of one
/// struct or struct variant, would get the same Kotlin identifier.
///
/// That happens when names differ only in what the identifier rewrites: a
/// variant renamed `"on-hold"` and one renamed `"on_hold"` are both the
/// constant `ON_HOLD`, and `OnHold` and `ONHOLD` are both `ONHOLD`.
///
/// Run before anything is written, so a failing registry produces no output.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`](std::io::ErrorKind::InvalidInput)
/// naming the first two names that collide.
pub(crate) fn check_identifiers(registry: &Registry) -> Result<()> {
    crate::generation::naming::check_identifiers(registry, &naming::RULES, &naming::IDENTIFIERS)
}

impl Emitter<Kotlin> for Format {
    fn write<W: IndentWrite>(&self, w: &mut W, lang: &Kotlin) -> Result<()> {
        write_type(w, self, &lang.config)
    }
}

/// Writes `format` as a Kotlin type expression. The [`Emitter`] of a
/// [`Format`] and [`code::render_type`] both use it.
pub(crate) fn write_type<W: IndentWrite + ?Sized>(
    w: &mut W,
    format: &Format,
    config: &CodeGeneratorConfig,
) -> Result<()> {
    match format {
        Format::TypeName(qualified_type_name) => {
            write!(
                w,
                "{ty}",
                ty = qualified_type_name.format(ToString::to_string, ".")
            )
        }
        Format::Unit => write!(w, "{}", builtin("Unit", config)),
        Format::Bool => write!(w, "{}", builtin("Boolean", config)),
        Format::I8 => write!(w, "{}", builtin("Byte", config)),
        Format::I16 => write!(w, "{}", builtin("Short", config)),
        Format::I32 => write!(w, "{}", builtin("Int", config)),
        Format::I64 => write!(w, "{}", builtin("Long", config)),
        Format::U8 => write!(w, "{}", builtin("UByte", config)),
        Format::U16 => write!(w, "{}", builtin("UShort", config)),
        Format::U32 => write!(w, "{}", builtin("UInt", config)),
        Format::U64 => write!(w, "{}", builtin("ULong", config)),
        Format::I128 | Format::U128 => write!(w, "BigInteger"),
        Format::F32 => write!(w, "{}", builtin("Float", config)),
        Format::F64 => write!(w, "{}", builtin("Double", config)),
        Format::Char | Format::Str => write!(w, "{}", builtin("String", config)),
        Format::Bytes => write!(w, "Bytes"),
        Format::Uuid => write!(w, "UUID"),

        Format::Option(format) => {
            write_type(w, format, config)?;
            write!(w, "?")
        }
        Format::Seq(format) => {
            write!(w, "{}<", builtin("List", config))?;
            write_type(w, format, config)?;
            write!(w, ">")
        }
        Format::Set(format) => {
            write!(w, "{}<", builtin("Set", config))?;
            write_type(w, format, config)?;
            write!(w, ">")
        }
        Format::Map { key, value } => {
            write!(w, "{}<", builtin("Map", config))?;
            write_type(w, key, config)?;
            write!(w, ", ")?;
            write_type(w, value, config)?;
            write!(w, ">")
        }
        Format::Tuple(formats) => {
            let len = formats.len();
            match len {
                0 => write!(w, "{}", builtin("Unit", config)),
                1 => {
                    // A single-element tuple is just the element itself
                    write_type(w, &formats[0], config)
                }
                2 => {
                    write!(w, "{}<", builtin("Pair", config))?;
                    write_type(w, &formats[0], config)?;
                    write!(w, ", ")?;
                    write_type(w, &formats[1], config)?;
                    write!(w, ">")
                }
                3 => {
                    write!(w, "{}<", builtin("Triple", config))?;
                    write_type(w, &formats[0], config)?;
                    write!(w, ", ")?;
                    write_type(w, &formats[1], config)?;
                    write!(w, ", ")?;
                    write_type(w, &formats[2], config)?;
                    write!(w, ">")
                }
                _ => {
                    // The serde runtime's `TupleN`, which the plugins
                    // import; `check_tuple_sizes` rejects a longer one.
                    write!(w, "Tuple{len}<")?;
                    for (i, format) in formats.iter().enumerate() {
                        if i > 0 {
                            write!(w, ", ")?;
                        }
                        write_type(w, format, config)?;
                    }
                    write!(w, ">")
                }
            }
        }
        Format::TupleArray { content, size: _ } => {
            write!(w, "{}<", builtin("List", config))?;
            write_type(w, content, config)?;
            write!(w, ">")
        }
    }
}

/// Where a `data object` or `data class` is declared: at the top level, for
/// the container it renders, or nested in the `sealed interface` of the enum
/// `container` as the variant `name` (in registry spelling), with its
/// position and its format.
#[derive(Clone, Copy)]
enum Site<'a> {
    TopLevel(&'a Container<'a>),
    Variant {
        container: &'a Container<'a>,
        name: &'a str,
        index: usize,
        format: &'a VariantFormat,
    },
}

impl Site<'_> {
    /// The name of the `sealed interface` that the variant implements, or
    /// `None` at the top level.
    fn interface(self) -> Option<Code> {
        match self {
            Self::TopLevel(_) => None,
            Self::Variant { container, .. } => Some(code::type_name(&container.name.name)),
        }
    }

    /// Calls `f` with the plugin context for the type declared here as
    /// `identifier`: the container itself at the top level, and the variant
    /// with `fields` inside a `sealed interface`, whose container is the enum.
    fn with_context<T>(
        self,
        identifier: &str,
        fields: &[Named<Format>],
        lang: &Kotlin,
        f: impl FnOnce(&EmitContext) -> T,
    ) -> T {
        match self {
            Self::TopLevel(container) => f(&EmitContext::top_level(container, &lang.config)),
            Self::Variant {
                container,
                name,
                index,
                format,
            } => f(&EmitContext::for_variant(
                container,
                &lang.config,
                VariantInfo {
                    name,
                    identifier,
                    index,
                    format,
                    fields,
                    parent_name: &container.name.name,
                },
            )),
        }
    }
}

/// Emits a Kotlin `data object` — used for unit structs and unit variants,
/// and for structs, tuple structs and variants with no fields left.
///
/// A variant object implements its `sealed interface`. Encoding-specific body
/// code (e.g. serialize / deserialize methods) is delegated to plugins via the
/// `type_body` hook.
fn data_object(name: &Code, site: Site, doc: &Doc, lang: &Kotlin) -> Result<Code> {
    let doc = code::doc(doc.comments());
    let implements = site.interface().map(|name| name.with_prefix(": "));

    site.with_context(name.as_str(), &[], lang, |ctx| {
        let annotations = plugin::type_annotations(lang.plugins(), ctx);
        let declaration = code! {
            $doc
            $annotations
            data object $name$implements
        };
        with_plugin_body(declaration, lang, ctx)
    })
}

/// Emits a Kotlin `data class` — used for structs (with fields), newtype
/// structs, tuple structs, and non-unit sealed-interface variants.
///
/// A variant class implements its `sealed interface`. Encoding-specific body
/// code (e.g. serialize / deserialize methods) is delegated to plugins via the
/// `type_body` hook, and annotations on each property to the
/// `field_annotations` hook.
fn data_class(
    name: &Code,
    site: Site,
    fields: &[Named<Format>],
    doc: &Doc,
    lang: &Kotlin,
) -> Result<Code> {
    let doc = code::doc(doc.comments());
    let implements = site.interface().map(|name| name.with_prefix(" : "));

    site.with_context(name.as_str(), fields, lang, |ctx| {
        let annotations = plugin::type_annotations(lang.plugins(), ctx);
        let properties: Vec<Code> = fields
            .iter()
            .map(|field| {
                let annotations = collect_code(lang.plugins(), |p| p.field_annotations(field, ctx));
                property(field, &annotations, lang)
            })
            .collect();
        let declaration = code! {
            $doc
            $annotations
            data class $name(
                $properties
            )$implements
        };
        with_plugin_body(declaration, lang, ctx)
    })
}

/// Emits a Kotlin `enum class` — used when all variants are unit variants.
///
/// Encoding-specific annotations (e.g. `@SerialName` for JSON) are handled
/// by the variant emitter; type-body code is delegated to plugins.
fn enum_class(
    name: &Code,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    doc: &Doc,
    lang: &Kotlin,
    container: &Container,
) -> Result<Code> {
    let ctx = &EmitContext::top_level(container, &lang.config);

    let doc = code::doc(doc.comments());
    let annotations = plugin::type_annotations(lang.plugins(), ctx);
    // The keys can have gaps (a skipped variant keeps its index), so a
    // constant has its position and not its key.
    let constants: Vec<Code> = variants
        .values()
        .enumerate()
        .map(|(position, variant)| enum_constant(variant, container, position, lang))
        .collect();
    let body = plugin::hook_output(lang.plugins(), |plugin| plugin.type_body(ctx))?;

    Ok(code! {
        $doc
        $annotations
        enum class $name {
            $(constants ",\n");
            $body
        }
    })
}

/// Emits a Kotlin `sealed interface` — used when at least one variant
/// carries data (newtype, tuple, or struct variant).
///
/// Each variant becomes a nested `data class` or `data object` that
/// implements the interface. Encoding-specific body code (preamble and
/// companion objects) is delegated to plugins.
fn sealed_interface(
    name: &Code,
    variants: &BTreeMap<u32, Named<VariantFormat>>,
    doc: &Doc,
    lang: &Kotlin,
    container: &Container,
) -> Result<Code> {
    let ctx = &EmitContext::top_level(container, &lang.config);

    let doc = code::doc(doc.comments());
    let annotations = plugin::type_annotations(lang.plugins(), ctx);
    let preamble = plugin::hook_output(lang.plugins(), |plugin| plugin.type_body_preamble(ctx))?;
    let variants = variants
        .values()
        .enumerate()
        .map(|(index, variant)| sealed_variant(variant, container, index, lang))
        .collect::<Result<Vec<_>>>()?;
    let body = plugin::hook_output(lang.plugins(), |plugin| plugin.type_body(ctx))?;

    Ok(code! {
        $doc
        $annotations
        sealed interface $name {
            $preamble
            $(variants "\n\n")
            $body
        }
    })
}

/// Adds a `{ }` block with the plugins' type bodies to `declaration`, if any
/// plugin returns one.
fn with_plugin_body(declaration: Code, lang: &Kotlin, ctx: &EmitContext) -> Result<Code> {
    let body = plugin::hook_output(lang.plugins(), |plugin| plugin.type_body(ctx))?;
    if body.as_str().is_empty() {
        return Ok(declaration);
    }

    Ok(code! {
        $declaration {
            $body
        }
    })
}

/// Annotations for the start of a line, with a space after each one.
fn inline_annotations(annotations: &[Code]) -> Code {
    code! { $(annotations " ") }.with_suffix(" ")
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_bincode;
#[cfg(test)]
mod tests_hooks;
#[cfg(test)]
mod tests_json;
