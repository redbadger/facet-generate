//! Reads a block of bare code: `code! { fun $name() }`.
//!
//! The text comes from the source and not from the tokens, because tokens do
//! not have comments or whitespace. The tokens only show where the `$name` holes
//! are. A comment has `«name»` holes, which are found in the text.

use std::ops::Range;

use proc_macro2::{Delimiter, Group, LineColumn, Span, TokenStream, TokenTree};
use syn::{Error, LitStr, Result};

use crate::{
    parse::{self, Hole, Line},
    path_tokens,
};

/// The source text of a `code!` invocation, from its path to its closing
/// bracket.
pub struct Invocation {
    pub text: String,
    pub start: LineColumn,
}

impl Invocation {
    pub fn call_site() -> Option<Self> {
        let span = Span::call_site();
        let text = span.source_text()?;
        let start = span.start();
        Some(Self { text, start })
    }

    /// The text between the brackets, and its offset.
    pub fn body(&self) -> Option<(usize, &str)> {
        let after_bang = self.text.find('!')? + 1;
        let brackets = self.text[after_bang..].trim_start();
        let inner = [('{', '}'), ('(', ')'), ('[', ']')]
            .into_iter()
            .find_map(|(open, close)| brackets.strip_prefix(open)?.strip_suffix(close))?;
        Some((self.text.len() - 1 - inner.len(), inner))
    }

    /// Whether there is a comment between the brackets and `literal`, which is
    /// the only token.
    pub fn has_comment_beside(&self, literal: &LitStr) -> bool {
        let text = literal.token().to_string();
        self.body()
            .and_then(|(_, body)| body.split_once(&text))
            .is_some_and(|(before, after)| before.contains('/') || after.contains('/'))
    }

    /// The offset of a position in the file. A column counts characters.
    fn offset(&self, position: LineColumn) -> Option<usize> {
        let line = position.line.checked_sub(self.start.line)?;
        let column = match line {
            0 => position.column.checked_sub(self.start.column)?,
            _ => position.column,
        };
        let before: usize = self
            .text
            .split_inclusive('\n')
            .take(line)
            .map(str::len)
            .sum();
        let (index, _) = self.text.get(before..)?.char_indices().nth(column)?;
        Some(before + index)
    }
}

/// Parses `tokens`, the content of `invocation`. Returns the lines, and the
/// tokens of the path in each hole. Returns `None` if the source text is not
/// that of `tokens`.
///
/// # Errors
///
/// Returns an error if a hole is not correct, or if a comment has a `$name`.
pub fn parse(
    invocation: &Invocation,
    tokens: &TokenStream,
) -> Result<Option<(Vec<Line>, Vec<TokenStream>)>> {
    let Some((start, body)) = invocation.body() else {
        return Ok(None);
    };
    // The text of a `macro_rules!` macro has `$x` where the tokens have a value.
    if !body
        .parse::<TokenStream>()
        .is_ok_and(|body| leaves(body) == leaves(tokens.clone()))
    {
        return Ok(None);
    }

    // The spaces beside the brackets are not text.
    let is_space = [' ', '\t'];
    let source = body.trim_start_matches(is_space);
    let start = start + body.len() - source.len();
    let source = source.trim_end_matches(is_space);

    let mut finder = Finder {
        invocation,
        start,
        source,
        dollars: Vec::new(),
        literals: Vec::new(),
        docs: Vec::new(),
    };
    if finder.visit(tokens.clone()).is_none() {
        return Ok(None);
    }
    let Finder {
        dollars,
        literals,
        docs,
        ..
    } = finder;

    // Rust can't read a `«` or a `»` in code. So if one is not in a literal, it
    // is in a comment. The separator of a `$` hole is also a literal.
    let mut skipped = literals.clone();
    skipped.extend(dollars.iter().filter_map(Dollar::range));
    let mut holes: Vec<_> = parse::find_holes(source, &skipped)
        .map_err(|message| Error::new(Span::call_site(), message))?
        .into_iter()
        .map(|hole| {
            // Only a doc comment has a token, and so a span.
            let span = docs
                .iter()
                .find(|(doc, _)| doc.contains(&hole.range.start))
                .map_or_else(Span::call_site, |(_, span)| *span);
            let path = path_tokens(&hole.path, span);
            (hole, path)
        })
        .collect();
    let in_comments: Vec<_> = holes.iter().map(|(hole, _)| hole.range.clone()).collect();

    let mut end = 0;
    for (index, _) in source.match_indices('$') {
        if index < end
            || literals
                .iter()
                .chain(&in_comments)
                .any(|range| range.contains(&index))
        {
            continue;
        }
        let Some(dollar) = dollars.iter().find(|dollar| dollar.index == index) else {
            // The lexer skips a comment, so there is no token for this `$`.
            let next = source[index + 1..].chars().next();
            if next.is_some_and(|c| c == '(' || c == '_' || c.is_alphabetic()) {
                let message = "a `$name` in a comment is not a hole. Write it as `«name»`";
                let message = parse::at_line(source, index, message);
                return Err(Error::new(Span::call_site(), message));
            }
            continue;
        };
        let Some(hole) = &dollar.hole else {
            continue;
        };
        end = hole.end;
        let error = |message: String| Error::new(hole.span, message);
        let written = &source[index..end];
        if written.contains('\n') {
            return Err(error("a hole must be on one line".to_string()));
        }
        let text = written
            .strip_prefix("$(")
            .and_then(|text| text.strip_suffix(')'))
            .unwrap_or_else(|| &written[1..]);
        let (path, separator) = parse::parse_hole(text, written).map_err(error)?;
        holes.push((
            Hole {
                range: index..end,
                path,
                separator,
            },
            hole.path.clone(),
        ));
    }
    holes.sort_by_key(|(hole, _)| hole.range.start);
    let (holes, paths) = holes.into_iter().unzip();

    let lines =
        parse::layout(source, holes).map_err(|message| Error::new(Span::call_site(), message))?;
    Ok(Some((lines, paths)))
}

