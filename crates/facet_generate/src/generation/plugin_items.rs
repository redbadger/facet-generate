//! The items that the plugins add to one module: how they are collected, the
//! checks of their names, and the code and the files that they become.
//!
//! An item comes from [`EmitterPlugin::type_items`] or from
//! [`EmitterPlugin::module_items`]. The generator of each language, and the
//! `emit!` macro of the tests, use the functions of this module to collect and
//! to write the items.

use std::{collections::BTreeMap, fmt, io, sync::Arc};

use super::{
    CodeGeneratorConfig, Container, Emitter,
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

    /// The phrase for the item in an error message. It gives the
    /// [origin](Item::origin) of the item, or else the type to which the item
    /// belongs.
    pub(crate) fn describe(&self) -> String {
        let origin = match (self.item.origin_phrase(), &self.owner) {
            (Some(origin), _) => format!(" for {origin}"),
            (None, Some(owner)) => format!(" for {}", TypeName(owner)),
            (None, None) => String::new(),
        };
        format!(
            "`{}`, which `{}` declares{origin}",
            self.item.name(),
            self.plugin
        )
    }

    fn name(&self) -> &str {
        self.item.name()
    }

    /// Whether the name of the item is a value in TypeScript.
    #[cfg(feature = "typescript")]
    pub(crate) const fn is_value(&self) -> bool {
        matches!(self.item.kind(), ItemKind::Class | ItemKind::Function)
    }

    /// The code of the item.
    #[cfg(feature = "typescript")]
    pub(crate) fn code(&self) -> &str {
        self.item.code().as_str()
    }

    const fn is_type(&self) -> bool {
        matches!(self.item.kind(), ItemKind::Class | ItemKind::Interface)
    }

    #[cfg(any(feature = "kotlin", feature = "typescript", feature = "csharp"))]
    fn declares_name(&self) -> bool {
        self.item.kind() != ItemKind::Extension
    }

    /// Whether a Kotlin import of the name of the item would hide the item.
    ///
    /// A function that belongs to a type has that type in its signature, so an
    /// imported function with the same name is a different overload. The module
    /// can use both.
    #[cfg(feature = "kotlin")]
    pub(crate) fn is_hidden_by_import(&self) -> bool {
        self.is_type() || (self.item.kind() == ItemKind::Function && self.owner.is_none())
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

/// The items that the plugins of `lang` add to one module: first the items of
/// each type (see [`type_items`]), and then the items of the module.
///
/// `requalified` is the registry from which the types are written, and `view`
/// has the registry in registry spelling.
///
/// # Errors
///
/// Returns an error if a plugin cannot make its items.
pub(crate) fn collect_items<L: LanguageTag>(
    lang: &L,
    requalified: &Registry,
    view: &ModuleView,
) -> io::Result<Vec<PluginItem>> {
    let mut items = type_items(lang, requalified)?;
    for plugin in lang.plugins().iter().enumerate() {
        for item in plugin.1.module_items(view)? {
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
/// Returns an error if a plugin cannot make its items.
pub(crate) fn type_items<L: LanguageTag>(
    lang: &L,
    registry: &Registry,
) -> io::Result<Vec<PluginItem>> {
    let mut items = Vec::new();
    for container in registry.iter().map(Container::from) {
        let ctx = lang.context(&container);
        for plugin in lang.plugins().iter().enumerate() {
            for item in plugin.1.type_items(&ctx)? {
                items.push(PluginItem::new(plugin, Some(container.name), item));
            }
        }
    }
    Ok(items)
}

/// A name that a plugin declares at module scope.
#[derive(Clone)]
pub(crate) struct DeclaredName<'a> {
    pub(crate) name: String,
    /// The position of the plugin in the list of plugins.
    pub(crate) plugin_index: usize,
    /// The name of the plugin.
    pub(crate) plugin: &'a str,
    /// The item that declares the name, or `None` if the name comes from
    /// [`EmitterPlugin::module_declarations`] or from the code of
    /// [`EmitterPlugin::module_helpers`].
    pub(crate) item: Option<&'a PluginItem>,
}

impl<'a> From<&'a PluginItem> for DeclaredName<'a> {
    fn from(item: &'a PluginItem) -> Self {
        Self {
            name: item.name().to_string(),
            plugin_index: item.plugin_index,
            plugin: &item.plugin,
            item: Some(item),
        }
    }
}

impl DeclaredName<'_> {
    /// The type to which the declaration belongs.
    fn owner(&self) -> Option<&QualifiedTypeName> {
        self.item.and_then(|item| item.owner.as_ref())
    }
}

/// The phrase for the name in an error message.
impl fmt::Display for DeclaredName<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.item {
            Some(item) => f.write_str(&item.describe()),
            None => write!(f, "`{}`, which `{}` declares", self.name, self.plugin),
        }
    }
}

/// The names that each plugin declares at module scope in the module of
/// `config`: the names of its [`EmitterPlugin::module_declarations`], then the
/// names of its `items`.
///
/// A check that reads the names of the plugins must use this function, so that
/// it reads the names of each hook.
#[cfg(any(feature = "kotlin", feature = "typescript", feature = "csharp"))]
pub(crate) fn declared_names<'a, L>(
    plugins: &'a [Arc<dyn EmitterPlugin<L>>],
    config: &CodeGeneratorConfig,
    items: &'a [PluginItem],
) -> Vec<DeclaredName<'a>> {
    let mut names = Vec::new();
    for (plugin_index, plugin) in plugins.iter().enumerate() {
        names.extend(
            plugin
                .module_declarations(config)
                .into_iter()
                .map(|name| DeclaredName {
                    name,
                    plugin_index,
                    plugin: plugin.name(),
                    item: None,
                }),
        );
        names.extend(
            items
                .iter()
                .filter(|item| item.plugin_index == plugin_index && item.declares_name())
                .map(DeclaredName::from),
        );
    }
    names
}

