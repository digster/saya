//! Keeps saya-gfx generic (wgpu renderer plan, W20).
//!
//! Its plumbing is meant for any wgpu project, so it must never learn about
//! Rubirium: no dependency on the core, the content, the renderer or any other `rubi-` crate,
//! and nothing beyond wgpu and what it needs to feed it.

use std::collections::BTreeSet;

/// Allowed normal dependencies, with the reason each is safe.
const ALLOWED: &[(&str, &str)] = &[
    ("wgpu", "the GPU, on every platform"),
    (
        "fontdue",
        "a font's glyphs made as coverage for `text` (optional), no tie to wgpu (A8)",
    ),
    (
        "bytemuck",
        "casts vertex and uniform structs to bytes for upload, without unsafe code",
    ),
    (
        "glam",
        "vectors and matrices (a light's view), as saya-view uses; no GPU or platform of its own",
    ),
    (
        "tracing",
        "logging facade; each host installs its own subscriber",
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
        "saya-gfx may only depend on {allowed:?}, but also declares {unexpected:?}. \
         It is generic (plan W20): see tests/boundaries.rs."
    );
}
