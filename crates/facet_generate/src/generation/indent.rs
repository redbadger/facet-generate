//! A writer that indents each line, for [`Emitter`](crate::generation::Emitter)
//! implementations and plugins.
//!
//! Wrap a [`Write`] in an [`IndentedWriter`]. The writer puts the indentation
//! of the current level at the start of each line.
//!
//! Use these functions to write indented code. Each one takes the body as a
//! closure, and restores the indentation after the body:
//!
//! | Function | Writes |
//! |---|---|
//! | [`block`] | `{`, the body one level in, `}` and a newline |
//! | [`expr_block`] | `{`, the body one level in, `}`. The caller ends the line |
//! | [`lambda`] | `{ ` and the closure parameters, the body one level in, `}`. The caller ends the line |
//! | [`indent`] | the body one level in |
//! | [`switch`] | `{`, the body at the same level, `}` and a newline (Swift) |
//! | [`case`] | `case {pattern}:`, then the body one level in |
//! | [`default_case`] | `default:`, then the body one level in |
//!
//! The functions are generic. An emitter keeps its concrete writer in the
//! body, and a plugin uses them with its `&mut dyn IndentWrite`.
//!
//! [`IndentWrite::indent`] and [`IndentWrite::unindent`] change the level
//! directly. Use them only when one region does not fit in one closure.

use std::{
    fmt::Display,
    io::{Result, Write},
};

/// How a single indentation level is represented in the output.
#[derive(Clone, Copy, Debug)]
pub enum IndentConfig {
    Tab,
    Space(usize),
}

/// Controls where extra newlines are inserted around a `{ }` block opened
/// by [`IndentWrite::block`]. See the constants for examples.
#[derive(Clone, Copy, Default)]
pub struct Newlines {
    pub after_open: usize,
    pub after_close: usize,
}

impl Newlines {
    /// No extra newlines around the braces.
    ///
    /// Produces `{<content>}` — rarely used in practice.
    pub const NONE: Self = Self {
        after_open: 0,
        after_close: 0,
    };

    /// Newline after the opening brace only.
    ///
    /// Produces:
    /// ```text
    /// {
    ///     <content>}
    /// ```
    ///
    /// Good for inline closures / trailing lambdas where more code follows
    /// the closing brace on the same line, e.g. TypeScript:
    /// ```text
    /// serializeArray(value, serializer, (item, serializer) => {
    ///     serializer.serializeStr(item);
    /// });
    /// ```
    /// or C# object initializers:
    /// ```text
    /// return new MyClass {
    ///     Foo = foo,
    /// };
    /// ```
    pub const OPEN: Self = Self {
        after_open: 1,
        after_close: 0,
    };

    /// Newline after the closing brace only.
    ///
    /// Produces:
    /// ```text
    /// {<content>}
    /// ```
    ///
    /// Good for empty or minimal bodies where the opening `{` belongs to
    /// the preceding declaration, e.g. Kotlin:
    /// ```text
    /// data class UnitVariant() {
    /// }
    /// ```
    pub const CLOSE: Self = Self {
        after_open: 0,
        after_close: 1,
    };

    /// Newlines after both braces — standard block formatting.
    ///
    /// Produces:
    /// ```text
    /// {
    ///     <content>
    /// }
    /// ```
    ///
    /// The most common choice — used for class bodies, function bodies,
    /// enum declarations, namespace blocks, etc.
    pub const BOTH: Self = Self {
        after_open: 1,
        after_close: 1,
    };
}

/// Extension of [`Write`] that tracks indentation level.
///
/// Call [`indent()`](Self::indent) / [`unindent()`](Self::unindent) to
/// change nesting depth, or use [`block()`](Self::block) for RAII-managed
/// `{ }` pairs. The concrete implementation is [`IndentedWriter`].
pub trait IndentWrite: Write {
    /// Returns the indentation config this writer was created with.
    ///
    /// This is object-safe (no `Self: Sized` bound) so it can be called
    /// through a `&mut dyn IndentWrite` trait object.
    fn config(&self) -> IndentConfig;

    fn indent(&mut self) {}
    fn unindent(&mut self) {}

