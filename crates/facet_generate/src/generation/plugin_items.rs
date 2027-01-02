//! The items that the plugins add to one module: the checks of their names, and
//! the code and the files that they become.

use std::{collections::BTreeMap, io, sync::Arc};

use super::{
    CodeGeneratorConfig,
    collision::TypeName,
    indent::IndentWrite,
    invalid,
    item::{Item, ItemKind},
    module_view::ModuleView,
    naming::NamingRules,
    plugin::EmitterPlugin,
};
use crate::{Registry, reflection::format::QualifiedTypeName};

/// An [`Item`], with the plugin that returned it.
#[derive(Debug)]
pub(crate) struct PluginItem {
    /// The position of the plugin in the list of plugins.
    #[cfg_attr(
        not(any(feature = "kotlin", feature = "typescript", feature = "csharp")),
        expect(dead_code, reason = "Swift has no check that needs it")
    )]
    plugin_index: usize,
    /// The name of the plugin.
    plugin: String,
    item: Item,
}

impl PluginItem {
    /// The phrase for the item in an error message.
    pub(crate) fn describe(&self) -> String {
        let origin = self
            .item
            .origin_phrase()
            .map(|origin| format!(" for {origin}"))
            .unwrap_or_default();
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

    #[cfg_attr(
        not(any(feature = "kotlin", feature = "typescript", feature = "csharp")),
        expect(dead_code, reason = "Swift has no check that needs it")
    )]
    fn declares_name(&self) -> bool {
        self.item.kind() != ItemKind::Extension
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

/// The items that each plugin adds to the module of `view`, in the order of the
/// plugins.
///
/// # Errors
///
/// Returns an error if a plugin cannot make its items.
pub(crate) fn module_items<L>(
    plugins: &[Arc<dyn EmitterPlugin<L>>],
    view: &ModuleView,
) -> io::Result<Vec<PluginItem>> {
    let mut items = Vec::new();
    for (plugin_index, plugin) in plugins.iter().enumerate() {
        for item in plugin.module_items(view)? {
            items.push(PluginItem {
                plugin_index,
                plugin: plugin.name().to_string(),
                item,
            });
        }
    }
    Ok(items)
}

/// A name that a plugin declares at module scope.
#[cfg(any(feature = "kotlin", feature = "typescript", feature = "csharp"))]
pub(crate) struct DeclaredName<'a> {
    pub(crate) name: String,
    /// The position of the plugin in the list of plugins.
    pub(crate) plugin_index: usize,
    /// The item that declares the name, or `None` if the name comes from
    /// [`EmitterPlugin::module_declarations`].
    pub(crate) item: Option<&'a PluginItem>,
}

#[cfg(feature = "typescript")]
impl DeclaredName<'_> {
    /// The phrase for the name in an error message. `plugins` are the plugins
    /// that [`declared_names`] got.
    pub(crate) fn describe<L>(&self, plugins: &[Arc<dyn EmitterPlugin<L>>]) -> String {
        self.item.map_or_else(
            || {
                let plugin = plugins[self.plugin_index].name();
                format!("`{}`, which `{plugin}` declares", self.name)
            },
            PluginItem::describe,
        )
    }
}

/// The names that each plugin declares at module scope in the module of
/// `config`: the names of its [`EmitterPlugin::module_declarations`], then the
/// names of its `items`.
///
/// A check that reads the names of the plugins must use this function, so that
/// it reads the names of both hooks.
#[cfg(any(feature = "kotlin", feature = "typescript", feature = "csharp"))]
pub(crate) fn declared_names<'a, L>(
    plugins: &[Arc<dyn EmitterPlugin<L>>],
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
                    item: None,
                }),
        );
        names.extend(
            items
                .iter()
                .filter(|item| item.plugin_index == plugin_index && item.declares_name())
                .map(|item| DeclaredName {
                    name: item.name().to_string(),
                    plugin_index,
                    item: Some(item),
                }),
        );
    }
    names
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
            return Err(invalid(format!(
                "{}: {} has the same name as {}. Rename the type with \
                 `#[facet(rename = \"...\")]`",
                rules.language,
                TypeName(name),
                item.describe(),
            )));
        }
        if let Some(first) = seen.insert(item.name(), item) {
            return Err(invalid(format!(
                "{}: two items have the same name: {}, and {}",
                rules.language,
                first.describe(),
                item.describe(),
            )));
        }
    }
    Ok(())
}

/// Fails if an item declares a type with the name of a module declaration, such
/// as the `Bytes` alias of the JSON plugin. Kotlin rejects the second one.
#[cfg(feature = "kotlin")]
pub(crate) fn check_items_with_declarations(
    plugins: &[Arc<dyn EmitterPlugin<super::kotlin::Kotlin>>],
    config: &CodeGeneratorConfig,
    items: &[PluginItem],
) -> io::Result<()> {
    let declared = declared_names(plugins, config, items);
    let declarations = declared.iter().filter(|declared| declared.item.is_none());
    for declaration in declarations {
        if let Some(item) = items
            .iter()
            .find(|item| item.is_type() && item.name() == declaration.name)
        {
            return Err(invalid(format!(
                "Kotlin: {}, has the same name as a declaration of `{}`",
                item.describe(),
                plugins[declaration.plugin_index].name(),
            )));
        }
    }
    Ok(())
}

/// Writes each item that goes in the file of the module, with a blank line
/// before it.
pub(crate) fn write_items(w: &mut dyn IndentWrite, items: &[PluginItem]) -> io::Result<()> {
    for PluginItem { item, .. } in items {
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
