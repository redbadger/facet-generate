//! The items that the plugins add to one module: how they are collected, the
//! checks of their names, and the code and the files that they become.
//!
//! An item comes from [`EmitterPlugin::type_items`] or from
//! [`EmitterPlugin::module_items`]. The generator of each language, and the
//! `emit!` macro of the tests, use the functions of this module to collect and
//! to write the items.

use std::{collections::BTreeMap, fmt, io, sync::Arc};

#[cfg(any(feature = "kotlin", feature = "swift", feature = "csharp"))]
use super::CodeGeneratorConfig;
use super::{
    Container, Emitter, GenerationError,
    collision::TypeName,
    indent::IndentWrite,
    invalid,
    item::{Item, ItemKind},
    module_view::ModuleView,
    naming::NamingRules,
    plugin::{EmitContext, EmitterPlugin},
};
use crate::{Registry, reflection::format::QualifiedTypeName};

/// What this module reads from a language tag.
pub(crate) trait LanguageTag: Sized {
    /// The plugins of the tag, in order.
    fn plugins(&self) -> &[Arc<dyn EmitterPlugin<Self>>];

    /// The context that the plugins get for the top-level type `container`.
    fn context<'a>(&'a self, container: &'a Container<'a>) -> EmitContext<'a>;
}

/// An [`Item`], with the plugin that returned it.
#[derive(Debug)]
pub(crate) struct PluginItem {
    /// The position of the plugin in the list of plugins.
    plugin_index: usize,
    /// The name of the plugin.
    plugin: String,
    /// The type to which the item belongs, with its registry name. It is `None`
    /// if the item belongs to the module.
    owner: Option<QualifiedTypeName>,
    item: Item,
}

impl PluginItem {
    fn new<L>(
        (plugin_index, plugin): (usize, &Arc<dyn EmitterPlugin<L>>),
        owner: Option<&QualifiedTypeName>,
        item: Item,
    ) -> Self {
        Self {
            plugin_index,
            plugin: plugin.name().to_string(),
            owner: owner.cloned(),
            item,
        }
    }

    pub(crate) fn name(&self) -> &str {
        self.item.name()
    }

    /// Whether the name of the item is a value in TypeScript.
    #[cfg(feature = "typescript")]
    pub(crate) const fn is_value(&self) -> bool {
        matches!(
            self.item.kind(),
            ItemKind::Class | ItemKind::Function | ItemKind::Constant
        )
    }

    /// The code of the item.
    #[cfg(any(feature = "typescript", feature = "csharp"))]
    pub(crate) fn code(&self) -> &str {
        self.item.code().as_str()
    }

    const fn is_type(&self) -> bool {
        matches!(self.item.kind(), ItemKind::Class | ItemKind::Interface)
    }

    /// Whether a Kotlin import of the name of the item would hide the item.
    ///
    /// A function that belongs to a type has that type in its signature, so an
    /// imported function with the same name is a different overload. The module
    /// can use both. A constant has no overloads, so the import always hides it.
    #[cfg(feature = "kotlin")]
    pub(crate) const fn is_hidden_by_import(&self) -> bool {
        match self.item.kind() {
            ItemKind::Class | ItemKind::Interface | ItemKind::Constant => true,
            ItemKind::Function => self.owner.is_none(),
            ItemKind::Extension => false,
        }
    }

    /// Whether the code of the item contains its name as a whole word. A
    /// character that escapes an identifier (`` ` `` or `@`) is not part of the
    /// word.
    fn code_has_name(&self) -> bool {
        let in_word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
        let (code, name) = (self.item.code().as_str(), self.name());
        !name.is_empty()
            && code.match_indices(name).any(|(start, _)| {
                !code[..start].ends_with(in_word)
                    && !code[start + name.len()..].starts_with(in_word)
            })
    }
}