    /// Start a new block with RAII-style automatic closing.
    ///
    /// Writes a brace and indents, returning a [`Block`] guard that implements [`IndentWrite`].
    /// When the guard is dropped it unindents and writes a closing brace.
    /// Newlines are inserted according to the configured [`Newlines`].
    ///
    /// # Errors
    /// Returns an error if writing to the underlying writer fails.
    fn block(&mut self, newlines: Newlines) -> Result<Block<'_>>
    where
        Self: Sized,
    {
        write!(self, "{{")?;
        for _ in 0..newlines.after_open {
            writeln!(self)?;
        }
        self.indent();
        Ok(Block {
            writer: self,
            newlines,
        })
    }

    /// Create a child writer that writes to `out`, inheriting this writer's
    /// [`IndentConfig`].
    ///
    /// The child writes to its own separate `out` — the parent's buffer is
    /// unaffected.  Use this when output ordering forces you to buffer content
    /// before flushing it to the parent (e.g. writing feature helpers after
    /// imports).
    fn child<W: Write>(&self, out: W) -> IndentedWriter<W>
    where
        Self: Sized,
    {
        IndentedWriter::new(out, self.config())
    }

    /// Create a child writer that writes *through* this writer (i.e. uses the
    /// parent as its buffer), inheriting the [`IndentConfig`].
    ///
    /// The parent's current indentation becomes the baseline; the child's own
    /// [`indent`](Self::indent) / [`unindent`](Self::unindent) calls add on
    /// top of it.  The intermediate `Vec` + `write_all` pattern is eliminated
    /// entirely.
    fn child_writer(&mut self) -> IndentedWriter<&mut Self>
    where
        Self: Sized,
    {
        let config = self.config();
        IndentedWriter::new(self, config)
    }
}

/// RAII guard returned by [`IndentWrite::block`].
///
/// Implements [`Write`] and [`IndentWrite`] by delegating to the wrapped
/// writer. On [`Drop`], it unindents and writes the closing `}\n`.
pub struct Block<'a> {
    writer: &'a mut dyn IndentWrite,
    newlines: Newlines,
}

impl Write for Block<'_> {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        self.writer.write(buf)
    }

    fn flush(&mut self) -> Result<()> {
        self.writer.flush()
    }
}

impl IndentWrite for Block<'_> {
    fn config(&self) -> IndentConfig {
        self.writer.config()
    }

    fn indent(&mut self) {
        self.writer.indent();
    }

    fn unindent(&mut self) {
        self.writer.unindent();
    }
}

impl Drop for Block<'_> {
    fn drop(&mut self) {
        self.writer.unindent();
        let _ = write!(self.writer, "}}");
        for _ in 0..self.newlines.after_close {
            let _ = writeln!(self.writer);
        }
    }
}

/// Wraps any [`Write`] and automatically prepends the current indentation
/// at the start of each new line.
pub struct IndentedWriter<T> {
    out: T,
    indentation: Vec<u8>,
    config: IndentConfig,
    at_beginning_of_line: bool,
}

impl<T> IndentedWriter<T> {
    pub const fn new(out: T, config: IndentConfig) -> Self {
        Self {
            out,
            indentation: Vec::new(),
            config,
            at_beginning_of_line: true,
        }
    }
}

impl<T: Write> IndentWrite for IndentedWriter<T> {
    fn config(&self) -> IndentConfig {
        self.config
    }

    fn indent(&mut self) {
        match self.config {
            IndentConfig::Tab => {
                self.indentation.push(b'\t');
            }
            IndentConfig::Space(n) => {
                self.indentation.resize(self.indentation.len() + n, b' ');
            }
        }
    }

    fn unindent(&mut self) {
        match self.config {
            IndentConfig::Tab => {
                self.indentation.pop();
            }
            IndentConfig::Space(n) => {
                self.indentation
                    .truncate(self.indentation.len().saturating_sub(n));
            }
        }
    }
}

