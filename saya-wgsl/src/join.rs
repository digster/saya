//! Joins a renderer's WESL shaders into finished WGSL at build time (plan W4: WESL, settled in
//! checkpoint 1).
//!
//! WESL is pinned at 0.4.0, the newest release that builds with the workspace's Rust 1.93
//! (`rust-version`): 0.4.3 onwards need Rust 1.97. Raise it only with the workspace's
//! `rust-version`.
//!
//! A renderer keeps its shaders as `.wesl` files under one root. Each file may import from its
//! neighbours (`import package::cube::common::frame;`), from saya's shared library
//! ([`SAYA`]: `import package::wgsl::lighting::direct_diffuse;`) and from any [`Library`] a
//! project adds (graphics library plan, checkpoint 7), and may switch code on and off with
//! `@if(name)`. [`join`] resolves the imports, applies one set of switches, strips what the entry
//! points never reach, and returns plain WGSL. A switch the call doesn't name is an error, so a
//! shader can't be built with a switch silently left at a default.
//!
//! A crate's build script is one call, [`build`]: every shader it lists joined from its
//! `shaders/` folder into `OUT_DIR`, and a `shaders.rs` there naming each, which the crate
//! includes (`pub mod shaders { include!(concat!(env!("OUT_DIR"), "/shaders.rs")); }`).
//!
//! The output is deterministic: the same files and switches always give the same text, which is
//! what the renderer's fingerprint tests rely on. WESL 0.4.0's linker gathers imported
//! declarations through hash maps, so the order it prints them in varies from build to build;
//! [`join`] sorts the module's declarations (module-scope order means nothing in WGSL).

use std::collections::HashMap;
use std::fmt;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use wesl::syntax::{ModulePath, PathOrigin};
use wesl::{CompileOptions, EscapeMangler, Feature, FileResolver, Router, VirtualResolver};

/// One shader a renderer builds: a name for the output, the module that holds its entry points
/// (`cube::shell` is `<root>/cube/shell.wesl`), and the value of every switch it uses.
#[derive(Clone, Debug)]
pub struct ShaderBuild {
    pub name: &'static str,
    pub module: &'static str,
    pub switches: &'static [(&'static str, bool)],
}

/// A set of WESL modules mounted for imports at `package::<root>::<module>`: saya's own
/// ([`SAYA`]), or a project's, shared between its crates or kept apart from any one crate's
/// `shaders/` (one library module imports another as `super::`).
#[derive(Clone, Copy, Debug)]
pub struct Library {
    /// Where it's mounted: `package::<root>`.
    pub root: &'static str,
    /// Its modules, as (name, WESL source), typically `include_str!`'d.
    pub modules: &'static [(&'static str, &'static str)],
}

/// saya's shared library ([`crate::LIBRARY`]), at `package::wgsl`: joined with every shader.
pub const SAYA: Library = Library {
    root: crate::LIBRARY_ROOT,
    modules: crate::LIBRARY,
};

/// A shader that wouldn't join, with WESL's own message (file, line and what was wrong).
#[derive(Debug)]
pub struct JoinError {
    pub shader: String,
    pub message: String,
}

impl fmt::Display for JoinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "shader `{}` doesn't join: {}", self.shader, self.message)
    }
}

impl std::error::Error for JoinError {}

/// The resolver for one renderer: its own files under `root`, and saya's library and `extra`
/// mounted at `package::<root>` each. A fresh one per join, since WESL's router isn't `Send` or
/// `Clone`.
fn resolver(root: &Path, extra: &[Library]) -> Router {
    let mut router = Router::new();
    for library in std::iter::once(&SAYA).chain(extra) {
        let mut modules = VirtualResolver::new();
        for (name, source) in library.modules {
            modules.add_module(
                ModulePath::new(PathOrigin::Absolute, vec![(*name).to_owned()]),
                (*source).into(),
            );
        }
        router.mount_resolver(
            ModulePath::new(PathOrigin::Absolute, vec![library.root.to_owned()]),
            modules,
        );
    }
    router.mount_fallback_resolver(FileResolver::new(root));
    router
}

/// Joins `module` under `root` with `switches` into finished WGSL, with saya's library.
pub fn join(root: &Path, module: &str, switches: &[(&str, bool)]) -> Result<String, JoinError> {
    join_with(root, module, switches, &[])
}