/// The phrase for the item in an error message. It gives the
/// [origin](Item::origin) of the item, or else the type to which the item
/// belongs.
impl fmt::Display for PluginItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}`, which `{}` declares", self.name(), self.plugin)?;
        match (self.item.origin_phrase(), &self.owner) {
            (Some(origin), _) => write!(f, " for {origin}"),
            (None, Some(owner)) => write!(f, " for {}", TypeName(owner)),
            (None, None) => Ok(()),
        }
    }
}

/// The items that the plugins of `lang` add to one module: first the items of
/// each type (see [`type_items`]), and then the items of the module.
///
/// `requalified` is the registry from which the types are written, and `view`
/// has the registry in registry spelling.
///
/// # Errors
///
/// Returns the error of a plugin that cannot make its items, with the
/// [`GenerationError`] inside.
pub(crate) fn collect_items<L: LanguageTag>(
    lang: &L,
    requalified: &Registry,
    view: &ModuleView,
) -> io::Result<Vec<PluginItem>> {
    let mut items = type_items(lang, requalified)?;
    for plugin in lang.plugins().iter().enumerate() {
        for item in plugin
            .1
            .module_items(view)
            .map_err(GenerationError::into_io)?
        {
            items.push(PluginItem::new(plugin, None, item));
        }
    }
    Ok(items)
}

/// The items that the plugins of `lang` add to each type of `registry`. They are
/// in the order of the types, and for each type in the order of the plugins.
///
/// # Errors
///
/// Returns the error of a plugin that cannot make its items, with the
/// [`GenerationError`] inside.
pub(crate) fn type_items<L: LanguageTag>(
    lang: &L,
    registry: &Registry,
) -> io::Result<Vec<PluginItem>> {
    let mut items = Vec::new();
    for container in registry.iter().map(Container::from) {
        let ctx = lang.context(&container);
        for plugin in lang.plugins().iter().enumerate() {
            for item in plugin
                .1
                .type_items(&ctx)
                .map_err(GenerationError::into_io)?
            {
                items.push(PluginItem::new(plugin, Some(container.name), item));
            }
        }
    }
    Ok(items)
}

/// The items that declare a name in the module, which is every item that is not
/// an extension.
#[cfg(any(feature = "typescript", feature = "csharp"))]
pub(crate) fn declarations(items: &[PluginItem]) -> impl Iterator<Item = &PluginItem> {
    items
        .iter()
        .filter(|item| item.item.kind() != ItemKind::Extension)
}

const RENAME: &str = "with `#[facet(rename = \"...\")]`";

/// The error for the type `name`, which has the name of `item`.
pub(crate) fn type_clash(language: &str, name: &QualifiedTypeName, item: &PluginItem) -> io::Error {
    registry_clash(language, TypeName(name), name, item)
}

/// The error for `what`, which the generator declares for the type `name` and
/// which has the name of `item`.
pub(crate) fn registry_clash(
    language: &str,
    what: impl fmt::Display,
    name: &QualifiedTypeName,
    item: &PluginItem,
) -> io::Error {
    let fix = match &item.owner {
        None => format!("Rename the type {RENAME}"),
        Some(owner) if owner != name => format!("Rename one of the types {RENAME}"),
        // Both names come from one type, so a new name for it can have no
        // effect.
        Some(_) => format!("Change the name of the item in `{}`", item.plugin),
    };
    clash(language, what, item, &fix)
}

/// The error for the constructor function of a variant, `what`, which has the
/// name of `item`.
#[cfg(feature = "typescript")]
pub(crate) fn variant_clash(
    language: &str,
    what: impl fmt::Display,
    item: &PluginItem,
) -> io::Error {
    let or_type = item.owner.as_ref().map_or("", |_| " or the type");
    let fix = format!("Rename the variant{or_type} {RENAME}");
    clash(language, what, item, &fix)
}

fn clash(language: &str, what: impl fmt::Display, item: &PluginItem, fix: &str) -> io::Error {
    invalid(format!(
        "{language}: {what} has the same name as {item}. {fix}"
    ))
}

