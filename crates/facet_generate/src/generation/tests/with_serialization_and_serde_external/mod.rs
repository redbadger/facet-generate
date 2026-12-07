use facet::Facet;

use crate::{
    generation::{
        ExternalPackage, PackageLocation, SourceInstaller as _,
        bincode::BincodePlugin,
        kotlin, module,
        swift::Installer,
        tests::{TargetLanguage, check_installers_with_runtime_root},
        typescript,
    },
    reflect, source_dir,
};

#[test]
fn test() {
    #[derive(Facet)]
    struct Child {
        name: String,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Parent {
        Child(Child),
    }

    let registry = reflect!(Parent).unwrap();

    check_installers_with_runtime_root(
        &source_dir!().join("snapshots"),
        &[
            TargetLanguage::Kotlin,
            TargetLanguage::Swift,
            TargetLanguage::TypeScript,
        ],
        // Swift and TypeScript install the serde runtime as a package of its own.
        |target| match target {
            TargetLanguage::Swift => "Serde",
            TargetLanguage::TypeScript => "serde",
            _ => "",
        },
        |target, tmp_path| match target {
            TargetLanguage::Kotlin => {
                let package_name = "com.example";
                let mut installer = kotlin::Installer::new(package_name, tmp_path)
                    .plugin(BincodePlugin)
                    .external_packages(&[ExternalPackage {
                        for_namespace: "serde".to_string(),
                        location: PackageLocation::Path("com.novi.serde".to_string()),
                        module_name: None,
                        version: None,
                    }]);
                installer.install_serde_runtime().unwrap();
                for (module, registry) in &module::split(package_name, &registry) {
                    let config = module.config().clone().with_parent(package_name);
                    installer.install_module(&config, registry).unwrap();
                }
            }
            TargetLanguage::Swift => {
                let package_name = "Example";
                let mut installer = Installer::new(package_name, tmp_path.join(package_name))
                    .plugin(BincodePlugin)
                    .external_packages(&[ExternalPackage {
                        for_namespace: "serde".to_string(),
                        location: PackageLocation::Path("../Serde".to_string()),
                        module_name: None,
                        version: None,
                    }]);
                for (module, registry) in &module::split(package_name, &registry) {
                    let config = module.config().clone();
                    installer.install_module(&config, registry).unwrap();
                }
                installer.install_manifest(package_name).unwrap();

                let package_name = "Serde";
                let mut installer = Installer::new(package_name, tmp_path.join(package_name));
                installer.install_serde_runtime().unwrap();
                installer.install_manifest(package_name).unwrap();
            }
            TargetLanguage::TypeScript => {
                let package_name = "example";
                let mut installer =
                    typescript::Installer::new(package_name, tmp_path.join(package_name))
                        .plugin(BincodePlugin)
                        .external_packages(&[ExternalPackage {
                            for_namespace: "serde".to_string(),
                            location: PackageLocation::Path("../serde".to_string()),
                            module_name: None,
                            version: None,
                        }]);

                for (module, registry) in &module::split(package_name, &registry) {
                    let config = module.config().clone();
                    installer.install_module(&config, registry).unwrap();
                }
                installer.install_manifest(package_name).unwrap();

                let package_name = "serde";
                let mut installer =
                    typescript::Installer::new(package_name, tmp_path.join(package_name));
                installer.install_serde_runtime().unwrap();
                installer.install_manifest(package_name).unwrap();
            }
            // C# is not in the targets: its installer cannot write a serde runtime package alone.
            TargetLanguage::CSharp => unreachable!(),
        },
    );
}
