//! Blocks of generated code that look like the code they generate.
//!
//! [`code!`] makes a [`Code`] value from bare code. All logic stays in Rust: use
//! `match`, `for` and `if` to make the parts, then insert them.
//!
//! # Stability
//!
//! This module and the `code` module of each language are hidden, because their
//! API is not stable. They do not follow semver, so any release can change
//! them. They will become public when the Crux plugins use them.
//!
//! # Example
//!
//! A hole inserts only [`Code`], so that text which is not escaped can't get
//! into the output by accident. This Rust code writes a Kotlin function for a
//! field with the name `in`, which is a Kotlin keyword:
//!
//! ```rust
//! # #[cfg(feature = "kotlin")] {
//! use facet_generate::generation::{
//!     code::code,
//!     indent::{IndentConfig, IndentedWriter},
//!     kotlin,
//! };
//!
//! let field = kotlin::code::field_name("in");
//! let key = kotlin::code::string_literal("in");
//! let put = code! { fields.put($key, $field) };
//! let function = code! {
//!     fun write(fields: Fields) {
//!         $put
//!     }
//! };
//!
//! let mut out = Vec::new();
//! function.write(&mut IndentedWriter::new(&mut out, IndentConfig::Space(2)))?;
//! assert_eq!(
//!     String::from_utf8(out).unwrap(),
//!     r#"fun write(fields: Fields) {
//!   fields.put("in", `in`)
//! }
//! "#,
//! );
//! # }
//! # Ok::<(), std::io::Error>(())
//! ```
//!
//! # Values for the holes
//!
//! - For a name, a string literal, a type or a doc comment, use the `code`
//!   module of the language, such as `kotlin::code` or `typescript::code`.
//! - For the output of code that needs a writer, use [`Code::from_writer`].
//! - For other text that is already valid code, use [`Code::raw`].

use std::{borrow::Cow, io};

/// Makes a [`Code`] value from bare code, or from the text of one string
/// literal.
///
/// Write bare code in braces, as `code! { fun $name() }`, because rustfmt
/// doesn't change that form. In parentheses, rustfmt can change the spaces, and
/// so the text.
///
/// # Text
///
/// The text is exactly the source, with its spaces, blank lines and comments. A
/// `//` comment is thus part of the generated code.
///
/// The common indentation of the lines is removed, as in `indoc!`. The spaces
/// beside the brackets are removed, and so are the first newline and a last
/// line that has only whitespace.
///
/// Indent the block by four spaces for each level. [`Code::write`] changes
/// each level to the indentation of the writer.
///
/// # Holes
///
/// | In bare code | In a comment or a string | Inserts |
/// |---|---|---|
/// | `$name` | `«name»` | the variable `name` |
/// | `$(name)Foo` | `«name»Foo` | the variable `name`, before other text |
/// | `$(field.name)` | `«field.name»` | a field |
/// | `$(args ", ")` | `«args ", "»` | the items of a list, with a separator between them |
///
/// Bare code has two forms of hole. Use `$name` in code, and `«name»` in a
/// comment, which Rust does not read. A comment can be a doc comment or another
/// comment:
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::code::{Code, code};
///
/// let name = Code::raw("Circle");
/// let class = code! {
///     /** Makes a `«name»`. */
///     class $(name)Factory {}
/// };
/// assert_eq!(
///     class.as_str(),
///     "/** Makes a `Circle`. */\nclass CircleFactory {}",
/// );
/// ```
///
/// In a comment, insert only text that can't end the comment, such as the name
/// of a type. The other lines of a value do not get the `*` or the `//` of the
/// comment. For the docs of a user's type, use the `doc` function in the `code`
/// module of the language.
///
/// A hole borrows its variable. The variable must be a [`Code`], or an
/// `Option`, `Vec` or slice of `Code` (see [`Insert`]). With a separator, it
/// must be a `Vec` or a slice (see [`InsertList`]). The separator is a Rust
/// string literal, so it can be `",\n"`. Inserted text is not searched for
/// holes.
///
/// If a value has more than one line, each line gets the indentation of the
/// line that has the hole. An empty line stays empty. A line that has only
/// spaces keeps them, because it can be in a string literal.
///
/// If a line has only holes and whitespace, and all of its holes are empty, the
/// line is removed.
///
/// In bare code, a `$` before other text, as in `$"{x}"`, is text. A `$name` or
/// a `«name»` in a string literal is also text. Kotlin has strings with `$name`,
/// and a value in a string literal must be escaped.
///
/// # The string form
///
/// If the input is one string literal, its content is the text. Use this form
/// for text that bare code can't have:
///
/// - a character or a literal that Rust can't read, such as a backtick, a
///   `'string'` or Swift's `\(name)`
/// - a bracket without its pair
/// - a space at the start or at the end. For an optional part, use
///   [`Code::with_prefix`] or [`Code::with_suffix`] instead.
/// - a string literal alone
/// - a block in a `macro_rules!` macro that has a `$x` of that macro in it
///
/// # Compile errors
///
/// These are errors: a tab in the indentation, a `«` or a `»` without its
/// pair, an empty hole, and a hole that is not a variable or a field path. A
/// `$name` in a comment is an error, because the hole there is `«name»`. A string in a hole is also an error, because the
/// macro can't know if the string is escaped.
#[doc(inline)]
pub use facet_generate_macros::code;

