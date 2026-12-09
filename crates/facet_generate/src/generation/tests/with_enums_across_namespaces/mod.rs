use std::{
    fmt::{self, Display, Formatter},
    path::Path,
};

use facet::Facet;
use tempfile::tempdir;

use crate::{
    self as fg, Registry,
    generation::{
        bincode::BincodePlugin,
        csharp,
        json::JsonPlugin,
        kotlin, swift,
        tests::{SnapshotTarget, TargetLanguage, check_installers},
        typescript,
    },
    reflect, source_dir,
};

/// An installer and encoding whose output depends on whether a referenced
/// type is an enum. Its snapshots are in `snapshots/<layout>/<name>`.
#[derive(Clone, Copy)]
struct Target {
    name: &'static str,
    language: TargetLanguage,
    /// Writes the generated sources of a registry into a directory.
    generate: fn(&Registry, &Path),
}

impl Display for Target {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

impl SnapshotTarget for Target {
    fn dir_name(self) -> String {
        self.name.to_string()
    }

    fn runtime_dirs(self) -> &'static [&'static str] {
        self.language.runtime_dirs()
    }
}

const TARGETS: [Target; 7] = [
    Target {
        name: "csharp",
        language: TargetLanguage::CSharp,
        generate: |registry, dir| {
            csharp::Installer::new("Example", dir)
                .plugin(BincodePlugin)
                .generate(registry)
                .unwrap();
        },
    },
    Target {
        name: "kotlin",
        language: TargetLanguage::Kotlin,
        generate: |registry, dir| {
            kotlin::Installer::new("com.example", dir)
                .plugin(BincodePlugin)
                .generate(registry)
                .unwrap();
        },
    },
    Target {
        name: "kotlin_json",
        language: TargetLanguage::Kotlin,
        generate: |registry, dir| {
            kotlin::Installer::new("com.example", dir)
                .plugin(JsonPlugin)
                .generate(registry)
                .unwrap();
        },
    },
    Target {
        name: "swift",
        language: TargetLanguage::Swift,
        generate: |registry, dir| {
            swift::Installer::new("Example", dir)
                .plugin(BincodePlugin)
                .generate(registry)
                .unwrap();
        },
    },
    Target {
        name: "swift_json",
        language: TargetLanguage::Swift,
        generate: |registry, dir| {
            swift::Installer::new("Example", dir)
                .plugin(JsonPlugin)
                .generate(registry)
                .unwrap();
        },
    },
    Target {
        name: "typescript",
        language: TargetLanguage::TypeScript,
        generate: |registry, dir| {
            typescript::Installer::new("example", dir)
                .plugin(BincodePlugin)
                .generate(registry)
                .unwrap();
        },
    },
    Target {
        name: "typescript_json",
        language: TargetLanguage::TypeScript,
        generate: |registry, dir| {
            typescript::Installer::new("example", dir)
                .plugin(JsonPlugin)
                .generate(registry)
                .unwrap();
        },
    },
];

/// Generates `registry` with each of [`TARGETS`], and checks each against the
/// snapshots in `snapshots/<layout>`.
fn check_all(layout: &str, registry: &Registry) {
    check_each(layout, |_| registry);
}

/// Does the same as [`check_all`], but generates each target from the
/// registry that `registry_for` gives for the name of the target.
fn check_each<'r>(layout: &str, registry_for: impl Fn(&str) -> &'r Registry) {
    check_installers(
        &source_dir!().join("snapshots").join(layout),
        &TARGETS,
        |target, dir| (target.generate)(registry_for(target.name), dir),
    );
}

/// A ROOT type holding enums from namespace `kit`, and a `kit` type holding
/// the same enums.
///
/// TypeScript serializes an enum through the standalone functions beside it
/// and C# a unit-only enum through its `…Bincode` helper class, so both have
/// to know that a referenced type is an enum. They used to know only about
/// the enums of the module being generated, so a reference from ROOT treated
/// `Kit.Presence` as a class (`this.presence.serialize(…)`,
/// `Kit.Presence.deserialize(…)`), which did not compile. The `kit` type
/// guards the case that always worked.
///
/// The ROOT struct `Presence` shares its name with the `kit` enum, and must
/// still be serialized as a class.
#[test]
#[ignore = "#421"]
fn root_to_kit() {
    mod kit {
        use super::*;

        #[derive(Facet)]
        #[repr(C)]
        #[facet(fg::namespace = "kit")]
        #[allow(unused)]
        pub enum Presence {
            Online,
            Offline,
        }

        #[derive(Facet)]
        #[repr(C)]
        #[facet(fg::namespace = "kit")]
        #[allow(unused)]
        pub enum Shape {
            Circle(f64),
            Empty,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "kit")]
        pub struct Badge {
            pub presence: Presence,
            pub shape: Shape,
        }
    }

    #[derive(Facet)]
    struct Presence {
        since: u64,
    }

    #[derive(Facet)]
    struct Sighting {
        last_seen: Presence,
    }

    #[derive(Facet)]
    struct Card {
        presence: kit::Presence,
        shape: kit::Shape,
        shapes: Vec<Option<kit::Shape>>,
        badge: kit::Badge,
    }

    check_all("root_to_kit", &reflect!(Card, Sighting).unwrap());
}

