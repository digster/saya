//! Joins the example's WESL shaders with saya-wgsl's library into finished WGSL, as every saya
//! project's build script does (graphics library plan, checkpoint 1): the GPU, and the browser,
//! only ever see plain WGSL, and a shader that doesn't join stops the build with WESL's message.

use saya_wgsl::join::ShaderBuild;

/// Every shader the example draws with. The name becomes a constant in `shaders::` (upper case).
const SHADERS: &[ShaderBuild] = &[
    // The box and the floor, lit by the sun and the sky, and the sky behind, into the HDR light.
    ShaderBuild {
        name: "scene",
        module: "scene",
        switches: &[],
    },
    // The sky's cube map, painted once at start.
    ShaderBuild {
        name: "sky",
        module: "sky",
        switches: &[],
    },
    // The same shapes into the light's shadow map: depth only.
    ShaderBuild {
        name: "shadow",
        module: "shadow",
        switches: &[],
    },
    // The far cards: the boulder baked into saya-gfx's atlas of views, and its cards drawn.
    ShaderBuild {
        name: "card_bake",
        module: "card_bake",
        switches: &[],
    },
    ShaderBuild {
        name: "card",
        module: "card",
        switches: &[],
    },
    // The motes: saya-gfx's sprites, soft and glowing.
    ShaderBuild {
        name: "motes",
        module: "motes",
        switches: &[],
    },
];

/// The whole build: saya's one call (graphics library plan, checkpoint 7). It joins every shader
/// above from `shaders/` with saya's library into `OUT_DIR`, writes the `shaders.rs` that names
/// them, and stops the build with WESL's message if one doesn't join.
fn main() {
    saya_wgsl::join::build(SHADERS, &[]);
}