const RENAME: &str = "with `#[facet(rename = \"...\")]`";

/// The error for the type `name`, which has the name of `declared`.
pub(crate) fn type_clash(
    language: &str,
    name: &QualifiedTypeName,
    declared: &DeclaredName,
) -> io::Error {
    registry_clash(language, TypeName(name), name, declared)
}

/// The error for `what`, which the generator declares for the type `name` and
/// which has the name of `declared`.
pub(crate) fn registry_clash(
    language: &str,
    what: impl fmt::Display,
    name: &QualifiedTypeName,
    declared: &DeclaredName,
) -> io::Error {
    let fix = match declared.owner() {
        None => format!("Rename the type {RENAME}"),
        Some(owner) if owner != name => format!("Rename one of the types {RENAME}"),
        // Both names come from one type, so a new name for it can have no
        // effect.
        Some(_) => format!("Change the name of the item in `{}`", declared.plugin),
    };
    clash(language, what, declared, &fix)
}

/// The error for the constructor function of a variant, `what`, which has the
/// name of `declared`.
#[cfg(feature = "typescript")]
pub(crate) fn variant_clash(
    language: &str,
    what: impl fmt::Display,
    declared: &DeclaredName,
) -> io::Error {
    let or_type = declared.owner().map_or("", |_| " or the type");
    let fix = format!("Rename the variant{or_type} {RENAME}");
    clash(language, what, declared, &fix)
}

fn clash(language: &str, what: impl fmt::Display, declared: &DeclaredName, fix: &str) -> io::Error {
    invalid(format!(
        "{language}: {what} has the same name as {declared}. {fix}"
    ))
}

/// The error for two declarations of plugins that have the same name.
pub(crate) fn declaration_clash(
    language: &str,
    first: &DeclaredName,
    second: &DeclaredName,
) -> io::Error {
    let what = if first.item.is_some() && second.item.is_some() {
        "items"
    } else {
        "declarations"
    };
    let fix = match (first.owner(), second.owner()) {
        (Some(a), Some(b)) if a != b => format!("Rename one of the types {RENAME}"),
        (Some(_), None) | (None, Some(_)) => format!("Rename the type {RENAME}"),
        _ if first.plugin_index == second.plugin_index => {
            format!("Change one of the names in `{}`", first.plugin)
        }
        _ => "Use only one of the plugins, or change one of the names".to_string(),
    };
    invalid(format!(
        "{language}: two {what} have the same name: {first}, and {second}. {fix}"
    ))
}

/// Fails if the code of an item does not contain its name, or if an item
/// declares a type with the name of a type in `registry`, or of another item.
///
/// The other checks read the names of the items too, so this check comes first.
pub(crate) fn check_items(
    registry: &Registry,
    rules: &NamingRules,
    items: &[PluginItem],
) -> io::Result<()> {
    if let Some(item) = items.iter().find(|item| !item.code_has_name()) {
        return Err(invalid(format!(
            "{}: the code of {}, does not contain that name. Give the item the name that its \
             code declares",
            rules.language,
            item.describe()
        )));
    }

    let types: BTreeMap<String, &QualifiedTypeName> = registry
        .keys()
        .map(|name| ((rules.type_case)(&name.name), name))
        .collect();
    let mut seen: BTreeMap<&str, &PluginItem> = BTreeMap::new();
    for item in items.iter().filter(|item| item.is_type()) {
        if let Some(name) = types.get(item.name()) {
            return Err(type_clash(rules.language, name, &item.into()));
        }
        if let Some(first) = seen.insert(item.name(), item) {
            return Err(declaration_clash(
                rules.language,
                &first.into(),
                &item.into(),
            ));
        }
    }
    Ok(())
}

/// Fails if an item declares a type with the name of a module declaration, such
/// as the `Bytes` alias of the JSON plugin in Kotlin. Kotlin and C# reject the
/// second one.
#[cfg(any(feature = "kotlin", feature = "csharp"))]
pub(crate) fn check_items_with_declarations<L>(
    language: &str,
    plugins: &[Arc<dyn EmitterPlugin<L>>],
    config: &CodeGeneratorConfig,
    items: &[PluginItem],
) -> io::Result<()> {
    for declaration in declared_names(plugins, config, &[]) {
        if let Some(item) = items
            .iter()
            .find(|item| item.is_type() && item.name() == declaration.name)
        {
            return Err(declaration_clash(language, &declaration, &item.into()));
        }
    }
    Ok(())
}

/// Writes the type `container`, and then its items.
///
/// # Errors
///
/// Returns an error if a plugin cannot make its code for the type, or if writing
/// to `w` fails.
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
                "{language}: {}, cannot go in its own file `{file_name}`, because {reason}",
                item.describe()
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
                    group.file_name,
                    group.items[0].describe()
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
                "{language}: {}, cannot go in its own file, because {reason}",
                item.describe()
            )))
        })
}
