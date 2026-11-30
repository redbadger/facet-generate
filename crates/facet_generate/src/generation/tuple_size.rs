//! The check for a tuple that is too long for a language's runtime.

use std::io::{Error, ErrorKind, Result};

use crate::{
    Registry,
    generation::collision::TypeName,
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
/// Returns [`ErrorKind::InvalidInput`] that names the first type that holds such a tuple. The
/// message starts with `language`, and `limit` tells the reader what stops at `max` elements.
pub(crate) fn check_tuple_sizes(
    registry: &Registry,
    language: &str,
    max: usize,
    limit: &str,
) -> Result<()> {
    for (name, container) in registry {
        let mut longest = 0;
        // The visitor only fails on an unresolved variable, which a finished
        // registry never contains.
        let _ = container.visit(&mut |format| {
            if let Format::Tuple(formats) = format {
                longest = longest.max(formats.len());
            }
            Ok(())
        });
        if longest > max {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                format!(
                    "{language}: {type_name} holds a tuple of {longest} elements, but {limit}; \
                     group some of its elements into a struct or a nested tuple",
                    type_name = TypeName(name),
                ),
            ));
        }
    }
    Ok(())
}
