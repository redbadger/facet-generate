//! Blocks of generated code that look like the code they generate.
//!
//! [`code!`] makes a [`Code`] value from bare code. All logic stays in Rust: use
//! `match`, `for` and `if` to make the parts, then insert them.
//!
//! # Example
//!
//! A hole inserts only [`Code`] and numbers, so that text which is not escaped
//! can't get into the output by accident. This Rust code writes a Kotlin
//! function for a field with the name `in`, which is a Kotlin keyword:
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
//! - For an index or a size, use the `u32` or the `usize`. Its digits never need
//!   an escape.
//! - For other text that is already valid code, use [`Code::raw`].
//!
//! # Stability
//!
//! This module and the `code` module of each language follow semver. The rule for
//! blank lines in [`code!`] is a part of the API too.
//!
//! Some items are public only because [`code!`] expands to them: `Part`,
//! `Code::from_lines`, `Code::from_static` and the methods of [`Insert`] and
//! [`InsertList`]. They are hidden in the docs, and they are not for direct use,
//! because any release can change them.

use std::{borrow::Cow, io, mem};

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
/// A hole borrows its variable. The variable must be a [`Code`], a `u32` or a
/// `usize`, or an `Option`, `Vec` or slice of one of these (see [`Insert`]).
/// With a separator, it must be a `Vec` or a slice (see [`InsertList`]). The
/// separator is a Rust string literal, so it can be `",\n"`. Inserted text is
/// not searched for holes.
///
/// If a value has more than one line, each line gets the indentation of the
/// line that has the hole. An empty line stays empty. A line that has only
/// spaces keeps them, because it can be in a string literal.
///
/// If a line has only holes and whitespace, and all of its holes are empty, the
/// line is removed, and at most one blank line with it:
///
/// - the blank line above it, if the next line that stays is blank or has less
///   indentation, or if there is no such line
/// - if not, the blank line below it, if the line above has less indentation, or
///   if there is no line above
///
/// So write an optional section with a blank line between it and each of its
/// neighbours:
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::code::{Code, code};
///
/// let class = |fields: Option<Code>, constructor: Option<Code>| code! {
///     class Core {
///         $fields
///
///         $constructor
///
///         fun last() {}
///     }
/// };
/// assert_eq!(
///     class(None, Some(Code::raw("init {}"))),
///     code! {
///         class Core {
///             init {}
///
///             fun last() {}
///         }
///     },
/// );
/// ```
///
/// A blank line stays if the lines that are then beside it are code at the same
/// level, such as when an empty doc comment is removed between them. Only the
/// lines of the block count: a blank line in an inserted value always stays.
///
/// In bare code, a `$` before other text, as in `$"{x}"`, is text. A `$name` or
/// a `«name»` in a string literal is also text. Kotlin has strings with `$name`,
/// and a value in a string literal must be escaped.
///
/// # Constants
///
/// A block without a hole can be the value of a `const` or a `static`. Its text
/// is made at compile time, so it is not copied when you use the constant:
///
/// **Rust**
///
/// ```
/// use facet_generate::generation::code::{Code, code};
///
/// const SERIALIZER: Code = code! { serializer };
///
/// let call = code! { value.serialize($SERIALIZER); };
/// assert_eq!(call.as_str(), "value.serialize(serializer);");
/// ```
///
/// A block with a hole can't be a constant, because its text is made at run time.
///
/// # The name of this crate
///
/// The macro expands to paths that start with `::facet_generate`. So it doesn't
/// work in a crate that gives this dependency another name in its `Cargo.toml`.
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

use super::indent::{IndentConfig, IndentWrite, IndentedWriter};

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
#[must_use = "a `Code` value does nothing until you write it or insert it in a block"]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Code {
    text: Cow<'static, str>,
}

impl Code {
    /// Returns `text` as it is, without one final newline.
    ///
    /// The caller vouches that `text` is valid code in the target language, in
    /// each place that inserts it. Nothing escapes or checks the text. Use it
    /// for text that you wrote, or for the result of a function that escapes. Do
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
        Self { text: text.into() }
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
    pub fn with_prefix(&self, prefix: &'static str) -> Self {
        self.with_affixes(prefix, "")
    }

    /// Returns the code with `suffix` after its last line, or an empty value if
    /// the code is empty.
    pub fn with_suffix(&self, suffix: &'static str) -> Self {
        self.with_affixes("", suffix)
    }

    fn with_affixes(&self, prefix: &str, suffix: &str) -> Self {
        if self.text.is_empty() {
            return Self::default();
        }
        Self {
            text: format!("{prefix}{}{suffix}", self.text).into(),
        }
    }

    /// Returns the text, without a final newline.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Returns the text as a `String`, without a final newline.
    ///
    /// The text is copied only if the value is from a [`code!`] block without a
    /// hole.
    ///
    /// Use it for an API that takes a `String`. To write the code, use
    /// [`write`](Self::write), which also changes the indentation to that of the
    /// writer.
    #[must_use]
    pub fn into_string(self) -> String {
        self.text.into_owned()
    }

