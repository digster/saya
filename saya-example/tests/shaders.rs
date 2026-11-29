//! The example's shaders, checked with no GPU (graphics library plan, checkpoint 1), with saya's
//! shader suite (checkpoint 7): each validates with naga and translates to Metal's language, as
//! wgpu does on a Mac or an iPhone; the device is asked for the inter-stage variables they use;
//! and the frame's block has the same layout in Rust and WGSL.

use std::sync::LazyLock;

use saya_example::{FrameBlock, gpu_request, shaders};
use saya_wgsl::assert_same_layout;
use saya_wgsl::check::ShaderSuite;

/// Every shader the example builds a pipeline from: its own, saya-gfx's (the sky light's mip
/// chain and its irradiance) and saya-post's.
static SUITE: LazyLock<ShaderSuite> = LazyLock::new(|| {
    let theirs = [
        ("gfx:mip", saya_gfx::shaders::MIP),
        ("gfx:irradiance", saya_gfx::shaders::IRRADIANCE),
        ("post:output", saya_post::shaders::OUTPUT),
        ("post:gtao", saya_post::shaders::GTAO),
        ("post:bloom", saya_post::shaders::BLOOM),
        ("post:beauty", saya_post::shaders::BEAUTY),
        ("post:traa", saya_post::shaders::TRAA),
        ("post:dof", saya_post::shaders::DOF),
    ];
    let all: Vec<(&str, &str)> = shaders::ALL.iter().chain(theirs.iter()).copied().collect();
    ShaderSuite::check(&all)
});

#[test]
fn every_shader_validates_and_translates_to_metal() {
    // The suite checks each as it's made, and names every one that fails.
    for name in ["scene", "shadow", "sky", "card_bake", "card", "motes"] {
        assert!(SUITE.names().contains(&name), "{name}");
    }
}

/// The iOS simulator's Metal passes 15 values between shader stages, where WebGPU's default is
/// 16, and a device can't be had from an adapter offering less than is asked: the example asked
/// for 16 and couldn't start there (`pnpm check:ios`, 28 November). The suite holds it to that.
#[test]
fn the_device_is_asked_for_the_inter_stage_variables_the_shaders_use() {
    SUITE.assert_inter_stage(
        gpu_request().limits.max_inter_stage_shader_variables,
        "saya_example::INTER_STAGE_VARIABLES",
    );
}

#[test]
fn the_frame_block_has_the_same_layout_in_rust_and_wgsl() {
    assert_same_layout!(
        SUITE.get("scene"),
        "Frame",
        FrameBlock {
            view_proj,
            inverse_view_proj,
            shadow_view_proj,
            eye,
            sun,
            sun_color,
            sun_disc,
            sky,
            shadow,
        }
    );
}