impl<T: Write> Write for IndentedWriter<T> {
    fn write(&mut self, mut buf: &[u8]) -> Result<usize> {
        let mut bytes_written = 0;

        while !buf.is_empty() {
            let (before_newline, has_newline, after_newline) =
                buf.iter().position(|&b| b == b'\n').map_or_else(
                    || (buf, false, &buf[buf.len()..]),
                    |idx| (&buf[..idx], true, &buf[idx + 1..]),
                );

            if self.at_beginning_of_line && !before_newline.is_empty() {
                self.out.write_all(&self.indentation)?;
                self.at_beginning_of_line = false;
            }

            self.out.write_all(before_newline)?;
            bytes_written += before_newline.len();

            if has_newline {
                self.out.write_all(b"\n")?;
                bytes_written += 1;
                self.at_beginning_of_line = true;
            }

            buf = after_newline;
        }

        Ok(bytes_written)
    }

    fn flush(&mut self) -> Result<()> {
        self.out.flush()
    }
}

/// Creates a `{ }` block scope on a `dyn IndentWrite` writer.
///
/// This is the dynamic-dispatch equivalent of [`IndentWrite::block`].
/// Because `block()` requires `Self: Sized` (it stores `&mut dyn IndentWrite`
/// internally), it cannot be called through a trait object. This free function
/// fills that gap — it writes the opening brace, bumps indentation, invokes
/// the closure, then restores indentation and writes the closing brace.
///
/// # Example
///
/// ```rust,ignore
/// use facet_generate::generation::indent::{with_block, Newlines};
///
/// fn emit(w: &mut dyn IndentWrite) -> std::io::Result<()> {
///     write!(w, "fun serialize() ")?;
///     with_block(w, Newlines::BOTH, |w| {
///         writeln!(w, "// body")?;
///         Ok(())
///     })
/// }
/// ```
///
/// # Errors
///
/// Returns an error if writing the opening brace, invoking the closure, or
/// writing the closing brace fails.
pub fn with_block<F>(w: &mut dyn IndentWrite, newlines: Newlines, f: F) -> Result<()>
where
    F: FnOnce(&mut dyn IndentWrite) -> Result<()>,
{
    write!(w, "{{")?;
    for _ in 0..newlines.after_open {
        writeln!(w)?;
    }
    w.indent();
    let result = f(w);
    w.unindent();
    write!(w, "}}")?;
    for _ in 0..newlines.after_close {
        writeln!(w)?;
    }
    result
}

/// Writes a `{ }` block: `{` and a newline, the body one level in, then `}`
/// and a newline.
///
/// Use it for a statement block, such as the body of a class, a function or
/// an `if`. Write the text that comes before `{`, such as `fun serialize() `,
/// before you call `block`.
///
/// ```rust
/// use std::io::Write as _;
/// use facet_generate::generation::indent::{self, IndentConfig, IndentedWriter};
///
/// let mut out = Vec::new();
/// let mut w = IndentedWriter::new(&mut out, IndentConfig::Space(4));
/// write!(w, "fun serialize() ")?;
/// indent::block(&mut w, |w| writeln!(w, "serializer.serialize_u8(value)"))?;
/// assert_eq!(
///     String::from_utf8(out).unwrap(),
///     "fun serialize() {\n    serializer.serialize_u8(value)\n}\n",
/// );
/// # Ok::<(), std::io::Error>(())
/// ```
///
/// # Errors
///
/// Returns the error of the body, or an error if a write to `w` fails. If the
/// body fails, `block` does not write `}`, but it restores the indentation.
pub fn block<W: IndentWrite + ?Sized>(
    w: &mut W,
    f: impl FnOnce(&mut W) -> Result<()>,
) -> Result<()> {
    expr_block(w, f)?;
    writeln!(w)
}

/// Writes a `{ }` block that ends in the middle of a line: `{` and a newline,
/// the body one level in, then `}`.
///
/// The caller writes the rest of the line after `}`, for example `);` after a
/// TypeScript arrow function or `};` after a C# object initializer.
///
/// # Errors
///
/// Returns the error of the body, or an error if a write to `w` fails. If the
/// body fails, `expr_block` does not write `}`, but it restores the
/// indentation.
pub fn expr_block<W: IndentWrite + ?Sized>(
    w: &mut W,
    f: impl FnOnce(&mut W) -> Result<()>,
) -> Result<()> {
    writeln!(w, "{{")?;
    indent(w, f)?;
    write!(w, "}}")
}