/// [`join`], with `libraries` mounted beside saya's. A library can't take a root saya's or
/// another's has.
pub fn join_with(
    root: &Path,
    module: &str,
    switches: &[(&str, bool)],
    libraries: &[Library],
) -> Result<String, JoinError> {
    let error = |message: String| JoinError {
        shader: module.to_owned(),
        message,
    };
    let mut roots = vec![SAYA.root];
    for library in libraries {
        if roots.contains(&library.root) {
            return Err(error(format!(
                "two libraries are mounted at package::{}",
                library.root
            )));
        }
        roots.push(library.root);
    }
    let mut options = CompileOptions::default();
    // Every switch must be named by the build: an unnamed one fails rather than defaulting.
    options.features.default = Feature::Error;
    options.features.flags = switches
        .iter()
        .map(|(name, on)| ((*name).to_owned(), Feature::from(*on)))
        .collect::<HashMap<_, _>>();
    let path: ModulePath = format!("package::{module}")
        .parse()
        .map_err(|e| error(format!("bad module path: {e:?}")))?;
    // Library names come out escaped (`package_wgsl_lighting__1direct_diffuse`); entry points
    // and the shader's own declarations keep theirs.
    let mut result = wesl::compile(&path, &resolver(root, libraries), &EscapeMangler, &options)
        .map_err(|e| error(e.to_string()))?;
    result
        .syntax
        .global_declarations
        .sort_by_cached_key(|node| declaration_key(node));
    Ok(result.to_string())
}

/// Where a module-scope declaration goes in the joined text: constants and variables first, then
/// type aliases, structs, functions and assertions, each kind in the order of its text (which
/// starts with its attributes and name, and is unique).
fn declaration_key(declaration: &wesl::syntax::GlobalDeclaration) -> (u8, String) {
    use wesl::syntax::GlobalDeclaration as D;
    let rank = match declaration {
        D::Void => 0,
        D::Declaration(_) => 1,
        D::TypeAlias(_) => 2,
        D::Struct(_) => 3,
        D::Function(_) => 4,
        D::ConstAssert(_) => 5,
    };
    (rank, declaration.to_string())
}

/// Joins every shader in `builds` and writes each to `<out_dir>/<name>.wgsl`. Returns the paths
/// written, in the order given.
pub fn join_all(
    root: &Path,
    builds: &[ShaderBuild],
    out_dir: &Path,
) -> Result<Vec<PathBuf>, JoinError> {
    join_all_with(root, builds, out_dir, &[])
}

/// [`join_all`], with `libraries` mounted beside saya's.
pub fn join_all_with(
    root: &Path,
    builds: &[ShaderBuild],
    out_dir: &Path,
    libraries: &[Library],
) -> Result<Vec<PathBuf>, JoinError> {
    builds
        .iter()
        .map(|build| {
            let text = join_with(root, build.module, build.switches, libraries)?;
            let path = out_dir.join(format!("{}.wgsl", build.name));
            std::fs::write(&path, text).map_err(|e| JoinError {
                shader: build.name.to_owned(),
                message: format!("can't write {}: {e}", path.display()),
            })?;
            Ok(path)
        })
        .collect()
}

/// Every `.wesl` file under `root`, sorted, for a build script's `rerun-if-changed` lines.
pub fn sources(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|ext| ext == "wesl") {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(root, &mut found);
    found.sort();
    found
}

/// The generated `shaders.rs` for `builds` written to `written`: a constant for each shader (its
/// name in upper case) and `ALL`, every one by name in build order.
pub fn index(builds: &[ShaderBuild], written: &[PathBuf]) -> String {
    let mut text = String::from("// Generated by build.rs from shaders/. Don't edit.\n\n");
    for (build, path) in builds.iter().zip(written) {
        let _ = writeln!(
            text,
            "/// `{}`, joined from `shaders/{}.wesl`.\npub const {}: &str = include_str!({:?});",
            build.name,
            build.module.replace("::", "/"),
            build.name.to_uppercase(),
            path,
        );
    }
    text.push_str("\n/// Every shader the crate builds, by name, in build order.\n");
    text.push_str("pub const ALL: &[(&str, &str)] = &[\n");
    for build in builds {
        let _ = writeln!(
            text,
            "    ({:?}, {}),",
            build.name,
            build.name.to_uppercase()
        );
    }
    text.push_str("];\n");
    text
}

/// Joins `builds` from `<manifest_dir>/shaders` with saya's library and `libraries` into
/// `out_dir`, writes the `shaders.rs` that names them ([`index`]), and returns the files cargo
/// should rerun the build for when they change (the folder, and every `.wesl` in it).
pub fn build_into(
    manifest_dir: &Path,
    out_dir: &Path,
    builds: &[ShaderBuild],
    libraries: &[Library],
) -> Result<Vec<PathBuf>, JoinError> {
    let root = manifest_dir.join("shaders");
    let written = join_all_with(&root, builds, out_dir, libraries)?;
    let index_path = out_dir.join("shaders.rs");
    std::fs::write(&index_path, index(builds, &written)).map_err(|e| JoinError {
        shader: "shaders.rs".to_owned(),
        message: format!("can't write {}: {e}", index_path.display()),
    })?;
    let mut watched = vec![root.clone()];
    watched.extend(sources(&root));
    Ok(watched)
}

