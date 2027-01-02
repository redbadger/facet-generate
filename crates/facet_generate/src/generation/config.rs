#![allow(clippy::missing_errors_doc)]
// Copyright (c) Facebook, Inc. and its affiliates
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Configuration that controls code-generation behaviour independent of the
//! target language.
//!
//! Cross-module relationships are handled by [`ExternalDefinitions`] (which
//! types live in other modules) and [`ExternalPackages`] (where to import them
//! from), so generators can emit `import` / `using` statements instead of
//! redeclaring types.
//!
//! [`Feature`] flags are discovered automatically by
//! [`CodeGeneratorConfig::update_from`] scanning the registry — they tell the
//! plugins for which formats (`ListOfT`, `MapOfT`, …) a module needs items.
//!
//! There are two configuration levels:
//!
//! - [`Config`] / [`ConfigBuilder`] — a generation run's settings (package
//!   name, output directory, external packages, Swift platforms) in one value,
//!   for tools built on this crate. The installers take the same settings
//!   through their own builders.
//! - [`CodeGeneratorConfig`] — the internal, per-module config that generators
//!   and [`Emitter`](super::Emitter) implementations receive.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use derive_builder::Builder;
#[cfg(any(feature = "typescript", feature = "csharp"))]
use heck::ToUpperCamelCase;
use serde::Serialize;
use thiserror::Error;

use crate::{
    Registry,
    generation::indent::IndentConfig,
    reflection::format::{
        ContainerFormat, EnumFormat, EnumTagging, Format, FormatHolder, Namespace,
        QualifiedTypeName, VariantFormat,
    },
};

/// A format that a plugin declares for a module with
/// [`references`](super::plugin::EmitterPlugin::references).
#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
#[derive(Clone, Debug)]
pub(crate) struct DeclaredFormat {
    /// The [`name`](super::plugin::EmitterPlugin::name) of the plugin that
    /// declares the format, for an error about the format. Only the Kotlin and C#
    /// checks write such an error.
    #[cfg_attr(not(any(feature = "kotlin", feature = "csharp")), allow(dead_code))]
    pub(crate) plugin: String,
    /// The format, in registry spelling.
    pub(crate) format: Format,
}

/// The settings and the facts of one module that a generator and its plugins
/// read.
///
/// An installer makes one config for each module, with
/// [`module::split`](super::module::split) and
/// [`update_from`](Self::update_from). A test or a tool can make one with
/// [`new`](Self::new) and the `with_` builder methods. The fields are private.
/// To read the settings and the facts of the module, use the methods.
///
/// The generated code uses four spaces for each level of indentation.
#[derive(Clone, Debug)]
pub struct CodeGeneratorConfig {
    /// The name of the module, for example `shared` or `shared.kit`. Read it
    /// with [`module_name()`](Self::module_name()).
    module_name: String,
    /// The root package of this module, if it is not the module itself. Set
    /// by [`with_parent`](Self::with_parent), which also renames the module,
    /// and by [`with_root_package`](Self::with_root_package), which does not.
    ///
    /// Kept because `module_name` alone cannot be decomposed: once a namespaced
    /// module becomes `com.example.auth`, nothing in the string says whether
    /// `auth` is a namespace or the last segment of the root package. Kotlin
    /// and C# need the answer to qualify a type living in a *sibling*
    /// namespace — that path is rooted at the parent, not at this module — and
    /// C# to qualify a ROOT type too.
    ///
    /// The Swift and TypeScript installers set it for a namespaced module
    /// without renaming the module, whose name is also its file's, so that the
    /// module can import the root types it references from the root package.
    parent: Option<String>,
    /// The namespace whose types this module generates. Read it with
    /// [`namespace()`](Self::namespace()).
    namespace: Namespace,
    /// The types that other modules declare. Read it with
    /// [`external_definitions()`](Self::external_definitions()).
    external_definitions: ExternalDefinitions,
    /// Where to import the external namespaces from. Read it with
    /// [`external_packages()`](Self::external_packages()).
    external_packages: ExternalPackages,
    /// The [`Feature`] flags of the module's registry. Populated by
    /// `update_from`. Read it with [`has_feature`](Self::has_feature) or
    /// [`features()`](Self::features()).
    features: BTreeSet<Feature>,
    /// The indentation style used when writing generated source code: always
    /// `IndentConfig::Space(4)`. Read it with [`indent()`](Self::indent()).
    indent: IndentConfig,
    /// Which primitive/leaf format types are used in the registry.
    /// Populated by `update_from`. Used by TypeScript to emit type aliases.
    /// Read it with [`used_format_types()`](Self::used_format_types()).
    used_format_types: BTreeSet<String>,
    /// External namespaces actually referenced via `Format::TypeName` in the registry.
    /// Populated by `update_from`. Used to generate namespace import statements.
    /// Read it with [`referenced_namespaces()`](Self::referenced_namespaces()).
    referenced_namespaces: BTreeSet<String>,
    /// The formats that the plugins declare for the module, in registry
    /// spelling. Populated by `use_formats`. The checks for names read it.
    /// Read it with [`declared_formats()`](Self::declared_formats()).
    #[cfg(any(
        feature = "swift",
        feature = "typescript",
        feature = "kotlin",
        feature = "csharp"
    ))]
    declared_formats: Vec<DeclaredFormat>,
    /// Every enum whose variants are all unit variants, in whichever module
    /// of the registry it lives.
    ///
    /// Populated by `update_from` for the module's own types and by
    /// [`module::split`](super::module::split) for every other module's, so an
    /// enum from another namespace is known too. Keyed by qualified name, and
    /// the generators respell the keys the way they rewrite type references,
    /// so query it with [`is_unit_enum`](Self::is_unit_enum) and the name as
    /// it appears in the registry the emitter sees. Used by the C# Bincode
    /// plugin to dispatch enum-typed fields through
    /// `{TypeName}Bincode.Serialize(...)`.
    unit_variant_enums: BTreeSet<QualifiedTypeName>,
    /// Every enum type, in whichever module of the registry it lives.
    ///
    /// Filled and keyed like [`unit_variant_enums`](Self::unit_variant_enums);
    /// query it with [`is_enum`](Self::is_enum). Used by TypeScript
    /// bincode/json plugins to branch `Format::TypeName` serialization: enums
    /// use standalone `serializeX(value, serializer)` functions while structs
    /// use `.serialize(serializer)`.
    enum_type_names: BTreeSet<QualifiedTypeName>,
    /// Every type name the generated module declares, in raw registry spelling:
    /// each container name, plus the variant names of every enum that has at
    /// least one non-unit variant (Kotlin and C# nest those as classes and
    /// records).
    ///
    /// Populated by `update_from`. Used to decide whether a builtin type name
    /// the generated code would otherwise write bare (`Set`, `Map`, `String`,
    /// …) is shadowed by a declaration and must be written fully qualified.
    /// Read it with [`declared_type_names()`](Self::declared_type_names()).
    declared_type_names: TypeNames<String>,
    /// Every container in the registry this module was split from, in raw
    /// registry spelling (unlike the enum sets, these keys are not respelled).
    ///
    /// Populated by `update_from` and [`module::split`](super::module::split).
    /// Used where a declaration in *another* module is in scope in this one —
    /// a C# namespace sees the types of its enclosing namespace, and a Swift
    /// module sees those of every module it imports — to decide whether it
    /// shadows a builtin type name.
    /// Read it with [`registry_type_names()`](Self::registry_type_names()).
    registry_type_names: TypeNames<QualifiedTypeName>,
    /// Every container in the registry that `serde` does not write as a map
    /// or a struct: a tuple struct, or a newtype struct that wraps such a
    /// type or a format that is not a map. Filled and keyed like
    /// [`unit_variant_enums`](Self::unit_variant_enums). Ask it with
    /// [`is_written_as_object`](Self::is_written_as_object).
    non_object_types: BTreeSet<QualifiedTypeName>,
    /// Every newtype struct in the registry whose content can be `null` in
    /// JSON: a newtype struct that wraps an option, or a newtype struct that
    /// wraps such a type. Filled and keyed like
    /// [`unit_variant_enums`](Self::unit_variant_enums). Ask it with
    /// [`is_nullable_newtype`](Self::is_nullable_newtype).
    nullable_newtypes: BTreeSet<QualifiedTypeName>,
    /// The unit variants of each externally tagged enum in the registry that
    /// has a unit variant, and of each newtype struct that wraps such an enum.
    /// Filled and keyed like [`unit_variant_enums`](Self::unit_variant_enums).
    /// Ask it with [`external_unit_variants`](Self::external_unit_variants).
    external_unit_variants: BTreeMap<QualifiedTypeName, ExternalUnitVariants>,
    /// Every newtype struct in the registry that wraps `()`, directly or
    /// through a chain of newtype structs, with the number of newtype structs
    /// in the chain. Filled and keyed like
    /// [`unit_variant_enums`](Self::unit_variant_enums). Ask it with
    /// [`unit_newtypes`](Self::unit_newtypes).
    unit_newtypes: BTreeMap<QualifiedTypeName, usize>,
}