    /// Returns the lines that `f` writes, without one final newline.
    ///
    /// Use it to insert the output of code that needs a writer, such as a
    /// function that takes an [`IndentWrite`]. The writer indents by four spaces,
    /// which is one level in a block.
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
        let mut level = 0;
        let result = self
            .text
            .split('\n')
            .try_for_each(|line| write_line(w, line, &mut level));
        set_level(w, &mut level, 0);
        result
    }

    /// Returns the text of a block without a hole, which the macro makes. Only
    /// the expansion of [`code!`] calls it.
    #[doc(hidden)]
    pub const fn from_static(text: &'static str) -> Self {
        Self {
            text: Cow::Borrowed(text),
        }
    }

    /// Joins the lines of a block. Only the expansion of [`code!`] calls it.
    #[doc(hidden)]
    pub fn from_lines(lines: &[(&str, &[Part<'_>])]) -> Self {
        // The size without the indentation of the other lines of each hole.
        let size = lines
            .iter()
            .map(|(indent, parts)| {
                let parts: usize = parts.iter().map(|part| part.as_str().len()).sum();
                indent.len() + parts + 1
            })
            .sum();
        let mut text = String::with_capacity(size);
        let mut is_first = true;
        let mut above = Above::Line {
            indent: None,
            skips_blank: false,
        };
        for (indent, parts) in lines {
            if is_removed(parts) {
                above.remove_section(indent.len());
                continue;
            }
            let is_blank = is_blank(parts);
            if is_blank && above.take_skip() {
                continue;
            }
            if let Some(blank) = above.unused_blank(is_blank, indent.len()) {
                text.truncate(blank.start);
                is_first = blank.is_first;
            }
            above = if is_blank {
                Above::Blank(Blank {
                    start: text.len(),
                    is_first,
                })
            } else {
                Above::Line {
                    indent: Some(indent.len()),
                    skips_blank: false,
                }
            };
            if !is_first {
                text.push('\n');
            }
            is_first = false;

            let mut line = Line::start(&mut text, indent);
            for part in *parts {
                match part {
                    // The macro splits the text of a block into lines.
                    Part::Text(value) => text.push_str(value),
                    Part::Hole(code) => line.insert(&mut text, indent, &code.text),
                }
            }
            line.end(&mut text);
        }
        // The end of the block closes each level.
        if let Above::EmptySection { blank, .. } = above {
            text.truncate(blank.start);
        }
        Self { text: text.into() }
    }
}

/// A blank line of a block, not of a value in a hole.
#[derive(Clone, Copy)]
struct Blank {
    /// Where the line starts, with the newline before it.
    start: usize,
    /// Whether it is the first line.
    is_first: bool,
}

/// What is above the next line of a block that is not complete.
enum Above {
    /// The start of the block, or a line that is not blank.
    Line {
        /// The size of its indentation, or `None` at the start of the block.
        indent: Option<usize>,
        /// Whether a line is removed below it that starts a level, so that a
        /// blank line which comes next is not necessary.
        skips_blank: bool,
    },
    Blank(Blank),
    /// One or more removed lines, below a blank line.
    EmptySection {
        blank: Blank,
        /// The size of the largest indentation of the removed lines.
        indent: usize,
    },
}

impl Above {
    /// Records that a line with the indentation `size` is removed.
    fn remove_section(&mut self, size: usize) {
        match self {
            Self::Line {
                indent,
                skips_blank,
            } => *skips_blank |= indent.is_none_or(|indent| indent < size),
            Self::Blank(blank) => {
                *self = Self::EmptySection {
                    blank: *blank,
                    indent: size,
                }
            }
            Self::EmptySection { indent, .. } => *indent = size.max(*indent),
        }
    }

    /// Returns whether to skip the blank line that comes next, and records that
    /// it is skipped.
    fn take_skip(&mut self) -> bool {
        match self {
            Self::Line { skips_blank, .. } => mem::take(skips_blank),
            _ => false,
        }
    }

    /// Returns the blank line above an empty section, if the next line makes it
    /// unnecessary. `is_blank` and `size` are for the next line: whether it is
    /// blank, and the size of its indentation.
    const fn unused_blank(&self, is_blank: bool, size: usize) -> Option<Blank> {
        match self {
            Self::EmptySection { blank, indent } if is_blank || size < *indent => Some(*blank),
            _ => None,
        }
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

    /// Adds the lines of `value`. Each line after the first gets `indent`, and
    /// the last one becomes the line that is not complete.
    fn insert(&mut self, text: &mut String, indent: &str, value: &str) {
        let Some((first, rest)) = value.split_once('\n') else {
            text.push_str(value);
            self.has_value |= !value.is_empty();
            return;
        };
        text.push_str(first);
        self.has_value |= !first.is_empty();
        self.end(text);
        text.push('\n');

        let last = if indent.is_empty() {
            // No line changes, so copy them all at the same time.
            let last = rest.rfind('\n').map_or(0, |newline| newline + 1);
            text.push_str(&rest[..last]);
            &rest[last..]
        } else {
            let mut rest = rest;
            while let Some((line, others)) = rest.split_once('\n') {
                if !line.is_empty() {
                    text.push_str(indent);
                    text.push_str(line);
                }
                text.push('\n');
                rest = others;
            }
            rest
        };
        *self = Self::start(text, indent);
        text.push_str(last);
        self.has_value = !last.is_empty();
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

/// Writes `line` with the level that its indentation gives. `level` is the
/// number of levels that `w` has now, above its level at the start.
fn write_line<W: IndentWrite + ?Sized>(
    w: &mut W,
    mut line: &str,
    level: &mut usize,
) -> io::Result<()> {
    if !line.is_empty() {
        let mut line_level = 0;
        // The writer does not indent an empty line. So in a line that has only
        // spaces, the last level stays text.
        while let Some(rest) = line.strip_prefix(LEVEL).filter(|rest| !rest.is_empty()) {
            line = rest;
            line_level += 1;
        }
        set_level(w, level, line_level);
        w.write_all(line.as_bytes())?;
    }
    w.write_all(b"\n")
}

/// Changes the level of `w` from `level` to `new_level`.
fn set_level<W: IndentWrite + ?Sized>(w: &mut W, level: &mut usize, new_level: usize) {
    while *level < new_level {
        w.indent();
        *level += 1;
    }
    while *level > new_level {
        w.unindent();
        *level -= 1;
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

impl Part<'_> {
    fn as_str(&self) -> &str {
        match self {
            Part::Text(text) => text,
            Part::Hole(code) => &code.text,
        }
    }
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

/// Returns `true` if a line has no hole, and its text is whitespace.
fn is_blank(parts: &[Part<'_>]) -> bool {
    parts
        .iter()
        .all(|part| matches!(part, Part::Text(text) if text.trim().is_empty()))
}

/// A value that a `«name»` hole of [`code!`] can insert.
///
/// `None` is empty. A list puts each item on its own line, and skips an item
/// that is empty. A number is its decimal digits, and is never empty.
///
/// Strings do not implement it, because a string can hold text that is not
/// escaped.
///
/// Only this crate can implement the trait. To insert a type of your own, make a
/// [`Code`] from it.
#[diagnostic::on_unimplemented(
    message = "`code!` can't insert a value of type `{Self}`",
    note = "a hole inserts a `Code`, a `u32` or a `usize`, or an `Option`, `Vec` or slice of one of these",
    note = "for a name, a string literal, a type or a doc comment, use the `code` module of the language, such as `kotlin::code::string_literal`",
    note = "for text that is already valid code, use `Code::raw`"
)]
pub trait Insert: sealed::Sealed {
    /// Returns the code to insert. Only the expansion of [`code!`] calls it.
    #[doc(hidden)]
    fn to_code(&self) -> Cow<'_, Code>;
}

/// A list that a `«name ", "»` hole of [`code!`] can insert.
///
/// Only this crate can implement the trait.
#[diagnostic::on_unimplemented(
    message = "`code!` can't insert a value of type `{Self}` with a separator",
    note = "only a `Vec` or a slice can have a separator"
)]
pub trait InsertList: sealed::Sealed {
    /// Returns the items with `separator` between them. An item that is empty
    /// is still an item. Only the expansion of [`code!`] calls it.
    #[doc(hidden)]
    fn joined(&self, separator: &str) -> Cow<'_, Code>;
}

/// Stops an implementation of [`Insert`] or [`InsertList`] in another crate. So
/// a release can add a method to the traits.
mod sealed {
    pub trait Sealed {}

    impl Sealed for super::Code {}
    impl Sealed for u32 {}
    impl Sealed for usize {}
    impl<T: Sealed + ?Sized> Sealed for &T {}
    impl<T: Sealed> Sealed for Option<T> {}
    impl<T: Sealed> Sealed for [T] {}
    impl<T: Sealed> Sealed for Vec<T> {}
}

impl Insert for Code {
    fn to_code(&self) -> Cow<'_, Code> {
        Cow::Borrowed(self)
    }
}

impl Insert for u32 {
    fn to_code(&self) -> Cow<'_, Code> {
        Cow::Owned(Code::raw(self.to_string()))
    }
}

impl Insert for usize {
    fn to_code(&self) -> Cow<'_, Code> {
        Cow::Owned(Code::raw(self.to_string()))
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
    Code { text: text.into() }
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
/// let is_open = true;
/// facet_generate::generation::code::code!("«is_open»");
/// ```
///
/// Rust, a separator for a value that is not a list:
/// ```compile_fail,E0277
/// let name = facet_generate::generation::code::Code::raw("a");
/// facet_generate::generation::code::code!(r#"«name ", "»"#);
/// ```
///
/// Rust, an implementation of `Insert` in another crate:
/// ```compile_fail,E0277
/// # use std::borrow::Cow;
/// # use facet_generate::generation::code::{Code, Insert};
/// struct Name(Code);
///
/// impl Insert for Name {
///     fn to_code(&self) -> Cow<'_, Code> {
///         Cow::Borrowed(&self.0)
///     }
/// }
/// ```
///
/// Rust, a block that is not used:
/// ```compile_fail
/// #![deny(unused_must_use)]
/// facet_generate::generation::code::code! { a };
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
