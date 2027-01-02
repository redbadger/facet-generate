//! Swift doc comments.

use std::io::{Result, Write};

use crate::generation::{doc_comment, indent::IndentWrite};

/// Writes `lines` as a Swift doc comment, at the current indentation of `w`.
/// [`code::doc`](super::code::doc) has the rules.
pub(crate) fn write_doc<S: AsRef<str>>(w: &mut dyn IndentWrite, lines: &[S]) -> Result<()> {
    let lines = doc_comment::split_lines(lines, &LINE_TERMINATORS);
    for line in doc_comment::lines(&lines, doc_comment::Links::Markdown) {
        if line.is_empty() {
            writeln!(w, "///")?;
        } else {
            writeln!(w, "/// {line}")?;
        }
    }
    Ok(())
}

/// The characters at which Swift ends a line, other than CR LF.
const LINE_TERMINATORS: [char; 2] = ['\r', '\n'];

/// Writes a Swift `- Parameters:` list in `///` lines, with an item for each
/// `(name, comments)` pair that has a doc. It documents the associated values
/// of an enum case. If no parameter has a doc, nothing is written.
///
/// If `separate` is true, a blank `///` line comes first, to keep the list
/// apart from the text before it. The second and later lines of an item are
/// indented, so that they stay in the item.
pub(crate) fn write_parameters<W: Write + ?Sized>(
    w: &mut W,
    params: &[(&str, &[String])],
    separate: bool,
) -> Result<()> {
    if params
        .iter()
        .all(|(_, comments)| doc_comment::is_blank(comments))
    {
        return Ok(());
    }
    if separate {
        writeln!(w, "///")?;
    }
    writeln!(w, "/// - Parameters:")?;
    for (name, comments) in params {
        let comments = doc_comment::split_lines(comments, &LINE_TERMINATORS);
        let lines = doc_comment::lines(&comments, doc_comment::Links::Markdown);
        let Some((first, rest)) = lines.split_first() else {
            continue;
        };
        writeln!(w, "///   - {name}: {first}")?;
        for line in rest {
            if line.is_empty() {
                writeln!(w, "///")?;
            } else {
                writeln!(w, "///     {line}")?;
            }
        }
    }
    Ok(())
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
    fn doc_with_blank_lines() {
        assert_eq!(
            doc(&["", "First line.  ", "", "More text.", ""]),
            "    /// First line.\n    ///\n    /// More text.\n"
        );
    }

    #[test]
    fn parameters() {
        let params = |params: &[(&str, &[&str])], separate: bool| {
            let params: Vec<(&str, Vec<String>)> = params
                .iter()
                .map(|(name, lines)| (*name, lines.iter().map(ToString::to_string).collect()))
                .collect();
            let params: Vec<(&str, &[String])> = params
                .iter()
                .map(|(name, lines)| (*name, lines.as_slice()))
                .collect();
            let mut out = Vec::new();
            write_parameters(&mut out, &params, separate).unwrap();
            String::from_utf8(out).unwrap()
        };

        assert_eq!(params(&[("one", &[]), ("two", &[" "])], true), "");
        insta::assert_snapshot!(
            params(&[("one", &["Text."]), ("two", &[]), ("three", &["Two lines,", "", "a > b"])], true),
            @"
        ///
        /// - Parameters:
        ///   - one: Text.
        ///   - three: Two lines,
        ///
        ///     a > b
        "
        );
    }

    /// Swift ends a `///` comment at each of its line terminators: a carriage
    /// return (CR), a line feed (LF) and CR LF (#444). Thus the writer starts
    /// a new `///` line at each line terminator, also in a fenced code block
    /// and in a `- Parameters:` list. CR LF starts one new line, not two.
    #[test]
    fn doc_starts_a_new_line_at_each_line_terminator() {
        for terminator in ["\r", "\n", "\r\n"] {
            let summary = format!("{terminator}One{terminator}two.");
            assert_eq!(
                doc(&[summary.as_str()]),
                "    /// One\n    /// two.\n",
                "terminator {terminator:?}"
            );
            let param = format!("One{terminator}two.");
            assert_eq!(
                doc(&["```", param.as_str(), "```"]),
                "    /// ```\n    /// One\n    /// two.\n    /// ```\n",
                "terminator {terminator:?}"
            );
            let mut out = Vec::new();
            write_parameters(&mut out, &[("a", std::slice::from_ref(&param))], false).unwrap();
            assert_eq!(
                String::from_utf8(out).unwrap(),
                "/// - Parameters:\n///   - a: One\n///     two.\n",
                "terminator {terminator:?}"
            );
        }
    }

    /// A line terminator at the end of a line is trailing whitespace. Thus it
    /// does not add a blank line, and the output does not change.
    #[test]
    fn doc_trims_a_line_terminator_at_the_end_of_a_line() {
        for terminator in ["\r", "\n", "\r\n"] {
            let first = format!("One{terminator}");
            assert_eq!(
                doc(&[first.as_str(), "two."]),
                "    /// One\n    /// two.\n",
                "terminator {terminator:?}"
            );
        }
    }

    /// Swift does not end a `///` comment at NEXT LINE (U+0085), LINE
    /// SEPARATOR (U+2028) or PARAGRAPH SEPARATOR (U+2029). Thus the writer
    /// keeps these characters in the line.
    #[test]
    fn doc_keeps_other_unicode_line_breaks_in_the_line() {
        for separator in ["\u{85}", "\u{2028}", "\u{2029}"] {
            let line = format!("One{separator}two.");
            assert_eq!(
                doc(&[line.as_str()]),
                format!("    /// {line}\n"),
                "separator {separator:?}"
            );
        }
    }

    #[test]
    fn doc_rewrites_links() {
        assert_eq!(
            doc(&[
                "Returns [`Value::None`](crate::Value::None), see [docs].",
                "",
                "[docs]: https://example.com",
            ]),
            "    /// Returns `Value::None`, see [docs](https://example.com).\n"
        );
    }
}
