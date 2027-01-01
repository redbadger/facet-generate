//! Type reflection engine — extracts Rust type metadata into a language-neutral [`Registry`].
//!
//! Uses the [`facet`] crate's compile-time `Shape` descriptors to walk type graphs recursively.
//! Each struct or enum becomes a [`ContainerFormat`] entry in the registry. The shape of each
//! field, variant, or nested value is described by a [`Format`].
//!
//! A "format" is an AST node describing a type's serialization shape — how it would be laid out
//! on the wire. [`ContainerFormat`] describes named, top-level types (unit structs, newtype
//! structs, structs with fields, and enums with variants). Each container is composed of
//! [`Format`] nodes, which describe the value types within: primitives, options, sequences,
//! maps, tuples, and references to other containers via `Format::TypeName`.
//!
//! The main entry point is [`RegistryBuilder`], which provides a builder-pattern API:
//!
//! ```ignore
//! let registry = RegistryBuilder::new()
//!     .add_type::<MyStruct>()?
//!     .add_type::<MyEnum>()?
//!     .build()?;
//! ```
//!
//! Key responsibilities:
//! - Mapping `facet` shapes (structs, enums, primitives, sequences, maps, pointers) to `Format` AST nodes
//! - Resolving generic types (`Option`, `Vec`, `HashMap`, `Arc`, `Box`, etc.) into their format equivalents
//! - Handling transparent wrappers and newtypes
//! - Giving each type one home namespace: its own `fg::namespace`, else the namespace of the
//!   type or field that holds it, kept on a stack during the walk
//! - Detecting conflicts: a generic type instantiated with different type parameters, two
//!   different Rust types that would generate the same name in the same namespace, or one type
//!   reached in two namespaces

pub mod format;
#[cfg(test)]
pub mod regression_tests;

use std::{
    collections::{BTreeMap, HashMap, hash_map::Entry},
    string::ToString,
    sync::LazyLock,
};

use facet::{
    ArrayDef, ConstTypeId, DeclId, Def, EnumType, Facet, Field, FieldFlags, KnownPointer,
    NumericType, PointerDef, PointerType, PrimitiveType, Shape, StructKind, StructType,
    TextualType, Type, UserType, Variant,
};
use regex::Regex;

use crate as fg;
use crate::{Registry, error::Error};

use format::{
    ContainerFormat, EnumFormat, EnumTagging, Format, FormatHolder, Named, Namespace,
    QualifiedTypeName, VariantFormat,
};

const SUPPORTED_GENERIC_TYPES: [&str; 10] = [
    "Arc", "Rc", "Box", "Option", "Vec", "HashMap", "HashSet", "BTreeMap", "BTreeSet", "DateTime",
];

/// The Rust type that owns a generated name.
///
/// Two different Rust types can generate the same [`QualifiedTypeName`], so the identity of the
/// type that got there first is kept alongside the name, both to recognise recursion back into
/// the same type and to name the offender when a second type claims the name.
#[derive(Debug)]
struct Claim {
    id: ConstTypeId,
    rust_path: String,
}

/// The Rust path of a type, for use in error messages.
///
/// Derived types carry their module path; primitives and foreign types do not, and are named by
/// their `Display` alone.
fn rust_path(shape: &Shape) -> String {
    shape
        .module_path
        .map_or_else(|| shape.to_string(), |path| format!("{path}::{shape}"))
}

/// The [`Error::TwoNamespaces`] for `shape`, generated as `type_name` in namespaces `a` and `b`.
///
/// The two namespaces are sorted, so the error does not depend on the order of the reaches.
fn two_namespaces(shape: &Shape, type_name: String, a: Namespace, b: Namespace) -> Error {
    let mut namespaces = [a, b];
    namespaces.sort();
    let [first, second] = namespaces;
    Error::TwoNamespaces {
        type_name,
        rust_path: rust_path(shape),
        first: first.to_string(),
        second: second.to_string(),
    }
}

/// The name of `shape`, a container with the name `own` from [`get_name`], when it has a pin to
/// `pin`.
///
/// A pin acts as the type's own namespace, so a `type_tag` keeps its ROOT name.
fn pinned_name(shape: &Shape, own: QualifiedTypeName, pin: &Namespace) -> QualifiedTypeName {
    if shape.type_tag.is_some() {
        own
    } else {
        QualifiedTypeName {
            namespace: pin.clone(),
            name: own.name,
        }
    }
}

/// Whether `shape` is `PhantomData<T>`, for any `T`.
///
/// facet gives `PhantomData` as a unit struct, but serde writes it as a unit, as it writes `()`
/// (`null` in JSON, no bytes in Bincode). So a reference to it is a [`Format::Unit`], and the
/// registry has no `PhantomData` container (#336).
fn is_phantom_data(shape: &Shape) -> bool {
    shape.type_identifier == "PhantomData" && shape.module_path == Some("core::marker")
}

/// The container, or enum variant, that a field belongs to, for use in error messages.
#[derive(Clone, Copy)]
struct FieldOwner<'a> {
    shape: &'a Shape,
    variant: Option<&'a Variant>,
}

impl<'a> FieldOwner<'a> {
    const fn of(shape: &'a Shape) -> Self {
        Self {
            shape,
            variant: None,
        }
    }

    const fn variant(shape: &'a Shape, variant: &'a Variant) -> Self {
        Self {
            shape,
            variant: Some(variant),
        }
    }
}

impl std::fmt::Display for FieldOwner<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.variant {
            Some(variant) => write!(f, "{}::{}", self.shape, variant.name),
            None => write!(f, "{}", self.shape),
        }
    }
}

/// The position of a field in its container or enum variant.
///
/// The positions make the format of a field in different ways. See
/// [`RegistryBuilder::field_value`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum FieldPosition {
    /// A field of a struct with named fields.
    Struct,
    /// A field of a tuple struct with zero fields or more than one field.
    TupleStruct,
    /// The one field of a newtype struct.
    NewTypeStruct,
    /// A field of a struct variant.
    StructVariant,
    /// A field of a tuple variant with more than one field.
    TupleVariant,
    /// The one field of a newtype variant.
    NewTypeVariant,
}

impl FieldPosition {
    /// Whether `#[facet(skip)]` leaves a field at this position out.
    ///
    /// The one field of a newtype struct does not obey `skip`. When serde serializes a newtype
    /// struct, it ignores `#[serde(skip)]` on the field and writes the field. The generated code
    /// does the same.
    const fn obeys_skip(self) -> bool {
        !matches!(self, Self::NewTypeStruct)
    }
}

/// The message of the [`Error::ReflectionError`] for a newtype struct whose one field is
/// `#[facet(opaque)]`.
const OPAQUE_NEWTYPE_FIELD: &str = "the one field of the newtype struct is `#[facet(opaque)]`, \
    so the struct has no type to generate. serde always writes the field of a newtype struct, so \
    the generated type can't leave it out. Mark the field `#[facet(opaque, proxy = T)]` to \
    generate it as `T`, where `T` implements `Facet` and matches what serde writes. Or change the \
    field to a type that can be generated. Or, to keep the struct out of the registry, mark each \
    field that holds it `#[facet(skip)]`";

/// The type a shape is generated as.
///
/// A transparent wrapper is generated as the type it wraps, under that type's name, so the two
/// share an identity here — however long the chain of wrappers. Any other shape is its own.
fn generated_shape(mut shape: &Shape) -> &Shape {
    while let Some(inner) = transparent_inner(shape) {
        shape = inner;
    }
    shape
}

/// The type a chain of transparent wrappers is generated as, with the `fg::namespace` of the
/// innermost wrapper that has one, if any.
///
/// A shape that is not a transparent wrapper is returned as it is, with no namespace.
///
/// # Errors
/// [`Error::NamespaceOnTransparentField`] if the field of a wrapper has an `fg::namespace`.
/// Reflection never visits that field as a field, so the attribute would have no effect.
fn strip_transparent(mut shape: &Shape) -> Result<(&Shape, Option<Namespace>), Error> {
    let mut namespace = None;
    while let Some(inner) = transparent_inner(shape) {
        if let Type::User(UserType::Struct(struct_type)) = &shape.ty
            && struct_type
                .fields
                .iter()
                .any(|field| field.attributes.iter().any(is_namespace_attr))
        {
            return Err(Error::NamespaceOnTransparentField {
                wrapper: shape.to_string(),
            });
        }
        if let Some(wrapper) = extract_namespace_from_shape(shape)? {
            namespace = Some(wrapper);
        }
        shape = inner;
    }
    Ok((shape, namespace))
}

