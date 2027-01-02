//! The check for a tuple that is too long for a language's runtime.

#[cfg(feature = "kotlin")]
use crate::generation::CodeGeneratorConfig;
use crate::{
    Registry,
    generation::{GenerationError, collision::TypeName, invalid},
    reflection::format::{Format, FormatHolder},
};

/// Reject a registry that holds a tuple of more than `max` elements.
///
/// Run this check before anything is written, so that a registry that fails produces no
/// output. A tuple struct or a tuple variant can have any number of fields, because the
/// generated code declares a type for each.
///
/// # Errors
///
/// Returns [`GenerationError::Invalid`] that names the first type that holds such a tuple. The
/// message starts with `language`, and `limit` tells the reader what stops at `max` elements.
pub(crate) fn check_tuple_sizes(
    registry: &Registry,
    language: &str,
    max: usize,
    limit: &str,
) -> Result<(), GenerationError> {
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
    Ok(())
}

/// Reject a module when a plugin declares that the module uses a tuple of more than `max`
/// elements (see [`declared_formats`](CodeGeneratorConfig::declared_formats)).
///
/// Run this check after [`check_tuple_sizes`] and before anything is written.
///
/// # Errors
///
/// Returns [`GenerationError::Invalid`] that names the first plugin that declares such a tuple,
/// and the module. The message starts with `language`, and `limit` tells the reader what stops
/// at `max` elements.
#[cfg(feature = "kotlin")]
pub(crate) fn check_declared_tuple_sizes(
    config: &CodeGeneratorConfig,
    language: &str,
    max: usize,
    limit: &str,
) -> Result<(), GenerationError> {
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
