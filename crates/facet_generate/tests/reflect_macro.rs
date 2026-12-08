//! `reflect!` works in a crate that depends only on `facet` and `facet_generate` (#230).
//!
//! The macro returns `facet_generate::Result<Registry>`, so a caller needs no other crate for
//! the error type, and `?` works in a function that returns `facet_generate::Result`.

mod caller {
    use facet::Facet;
    use facet_generate::{Error, Registry, reflect};

    #[derive(Facet)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }

    #[derive(Facet)]
    pub struct Mixed {
        pub a: Generic<u8>,
        pub b: Generic<u16>,
    }

    #[derive(Facet)]
    pub struct Generic<T> {
        pub value: T,
    }

    fn registry() -> facet_generate::Result<Registry> {
        let registry = reflect!(Point)?;
        Ok(registry)
    }

    #[test]
    fn reflect_needs_no_other_crate_for_its_error() {
        assert_eq!(registry().unwrap().len(), 1);
    }

    #[test]
    fn reflect_returns_the_typed_error() {
        let err: Error = reflect!(Mixed).unwrap_err();
        assert!(
            matches!(
                &err,
                Error::UnsupportedGenericType { generic_type, .. } if generic_type.contains("Generic")
            ),
            "{err:?}"
        );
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
