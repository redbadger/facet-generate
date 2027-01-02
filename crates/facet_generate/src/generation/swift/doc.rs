//! Swift doc comments.

use crate::generation::{code::Code, doc_comment};

/// Returns `lines` as a Swift doc comment.
/// [`code::doc`](super::code::doc) has the rules.
pub(crate) fn doc<S: AsRef<str>>(lines: &[S]) -> Code {
    let lines = doc_comment::split_lines(lines, &LINE_TERMINATORS);
    let lines: Vec<String> = doc_comment::lines(&lines, doc_comment::Links::Markdown)
        .iter()
        .map(|line| {
            if line.is_empty() {
                "///".to_string()
            } else {
                format!("/// {line}")
            }
        })
        .collect();
    Code::raw(lines.join("\n"))
}

/// The characters at which Swift ends a line, other than CR LF.
const LINE_TERMINATORS: [char; 2] = ['\r', '\n'];

/// Returns a Swift `- Parameters:` list in `///` lines, with an item for each
/// `(name, comments)` pair that has a doc. It documents the associated values
/// of an enum case. If no parameter has a doc, the value is
/// empty.
///
/// If `separate` is true, a blank `///` line comes first, to keep the list
/// apart from the text before it. The second and later lines of an item are
/// indented, so that they stay in the item.
pub(crate) fn parameters(params: &[(&str, &[String])], separate: bool) -> Code {
    if params
        .iter()
        .all(|(_, comments)| doc_comment::is_blank(comments))
    {
        return Code::default();
    }
    let mut list = vec![];
    if separate {
        list.push("///".to_string());
    }
    list.push("/// - Parameters:".to_string());
    for (name, comments) in params {
        let comments = doc_comment::split_lines(comments, &LINE_TERMINATORS);
        let lines = doc_comment::lines(&comments, doc_comment::Links::Markdown);
        let Some((first, rest)) = lines.split_first() else {
            continue;
        };
        list.push(format!("///   - {name}: {first}"));
        for line in rest {
            list.push(if line.is_empty() {
                "///".to_string()
            } else {
                format!("///     {line}")
            });
        }
    }
    Code::raw(list.join("\n"))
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
            super::parameters(&params, separate).into_string()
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
            assert_eq!(
                super::parameters(&[("a", std::slice::from_ref(&param))], false).as_str(),
                "/// - Parameters:\n///   - a: One\n///     two.",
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
