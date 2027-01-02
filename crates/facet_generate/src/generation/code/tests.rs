use std::io::Write as _;

use super::*;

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
    writeln!(w, "f {{").unwrap();
    w.indent();
    writeln!(w, "g {{").unwrap();
    w.indent();
    writeln!(w, "{LINES}").unwrap();
    w.unindent();
    writeln!(w, "}}").unwrap();
    w.unindent();
    writeln!(w, "}}").unwrap();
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
        w.indent();
        block.write(&mut w).unwrap();
        w.unindent();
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
        writeln!(w, "if (x) {{")?;
        w.indent();
        code!("y();").write(w)?;
        w.unindent();
        writeln!(w, "}}")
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

/// An empty hole on its own line, below a blank line of the block.
#[test]
fn an_optional_section_has_a_blank_line_on_each_side() {
    let class = |section: Option<Code>| {
        code! {
            class A {
                fun first() {}

                $section

                fun last() {}
            }
        }
    };
    assert_eq!(
        class(Some(code! { init {} })).text,
        "class A {\n    fun first() {}\n\n    init {}\n\n    fun last() {}\n}"
    );
    assert_eq!(
        class(None).text,
        "class A {\n    fun first() {}\n\n    fun last() {}\n}"
    );
}

#[test]
fn an_empty_section_at_the_end_leaves_no_blank_line() {
    let section = |section: Option<Code>| {
        let inner = code! {
            {
                a

                $section
            }
        };
        let end = code! {
            a

            $section
        };
        [inner.text, end.text]
    };
    assert_eq!(section(None), ["{\n    a\n}", "a"]);
    assert_eq!(
        section(Some(code!("b"))),
        ["{\n    a\n\n    b\n}", "a\n\nb"]
    );
}

#[test]
fn a_blank_line_stays_above_code_with_an_empty_doc() {
    let doc = Code::default();
    let block = code! {
        a {
            b

            $doc
            c
        }

        $doc
        d {
            e
        }
    };
    assert_eq!(block.text, "a {\n    b\n\n    c\n}\n\nd {\n    e\n}");
}

#[test]
fn empty_sections_that_are_together_leave_one_blank_line_or_none() {
    let (one, two) = (Code::default(), Code::default());
    let apart = code! {
        a

        $one

        $two

        b
    };
    let together = code! {
        a

        $one
        $two

        b
    };
    let at_the_end = code! {
        {
            a

            $one

            $two
        }
    };
    assert_eq!(apart.text, "a\n\nb");
    assert_eq!(together.text, "a\n\nb");
    assert_eq!(at_the_end.text, "{\n    a\n}");
}

