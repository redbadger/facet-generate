//! Constructors of [`Code`] values for Swift.
//!
//! A hole of [`code!`](crate::generation::code::code) inserts only [`Code`].
//! Each function here has the name of the helper that it wraps, or a similar
//! name, and returns the result of the helper as `Code`.
//!
//! This module is hidden, and it does not follow semver. See
//! [`generation::code`](crate::generation::code).

use crate::generation::code::Code;

/// The Swift property name of the field `name`, from
/// [`swift::field_name`](super::field_name).
#[must_use]
pub fn field_name(name: &str) -> Code {
    Code::raw(super::field_name(name))
}

/// The Swift `case` name of the enum variant `variant_name`, from
/// [`swift::case_name`](super::case_name).
#[must_use]
pub fn case_name(variant_name: &str) -> Code {
    Code::raw(super::case_name(variant_name))
}

/// A `///` comment that holds `lines`, from
/// [`swift::write_doc`](super::write_doc). It is empty if `lines` has no
/// text, so a hole that is alone on its line then removes the line.
#[must_use]
pub fn doc<S: AsRef<str>>(lines: &[S]) -> Code {
    Code::from_writer(|w| super::write_doc(w, lines)).expect("writing to a Vec cannot fail")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generation::code::code;

    #[test]
    fn each_name_is_escaped_and_each_doc_is_indented() {
        let doc_a = doc(&["One.", "", "Two."]);
        let doc_b = doc::<&str>(&[]);
        let name = case_name("Default");
        let field = field_name("in");
        let code = code! {
            enum A {
                $doc_a
                case $name($field: Int32)
                $doc_b
                case b
            }
        };
        assert_eq!(
            code.as_str(),
            "\
enum A {
    /// One.
    ///
    /// Two.
    case `default`(`in`: Int32)
    case b
}"
        );
    }
}