/// The bridge between `facet` compile-time type metadata and the [`Registry`] consumed by
/// code generators.
///
/// Types are added with [`add_type`](Self::add_type), which recursively reflects the type and
/// all types reachable from its fields and variants. The builder tracks which types have already
/// been processed to avoid duplicates, and detects conflicts: a generic type instantiated with
/// different type parameters, or two different Rust types that would generate the same name in
/// the same namespace.
#[derive(Debug, Default)]
pub struct RegistryBuilder {
    registry: Registry,
    processed: HashMap<QualifiedTypeName, Claim>,
    /// The name of each type that the builder reached, with its home namespace and any rename.
    /// The key is the id of the type as generated (see [`generated_shape`]). See
    /// [`Self::home_name`].
    names: HashMap<ConstTypeId, QualifiedTypeName>,
    generic_type_params: BTreeMap<DeclId, String>,
    /// The namespace that an unannotated type takes when the walk reaches it. The top is the
    /// namespace of the field, of the container or of the transparent wrapper being walked. If
    /// the stack is empty, the namespace is ROOT.
    namespace_stack: Vec<Namespace>,
    /// The namespace that [`Self::pin_type_in`] gave each type. The key is the id of the type as
    /// generated (see [`generated_shape`]).
    pins: HashMap<ConstTypeId, Namespace>,
}

impl RegistryBuilder {
    /// Creates an empty builder. Add types with [`add_type`](Self::add_type),
    /// then call [`build`](Self::build).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds the registry from the current state.
    ///
    /// # Errors
    /// Will return [`Error::DanglingTypeReference`] if a type reference names no registered
    /// container. Reflection makes no such reference, so this error is a bug in
    /// `facet_generate`.
    pub fn build(self) -> Result<Registry, Error> {
        check_references(&self.registry)?;

        Ok(self.registry)
    }

    /// Puts `format` in the registry as `name`, with no reflection and no checks. Tests use it
    /// to make a registry that reflection can't make.
    #[cfg(test)]
    pub(crate) fn insert_container(&mut self, name: QualifiedTypeName, format: ContainerFormat) {
        self.registry.insert(name, format);
    }

    /// Reflect a type into the registry, as a type that ROOT reaches.
    ///
    /// If `T` has no `#[facet(fg::namespace)]` of its own, it goes in ROOT. Each type has one
    /// namespace (its home). An unannotated type that `T` reaches takes the namespace of the
    /// type or field that holds it. To add a type in a named namespace, use
    /// [`add_type_in`](Self::add_type_in).
    ///
    /// # Errors
    /// Will return an error if:
    /// * there is a problem building the registry,
    /// * a generic type is used with two sets of type arguments
    ///   ([`Error::UnsupportedGenericType`]),
    /// * an integer type has no fixed size ([`Error::LayoutUnsized`]),
    /// * a type is reached in two namespaces ([`Error::TwoNamespaces`]),
    /// * namespaces have invalid names, or
    /// * attributes are malformed.
    pub fn add_type<'a, T: Facet<'a>>(mut self) -> Result<Self, Error> {
        self.register_reachable(T::SHAPE)?;
        Ok(self)
    }

    /// Reflect a type into the registry, as a type that `namespace` reaches.
    ///
    /// This is [`add_type`](Self::add_type), but an unannotated `T` goes in `namespace`, not in
    /// ROOT. So the unannotated types that `T` reaches also go in `namespace`. Use it for a
    /// type that only a type in `namespace` refers to, so that the type has the same home in
    /// each order of `add_type`. A type with its own `#[facet(fg::namespace)]` keeps its own
    /// namespace.
    ///
    /// `namespace` can be a [`Namespace`], a `&str` or a `String`. A string gives
    /// [`Namespace::Named`].
    ///
    /// **Rust**
    /// ```rust
    /// use facet::Facet;
    /// use facet_generate::reflection::{
    ///     RegistryBuilder,
    ///     format::{Format, QualifiedTypeName},
    /// };
    ///
    /// #[derive(Facet)]
    /// struct Request {
    ///     id: u32,
    /// }
    ///
    /// #[derive(Facet)]
    /// #[facet(facet_generate::namespace = "api")]
    /// #[repr(C)]
    /// enum Effect {
    ///     Send(Request),
    /// }
    ///
    /// let builder = RegistryBuilder::new()
    ///     .add_type_in::<Request>("api")?
    ///     .add_type::<Effect>()?;
    /// let api_request = QualifiedTypeName::namespaced("api".to_string(), "Request".to_string());
    /// assert_eq!(builder.format_of::<Request>()?, Format::TypeName(api_request));
    /// # Ok::<(), facet_generate::error::Error>(())
    /// ```
    ///
    /// # Errors
    /// The same errors as [`add_type`](Self::add_type). If `T` was already reached in a
    /// different namespace, the error is [`Error::TwoNamespaces`]. If `namespace` is a named
    /// namespace with a name that is not a valid identifier, the error is
    /// [`Error::InvalidNamespaceIdentifier`]. The rule is the same as for
    /// `#[facet(fg::namespace = "...")]`, and an empty name is not valid.
    pub fn add_type_in<'a, T: Facet<'a>>(
        mut self,
        namespace: impl Into<Namespace>,
    ) -> Result<Self, Error> {
        let namespace = namespace.into();
        if let Namespace::Named(name) = &namespace {
            check_namespace_identifier(name, &T::SHAPE)?;
        }
        self.namespace_stack.push(namespace);
        self.register_reachable(T::SHAPE)?;
        self.namespace_stack.pop();
        Ok(self)
    }