#[test]
fn an_empty_section_below_a_blank_first_line_leaves_that_line() {
    let section = |section: Option<Code>| {
        code! {"

            «section»

            a
        "}
        .text
    };
    assert_eq!(section(None), "\na");
    assert_eq!(section(Some(code!("b"))), "\nb\n\na");
}

/// A blank line of a value can be in a string literal or a doc comment.
#[test]
fn a_blank_line_of_a_value_stays() {
    let empty = Code::default();
    let value = Code::raw("a\n\nb\n\n");
    assert_eq!(value.text, "a\n\nb\n");
    let block = code! {
        {
            $value
            $empty
        }
        $value
        $empty

        c
    };
    assert_eq!(block.text, "{\n    a\n\n    b\n\n}\na\n\nb\n\n\nc");
    let blank = Code::raw("\n\n");
    let block = code! {
        a
        $blank
        $empty
    };
    assert_eq!(block.text, "a\n\n");
}

#[test]
fn an_empty_list_is_an_empty_section() {
    let list = |items: &[Code]| {
        code! {
            a

            $(items "\n\n")

            b
        }
        .text
    };
    assert_eq!(list(&[]), "a\n\nb");
    assert_eq!(list(&[code!("x"), code!("y")]), "a\n\nx\n\ny\n\nb");
}

/// The form without a blank line above the hole.
#[test]
fn a_section_with_a_newline_as_its_prefix() {
    let class = |section: Code| {
        let section = section.with_prefix("\n");
        code! {
            {
                a
                $section

                b
                $section
            }
        }
        .text
    };
    assert_eq!(class(Code::default()), "{\n    a\n\n    b\n}");
    assert_eq!(class(code!("x")), "{\n    a\n\n    x\n\n    b\n\n    x\n}");
}

#[test]
fn an_empty_section_at_the_start_leaves_no_blank_line() {
    let sections = |a: Option<&str>, b: Option<&str>| {
        let (a, b) = (a.map(Code::raw), b.map(Code::raw));
        let above_code = code! {
            {
                $a

                $b

                c
            }
        };
        let alone = code! {
            {
                $a

                $b
            }
        };
        let start = code! {
            $a

            $b

            c
        };
        [above_code.text, alone.text, start.text]
    };
    let (a, b) = (Some("a"), Some("b"));
    assert_eq!(
        sections(a, b),
        [
            "{\n    a\n\n    b\n\n    c\n}",
            "{\n    a\n\n    b\n}",
            "a\n\nb\n\nc"
        ]
    );
    assert_eq!(
        sections(a, None),
        ["{\n    a\n\n    c\n}", "{\n    a\n}", "a\n\nc"]
    );
    assert_eq!(
        sections(None, b),
        ["{\n    b\n\n    c\n}", "{\n    b\n}", "b\n\nc"]
    );
    assert_eq!(sections(None, None), ["{\n    c\n}", "{\n}", "c"]);
}

/// The lines of the block give the level, not the lines of a value.
#[test]
fn the_line_above_an_empty_section_has_the_level_of_its_hole() {
    let empty = Code::default();
    let value = Code::raw("a {\n    b");
    let block = code! {"
        «value»
        «empty»

        c
        {
            «value»
            «empty»

            c
        }
    "};
    assert_eq!(
        block.text,
        "a {\n    b\n\nc\n{\n    a {\n        b\n\n    c\n}"
    );
}

/// An empty section never takes two blank lines.
#[test]
fn a_second_blank_line_stays() {
    let empty = Code::default();
    let block = code! {
        {

            $empty

            a
            $empty

            b
        }
        {
            $empty


            c
        }
    };
    assert_eq!(block.text, "{\n\n    a\n\n    b\n}\n{\n\n    c\n}");
}

#[test]
fn the_text_of_code_becomes_a_string() {
    let code = code! {
        class A {
            b
        }
    };
    assert_eq!(code.into_string(), "class A {\n    b\n}");
    assert_eq!(Code::default().into_string(), "");
}

/// The macro makes the text of a block without a hole. It must be the text that
/// `from_lines` makes from the same lines.
#[test]
fn a_block_without_a_hole_has_the_text_of_its_lines() {
    type Lines<'a> = &'a [(&'a str, &'a [Part<'a>])];

    let text = Part::Text;
    let cases: [(Code, Lines<'_>); 9] = [
        (code!(""), &[]),
        (code!("\n\n"), &[("", &[])]),
        (code!("\n\n\n"), &[("", &[]), ("", &[])]),
        (code! { serializer }, &[("", &[text("serializer")])]),
        (code!(" a "), &[(" ", &[text("a ")])]),
        (
            code! {"

                a

                    b

            "},
            &[
                ("", &[]),
                ("", &[text("a")]),
                ("", &[]),
                ("    ", &[text("b")]),
                ("", &[]),
            ],
        ),
        (
            code!("\n    a\n          \n    b\n"),
            &[("", &[text("a")]), ("      ", &[]), ("", &[text("b")])],
        ),
        (
            code!("\n    a\n    \u{a0}\n"),
            &[("", &[text("a")]), ("", &[text("\u{a0}")])],
        ),
        (
            code! {

                a {
                    b

                }

            },
            &[
                ("", &[]),
                ("", &[text("a {")]),
                ("    ", &[text("b")]),
                ("", &[]),
                ("", &[text("}")]),
                ("", &[]),
            ],
        ),
    ];
    for (code, lines) in cases {
        assert_eq!(code, Code::from_lines(lines));
    }
}

#[test]
fn a_block_without_a_hole_can_be_a_constant() {
    const BARE: Code = code! { serializer };
    const STRING: Code = code!("`serializer`");
    const EMPTY: Code = code!("");
    static BARE_STATIC: Code = code! {
        f {
            x
        }
    };
    static STRING_STATIC: Code = code! {"
        'a'
    "};

    assert_eq!(BARE.as_str(), "serializer");
    assert_eq!(STRING.as_str(), "`serializer`");
    assert_eq!(EMPTY, Code::default());
    assert_eq!(BARE_STATIC.as_str(), "f {\n    x\n}");
    assert_eq!(STRING_STATIC.as_str(), "'a'");
    assert_eq!(code! { $BARE, $STRING_STATIC }.as_str(), "serializer, 'a'");
}