/// The error for two items that have the same name.
pub(crate) fn item_clash(language: &str, first: &PluginItem, second: &PluginItem) -> io::Error {
    let fix = match (&first.owner, &second.owner) {
        (Some(a), Some(b)) if a != b => format!("Rename one of the types {RENAME}"),
        (Some(_), None) | (None, Some(_)) => format!("Rename the type {RENAME}"),
        _ if first.plugin_index == second.plugin_index => {
            format!("Change one of the names in `{}`", first.plugin)
        }
        _ => "Use only one of the plugins, or change one of the names".to_string(),
    };
    invalid(format!(
        "{language}: two items have the same name: {first}, and {second}. {fix}"
    ))
}

/// Fails if the code of an item does not contain its name, or if an item
/// declares a type with the name of a type in `registry`, or of another item.
/// Two types with different numbers of type parameters do not clash in C# (see
/// [`NamingRules::type_parameters`]).
///
/// The other checks read the names of the items too, so this check comes first.
pub(crate) fn check_items(
    registry: &Registry,
    rules: &NamingRules,
    items: &[PluginItem],
) -> io::Result<()> {
    if let Some(item) = items.iter().find(|item| !item.code_has_name()) {
        return Err(invalid(format!(
            "{}: the code of {item}, does not contain that name. Give the item the name that its \
             code declares",
            rules.language,
        )));
    }

    let types = registry_types(registry, rules);
    let mut seen: BTreeMap<(&str, usize), &PluginItem> = BTreeMap::new();
    for item in items.iter().filter(|item| item.is_type()) {
        let type_parameters = (rules.type_parameters)(item.item.code().as_str(), item.name());
        // A type of the registry does not have type parameters.
        if type_parameters == 0
            && let Some(name) = types.get(item.name())
        {
            return Err(type_clash(rules.language, name, item));
        }
        if let Some(first) = seen.insert((item.name(), type_parameters), item) {
            return Err(item_clash(rules.language, first, item));
        }
    }
    Ok(())
}

/// The name of each type of `registry` in the generated code.
fn registry_types<'a>(
    registry: &'a Registry,
    rules: &NamingRules,
) -> BTreeMap<String, &'a QualifiedTypeName> {
    registry
        .keys()
        .map(|name| ((rules.type_case)(&name.name), name))
        .collect()
}

/// Fails if a constant has the name of a type in `registry`, of an item that
/// declares a type, or of another constant. Two functions can have one name,
/// because they can be overloads, so this check does not read them.
///
/// TypeScript does not call this check, because its check of all the values of a
/// module includes the constants.
#[cfg(any(feature = "swift", feature = "kotlin"))]
pub(crate) fn check_constants(
    registry: &Registry,
    rules: &NamingRules,
    items: &[PluginItem],
) -> io::Result<()> {
    let types = registry_types(registry, rules);
    let mut seen: BTreeMap<&str, &PluginItem> = items
        .iter()
        .filter(|item| item.is_type())
        .map(|item| (item.name(), item))
        .collect();
    for item in items
        .iter()
        .filter(|item| item.item.kind() == ItemKind::Constant)
    {
        if let Some(name) = types.get(item.name()) {
            return Err(type_clash(rules.language, name, item));
        }
        if let Some(first) = seen.insert(item.name(), item) {
            return Err(item_clash(rules.language, first, item));
        }
    }
    Ok(())
}

/// Writes the type `container`, and then its items.
///
/// # Errors
///
/// Returns an error if writing to `w` fails.
pub(crate) fn write_type<'a, W: IndentWrite, L>(
    w: &mut W,
    container: &Container<'a>,
    lang: &L,
    items: &[PluginItem],
) -> io::Result<()>
where
    Container<'a>: Emitter<L>,
{
    container.write(w, lang)?;
    write_items(w, items, Some(container.name))
}

/// Writes the items that belong to the module and not to a type.
pub(crate) fn write_module_items(w: &mut dyn IndentWrite, items: &[PluginItem]) -> io::Result<()> {
    write_items(w, items, None)
}

/// Writes each item of `owner` that goes in the file of the module, with a blank
/// line before it.
fn write_items(
    w: &mut dyn IndentWrite,
    items: &[PluginItem],
    owner: Option<&QualifiedTypeName>,
) -> io::Result<()> {
    for PluginItem { item, .. } in items.iter().filter(|item| item.owner.as_ref() == owner) {
        if item.own_file().is_none() {
            writeln!(w)?;
            item.code().write(w)?;
        }
    }
    Ok(())
}