/// A set of type names in registry spelling. For the languages that write a
/// type name in `UpperCamelCase`, it also holds the names in that form, so that
/// the lookup of such a name does not convert each name in the set.
///
/// The [`Debug`] form is that of the names in registry spelling.
#[derive(Clone)]
struct TypeNames<T> {
    names: BTreeSet<T>,
    #[cfg(any(feature = "typescript", feature = "csharp"))]
    upper_camel: BTreeSet<String>,
}

impl<T> TypeNames<T> {
    const fn new() -> Self {
        Self {
            names: BTreeSet::new(),
            #[cfg(any(feature = "typescript", feature = "csharp"))]
            upper_camel: BTreeSet::new(),
        }
    }
}

impl TypeNames<String> {
    fn insert(&mut self, name: &str) {
        #[cfg(any(feature = "typescript", feature = "csharp"))]
        self.upper_camel.insert(name.to_upper_camel_case());
        self.names.insert(name.to_string());
    }
}

impl TypeNames<QualifiedTypeName> {
    /// Adds `name`. Only a ROOT name gets an `UpperCamelCase` form, because
    /// only C# asks for one, and only for the ROOT types.
    fn insert(&mut self, name: &QualifiedTypeName) {
        #[cfg(feature = "csharp")]
        if name.namespace == Namespace::Root {
            self.upper_camel.insert(name.name.to_upper_camel_case());
        }
        self.names.insert(name.clone());
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for TypeNames<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.names.fmt(f)
    }
}

/// The unit variants of an externally tagged enum, which a type either is or
/// wraps in a chain of newtype structs. See
/// [`CodeGeneratorConfig::external_unit_variants`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExternalUnitVariants {
    /// The names of the unit variants of the enum.
    pub names: Vec<String>,
    /// Whether all the variants of the enum are unit variants.
    #[cfg_attr(not(any(feature = "swift", feature = "kotlin")), allow(dead_code))]
    pub all_unit: bool,
    /// The number of newtype structs that wrap the enum. It is 0 for the enum
    /// itself.
    #[cfg_attr(not(feature = "swift"), allow(dead_code))]
    pub newtypes: usize,
}

/// Container or leaf types in the registry that need a runtime support file
/// installed alongside the generated code.
///
/// Discovered automatically by [`CodeGeneratorConfig::update_from`] and
/// consumed by the installer of each language.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Ord, PartialOrd, Serialize)]
#[non_exhaustive]
pub enum Feature {
    BigInt,
    Bytes,
    /// A `char`. The bincode plugins write it as its UTF-8 bytes, as Rust's
    /// `bincode` does, through items that a module holding one declares, and
    /// C# and Swift JSON declare an adapter that reads and writes exactly one
    /// Unicode scalar value.
    Char,
    ListOfT,
    MapOfT,
    OptionOfT,
    SetOfT,
    /// A tuple of this many elements, recorded for four or more. Kotlin has
    /// no builtin type for one, so writes it as the serde runtime's
    /// `Tuple4` to `Tuple12`, which a module holding one imports.
    Tuple(usize),
    TupleArray,
    Uuid,
}

/// Track type definitions provided by other modules (key = `module`, value = `type names`).
pub type ExternalDefinitions =
    BTreeMap</* module */ String, /* type names */ Vec<String>>;

/// Track locations for imports of external packages (key = `module`, value = `import from`).
pub type ExternalPackages =
    BTreeMap</* module */ String, /* import from */ ExternalPackage>;

/// Errors that can occur during code generation and installation.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum GenerationError {
    /// An I/O error occurred while reading or writing files.
    #[error(transparent)]
    Io(std::io::Error),

    /// The input cannot be generated. The message says why.
    ///
    /// Examples are two types with the same generated name, a namespace that collides with a
    /// name in the target language, and an installer setting that is not valid.
    #[error("{0}")]
    Invalid(String),

    /// JSON serialization failed (e.g. when writing a TypeScript `package.json`).
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

/// An error of [`Emitter::write`](super::Emitter::write) for an input that cannot be generated
/// is [`GenerationError::Invalid`]. Each other `io::Error` is [`GenerationError::Io`].
impl From<std::io::Error> for GenerationError {
    fn from(error: std::io::Error) -> Self {
        error
            .downcast::<Carried>()
            .map_or_else(Self::Io, |Carried(error)| error)
    }
}

/// A [`GenerationError`] inside an `io::Error`.
///
/// [`Emitter::write`](super::Emitter::write) returns `io::Result`, so it can return the error
/// of a type expression only as an `io::Error`. This type marks the error, so that the
/// conversion to [`GenerationError`] gives the error that is inside.
#[derive(Debug, Error)]
#[error(transparent)]
struct Carried(GenerationError);

/// The error for an input that cannot be generated: a [`GenerationError::Invalid`] with
/// `message`.
pub(crate) fn invalid(message: impl Into<String>) -> GenerationError {
    GenerationError::Invalid(message.into())
}

impl GenerationError {
    /// The error as an `io::Error`, for an implementation of
    /// [`Emitter::write`](super::Emitter::write). Only the Swift emitter has such an error. The
    /// other functions that do not read or write return a `GenerationError`. The kind is
    /// [`InvalidInput`](std::io::ErrorKind::InvalidInput) for [`Invalid`](Self::Invalid). The
    /// conversion back to `GenerationError` gives the same error.
    ///
    /// This is not a `From` implementation, because that would be part of the public API.
    #[cfg_attr(not(feature = "swift"), allow(dead_code))]
    pub(crate) fn into_io(self) -> std::io::Error {
        let kind = match self {
            Self::Io(error) => return error,
            Self::Invalid(_) => std::io::ErrorKind::InvalidInput,
            Self::Json(_) => std::io::ErrorKind::Other,
        };
        std::io::Error::new(kind, Carried(self))
    }
}

