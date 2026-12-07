//! `reflect!` works in a crate that doesn't depend on `anyhow` (#230).
//!
//! This crate's tests can see `anyhow`, so the caller below shadows the name with an empty module
//! instead: a bare `anyhow::` path in the macro's expansion would fail to compile here.

mod caller {
    #[allow(dead_code)]
    mod anyhow {}

    use facet::Facet;
    use facet_generate::reflect;

    #[derive(Facet)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }

    #[test]
    fn reflect_does_not_need_anyhow_in_scope() {
        let registry = reflect!(Point).unwrap();
        assert_eq!(registry.len(), 1);
    }
}

mod types {
    use facet::Facet;
    use facet_generate::reflect;

    mod shapes {
        #[derive(facet::Facet)]
        pub struct Circle {
            pub radius: f64,
        }
    }

    #[derive(Facet)]
    struct Labelled<T> {
        label: String,
        value: T,
    }

    #[test]
    fn reflect_takes_paths_generics_and_a_trailing_comma() {
        let registry = reflect!(shapes::Circle, Labelled<u32>,).unwrap();
        let names: Vec<_> = registry.keys().map(|key| key.name.as_str()).collect();
        assert_eq!(names, ["Circle", "Labelled"]);
    }
}