    /// Pins the home namespace of each struct or enum that `T` holds to `namespace`, but does not
    /// add a type to the registry.
    ///
    /// The pin applies to the types that a field of type `T` refers to. These are the types that
    /// `#[facet(fg::namespace = "...")]` on such a field puts in its namespace. If `T` is a struct
    /// or an enum, the pin applies to `T`. Otherwise, the pin goes through `Option`, collections,
    /// maps (keys and values), arrays, tuples, pointers such as `Box` and `Arc`, and transparent
    /// wrappers, at any depth. So `pin_type_in::<Vec<Option<(A, B)>>>` pins `A` and `B`. The pin
    /// does not go into the fields of a struct or an enum.
    ///
    /// A pin has the same effect on a type as a `#[facet(fg::namespace = "...")]` on the type.
    /// Use it for a type that you cannot annotate. An unannotated pinned type goes in `namespace`
    /// from every field that holds it, including a field of a type in ROOT and a field with its
    /// own `fg::namespace`. The unannotated types that it reaches go in `namespace` too. A pin also
    /// wins over the namespace that [`add_type`](Self::add_type) and
    /// [`add_type_in`](Self::add_type_in) give, and over the `fg::namespace` of a transparent
    /// wrapper that holds the type.
    ///
    /// Pin a type before you add a type that reaches it. If a type has its own `fg::namespace`, a
    /// pin to the same namespace is accepted and records nothing. A pin to a different namespace
    /// is an error. The `fg::namespace` of a transparent wrapper in `T` counts as the own
    /// `fg::namespace` of the type that it wraps. A pin on a generic type applies to that one set
    /// of type arguments.
    ///
    /// The call checks each type before it records a pin. So if the call fails, it records
    /// nothing.
    ///
    /// `namespace` can be a [`Namespace`], a `&str` or a `String`. A string gives
    /// [`Namespace::Named`].
    ///
    /// **Rust**
    /// ```rust
    /// use facet::Facet;
    /// use facet_generate::reflection::{
    ///     RegistryBuilder,
    ///     format::{Format, QualifiedTypeName},
    /// };
    ///
    /// #[derive(Facet)]
    /// struct Account {
    ///     id: u32,
    /// }
    ///
    /// #[derive(Facet)]
    /// struct Model {
    ///     account: Account,
    /// }
    ///
    /// let builder = RegistryBuilder::new()
    ///     .pin_type_in::<Account>("account")?
    ///     .add_type::<Model>()?;
    /// let account = QualifiedTypeName::namespaced("account".to_string(), "Account".to_string());
    /// assert_eq!(builder.format_of::<Account>()?, Format::TypeName(account));
    /// # Ok::<(), facet_generate::error::Error>(())
    /// ```
    ///
    /// # Errors
    /// * [`Error::TwoNamespaces`] if a type that `T` holds has its own `fg::namespace` with a
    ///   different namespace, already has a pin to a different namespace, or was already reached
    ///   in a different namespace.
    /// * [`Error::NothingToPin`] if `T` doesn't hold a struct or an enum at all, such as `()`,
    ///   `u32`, `String` or `Vec<u8>`.
    /// * [`Error::InvalidNamespaceIdentifier`] if `namespace` is a named namespace with a name that
    ///   is not a valid identifier. The rule is the same as for `#[facet(fg::namespace = "...")]`,
    ///   and an empty name is not valid.
    /// * The errors of [`format_of`](Self::format_of) for a type that can't be reflected, and the
    ///   errors of [`add_type`](Self::add_type) for malformed attributes.
    pub fn pin_type_in<'a, T: Facet<'a>>(
        mut self,
        namespace: impl Into<Namespace>,
    ) -> Result<Self, Error> {
        let namespace = namespace.into();
        if let Namespace::Named(name) = &namespace {
            check_namespace_identifier(name, &T::SHAPE)?;
        }
        // Check each struct or enum that `T` holds before any pin is recorded, so that a call
        // that fails records nothing. The walk is the one that names the types of a field.
        let mut targets = vec![];
        let mut holds_a_type = false;
        reference_format(T::SHAPE, None, &mut |shape, wrapper| {
            holds_a_type = true;
            let own = get_name(shape)?;
            // The namespace that `T` gives the type by attributes: the type's own
            // `fg::namespace`, else that of the innermost wrapper in `T` that has one. A pin can
            // only agree with it, and then records nothing.
            if let Some(fixed) = extract_namespace_from_shape(shape)?.or_else(|| wrapper.cloned()) {
                if fixed != namespace {
                    return Err(two_namespaces(shape, own.name, fixed, namespace.clone()));
                }
                return Ok(own);
            }
            if let Some(pin) = self.pins.get(&shape.id)
                && *pin != namespace
            {
                return Err(two_namespaces(
                    shape,
                    own.name,
                    pin.clone(),
                    namespace.clone(),
                ));
            }
            // An earlier reach of the type gave its fields the namespace of its name. So the pin
            // must give that name and that namespace.
            let name = pinned_name(shape, own, &namespace);
            if let Some(home) = self.names.get(&shape.id)
                && (*home != name || home.namespace != namespace)
            {
                let second = if home.namespace == namespace {
                    name.namespace.clone()
                } else {
                    namespace.clone()
                };
                return Err(two_namespaces(
                    shape,
                    name.name,
                    home.namespace.clone(),
                    second,
                ));
            }
            targets.push(shape.id);
            Ok(name)
        })
        .map_err(Error::from)?;
        if !holds_a_type {
            return Err(Error::NothingToPin {
                type_name: T::SHAPE.to_string(),
            });
        }
        for id in targets {
            self.pins.insert(id, namespace.clone());
        }
        Ok(self)
    }

    /// The [`Format`] that a struct field of type `T` would be given.
    ///
    /// This is the reflection-level answer to "how do I refer to `T` from
    /// generated code?", and is intended for [`EmitterPlugin`] authors who
    /// need to emit a type reference or a serialization call for a type that
    /// is not itself the container being emitted (for example the payload
    /// type of a generated method).
    ///
    /// - A named container (struct or enum) becomes
    ///   [`Format::TypeName`] carrying its [`QualifiedTypeName`], honouring
    ///   `#[facet(rename = "…")]`, `#[facet(fg::namespace = "…")]` and
    ///   `#[facet(transparent)]` exactly as the registry does.
    /// - `()` becomes [`Format::Unit`].
    /// - `Option<T>`, `Vec<T>`, `HashMap<K, V>`, `HashSet<T>`, `[T; N]`,
    ///   tuples, smart pointers and primitives become the corresponding
    ///   structural [`Format`], recursively.
    ///
    /// Add `T`'s container types with [`add_type`](Self::add_type) or
    /// [`add_type_in`](Self::add_type_in) first. Then each container has the
    /// name and the namespace that the registry gives it, including a
    /// namespace that it takes from the type or field that holds it. A container that
    /// this builder has not reached is named from its own attributes, its pin
    /// from [`pin_type_in`](Self::pin_type_in) and the `fg::namespace` of a
    /// transparent wrapper around it, in that order. If it has none of them,
    /// it is in ROOT.
    ///
    /// Field-level attributes have no analogue here — `format_of::<Vec<u8>>()`
    /// is `Seq(U8)`, not `Bytes`, because `#[facet(fg::bytes)]` is a property
    /// of the field, not of the type. A transparent wrapper whose field has
    /// `fg::bytes` is bytes, so `format_of::<Option<Wrapper>>()` is
    /// `Option(Bytes)`.
    ///
    /// The type names in the result are in registry spelling, as the registry
    /// keys are. The emitters rewrite every reference before emitting it, so
    /// requalify the format once with the target language's `requalify_format`
    /// (for example
    /// [`csharp::requalify_format`](crate::generation::csharp::requalify_format))
    /// before passing it to the language's `render_type` or
    /// `write_serialize_value`.
    ///
    /// # Errors
    ///
    /// Returns an error if `T` (or a type reachable from it) cannot be
    /// reflected — for example an unsupported scalar, or a type with
    /// `#[facet(opaque)]`.
    ///
    /// [`EmitterPlugin`]: crate::generation::plugin::EmitterPlugin
    pub fn format_of<'a, T: Facet<'a>>(&self) -> Result<Format, Error> {
        self.format_of_shape(T::SHAPE)
    }

    /// Read-only counterpart of [`Self::reference_to`], used by [`format_of`](Self::format_of).
    ///
    /// A container that the builder reached has the name in [`Self::names`]. Any other container
    /// has the name that [`Self::candidate`] gives it, with the namespace of a transparent wrapper
    /// around it as the inherited namespace, else ROOT.
    fn format_of_shape(&self, shape: &Shape) -> Result<Format, Error> {
        reference_format(shape, None, &mut |shape, wrapper| {
            if let Some(name) = self.names.get(&generated_shape(shape).id) {
                return Ok(name.clone());
            }
            let inherited = wrapper.cloned().unwrap_or(Namespace::Root);
            Ok(self.candidate(shape, inherited)?.0)
        })
        .map_err(Error::from)
    }
}

impl RegistryBuilder {
    /// The name of `shape` in its home namespace, and the namespace for the fields of `shape`.
    ///
    /// Each type has one home namespace. The candidate is the type's own `fg::namespace` (ROOT
    /// for `#[facet(fg::namespace)]`). If the type has none, the candidate is its pin from
    /// [`Self::pin_type_in`]. If the type has neither, the candidate is the top of
    /// [`Self::namespace_stack`], else ROOT. The first reach of the type records the name in
    /// [`Self::names`]. Each later reach must give the same name. So the home does not depend on
    /// the order of `add_type`.
    ///
    /// A `type_tag` names the type in ROOT, also if the type has its own namespace or a pin. The
    /// fields of the type still take that namespace.
    ///
    /// # Errors
    /// [`Error::TwoNamespaces`] if an earlier reach gave the type a different namespace.
    fn home_name(&mut self, shape: &Shape) -> Result<(QualifiedTypeName, Namespace), Error> {
        let inherited = self
            .namespace_stack
            .last()
            .cloned()
            .unwrap_or(Namespace::Root);
        let (name, fields_namespace) = self.candidate(shape, inherited)?;
        let shape = generated_shape(shape);
        match self.names.entry(shape.id) {
            Entry::Occupied(home) if *home.get() == name => {}
            Entry::Occupied(home) => {
                return Err(two_namespaces(
                    shape,
                    name.name,
                    home.get().namespace.clone(),
                    name.namespace,
                ));
            }
            Entry::Vacant(home) => {
                home.insert(name.clone());
            }
        }
        Ok((name, fields_namespace))
    }

