//! Keeps saya-view generic (wgpu renderer plan, W20).
//!
//! The camera and the gestures are meant for any 3D app, a phone's included, so the crate must
//! never learn about Rubirium (no `rubi-` crate) and never touch a GPU: glam's maths is all it
//! needs.

use std::collections::BTreeSet;

/// Allowed normal dependencies, with the reason each is safe.
const ALLOWED: &[(&str, &str)] = &[("glam", "vectors and matrices, the renderer's own maths")];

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
        "saya-view may only depend on {allowed:?}, but also declares {unexpected:?}. \
         It is generic (plan W20): see tests/boundaries.rs."
    );
}