impl CodeGeneratorConfig {
    /// Default config for the given module name.
    #[must_use]
    pub const fn new(module_name: String) -> Self {
        Self {
            module_name,
            parent: None,
            namespace: Namespace::Root,
            external_definitions: BTreeMap::new(),
            external_packages: BTreeMap::new(),
            features: BTreeSet::new(),
            used_format_types: BTreeSet::new(),
            referenced_namespaces: BTreeSet::new(),
            #[cfg(any(
                feature = "swift",
                feature = "typescript",
                feature = "kotlin",
                feature = "csharp"
            ))]
            declared_formats: Vec::new(),
            unit_variant_enums: BTreeSet::new(),
            enum_type_names: BTreeSet::new(),
            declared_type_names: TypeNames::new(),
            registry_type_names: TypeNames::new(),
            non_object_types: BTreeSet::new(),
            nullable_newtypes: BTreeSet::new(),
            external_unit_variants: BTreeMap::new(),
            unit_newtypes: BTreeMap::new(),
            indent: IndentConfig::Space(4),
        }
    }

    /// The name of the module, for example `shared` or `shared.kit`.
    #[must_use]
    pub fn module_name(&self) -> &str {
        &self.module_name
    }

    /// Nests the module under the package `parent`, as the Kotlin and C#
    /// installers do: the module `kit` becomes `parent.kit`, and `parent`
    /// becomes its [`parent()`](Self::parent()).
    ///
    /// If `parent` is the module name, the config does not change.
    #[must_use]
    pub fn with_parent(mut self, parent: &str) -> Self {
        if parent == self.module_name() {
            return self;
        }

        self.parent = Some(parent.to_string());
        self.module_name = format!("{}.{}", parent, self.module_name());
        self
    }

    /// Records `package` as the root package of the module, as the Swift and
    /// TypeScript installers do. The module name does not change, unlike with
    /// [`with_parent`](Self::with_parent).
    ///
    /// A namespaced module imports the ROOT types that it references from its
    /// root package. If `package` is the module name, the config does not
    /// change.
    ///
    /// ```
    /// use facet_generate::generation::CodeGeneratorConfig;
    ///
    /// let config = CodeGeneratorConfig::new("kit".to_string()).with_root_package("shared");
    /// assert_eq!(config.module_name(), "kit");
    /// assert_eq!(config.parent(), Some("shared"));
    /// assert_eq!(config.root_package(), "shared");
    /// ```
    #[must_use]
    pub fn with_root_package(mut self, package: &str) -> Self {
        if package != self.module_name() {
            self.parent = Some(package.to_string());
        }
        self
    }

    /// The root package that [`with_parent`](Self::with_parent) or
    /// [`with_root_package`](Self::with_root_package) recorded, if any. Use
    /// [`root_package`](Self::root_package) for the package that sibling
    /// namespaces live in.
    #[must_use]
    pub fn parent(&self) -> Option<&str> {
        self.parent.as_deref()
    }

    /// Sets the namespace whose types the module generates.
    ///
    /// [`module::split`](super::module::split) sets it for each module that it
    /// makes. A config made with [`new`](Self::new) has [`Namespace::Root`].
    #[must_use]
    pub fn with_namespace(mut self, namespace: Namespace) -> Self {
        self.namespace = namespace;
        self
    }

    /// The namespace whose types the module generates: [`Namespace::Root`]
    /// for the module named after the package, and `Named(ns)` for the module
    /// of namespace `ns`.
    ///
    /// The module name cannot always be decomposed into the namespace (see
    /// [`root_package`](Self::root_package)). To ask whether the module
    /// generates a type, use [`generates`](Self::generates).
    #[must_use]
    pub const fn namespace(&self) -> &Namespace {
        &self.namespace
    }

    /// The package that sibling namespaces hang off.
    ///
    /// The parent when this module was nested under one, and the module itself
    /// otherwise — so a root module and its namespaced children agree on where
    /// namespace packages live.
    #[must_use]
    pub fn root_package(&self) -> &str {
        self.parent.as_deref().unwrap_or_else(|| self.module_name())
    }

    /// Whether this module is the one that generates the type `name`, in
    /// registry spelling — whether `name` lives in this module's
    /// [`namespace`](Self::namespace).
    ///
    /// A ROOT type is generated by the module named after the package, and a
    /// type in namespace `ns` by the module of `ns`, whatever the language
    /// calls that module (`ns` in Swift and TypeScript, `<package>.ns` in
    /// Kotlin and C#). A type in a namespace named after the package itself
    /// shares the root module, as [`module::split`](super::module::split)
    /// puts it there. The answer does not depend on whether the registry has
    /// a type called `name`.
    ///
    /// # Examples
    ///
    /// ```
    /// use facet_generate::{
    ///     generation::{CodeGeneratorConfig, module},
    ///     reflection::format::{ContainerFormat, Doc, QualifiedTypeName},
    ///     Registry,
    /// };
    ///
    /// let presence = QualifiedTypeName::namespaced("kit".into(), "Presence".into());
    /// let registry = Registry::from([(presence.clone(), ContainerFormat::UnitStruct(Doc::new()))]);
    ///
    /// for (module, _) in module::split("shared", &registry) {
    ///     let config = module.config().clone().with_parent("shared");
    ///     assert_eq!(config.module_name(), "shared.kit");
    ///     assert!(config.generates(&presence));
    ///     assert!(!config.generates(&QualifiedTypeName::root("Event".into())));
    /// }
    /// ```
    #[must_use]
    pub fn generates(&self, name: &QualifiedTypeName) -> bool {
        match (&self.namespace, &name.namespace) {
            (Namespace::Root, Namespace::Named(ns)) => ns == self.root_package(),
            (own, theirs) => own == theirs,
        }
    }

    /// Whether namespace `namespace` is the one this module generates, for a
    /// language that nests a namespaced module under the root package
    /// (Kotlin and C#, whose module names end in the namespace).
    ///
    /// The answer is [`generates`](Self::generates) — the module's
    /// [`namespace`](Self::namespace), never the last segment of its name,
    /// which for a root package like `com.kv` looks like a namespace `kv`
    /// that the root module does not generate.
    ///
    /// The one exception is a config nested under a parent with
    /// [`with_parent`](Self::with_parent) but not made by
    /// [`module::split`](super::module::split): it says it is namespaced
    /// while its `namespace` still says ROOT. Its namespace is the rest of
    /// its name after the parent.
    #[cfg(any(feature = "kotlin", feature = "csharp"))]
    pub(crate) fn is_own_namespace(&self, namespace: &str) -> bool {
        if let (Namespace::Root, Some(parent)) = (&self.namespace, &self.parent) {
            return self
                .module_name()
                .strip_prefix(parent.as_str())
                .and_then(|rest| rest.strip_prefix('.'))
                == Some(namespace);
        }
        self.generates(&QualifiedTypeName::namespaced(
            namespace.to_string(),
            String::new(),
        ))
    }

    /// Container names provided by other modules.
    #[must_use]
    pub fn with_external_definitions(mut self, external_definitions: ExternalDefinitions) -> Self {
        self.external_definitions = external_definitions;
        self
    }

    /// The names of the containers that other modules declare, for each
    /// module that declares one that this module can reference.
    #[must_use]
    pub const fn external_definitions(&self) -> &ExternalDefinitions {
        &self.external_definitions
    }

    /// Adds `package` as the place to import the namespace `name` from. If the
    /// config has a package for `name` already, `package` replaces it.
    #[must_use]
    pub fn with_external_package(
        mut self,
        name: impl Into<String>,
        package: ExternalPackage,
    ) -> Self {
        self.external_packages.insert(name.into(), package);
        self
    }

    /// Replaces the external packages with `external_packages`, as each
    /// installer does with its own.
    #[cfg(any(
        feature = "swift",
        feature = "typescript",
        feature = "kotlin",
        feature = "csharp"
    ))]
    #[must_use]
    pub(crate) fn with_external_packages(mut self, external_packages: ExternalPackages) -> Self {
        self.external_packages = external_packages;
        self
    }

    /// The packages to import external namespaces from, by namespace.
    #[must_use]
    pub const fn external_packages(&self) -> &ExternalPackages {
        &self.external_packages
    }

    /// Updates a config with features present in the specified registry.
    pub fn update_from(&mut self, registry: &Registry) {
        let module_name = self.module_name().to_owned();
        for format in registry.values() {
            format.visit(&mut |f| {
                self.record_format(f);

                // Track external namespaces actually referenced in format types.
                if let Format::TypeName(qualified_name) = f
                    && let Namespace::Named(ns) = &qualified_name.namespace
                    && ns != &module_name
                {
                    self.referenced_namespaces.insert(ns.clone());
                }
            });
        }

        for (name, format) in registry {
            if let Namespace::Named(ns) = &name.namespace
                && ns != self.module_name()
            {
                let entry = self.external_definitions.entry(ns.to_owned()).or_default();
                entry.push(name.name.clone());
            }

            self.declared_type_names.insert(&name.name);

            if let ContainerFormat::Enum(EnumFormat { variants, .. }) = format
                && !is_unit_only(format)
            {
                // A data-carrying enum is emitted as a nested class or
                // record per variant, so each variant name is a declared
                // type too.
                for variant in variants.values() {
                    self.declared_type_names.insert(&variant.name);
                }
            }
        }

        self.index_types(registry);
    }

    /// Records the [`Feature`] and the leaf format key of `f`, one format
    /// without the formats in it, as a module that uses `f` needs them.
    fn record_format(&mut self, f: &Format) {
        match f {
            Format::I128 | Format::U128 => {
                self.features.insert(Feature::BigInt);
            }
            Format::Bytes => {
                self.features.insert(Feature::Bytes);
            }
            Format::Char => {
                self.features.insert(Feature::Char);
            }
            Format::Uuid => {
                self.features.insert(Feature::Uuid);
            }
            Format::Seq(..) => {
                self.features.insert(Feature::ListOfT);
            }
            Format::Option(..) => {
                self.features.insert(Feature::OptionOfT);
            }
            Format::Set(..) => {
                self.features.insert(Feature::SetOfT);
            }
            Format::Map { .. } => {
                self.features.insert(Feature::MapOfT);
            }
            Format::TupleArray { .. } => {
                self.features.insert(Feature::TupleArray);
            }
            Format::Tuple(formats) if formats.len() > 3 => {
                self.features.insert(Feature::Tuple(formats.len()));
            }
            _ => (),
        }

        // Also record the leaf format type key (used by TypeScript for type aliases).
        let format_key = match f {
            Format::Unit => "unit",
            Format::Bool => "bool",
            Format::I8 => "int8",
            Format::I16 => "int16",
            Format::I32 => "int32",
            Format::I64 => "int64",
            Format::I128 => "int128",
            Format::U8 => "uint8",
            Format::U16 => "uint16",
            Format::U32 => "uint32",
            Format::U64 => "uint64",
            Format::U128 => "uint128",
            Format::F32 => "float32",
            Format::F64 => "float64",
            Format::Char => "char",
            Format::Str => "str",
            Format::Bytes => "bytes",
            Format::Uuid => "uuid",
            Format::Option(_) => "option",
            Format::Seq(_) | Format::Set(_) => "seq",
            Format::Map { .. } => "map",
            Format::Tuple(_) => "tuple",
            Format::TupleArray { .. } => "list_tuple",
            Format::TypeName(_) => "",
        };
        if !format_key.is_empty() {
            self.used_format_types.insert(format_key.to_string());
        }
    }

    /// Records each of `formats`, and each format in it, as if a type of the
    /// module had a field of that format: the
    /// [`features`](Self::features()) and the
    /// [`used_format_types`](Self::used_format_types()). These are the
    /// formats that a plugin declares through
    /// [`references`](super::plugin::EmitterPlugin::references).
    /// The config also keeps `formats` for the checks (see
    /// [`declared_formats`](Self::declared_formats())).
    ///
    /// A type name in a format is not recorded here. The generator records it
    /// as a reference that a plugin declares.
    #[cfg(any(
        feature = "swift",
        feature = "typescript",
        feature = "kotlin",
        feature = "csharp"
    ))]
    pub(crate) fn use_formats(&mut self, formats: &[DeclaredFormat]) {
        for declared in formats {
            declared.format.visit(&mut |f| self.record_format(f));
        }
        self.declared_formats.extend_from_slice(formats);
    }

    /// The formats that the plugins declare for the module, in registry
    /// spelling, as [`use_formats`](Self::use_formats) records them. The
    /// checks read them as the formats of a field of the module.
    #[cfg(any(
        feature = "swift",
        feature = "typescript",
        feature = "kotlin",
        feature = "csharp"
    ))]
    pub(crate) fn declared_formats(&self) -> &[DeclaredFormat] {
        &self.declared_formats
    }

    /// Records references to `names`, in registry spelling, on top of those
    /// the module's registry makes — the ones a plugin declares through
    /// [`references`](super::plugin::EmitterPlugin::references).
    ///
    /// A type in a named namespace other than the module's own is recorded as
    /// [`update_from`](Self::update_from) records a reference in the registry
    /// ([`referenced_namespaces`](Self::referenced_namespaces)) and as
    /// [`module::split`](super::module::split) does
    /// ([`external_definitions`](Self::external_definitions)); both are sets
    /// in effect, so a namespace the registry references already is not added
    /// twice. A ROOT type is left to the language, since whether it lives in
    /// another module depends on how the language lays modules out.
    #[cfg(any(feature = "swift", feature = "typescript"))]
    pub(crate) fn reference_types(&mut self, names: &[QualifiedTypeName]) {
        for name in names {
            if let Namespace::Named(ns) = &name.namespace
                && ns != self.module_name()
            {
                self.referenced_namespaces.insert(ns.clone());
                let known = self.external_definitions.entry(ns.clone()).or_default();
                if !known.contains(&name.name) {
                    known.push(name.name.clone());
                }
            }
        }
    }

    /// Records that the module `module` declares each of `names`, unless it
    /// is recorded already.
    #[cfg(feature = "swift")]
    pub(crate) fn add_external_definitions<'n>(
        &mut self,
        module: String,
        names: impl IntoIterator<Item = &'n str>,
    ) {
        let known = self.external_definitions.entry(module).or_default();
        for name in names {
            if !known.iter().any(|k| k == name) {
                known.push(name.to_string());
            }
        }
    }

    /// Records that the module references each of `namespaces`.
    #[cfg(feature = "typescript")]
    pub(crate) fn add_referenced_namespaces(
        &mut self,
        namespaces: impl IntoIterator<Item = String>,
    ) {
        self.referenced_namespaces.extend(namespaces);
    }

    /// Records every container of `registry`, and which of them are enums, so
    /// that a module knows about types declared in the other modules too.
    ///
    /// [`module::split`](super::module::split) calls this with the whole
    /// registry for each module it produces.
    pub(crate) fn index_types(&mut self, registry: &Registry) {
        for (name, format) in registry {
            self.registry_type_names.insert(name);
            if let ContainerFormat::Enum(..) = format {
                self.enum_type_names.insert(name.clone());
                if is_unit_only(format) {
                    self.unit_variant_enums.insert(name.clone());
                }
            }
            if !container_written_as_object(registry, format, 0) {
                self.non_object_types.insert(name.clone());
            }
            if newtype_can_be_null(registry, format, 0) {
                self.nullable_newtypes.insert(name.clone());
            }
            if let Some(variants) = external_unit_variants(registry, format, 0) {
                self.external_unit_variants.insert(name.clone(), variants);
            }
            if let Some(newtypes) = unit_newtypes(registry, format, 0) {
                self.unit_newtypes.insert(name.clone(), newtypes);
            }
        }
    }

    /// Respells the keys of the enum sets with `requalify`, the function the
    /// generator rewrites each type reference in `local` (this module's
    /// registry) with, so that [`is_enum`](Self::is_enum) and
    /// [`is_unit_enum`](Self::is_unit_enum) can be asked with the name the
    /// emitter sees.
    ///
    /// A rewrite can give a type in another module the spelling of one this
    /// module declares (a TypeScript namespaced module that does not know the
    /// root package writes both its own types and ROOT ones bare), and the
    /// bare name then means the local declaration, so the module's own types
    /// decide their spelling.
    pub(crate) fn requalify_enums(
        &mut self,
        local: &Registry,
        requalify: impl Fn(&Self, &QualifiedTypeName) -> QualifiedTypeName,
    ) {
        let respell = |set: &BTreeSet<QualifiedTypeName>| -> BTreeSet<QualifiedTypeName> {
            set.iter().map(|name| requalify(self, name)).collect()
        };
        let mut enums = respell(&self.enum_type_names);
        let mut unit_enums = respell(&self.unit_variant_enums);
        let mut non_objects = respell(&self.non_object_types);
        let mut nullable_newtypes = respell(&self.nullable_newtypes);
        let mut unit_variants: BTreeMap<_, _> = self
            .external_unit_variants
            .iter()
            .map(|(name, variants)| (requalify(self, name), variants.clone()))
            .collect();
        let mut unit_newtypes: BTreeMap<_, _> = self
            .unit_newtypes
            .iter()
            .map(|(name, newtypes)| (requalify(self, name), *newtypes))
            .collect();

        for (raw, format) in local {
            let name = requalify(self, raw);
            unit_enums.remove(&name);
            non_objects.remove(&name);
            if self.non_object_types.contains(raw) {
                non_objects.insert(name.clone());
            }
            nullable_newtypes.remove(&name);
            if self.nullable_newtypes.contains(raw) {
                nullable_newtypes.insert(name.clone());
            }
            unit_variants.remove(&name);
            if let Some(variants) = self.external_unit_variants.get(raw) {
                unit_variants.insert(name.clone(), variants.clone());
            }
            unit_newtypes.remove(&name);
            if let Some(newtypes) = self.unit_newtypes.get(raw) {
                unit_newtypes.insert(name.clone(), *newtypes);
            }
            if let ContainerFormat::Enum(..) = format {
                if is_unit_only(format) {
                    unit_enums.insert(name.clone());
                }
                enums.insert(name);
            } else {
                enums.remove(&name);
            }
        }

        self.enum_type_names = enums;
        self.unit_variant_enums = unit_enums;
        self.non_object_types = non_objects;
        self.nullable_newtypes = nullable_newtypes;
        self.external_unit_variants = unit_variants;
        self.unit_newtypes = unit_newtypes;
    }

    /// Every enum type, in whichever module of the registry it lives, in the
    /// spelling that the emitter sees. To ask about one name, use
    /// [`is_enum`](Self::is_enum).
    ///
    /// [`module::split`](super::module::split) records the enums of the whole
    /// registry, and the generator respells each name the way it rewrites a
    /// type reference.
    #[must_use]
    pub const fn enum_type_names(&self) -> &BTreeSet<QualifiedTypeName> {
        &self.enum_type_names
    }

    /// Every enum whose variants are all unit variants, filled and spelled as
    /// [`enum_type_names()`](Self::enum_type_names()) is. To ask about one
    /// name, use [`is_unit_enum`](Self::is_unit_enum).
    #[must_use]
    pub const fn unit_variant_enums(&self) -> &BTreeSet<QualifiedTypeName> {
        &self.unit_variant_enums
    }

    /// Replaces the [`Feature`] flags, for a test that does not call
    /// [`update_from`](Self::update_from).
    #[cfg(all(
        test,
        any(feature = "swift", feature = "typescript", feature = "kotlin")
    ))]
    #[must_use]
    pub(crate) fn with_features(mut self, features: impl IntoIterator<Item = Feature>) -> Self {
        self.features = features.into_iter().collect();
        self
    }

    /// Sets the parent to the module name, which no builder does, for a test
    /// that the generator ignores such a parent.
    #[cfg(all(test, feature = "typescript"))]
    #[must_use]
    pub(crate) fn with_own_name_as_parent(mut self) -> Self {
        self.parent = Some(self.module_name.clone());
        self
    }

    /// Records `name` as an enum, for a test that fakes the enum sets.
    #[cfg(all(test, feature = "typescript"))]
    #[must_use]
    pub(crate) fn with_enum(mut self, name: QualifiedTypeName) -> Self {
        self.enum_type_names.insert(name);
        self
    }

    /// Records `name` as an enum whose variants are all unit variants, for a
    /// test that fakes the enum sets.
    #[cfg(all(test, feature = "csharp"))]
    #[must_use]
    pub(crate) fn with_unit_enum(mut self, name: QualifiedTypeName) -> Self {
        self.unit_variant_enums.insert(name);
        self
    }

    /// Whether `name` is an enum, in the spelling the emitter sees (see
    /// [`enum_type_names()`](Self::enum_type_names())).
    ///
    /// A name from a format in [`EmitContext`](super::plugin::EmitContext) is
    /// already in that spelling; a registry-spelled one goes through the
    /// language's `requalify` first (for example
    /// [`csharp::requalify`](super::csharp::requalify)).
    #[must_use]
    pub fn is_enum(&self, name: &QualifiedTypeName) -> bool {
        self.enum_type_names.contains(name)
    }

    /// Whether `name` is an enum whose variants are all unit variants, in the
    /// spelling the emitter sees (see
    /// [`unit_variant_enums()`](Self::unit_variant_enums())).
    ///
    /// As with [`is_enum`](Self::is_enum), a registry-spelled name goes
    /// through the language's `requalify` first.
    #[must_use]
    pub fn is_unit_enum(&self, name: &QualifiedTypeName) -> bool {
        self.unit_variant_enums.contains(name)
    }

    /// Whether `serde` writes the type `name` as a map or a struct, which is a
    /// JSON object. The name is in the spelling the emitter sees, as with
    /// [`is_enum`](Self::is_enum).
    ///
    /// Only a type that the registry declares can be `false`: a tuple struct,
    /// or a newtype struct that wraps a format that is not written as an
    /// object. A struct, a unit struct and an enum are written as objects
    /// inside an internally tagged enum. A name that the registry does not
    /// declare is `true`.
    #[cfg_attr(not(feature = "swift"), allow(dead_code))]
    pub(crate) fn is_written_as_object(&self, name: &QualifiedTypeName) -> bool {
        !self.non_object_types.contains(name)
    }

    /// Whether the type `name` is a newtype struct whose content can be
    /// `null` in JSON: it wraps an option, or it wraps a newtype struct that
    /// can be `null`. The name is in the spelling the emitter sees, as with
    /// [`is_enum`](Self::is_enum).
    ///
    /// `serde_json` cannot write such a value as a map key when it is `null`.
    #[cfg_attr(not(feature = "kotlin"), allow(dead_code))]
    pub(crate) fn is_nullable_newtype(&self, name: &QualifiedTypeName) -> bool {
        self.nullable_newtypes.contains(name)
    }

    /// The unit variants of the externally tagged enum `name`, in the spelling
    /// the emitter sees, as with [`is_enum`](Self::is_enum). If `name` is a
    /// newtype struct, the enum is the type at the end of its chain of newtype
    /// structs.
    ///
    /// `serde` writes such a variant as its name alone, but as
    /// `{"Name":null}` in the object of an internally tagged enum. `None` if
    /// `name` is not an externally tagged enum with a unit variant, or a
    /// newtype struct that wraps one.
    #[cfg_attr(
        not(any(
            feature = "swift",
            feature = "typescript",
            feature = "kotlin",
            feature = "csharp"
        )),
        allow(dead_code)
    )]
    pub(crate) fn external_unit_variants(
        &self,
        name: &QualifiedTypeName,
    ) -> Option<&ExternalUnitVariants> {
        self.external_unit_variants.get(name)
    }

    /// The number of newtype structs in the chain from the newtype struct
    /// `name` to the `()` at its end, in the spelling the emitter sees, as with
    /// [`is_enum`](Self::is_enum). `None` if `name` is not a newtype struct
    /// that wraps `()` directly or through a chain of newtype structs.
    ///
    /// `serde_json` writes such a value as `null`, but as nothing in the
    /// object of an internally tagged enum.
    #[cfg_attr(not(feature = "swift"), allow(dead_code))]
    pub(crate) fn unit_newtypes(&self, name: &QualifiedTypeName) -> Option<usize> {
        self.unit_newtypes.get(name).copied()
    }

    /// Whether the module's registry uses `feature` (see
    /// [`features`](Self::features())).
    #[must_use]
    pub fn has_feature(&self, feature: Feature) -> bool {
        self.features.contains(&feature)
    }

    /// The [`Feature`] flags of the module's registry, which
    /// [`update_from`](Self::update_from) records.
    #[must_use]
    pub const fn features(&self) -> &BTreeSet<Feature> {
        &self.features
    }

    /// The indentation style for the generated source code. It is always
    /// four spaces.
    #[must_use]
    pub const fn indent(&self) -> IndentConfig {
        self.indent
    }

    /// The keys of the leaf formats that the module's registry uses (for
    /// example `"bool"`, `"uint32"` or `"seq"`), which
    /// [`update_from`](Self::update_from) records.
    #[must_use]
    pub const fn used_format_types(&self) -> &BTreeSet<String> {
        &self.used_format_types
    }

    /// The named namespaces, other than the module's own, that the module
    /// references. The names are in registry spelling.
    ///
    /// [`update_from`](Self::update_from) records each namespace that a
    /// `Format::TypeName` in the registry references. The generators also
    /// record the namespaces of the types that a plugin references.
    #[must_use]
    pub const fn referenced_namespaces(&self) -> &BTreeSet<String> {
        &self.referenced_namespaces
    }

    /// The names of the types that the module declares, in registry spelling
    /// and without a namespace.
    ///
    /// Each container name is in the set. The variant names of each enum that
    /// has a variant with data are in the set too, because Kotlin and C# nest
    /// those variants as classes and records.
    #[must_use]
    pub const fn declared_type_names(&self) -> &BTreeSet<String> {
        &self.declared_type_names.names
    }

    /// Whether the `UpperCamelCase` form of one of the
    /// [`declared_type_names()`](Self::declared_type_names()) is `name`.
    #[cfg(any(feature = "typescript", feature = "csharp"))]
    pub(crate) fn declares_upper_camel(&self, name: &str) -> bool {
        self.declared_type_names.upper_camel.contains(name)
    }

    /// Whether the `UpperCamelCase` form of the name of a ROOT type in the
    /// [`registry_type_names()`](Self::registry_type_names()) is `name`.
    #[cfg(feature = "csharp")]
    pub(crate) fn has_upper_camel_root_type(&self, name: &str) -> bool {
        self.registry_type_names.upper_camel.contains(name)
    }

    /// Every container in the registry from which the module was split, in
    /// registry spelling. Unlike the names that [`is_enum`](Self::is_enum)
    /// takes, these names are not respelled.
    #[must_use]
    pub const fn registry_type_names(&self) -> &BTreeSet<QualifiedTypeName> {
        &self.registry_type_names.names
    }
}