use super::indent::{self, IndentConfig, IndentWrite, IndentedWriter};

/// One level of indentation in the text of a [`Code`] value.
const LEVEL: &str = "    ";

/// Text that is ready to write as generated code.
///
/// Make it with [`code!`], with the `code` module of a language, or with
/// [`from_writer`](Self::from_writer) or [`raw`](Self::raw).
///
/// The text does not have a final newline, and [`write`](Self::write) adds it.
/// The default value is empty, and a hole can use it to insert nothing. A
/// block that has only one blank line is also empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Code {
    text: String,
}

impl Code {
    /// Returns `text` as it is, without one final newline.
    ///
    /// The caller vouches that `text` is valid code in the target language, in
    /// each place that inserts it. Nothing escapes or checks the text. Use it
    /// for text that you wrote, or for the result of a helper that escapes. Do
    /// not use it for a name, a doc or other text from the user's types: use
    /// the `code` module of the language.
    ///
    /// **Rust**
    ///
    /// ```
    /// use facet_generate::generation::code::{Code, code};
    ///
    /// let modifiers = vec![Code::raw("public"), Code::raw("static")];
    /// assert_eq!(
    ///     code!(r#"«modifiers " "» void Main()"#).as_str(),
    ///     "public static void Main()",
    /// );
    /// ```
    pub fn raw(text: impl Into<String>) -> Self {
        let mut text = text.into();
        if text.ends_with('\n') {
            text.pop();
        }
        Self { text }
    }

    /// Returns the code with `prefix` before its first line, or an empty value
    /// if the code is empty.
    ///
    /// Use it for a part that is optional together with its punctuation, such
    /// as ` : Base` after the name of a class.
    ///
    /// **Rust**
    ///
    /// ```
    /// use facet_generate::generation::code::{Code, code};
    ///
    /// let name = Code::raw("Circle");
    /// for (base, expected) in [
    ///     (Code::raw("Shape"), "class Circle : Shape"),
    ///     (Code::default(), "class Circle"),
    /// ] {
    ///     let base = base.with_prefix(" : ");
    ///     assert_eq!(code! { class $name$base }.as_str(), expected);
    /// }
    /// ```
    #[must_use]
    pub fn with_prefix(&self, prefix: &'static str) -> Self {
        self.with_affixes(prefix, "")
    }

    /// Returns the code with `suffix` after its last line, or an empty value if
    /// the code is empty.
    #[must_use]
    pub fn with_suffix(&self, suffix: &'static str) -> Self {
        self.with_affixes("", suffix)
    }

    fn with_affixes(&self, prefix: &str, suffix: &str) -> Self {
        if self.text.is_empty() {
            return Self::default();
        }
        Self {
            text: format!("{prefix}{}{suffix}", self.text),
        }
    }

    /// Returns the text, without a final newline.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Returns the lines that `f` writes, without one final newline.
    ///
    /// Use it to insert the output of code that needs a writer, such as a
    /// `write_doc` function or a plugin hook. The writer indents by four
    /// spaces, which is one level in a block.
    ///
    /// # Errors
    ///
    /// Returns the error of `f`, or an error if the output is not UTF-8.
    pub fn from_writer(f: impl FnOnce(&mut dyn IndentWrite) -> io::Result<()>) -> io::Result<Self> {
        let mut buffer = Vec::new();
        f(&mut IndentedWriter::new(
            &mut buffer,
            IndentConfig::Space(LEVEL.len()),
        ))?;
        String::from_utf8(buffer)
            .map(Self::raw)
            .map_err(io::Error::other)
    }

