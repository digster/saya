//! Joins saya-gfx's own WESL shaders (the mip blit and the sky light's sum) with saya-wgsl's
//! library into finished WGSL (graphics library plan, checkpoint 2), as every crate that draws
//! with shaders does: the GPU, and the browser, only ever see plain WGSL.

use saya_wgsl::join::ShaderBuild;

/// Every shader saya-gfx draws with. The name becomes a constant in `shaders::` (upper case).
const SHADERS: &[ShaderBuild] = &[
    // A mip level from the one above (`mips::Mips`).
    ShaderBuild {
        name: "mip",
        module: "mip",
        switches: &[],
    },
    // A sky's irradiance as nine numbers (`sky_light::SkyLight`).
    ShaderBuild {
        name: "irradiance",
        module: "irradiance",
        switches: &[],
    },
];

/// The whole build: saya's one call (graphics library plan, checkpoint 7). It joins every shader
/// above from `shaders/` with saya's library into `OUT_DIR`, writes the `shaders.rs` that names
/// them, and stops the build with WESL's message if one doesn't join.
fn main() {
    saya_wgsl::join::build(SHADERS, &[]);
}
