//! Shared WGSL libraries and the tools round them (wgpu renderer plan, W4, W5, W20): saya's
//! shaders (docs/plan/graphics-library-plan.html).
//!
//! Generic: nothing here knows about Rubirium's cube, its worlds or its simulation, and the
//! boundary test (`tests/boundaries.rs`) keeps it that way, so another project could take it.
//!
//! - [`LIBRARY`]: the shaders every renderer built on this shares: lighting (Lambert, GGX, a
//!   clearcoat, soft shadows' sample pattern), point lights, shadows from directional lights'
//!   maps (soft PCF), a sky's light (spherical harmonics and a mip chain), cube map faces, far
//!   cards' hemi-octahedral map, MaterialX's Perlin noise and AgX tone mapping. A renderer's shaders import
//!   them from `package::wgsl::<module>`, and one library module imports another as `super::`.
//! - [`join`]: joins a renderer's WESL shaders with the library, and any library a project adds
//!   ([`join::Library`]), into finished WGSL, once per set of switches. A crate's build script is
//!   one call, [`join::build`], so the GPU (and the browser) only ever sees plain WGSL.
//! - [`check`]: validates finished WGSL with naga, translates it to Metal's shading language,
//!   reads struct layouts and fingerprints text, for tests. No GPU is needed.
//!
//! This crate is a build-dependency and a dev-dependency only, never a normal one: WESL and naga
//! never reach the browser's module or a native library through it.

pub mod check;
pub mod join;

/// Where the library is mounted for imports: `import package::wgsl::lighting::direct_diffuse;`.
pub const LIBRARY_ROOT: &str = "wgsl";

/// The shared library, as (module name, WESL source). Embedded with `include_str!`, so a change
/// to a file rebuilds this crate, and with it reruns the build script of every crate that joins
/// shaders with it.
pub const LIBRARY: &[(&str, &str)] = &[
    ("cube", include_str!("../shaders/cube.wesl")),
    ("far_cards", include_str!("../shaders/far_cards.wesl")),
    ("lighting", include_str!("../shaders/lighting.wesl")),
    ("lights", include_str!("../shaders/lights.wesl")),
    ("noise", include_str!("../shaders/noise.wesl")),
    ("shadows", include_str!("../shaders/shadows.wesl")),
    ("sky_light", include_str!("../shaders/sky_light.wesl")),
    ("tonemap", include_str!("../shaders/tonemap.wesl")),
];
