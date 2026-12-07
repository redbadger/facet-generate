use facet::Facet;

use crate::generation::bincode::BincodePlugin;
use crate::{self as fg, source_dir};
use crate::{
    generation::{
        ExternalPackage, PackageLocation, csharp, kotlin, swift,
        tests::{TargetLanguage, check_installers},
        typescript,
    },
    reflect,
};

#[test]
fn test() {
    #[derive(Facet)]
    #[facet(fg::namespace = "other")]
    pub struct OtherChild {
        name: String,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[facet(fg::namespace = "other")]
    #[allow(unused)]
    pub enum OtherParent {
        Child(OtherChild),
    }

    #[derive(Facet)]
    struct Child {
        external: OtherParent,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Parent {
        Child(Child),
    }

    let registry = reflect!(Parent).unwrap();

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
                    .plugin(BincodePlugin)
                    .external_packages(&[ExternalPackage {
                        for_namespace: "other".to_string(),
                        location: PackageLocation::Path("com.example2.other".to_string()),
                        module_name: None,
                        version: None,
                    }])
                    .generate(&registry)
                    .unwrap();
            }
            TargetLanguage::Swift => {
                swift::Installer::new("Example", tmp_path)
                    .plugin(BincodePlugin)
                    .external_packages(&[ExternalPackage {
                        for_namespace: "other".to_string(),
                        location: PackageLocation::Url(
                            "https://github.com/example/other".to_string(),
                        ),
                        module_name: None,
                        version: Some("1.0.0".to_string()),
                    }])
                    .generate(&registry)
                    .unwrap();
            }
            TargetLanguage::TypeScript => {
                typescript::Installer::new("example", tmp_path)
                    .plugin(BincodePlugin)
                    .external_packages(&[ExternalPackage {
                        for_namespace: "other".to_string(),
                        location: PackageLocation::Url(
                            "https://registry.npmjs.org/other".to_string(),
                        ),
                        module_name: None,
                        version: Some("^1.0.0".to_string()),
                    }])
                    .generate(&registry)
                    .unwrap();
            }
            TargetLanguage::CSharp => {
                csharp::Installer::new("Example", tmp_path)
                    .plugin(BincodePlugin)
                    .external_packages(&[ExternalPackage {
                        for_namespace: "other".to_string(),
                        location: PackageLocation::Url(
                            "https://www.nuget.org/packages/Other".to_string(),
                        ),
                        module_name: None,
                        version: Some("1.0.0".to_string()),
                    }])
                    .generate(&registry)
                    .unwrap();
            }
        },
    );
}