/// Writes a closure that has parameters: `{ ` and `params` on the first line,
/// the body one level in, then `}`.
///
/// For example, `params` is `value, serializer in` for a Swift closure, or
/// `key, value ->` for a Kotlin lambda. The caller writes the rest of the
/// line after `}`: a newline for a trailing closure, or more of the
/// expression, such as `()` or `,`.
///
/// # Errors
///
/// Returns the error of the body, or an error if a write to `w` fails. If the
/// body fails, `lambda` does not write `}`, but it restores the indentation.
pub fn lambda<W: IndentWrite + ?Sized>(
    w: &mut W,
    params: &str,
    f: impl FnOnce(&mut W) -> Result<()>,
) -> Result<()> {
    writeln!(w, "{{ {params}")?;
    indent(w, f)?;
    write!(w, "}}")
}

/// Writes the body one level in.
///
/// `indent` restores the indentation after the body, also when the body
/// fails. Use it in place of a call to [`IndentWrite::indent`] and a call to
/// [`IndentWrite::unindent`] around one region.
///
/// # Errors
///
/// Returns the error of the body.
pub fn indent<W: IndentWrite + ?Sized>(
    w: &mut W,
    f: impl FnOnce(&mut W) -> Result<()>,
) -> Result<()> {
    w.indent();
    let result = f(w);
    w.unindent();
    result
}

/// Writes a Swift `switch` body: `{` and a newline, the body at the same
/// level as the line that opens it, then `}` and a newline.
///
/// Swift puts each `case` label in line with `switch`. Write each case with
/// [`case`] and [`default_case`]. Kotlin and C# put their cases one level in, so use [`block`] for
/// them.
///
/// # Errors
///
/// Returns the error of the body, or an error if a write to `w` fails. If the
/// body fails, `switch` does not write `}`.
pub fn switch<W: IndentWrite + ?Sized>(
    w: &mut W,
    f: impl FnOnce(&mut W) -> Result<()>,
) -> Result<()> {
    writeln!(w, "{{")?;
    f(w)?;
    writeln!(w, "}}")
}

/// Writes `case {pattern}:` on its own line, then the body one level in.
///
/// Use it for a Swift or C# `case` that has statements below it. If the
/// pattern needs formatting, pass `format_args!`, as in
/// `case(w, format_args!(".{name}(let x)"), |w| …)`. If the statement is on the
/// same line as the label, write the line with `writeln!`.
///
/// # Errors
///
/// Returns the error of the body, or an error if a write to `w` fails.
/// `case` restores the indentation, also when the body fails.
pub fn case<W: IndentWrite + ?Sized>(
    w: &mut W,
    pattern: impl Display,
    f: impl FnOnce(&mut W) -> Result<()>,
) -> Result<()> {
    writeln!(w, "case {pattern}:")?;
    indent(w, f)
}

