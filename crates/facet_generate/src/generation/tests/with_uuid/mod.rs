use facet::Facet;
use uuid::Uuid;

use crate::{
    generation::{
        bincode::BincodePlugin,
        csharp,
        json::JsonPlugin,
        kotlin, swift,
        tests::{TargetLanguage, check_installers},
        typescript,
    },
    reflect, source_dir,
};

/// A struct with a required and an optional UUID field, exercising both
/// bincode (16 raw bytes) and JSON (hyphenated string) encoding paths.
#[test]
fn test_bincode() {
    #[derive(Facet)]
    struct StructWithUuid {
        id: Uuid,
        parent_id: Option<Uuid>,
        name: String,
    }

    let registry = reflect!(StructWithUuid).unwrap();

    check_installers(
        &source_dir!().join("snapshots_bincode"),
        &[
            TargetLanguage::Kotlin,
            TargetLanguage::Swift,
            TargetLanguage::TypeScript,
            TargetLanguage::CSharp,
        ],
        |target, tmp_path| match target {
            TargetLanguage::Kotlin => {
                kotlin::Installer::new("com.example", tmp_path)
                    .plugin(BincodePlugin)
                    .generate(&registry)
                    .unwrap();
            }
            TargetLanguage::Swift => {
                swift::Installer::new("Example", tmp_path)
                    .plugin(BincodePlugin)
                    .generate(&registry)
                    .unwrap();
            }
            TargetLanguage::TypeScript => {
                typescript::Installer::new("example", tmp_path)
                    .plugin(BincodePlugin)
                    .generate(&registry)
                    .unwrap();
            }
            TargetLanguage::CSharp => {
                csharp::Installer::new("Example", tmp_path)
                    .plugin(BincodePlugin)
                    .generate(&registry)
                    .unwrap();
            }
        },
    );
}

#[test]
fn test_json() {
    #[derive(Facet)]
    struct StructWithUuid {
        id: Uuid,
        parent_id: Option<Uuid>,
        name: String,
    }

    let registry = reflect!(StructWithUuid).unwrap();

    check_installers(
        &source_dir!().join("snapshots_json"),
        &[
            TargetLanguage::Kotlin,
            TargetLanguage::Swift,
            TargetLanguage::TypeScript,
            TargetLanguage::CSharp,
        ],
        |target, tmp_path| match target {
            TargetLanguage::Kotlin => {
                kotlin::Installer::new("com.example", tmp_path)
                    .plugin(JsonPlugin)
                    .generate(&registry)
                    .unwrap();
            }
            TargetLanguage::Swift => {
                swift::Installer::new("Example", tmp_path)
                    .plugin(JsonPlugin)
                    .generate(&registry)
                    .unwrap();
            }
            TargetLanguage::TypeScript => {
                typescript::Installer::new("example", tmp_path)
                    .plugin(JsonPlugin)
                    .generate(&registry)
                    .unwrap();
            }
            TargetLanguage::CSharp => {
                csharp::Installer::new("Example", tmp_path)
                    .plugin(JsonPlugin)
                    .generate(&registry)
                    .unwrap();
            }
        },
    );
}