/// A crate's whole build script (graphics library plan, checkpoint 7): `fn main() {
/// saya_wgsl::join::build(SHADERS, &[]); }`. Joins `builds` from the crate's `shaders/` with
/// saya's library and `libraries` into `OUT_DIR` (see [`build_into`]), tells cargo to rerun it
/// when a shader or the script changes, and stops the build with WESL's message when a shader
/// doesn't join.
pub fn build(builds: &[ShaderBuild], libraries: &[Library]) {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets it"));
    let watched =
        build_into(&manifest, &out, builds, libraries).unwrap_or_else(|error| panic!("{error}"));
    println!("cargo:rerun-if-changed=build.rs");
    for path in watched {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch shader root with the given files, removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str, files: &[(&str, &str)]) -> Self {
            let dir = std::env::temp_dir().join(format!("saya-wgsl-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            for (path, text) in files {
                let file = dir.join(path);
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, text).unwrap();
            }
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const MAIN: &str = "import package::wgsl::lighting::brdf_lambert;\n\
        @fragment fn fs() -> @location(0) vec4f {\n\
          var c = brdf_lambert(vec3f(1.0));\n\
          @if(dim) { c = c * 0.5; }\n\
          return vec4f(c, 1.0);\n\
        }\n";

    #[test]
    fn imports_the_library_and_applies_switches() {
        let root = Scratch::new("switches", &[("main.wesl", MAIN)]);
        let bright = join(&root.0, "main", &[("dim", false)]).unwrap();
        let dim = join(&root.0, "main", &[("dim", true)]).unwrap();
        assert!(
            bright.contains("RECIPROCAL_PI"),
            "the library came along:\n{bright}"
        );
        assert!(!bright.contains("@if") && !dim.contains("@if"));
        assert!(!bright.contains("0.5") && dim.contains("c * 0.5"));
        // What the entry point never reaches is stripped.
        assert!(!bright.contains("hemisphere_diffuse"));
    }

    #[test]
    fn every_library_function_joins_validates_and_translates_to_metal() {
        // One fragment shader calling everything the library offers, so a library change that
        // breaks naga or Metal fails here, before any renderer joins it.
        let main = "import package::wgsl::lighting::{direct_standard, direct_clearcoat, \
                under_clearcoat, hemisphere_diffuse, vogel_disk};\n\
            import package::wgsl::noise::{mx_fractal_noise, mx_perlin_noise, mx_perlin_noise_2d};\n\
            import package::wgsl::tonemap::agx;\n\
            @fragment fn fs(@builtin(position) at: vec4f) -> @location(0) vec4f {\n\
              let n = normalize(at.xyz + vec3f(1.0));\n\
              let l = vec3f(0.577);\n\
              let v = vec3f(0.0, 0.0, 1.0);\n\
              let base = direct_standard(vec3f(0.5), 0.4, n, l, v, vec3f(4.8))\n\
                + hemisphere_diffuse(vec3f(0.5), n, vec3f(0.0, 1.0, 0.0), vec3f(0.1), vec3f(0.05));\n\
              let coat = direct_clearcoat(n, l, v, vec3f(4.8), 0.3);\n\
              let lit = under_clearcoat(base, coat, 0.55, n, v);\n\
              let noise = mx_fractal_noise(n * 4.5, 5, 2.0, 0.55) + mx_perlin_noise(n)\n\
                + mx_perlin_noise_2d(n.xy * 3.0);\n\
              let offset = vogel_disk(3u, 8u, noise);\n\
              return vec4f(agx(lit + vec3f(offset, 0.0), 1.0), 1.0);\n\
            }\n";
        let scratch = Scratch::new("library", &[("main.wesl", main)]);
        let wgsl = join(&scratch.0, "main", &[]).expect("joins");
        let checked = crate::check::validate("library", &wgsl).unwrap_or_else(|e| panic!("{e}"));
        crate::check::to_metal("library", &checked).unwrap_or_else(|e| panic!("{e}"));
    }

    #[test]
    fn an_unnamed_switch_is_an_error() {
        let root = Scratch::new("unnamed", &[("main.wesl", MAIN)]);
        let error = join(&root.0, "main", &[]).unwrap_err();
        assert_eq!(error.shader, "main");
    }

    #[test]
    fn the_same_input_joins_to_the_same_text() {
        let root = Scratch::new("stable", &[("main.wesl", MAIN)]);
        let a = join(&root.0, "main", &[("dim", true)]).unwrap();
        let b = join(&root.0, "main", &[("dim", true)]).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn a_missing_import_names_the_shader() {
        // Used by the entry point: an import nothing reaches is stripped, not resolved.
        let main = "import package::nowhere::f;\n\
            @fragment fn fs() -> @location(0) vec4f { return vec4f(f()); }\n";
        let root = Scratch::new("missing", &[("main.wesl", main)]);
        let error = join(&root.0, "main", &[]).unwrap_err();
        assert!(error.to_string().contains("`main`"), "{error}");
    }
}