/// A `$` token.
struct Dollar {
    index: usize,
    hole: Option<DollarHole>,
}

impl Dollar {
    /// The bytes of the hole, if there is one.
    fn range(&self) -> Option<Range<usize>> {
        self.hole.as_ref().map(|hole| self.index..hole.end)
    }
}

struct DollarHole {
    end: usize,
    span: Span,
    path: TokenStream,
}

/// Finds the `$` tokens, the literals and the doc comments in `source`.
struct Finder<'a> {
    invocation: &'a Invocation,
    /// The offset of `source` in the text of `invocation`.
    start: usize,
    source: &'a str,
    dollars: Vec<Dollar>,
    literals: Vec<Range<usize>>,
    docs: Vec<(Range<usize>, Span)>,
}

impl Finder<'_> {
    fn index(&self, position: LineColumn) -> Option<usize> {
        self.invocation.offset(position)?.checked_sub(self.start)
    }

    /// Returns `None` if a token is not where its span says.
    fn visit(&mut self, tokens: TokenStream) -> Option<()> {
        let mut tokens = tokens.into_iter().peekable();
        while let Some(token) = tokens.next() {
            match token {
                TokenTree::Group(group) => self.visit(group.stream())?,
                TokenTree::Literal(literal) => {
                    let start = self.index(literal.span().start())?;
                    let text = literal.to_string();
                    if self.source.get(start..)?.starts_with(&text) {
                        self.literals.push(start..start + text.len());
                    } else {
                        // The literal of a doc comment is not in the source, and
                        // its span is that of the comment.
                        let end = self.index(literal.span().end())?;
                        self.docs.push((start..end, literal.span()));
                    }
                }
                TokenTree::Punct(punct) if punct.as_char() == '$' => {
                    let index = self.index(punct.span().start())?;
                    if !self.source.get(index..)?.starts_with('$') {
                        return None;
                    }
                    let next = tokens
                        .peek()
                        .filter(|next| self.index(next.span().start()) == Some(index + 1));
                    let hole = next.and_then(hole_path);
                    let hole = match hole {
                        Some((span, path)) => {
                            tokens.next();
                            let end = self.index(span.end())?;
                            Some(DollarHole { end, span, path })
                        }
                        None => None,
                    };
                    self.dollars.push(Dollar { index, hole });
                }
                TokenTree::Punct(_) | TokenTree::Ident(_) => {}
            }
        }
        Some(())
    }
}

/// The path of a hole and its span, if `token`, which follows a `$`, makes a
/// hole.
fn hole_path(token: &TokenTree) -> Option<(Span, TokenStream)> {
    let path = match token {
        TokenTree::Ident(_) => token.clone().into(),
        TokenTree::Group(group) if group.delimiter() == Delimiter::Parenthesis => group
            .stream()
            .into_iter()
            .take_while(
                |token| !matches!(token, TokenTree::Literal(l) if l.to_string().starts_with('"')),
            )
            .collect(),
        _ => return None,
    };
    Some((token.span(), path))
}

/// The path of each hole in `tokens`, without its place in the text. The holes
/// of a comment that is not a doc comment are not in the tokens.
pub fn paths(tokens: TokenStream) -> Vec<TokenStream> {
    let mut paths = Vec::new();
    let mut after_dollar = false;
    for token in tokens {
        match (after_dollar.then(|| hole_path(&token)).flatten(), &token) {
            (Some((_, path)), _) => paths.push(path),
            (None, TokenTree::Group(group)) => match doc_text(group) {
                Some((text, span)) => {
                    let holes = parse::find_holes(&text, &[]).unwrap_or_default();
                    paths.extend(holes.iter().map(|hole| path_tokens(&hole.path, span)));
                }
                None => paths.extend(self::paths(group.stream())),
            },
            _ => {}
        }
        after_dollar = matches!(&token, TokenTree::Punct(punct) if punct.as_char() == '$');
    }
    paths
}

