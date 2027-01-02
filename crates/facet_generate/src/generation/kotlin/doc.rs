//! Kotlin doc comments (`KDoc`).

use crate::generation::{code::Code, doc_comment};

/// Returns `lines` as a Kotlin doc comment (`KDoc`).
/// [`code::doc`](super::code::doc) has the rules.
pub(crate) fn doc<S: AsRef<str>>(lines: &[S]) -> Code {
    doc_comment::block(lines, |line| {
        line.replace("*/", "*\\/").replace("/*", "/\\*")
    })
}

#[cfg(test)]
mod tests {
    use crate::generation::indent::{IndentConfig, IndentWrite, IndentedWriter};

    /// Writes the doc through a `&mut dyn IndentWrite`, one level deep.
    fn doc(lines: &[&str]) -> String {
        let mut out = Vec::new();
        let mut w = IndentedWriter::new(&mut out, IndentConfig::Space(4));
        w.indent();
        super::doc(lines)
            .write(&mut w as &mut dyn IndentWrite)
            .unwrap();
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
        super::doc(&lines)
            .write(&mut IndentedWriter::new(&mut out, IndentConfig::Space(4)))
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
