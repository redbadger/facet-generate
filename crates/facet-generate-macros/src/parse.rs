//! Parses the text of a block into lines, and each line into text and holes.

use std::ops::Range;

use syn::{Ident, LitStr};

/// One line of a block.
#[derive(Debug, PartialEq, Eq)]
pub struct Line {
    /// The spaces at the start of the line, after the common indentation is
    /// removed.
    pub indent: String,
    pub parts: Vec<Part>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Part {
    Text(String),
    Hole {
        /// A variable, or a field path such as `field.name`.
        path: String,
        separator: Option<String>,
    },
}

/// A hole in the text of a block.
pub struct Hole {
    /// The bytes that the hole replaces, all in one line.
    pub range: Range<usize>,
    pub path: String,
    pub separator: Option<String>,
}

/// Parses a block with `«name»` holes.
pub fn parse(source: &str) -> Result<Vec<Line>, String> {
    layout(source, find_holes(source, &[])?)
}

/// Splits `source` into lines, and puts `holes`, which are in order, into
/// them.
pub fn layout(source: &str, holes: Vec<Hole>) -> Result<Vec<Line>, String> {
    let is_block = source.starts_with('\n');
    let mut start = usize::from(is_block);
    let mut lines = Vec::new();
    for line in source[start..].split('\n') {
        if leading_whitespace(line).contains('\t') {
            let message = "a tab in the indentation (use four spaces)";
            return Err(at_line(source, start, message));
        }
        lines.push((start, line));
        start += line.len() + 1;
    }

    if lines.last().is_some_and(|(_, line)| line.trim().is_empty()) {
        lines.pop();
    }

    // As in `indoc!`, text on the first line, beside the opening quote or
    // bracket, has no indentation to compare with the other lines.
    let first_indented = usize::from(!is_block);
    let common = lines
        .iter()
        .skip(first_indented)
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(_, line)| leading_whitespace(line).len())
        .min()
        .unwrap_or(0);

    let mut holes = holes.into_iter().peekable();
    let lines = lines.into_iter().enumerate().map(|(index, (start, line))| {
        let common = if index < first_indented { 0 } else { common };
        let indent = leading_whitespace(line);
        let end = start + line.len();
        let mut position = start + indent.len();
        let mut parts = Vec::new();
        let push_text = |parts: &mut Vec<Part>, text: &str| {
            if !text.is_empty() {
                parts.push(Part::Text(text.to_string()));
            }
        };
        while let Some(hole) = holes.next_if(|hole| hole.range.start < end) {
            push_text(&mut parts, &source[position..hole.range.start]);
            position = hole.range.end;
            parts.push(Part::Hole {
                path: hole.path,
                separator: hole.separator,
            });
        }
        push_text(&mut parts, &source[position..end]);
        Line {
            indent: indent.get(common..).unwrap_or_default().to_string(),
            parts,
        }
    });
    Ok(lines.collect())
}

/// Returns the text of a block without a hole, or `None` if there is a hole.
///
/// The text must be the same as that of `Code::from_lines` for these lines. So a
/// line that has only whitespace becomes empty.
pub fn fixed_text(lines: &[Line]) -> Option<String> {
    let lines: Vec<String> = lines
        .iter()
        .map(|line| {
            let mut text = line.indent.clone();
            for part in &line.parts {
                match part {
                    Part::Text(part) => text.push_str(part),
                    Part::Hole { .. } => return None,
                }
            }
            if text.trim().is_empty() {
                text.clear();
            }
            Some(text)
        })
        .collect::<Option<_>>()?;
    Some(lines.join("\n"))
}

/// Adds the number of the line that has the byte `offset` to `message`. Line 1
/// is the first line after the opening newline.
pub fn at_line(source: &str, offset: usize, message: &str) -> String {
    let newlines = source[..offset].matches('\n').count();
    let number = newlines + usize::from(!source.starts_with('\n'));
    format!("line {number} of the block: {message}")
}