/// The text of a doc comment, if `group` is the `[doc = "text"]` that Rust makes
/// from it.
fn doc_text(group: &Group) -> Option<(String, Span)> {
    let tokens: Vec<_> = group.stream().into_iter().collect();
    let [TokenTree::Ident(name), TokenTree::Punct(_), literal] = &tokens[..] else {
        return None;
    };
    if name != "doc" {
        return None;
    }
    let text = syn::parse2::<LitStr>(literal.clone().into()).ok()?;
    Some((text.value(), text.span()))
}

/// The text of each token, without the spaces and comments between them. For a
/// doc comment, it is the value of the literal, because an outer macro such as
/// `vec!` changes the literal to a raw string.
fn leaves(tokens: TokenStream) -> Vec<String> {
    tokens
        .into_iter()
        .flat_map(|token| match token {
            TokenTree::Group(group) => {
                if let Some((text, _)) = doc_text(&group) {
                    return vec![text];
                }
                let mut leaves = vec![format!("open {:?}", group.delimiter())];
                leaves.extend(self::leaves(group.stream()));
                leaves.push("close".to_string());
                leaves
            }
            token => vec![token.to_string()],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::Part;

    /// Parses the `code!` invocation at the end of `file`. A hole in the
    /// result is `<path>` or `<path|separator>`.
    fn read(file: &str) -> Result<Option<String>> {
        let tokens: Vec<_> = file.parse::<TokenStream>().unwrap().into_iter().collect();
        let [.., TokenTree::Ident(name), _, TokenTree::Group(group)] = &tokens[..] else {
            panic!("no invocation in `{file}`");
        };
        let invocation = Invocation {
            text: file[file.find("code!").unwrap()..].to_string(),
            start: name.span().start(),
        };
        let block = parse(&invocation, &group.stream())?;
        Ok(block.map(|(lines, paths)| {
            let mut paths = paths.into_iter();
            let lines = lines.iter().map(|line| {
                let parts = line.parts.iter().map(|part| match part {
                    Part::Text(text) => text.clone(),
                    Part::Hole { path, separator } => {
                        let tokens = paths.next().unwrap().to_string().replace(' ', "");
                        assert_eq!(&tokens, path);
                        match separator {
                            None => format!("<{path}>"),
                            Some(separator) => format!("<{path}|{separator}>"),
                        }
                    }
                });
                line.indent.clone() + &parts.collect::<String>()
            });
            lines.collect::<Vec<_>>().join("\n")
        }))
    }

    fn text(file: &str) -> String {
        read(file).unwrap().unwrap()
    }

    fn error(file: &str) -> String {
        read(file).unwrap_err().to_string()
    }

    #[test]
    fn a_dollar_and_a_name_is_a_hole() {
        for (body, expected) in [
            ("$name", "<name>"),
            ("$(name)Foo", "<name>Foo"),
            ("$(self.a.0)", "<self.a.0>"),
            (r#"f($(args ", "))"#, "f(<args|, >)"),
            (r#"$(args "$(")"#, "<args|$(>"),
            ("$name.foo", "<name>.foo"),
            ("nested$depth", "nested<depth>"),
            ("$a$b", "<a><b>"),
            ("$r#type", "<r#type>"),
            ("$$name", "$<name>"),
        ] {
            assert_eq!(text(&format!("code! {{ {body} }}")), expected, "{body}");
        }
    }

    #[test]
    fn another_dollar_is_text() {
        for body in [
            r#"$"{x}""#,
            "$ name",
            "$",
            "$1",
            "${x}",
            r#"f("$name $(x)")"#,
        ] {
            assert_eq!(text(&format!("code! {{ {body} }}")), body);
        }
    }

    #[test]
    fn text_is_the_source() {
        let file = "let é = code! {  \n\n    // é $ 5  // x\n    /** Doc é. */\n    \
                    fun  é$name( )  =  \"é\" ,$name   \n\n     * x\n        /* a\n  b */\n    }";
        assert_eq!(
            text(file),
            "\n  // é $ 5  // x\n  /** Doc é. */\n  fun  é<name>( )  =  \"é\" ,<name>   \
             \n\n   * x\n      /* a\nb */"
        );
    }

    #[test]
    fn each_bracket_makes_a_block() {
        for file in [
            "code!( a  $b )",
            "code![a  $b]",
            "é(); code ! {a  $b}",
            "\n\né(); code! {\n    a  $b\n}",
            "code!(a  $b\n)",
        ] {
            let file = file.replace("code !", "code!");
            assert_eq!(text(&file), "a  <b>", "{file}");
        }
        assert_eq!(text("code! {}"), "");
        assert_eq!(text("code! { // a\n}"), "// a");
    }

    #[test]
    fn a_comment_has_holes() {
        for (body, expected) in [
            ("// é «a»", "// é <a>"),
            ("/* «a.b»«c» */ $d", "/* <a.b><c> */ <d>"),
            ("$a /** «b» */ $c // «d»", "<a> /** <b> */ <c> // <d>"),
            (
                "/**\n     * «a»\n     */\n    f($b)",
                "/**\n * <a>\n */\nf(<b>)",
            ),
            ("/// «a»\n    /// b", "/// <a>\n/// b"),
            (r#"// «args ", $x"»"#, "// <args|, $x>"),
        ] {
            let file = format!("code! {{\n    {body}\n}}");
            assert_eq!(text(&file), expected, "{body}");
        }
    }

    #[test]
    fn a_string_literal_does_not_have_holes() {
        for (body, expected) in [
            (r#"f("«a»", '»')"#, r#"f("«a»", '»')"#),
            (r##"r#"«"# /* «a» */"##, r##"r#"«"# /* <a> */"##),
            (r#"$(args "«") // «a»"#, "<args|«> // <a>"),
        ] {
            assert_eq!(text(&format!("code! {{ {body}\n}}")), expected, "{body}");
        }
    }

    #[test]
    fn a_hole_with_an_error_in_a_comment_is_an_error() {
        for (body, expected) in [
            ("\na\n// «b\n", "line 2 of the block: a `«` without a `»`"),
            ("\n/* b» */\n", "line 1 of the block: a `»` without a `«`"),
            ("\n/** «» */\n", "line 1 of the block: an empty hole"),
            (
                "\n/// «a()»\n",
                "line 1 of the block: `«a()»` is not a variable or a field path such as \
                 `field.name`",
            ),
        ] {
            assert_eq!(error(&format!("code! {{{body}}}")), expected);
        }
    }

    #[test]
    fn a_dollar_and_a_name_in_a_comment_is_an_error() {
        for (body, line) in [
            ("\n// $name\n", 1),
            ("\na\n/* $(name) */\n", 2),
            ("\na\n\n/// $name\nb\n", 3),
            ("a /** $_a */", 1),
        ] {
            let error = error(&format!("code! {{{body}}}"));
            let start = format!("line {line} of the block: a `$name` in a comment is not a hole");
            assert!(error.starts_with(&start), "{error}");
        }
    }

    #[test]
    fn a_hole_with_an_error_is_an_error() {
        for (body, expected) in [
            ("$()", "an empty hole"),
            ("$(a\n)", "a hole must be on one line"),
            (
                "$(a.b())",
                "`$(a.b())` is not a variable or a field path such as `field.name`",
            ),
            (
                "$type",
                "`$type` is not a variable or a field path such as `field.name`",
            ),
            (
                "\n\ta\n",
                "line 1 of the block: a tab in the indentation (use four spaces)",
            ),
        ] {
            assert_eq!(error(&format!("code! {{{body}}}")), expected);
        }
    }

    #[test]
    fn text_that_is_not_the_source_of_the_tokens_is_not_used() {
        let tokens: TokenStream = "a b".parse().unwrap();
        for text in ["code! { a $x }", "code! { a }", "code!", "code! { a b"] {
            let invocation = Invocation {
                text: text.to_string(),
                start: LineColumn { line: 1, column: 0 },
            };
            assert!(parse(&invocation, &tokens).unwrap().is_none(), "{text}");
        }
    }

    /// An outer macro, such as `vec!`, gives a doc comment as a raw string.
    #[test]
    fn a_doc_comment_can_be_a_raw_string() {
        let invocation = Invocation {
            text: "code! { /** a \"b\" */ }".to_string(),
            start: LineColumn { line: 1, column: 0 },
        };
        let tokens = |text: &str| text.parse::<TokenStream>().unwrap();
        let source = tokens(r#"#[doc = " a \"b\" "]"#);
        let raw = tokens(r##"#[doc = r#" a "b" "#]"##);
        assert_eq!(leaves(source), leaves(raw));
        let other = tokens(r#"#[doc = r" b "]"#);
        assert!(parse(&invocation, &other).unwrap().is_none());
    }

    #[test]
    fn paths_do_not_need_the_source() {
        let tokens = r#"a $b { $(c.d ", ") } "$e" $"f" /** «g» «h.i» */ "«j»""#
            .parse()
            .unwrap();
        let paths: Vec<_> = paths(tokens)
            .iter()
            .map(|path| path.to_string().replace(' ', ""))
            .collect();
        assert_eq!(paths, ["b", "c.d", "g", "h.i"]);
    }
}
