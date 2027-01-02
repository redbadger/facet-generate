//! A plugin for the tests of what the emitters do with the output of a hook.

use std::io;

use super::{
    code::Code,
    plugin::{EmitContext, EmitterPlugin},
};
use crate::reflection::format::{Format, Named};

/// Returns `body` for each type body. Each annotation hook returns
/// `annotations`, and `type_conformances` returns `conformances`. If there is an
/// `error`, `type_body` fails with it.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct HookProbe {
    pub(crate) body: &'static str,
    pub(crate) annotations: &'static [&'static str],
    pub(crate) conformances: &'static [&'static str],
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
            conformances: &[],
            error: None,
        }
    }

    fn annotations(self) -> Vec<Code> {
        self.annotations.iter().copied().map(Code::raw).collect()
    }
}

impl<L> EmitterPlugin<L> for HookProbe {
    fn type_body(&self, _ctx: &EmitContext) -> io::Result<Code> {
        self.error
            .map_or_else(|| Ok(Code::raw(self.body)), |e| Err(io::Error::other(e)))
    }

    fn type_conformances(&self, _ctx: &EmitContext) -> Vec<Code> {
        self.conformances.iter().copied().map(Code::raw).collect()
    }

    fn type_annotations(&self, _ctx: &EmitContext) -> Vec<Code> {
        self.annotations()
    }

    fn field_annotations(&self, _field: &Named<Format>, _ctx: &EmitContext) -> Vec<Code> {
        self.annotations()
    }

    fn enum_variant_annotations(&self, _ctx: &EmitContext) -> Vec<Code> {
        self.annotations()
    }
}
