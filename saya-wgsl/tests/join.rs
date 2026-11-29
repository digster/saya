//! Joining a crate's shaders (graphics library plan, checkpoint 7): a project's own library beside
//! saya's, and a build script's one call, into a folder of its own.

use std::path::{Path, PathBuf};

use saya_wgsl::check::validate;
use saya_wgsl::join::{Library, SAYA, ShaderBuild, build_into, index, join, join_with};

/// A scratch folder with `files` (paths under it, their text), removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("saya-join-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (path, text) in files {
            let file = dir.join(path);
            std::fs::create_dir_all(file.parent().expect("a file has a folder")).expect("mkdir");
            std::fs::write(file, text).expect("write");
        }
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A project's shared module: a colour any of its shaders can import.
const PALETTE: Library = Library {
    root: "palette",
    modules: &[(
        "stone",
        "fn stone() -> vec3f { return vec3f(0.34, 0.33, 0.31); }",
    )],
};

/// A fragment shader that imports from the project's library and from saya's.
const SHADER: &str = "import package::palette::stone::stone;\n\
     import package::wgsl::tonemap::agx;\n\
     @fragment fn fs() -> @location(0) vec4f { return vec4f(agx(stone(), 1.0), 1.0); }\n";

#[test]
fn a_project_adds_its_own_library_beside_sayas() {
    let crate_dir = Scratch::new("library", &[("shaders/rock.wesl", SHADER)]);
    let root = crate_dir.path().join("shaders");
    let joined =
        join_with(&root, "rock", &[], &[PALETTE]).expect("joins with the project's library");
    validate("rock", &joined).expect("the joined shader is valid WGSL");
    // Without it, the import has nothing to find.
    assert!(join(&root, "rock", &[]).is_err());
}

#[test]
fn two_libraries_cant_share_a_root() {
    let crate_dir = Scratch::new("roots", &[("shaders/rock.wesl", SHADER)]);
    let root = crate_dir.path().join("shaders");
    let clash = Library {
        root: SAYA.root,
        modules: &[],
    };
    let error = join_with(&root, "rock", &[], &[PALETTE, clash]).expect_err("saya's root is taken");
    assert!(error.message.contains("package::wgsl"), "{error}");
    let twice = join_with(&root, "rock", &[], &[PALETTE, PALETTE]).expect_err("taken twice");
    assert!(twice.message.contains("package::palette"), "{twice}");
}

#[test]
fn a_build_script_joins_every_shader_names_them_and_watches_the_folder() {
    let crate_dir = Scratch::new(
        "build",
        &[
            ("shaders/rock.wesl", SHADER),
            (
                "shaders/passes/plain.wesl",
                "@fragment fn fs() -> @location(0) vec4f { return vec4f(1.0); }",
            ),
        ],
    );
    let out = crate_dir.path().join("out");
    std::fs::create_dir_all(&out).expect("mkdir");
    let builds = [
        ShaderBuild {
            name: "rock",
            module: "rock",
            switches: &[],
        },
        ShaderBuild {
            name: "plain",
            module: "passes::plain",
            switches: &[],
        },
    ];
    let watched = build_into(crate_dir.path(), &out, &builds, &[PALETTE]).expect("builds");
    for name in ["rock.wgsl", "plain.wgsl", "shaders.rs"] {
        assert!(out.join(name).is_file(), "writes {name}");
    }
    let shaders = crate_dir.path().join("shaders");
    assert_eq!(
        watched,
        vec![
            shaders.clone(),
            shaders.join("passes").join("plain.wesl"),
            shaders.join("rock.wesl"),
        ]
    );
    let names = std::fs::read_to_string(out.join("shaders.rs")).expect("reads");
    assert_eq!(
        names,
        index(&builds, &[out.join("rock.wgsl"), out.join("plain.wgsl")])
    );
    assert!(names.contains("pub const ROCK: &str = include_str!("));
    assert!(names.contains("joined from `shaders/passes/plain.wesl`"));
    assert!(names.contains("(\"plain\", PLAIN),"));
    // A shader that doesn't join stops the build, naming it.
    let broken = [ShaderBuild {
        name: "missing",
        module: "missing",
        switches: &[],
    }];
    let error = build_into(crate_dir.path(), &out, &broken, &[]).expect_err("nothing to join");
    assert_eq!(error.shader, "missing");
}