/// A type in namespace `a` holding enums from namespace `b`.
///
/// C# qualifies the helper class the same way as the type, from the root
/// package rather than from the referring namespace (`Example.B`, not
/// `Example.A.B`).
#[test]
#[ignore = "#421"]
fn a_to_b() {
    #[derive(Facet)]
    #[repr(C)]
    #[facet(fg::namespace = "b")]
    #[allow(unused)]
    enum Status {
        Up,
        Down,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[facet(fg::namespace = "b")]
    #[allow(unused)]
    enum Signal {
        Level(u8),
        Silent,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "a")]
    struct Row {
        status: Status,
        signal: Signal,
    }

    #[derive(Facet)]
    struct App {
        row: Row,
    }

    check_all("a_to_b", &reflect!(App).unwrap());
}

/// A type in namespace `kv` holding enums pinned to ROOT.
///
/// TypeScript imports the root module as `Example` and reaches the enums and
/// their functions through it, C# qualifies them and the unit enum's helper
/// class with the root package (`Example.Level`, `Example.LevelBincode`), and
/// Kotlin with the root package (`com.example.Level`, not
/// `com.example.kv.Level`).
///
/// Swift imports the root target into `Kv` and qualifies the enums with it
/// (`Example.Level`). The ROOT `App` holding `Entry` would make the targets
/// depend on each other, which `SwiftPM` forbids, so Swift rejects that registry
/// and its snapshots are of `Entry` alone.
#[test]
#[ignore = "#421"]
fn namespace_to_root() {
    #[derive(Facet)]
    #[repr(C)]
    #[facet(fg::namespace)]
    #[allow(unused)]
    enum Level {
        Low,
        High,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[facet(fg::namespace)]
    #[allow(unused)]
    enum Outcome {
        Score(u32),
        Missing,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "kv")]
    struct Entry {
        level: Level,
        outcome: Outcome,
    }

    #[derive(Facet)]
    struct App {
        entry: Entry,
    }

    let app = reflect!(App).unwrap();
    let entry = reflect!(Entry).unwrap();
    check_each("namespace_to_root", |target| {
        if target.starts_with("swift") {
            &entry
        } else {
            &app
        }
    });

    let error = swift::Installer::new("Example", tempdir().unwrap().path())
        .plugin(BincodePlugin)
        .generate(&reflect!(App).unwrap())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(
            "`Example` references `Entry` in `Kv`; `Kv` references `Level`, `Outcome` in `Example`"
        ),
        "{error}"
    );
}

/// Builtin type names shadowed by a declaration in *another* module.
///
/// A C# namespace sees the types of the namespace it is nested in, so the
/// ROOT struct `Unit` shadows the runtime's `Unit` inside `Example.Kit` too.
/// A Swift module sees the types of the modules it imports, so the `kit`
/// struct `Set` shadows `Swift.Set` in the root module. Both modules have to
/// write the builtin fully qualified.
#[test]
#[ignore = "#421"]
fn builtins_shadowed_across_namespaces() {
    mod kit {
        use std::collections::BTreeSet;

        use super::*;

        #[derive(Facet)]
        #[facet(fg::namespace = "kit")]
        pub struct Set {
            pub value: u32,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "kit")]
        pub struct Tray {
            pub nothing: (),
            pub ids: BTreeSet<u32>,
        }
    }

    #[derive(Facet)]
    struct Unit {
        value: u32,
    }

    // `kit::Tray` is not a field: its `()` makes it not `Hashable` in Swift,
    // and Swift decides a ROOT type's conformance as if every type from
    // another module were `Hashable`, a separate bug.
    #[derive(Facet)]
    struct Shelf {
        set: kit::Set,
        ids: std::collections::BTreeSet<u32>,
        unit: Unit,
    }

    use kit::Tray;
    check_all(
        "builtins_shadowed_across_namespaces",
        &reflect!(Shelf, Tray).unwrap(),
    );
}
