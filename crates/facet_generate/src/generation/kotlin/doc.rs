//! Kotlin doc comments (`KDoc`).

use std::io::Result;

use crate::generation::{doc_comment, indent::IndentWrite};

/// Writes `lines` as a Kotlin doc comment (`KDoc`), at the current indentation of `w`.
/// [`code::doc`](super::code::doc) has the rules.
pub(crate) fn write_doc<S: AsRef<str>>(w: &mut dyn IndentWrite, lines: &[S]) -> Result<()> {
    doc_comment::write_block(w, lines, |line| {
        line.replace("*/", "*\\/").replace("/*", "/\\*")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generation::indent::{IndentConfig, IndentedWriter};

    /// Calls `write_doc` through a `&mut dyn IndentWrite`, one level
    /// deep.
    fn doc(lines: &[&str]) -> String {
        let mut out = Vec::new();
        let mut w = IndentedWriter::new(&mut out, IndentConfig::Space(4));
        w.indent();
        write_doc(&mut w as &mut dyn IndentWrite, lines).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn empty_doc_writes_nothing() {
        assert_eq!(doc(&[]), "");
        assert_eq!(doc(&["", " "]), "");
    }

    #[test]
    fn single_line_doc() {
        assert_eq!(doc(&["Text."]), "    /** Text. */\n");
    }

    #[test]
    fn multi_line_doc_with_blank_line() {
        assert_eq!(
            doc(&["", "First line.", "", "More text.  ", ""]),
            "    /**\n     * First line.\n     *\n     * More text.\n     */\n"
        );
    }

    #[test]
    fn doc_escapes_comment_start_and_end() {
        assert_eq!(doc(&["a /* b */ c"]), "    /** a /\\* b *\\/ c */\n");
        assert_eq!(doc(&["*/*"]), "    /** *\\/\\* */\n");
    }

    #[test]
    fn takes_owned_lines() {
        let lines = vec!["Text.".to_string()];
        let mut out = Vec::new();
        write_doc(
            &mut IndentedWriter::new(&mut out, IndentConfig::Space(4)),
            &lines,
        )
        .unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "/** Text. */\n");
    }

    #[test]
    fn doc_rewrites_links() {
        assert_eq!(
            doc(&[
                "Returns [`Value::None`](crate::Value::None), see [docs].",
                "",
                "[docs]: https://example.com",
            ]),
            "    /** Returns `Value::None`, see [docs](https://example.com). */\n"
        );
    }
}
