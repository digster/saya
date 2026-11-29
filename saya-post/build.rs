//! Joins the passes' WESL shaders with saya-wgsl's library into finished WGSL, as rubi-render's
//! build script does for its own (wgpu renderer plan, W4).

use saya_wgsl::join::ShaderBuild;

/// Every pass's shader.
const SHADERS: &[ShaderBuild] = &[
    ShaderBuild {
        name: "output",
        module: "output",
        switches: &[("grade", false)],
    },
    // The output pass with the tier's colour grade (checkpoint 13).
    ShaderBuild {
        name: "output_graded",
        module: "output",
        switches: &[("grade", true)],
    },
    ShaderBuild {
        name: "gtao",
        module: "gtao",
        switches: &[],
    },
    ShaderBuild {
        name: "bloom",
        module: "bloom",
        switches: &[],
    },
    ShaderBuild {
        name: "beauty",
        module: "beauty",
        switches: &[],
    },
    ShaderBuild {
        name: "traa",
        module: "traa",
        switches: &[],
    },
    ShaderBuild {
        name: "dof",
        module: "dof",
        switches: &[],
    },
];

/// The whole build: saya's one call (graphics library plan, checkpoint 7). It joins every shader
/// above from `shaders/` with saya's library into `OUT_DIR`, writes the `shaders.rs` that names
/// them, and stops the build with WESL's message if one doesn't join.
fn main() {
    saya_wgsl::join::build(SHADERS, &[]);
}
