use std::io::Write as _;

use super::*;
use crate::generation::indent;

/// Writes `code` at level 0.
fn write(code: &Code, config: IndentConfig) -> String {
    let mut out = Vec::new();
    code.write(&mut IndentedWriter::new(&mut out, config))
        .unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn text_is_plain_and_has_no_final_newline() {
    assert_eq!(
        code!(r"a { ${b} } \n {{c}} %").text,
        r"a { ${b} } \n {{c}} %"
    );
    let block = code! {r#"
        class A {
            f("x")

        }
    "#};
    assert_eq!(block.text, "class A {\n    f(\"x\")\n\n}");
    assert_eq!(write(&block, IndentConfig::Space(4)), block.text + "\n");
}

#[test]
fn an_empty_block_writes_nothing() {
    for code in [
        code!(""),
        code! {"
        "},
        Code::default(),
    ] {
        assert_eq!(write(&code, IndentConfig::Space(4)), "");
    }
}

#[test]
fn a_hole_borrows_a_variable_or_a_field() {
    struct Field {
        name: Code,
        index: (u8, Code),
    }
    impl Field {
        fn code(&self) -> Code {
            code!("«self.name»")
        }
    }

    let field = Field {
        name: Code::raw("a"),
        index: (0, Code::raw("b")),
    };
    let r#type = Code::raw("T");
    assert_eq!(
        code!("«field.name»: «r#type» = «field.index.1»").text,
        "a: T = b"
    );
    assert_eq!(field.code(), field.name);
    assert_eq!(field.index.0, 0);
}

#[test]
fn bare_code_is_the_same_as_a_string() {
    struct Field {
        name: Code,
    }

    let field = Field {
        name: Code::raw("in"),
    };
    let (name, r#type) = (Code::raw("A"), Code::raw("T"));
    let args = vec![code! { a }, code! { b }];
    let empty = Code::default();
    let body = code! {
        if (x) {
            y()
        }
    };
    let bare = code! {
        /** Doc  é. */
        $empty
        class $(name)Impl<$r#type>( $(args ", ") ) : $name.Base {  // keep $ 5
            val  é_$(field.name) = $"{x}" + "$name"

            $body
        }
    };
    let string = code! {r#"
        /** Doc  é. */
        «empty»
        class «name»Impl<«r#type»>( «args ", "» ) : «name».Base {  // keep $ 5
            val  é_«field.name» = $"{x}" + "$name"

            «body»
        }
    "#};
    assert_eq!(bare, string);
    assert_eq!(
        [code!($name.b), code![$name.b]],
        [code! { $name.b }, code!("A.b")]
    );
}

#[test]
fn inserted_text_is_not_searched_for_holes() {
    let name = Code::raw("«other» »");
    assert_eq!(code!("a «name»").text, "a «other» »");
}

#[test]
fn a_list_is_joined() {
    let items = ["a", "", "b"].map(Code::raw).to_vec();
    assert_eq!(code!(r#"f(«items ", "»)"#).text, "f(a, , b)");
    assert_eq!(code!("«items»").text, "a\nb");
    let block = code! {r#"
        f(
            «items ",\n"»
        )
    "#};
    assert_eq!(block.text, "f(\n    a,\n    ,\n    b\n)");
}

#[test]
fn each_line_of_a_value_gets_the_indentation_of_its_line() {
    let body = code! {"
        if (x) {
            y();

        }
    "};
    let block = code! {"
        f {
            return «body»;
             * «body»
        }
    "};
    assert_eq!(
        block.text,
        "\
f {
    return if (x) {
        y();

    };
     * if (x) {
         y();

     }
}"
    );
}

/// A line of a value that has only spaces can be in a string literal, so the
/// block writes it as a writer does. A blank line of the block has no spaces.
/// Other indentation is not tested, because there four spaces become one level.
#[test]
fn a_line_of_a_value_that_has_only_spaces_keeps_them() {
    const LINES: &str = "a\n  \n    \n      \n\n\t\nb\n";
    let value = Code::from_writer(|w| write!(w, "{LINES}")).unwrap();
    let inner = code! {"
        g {
            «value»
          
        }
    "};
    let block = code! {
        f {
            $inner
        }
    };
    let mut out = Vec::new();
    let w = &mut IndentedWriter::new(&mut out, IndentConfig::Space(4));
    write!(w, "f ").unwrap();
    indent::block(w, |w| {
        write!(w, "g ")?;
        indent::block(w, |w| writeln!(w, "{LINES}"))
    })
    .unwrap();
    assert_eq!(
        write(&block, IndentConfig::Space(4)),
        String::from_utf8(out).unwrap()
    );
}

#[test]
fn text_after_a_final_newline_in_a_value_is_indented() {
    let value = Code::raw("a\n\n");
    let block = code! {"
        {
            «value»b
        }
    "};
    assert_eq!(block.text, "{\n    a\n    b\n}");
}

#[test]
fn a_line_is_removed_only_if_all_its_holes_are_empty() {
    let empty = Code::default();
    let none: Option<Code> = None;
    let list: Vec<Code> = vec![];
    let a = code!("a");
    let block = code! {r#"
        {
            «empty»
            «none» «list» «list ", "»
            «empty»«a»
            f(«empty»)

        }
    "#};
    assert_eq!(block.text, "{\n    a\n    f()\n\n}");
    assert_eq!(code!("«empty»"), empty);
}

#[test]
fn insertable_types() {
    let code = code!("a");
    let some = Some(&code);
    let references = &&code;
    let slice: &[Option<Code>] = &[Some(code!("d")), None, Some(code!("e"))];
    let vec = vec![&code, &code];
    let result = code!(r#"«code»«some»«references» «slice "|"» «vec "+"»"#);
    assert_eq!(result.text, "aaa d||e a+a");
    assert_eq!(code!("«slice»").text, "d\ne");
}

#[test]
fn a_level_is_the_indentation_of_the_writer() {
    let block = code! {"
        /**
         * Doc.
         */
        f {
            g {
                  h
            }

        }
    "};
    let expected = "\
>/**
> * Doc.
> */
>f {
>>g {
>>>  h
>>}

>}
after
";
    for (config, level) in [
        (IndentConfig::Tab, "\t"),
        (IndentConfig::Space(2), "  "),
        (IndentConfig::Space(4), "    "),
    ] {
        let mut out = Vec::new();
        let mut w = IndentedWriter::new(&mut out, config);
        indent::indent(&mut w, |w| block.write(w)).unwrap();
        writeln!(w, "after").unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            expected.replace('>', level)
        );
    }
}

#[test]
fn from_writer_makes_a_value_to_insert() {
    let body = Code::from_writer(|w| {
        write!(w, "if (x) ")?;
        indent::block(w, |w| code!("y();").write(w))
    })
    .unwrap();
    let block = code! {"
        f {
            «body»
        }
    "};
    assert_eq!(
        write(&block, IndentConfig::Tab),
        "f {\n\tif (x) {\n\t\ty();\n\t}\n}\n"
    );
}

#[test]
fn a_prefix_and_a_suffix_are_beside_the_text() {
    let code = code! {
        a {
            b
        }
    };
    assert_eq!(code.with_prefix(": ").text, ": a {\n    b\n}");
    assert_eq!(code.with_suffix(", ").text, "a {\n    b\n}, ");
    assert_eq!(
        code.with_prefix("(").with_suffix(")").text,
        "(a {\n    b\n})"
    );
}

#[test]
fn an_empty_value_does_not_get_a_prefix_or_a_suffix() {
    let empty = Code::default();
    assert_eq!(empty.with_prefix(": "), empty);
    assert_eq!(empty.with_suffix(" "), empty);
}

#[test]
fn a_value_with_a_prefix_gets_the_indentation_of_its_line() {
    let value = code! {
        g {
            y
        }
    };
    let value = value.with_prefix(" = ").with_suffix(";");
    let block = code! {
        f {
            x$value
        }
    };
    assert_eq!(block.text, "f {\n    x = g {\n        y\n    };\n}");
}

#[test]
fn raw_and_from_writer_remove_one_final_newline() {
    for (written, expected) in [("", ""), ("a", "a"), ("a\n", "a"), ("a\n\n", "a\n")] {
        let code = Code::from_writer(|w| write!(w, "{written}")).unwrap();
        assert_eq!(code.text, expected);
        assert_eq!(Code::raw(written), code);
    }
}

#[test]
fn from_writer_returns_an_error() {
    let error = Code::from_writer(|_| Err(io::Error::other("no"))).unwrap_err();
    assert_eq!(error.to_string(), "no");
    assert!(Code::from_writer(|w| w.write_all(&[0xff])).is_err());
}

#[test]
fn a_comment_has_holes() {
    let (name, rest) = (Code::raw("Circle"), Code::raw("a\nb"));
    let block = code! {
        /** Makes a `«name»`. */
        class $(name)Factory {
            // «name», not $5
            /* «rest» */
        }
    };
    assert_eq!(
        block.as_str(),
        "/** Makes a `Circle`. */\nclass CircleFactory {\n    // Circle, not $5\n    /* a\n    b */\n}"
    );
}

/// `assert_eq!` changes the tokens of a doc comment.
#[test]
fn a_doc_comment_can_be_in_another_macro() {
    let name = Code::raw("Circle");
    assert_eq!(
        code! {
            /** A "«name»". */
            /// «name» \ b
            a
        }
        .as_str(),
        "/** A \"Circle\". */\n/// Circle \\ b\na"
    );
}

#[test]
fn a_hole_takes_an_integer() {
    let index = 7_usize;
    let key = 3_u32;
    let sizes = vec![0_usize, 10];
    assert_eq!(code! { field$index: items[$key] }.text, "field7: items[3]");
    assert_eq!(code!("`«index»` «key»").text, "`7` 3");
    assert_eq!(code! { f($(sizes ", ")) }.text, "f(0, 10)");
    let block = code! {
        // The item «index».
        a();
    };
    assert_eq!(block.text, "// The item 7.\na();");
}

/// A line that has only empty holes is removed, but 0 is not empty.
#[test]
fn zero_is_not_an_empty_hole() {
    let index = 0_u32;
    let block = code! {
        a
        $index
        b
    };
    assert_eq!(block.text, "a\n0\nb");
}