/// Every type the formats of `registry` reference, in registry spelling.
#[cfg(any(
    feature = "swift",
    feature = "typescript",
    feature = "kotlin",
    feature = "csharp"
))]
pub(crate) fn registry_references(registry: &Registry) -> BTreeSet<QualifiedTypeName> {
    let mut names = BTreeSet::new();
    for format in registry.values() {
        format.visit(&mut |format| {
            if let Format::TypeName(name) = format {
                names.insert(name.clone());
            }
        });
    }
    names
}

/// Whether `serde` writes a value of the container `format` as a map or a
/// struct. `depth` stops a chain of newtype structs that refers to itself.
fn container_written_as_object(
    registry: &Registry,
    format: &ContainerFormat,
    depth: usize,
) -> bool {
    match format {
        ContainerFormat::UnitStruct(_)
        | ContainerFormat::Struct(..)
        | ContainerFormat::Enum(..) => true,
        ContainerFormat::TupleStruct(..) => false,
        // `serde` writes a newtype struct as the value that it wraps.
        ContainerFormat::NewTypeStruct(format, _) => match format.as_ref() {
            Format::Map { .. } | Format::Unit => true,
            Format::TypeName(name) => registry.get(name).is_none_or(|inner| {
                depth < registry.len() && container_written_as_object(registry, inner, depth + 1)
            }),
            _ => false,
        },
    }
}

