//! Keeps saya-run generic (graphics library plan): the loop and its runners serve any project, so
//! the crate never learns about Rubirium (no `rubi-` crate), and each dependency is here with the
//! reason it's safe.

use std::collections::BTreeSet;

/// Allowed dependencies of every kind (normal, target-specific and optional), with the reason
/// each is safe. A runner's own (winit, wasm-bindgen) is optional, behind its feature.
const ALLOWED: &[(&str, &str)] = &[
    (
        "wgpu",
        "the device and the surface an app draws to; the app chooses the backends",
    ),
    ("saya-gfx", "saya's own: a capture's pixels"),
    (
        "saya-view",
        "saya's own: the pointer's kind and the wheel's mode, as the camera reads them",
    ),
    ("tracing", "the log, as every saya crate writes it"),
    (
        "pollster",
        "natively, waiting for a start and a read-back on the calling thread",
    ),
    (
        "tracing-subscriber",
        "the window's and the C interface's log, to stderr",
    ),
    ("winit", "the window's runner (feature `window`) only"),
    (
        "gilrs",
        "the window's gamepads (feature `pads`) only: libudev on Linux, so asked for, never given",
    ),
    (
        "png",
        "the window's --capture and --compare (feature `window`) only",
    ),
    (
        "stacker",
        "the C interface's runner (feature `c`) only: a start's large stack, on the shell's \
         own thread",
    ),
    ("wasm-bindgen", "the page's runner (feature `web`) only"),
    (
        "wasm-bindgen-futures",
        "the page's runner: an async start and a capture's promise",
    ),
    ("js-sys", "the page's runner: a capture's bytes"),
    ("web-sys", "the page's runner: the canvas"),
];

/// Every dependency the manifest declares, in `[dependencies]` and each
/// `[target.'cfg(…)'.dependencies]`.
fn declared(manifest: &toml::Table) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = manifest
        .get("dependencies")
        .and_then(toml::Value::as_table)
        .map(|deps| deps.keys().cloned().collect())
        .unwrap_or_default();
    if let Some(targets) = manifest.get("target").and_then(toml::Value::as_table) {
        for target in targets.values() {
            if let Some(deps) = target.get("dependencies").and_then(toml::Value::as_table) {
                names.extend(deps.keys().cloned());
            }
        }
    }
    names
}

#[test]
fn dependencies_stay_on_the_allowlist() {
    let manifest: toml::Table = include_str!("../Cargo.toml")
        .parse()
        .expect("Cargo.toml parses");
    let allowed: BTreeSet<&str> = ALLOWED.iter().map(|(name, _)| *name).collect();
    let unexpected: Vec<String> = declared(&manifest)
        .into_iter()
        .filter(|name| !allowed.contains(name.as_str()))
        .collect();
    assert!(
        unexpected.is_empty(),
        "saya-run may only depend on {allowed:?}, but also declares {unexpected:?}: see \
         tests/boundaries.rs."
    );
    assert!(
        declared(&manifest)
            .iter()
            .all(|name| !name.starts_with("rubi-")),
        "saya-run is generic and names no Rubirium crate"
    );
}

#[test]
fn each_runners_dependencies_are_optional() {
    let manifest: toml::Table = include_str!("../Cargo.toml")
        .parse()
        .expect("Cargo.toml parses");
    let deps = manifest["dependencies"].as_table().expect("[dependencies]");
    for name in [
        "winit",
        "gilrs",
        "png",
        "wasm-bindgen",
        "wasm-bindgen-futures",
        "js-sys",
        "web-sys",
        "tracing-subscriber",
        "stacker",
    ] {
        let optional = deps
            .get(name)
            .and_then(|dep| dep.get("optional"))
            .and_then(toml::Value::as_bool);
        assert_eq!(
            optional,
            Some(true),
            "{name} belongs to one runner and is optional, so an app without it never builds it"
        );
    }
}
