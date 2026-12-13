//! The check for a tuple that is too long for a language's runtime.

use std::io::Result;

use crate::{
    Registry,
    generation::{CodeGeneratorConfig, collision::TypeName, invalid},
    reflection::format::{Format, FormatHolder},
};

/// Reject a module that holds a tuple of more than `max` elements. The module has the types of
/// `registry` and the formats that the plugins declare in `config` (see
/// [`declared_formats`](CodeGeneratorConfig::declared_formats)).
///
/// Run this check before anything is written, so that a registry that fails produces no
/// output. A tuple struct or a tuple variant can have any number of fields, because the
/// generated code declares a type for each.
///
/// # Errors
///
/// Returns [`ErrorKind::InvalidInput`] that names the first type that holds such a tuple. If no
/// type holds one, the error names the first plugin that declares one, and the module. The
/// message starts with `language`, and `limit` tells the reader what stops at `max` elements.
pub(crate) fn check_tuple_sizes(
    registry: &Registry,
    config: &CodeGeneratorConfig,
    language: &str,
    max: usize,
    limit: &str,
) -> Result<()> {
    for (name, container) in registry {
        let longest = longest_tuple(container);
        if longest > max {
            return Err(invalid(format!(
                "{language}: {type_name} holds a tuple of {longest} elements, but {limit}; \
                 group some of its elements into a struct or a nested tuple",
                type_name = TypeName(name),
            )));
        }
    }
    for declared in config.declared_formats() {
        let longest = longest_tuple(&declared.format);
        if longest > max {
            return Err(invalid(format!(
                "{language}: plugin {plugin} declares that module `{module}` uses a tuple of \
                 {longest} elements, but {limit}; group some of its elements into a struct or \
                 a nested tuple",
                plugin = declared.plugin,
                module = config.module_name(),
            )));
        }
    }
    Ok(())
}

/// The number of elements of the longest tuple in `holder`, or 0 if it holds no tuple.
fn longest_tuple(holder: &impl FormatHolder) -> usize {
    let mut longest = 0;
    holder.visit(&mut |format| {
        if let Format::Tuple(formats) = format {
            longest = longest.max(formats.len());
        }
    });
    longest
}