/// Whether the container `format` is a newtype struct whose content can be
/// `null` in JSON: it wraps an option, or a newtype struct that can be `null`.
/// `depth` stops a chain of newtype structs that refers to itself.
fn newtype_can_be_null(registry: &Registry, format: &ContainerFormat, depth: usize) -> bool {
    let ContainerFormat::NewTypeStruct(inner, _) = format else {
        return false;
    };
    match inner.as_ref() {
        Format::Option(_) => true,
        Format::TypeName(name) => registry.get(name).is_some_and(|inner| {
            depth < registry.len() && newtype_can_be_null(registry, inner, depth + 1)
        }),
        _ => false,
    }
}

/// The unit variants of the container `format`, if it is an externally tagged
/// enum with a unit variant, or a newtype struct that wraps one. `depth` stops
/// a chain of newtype structs that refers to itself.
fn external_unit_variants(
    registry: &Registry,
    format: &ContainerFormat,
    depth: usize,
) -> Option<ExternalUnitVariants> {
    match format {
        ContainerFormat::Enum(EnumFormat {
            variants,
            tagging: EnumTagging::External,
            ..
        }) => {
            let names: Vec<String> = variants
                .values()
                .filter(|variant| matches!(variant.value, VariantFormat::Unit))
                .map(|variant| variant.name.clone())
                .collect();
            (!names.is_empty()).then(|| ExternalUnitVariants {
                names,
                all_unit: is_unit_only(format),
                newtypes: 0,
            })
        }
        ContainerFormat::NewTypeStruct(inner, _) if depth < registry.len() => {
            let Format::TypeName(name) = inner.as_ref() else {
                return None;
            };
            let variants = external_unit_variants(registry, registry.get(name)?, depth + 1)?;
            Some(ExternalUnitVariants {
                newtypes: variants.newtypes + 1,
                ..variants
            })
        }
        _ => None,
    }
}