    /// The name that a reach of `shape` gives it, and the namespace for the fields of `shape`.
    ///
    /// The namespace is the type's own `fg::namespace`, else its pin, else `inherited`. A
    /// `type_tag` names the type in ROOT if the type has its own namespace or a pin.
    fn candidate(
        &self,
        shape: &Shape,
        inherited: Namespace,
    ) -> Result<(QualifiedTypeName, Namespace), Error> {
        let own = get_name(shape)?;
        if let Some(namespace) = extract_namespace_from_shape(shape)? {
            return Ok((own, namespace));
        }
        if let Some(pin) = self.pins.get(&generated_shape(shape).id) {
            return Ok((pinned_name(shape, own, pin), pin.clone()));
        }
        let name = QualifiedTypeName {
            namespace: inherited.clone(),
            name: own.name,
        };
        Ok((name, inherited))
    }

    /// Claims a generated name for a Rust type.
    ///
    /// Returns `Ok(true)` if this type already holds the name — the recursion case, where the
    /// caller should stop rather than descend again — and `Ok(false)` once the claim is recorded
    /// for the first time. A different Rust type already holding the name is a conflict, because
    /// only one of them can be generated under it.
    fn claim(&mut self, name: &QualifiedTypeName, shape: &Shape) -> Result<bool, Error> {
        if self.is_claimed_by(name, shape)? {
            return Ok(true);
        }
        self.record_claim(name.clone(), shape);
        Ok(false)
    }

    /// Whether `shape` already holds `name`, erroring if a different Rust type does.
    fn is_claimed_by(&self, name: &QualifiedTypeName, shape: &Shape) -> Result<bool, Error> {
        let shape = generated_shape(shape);
        match self.processed.get(name) {
            None => Ok(false),
            Some(claim) if claim.id == shape.id => Ok(true),
            Some(claim) => Err(Error::DuplicateTypeName {
                name: name.name.clone(),
                namespace: name.namespace.to_string(),
                existing: claim.rust_path.clone(),
                new: rust_path(shape),
            }),
        }
    }

    fn record_claim(&mut self, name: QualifiedTypeName, shape: &Shape) {
        let shape = generated_shape(shape);
        self.processed.insert(
            name,
            Claim {
                id: shape.id,
                rust_path: rust_path(shape),
            },
        );
    }

    /// Registers the struct or enum `shape`, and every container it reaches.
    fn format_container(&mut self, shape: &Shape) -> Result<(), Error> {
        if !self.is_supported_generic_type(shape) {
            // The field that reaches `shape`, if any, is named by `Self::field_format`.
            return Err(Error::UnsupportedGenericType {
                container: None,
                field: None,
                generic_type: shape.to_string(),
            });
        }
        match &shape.ty {
            Type::User(UserType::Struct(struct_type)) => self.format_struct(struct_type, shape),
            Type::User(UserType::Enum(enum_type)) => self.format_enum(enum_type, shape),
            _ => unreachable!("only structs and enums are containers"),
        }
    }

    fn is_supported_generic_type(&mut self, shape: &Shape) -> bool {
        // Return true immediately for non-generic or special cases
        if shape.type_params.is_empty() {
            return true;
        }

        // Skip lifetimes and arrays
        if shape.type_identifier.starts_with('&') || shape.type_identifier.starts_with('[') {
            return true;
        }

        // Accept known generic types unconditionally
        if SUPPORTED_GENERIC_TYPES.contains(&shape.type_identifier) {
            return true;
        }

        // For other generics, verify all type parameters are consistent with previous uses
        let current_params = format!("{:?}", shape.type_params);
        let previous_params = self
            .generic_type_params
            .entry(shape.decl_id)
            .or_insert_with(|| current_params.clone());

        *previous_params == current_params
    }

    fn format_struct(&mut self, struct_type: &StructType, shape: &Shape) -> Result<(), Error> {
        let (struct_name, fields_namespace) = self.home_name(shape)?;

        // Check if already processed using the full namespaced name. This is the recursion case:
        // the reference to the struct was made by `reference_to`, so there is nothing to update.
        if self.claim(&struct_name, shape)? {
            return Ok(());
        }

        // The struct goes into the registry only when it is complete.
        self.namespace_stack.push(fields_namespace);

        let owner = FieldOwner::of(shape);
        let container = match struct_type.kind {
            StructKind::Unit => ContainerFormat::UnitStruct(shape.into()),
            StructKind::TupleStruct if struct_type.fields.len() == 1 => {
                // A newtype struct. A transparent one never gets here, because it is registered
                // as the type it wraps.
                let mut formats = self.positional_fields(
                    owner,
                    struct_type.fields,
                    FieldPosition::NewTypeStruct,
                )?;
                // The field is not left out by `skip`, so no format means that it is opaque (see
                // `Self::field_format`). serde always writes the field of a newtype struct, so no
                // generated type can agree with Rust, and the struct is an error.
                let Some(format) = formats.pop() else {
                    return Err(Error::ReflectionError {
                        type_name: struct_name.to_string(),
                        message: OPAQUE_NEWTYPE_FIELD.to_string(),
                    });
                };
                ContainerFormat::NewTypeStruct(Box::new(format), shape.into())
            }
            StructKind::TupleStruct => {
                let formats =
                    self.positional_fields(owner, struct_type.fields, FieldPosition::TupleStruct)?;
                // Unlike a struct with named fields, a tuple struct with no field left stays an
                // empty `TupleStruct`. serde writes such a tuple struct as an empty sequence (`[]`
                // in JSON), and an empty `TupleStruct` agrees with it.
                ContainerFormat::TupleStruct(formats, shape.into())
            }
            StructKind::Struct => {
                let fields = self.named_fields(owner, struct_type.fields, FieldPosition::Struct)?;
                // A struct with no field left, because it declares none (`struct S {}`) or skips
                // them all, stays an empty `Struct`. serde writes it as an empty map (`{}` in
                // JSON), not as a unit struct (`null`). Each emitter declares an empty struct as
                // it declares a unit struct, so that no language gets an empty data class.
                ContainerFormat::Struct(fields, shape.into())
            }
            StructKind::Tuple => unreachable!("anonymous tuples are not containers"),
        };
        self.registry.insert(struct_name, container);

        self.namespace_stack.pop();
        Ok(())
    }

    /// The formats of the named `fields` of `owner`, with their names and docs.
    ///
    /// A field is left out if [`Self::field_value`] gives no format for it.
    fn named_fields(
        &mut self,
        owner: FieldOwner,
        fields: &[Field],
        position: FieldPosition,
    ) -> Result<Vec<Named<Format>>, Error> {
        let mut named = vec![];
        for field in fields {
            if let Some(value) = self.field_value(owner, field, position)? {
                named.push(Named {
                    name: field_display_name(field),
                    doc: field.into(),
                    value,
                });
            }
        }
        Ok(named)
    }

    /// The formats of the positional `fields` of `owner`, in order.
    ///
    /// A field is left out if [`Self::field_value`] gives no format for it.
    fn positional_fields(
        &mut self,
        owner: FieldOwner,
        fields: &[Field],
        position: FieldPosition,
    ) -> Result<Vec<Format>, Error> {
        let mut formats = vec![];
        for field in fields {
            if let Some(format) = self.field_value(owner, field, position)? {
                formats.push(format);
            }
        }
        Ok(formats)
    }

    /// The format of `field`, a field of `owner` at `position`, or `None` if the field is left
    /// out.
    ///
    /// The tests occur in this order: `skip`, then the field's own `fg::bytes`, then the field's
    /// own `fg::namespace`, then the format of the field type. A transparent wrapper whose field
    /// has `fg::bytes` is part of the format of the field type, so its errors come last.
    ///
    /// # Errors
    /// [`Error::InvalidBytesField`] if the field has `fg::bytes` on a type that can't be bytes,
    /// [`Error::InvalidNamespaceIdentifier`] if its `fg::namespace` is not an identifier, and the
    /// errors of [`Self::field_format`].
    fn field_value(
        &mut self,
        owner: FieldOwner,
        field: &Field,
        position: FieldPosition,
    ) -> Result<Option<Format>, Error> {
        if position.obeys_skip() && field.flags.contains(FieldFlags::SKIP) {
            return Ok(None);
        }
        if let Some(value) = bytes_attribute_format(owner, field)? {
            return Ok(Some(value));
        }
        // The field's own `fg::namespace` applies in each position, and through each structure
        // in the field type, such as an `Option`, a tuple or a transparent wrapper.
        let Some(field_namespace) = extract_namespace_from_field_attributes(owner, field)? else {
            return self.field_format(owner, field, position);
        };
        self.namespace_stack.push(field_namespace);
        let format = self.field_format(owner, field, position);
        self.namespace_stack.pop();
        format
    }