    /// Writes the lines at the current level of `w`, and a newline after the
    /// last line. An empty value doesn't write anything.
    ///
    /// Each four spaces at the start of a line become one level of `w`. Fewer
    /// than four spaces stay as text, such as the space before the `*` of a
    /// block comment.
    ///
    /// # Errors
    ///
    /// Returns an error if a write to `w` fails.
    pub fn write<W: IndentWrite + ?Sized>(&self, w: &mut W) -> io::Result<()> {
        if self.text.is_empty() {
            return Ok(());
        }
        self.text
            .split('\n')
            .try_for_each(|line| write_line(w, line))
    }

    /// Joins the lines of a block. Only the expansion of [`code!`] calls it.
    #[doc(hidden)]
    #[must_use]
    pub fn from_lines(lines: &[(&str, &[Part<'_>])]) -> Self {
        let mut text = String::new();
        let mut is_first = true;
        for (indent, parts) in lines {
            if is_removed(parts) {
                continue;
            }
            if !is_first {
                text.push('\n');
            }
            is_first = false;

            let mut line = Line::start(&mut text, indent);
            for part in *parts {
                let (value, is_hole) = match part {
                    Part::Text(text) => (*text, false),
                    Part::Hole(code) => (code.as_str(), true),
                };
                for (index, value) in value.split('\n').enumerate() {
                    if index > 0 {
                        line.end(&mut text);
                        text.push('\n');
                        line = Line::start(&mut text, indent);
                    }
                    text.push_str(value);
                    line.has_value |= is_hole && !value.is_empty();
                }
            }
            line.end(&mut text);
        }
        Self { text }
    }
}

/// The line at the end of the text of a block that is not complete.
struct Line {
    /// Where the line starts, before its indentation.
    start: usize,
    /// Where the line starts, after its indentation.
    content: usize,
    /// Whether some of the line is from a hole.
    has_value: bool,
}

impl Line {
    /// Starts a line with `indent`.
    fn start(text: &mut String, indent: &str) -> Self {
        let start = text.len();
        text.push_str(indent);
        Self {
            start,
            content: text.len(),
            has_value: false,
        }
    }

    /// Removes the whitespace of a blank line. A line that has only whitespace
    /// from the source of the block is blank, but whitespace from a hole is
    /// kept.
    fn end(&self, text: &mut String) {
        let content = &text[self.content..];
        if content.is_empty() || (!self.has_value && content.trim().is_empty()) {
            text.truncate(self.start);
        }
    }
}

fn write_line<W: IndentWrite + ?Sized>(w: &mut W, line: &str) -> io::Result<()> {
    match line.strip_prefix(LEVEL) {
        // The writer does not indent an empty line. So in a line that has only
        // spaces, the last level stays text.
        Some(rest) if !rest.is_empty() => indent::indent(w, |w| write_line(w, rest)),
        _ => writeln!(w, "{line}"),
    }
}

/// Text or a hole in a line of a block. Only the expansion of [`code!`] uses
/// it.
#[doc(hidden)]
#[derive(Debug)]
pub enum Part<'a> {
    Text(&'a str),
    Hole(Cow<'a, Code>),
}

/// Returns `true` if a line has a hole, all its holes are empty, and its other
/// text is whitespace.
fn is_removed(parts: &[Part<'_>]) -> bool {
    parts.iter().any(|part| matches!(part, Part::Hole(_)))
        && parts.iter().all(|part| match part {
            Part::Text(text) => text.trim().is_empty(),
            Part::Hole(code) => code.text.is_empty(),
        })
}

/// A value that a `«name»` hole of [`code!`] can insert.
///
/// `None` is empty. A list puts each item on its own line, and skips an item
/// that is empty.
///
/// Strings do not implement it, because a string can hold text that is not
/// escaped.
#[diagnostic::on_unimplemented(
    message = "`code!` can't insert a value of type `{Self}`",
    note = "a hole inserts a `Code`, or an `Option`, `Vec` or slice of `Code`",
    note = "for a name, a string literal, a type or a doc comment, use the `code` module of the language, such as `kotlin::code::string_literal`",
    note = "for text that is already valid code, use `Code::raw`"
)]
pub trait Insert {
    /// Returns the code to insert.
    fn to_code(&self) -> Cow<'_, Code>;
}

/// A list that a `«name ", "»` hole of [`code!`] can insert.
#[diagnostic::on_unimplemented(
    message = "`code!` can't insert a value of type `{Self}` with a separator",
    note = "only a `Vec` or a slice of `Code` can have a separator"
)]
pub trait InsertList {
    /// Returns the items with `separator` between them. An item that is empty
    /// is still an item.
    fn joined(&self, separator: &str) -> Cow<'_, Code>;
}

impl Insert for Code {
    fn to_code(&self) -> Cow<'_, Code> {
        Cow::Borrowed(self)
    }
}

