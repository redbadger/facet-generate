use facet::Facet;

use crate::{
    self as fg,
    generation::{
        bincode::BincodePlugin,
        csharp, kotlin,
        tests::{TargetLanguage, check_installers},
    },
    reflect, source_dir,
};

#[test]
fn test() {
    #[derive(Facet)]
    struct StructWithBytes {
        #[facet(fg::bytes)]
        data: Vec<u8>,
        name: String,
    }

    let registry = reflect!(StructWithBytes).unwrap();

    check_installers(
        &source_dir!().join("snapshots"),
        &[TargetLanguage::Kotlin, TargetLanguage::CSharp],
        |target, tmp_path| match target {
            TargetLanguage::Kotlin => {
                kotlin::Installer::new("com.example", tmp_path)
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
            _ => unreachable!(),
        },
    );
}