    /// The format of `field`, a field of `owner` at `position`, once the containers it reaches
    /// are registered.
    ///
    /// An unskipped opaque field without a proxy is an error. serde writes it, but reflection can't
    /// see its type. At [`FieldPosition::NewTypeStruct`], where `skip` has no effect, the result
    /// is `None`, and the caller reports the error of a newtype struct.
    ///
    /// The reference and the registration are made with the same namespace stack, so they
    /// agree. The container being built is not in the registry yet, so the registration cannot
    /// change it.
    ///
    /// # Errors
    /// * [`Error::UnsupportedFieldType`] if the field's type can't be generated.
    /// * [`Error::LayoutUnsized`] if the field's type holds an integer type with no fixed size.
    /// * [`Error::UnsupportedGenericType`] if the field's type holds a generic type that is
    ///   already used with other type arguments.
    /// * [`Error::OpaqueFieldNotSkipped`] if the field is opaque, except at
    ///   [`FieldPosition::NewTypeStruct`].
    fn field_format(
        &mut self,
        owner: FieldOwner,
        field: &Field,
        position: FieldPosition,
    ) -> Result<Option<Format>, Error> {
        let field_shape = opaque_proxy(field).unwrap_or_else(|| field.shape());
        let format = match self.reference_to(field_shape) {
            Ok(format) => format,
            Err(ReferenceError::Opaque { .. }) if position == FieldPosition::NewTypeStruct => {
                return Ok(None);
            }
            Err(ReferenceError::Opaque { .. }) => {
                return Err(Error::OpaqueFieldNotSkipped {
                    container: owner.to_string(),
                    field: field.name.to_string(),
                });
            }
            Err(ReferenceError::Unsupported { type_name, .. }) => {
                return Err(Error::UnsupportedFieldType {
                    container: owner.to_string(),
                    field: field.name.to_string(),
                    field_type: field_shape.to_string(),
                    unsupported: type_name,
                });
            }
            Err(ReferenceError::Unsized { type_name }) => {
                return Err(Error::LayoutUnsized {
                    container: owner.to_string(),
                    field: field.name.to_string(),
                    field_type: field_shape.to_string(),
                    shape: type_name,
                });
            }
            Err(ReferenceError::Other(err)) => return Err(err),
        };
        // Register every container that the reference reaches, with the namespace stack with
        // which `reference_to` named them. A generic type that is used with other type arguments
        // is reported with the innermost field that reaches it. The fields around it find the
        // error already located, and leave it as it is.
        self.register_reachable(field_shape)
            .map_err(|err| match err {
                Error::UnsupportedGenericType {
                    container: None,
                    field: None,
                    generic_type,
                } => Error::UnsupportedGenericType {
                    container: Some(owner.to_string()),
                    field: Some(field.name.to_string()),
                    generic_type,
                },
                err => err,
            })?;
        Ok(Some(format))
    }

    fn format_enum(&mut self, enum_type: &EnumType, shape: &Shape) -> Result<(), Error> {
        // Untagged enums aren't supported: rather than generate code for a representation that
        // doesn't match serde's, reject them.
        if shape.is_untagged() {
            return Err(Error::UntaggedEnum(shape.to_string()));
        }

        let (enum_name, variants_namespace) = self.home_name(shape)?;

        // Check if already processed using the full namespaced name
        if self.claim(&enum_name, shape)? {
            return Ok(());
        }

        self.namespace_stack.push(variants_namespace);
        let variants = self.process_enum_variants(enum_type, shape)?;
        let container = ContainerFormat::Enum(EnumFormat {
            variants,
            tagging: extract_enum_tagging(shape),
            doc: shape.into(),
        });
        self.registry.insert(enum_name, container);
        self.namespace_stack.pop();
        Ok(())
    }

    fn process_enum_variants(
        &mut self,
        enum_type: &EnumType,
        shape: &Shape,
    ) -> Result<BTreeMap<u32, Named<VariantFormat>>, Error> {
        let mut variants = BTreeMap::new();

        // The key is the declaration index, which counts the skipped
        // variants, because serde writes this index. See `ContainerFormat::Enum`.
        for (variant_index, variant) in (0u32..).zip(enum_type.variants) {
            let skip = variant
                .attributes
                .iter()
                .any(|attr| attr.key == "skip" && attr.is_builtin());
            if skip {
                continue;
            }
            if variant.attributes.iter().any(is_namespace_attr) {
                return Err(Error::NamespaceOnVariant {
                    enum_name: shape.to_string(),
                    variant: variant.name.to_string(),
                });
            }

            let variant_format = self.process_single_variant(variant, shape)?;

            variants.insert(
                variant_index,
                Named {
                    name: variant_display_name(variant),
                    doc: variant.into(),
                    value: variant_format,
                },
            );
        }

        Ok(variants)
    }

    fn process_single_variant(
        &mut self,
        variant: &Variant,
        shape: &Shape,
    ) -> Result<VariantFormat, Error> {
        // A struct or tuple variant with no fields keeps its kind. serde writes `T()` with an
        // empty sequence (`{"T":[]}` in JSON) and `S {}` with an empty map (`{"S":{}}`), not as
        // a unit variant (`"T"`). Only a unit variant is `VariantFormat::Unit`.
        if variant.data.kind == StructKind::Unit {
            Ok(VariantFormat::Unit)
        } else if variant.data.kind == StructKind::Struct {
            self.process_struct_variant(variant, shape)
        } else if variant.data.fields.len() == 1 {
            self.process_newtype_variant(variant, shape)
        } else {
            self.process_tuple_variant(variant, shape)
        }
    }

    fn process_newtype_variant(
        &mut self,
        variant: &Variant,
        shape: &Shape,
    ) -> Result<VariantFormat, Error> {
        let owner = FieldOwner::variant(shape, variant);
        let payload = self
            .positional_fields(owner, variant.data.fields, FieldPosition::NewTypeVariant)?
            .pop();
        Ok(match payload {
            // A skipped payload, left out as a struct field would be, makes this a unit variant.
            // serde also writes and reads a newtype variant with a skipped payload as a unit
            // variant.
            None => VariantFormat::Unit,
            // Any other payload makes a newtype variant, also a payload of format `Format::Unit`
            // such as `()` or `Box<()>`. serde writes each of them as a newtype variant.
            Some(format) => VariantFormat::NewType(Box::new(format)),
        })
    }

    fn process_struct_variant(
        &mut self,
        variant: &Variant,
        shape: &Shape,
    ) -> Result<VariantFormat, Error> {
        let owner = FieldOwner::variant(shape, variant);
        let fields = self.named_fields(owner, variant.data.fields, FieldPosition::StructVariant)?;

        // If no field is left, the variant stays an empty `Struct`, not a unit variant. serde
        // writes such a variant with an empty map (`{"V":{}}` in JSON), and an empty `Struct`
        // agrees with it.
        Ok(VariantFormat::Struct(fields))
    }

    fn process_tuple_variant(
        &mut self,
        variant: &Variant,
        shape: &Shape,
    ) -> Result<VariantFormat, Error> {
        let owner = FieldOwner::variant(shape, variant);
        let formats =
            self.positional_fields(owner, variant.data.fields, FieldPosition::TupleVariant)?;
        // If no field is left, the variant stays an empty `Tuple`, not a unit variant. serde
        // writes such a variant with an empty sequence (`{"V":[]}` in JSON), and an empty
        // `Tuple` agrees with it.
        Ok(VariantFormat::Tuple(formats))
    }

    /// The format of a reference to `shape` from the container being built.
    ///
    /// Every container that the reference reaches, however deeply it is nested, is named by
    /// [`Self::home_name`], with the namespace of a transparent wrapper around it on the stack
    /// (see [`reference_format`]). [`Self::register_reachable`] names the container in the same
    /// way when it registers it, so the reference names what is registered. Each reach is
    /// checked against the type's one home.
    fn reference_to(&mut self, shape: &Shape) -> Result<Format, ReferenceError> {
        reference_format(shape, None, &mut |shape, wrapper| {
            let Some(namespace) = wrapper else {
                return Ok(self.home_name(shape)?.0);
            };
            self.namespace_stack.push(namespace.clone());
            let name = self.home_name(shape);
            self.namespace_stack.pop();
            Ok(name?.0)
        })
    }

