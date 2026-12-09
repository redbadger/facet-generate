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

/// Two *named* namespaces, with one referencing the other.
///
/// The other namespace fixtures declare a single namespace referenced only from
/// the root module, so none of them exercises a reference between two named
/// namespaces — the case where the referring module's own name is already
/// namespace-qualified. Kotlin got that wrong: it rooted the sibling's package
/// at the current module rather than at the shared parent, emitting
/// `com.example.feature.kit.Row` for a type declared in `com.example.kit`, so
/// the generated source did not compile.
#[test]
#[ignore = "#421"]
fn test() {
    #[derive(Facet)]
    #[facet(fg::namespace = "kit")]
    pub struct Row {
        label: String,
    }

    // Lives in a *different* named namespace and holds a `kit` type, so the
    // emitted reference has to reach sideways rather than downwards.
    #[derive(Facet)]
    #[facet(fg::namespace = "feature")]
    pub struct FeatureView {
        rows: Vec<Row>,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Root {
        Feature(FeatureView),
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