/// The number of newtype structs in the chain from the container `format` to
/// `()`, if `format` is a newtype struct that wraps `()` directly or through a
/// chain of newtype structs. `depth` stops a chain of newtype structs that
/// refers to itself.
fn unit_newtypes(registry: &Registry, format: &ContainerFormat, depth: usize) -> Option<usize> {
    let ContainerFormat::NewTypeStruct(inner, _) = format else {
        return None;
    };
    match inner.as_ref() {
        Format::Unit => Some(1),
        Format::TypeName(name) if depth < registry.len() => {
            Some(unit_newtypes(registry, registry.get(name)?, depth + 1)? + 1)
        }
        _ => None,
    }
}

/// Returns `true` for an enum whose variants are all unit variants.
fn is_unit_only(format: &ContainerFormat) -> bool {
    super::shape::Shape::of_container(format).all_unit()
}

/// The settings of a generation run, in one value: the package name, the
/// output directory, external packages and Swift platforms.
///
/// Nothing in this crate takes a `Config`. Each language's `Installer` takes
/// the same settings through its own builder (`Installer::new`,
/// `external_packages` and, for Swift, `platforms`). `Config` is for a tool
/// built on this crate that configures several languages from one set of
/// settings, as Crux's type generation does: build one with
/// [`Config::builder`], then pass its fields to each installer.
#[derive(Clone, Debug, Default, Builder)]
#[builder(
    custom_constructor,
    create_empty = "empty",
    build_fn(private, name = "fallible_build")
)]
pub struct Config {
    /// The name of the package to generate.
    #[builder(setter(into))]
    pub package_name: String,
    /// The directory to generate the types in.
    #[builder(setter(into))]
    pub out_dir: PathBuf,
    /// External packages to reference.
    #[builder(default = vec![], setter(each(name = "reference")))]
    pub external_packages: Vec<ExternalPackage>,
    /// Swift only: the deployment targets the generated package declares.
    ///
    /// Each entry is a raw SPM platform expression — `".iOS(.v16)"` — and they
    /// are rendered in the order given as
    /// `platforms: [.iOS(.v16), .macOS(.v13)],`. Leave empty to omit the
    /// `platforms:` line, which leaves SPM on its own defaults.
    ///
    /// This is configuration rather than a plugin hook because the floor
    /// depends on the app the generated package is linked into, which no
    /// plugin can know.
    #[builder(default = vec![], setter(each(name = "platform", into)))]
    pub platforms: Vec<String>,
}

impl Config {
    pub fn builder(name: &str, out_dir: impl AsRef<Path>) -> ConfigBuilder {
        ConfigBuilder {
            package_name: Some(name.to_string()),
            out_dir: Some(out_dir.as_ref().to_path_buf()),
            ..ConfigBuilder::empty()
        }
    }
}

impl ConfigBuilder {
    /// # Panics
    /// If any required fields are not initialized.
    #[must_use]
    pub fn build(&self) -> Config {
        self.fallible_build()
            .expect("All required fields were initialized")
    }
}

/// Where an external package can be found.
#[derive(Debug, Clone, Serialize, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum PackageLocation {
    /// Either a local file path or, for Kotlin, a dot-separated package name.
    Path(String),
    /// The URL of a remote package.
    Url(String),
}

/// The path of the package that `url` names, without a suffix that is not
/// part of the name.
///
/// This function removes a `?` query and a `#` fragment, then trailing
/// slashes, then a `.git` suffix, in that order. The last segment of the
/// result is the name of the package.
#[cfg(any(feature = "kotlin", feature = "typescript"))]
pub(crate) fn package_url_path(url: &str) -> &str {
    let url = url.split(['?', '#']).next().unwrap_or_default();
    let url = url.trim_end_matches('/');
    url.strip_suffix(".git").unwrap_or(url)
}