    /// Registers every container that `shape` reaches.
    ///
    /// A transparent wrapper is registered as the type it wraps, under the wrapper's own namespace
    /// if it has one, as [`reference_format`] names it. A chain of wrappers that is bytes (see
    /// [`transparent_bytes`]) registers nothing.
    ///
    /// # Errors
    /// The checks occur in the same order as in [`reference_format`]:
    /// [`Error::NamespaceOnTransparentField`], then [`Error::InvalidBytesField`] for a wrapper
    /// whose field can't be bytes, then the errors of the registration.
    fn register_reachable(&mut self, shape: &Shape) -> Result<(), Error> {
        let (inner, wrapper) = strip_transparent(shape)?;
        if transparent_bytes(shape)?.is_some() {
            return Ok(());
        }
        let shape = inner;
        let Some(namespace) = wrapper else {
            return self.register_structure(shape);
        };
        self.namespace_stack.push(namespace);
        let result = self.register_structure(shape);
        self.namespace_stack.pop();
        result
    }

    /// [`Self::register_reachable`] for a shape that is not a transparent wrapper.
    fn register_structure(&mut self, shape: &Shape) -> Result<(), Error> {
        // serde writes a `PhantomData` as a unit, so nothing is registered for it.
        if is_phantom_data(shape) {
            return Ok(());
        }
        if let Def::Option(option_def) = shape.def {
            return self.register_reachable(option_def.t());
        }
        match &shape.ty {
            // Anonymous tuples all share the name `(…)`, so `(i32, u8)` and `(String, bool)` would
            // look like two types claiming one name. No container is registered for a tuple — a
            // reference to it is a `Format::Tuple` — so only its elements are registered.
            Type::User(UserType::Struct(struct_type)) if struct_type.kind == StructKind::Tuple => {
                for field in struct_type.fields {
                    self.register_reachable(field.shape())?;
                }
                return Ok(());
            }
            Type::User(UserType::Struct(_) | UserType::Enum(_)) => {
                return self.format_container(shape);
            }
            Type::Pointer(PointerType::Reference(pt) | PointerType::Raw(pt)) => {
                return self.register_reachable(pt.target);
            }
            _ => {}
        }
        match shape.def {
            Def::List(list_def) => self.register_reachable(list_def.t()),
            Def::Slice(slice_def) => self.register_reachable(slice_def.t()),
            Def::Set(set_def) => self.register_reachable(set_def.t()),
            Def::Array(array_def) => self.register_reachable(array_def.t()),
            Def::Map(map_def) => {
                self.register_reachable(map_def.k())?;
                self.register_reachable(map_def.v())
            }
            Def::Pointer(PointerDef {
                pointee: Some(pointee),
                ..
            }) => self.register_reachable(pointee),
            _ => Ok(()),
        }
    }
}

