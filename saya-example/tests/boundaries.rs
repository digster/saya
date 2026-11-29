//! Keeps the example on saya alone (graphics library plan, checkpoint 1): it's what a new
//! project starts from, so it may depend on saya's crates and a short list of others, and on
//! nothing of Rubirium's (`rubi-`), in any table of its manifest, for any target.

use std::collections::BTreeSet;

/// What the example may depend on besides saya's own crates, with the reason each is there.
const ALLOWED: &[(&str, &str)] = &[
    ("wgpu", "the GPU, on every platform"),
    (
        "bytemuck",
        "the frame's block and the vertices as bytes, without unsafe code",
    ),
    ("glam", "vectors and matrices, as saya-view's camera speaks"),
    (
        "tracing",
        "logging facade; each runner installs its own subscriber",
    ),
    ("pollster", "blocking on the GPU's futures in the tests"),
    (
        "wasm-bindgen",
        "the example's own few bindings beside the page runner's",
    ),
    ("toml", "this test, reading the manifest"),
];

/// Every dependency the manifest names, in every table, for every target.
fn declared(manifest: &toml::Table) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let tables = ["dependencies", "build-dependencies", "dev-dependencies"];
    let mut read = |table: &toml::Table| {
        for name in tables {
            if let Some(deps) = table.get(name).and_then(toml::Value::as_table) {
                names.extend(deps.keys().cloned());
            }
        }
    };
    read(manifest);
    if let Some(targets) = manifest.get("target").and_then(toml::Value::as_table) {
        for target in targets.values().filter_map(toml::Value::as_table) {
            read(target);
        }
    }
    names
}

#[test]
fn the_example_depends_on_saya_and_its_allowlist_alone() {
    let manifest: toml::Table = include_str!("../Cargo.toml")
        .parse()
        .expect("Cargo.toml parses");
    let allowed: BTreeSet<&str> = ALLOWED.iter().map(|(name, _)| *name).collect();
    let names = declared(&manifest);
    let rubirium: Vec<&String> = names.iter().filter(|n| n.starts_with("rubi-")).collect();
    assert!(
        rubirium.is_empty(),
        "saya's example may not depend on Rubirium's crates, but names {rubirium:?}"
    );
    let unexpected: Vec<&String> = names
        .iter()
        .filter(|n| !n.starts_with("saya-") && !allowed.contains(n.as_str()))
        .collect();
    assert!(
        unexpected.is_empty(),
        "saya's example may only depend on saya's crates and {allowed:?}, but also names \
         {unexpected:?}. It's the template a new project starts from: see tests/boundaries.rs."
    );
    assert!(
        names.contains("saya-gfx"),
        "the example is built on saya-gfx"
    );
}
