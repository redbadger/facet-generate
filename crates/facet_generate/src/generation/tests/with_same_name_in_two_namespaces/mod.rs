use facet::Facet;

use crate::{self as fg, source_dir};
use crate::{
    generation::{
        csharp, kotlin, swift,
        tests::{TargetLanguage, check_installers},
        typescript,
    },
    reflect,
};

/// Two different Rust types with the same name, one explicitly in namespace `a` and one inherited
/// into namespace `b` (#138).
///
/// They are two types, not one type with an ambiguous namespace, so each is generated in its own
/// namespace, both under the name `Child`.
#[test]
#[ignore = "#421"]
fn test() {
    mod one {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[facet(fg::namespace = "a")]
        pub struct Child {
            pub x: u8,
        }
    }
    mod two {
        use facet::Facet;

        #[derive(Facet)]
        pub struct Child {
            pub y: u8,
        }
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "b")]
    pub struct Parent {
        first: one::Child,
        second: two::Child, // inherits "b"
    }

    #[derive(Facet)]
    pub struct Root {
        parent: Parent,
    }

    let registry = reflect!(Root).unwrap();

    check_installers(
        &source_dir!().join("snapshots"),
        &[
            TargetLanguage::Kotlin,
            TargetLanguage::Swift,
            TargetLanguage::TypeScript,
            TargetLanguage::CSharp,
        ],
        |target, tmp_path| match target {
            TargetLanguage::Kotlin => {
                kotlin::Installer::new("com.example", tmp_path)
                    .generate(&registry)
                    .unwrap();
            }
            TargetLanguage::Swift => {
                swift::Installer::new("Example", tmp_path)
                    .generate(&registry)
                    .unwrap();
            }
            TargetLanguage::TypeScript => {
                typescript::Installer::new("example", tmp_path)
                    .generate(&registry)
                    .unwrap();
            }
            TargetLanguage::CSharp => {
                csharp::Installer::new("Example", tmp_path)
                    .generate(&registry)
                    .unwrap();
            }
        },
    );
}
