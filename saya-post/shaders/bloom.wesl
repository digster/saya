// Bloom round what glows (wgpu renderer plan, checkpoint 10): three r186's `BloomNode`, as the
// lab runs it. The bright pass keeps what glows above a threshold (the scene's light, darkened by
// the occlusion, times its glow mask: the scene's alpha); five mips each blur it across and then
// down with a Gaussian of its own width; the composite adds them up at the bright pass's size.

import package::screen::{fullscreen, luminance};

struct Bright {
    /// x: the threshold (luminance); y: how wide its soft edge is; zw: this target's size.
    params: vec4f,
}

/// One blur: across or down, at one mip. `taps` are three's kernel with adjacent weights merged
/// for bilinear fetches (x: the offset in texels, y: the weight), not normalised, as three's.
struct Blur {
    /// xy: a texel's step along the blur (the direction over this target's size).
    step: vec4f,
    /// xy: a texel of this target; z: the centre's weight; w: the taps.
    texel: vec4f,
    taps: array<vec4f, 11>,
}

/// The composite: x the strength; each mip's weight in `weights` (radius-mixed, as three's
/// `lerpBloomFactor`); zw of `size` the target's size.
struct Composite {
    size: vec4f,
    weights: array<vec4f, 2>,
}

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var occlusion: texture_2d<f32>;
@group(0) @binding(3) var<uniform> bright: Bright;

@group(0) @binding(4) var<uniform> blur: Blur;

@group(0) @binding(5) var mip0: texture_2d<f32>;
@group(0) @binding(6) var mip1: texture_2d<f32>;
@group(0) @binding(7) var mip2: texture_2d<f32>;
@group(0) @binding(8) var mip3: texture_2d<f32>;
@group(0) @binding(9) var mip4: texture_2d<f32>;
@group(0) @binding(10) var<uniform> composite: Composite;

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    return fullscreen(index);
}

/// The bright pass (three's high pass): what glows, where it's bright enough.
@fragment
fn fs_bright(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    let uv = frag.xy / bright.params.zw;
    let scene = textureSampleLevel(source, linear, uv, 0.0);
    let ao = textureSampleLevel(occlusion, linear, uv, 0.0).r;
    let glowing = scene.rgb * ao * clamp(scene.a, 0.0, 1.0);
    let keep = smoothstep(bright.params.x, bright.params.x + bright.params.y, luminance(glowing));
    return vec4f(glowing * keep, keep);
}

/// A Gaussian across or down one mip, reading the mip above (or the bright pass) bilinearly.
@fragment
fn fs_blur(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    let step = blur.step.xy;
    // Texel centres of this target, whatever the source's size: a larger source is read as a
    // 2×2 box, as three's does.
    let uv = frag.xy * blur.texel.xy;
    var sum = textureSampleLevel(source, linear, uv, 0.0).rgb * blur.texel.z;
    let taps = u32(blur.texel.w);
    for (var k = 0u; k < taps; k++) {
        let tap = blur.taps[k];
        let offset = step * tap.x;
        sum += (textureSampleLevel(source, linear, uv + offset, 0.0).rgb
            + textureSampleLevel(source, linear, uv - offset, 0.0).rgb) * tap.y;
    }
    return vec4f(sum, 1.0);
}

/// The mips added up, each at its weight, times the strength.
@fragment
fn fs_composite(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    let uv = frag.xy / composite.size.zw;
    let w = composite.weights;
    let sum = textureSampleLevel(mip0, linear, uv, 0.0).rgb * w[0].x
        + textureSampleLevel(mip1, linear, uv, 0.0).rgb * w[0].y
        + textureSampleLevel(mip2, linear, uv, 0.0).rgb * w[0].z
        + textureSampleLevel(mip3, linear, uv, 0.0).rgb * w[0].w
        + textureSampleLevel(mip4, linear, uv, 0.0).rgb * w[1].x;
    return vec4f(sum * composite.size.x, 1.0);
}
