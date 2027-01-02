//! C# XML doc comments.

use crate::generation::{code::Code, doc_comment};

/// Returns `lines` as a C# XML doc comment.
/// [`code::doc`](super::code::doc) has the rules.
pub(crate) fn doc<S: AsRef<str>>(lines: &[S]) -> Code {
    doc_with_params(lines, &[])
}

/// Returns a C# XML doc comment like [`doc`], and after the `<summary>`
/// a `<param>` element for each `(name, comments)` pair, for the positional
/// parameters of a record.
///
/// If no parameter has a doc, no `<param>` element is written. Otherwise each
/// parameter gets one, empty if it has no doc, because the compiler warns
/// (CS1573) when only some parameters have a `<param>` element. A doc of one
/// line stays on the line of its `<param>` element.
pub(crate) fn doc_with_params<S: AsRef<str>>(comments: &[S], params: &[(&str, &[String])]) -> Code {
    let mut doc = vec![];
    let summary = doc_comment::lines(
        &doc_comment::split_lines(comments, &LINE_TERMINATORS),
        doc_comment::Links::Text,
    );
    if !summary.is_empty() {
        doc.push("/// <summary>".to_string());
        doc.extend(summary.iter().map(|line| xml_line(line)));
        doc.push("/// </summary>".to_string());
    }

    let params: Vec<(&str, Vec<String>)> = params
        .iter()
        .map(|(name, comments)| (*name, doc_comment::split_lines(comments, &LINE_TERMINATORS)))
        .collect();
    if params
        .iter()
        .all(|(_, comments)| doc_comment::is_blank(comments))
    {
        return Code::raw(doc.join("\n"));
    }
    for (name, comments) in &params {
        match doc_comment::lines(comments, doc_comment::Links::Text).as_slice() {
            [] => doc.push(format!(r#"/// <param name="{name}"></param>"#)),
            [line] => doc.push(format!(
                r#"/// <param name="{name}">{}</param>"#,
                xml_escape(line)
            )),
            lines => {
                doc.push(format!(r#"/// <param name="{name}">"#));
                doc.extend(lines.iter().map(|line| xml_line(line)));
                doc.push("/// </param>".to_string());
            }
        }
    }
    Code::raw(doc.join("\n"))
}

/// The characters at which C# ends a line, other than CR LF.
const LINE_TERMINATORS: [char; 5] = ['\r', '\n', '\u{85}', '\u{2028}', '\u{2029}'];

/// Returns `line`, with its XML characters escaped, as a `///` line.
fn xml_line(line: &str) -> String {
    if line.is_empty() {
        "///".to_string()
    } else {
        format!("/// {}", xml_escape(line))
    }
}

fn xml_escape(line: &str) -> String {
    line.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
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

    fn doc_with_params(lines: &[&str], params: &[(&str, &[&str])]) -> String {
        let params: Vec<(&str, Vec<String>)> = params
            .iter()
            .map(|(name, lines)| (*name, lines.iter().map(ToString::to_string).collect()))
            .collect();
        let params: Vec<(&str, &[String])> = params
            .iter()
            .map(|(name, lines)| (*name, lines.as_slice()))
            .collect();
        let mut out = Vec::new();
        super::doc_with_params(lines, &params)
            .write(&mut IndentedWriter::new(&mut out, IndentConfig::Space(4)))
            .unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn empty_doc_writes_nothing() {
        assert_eq!(doc(&[]), "");
        assert_eq!(doc(&[""]), "");
    }

    #[test]
    fn doc_with_blank_line_and_escaping() {
        assert_eq!(
            doc(&["Takes an `Option<String>` & more.", "", "a > b"]),
            "    /// <summary>\n    /// Takes an `Option&lt;String&gt;` &amp; more.\n    ///\n    /// a &gt; b\n    /// </summary>\n"
        );
    }

    #[test]
    fn doc_without_param_docs_writes_no_params() {
        assert_eq!(
            doc_with_params(&["Text."], &[("A", &[]), ("B", &[""])]),
            "/// <summary>\n/// Text.\n/// </summary>\n"
        );
        assert_eq!(doc_with_params(&[], &[("A", &[])]), "");
    }

    #[test]
    fn doc_with_param_docs() {
        insta::assert_snapshot!(
            doc_with_params(
                &["A record."],
                &[("One", &["For `Vec<u8>` & more."]), ("Two", &[]), ("Three", &["Two lines,", "", "a > b"])],
            ),
            @r#"
        /// <summary>
        /// A record.
        /// </summary>
        /// <param name="One">For `Vec&lt;u8&gt;` &amp; more.</param>
        /// <param name="Two"></param>
        /// <param name="Three">
        /// Two lines,
        ///
        /// a &gt; b
        /// </param>
        "#
        );
    }

    #[test]
    fn doc_with_params_and_no_summary() {
        insta::assert_snapshot!(doc_with_params(&[""], &[("One", &["Text."])]), @r#"/// <param name="One">Text.</param>"#);
    }

    /// C# ends a `///` comment at each of its line terminators: a carriage
    /// return (CR), a line feed (LF), CR LF, NEXT LINE (U+0085), LINE
    /// SEPARATOR (U+2028) and PARAGRAPH SEPARATOR (U+2029) (#296). Thus the
    /// writer starts a new `///` line at each line terminator, also in a fenced
    /// code block. CR LF starts one new line, not two.
    #[test]
    fn doc_starts_a_new_line_at_each_line_terminator() {
        for terminator in ["\r", "\n", "\r\n", "\u{85}", "\u{2028}", "\u{2029}"] {
            let summary = format!("{terminator}One{terminator}two.");
            assert_eq!(
                doc(&[summary.as_str()]),
                "    /// <summary>\n    /// One\n    /// two.\n    /// </summary>\n",
                "terminator {terminator:?}"
            );
            let param = format!("One{terminator}two.");
            assert_eq!(
                doc_with_params(&[], &[("A", &[param.as_str()])]),
                "/// <param name=\"A\">\n/// One\n/// two.\n/// </param>\n",
                "terminator {terminator:?}"
            );
            assert_eq!(
                doc(&["```", param.as_str(), "```"]),
                "    /// <summary>\n    /// ```\n    /// One\n    /// two.\n    /// ```\n    /// </summary>\n",
                "terminator {terminator:?}"
            );
        }
    }

    /// A line terminator at the end of a line is trailing whitespace. Thus it
    /// does not add a blank line, and the output does not change.
    #[test]
    fn doc_trims_a_line_terminator_at_the_end_of_a_line() {
        for terminator in ["\r", "\n", "\r\n", "\u{85}", "\u{2028}", "\u{2029}"] {
            let first = format!("One{terminator}");
            assert_eq!(
                doc(&[first.as_str(), "two."]),
                "    /// <summary>\n    /// One\n    /// two.\n    /// </summary>\n",
                "terminator {terminator:?}"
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
            "    /// <summary>\n    /// Returns `Value::None`, see docs (https://example.com).\n    /// </summary>\n"
        );
    }
}
