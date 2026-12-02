//! String literals in generated code.
//!
//! The JSON plugins write wire names, such as a field's `rename`, as string literals. A wire
//! name can hold any character, so each plugin escapes it with [`string`]. The languages
//! differ in the escape syntax, and in which other characters need an escape.

use std::fmt::Write as _;

/// The syntax of a Unicode escape for one code point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnicodeEscape {
    /// Four hex digits, `\u0001` (C# and Kotlin).
    #[cfg(any(feature = "csharp", feature = "kotlin", test))]
    FourDigits,
    /// Hex digits in braces, `\u{1}` (Swift).
    #[cfg(any(feature = "swift", test))]
    Braced,
}

/// A string literal in double quotes that holds `value`.
///
/// The literal escapes `"`, `\`, a newline, a carriage return and a tab. It writes each other
/// control character, and each character in `as_unicode`, as a Unicode escape in the syntax
/// that `unicode` gives. For example, C# gives U+2028 and U+2029 in `as_unicode`, because a C#
/// string literal cannot contain them. It also puts a backslash before each character in
/// `also`, for example `$` in Kotlin. Other characters do not change.
pub(crate) fn string(
    value: &str,
    unicode: UnicodeEscape,
    also: &[char],
    as_unicode: &[char],
) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if also.contains(&c) => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() || as_unicode.contains(&c) => {
                let _ = match unicode {
                    #[cfg(any(feature = "csharp", feature = "kotlin", test))]
                    UnicodeEscape::FourDigits => write!(out, "\\u{:04x}", u32::from(c)),
                    #[cfg(any(feature = "swift", test))]
                    UnicodeEscape::Braced => write!(out, "\\u{{{:x}}}", u32::from(c)),
                };
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::{UnicodeEscape, string};

    #[test]
    fn text_without_special_characters_does_not_change() {
        for unicode in [UnicodeEscape::FourDigits, UnicodeEscape::Braced] {
            assert_eq!(
                string("plain é ü 日本", unicode, &[], &[]),
                "\"plain é ü 日本\""
            );
        }
    }

    #[test]
    fn quotes_backslashes_and_whitespace_escapes_are_escaped() {
        assert_eq!(
            string("a\"b\\c\nd\re\tf", UnicodeEscape::FourDigits, &[], &[]),
            r#""a\"b\\c\nd\re\tf""#
        );
    }

    #[test]
    fn control_characters_use_the_unicode_escape_syntax() {
        let value = "\u{0}\u{1}\u{1f}\u{7f}\u{9f}";
        assert_eq!(
            string(value, UnicodeEscape::FourDigits, &[], &[]),
            r#""\u0000\u0001\u001f\u007f\u009f""#
        );
        assert_eq!(
            string(value, UnicodeEscape::Braced, &[], &[]),
            r#""\u{0}\u{1}\u{1f}\u{7f}\u{9f}""#
        );
    }

    #[test]
    fn extra_characters_get_a_backslash() {
        assert_eq!(
            string("$ref", UnicodeEscape::FourDigits, &['$'], &[]),
            r#""\$ref""#
        );
        assert_eq!(
            string("$ref", UnicodeEscape::FourDigits, &[], &[]),
            r#""$ref""#
        );
    }

    #[test]
    fn extra_characters_use_the_unicode_escape_syntax() {
        let value = "a\u{2028}b\u{2029}c";
        let separators = ['\u{2028}', '\u{2029}'];
        assert_eq!(
            string(value, UnicodeEscape::FourDigits, &[], &separators),
            r#""a\u2028b\u2029c""#
        );
        assert_eq!(
            string(value, UnicodeEscape::Braced, &[], &separators),
            r#""a\u{2028}b\u{2029}c""#
        );
        assert_eq!(
            string(value, UnicodeEscape::FourDigits, &[], &[]),
            "\"a\u{2028}b\u{2029}c\""
        );
    }
}
