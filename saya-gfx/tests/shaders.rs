//! saya-gfx's own shaders, checked with no GPU (graphics library plan, checkpoint 2): each one
//! validates with naga and translates to Metal's language, as wgpu does on a Mac or an iPhone.

use saya_gfx::shaders;
use saya_wgsl::check::{to_metal, validate};

#[test]
fn every_shader_validates_and_translates_to_metal() {
    for (name, source) in [
        ("mip", shaders::MIP),
        ("irradiance", shaders::IRRADIANCE),
        ("depth_resolve", shaders::DEPTH_RESOLVE),
        ("overlay", shaders::OVERLAY),
        ("lines", shaders::LINES),
    ] {
        let checked = validate(name, source).unwrap_or_else(|e| panic!("{e}"));
        to_metal(name, &checked).unwrap_or_else(|e| panic!("{e}"));
    }
}
