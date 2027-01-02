use super::code::Code;

/// One declaration that a plugin adds to a module.
///
/// An item holds the name of a declaration and its code together. So the
/// generator can compare the name with the other names of the module, and the
/// plugin does not have to list the name anywhere else. Return the items that
/// belong to one type from
/// [`type_items`](super::plugin::EmitterPlugin::type_items), and the other items
/// from [`module_items`](super::plugin::EmitterPlugin::module_items).
///
/// The generator writes a blank line before each item. So do not put a blank line
/// at the start or at the end of the code.
///
/// Give each name as the generated code declares it, without type parameters. If
/// the code does not contain the name as a whole word, the generator returns an
/// error.
///
/// # Which constructor to use
///
/// The constructor says what the name declares. The generator uses it to find
/// two declarations that cannot have the same name.
///
/// | Constructor | Swift | Kotlin | C# | TypeScript |
/// |---|---|---|---|---|
/// | [`class`](Self::class) | `struct`, `class`, `enum`, `actor` | `class`, `object` | `class`, `record`, `struct`, `enum` | `class`, `enum` |
/// | [`interface`](Self::interface) | `protocol`, `typealias` | `interface`, `typealias` | `interface` | `interface`, `type` |
/// | [`function`](Self::function) | `func`, `let` | `fun`, `val` | not available | `function`, `const` |
/// | [`extension`](Self::extension) | `extension` | extension function or property | `partial class` of a generated class | `interface` that merges with a generated class |
///
/// C# does not have functions or extension methods in a namespace. Put them in a
/// static class, and use [`class`](Self::class) with the name of that class.
///
/// # Examples
///
/// **Rust**
/// ```
/// use facet_generate::generation::{code::code, plugin::Item};
///
/// let bridge = Item::interface("CoreBridge", code! { public protocol CoreBridge {} });
/// assert_eq!(bridge.name(), "CoreBridge");
/// ```
#[derive(Debug, Clone)]
#[must_use = "an item does nothing unless `type_items` or `module_items` returns it"]
pub struct Item {
    name: String,
    #[cfg_attr(
        not(any(
            feature = "swift",
            feature = "typescript",
            feature = "kotlin",
            feature = "csharp"
        )),
        expect(dead_code, reason = "only the generator of a language reads the kind")
    )]
    kind: ItemKind,
    code: Code,
    own_file: Option<Vec<String>>,
    origin: Option<String>,
}

/// What the name of an [`Item`] declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ItemKind {
    Class,
    Interface,
    Function,
    Extension,
}

impl Item {
    /// A class, or another type with a constructor or values of its own, such as
    /// a struct or an enum. In TypeScript, its name is a type and a value.
    pub fn class(name: impl Into<String>, code: Code) -> Self {
        Self::new(name, ItemKind::Class, code)
    }

    /// An interface, a protocol or a type alias. In TypeScript, its name is a
    /// type only.
    pub fn interface(name: impl Into<String>, code: Code) -> Self {
        Self::new(name, ItemKind::Interface, code)
    }

    /// A function or a constant at module scope. In TypeScript, its name is a
    /// value only, so a type that is not a class can have the same name.
    ///
    /// In Kotlin, an import of the same name would hide a function of a module.
    /// So the generator leaves out such an import. It keeps the import for a
    /// function that belongs to a type (see
    /// [`type_items`](super::plugin::EmitterPlugin::type_items)), because the
    /// function is then an overload of the imported one.
    pub fn function(name: impl Into<String>, code: Code) -> Self {
        Self::new(name, ItemKind::Function, code)
    }

    /// A declaration that adds members to the type `name`: a Swift extension, a
    /// Kotlin extension function or property, a C# `partial class`, or a
    /// TypeScript `interface` that merges with a class. It does not declare
    /// `name`, so the generator does not compare `name` with the other names of
    /// the module.
    pub fn extension(name: impl Into<String>, code: Code) -> Self {
        Self::new(name, ItemKind::Extension, code)
    }

    fn new(name: impl Into<String>, kind: ItemKind, code: Code) -> Self {
        Self {
            name: name.into(),
            kind,
            code,
            own_file: None,
            origin: None,
        }
    }

    /// Puts the item in a file of its own beside the file of the module. The
    /// name of the file is the name of the item, with the extension of the
    /// language. Items with the same name, such as a class and an extension of
    /// it, share one file in the order of the items.
    ///
    /// The file starts with the header of the module, without its helpers. The
    /// header has the imports of the module and `imports`. Each string has the
    /// form that [`EmitterPlugin::imports`](super::plugin::EmitterPlugin::imports)
    /// has for the language:
    ///
    /// | Language | Form | Example |
    /// |---|---|---|
    /// | Swift | a module name | `Foundation` |
    /// | Kotlin | an `import` line | `import com.example.CoreFfi` |
    /// | C# | a `using` directive | `using Example.Shared;` |
    ///
    /// In Kotlin, the import of a class replaces a module import of a class
    /// with the same name, because Kotlin rejects two such imports. The
    /// generator takes a name that starts with an upper-case letter as the name
    /// of a class. So an upper-case function also replaces a module import of a
    /// class with the same name. To keep the module import, import the function
    /// with an alias (`as`).
    ///
    /// Only an installer writes the file. The `output` function of a generator
    /// writes one file, so it returns an error for such an item. A module in
    /// TypeScript always has one file, so there the installer also returns an
    /// error.
    ///
    /// The installer returns an error if the file is the file of the module, or
    /// if the names of two files differ only in case. Some file systems do not
    /// tell such files apart.
    ///
    /// # Examples
    ///
    /// **Rust**
    /// ```
    /// use facet_generate::generation::{code::code, plugin::Item};
    ///
    /// let bridge = Item::class("FfiBridge", code! { class FfiBridge(private val ffi: CoreFfi) })
    ///     .in_own_file(["import com.example.CoreFfi"]);
    /// assert!(bridge.own_file().is_some());
    /// ```
    pub fn in_own_file(mut self, imports: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.own_file = Some(imports.into_iter().map(Into::into).collect());
        self
    }

    /// Says for what the plugin declares the item, such as
    /// `` the effect group `Store` ``. If the name of the item is the same as
    /// another name, the error gives `origin`, so that the user sees what to
    /// change.
    ///
    /// An item from [`type_items`](super::plugin::EmitterPlugin::type_items) does
    /// not need an origin. Without one, the error gives the type to which the item
    /// belongs.
    ///
    /// **Error message**
    /// ```text
    /// `StoreHandler`, which `EffectHandlerPlugin` declares for the effect group `Store`
    /// ```
    pub fn origin(mut self, origin: impl Into<String>) -> Self {
        self.origin = Some(origin.into());
        self
    }

    /// The name of the declaration.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The code of the declaration.
    #[must_use]
    pub const fn code(&self) -> &Code {
        &self.code
    }

    /// The imports of the item's own file, or `None` if the item goes in the
    /// file of the module.
    #[must_use]
    pub fn own_file(&self) -> Option<&[String]> {
        self.own_file.as_deref()
    }

    #[cfg(any(
        feature = "swift",
        feature = "typescript",
        feature = "kotlin",
        feature = "csharp"
    ))]
    pub(crate) fn origin_phrase(&self) -> Option<&str> {
        self.origin.as_deref()
    }

    #[cfg(any(
        feature = "swift",
        feature = "typescript",
        feature = "kotlin",
        feature = "csharp"
    ))]
    pub(crate) const fn kind(&self) -> ItemKind {
        self.kind
    }
}
