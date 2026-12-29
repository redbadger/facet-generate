//! A plugin for the tests of what the emitters do with the output of a hook.

use std::io;

use super::{
    indent::IndentWrite,
    plugin::{EmitContext, EmitterPlugin},
};
use crate::reflection::format::{Format, Named};

/// Writes `body` in each type body. Each annotation hook returns `annotations`.
/// If there is an `error`, `type_body` fails with it after it writes `body`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct HookProbe {
    pub(crate) body: &'static str,
    pub(crate) annotations: &'static [&'static str],
    pub(crate) error: Option<&'static str>,
}

impl HookProbe {
    /// Bodies that have only whitespace, for which the emitter writes nothing.
    pub(crate) const BLANK: [Self; 4] = [
        Self::body(""),
        Self::body("\n"),
        Self::body("\n\n"),
        Self::body("  \n    \n"),
    ];

    pub(crate) const fn body(body: &'static str) -> Self {
        Self {
            body,
            annotations: &[],
            error: None,
        }
    }

    fn annotations(self) -> Vec<String> {
        self.annotations.iter().map(ToString::to_string).collect()
    }
}

impl<L> EmitterPlugin<L> for HookProbe {
    fn has_type_body(&self, _ctx: &EmitContext) -> bool {
        true
    }

    fn type_body(&self, w: &mut dyn IndentWrite, _ctx: &EmitContext) -> io::Result<()> {
        w.write_all(self.body.as_bytes())?;
        self.error.map_or(Ok(()), |e| Err(io::Error::other(e)))
    }

    fn type_annotations(&self, _ctx: &EmitContext) -> Vec<String> {
        self.annotations()
    }

    fn field_annotations(&self, _field: &Named<Format>, _ctx: &EmitContext) -> Vec<String> {
        self.annotations()
    }

    fn enum_variant_annotations(&self, _ctx: &EmitContext) -> Vec<String> {
        self.annotations()
    }
}
