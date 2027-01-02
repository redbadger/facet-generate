//! A writer that indents each line, for [`Emitter`](crate::generation::Emitter)
//! implementations and plugins.
//!
//! Wrap a [`Write`] in an [`IndentedWriter`]. The writer puts the indentation
//! of the current level at the start of each line.
//!
//! [`IndentWrite::indent`] and [`IndentWrite::unindent`] change the level. To
//! write a block of generated code, use [`code!`](crate::generation::code::code),
//! and write its result with [`Code::write`](crate::generation::code::Code::write).

use std::io::{Result, Write};

/// How a single indentation level is represented in the output.
#[derive(Clone, Copy, Debug)]
pub enum IndentConfig {
    Tab,
    Space(usize),
}

/// Extension of [`Write`] that tracks indentation level.
///
/// [`indent()`](Self::indent) and [`unindent()`](Self::unindent) change the
/// nesting level. The concrete implementation is [`IndentedWriter`].
pub trait IndentWrite: Write {
    /// Returns the indentation config this writer was created with.
    ///
    /// This is object-safe (no `Self: Sized` bound) so it can be called
    /// through a `&mut dyn IndentWrite` trait object.
    fn config(&self) -> IndentConfig;

    fn indent(&mut self) {}
    fn unindent(&mut self) {}

    /// Create a child writer that writes to `out`, inheriting this writer's
    /// [`IndentConfig`].
    ///
    /// The child writes to its own separate `out` — the parent's buffer is
    /// unaffected.  Use this when output ordering forces you to buffer content
    /// before flushing it to the parent.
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
}
