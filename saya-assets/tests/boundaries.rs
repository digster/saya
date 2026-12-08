//! Keeps saya-assets generic (graphics library plan, checkpoint 5).
//!
//! Reading a model is any project's need, natively and in a page, so the crate must never learn
//! about Rubirium (no `rubi-` crate) and never touch a GPU: serde_json for the GLB's JSON, and
//! a PNG and a JPEG decoder for pictures where a project asks for them, are all it needs.

use std::collections::BTreeSet;

/// Allowed normal dependencies, with the reason each is safe.
const ALLOWED: &[(&str, &str)] = &[
    ("serde_json", "the GLB's JSON chunk"),
    (
        "png",
        "PNG decoded to pixels, behind `images` (the additions plan, A6)",
    ),
    (
        "zune-jpeg",
        "JPEG decoded to pixels, behind `images` (the additions plan, A6)",
    ),
    (
        "gltf",
        "whole glTF files read, behind `scenes` (the additions plan, A5)",
    ),
];

#[test]
fn generic_dependencies_stay_on_the_allowlist() {
    let manifest: toml::Table = include_str!("../Cargo.toml")
        .parse()
        .expect("Cargo.toml parses");
    let allowed: BTreeSet<&str> = ALLOWED.iter().map(|(name, _)| *name).collect();
    let declared: BTreeSet<String> = manifest
        .get("dependencies")
        .and_then(toml::Value::as_table)
        .map(|deps| deps.keys().cloned().collect())
        .unwrap_or_default();
    let unexpected: Vec<&String> = declared
        .iter()
        .filter(|name| !allowed.contains(name.as_str()))
        .collect();
    assert!(
        unexpected.is_empty(),
        "saya-assets may only depend on {allowed:?}, but also declares {unexpected:?}. \
         It is generic (graphics library plan): see tests/boundaries.rs."
    );
}
