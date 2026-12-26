use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    #[error("problem reflecting type '{type_name}': {message}")]
    ReflectionError { type_name: String, message: String },
    /// A generic type that is used with two sets of type arguments. Reflection generates one
    /// type for each generic type, so it can't generate the second set. `generic_type` is the
    /// second use, such as `Page<u32>`. `container` and `field` name the innermost field that uses
    /// it. They are `None` if no field holds the second use, for example if `add_type` adds it.
    #[error("{}", unsupported_generic_type(.container.as_deref(), .field.as_deref(), .generic_type))]
    UnsupportedGenericType {
        container: Option<String>,
        field: Option<String>,
        generic_type: String,
    },
    /// A field whose type, or a type within it, can't be generated, such as `Result` or
    /// `std::time::Duration`. Mark the field `#[facet(skip)]` to leave it out of the generated
    /// type.
    #[error(
        "field `{field}` of `{container}` has type `{field_type}`, which can't be generated because `{unsupported}` is not supported. Mark the field `#[facet(skip)]` to leave it out, or change its type"
    )]
    UnsupportedFieldType {
        container: String,
        field: String,
        field_type: String,
        unsupported: String,
    },
    /// A field that is opaque and not skipped. A field is opaque if it has `#[facet(opaque)]`,
    /// or if its type, or a type within it, has `#[facet(opaque)]`. Reflection can't see the type
    /// of an opaque field, but serde writes the field. So the generated type can't agree with
    /// Rust. Mark the field `#[facet(skip, opaque)]` and `#[serde(skip)]` to leave it out on
    /// both sides. Or mark it `#[facet(opaque, proxy = T)]` to generate it as `T`, where `T`
    /// implements `Facet` and matches what serde writes. The field itself needs both `opaque` and
    /// `proxy`, also if it is opaque only because of its type.
    ///
    /// The one field of a newtype struct is the exception: `skip` has no effect there, so an
    /// opaque field there is a [`ReflectionError`](Self::ReflectionError) with a different fix.
    #[error(
        "field `{field}` of `{container}` is opaque (`#[facet(opaque)]`) but not `#[facet(skip)]`. serde writes the field unless it has `#[serde(skip)]`, so the generated type can't leave it out. Mark the field `#[facet(skip, opaque)]` and `#[serde(skip)]` to leave it out on both sides. Or mark it `#[facet(opaque, proxy = T)]` to generate it as `T`, where `T` implements `Facet` and matches what serde writes. Or give it a type that is not opaque"
    )]
    OpaqueFieldNotSkipped { container: String, field: String },
    /// A field with `#[facet(fg::bytes)]` whose type can't be bytes. The attribute applies to
    /// `Vec<u8>`, `&[u8]`, `[u8; N]`, `Bytes` and an `Option` of one of them.
    #[error(
        "field `{field}` of `{container}` has `#[facet(fg::bytes)]`, but its type `{field_type}` can't be bytes. The attribute applies to `Vec<u8>`, `&[u8]`, `[u8; N]`, `Bytes` and an `Option` of one of them. A transparent wrapper whose field has `fg::bytes` is bytes without the attribute. Remove the attribute or change the type of the field"
    )]
    InvalidBytesField {
        container: String,
        field: String,
        field_type: String,
    },
    /// An enum marked `#[facet(untagged)]`, which isn't supported.
    #[error(
        r#"enum `{0}` is `#[facet(untagged)]`, which is not supported. Use an externally, internally (`#[facet(tag = "...")]`) or adjacently (`#[facet(tag = "...", content = "...")]`) tagged representation"#
    )]
    UntaggedEnum(String),
    /// A field whose type, or a type within it, is an integer that has no fixed size. Reflection
    /// gets the width of an integer from its size. No integer type of Rust is unsized, so only a
    /// hand-written `Facet` implementation can cause this error. `shape` is the unsized type.
    #[error(
        "field `{field}` of `{container}` has type `{field_type}`, which can't be generated because the integer type `{shape}` has no fixed size"
    )]
    LayoutUnsized {
        container: String,
        field: String,
        field_type: String,
        shape: String,
    },
    /// An `fg::namespace` attribute whose data `facet_generate` can't read. `type_name` is the type
    /// that has the attribute, or `Type.field` for a field. `value` is the attribute as facet
    /// gives it.
    #[error(
        r#"`{type_name}` has an `fg::namespace` attribute that can't be read: {value}. Use `#[facet(fg::namespace = "my_ns")]` or `#[facet(fg::namespace)]`"#
    )]
    InvalidNamespaceFormat { type_name: String, value: String },
    /// A namespace name that is not an identifier. `type_name` is the type that has the
    /// `fg::namespace`, `Type.field` for a field, or the type that `add_type_in` adds. `value` is
    /// the name.
    #[error(
        r#"the namespace "{value}" of `{type_name}` is not a valid identifier. A namespace starts with a letter or `_`, and has only letters, digits and `_` after that"#
    )]
    InvalidNamespaceIdentifier { type_name: String, value: String },
    /// One type that is reached in two namespaces. Each type has one home namespace. An
    /// unannotated type takes the namespace of the type or field that holds it, so two holders
    /// in different namespaces give two namespaces for one type. `first` and `second` are in a
    /// fixed order (ROOT first, then by name), so the error does not depend on the order of
    /// `add_type`.
    #[error(
        r#"`{rust_path}` generates as "{type_name}" in two namespaces, "{first}" and "{second}". A type can be in only one namespace. If the type has no namespace of its own, give it one with `#[facet(fg::namespace = "...")]`, or put it in ROOT with `#[facet(fg::namespace)]`. Or put the same `#[facet(fg::namespace = "...")]` on each field that holds it. For a type that you cannot annotate, call `RegistryBuilder::pin_type_in` before you add a type that reaches it. A pin must agree with the type's own `fg::namespace` and with each other pin of the type"#
    )]
    TwoNamespaces {
        type_name: String,
        rust_path: String,
        first: String,
        second: String,
    },
    /// A variant with `#[facet(fg::namespace)]`. The attribute applies to a type or to a field,
    /// not to a variant. Put it on a field of the variant, or on the type that the field refers to.
    #[error(
        "variant `{variant}` of `{enum_name}` has `#[facet(fg::namespace)]`, which a variant can't have. Put the attribute on a field of the variant, or on the type that the field refers to"
    )]
    NamespaceOnVariant { enum_name: String, variant: String },
    /// The field of a `#[facet(transparent)]` wrapper with `#[facet(fg::namespace)]`. Reflection
    /// replaces the wrapper with the type it wraps, so the field is never reflected as a field.
    /// Put the attribute on the wrapper, or on a field that holds the wrapper.
    #[error(
        "the field of the transparent wrapper `{wrapper}` has `#[facet(fg::namespace)]`, which the field of a transparent wrapper can't have. Put the attribute on the wrapper, or on a field that holds the wrapper"
    )]
    NamespaceOnTransparentField { wrapper: String },
    /// A call to `RegistryBuilder::pin_type_in` for a type that doesn't hold a struct or an enum
    /// at all. Examples are `()`, `u32`, `String`, `Vec<u8>`, `Option<u32>`, `PhantomData<T>` and
    /// a transparent wrapper that is bytes. Such a type has no namespace, so a pin of it has
    /// nothing to change.
    ///
    /// `pin_type_in` returns this error only in this case. It takes the builder by value, so the
    /// builder is not available after the error. A caller that pins a type of unknown shape can
    /// check first: `RegistryBuilder::format_of` gives such a type a format that has no
    /// `Format::TypeName` in it.
    #[error(
        "`{type_name}` doesn't hold a struct or an enum, so `pin_type_in` has nothing to put in a namespace"
    )]
    NothingToPin { type_name: String },
    #[error(
        r#"two types generate as "{name}" in namespace "{namespace}": `{existing}` and `{new}`. Rename one with `#[facet(rename = "...")]` or give it its own namespace with `#[facet(fg::namespace = "...")]`"#
    )]
    DuplicateTypeName {
        name: String,
        namespace: String,
        existing: String,
        new: String,
    },
    /// A type reference that names no type in the registry. Reflection registers every type it
    /// refers to, so this is a bug in reflection rather than in the reflected types.
    #[error(
        r#"`{location}` in "{name}" in namespace "{namespace}" refers to "{missing_name}" in namespace "{missing_namespace}", which is not a registered type. This is a bug in facet_generate's reflection; please report it"#
    )]
    DanglingTypeReference {
        name: String,
        namespace: String,
        location: String,
        missing_name: String,
        missing_namespace: String,
    },
}

/// The message of [`Error::UnsupportedGenericType`].
fn unsupported_generic_type(
    container: Option<&str>,
    field: Option<&str>,
    generic_type: &str,
) -> String {
    let what = match (container, field) {
        (Some(container), Some(field)) => {
            format!("field `{field}` of `{container}` uses `{generic_type}`, but")
        }
        _ => format!("`{generic_type}` is added, but"),
    };
    format!(
        "{what} the generic type is already used with different type arguments. Reflection generates one type for each generic type, so use it with one set of type arguments only"
    )
}