fn leading_whitespace(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// Finds the `«name»` holes that do not start in one of the `skipped` ranges.
pub fn find_holes(source: &str, skipped: &[Range<usize>]) -> Result<Vec<Hole>, String> {
    let mut holes = Vec::new();
    let mut position = 0;
    while let Some(index) = source[position..].find(['«', '»']) {
        let start = position + index;
        if let Some(range) = skipped.iter().find(|range| range.contains(&start)) {
            position = range.end;
            continue;
        }
        let error = |message: &str| at_line(source, start, message);
        let hole = source[start..]
            .strip_prefix('«')
            .ok_or_else(|| error("a `»` without a `«`"))?;
        let hole = hole_text(hole).ok_or_else(|| error("a `«` without a `»`"))?;
        position = start + '«'.len_utf8() + hole.len() + '»'.len_utf8();
        let range = start..position;
        let (path, separator) =
            parse_hole(hole, &source[range.clone()]).map_err(|message| error(&message))?;
        holes.push(Hole {
            range,
            path,
            separator,
        });
    }
    Ok(holes)
}

/// Returns the text from a `«` to its `»` in the same line. A separator can
/// contain either character.
fn hole_text(text: &str) -> Option<&str> {
    let mut in_separator = false;
    let mut escaped = false;
    for (index, c) in text.char_indices() {
        match c {
            '\n' => return None,
            _ if escaped => escaped = false,
            '\\' if in_separator => escaped = true,
            '"' => in_separator = !in_separator,
            '«' if !in_separator => return None,
            '»' if !in_separator => return Some(&text[..index]),
            _ => {}
        }
    }
    None
}

/// Parses the text inside a hole into its path and its separator. An error
/// shows the hole as it is `written`.
pub fn parse_hole(hole: &str, written: &str) -> Result<(String, Option<String>), String> {
    if hole.trim().is_empty() {
        return Err("an empty hole".to_string());
    }
    let (path, separator) = match hole.find('"') {
        Some(index) => (&hole[..index], Some(&hole[index..])),
        None => (hole, None),
    };
    let path = path.trim();
    if !is_path(path) {
        return Err(format!(
            "`{written}` is not a variable or a field path such as `field.name`"
        ));
    }
    let separator = separator
        .map(|literal| {
            syn::parse_str::<LitStr>(literal)
                .map(|literal| literal.value())
                .map_err(|error| format!("the separator in `{written}`: {error}"))
        })
        .transpose()?;
    Ok((path.to_string(), separator))
}

fn is_path(path: &str) -> bool {
    let is_name = |name: &str| syn::parse_str::<Ident>(name).is_ok() && name.trim() == name;
    let is_index = |name: &str| !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit());
    let mut names = path.split('.');
    names
        .next()
        .is_some_and(|name| name == "self" || is_name(name))
        && names.all(|name| is_name(name) || is_index(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(indent: &str, parts: Vec<Part>) -> Line {
        Line {
            indent: indent.to_string(),
            parts,
        }
    }

    fn text(text: &str) -> Part {
        Part::Text(text.to_string())
    }

    fn hole(path: &str) -> Part {
        Part::Hole {
            path: path.to_string(),
            separator: None,
        }
    }

    fn list(path: &str, separator: &str) -> Part {
        Part::Hole {
            path: path.to_string(),
            separator: Some(separator.to_string()),
        }
    }

    #[test]
    fn a_line_has_text_and_holes() {
        assert_eq!(
            parse("this.«name»(${x}, {y});").unwrap(),
            [line(
                "",
                vec![text("this."), hole("name"), text("(${x}, {y});")]
            )]
        );
    }

    #[test]
    fn a_block_is_dedented() {
        let source = "\n        a {\n            «b»\n\n         * c\n        }\n    ";
        assert_eq!(
            parse(source).unwrap(),
            [
                line("", vec![text("a {")]),
                line("    ", vec![hole("b")]),
                line("", vec![]),
                line(" ", vec![text("* c")]),
                line("", vec![text("}")]),
            ]
        );
    }

    #[test]
    fn text_on_the_first_line_does_not_change_the_dedent() {
        assert_eq!(
            parse("a\n        b\n            c").unwrap(),
            [
                line("", vec![text("a")]),
                line("", vec![text("b")]),
                line("    ", vec![text("c")]),
            ]
        );
    }

    #[test]
    fn a_block_without_text_has_no_lines() {
        for source in ["", "\n", "\n    ", "   "] {
            assert_eq!(parse(source).unwrap(), [], "{source:?}");
        }
    }

    #[test]
    fn a_block_without_a_hole_has_a_fixed_text() {
        for (source, expected) in [
            ("", ""),
            ("\n\n", ""),
            ("a", "a"),
            (" a ", " a "),
            ("\n    a\n        b\n    ", "a\n    b"),
            ("\n\n    a\n\n    b\n\n", "\na\n\nb\n"),
            ("\n    a\n            \n    b\n", "a\n\nb"),
        ] {
            let lines = parse(source).unwrap();
            assert_eq!(fixed_text(&lines).as_deref(), Some(expected), "{source:?}");
        }
        assert_eq!(fixed_text(&parse("a\n«b»").unwrap()), None);
    }

    #[test]
    fn a_hole_is_a_variable_or_a_field_path() {
        for path in ["a", "a.b.c", "self.name", "a.0.1", "r#type"] {
            assert_eq!(
                parse(&format!("«{path}»")).unwrap(),
                [line("", vec![hole(path)])]
            );
        }
    }

    #[test]
    fn a_separator_is_a_rust_string_literal() {
        assert_eq!(
            parse(r#"(«args ", "»)«lines ",\n"»«odd "»\"«"»"#).unwrap(),
            [line(
                "",
                vec![
                    text("("),
                    list("args", ", "),
                    text(")"),
                    list("lines", ",\n"),
                    list("odd", "»\"«"),
                ]
            )]
        );
    }

    #[test]
    fn an_error_names_the_line() {
        for (source, expected) in [
            (
                "\n\ta\n",
                "line 1 of the block: a tab in the indentation (use four spaces)",
            ),
            (
                "\n    a\n    \tb\n",
                "line 2 of the block: a tab in the indentation (use four spaces)",
            ),
            (
                "\n    a\n    «b\n",
                "line 2 of the block: a `«` without a `»`",
            ),
            ("«a «b»", "line 1 of the block: a `«` without a `»`"),
            ("«a \", »", "line 1 of the block: a `«` without a `»`"),
            ("a\nb»", "line 2 of the block: a `»` without a `«`"),
            ("a\n\n«»", "line 3 of the block: an empty hole"),
            ("« »", "line 1 of the block: an empty hole"),
        ] {
            assert_eq!(parse(source).unwrap_err(), expected, "{source:?}");
        }
    }

    #[test]
    fn a_hole_that_is_not_a_path_is_an_error() {
        for hole in [
            "f()", "a.b()", "a + b", "a::b", "a b", "&a", "1", "a.", ".a", "a . b", "if", "_",
            "\", \"", "f(\"x\")",
        ] {
            assert_eq!(
                parse(&format!("«{hole}»")).unwrap_err(),
                format!(
                    "line 1 of the block: `«{hole}»` is not a variable or a field path such as `field.name`"
                )
            );
        }
    }

    #[test]
    fn a_separator_with_an_error_is_an_error() {
        for hole in [r#"a "\q""#, r#"a ", " b"#] {
            let error = parse(&format!("«{hole}»")).unwrap_err();
            let start = format!("line 1 of the block: the separator in `«{hole}»`: ");
            assert!(error.starts_with(&start), "{error}");
        }
    }
}
