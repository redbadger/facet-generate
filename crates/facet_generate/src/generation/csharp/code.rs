//! Constructors of [`Code`] values for C#.
//!
//! A hole of [`code!`](crate::generation::code::code) inserts only [`Code`].
//! Each function here has the name of the helper that it wraps, or a similar
//! name, and returns the result of the helper as `Code`.
//!
//! This module is hidden, and it does not follow semver. See
//! [`generation::code`](crate::generation::code).

use super::naming;
use crate::generation::code::Code;

/// The C# name of the type that has the Rust name `name`, from
/// [`csharp::type_name`](super::type_name).
#[must_use]
pub fn type_name(name: &str) -> Code {
    Code::raw(super::type_name(name))
}

/// The C# name of the record for the variant `variant` of the enum
/// `enum_name`, from [`csharp::variant_record_name`](super::variant_record_name).
#[must_use]
pub fn variant_record_name(enum_name: &str, variant: &str) -> Code {
    Code::raw(super::variant_record_name(enum_name, variant))
}

/// The C# name of the member for the variant `variant` of a unit enum: `variant`
/// in `UpperCamelCase`.
#[must_use]
pub fn enum_member_name(variant: &str) -> Code {
    Code::raw(naming::enum_member_name(variant))
}

/// An XML doc comment that holds `lines`, from
/// [`csharp::write_doc`](super::write_doc). It is empty if `lines` has no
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
    fn a_variant_has_the_name_that_the_emitter_declares() {
        let record = variant_record_name("Event", "Event");
        let member = enum_member_name("on_hold");
        assert_eq!(code! { $record, $member }.as_str(), "Event_, OnHold");
    }

    #[test]
    fn a_name_is_in_upper_camel_case_and_a_doc_is_indented() {
        let doc_a = doc(&["One <T>.", "", "Two."]);
        let doc_b = doc::<&str>(&[]);
        let name = type_name("my_record");
        let code = code! {
            class A {
                $doc_a
                record $name;
                $doc_b
                record B;
            }
        };
        assert_eq!(
            code.as_str(),
            "\
class A {
    /// <summary>
    /// One &lt;T&gt;.
    ///
    /// Two.
    /// </summary>
    record MyRecord;
    record B;
}"
        );
    }
}