/// Checks that every [`Format::TypeName`] in the registry names a registered container.
///
/// A reference that names nothing would reach the generators as a type that no module declares.
///
/// # Errors
/// Returns [`Error::DanglingTypeReference`] for the first reference that names no container.
fn check_references(registry: &Registry) -> Result<(), Error> {
    for (name, container) in registry {
        let check =
            |location: String, format: &Format| check_reference(registry, name, &location, format);
        match container {
            ContainerFormat::UnitStruct(_) => {}
            ContainerFormat::NewTypeStruct(format, _) => check("0".to_string(), format)?,
            ContainerFormat::TupleStruct(formats, _) => {
                for (index, format) in formats.iter().enumerate() {
                    check(index.to_string(), format)?;
                }
            }
            ContainerFormat::Struct(fields, _) => {
                for field in fields {
                    check(field.name.clone(), &field.value)?;
                }
            }
            ContainerFormat::Enum(EnumFormat { variants, .. }) => {
                for variant in variants.values() {
                    let variant_name = &variant.name;
                    match &variant.value {
                        VariantFormat::Unit => {}
                        VariantFormat::NewType(format) => check(variant_name.clone(), format)?,
                        VariantFormat::Tuple(formats) => {
                            for (index, format) in formats.iter().enumerate() {
                                check(format!("{variant_name}.{index}"), format)?;
                            }
                        }
                        VariantFormat::Struct(fields) => {
                            for field in fields {
                                check(format!("{variant_name}.{}", field.name), &field.value)?;
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// Checks every type name in `format`, which is found at `location` in the container `name`.
fn check_reference(
    registry: &Registry,
    name: &QualifiedTypeName,
    location: &str,
    format: &Format,
) -> Result<(), Error> {
    format.try_visit(&mut |format| {
        if let Format::TypeName(missing) = format
            && !registry.contains_key(missing)
        {
            return Err(Error::DanglingTypeReference {
                name: name.name.clone(),
                namespace: name.namespace.to_string(),
                location: location.to_string(),
                missing_name: missing.name.clone(),
                missing_namespace: missing.namespace.to_string(),
            });
        }
        Ok(())
    })
}

fn get_name(shape: &Shape) -> Result<QualifiedTypeName, Error> {
    // Check type_tag first (is this where facet rename is stored?)
    if let Some(type_tag) = shape.type_tag {
        return Ok(QualifiedTypeName::root(type_tag.to_string()));
    }

    let shape_namespace = extract_namespace_from_shape(shape)?;

    if let Some(inner) = transparent_inner(shape) {
        return get_name(inner);
    }

    // Determine the base name — use the built-in `rename` field if present,
    // then check attributes for a rename (facet derive stores it there),
    // otherwise fall back to the type identifier.
    let base_name = shape.rename.map_or_else(
        || {
            extract_rename_from_shape_attributes(shape)
                .map_or_else(|| shape.type_identifier.to_string(), ToString::to_string)
        },
        ToString::to_string,
    );

    // The type's own namespace only. The namespace that an unannotated type inherits is
    // applied by `RegistryBuilder::home_name`.
    Ok(QualifiedTypeName {
        namespace: shape_namespace.unwrap_or(Namespace::Root),
        name: base_name,
    })
}

fn type_to_format(shape: &Shape) -> Result<Option<Format>, ReferenceError> {
    let format = match &shape.ty {
        Type::Primitive(primitive) => Some(match primitive {
            PrimitiveType::Boolean => Format::Bool,
            PrimitiveType::Numeric(numeric_type) => match numeric_type {
                NumericType::Float => {
                    // Determine float type based on size or type identifier
                    match shape.type_identifier {
                        "f32" => Format::F32,
                        "f64" => Format::F64,
                        _ => return Err(unsupported_scalar(shape, "Float type")),
                    }
                }
                NumericType::Integer { signed } => {
                    // Get the size from the layout
                    let size_bytes = shape
                        .layout
                        .sized_layout()
                        .map_err(|_| ReferenceError::Unsized {
                            type_name: shape.to_string(),
                        })?
                        .size();
                    let size_bits = size_bytes * 8;

                    match (*signed, size_bits) {
                        (false, 8) => Format::U8,
                        (false, 16) => Format::U16,
                        (false, 32) => Format::U32,
                        (false, 64) => Format::U64,
                        (false, 128) => Format::U128,
                        (true, 8) => Format::I8,
                        (true, 16) => Format::I16,
                        (true, 32) => Format::I32,
                        (true, 64) => Format::I64,
                        (true, 128) => Format::I128,
                        _ => {
                            return Err(unsupported_scalar(
                                shape,
                                &format!("{size_bits}-bit integer type"),
                            ));
                        }
                    }
                }
            },
            PrimitiveType::Textual(textual_type) => match textual_type {
                TextualType::Str => Format::Str,
                TextualType::Char => Format::Char,
            },
            PrimitiveType::Never => return Err(unsupported_scalar(shape, "Never type")),
        }),
        Type::User(UserType::Opaque) => match shape.type_identifier {
            "String" | "DateTime<Utc>" => Some(Format::Str),
            "Uuid" => Some(Format::Uuid),
            _ => None,
        },
        // Handle () unit type which in facet 0.46.5 appears as User(Struct(Tuple, []))
        Type::User(UserType::Struct(st))
            if st.kind == StructKind::Tuple && st.fields.is_empty() =>
        {
            Some(Format::Unit)
        }
        _ => return Err(unsupported_scalar(shape, "Scalar type")),
    };

    Ok(format)
}

/// The error for a scalar shape that has no format, such as a raw pointer.
fn unsupported_scalar(shape: &Shape, kind: &str) -> ReferenceError {
    ReferenceError::Unsupported {
        type_name: shape.to_string(),
        message: format!("{kind} is not supported: {:?}", shape.ty),
    }
}

/// Extract a rename value from shape attributes.
///
/// In the latest facet, `#[facet(rename = "...")]` on a container is stored
/// in `shape.attributes` rather than `shape.rename`. This helper checks the
/// attributes for a builtin `rename` key and returns the value if found.
fn extract_rename_from_shape_attributes(shape: &Shape) -> Option<&'static str> {
    for attr in shape.attributes {
        if attr.ns.is_none()
            && attr.key == "rename"
            && let Some(s) = attr.get_as::<&str>()
        {
            return Some(s);
        }
    }
    None
}

fn extract_enum_tagging(shape: &Shape) -> EnumTagging {
    match (shape.tag, shape.content) {
        (Some(tag), Some(content)) => EnumTagging::Adjacent {
            tag: tag.to_string(),
            content: content.to_string(),
        },
        (Some(tag), None) => EnumTagging::Internal {
            tag: tag.to_string(),
        },
        _ => EnumTagging::External,
    }
}

/// The own `fg::namespace` of `shape`, or `None` if it has none.
fn extract_namespace_from_shape(shape: &Shape) -> Result<Option<Namespace>, Error> {
    for attr in shape.attributes {
        if let Some(namespace) = extract_namespace_from_attr(attr, &shape)? {
            return Ok(Some(namespace));
        }
    }
    Ok(None)
}

/// The own `fg::namespace` of `field`, a field of `owner`, or `None` if it has none.
fn extract_namespace_from_field_attributes(
    owner: FieldOwner,
    field: &Field,
) -> Result<Option<Namespace>, Error> {
    for attr in field.attributes {
        let location = format_args!("{owner}.{}", field.name);
        if let Some(namespace) = extract_namespace_from_attr(attr, &location)? {
            return Ok(Some(namespace));
        }
    }
    Ok(None)
}

/// Returns the display name for a field, respecting `#[facet(rename = "...")]`.
///
/// If the field has a `rename` value, that is used; otherwise falls back to `field.name`.
fn field_display_name(field: &Field) -> String {
    field.rename.unwrap_or(field.name).to_string()
}

/// Returns the display name for a variant, respecting `#[facet(rename = "...")]`.
///
/// If the variant has a `rename` value, that is used; otherwise falls back to `variant.name`.
fn variant_display_name(variant: &facet::Variant) -> String {
    variant.rename.unwrap_or(variant.name).to_string()
}

/// Whether `attr` is an `fg::namespace` attribute, whatever its value.
fn is_namespace_attr(attr: &facet::Attr) -> bool {
    attr.ns == Some("fg") && attr.key == "namespace"
}

/// Extract a namespace from a single `fg::namespace` extension attribute.
///
/// - `#[facet(fg::namespace = "MyNs")]` → `Some(Named("MyNs"))`
/// - `#[facet(fg::namespace)]` (no value) → `Some(Root)`
/// - Any other attribute → `None` (not a namespace attr)
///
/// `type_name` names the type or field that has the attribute, for the error.
fn extract_namespace_from_attr(
    attr: &facet::Attr,
    type_name: &dyn std::fmt::Display,
) -> Result<Option<Namespace>, Error> {
    if !is_namespace_attr(attr) {
        return Ok(None);
    }

    // The data is stored as fg::Attr::Namespace(Option<&'static str>)
    let Some(gen_attr) = attr.get_as::<fg::Attr>() else {
        return Err(Error::InvalidNamespaceFormat {
            type_name: type_name.to_string(),
            value: format!("{attr:?}"),
        });
    };

    match gen_attr {
        fg::Attr::Namespace(Some(ns_str)) => {
            check_namespace_identifier(ns_str, type_name)?;
            Ok(Some(Namespace::Named(ns_str.to_string())))
        }
        fg::Attr::Namespace(None) => Ok(Some(Namespace::Root)),
        _ => Ok(None),
    }
}

/// Check that `name` is a valid name for a named namespace.
///
/// A valid name starts with a letter or `_`, and has only letters, digits and `_` after that.
/// An empty name is not valid. `type_name` names the type or field that the namespace is for,
/// for the error.
fn check_namespace_identifier(name: &str, type_name: &dyn std::fmt::Display) -> Result<(), Error> {
    static VALID_IDENT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[a-zA-Z_]\w*$").expect("Invalid regex"));
    if VALID_IDENT.is_match(name) {
        Ok(())
    } else {
        Err(Error::InvalidNamespaceIdentifier {
            type_name: type_name.to_string(),
            value: name.to_string(),
        })
    }
}

fn opaque_proxy(field: &Field) -> Option<&'static Shape> {
    field
        .proxy_shape()
        .filter(|_| field.has_builtin_attr("opaque"))
}

fn transparent_inner(shape: &Shape) -> Option<&Shape> {
    if !shape.has_builtin_attr("transparent") {
        return None;
    }
    if let Type::User(UserType::Struct(wrapper)) = shape.ty
        && let [field] = wrapper.fields
    {
        return opaque_proxy(field).or(shape.inner);
    }
    shape.inner
}

/// Whether `field` has `#[facet(fg::bytes)]`.
///
/// The attribute is read by its namespace and key. facet stores the data of a unit variant of
/// the grammar, such as `fg::Attr::Bytes`, as `()`, not as a `fg::Attr`, so `get_as::<fg::Attr>()`
/// gives `None` for it.
fn has_bytes_attr(field: &Field) -> bool {
    field
        .attributes
        .iter()
        .any(|attr| attr.ns == Some("fg") && attr.key == "bytes")
}

/// The format of `field`, a field of `owner`, if the field has `#[facet(fg::bytes)]`, else
/// `None`.
///
/// Only the field's own attribute is read here. A field whose type is a transparent wrapper with
/// a bytes field is bytes through the format of its type (see [`transparent_bytes`]).
///
/// # Errors
/// [`Error::InvalidBytesField`] if the field has the attribute, but its type can't be bytes.
fn bytes_attribute_format(owner: FieldOwner, field: &Field) -> Result<Option<Format>, Error> {
    if !has_bytes_attr(field) {
        return Ok(None);
    }
    bytes_format(owner.to_string(), field).map(Some)
}

/// The format of `field`, a field of `container` that has `#[facet(fg::bytes)]`.
///
/// The type of the field must be `Vec<u8>`, `&[u8]`, `[u8; N]`, `Bytes`, or an `Option` of one
/// of them. The format is `Bytes`, or an `Option` of `Bytes`.
///
/// # Errors
/// [`Error::InvalidBytesField`] if the type of the field can't be bytes. The error names
/// `container`, the field and its type.
fn bytes_format(container: String, field: &Field) -> Result<Format, Error> {
    let declared = field.shape();
    let (is_option, shape) = match declared.def {
        Def::Option(option_def) => (true, option_def.t),
        _ => (false, declared),
    };
    if !is_bytes_shape(shape) {
        return Err(Error::InvalidBytesField {
            container,
            field: field.name.to_string(),
            field_type: declared.to_string(),
        });
    }
    Ok(if is_option {
        Format::Option(Box::new(Format::Bytes))
    } else {
        Format::Bytes
    })
}

/// The format of a chain of transparent wrappers that is bytes, else `None`.
///
/// The chain is bytes at the first wrapper whose one tuple field has `#[facet(fg::bytes)]`. The
/// wrapper is then bytes wherever a type holds it, such as in an `Option`, a sequence or a map.
/// A shape that is not a transparent wrapper gives `None`.
///
/// # Errors
/// [`Error::InvalidBytesField`] if the type of that field can't be bytes. The error names the
/// wrapper and its field.
fn transparent_bytes(mut shape: &Shape) -> Result<Option<Format>, Error> {
    while let Some(inner) = transparent_inner(shape) {
        if let Type::User(UserType::Struct(struct_type)) = shape.ty
            && struct_type.kind == StructKind::TupleStruct
            && let [field] = struct_type.fields
            && has_bytes_attr(field)
        {
            return bytes_format(shape.to_string(), field).map(Some);
        }
        shape = inner;
    }
    Ok(None)
}

/// Whether `shape` can be bytes: `Vec<u8>`, `&[u8]`, `[u8; N]` or `Bytes`.
fn is_bytes_shape(shape: &Shape) -> bool {
    let is_u8 = |shape: &Shape| shape.type_identifier == "u8";
    if shape.type_identifier == "Bytes" {
        return true;
    }
    match shape.def {
        Def::List(list_def) if shape.type_identifier == "Vec" => is_u8(list_def.t()),
        Def::Array(ArrayDef { t, .. }) => is_u8(t),
        _ => match &shape.ty {
            Type::Pointer(PointerType::Reference(pointer) | PointerType::Raw(pointer)) => {
                matches!(pointer.target.def, Def::Slice(slice_def) if is_u8(slice_def.t()))
            }
            _ => false,
        },
    }
}

/// Why [`reference_format`] gives no format for a reference.
///
/// An unsupported type, an opaque type and an unsized integer type each have their own case.
/// [`RegistryBuilder::field_format`] reports each of them with the field that holds it, and no
/// other error can take that path by mistake.
#[derive(Debug)]
enum ReferenceError {
    /// A type within the reference that can't be generated, such as `Result`.
    Unsupported { type_name: String, message: String },
    /// A type within the reference that is opaque, such as a type with `#[facet(opaque)]` or the
    /// shape of a field with `#[facet(opaque)]`. Reflection can't see its type.
    Opaque { type_name: String },
    /// An integer type that has no fixed size, so reflection can't get its width.
    Unsized { type_name: String },
    /// Any other error, such as an error from naming a container.
    Other(Error),
}

impl From<Error> for ReferenceError {
    fn from(err: Error) -> Self {
        Self::Other(err)
    }
}

impl From<ReferenceError> for Error {
    /// The public form of the error, for a caller that has no field to name, such as
    /// [`RegistryBuilder::format_of`]. An unsupported type is a [`Error::ReflectionError`].
    fn from(err: ReferenceError) -> Self {
        match err {
            ReferenceError::Unsupported { type_name, message } => {
                Self::ReflectionError { type_name, message }
            }
            ReferenceError::Opaque { type_name } => Self::ReflectionError {
                type_name,
                message: "the type is opaque (`#[facet(opaque)]`), so it has no format".to_string(),
            },
            ReferenceError::Unsized { type_name } => Self::ReflectionError {
                type_name,
                message: "the integer type has no fixed size, so it has no format".to_string(),
            },
            ReferenceError::Other(err) => err,
        }
    }
}

/// Names a container, given the namespace of a transparent wrapper around it, if any.
type NameOf<'a> = dyn FnMut(&Shape, Option<&Namespace>) -> Result<QualifiedTypeName, Error> + 'a;

/// The [`Format`] of a reference to `shape`, naming every container it reaches with `name_of`.
///
/// This is the structure of the reference alone: `Option`, sequences, sets, maps, tuples, arrays,
/// pointers and transparent wrappers are unwrapped, and a container is named by `name_of`, so that
/// however deeply a container is nested its name comes from one place.
///
/// A transparent wrapper is referred to as the type it wraps, however long the chain of wrappers.
/// The innermost wrapper with an `fg::namespace` of its own sets the namespace for that type and
/// everything within it, as a container's own namespace does for its fields, so `name_of` is
/// given that namespace (`wrapper`) along with the container to name. A chain of wrappers that is
/// bytes (see [`transparent_bytes`]) is bytes at each depth.
///
/// The checks of a chain of wrappers occur in this order: [`strip_transparent`] (so
/// [`Error::NamespaceOnTransparentField`] comes first), then [`transparent_bytes`].
fn reference_format(
    shape: &Shape,
    wrapper: Option<&Namespace>,
    name_of: &mut NameOf,
) -> Result<Format, ReferenceError> {
    let (inner, inner_wrapper) = strip_transparent(shape)?;
    if let Some(format) = transparent_bytes(shape)? {
        return Ok(format);
    }
    let shape = inner;
    let wrapper = inner_wrapper.as_ref().or(wrapper);

    // serde writes a `PhantomData` as a unit, as it writes `()`, although facet gives it as a unit
    // struct.
    if is_phantom_data(shape) {
        return Ok(Format::Unit);
    }

    // A struct or enum is a container whatever its `Def`, as `format_container` registers it:
    // facet gives some std types that are user structs, such as `Range`, `Def::Scalar`. Only
    // `Option` (an enum with `Def::Option`) and anonymous tuples are structural.
    let is_container = match &shape.ty {
        Type::User(UserType::Struct(struct_type)) => struct_type.kind != StructKind::Tuple,
        Type::User(UserType::Enum(_)) => !matches!(shape.def, Def::Option(_)),
        _ => false,
    };
    if is_container {
        return Ok(Format::TypeName(name_of(shape, wrapper)?));
    }

    let format = match shape.def {
        Def::Scalar => match type_to_format(shape)? {
            Some(format) => format,
            None => {
                return Err(ReferenceError::Unsupported {
                    type_name: shape.to_string(),
                    message: "Scalar type is not supported".to_string(),
                });
            }
        },
        Def::List(inner_list_def) => Format::Seq(Box::new(reference_format(
            inner_list_def.t(),
            wrapper,
            name_of,
        )?)),
        Def::Option(option_def) => Format::Option(Box::new(reference_format(
            option_def.t(),
            wrapper,
            name_of,
        )?)),
        Def::Map(map_def) => Format::Map {
            key: Box::new(reference_format(map_def.k(), wrapper, name_of)?),
            value: Box::new(reference_format(map_def.v(), wrapper, name_of)?),
        },
        Def::Set(set_def) => {
            Format::Set(Box::new(reference_format(set_def.t(), wrapper, name_of)?))
        }
        Def::Array(array_def) => Format::TupleArray {
            content: Box::new(reference_format(array_def.t(), wrapper, name_of)?),
            size: array_def.n,
        },
        Def::Undefined => {
            if let Type::User(UserType::Struct(struct_type)) = &shape.ty
                && struct_type.kind == StructKind::Tuple
                && !struct_type.fields.is_empty()
            {
                let mut tuple_formats = vec![];
                for field in struct_type.fields {
                    tuple_formats.push(reference_format(field.shape(), wrapper, name_of)?);
                }
                return Ok(Format::Tuple(tuple_formats));
            }

            if shape.type_identifier == "()" {
                Format::Unit
            } else if let Type::Pointer(PointerType::Reference(pt) | PointerType::Raw(pt)) =
                &shape.ty
            {
                // For pointer types like &'static str, get the format of the target type
                reference_format(pt.target, wrapper, name_of)?
            } else {
                // A shape with `Def::Undefined` that is not a struct, an enum or a pointer, such
                // as the shape of a field or a type with `#[facet(opaque)]`. Reflection can't see
                // its type.
                return Err(ReferenceError::Opaque {
                    type_name: shape.to_string(),
                });
            }
        }
        Def::Slice(slice_def) => {
            Format::Seq(Box::new(reference_format(slice_def.t(), wrapper, name_of)?))
        }
        Def::Pointer(pointer_def) => {
            // serde writes a `Weak<T>` as `Option<T>`, not as `T` (#414).
            if matches!(
                pointer_def.known,
                Some(KnownPointer::RcWeak | KnownPointer::ArcWeak)
            ) {
                return Err(ReferenceError::Unsupported {
                    type_name: shape.to_string(),
                    message: "Weak pointer is not supported".to_string(),
                });
            }
            // Handle Pointer (Box, Arc, etc.) by recursively processing the inner type
            if let Some(inner_shape) = pointer_def.pointee {
                reference_format(inner_shape, wrapper, name_of)?
            } else {
                // Fallback for pointers without a known pointee
                Format::Unit
            }
        }
        _ => {
            // For example `Result`, which is not supported
            return Err(ReferenceError::Unsupported {
                type_name: shape.to_string(),
                message: "Type is not supported".to_string(),
            });
        }
    };

    Ok(format)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "namespace_tests.rs"]
mod namespace_tests;

#[cfg(test)]
#[path = "reference_tests.rs"]
mod reference_tests;