/// A source file beside the file of the module, with its final contents.
#[cfg(any(feature = "kotlin", feature = "swift", feature = "csharp"))]
#[derive(Debug)]
pub(crate) struct ItemFile {
    /// The name of the file, with its extension and without its directory.
    pub(crate) file_name: String,
    pub(crate) contents: String,
}

/// The files of the items that go in their own file. Items with the same name go
/// in one file. `module_file` is the name of the file of the module.
/// `write_header` gives the header of the module with the imports of one file
/// added.
///
/// # Errors
///
/// Returns an error if a file would be the file of the module, if the names of
/// two files differ only in case, or if `write_header` fails.
#[cfg(any(feature = "kotlin", feature = "swift", feature = "csharp"))]
pub(crate) fn item_files(
    language: &str,
    items: &[PluginItem],
    module_file: &str,
    config: &CodeGeneratorConfig,
    write_header: impl Fn(&mut super::indent::IndentedWriter<&mut Vec<u8>>, &[String]) -> io::Result<()>,
) -> io::Result<Vec<ItemFile>> {
    use super::indent::IndentedWriter;
    use std::io::Write as _;

    /// The items of one file, and the imports that they need.
    struct Group<'a> {
        file_name: String,
        imports: Vec<String>,
        items: Vec<&'a PluginItem>,
    }

    let extension = module_file.rsplit_once('.').map_or("", |(_, e)| e);
    let mut groups: Vec<Group> = Vec::new();
    for item in items {
        let Some(imports) = item.item.own_file() else {
            continue;
        };
        let file_name = format!("{}.{extension}", item.name());
        let refuse = |reason: String| {
            Err(invalid(format!(
                "{language}: {item}, cannot go in its own file `{file_name}`, because {reason}"
            )))
        };
        if same_file(&file_name, module_file) {
            return refuse(format!("the file of the module is `{module_file}`"));
        }
        match groups
            .iter_mut()
            .find(|group| same_file(&group.file_name, &file_name))
        {
            Some(group) if group.file_name != file_name => {
                return refuse(format!(
                    "the file `{}` of {}, has a name that differs only in case",
                    group.file_name, group.items[0]
                ));
            }
            Some(group) => {
                for import in imports {
                    if !group.imports.contains(import) {
                        group.imports.push(import.clone());
                    }
                }
                group.items.push(item);
            }
            None => groups.push(Group {
                file_name,
                imports: imports.to_vec(),
                items: vec![item],
            }),
        }
    }

    groups
        .into_iter()
        .map(|group| {
            let mut contents = Vec::new();
            write_header(
                &mut IndentedWriter::new(&mut contents, config.indent()),
                &group.imports,
            )?;
            // One blank line comes between the header, if there is one, and the
            // first item. A header can end with a blank line of its own.
            let header = contents.trim_ascii_end().len();
            contents.truncate(header);
            if header > 0 {
                contents.push(b'\n');
            }
            let w = &mut IndentedWriter::new(&mut contents, config.indent());
            for (index, item) in group.items.iter().enumerate() {
                if header > 0 || index > 0 {
                    writeln!(w)?;
                }
                item.item.code().write(w)?;
            }
            Ok(ItemFile {
                file_name: group.file_name,
                contents: String::from_utf8(contents).map_err(io::Error::other)?,
            })
        })
        .collect()
}

/// Whether the file names `a` and `b` can be one file. Some file systems ignore
/// case.
#[cfg(any(feature = "kotlin", feature = "swift", feature = "csharp"))]
fn same_file(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Fails if an item goes in its own file. `reason` says why the caller cannot
/// write that file.
pub(crate) fn reject_item_files(
    language: &str,
    items: &[PluginItem],
    reason: &str,
) -> io::Result<()> {
    items
        .iter()
        .find(|item| item.item.own_file().is_some())
        .map_or(Ok(()), |item| {
            Err(invalid(format!(
                "{language}: {item}, cannot go in its own file, because {reason}"
            )))
        })
}