/// Writes `default:` on its own line, then the body one level in.
///
/// Use it for a Swift or C# `default` that has statements below it. If the
/// statement is on the same line as `default:`, write the line with
/// `writeln!`.
///
/// # Errors
///
/// Returns the error of the body, or an error if a write to `w` fails.
/// `default_case` restores the indentation, also when the body fails.
pub fn default_case<W: IndentWrite + ?Sized>(
    w: &mut W,
    f: impl FnOnce(&mut W) -> Result<()>,
) -> Result<()> {
    writeln!(w, "default:")?;
    indent(w, f)
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn basic() -> Result<()> {
        let mut buffer: Vec<u8> = Vec::new();

        let mut out = IndentedWriter::new(&mut buffer, IndentConfig::Space(2));

        writeln!(out, "foo")?;
        out.indent();
        writeln!(out, "bar")?;
        writeln!(out)?;
        writeln!(out, "bar")?;
        out.indent();
        writeln!(out, "foobar")?;
        writeln!(out)?;
        writeln!(out, "foobar")?;
        out.unindent();
        out.unindent();
        writeln!(out, "foo")?;

        insta::assert_snapshot!(String::from_utf8(buffer).unwrap(), @"
        foo
          bar

          bar
            foobar

            foobar
        foo
        ");

        Ok(())
    }

    #[test]
    fn function_block() -> Result<()> {
        let mut buffer: Vec<u8> = Vec::new();

        let mut w = IndentedWriter::new(&mut buffer, IndentConfig::Space(2));

        write!(w, "fn foo() ")?;
        {
            let mut w = w.block(Newlines::BOTH)?;
            writeln!(w, r#"let _ = "hello";"#)?;
        }

        insta::assert_snapshot!(String::from_utf8(buffer).unwrap(), @r#"
        fn foo() {
          let _ = "hello";
        }
        "#);

        Ok(())
    }

    #[test]
    fn closure_block() -> Result<()> {
        let mut buffer: Vec<u8> = Vec::new();

        let mut w = IndentedWriter::new(&mut buffer, IndentConfig::Space(2));

        write!(w, "fn foo() ")?;
        {
            let mut w = w.block(Newlines::OPEN)?;
            write!(w, r#"let _ = "hello";"#)?;
        }

        insta::assert_snapshot!(String::from_utf8(buffer).unwrap(), @r#"
        fn foo() {
          let _ = "hello";}
        "#);

        Ok(())
    }

    #[test]
    fn trailing_block() -> Result<()> {
        let mut buffer: Vec<u8> = Vec::new();

        let mut w = IndentedWriter::new(&mut buffer, IndentConfig::Space(2));

        write!(w, "fn foo() ")?;
        {
            let mut w = w.block(Newlines::CLOSE)?;
            write!(w, r#"let _ = "hello";"#)?;
        }

        insta::assert_snapshot!(String::from_utf8(buffer).unwrap(), @r#"fn foo() {let _ = "hello";}"#);

        Ok(())
    }

    // ----- child writer tests -----

    /// A child created with `parent.child(out)` writes to its own buffer but
    /// inherits the parent's `IndentConfig`, so callers never have to repeat
    /// the config at every call-site.
    #[test]
    fn child_inherits_config() -> Result<()> {
        // Use Space(3) – a deliberately unusual width so it is obvious the
        // child is not just picking up a hardcoded default.
        let mut parent_buf: Vec<u8> = Vec::new();
        let parent = IndentedWriter::new(&mut parent_buf, IndentConfig::Space(3));

        let mut child_buf: Vec<u8> = Vec::new();
        let mut child = parent.child(&mut child_buf);

        writeln!(child, "top")?;
        child.indent();
        writeln!(child, "indented")?;
        child.unindent();
        writeln!(child, "bottom")?;
        drop(child);

        // The parent's own buffer must be untouched – the child wrote to its
        // own separate buffer.
        assert_eq!(parent_buf, Vec::<u8>::new());

        // The child used Space(3) inherited from the parent.
        insta::assert_snapshot!(String::from_utf8(child_buf).unwrap(), @"
top
   indented
bottom
");

        Ok(())
    }

    /// A child created with `parent.child_writer()` writes *through* the
    /// parent rather than to a separate buffer.  The parent's current
    /// indentation becomes the baseline, and the child's own indent/unindent
    /// calls add on top of it.
    #[test]
    fn child_writer_uses_parents_buffer() -> Result<()> {
        let mut buffer: Vec<u8> = Vec::new();
        let mut parent = IndentedWriter::new(&mut buffer, IndentConfig::Space(2));

        writeln!(parent, "outer")?;
        parent.indent(); // parent is now at one level (2 spaces)

        {
            let mut child = parent.child_writer();
            writeln!(child, "middle")?; // gets parent's 2-space base
            child.indent();
            writeln!(child, "inner")?; // gets parent's 2 + child's 2 = 4 spaces
        } // child dropped; parent borrow released

        parent.unindent();
        writeln!(parent, "end")?;

        insta::assert_snapshot!(String::from_utf8(buffer).unwrap(), @"
outer
  middle
    inner
end
");

        Ok(())
    }

    /// When the parent is only available as `&mut dyn IndentWrite`, callers
    /// obtain the config with `w.config()` and then construct the child
    /// manually.  This covers the pattern used in bincode/kotlin where the
    /// intermediate `Vec` + `write_all` can be eliminated.
    #[test]
    fn child_writer_through_dyn_indent_write() -> Result<()> {
        let mut buffer: Vec<u8> = Vec::new();
        let mut parent = IndentedWriter::new(&mut buffer, IndentConfig::Space(4));
        parent.indent(); // simulate being one level deep (e.g., inside a class body)

        let w: &mut dyn IndentWrite = &mut parent;
        {
            let config = w.config();
            let mut child = IndentedWriter::new(&mut *w, config);

            writeln!(child, "content")?; // parent's 4-space base
            child.indent();
            writeln!(child, "nested")?; // parent's 4 + child's 4 = 8 spaces
        }

        insta::assert_snapshot!(String::from_utf8(buffer).unwrap(), @"
    content
        nested
");

        Ok(())
    }

    // ----- block, expr_block, lambda, indent, switch, case and default_case -----

    /// Writes `f` with a 4-space `IndentedWriter` and returns the text.
    fn render(f: impl FnOnce(&mut IndentedWriter<&mut Vec<u8>>) -> Result<()>) -> String {
        let mut buffer: Vec<u8> = Vec::new();
        let mut w = IndentedWriter::new(&mut buffer, IndentConfig::Space(4));
        f(&mut w).unwrap();
        String::from_utf8(buffer).unwrap()
    }

    #[test]
    fn block_writes_a_statement_block() {
        let actual = render(|w| {
            write!(w, "fun foo() ")?;
            super::block(w, |w| writeln!(w, "bar()"))?;
            writeln!(w, "after")
        });
        insta::assert_snapshot!(actual, @"
        fun foo() {
            bar()
        }
        after
        ");
    }

    #[test]
    fn expr_block_lets_the_caller_end_the_line() {
        let actual = render(|w| {
            write!(w, "items.forEach((item) => ")?;
            expr_block(w, |w| writeln!(w, "use(item);"))?;
            writeln!(w, ");")
        });
        insta::assert_snapshot!(actual, @"
        items.forEach((item) => {
            use(item);
        });
        ");
    }

    #[test]
    fn lambda_writes_the_params_after_the_brace() {
        let actual = render(|w| {
            write!(w, "map.serialize(serializer) ")?;
            lambda(w, "key, value ->", |w| {
                writeln!(w, "key.serialize()")?;
                writeln!(w, "value.serialize()")
            })?;
            writeln!(w)?;
            write!(w, "let x = try ")?;
            lambda(w, "() throws -> Int in", |w| writeln!(w, "return 1"))?;
            writeln!(w, "()")?;
            writeln!(w, "after")
        });
        insta::assert_snapshot!(actual, @"
        map.serialize(serializer) { key, value ->
            key.serialize()
            value.serialize()
        }
        let x = try { () throws -> Int in
            return 1
        }()
        after
        ");
    }

    #[test]
    fn indent_writes_the_body_one_level_in() {
        let actual = render(|w| {
            writeln!(w, "val x =")?;
            super::indent(w, |w| writeln!(w, "compute()"))?;
            writeln!(w, "after")
        });
        insta::assert_snapshot!(actual, @"
        val x =
            compute()
        after
        ");
    }

    #[test]
    fn switch_and_case_write_the_swift_layout() {
        let actual = render(|w| {
            write!(w, "switch self ")?;
            switch(w, |w| {
                case(w, ".a", |w| writeln!(w, "return 0"))?;
                case(w, format_args!(".b(let {})", "x"), |w| {
                    writeln!(w, "return x")
                })?;
                default_case(w, |w| writeln!(w, "return 1"))
            })?;
            writeln!(w, "after")
        });
        insta::assert_snapshot!(actual, @"
        switch self {
        case .a:
            return 0
        case .b(let x):
            return x
        default:
            return 1
        }
        after
        ");
    }

    #[test]
    fn the_functions_nest() {
        let actual = render(|w| {
            write!(w, "class A ")?;
            super::block(w, |w| {
                write!(w, "fun f() ")?;
                super::block(w, |w| {
                    write!(w, "list.forEach ")?;
                    lambda(w, "item ->", |w| {
                        write!(w, "when (item) ")?;
                        super::block(w, |w| writeln!(w, "else -> {{}}"))
                    })?;
                    writeln!(w)?;
                    write!(w, "val y = run ")?;
                    expr_block(w, |w| writeln!(w, "1"))?;
                    writeln!(w)
                })
            })
        });
        insta::assert_snapshot!(actual, @"
        class A {
            fun f() {
                list.forEach { item ->
                    when (item) {
                        else -> {}
                    }
                }
                val y = run {
                    1
                }
            }
        }
        ");
    }

    /// Each function restores the indentation when the body fails, and
    /// returns the error of the body.
    #[test]
    fn a_body_that_fails_restores_the_indentation() {
        fn fail<W: IndentWrite + ?Sized>(w: &mut W) -> Result<()> {
            writeln!(w, "partial")?;
            Err(std::io::Error::other("body failed"))
        }

        let actual = render(|w| {
            let errors = [
                super::block(w, fail),
                expr_block(w, fail),
                lambda(w, "x ->", fail),
                super::indent(w, fail),
                switch(w, fail),
                case(w, ".a", fail),
                default_case(w, fail),
            ];
            for error in errors {
                assert_eq!(error.unwrap_err().to_string(), "body failed");
            }
            writeln!(w, "level 0")
        });
        insta::assert_snapshot!(actual, @"
        {
            partial
        {
            partial
        { x ->
            partial
            partial
        {
        partial
        case .a:
            partial
        default:
            partial
        level 0
        ");
    }

    /// A writer that fails when it gets a `}`.
    struct FailOnClose(Vec<u8>);

    impl Write for FailOnClose {
        fn write(&mut self, buf: &[u8]) -> Result<usize> {
            if buf.contains(&b'}') {
                return Err(std::io::Error::other("cannot write }"));
            }
            self.0.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> Result<()> {
            Ok(())
        }
    }

    /// A failed write of `}` is an error, and the indentation is restored.
    #[test]
    fn a_failed_write_of_the_closing_brace_is_an_error() {
        let mut w = IndentedWriter::new(FailOnClose(Vec::new()), IndentConfig::Space(4));
        let body = |w: &mut IndentedWriter<FailOnClose>| writeln!(w, "body");

        assert!(super::block(&mut w, body).is_err());
        assert!(expr_block(&mut w, body).is_err());
        assert!(lambda(&mut w, "x ->", body).is_err());
        assert!(switch(&mut w, body).is_err());
        writeln!(w, "level 0").unwrap();

        insta::assert_snapshot!(String::from_utf8(w.out.0).unwrap(), @"
        {
            body
        {
            body
        { x ->
            body
        {
        body
        level 0
        ");
    }

    /// The functions take a `dyn IndentWrite`, as a plugin gets it.
    #[test]
    fn the_functions_take_a_dyn_writer() {
        fn emit(w: &mut dyn IndentWrite) -> Result<()> {
            write!(w, "fun f() ")?;
            super::block(w, |w| {
                write!(w, "list.map ")?;
                lambda(w, "it ->", |w| {
                    case(w, 1, |w| super::indent(w, |w| writeln!(w, "deep")))
                })?;
                writeln!(w)?;
                write!(w, "switch x ")?;
                switch(w, |w| writeln!(w, "default: break"))?;
                write!(w, "val y = ")?;
                expr_block(w, |w| writeln!(w, "1"))?;
                writeln!(w)
            })
        }

        let actual = render(|w| emit(w));
        insta::assert_snapshot!(actual, @"
        fun f() {
            list.map { it ->
                case 1:
                        deep
            }
            switch x {
            default: break
            }
            val y = {
                1
            }
        }
        ");
    }

    /// A generic emitter keeps its concrete writer in the body, so it can
    /// call code that needs `Sized`, such as `child_writer`.
    #[test]
    fn the_functions_keep_a_generic_writer() {
        fn emit<W: IndentWrite>(w: &mut W) -> Result<()> {
            write!(w, "fun f() ")?;
            super::block(w, |w: &mut W| {
                let mut child = w.child_writer();
                writeln!(child, "from the child")
            })
        }

        let actual = render(|w| emit(w));
        insta::assert_snapshot!(actual, @"
        fun f() {
            from the child
        }
        ");
    }
}
