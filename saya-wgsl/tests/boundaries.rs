//! Keeps saya-wgsl generic (wgpu renderer plan, W20).
//!
//! Its libraries and checks are meant for any wgpu project, so it must never learn about
//! Rubirium: no dependency on the core, the content, the renderer or any other `rubi-` crate,
//! and nothing beyond the two compilers it wraps.

use std::collections::BTreeSet;

/// Allowed normal dependencies, with the reason each is safe.
const ALLOWED: &[(&str, &str)] = &[
    (
        "wesl",
        "joins shaders at build time; never reaches a shipped module",
    ),
    (
        "naga",
        "checks shaders in tests; never reaches a shipped module",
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
        "saya-wgsl may only depend on {allowed:?}, but also declares {unexpected:?}. \
         It is generic (plan W20): see tests/boundaries.rs."
    );
}
