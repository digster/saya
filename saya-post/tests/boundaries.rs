//! Keeps saya-post generic (wgpu renderer plan, W20): the passes take textures and numbers, so
//! another wgpu project could take them. No `rubi-` crate, and nothing beyond wgpu and bytemuck.

use std::collections::BTreeSet;

/// Allowed normal dependencies, with the reason each is safe.
const ALLOWED: &[(&str, &str)] = &[
    ("wgpu", "the GPU, on every platform"),
    (
        "bytemuck",
        "casts the passes' uniform structs to bytes, without unsafe code",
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
        "saya-post may only depend on {allowed:?}, but also declares {unexpected:?}. \
         It is generic (plan W20): see tests/boundaries.rs."
    );
}