impl<T: Insert + ?Sized> Insert for &T {
    fn to_code(&self) -> Cow<'_, Code> {
        (**self).to_code()
    }
}

impl<T: Insert> Insert for Option<T> {
    fn to_code(&self) -> Cow<'_, Code> {
        self.as_ref()
            .map_or_else(|| Cow::Owned(Code::default()), Insert::to_code)
    }
}

impl<T: Insert> Insert for [T] {
    fn to_code(&self) -> Cow<'_, Code> {
        let items = self.iter().map(Insert::to_code);
        Cow::Owned(join(items.filter(|item| !item.text.is_empty()), "\n"))
    }
}

impl<T: Insert> Insert for Vec<T> {
    fn to_code(&self) -> Cow<'_, Code> {
        self.as_slice().to_code()
    }
}

impl<T: InsertList + ?Sized> InsertList for &T {
    fn joined(&self, separator: &str) -> Cow<'_, Code> {
        (**self).joined(separator)
    }
}

impl<T: Insert> InsertList for [T] {
    fn joined(&self, separator: &str) -> Cow<'_, Code> {
        Cow::Owned(join(self.iter().map(Insert::to_code), separator))
    }
}

impl<T: Insert> InsertList for Vec<T> {
    fn joined(&self, separator: &str) -> Cow<'_, Code> {
        self.as_slice().joined(separator)
    }
}

fn join<'a>(items: impl Iterator<Item = Cow<'a, Code>>, separator: &str) -> Code {
    let mut text = String::new();
    for (index, item) in items.enumerate() {
        if index > 0 {
            text.push_str(separator);
        }
        text.push_str(item.as_str());
    }
    Code { text }
}

#[cfg(test)]
mod tests;

/// Blocks that must not compile. The unit tests of `facet-generate-macros`
/// check the messages.
///
/// Rust, a tab in the indentation:
/// ```compile_fail
/// facet_generate::generation::code::code!("\n\ta\n");
/// ```
///
/// Rust, a hole that is not closed:
/// ```compile_fail
/// let name = facet_generate::generation::code::Code::raw("a");
/// facet_generate::generation::code::code!("«name");
/// ```
///
/// Rust, a `»` that does not close a hole:
/// ```compile_fail
/// facet_generate::generation::code::code!("name»");
/// ```
///
/// Rust, an empty hole:
/// ```compile_fail
/// facet_generate::generation::code::code!("«»");
/// ```
///
/// Rust, a hole that is not a path:
/// ```compile_fail
/// let name = facet_generate::generation::code::Code::raw("a");
/// facet_generate::generation::code::code!("«name.len()»");
/// ```
///
/// Rust, a variable that does not exist:
/// ```compile_fail,E0425
/// let name = facet_generate::generation::code::Code::raw("a");
/// facet_generate::generation::code::code!("«nmae»");
/// ```
///
/// Rust, a string slice:
/// ```compile_fail,E0277
/// let name = "a";
/// facet_generate::generation::code::code!("«name»");
/// ```
///
/// Rust, a `String`:
/// ```compile_fail,E0277
/// let name = String::from("a");
/// facet_generate::generation::code::code!("«name»");
/// ```
///
/// Rust, a type that a hole can't insert:
/// ```compile_fail,E0277
/// let count = 1;
/// facet_generate::generation::code::code!("«count»");
/// ```
///
/// Rust, a separator for a value that is not a list:
/// ```compile_fail,E0277
/// let name = facet_generate::generation::code::Code::raw("a");
/// facet_generate::generation::code::code!(r#"«name ", "»"#);
/// ```
///
/// Rust, a hole in a comment in bare code:
/// ```compile_fail
/// let name = facet_generate::generation::code::Code::raw("a");
/// facet_generate::generation::code::code! {
///     // $name
/// };
/// ```
///
/// Rust, a variable that does not exist, in bare code:
/// ```compile_fail,E0425
/// facet_generate::generation::code::code! { $nmae };
/// ```
///
/// Rust, a `String` in bare code:
/// ```compile_fail,E0277
/// let name = String::from("a");
/// facet_generate::generation::code::code! { $name };
/// ```
///
/// Rust, bare code with a value of a `macro_rules!` macro:
/// ```compile_fail
/// macro_rules! block {
///     ($e:expr) => { facet_generate::generation::code::code! { a $e } };
/// }
/// block!(1);
/// ```
///
/// Rust, a comment beside the string:
/// ```compile_fail
/// facet_generate::generation::code::code! { /* a */ "b" };
/// ```
#[cfg(doctest)]
struct CompileErrors;
