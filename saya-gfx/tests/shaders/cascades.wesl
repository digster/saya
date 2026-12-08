// The cascades GPU test's probe pass (tests/cascades.rs; the additions plan, checkpoint 7): pixel x
// of a one-row drawing is how lit probe x is through the cascades, by saya-wgsl's
// `cascaded_lit`, its filter's turn held at 0 so two drawings can be compared texel for texel.

import package::wgsl::shadows::{Cascades, cascaded_lit};

@group(0) @binding(0) var<uniform> cascades: Cascades;
/// xyz: a point on the ground; w: how far along the camera's look it is.
@group(0) @binding(1) var<uniform> probes: array<vec4f, 128>;
@group(0) @binding(2) var maps: texture_depth_2d_array;
@group(0) @binding(3) var compare: sampler_comparison;

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let probe = probes[u32(at.x)];
    let lit = cascaded_lit(maps, compare, cascades, 0u, probe.xyz, vec3f(0.0, 1.0, 0.0), probe.w, 0.0);
    return vec4f(lit, lit, lit, 1.0);
}