/// A reference to a package that provides types from another namespace,
/// so the generator can emit the correct import statements.
#[derive(Debug, Clone, Serialize, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct ExternalPackage {
    /// The namespace as specified in `#[facet(fg::namespace = "namespace")]`.
    pub for_namespace: String,
    /// The location of the package.
    pub location: PackageLocation,
    /// An optional name. Its meaning depends on the language and on the
    /// [`location`](Self::location):
    ///
    /// | Language | [`PackageLocation::Path`] | [`PackageLocation::Url`] |
    /// | --- | --- | --- |
    /// | TypeScript | The module in the package. The import path is `for_namespace/module_name`. | Not used. The import path is the package name from the URL. |
    /// | C# | Not used. | The `NuGet` package ID. If it is `None`, the installer reads the ID from the URL. |
    /// | Kotlin | Not used. | Not used. |
    /// | Swift | Not used. | Not used. |
    ///
    /// One `ExternalPackage` can go to the TypeScript and the C# installers.
    /// For a `Url` package, TypeScript ignores this field, so that the `NuGet`
    /// package ID does not change the TypeScript import.
    pub module_name: Option<String>,
    /// An optional string to specify the version of a published package.
    pub version: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reflection::format::{Doc, EnumTagging, Named, QualifiedTypeName, VariantFormat};

    #[test]
    fn with_parent() {
        let root_package = "root";
        let child_package = "child";

        let root_config = CodeGeneratorConfig::new(root_package.to_string());

        let actual = root_config
            .with_parent(root_package)
            .module_name()
            .to_owned();
        let expected = root_package;
        assert_eq!(&actual, expected);

        let actual = CodeGeneratorConfig::new(child_package.to_string())
            .with_parent(root_package)
            .module_name()
            .to_owned();
        let expected = format!("{root_package}.{child_package}");
        assert_eq!(&actual, &expected);
    }

    #[test]
    fn declared_type_names_includes_variants_of_data_carrying_enums_only() {
        let mut variants = BTreeMap::new();
        variants.insert(
            0u32,
            Named::new(&VariantFormat::Unit, "UnitOnly".to_string()),
        );
        let unit_enum = ContainerFormat::Enum(EnumFormat {
            variants,
            tagging: EnumTagging::External,
            doc: Doc::default(),
        });

        let mut variants = BTreeMap::new();
        variants.insert(0u32, Named::new(&VariantFormat::Unit, "Err".to_string()));
        variants.insert(
            1u32,
            Named::new(
                &VariantFormat::NewType(Box::new(Format::Str)),
                "Ok".to_string(),
            ),
        );
        let data_enum = ContainerFormat::Enum(EnumFormat {
            variants,
            tagging: EnumTagging::External,
            doc: Doc::default(),
        });

        let mut registry = Registry::new();
        registry.insert(
            QualifiedTypeName {
                namespace: Namespace::Root,
                name: "Set".to_string(),
            },
            ContainerFormat::UnitStruct(Doc::default()),
        );
        registry.insert(
            QualifiedTypeName {
                namespace: Namespace::Root,
                name: "UnitEnum".to_string(),
            },
            unit_enum,
        );
        registry.insert(
            QualifiedTypeName {
                namespace: Namespace::Root,
                name: "DataEnum".to_string(),
            },
            data_enum,
        );

        let mut config = CodeGeneratorConfig::new("test".to_string());
        config.update_from(&registry);

        let names: Vec<&str> = config
            .declared_type_names()
            .iter()
            .map(String::as_str)
            .collect();
        // Container names, plus the variants of the data-carrying enum — but
        // not `UnitOnly`, which becomes an enum constant rather than a type.
        assert_eq!(names, ["DataEnum", "Err", "Ok", "Set", "UnitEnum"]);
    }

    #[test]
    fn accessors_read_the_derived_sets() {
        let other_status = QualifiedTypeName::namespaced("other".to_string(), "Status".to_string());
        let item = QualifiedTypeName::root("Item".to_string());
        let registry = Registry::from([(
            item.clone(),
            ContainerFormat::Struct(
                vec![
                    Named::new(&Format::Uuid, "id".to_string()),
                    Named::new(&Format::Seq(Box::new(Format::U32)), "counts".to_string()),
                    Named::new(&Format::TypeName(other_status), "status".to_string()),
                ],
                Doc::default(),
            ),
        )]);

        let mut config = CodeGeneratorConfig::new("test".to_string());
        config.indent = IndentConfig::Tab;
        config.update_from(&registry);

        assert!(config.has_feature(Feature::Uuid));
        assert!(config.has_feature(Feature::ListOfT));
        assert!(!config.has_feature(Feature::MapOfT));
        assert_eq!(config.features(), &config.features);
        assert!(matches!(config.indent(), IndentConfig::Tab));
        assert_eq!(
            config.used_format_types().iter().collect::<Vec<_>>(),
            ["seq", "uint32", "uuid"]
        );
        assert_eq!(
            config.referenced_namespaces().iter().collect::<Vec<_>>(),
            ["other"]
        );
        assert_eq!(
            config.declared_type_names().iter().collect::<Vec<_>>(),
            ["Item"]
        );
        assert_eq!(
            config.registry_type_names().iter().collect::<Vec<_>>(),
            [&item]
        );
    }

    fn unit_enum() -> ContainerFormat {
        let mut variants = BTreeMap::new();
        variants.insert(0u32, Named::new(&VariantFormat::Unit, "On".to_string()));
        ContainerFormat::Enum(EnumFormat {
            variants,
            tagging: EnumTagging::External,
            doc: Doc::default(),
        })
    }

    #[test]
    fn split_tells_every_module_about_the_enums_of_the_others() {
        let kit_presence = QualifiedTypeName::namespaced("kit".to_string(), "Presence".to_string());
        let root_presence = QualifiedTypeName::root("Presence".to_string());

        let mut registry = Registry::new();
        registry.insert(kit_presence.clone(), unit_enum());
        registry.insert(
            root_presence.clone(),
            ContainerFormat::UnitStruct(Doc::default()),
        );

        let modules = crate::generation::module::split("root", &registry);
        let root = modules
            .keys()
            .find(|module| module.config().module_name() == "root")
            .unwrap()
            .config();

        assert!(root.is_enum(&kit_presence));
        assert!(root.is_unit_enum(&kit_presence));
        // The same name in another namespace is a different type.
        assert!(!root.is_enum(&root_presence));
    }

    #[test]
    fn requalified_enum_names_defer_to_the_module_s_own_types() {
        let kit_presence = QualifiedTypeName::namespaced("kit".to_string(), "Presence".to_string());
        let root_presence = QualifiedTypeName::root("Presence".to_string());

        // A ROOT enum, and a struct of the same name in the module being
        // generated, whose references are respelled bare like ROOT ones.
        let mut local = Registry::new();
        local.insert(kit_presence, ContainerFormat::UnitStruct(Doc::default()));
        let mut config = CodeGeneratorConfig::new("kit".to_string());
        config.index_types(&Registry::from([(root_presence.clone(), unit_enum())]));
        config.update_from(&local);

        config.requalify_enums(&local, |config, name| match &name.namespace {
            Namespace::Named(namespace) if namespace == config.module_name() => {
                QualifiedTypeName::root(name.name.clone())
            }
            _ => name.clone(),
        });

        // A bare `Presence` in this module means the local struct.
        assert!(!config.is_enum(&root_presence));
        assert!(!config.is_unit_enum(&root_presence));
    }

    #[test]
    fn written_as_object_follows_newtype_structs_through_the_registry() {
        let name = |name: &str| QualifiedTypeName::root(name.to_string());
        let kit = |name: &str| QualifiedTypeName::namespaced("kit".to_string(), name.to_string());
        let newtype =
            |format: Format| ContainerFormat::NewTypeStruct(Box::new(format), Doc::default());
        let to = |name: QualifiedTypeName| newtype(Format::TypeName(name));
        let map = Format::Map {
            key: Box::new(Format::Str),
            value: Box::new(Format::U8),
        };

        let registry = Registry::from([
            (
                name("Fields"),
                ContainerFormat::Struct(vec![], Doc::default()),
            ),
            (name("Unit"), ContainerFormat::UnitStruct(Doc::default())),
            (name("Enum"), unit_enum()),
            (
                kit("Tuple"),
                ContainerFormat::TupleStruct(vec![Format::U8], Doc::default()),
            ),
            (name("OverPrimitive"), newtype(Format::U8)),
            (
                name("OverOption"),
                newtype(Format::Option(Box::new(Format::U8))),
            ),
            (name("OverMap"), newtype(map)),
            (name("OverFields"), to(name("Fields"))),
            (name("OverOverFields"), to(name("OverFields"))),
            (name("OverTuple"), to(kit("Tuple"))),
            (name("OverOverPrimitive"), to(name("OverPrimitive"))),
            (name("OverMissing"), to(name("Missing"))),
            (name("Loop"), to(name("Loop"))),
        ]);
        let mut config = CodeGeneratorConfig::new("test".to_string());
        config.index_types(&registry);

        let objects: Vec<_> = registry
            .keys()
            .filter(|name| config.is_written_as_object(name))
            .map(|name| name.name.as_str())
            .collect();
        assert_eq!(
            objects,
            [
                "Enum",
                "Fields",
                "OverFields",
                "OverMap",
                "OverMissing",
                "OverOverFields",
                "Unit"
            ]
        );
        // A name that the registry does not declare keeps the accept.
        assert!(config.is_written_as_object(&name("Missing")));
    }

    #[test]
    fn nullable_newtypes_follow_newtype_structs_through_the_registry() {
        let name = |name: &str| QualifiedTypeName::root(name.to_string());
        let newtype =
            |format: Format| ContainerFormat::NewTypeStruct(Box::new(format), Doc::default());
        let to = |name: QualifiedTypeName| newtype(Format::TypeName(name));
        let option = |format: Format| Format::Option(Box::new(format));

        let registry = Registry::from([
            (name("OverOption"), newtype(option(Format::Str))),
            (name("OverOverOption"), to(name("OverOption"))),
            (name("OverPrimitive"), newtype(Format::U8)),
            (
                name("OverSeq"),
                newtype(Format::Seq(Box::new(option(Format::U8)))),
            ),
            (name("OverMissing"), to(name("Missing"))),
            (name("Loop"), to(name("Loop"))),
            (
                name("Struct"),
                ContainerFormat::Struct(vec![], Doc::default()),
            ),
        ]);
        let mut config = CodeGeneratorConfig::new("test".to_string());
        config.index_types(&registry);

        let nullable: Vec<_> = registry
            .keys()
            .filter(|name| config.is_nullable_newtype(name))
            .map(|name| name.name.as_str())
            .collect();
        assert_eq!(nullable, ["OverOption", "OverOverOption"]);
    }

    #[test]
    fn external_unit_variants_lists_the_unit_variants_of_externally_tagged_enums() {
        let name = |name: &str| QualifiedTypeName::root(name.to_string());
        let variants = |tagging| {
            let mut variants = BTreeMap::new();
            variants.insert(0u32, Named::new(&VariantFormat::Unit, "Plain".to_string()));
            variants.insert(
                1u32,
                Named::new(
                    &VariantFormat::NewType(Box::new(Format::U8)),
                    "Wrapped".to_string(),
                ),
            );
            variants.insert(2u32, Named::new(&VariantFormat::Unit, "Other".to_string()));
            ContainerFormat::Enum(EnumFormat {
                variants,
                tagging,
                doc: Doc::default(),
            })
        };
        let mut data_only = BTreeMap::new();
        data_only.insert(
            0u32,
            Named::new(
                &VariantFormat::NewType(Box::new(Format::U8)),
                "Wrapped".to_string(),
            ),
        );

        let registry = Registry::from([
            (name("External"), variants(EnumTagging::External)),
            (
                name("Internal"),
                variants(EnumTagging::Internal {
                    tag: "type".to_string(),
                }),
            ),
            (
                name("DataOnly"),
                ContainerFormat::Enum(EnumFormat {
                    variants: data_only,
                    tagging: EnumTagging::External,
                    doc: Doc::default(),
                }),
            ),
        ]);
        let mut config = CodeGeneratorConfig::new("test".to_string());
        config.index_types(&registry);

        assert_eq!(
            config.external_unit_variants(&name("External")),
            Some(&ExternalUnitVariants {
                names: vec!["Plain".to_string(), "Other".to_string()],
                all_unit: false,
                newtypes: 0,
            })
        );
        assert_eq!(config.external_unit_variants(&name("Internal")), None);
        assert_eq!(config.external_unit_variants(&name("DataOnly")), None);
    }

    #[test]
    fn external_unit_variants_looks_through_newtype_structs() {
        let name = |name: &str| QualifiedTypeName::root(name.to_string());
        let newtype = |inner: &str| {
            ContainerFormat::NewTypeStruct(Box::new(Format::TypeName(name(inner))), Doc::default())
        };
        let mut all_unit = BTreeMap::new();
        all_unit.insert(0u32, Named::new(&VariantFormat::Unit, "Low".to_string()));
        all_unit.insert(1u32, Named::new(&VariantFormat::Unit, "High".to_string()));
        let mut mixed = BTreeMap::new();
        mixed.insert(0u32, Named::new(&VariantFormat::Unit, "Plain".to_string()));
        mixed.insert(
            1u32,
            Named::new(
                &VariantFormat::NewType(Box::new(Format::U8)),
                "Wrapped".to_string(),
            ),
        );

        let registry = Registry::from([
            (
                name("AllUnit"),
                ContainerFormat::Enum(EnumFormat {
                    variants: all_unit,
                    tagging: EnumTagging::External,
                    doc: Doc::default(),
                }),
            ),
            (
                name("External"),
                ContainerFormat::Enum(EnumFormat {
                    variants: mixed,
                    tagging: EnumTagging::External,
                    doc: Doc::default(),
                }),
            ),
            (name("OverAllUnit"), newtype("AllUnit")),
            (name("OverExternal"), newtype("External")),
            (name("OverOverExternal"), newtype("OverExternal")),
            (name("SelfRef"), newtype("SelfRef")),
            (name("Missing"), newtype("NotInRegistry")),
            (
                name("Primitive"),
                ContainerFormat::NewTypeStruct(Box::new(Format::U8), Doc::default()),
            ),
        ]);
        let mut config = CodeGeneratorConfig::new("test".to_string());
        config.index_types(&registry);

        let plain = vec!["Plain".to_string()];
        assert_eq!(
            config.external_unit_variants(&name("OverExternal")),
            Some(&ExternalUnitVariants {
                names: plain.clone(),
                all_unit: false,
                newtypes: 1,
            })
        );
        assert_eq!(
            config.external_unit_variants(&name("OverOverExternal")),
            Some(&ExternalUnitVariants {
                names: plain,
                all_unit: false,
                newtypes: 2,
            })
        );
        assert_eq!(
            config.external_unit_variants(&name("OverAllUnit")),
            Some(&ExternalUnitVariants {
                names: vec!["Low".to_string(), "High".to_string()],
                all_unit: true,
                newtypes: 1,
            })
        );
        // The depth guard stops a chain that refers to itself.
        assert_eq!(config.external_unit_variants(&name("SelfRef")), None);
        assert_eq!(config.external_unit_variants(&name("Missing")), None);
        assert_eq!(config.external_unit_variants(&name("Primitive")), None);
    }

    #[test]
    fn requalified_object_names_defer_to_the_module_s_own_types() {
        let kit_wrapper = QualifiedTypeName::namespaced("kit".to_string(), "Wrapper".to_string());
        let root_wrapper = QualifiedTypeName::root("Wrapper".to_string());

        // A ROOT tuple struct, and a struct of the same name in the module
        // being generated, whose references are respelled bare like ROOT ones.
        let mut local = Registry::new();
        local.insert(kit_wrapper, ContainerFormat::UnitStruct(Doc::default()));
        let mut config = CodeGeneratorConfig::new("kit".to_string());
        config.index_types(&Registry::from([(
            root_wrapper.clone(),
            ContainerFormat::TupleStruct(vec![Format::U8], Doc::default()),
        )]));
        config.update_from(&local);
        assert!(!config.is_written_as_object(&root_wrapper));

        config.requalify_enums(&local, |config, name| match &name.namespace {
            Namespace::Named(namespace) if namespace == config.module_name() => {
                QualifiedTypeName::root(name.name.clone())
            }
            _ => name.clone(),
        });

        // A bare `Wrapper` in this module means the local struct.
        assert!(config.is_written_as_object(&root_wrapper));
    }

    #[test]
    fn config_builder_populates_external_packages() {
        let config = Config::builder("MyPackage", "/tmp/out")
            .reference(ExternalPackage {
                for_namespace: "serde".to_string(),
                location: PackageLocation::Path("../Serde".to_string()),
                module_name: None,
                version: None,
            })
            .reference(ExternalPackage {
                for_namespace: "other".to_string(),
                location: PackageLocation::Path("../Other".to_string()),
                module_name: None,
                version: None,
            })
            .build();

        assert_eq!(config.external_packages.len(), 2);
        assert_eq!(config.external_packages[0].for_namespace, "serde");
        assert_eq!(config.external_packages[1].for_namespace, "other");
    }

    #[test]
    fn config_builder_defaults_external_packages_to_empty() {
        let config = Config::builder("MyPackage", "/tmp/out").build();
        assert_eq!(config.external_packages, Vec::<ExternalPackage>::new());
    }

    #[test]
    fn config_builder_populates_platforms_in_order() {
        let config = Config::builder("MyPackage", "/tmp/out")
            .platform(".iOS(.v16)")
            .platform(".macOS(.v13)")
            .build();

        assert_eq!(config.platforms, vec![".iOS(.v16)", ".macOS(.v13)"]);
    }

    #[test]
    fn config_builder_defaults_platforms_to_empty() {
        let config = Config::builder("MyPackage", "/tmp/out").build();
        assert_eq!(config.platforms, Vec::<String>::new());
    }

    #[test]
    fn config_clones_and_prints_with_debug() {
        let config = Config::builder("MyPackage", "/tmp/out")
            .platform(".iOS(.v16)")
            .build();
        let copy = config.clone();

        assert_eq!(copy.package_name, "MyPackage");
        assert_eq!(copy.platforms, config.platforms);
        assert!(format!("{copy:?}").starts_with("Config { package_name: \"MyPackage\""));
    }

    #[test]
    fn an_invalid_input_error_converts_to_invalid() {
        let error = invalid("two types are `Thing`").into_io();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
        assert_eq!(error.to_string(), "two types are `Thing`");

        let error = GenerationError::from(error);
        let GenerationError::Invalid(message) = &error else {
            panic!("expected an invalid-input error, got {error:?}");
        };
        assert_eq!(message, "two types are `Thing`");
        assert_eq!(error.to_string(), "two types are `Thing`");
    }

    #[test]
    fn another_io_error_stays_io() {
        for error in [
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "not marked"),
            std::io::Error::other("write failed"),
            std::io::Error::from(std::io::ErrorKind::NotFound),
        ] {
            let kind = error.kind();
            let error = GenerationError::from(error);
            let GenerationError::Io(error) = error else {
                panic!("expected an I/O error, got {error:?}");
            };
            assert_eq!(error.kind(), kind);
        }
    }

    #[test]
    fn a_generation_error_keeps_its_variant_through_an_io_error() {
        let json = || serde_json::from_str::<u32>("no").unwrap_err();
        for (error, kind) in [
            (
                GenerationError::Invalid("bad input".to_string()),
                std::io::ErrorKind::InvalidInput,
            ),
            (
                GenerationError::Io(std::io::ErrorKind::NotFound.into()),
                std::io::ErrorKind::NotFound,
            ),
            (GenerationError::Json(json()), std::io::ErrorKind::Other),
        ] {
            let (debug, message) = (format!("{error:?}"), error.to_string());
            let error = error.into_io();
            assert_eq!(error.kind(), kind);
            assert_eq!(error.to_string(), message);
            assert_eq!(format!("{:?}", GenerationError::from(error)), debug);
        }
    }

    #[test]
    fn the_question_mark_operator_converts_an_invalid_input_error() {
        fn check() -> std::io::Result<()> {
            Err(invalid("bad input").into_io())
        }
        fn generate() -> Result<(), GenerationError> {
            check()?;
            Ok(())
        }
        assert!(
            matches!(generate(), Err(GenerationError::Invalid(message)) if message == "bad input")
        );
    }
}
