// Depth of field while a piece is inspected (wgpu renderer plan, checkpoint 10): three r186's
// `DepthOfFieldNode`, as the lab runs it (with its near blur trimmed to half size, one channel).
// Each pixel's circle of confusion, from how far it lies off the focus plane, split into the near
// field (in front) and the far (behind); the near field's softened so a blurred foreground's edge
// doesn't alias; each field blurred at half size, its taps spread on a disc (Vogel's spiral) as
// wide as its circle, then a max over a smaller disc, so bright spots grow round; and the two
// fields laid over the sharp frame by how out of focus each is.
//
// The circles come from the scene's depth through the projection's inverse: the distance in
// front of the camera (planar, as three's `viewZ`), against a focus that's the camera's straight
// distance to the inspected face's centre (the two agree at the middle of the screen).

import package::screen::fullscreen;

struct Dof {
    /// View to clip, inverted: the frame's (jittered, as the scene was drawn; the depth it gives
    /// doesn't depend on the jitter).
    inverse_projection: mat4x4f,
    /// x: the focus distance (view units); y: the focus range (how far off the plane a circle
    /// reaches its widest); z: the bokeh scale (three's 3 × the inspect amount); w: unused.
    params: vec4f,
    /// xy: the frame's size in pixels; zw: the half-size targets'.
    size: vec4f,
    /// The near field's Gaussian (three's `gaussianBlur(…, 1, 2)`): weights 0 to 6, normalised.
    gauss: array<vec4f, 2>,
    /// The two discs (three's `_generateKernels`), two points to a vector.
    points64: array<vec4f, 32>,
    points16: array<vec4f, 8>,
}

@group(0) @binding(0) var<uniform> dof: Dof;
@group(0) @binding(1) var depth: texture_depth_2d;
/// The image a pass blurs: the frame (TRAA's), or for the max pass the 64-tap blur.
@group(0) @binding(2) var source: texture_2d<f32>;
/// The circles: near in r, far in g (full size), or the near field's softened (half size).
@group(0) @binding(3) var coc: texture_2d<f32>;
@group(0) @binding(4) var near: texture_2d<f32>;
@group(0) @binding(5) var far: texture_2d<f32>;
@group(0) @binding(6) var linear: sampler;

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    return fullscreen(index);
}

/// The circles of confusion: how far each pixel lies off the focus plane, as a share of the focus
/// range, in r if it's in front of the plane and in g if behind. The sky's depth is the far
/// plane's: behind, wholly out of focus.
@fragment
fn fs_coc(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    let uv = frag.xy / dof.size.xy;
    let d = textureLoad(depth, vec2i(frag.xy), 0);
    let clip = vec4f(uv.x * 2.0 - 1.0, (1.0 - uv.y) * 2.0 - 1.0, d, 1.0);
    let view = dof.inverse_projection * clip;
    let ahead = -view.z / view.w;
    let off = ahead - dof.params.x;
    let circle = smoothstep(0.0, dof.params.y, abs(off));
    return vec4f(step(off, 0.0) * circle, step(0.0, off) * circle, 0.0, 0.0);
}

fn gauss_weight(i: u32) -> f32 {
    return dof.gauss[i / 4u][i % 4u];
}

/// The near field's circles blurred one way, at half size. three's blur steps half a texel of its
/// own (half-size) target, so a step is about one full-size pixel.
fn soften(frag: vec2f, direction: vec2f) -> vec4f {
    let uv = frag / dof.size.zw;
    let step = direction * 0.5 / dof.size.zw;
    var sum = textureSampleLevel(coc, linear, uv, 0.0).r * gauss_weight(0u);
    for (var i = 1u; i < 7u; i++) {
        let offset = step * f32(i);
        sum += (textureSampleLevel(coc, linear, uv + offset, 0.0).r
            + textureSampleLevel(coc, linear, uv - offset, 0.0).r) * gauss_weight(i);
    }
    return vec4f(sum, 0.0, 0.0, 1.0);
}

@fragment
fn fs_soften_across(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    return soften(frag.xy, vec2f(1.0, 0.0));
}

@fragment
fn fs_soften_down(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    return soften(frag.xy, vec2f(0.0, 1.0));
}

fn point64(k: u32) -> vec2f {
    let pair = dof.points64[k / 2u];
    return select(pair.xy, pair.zw, k % 2u == 1u);
}

fn point16(k: u32) -> vec2f {
    let pair = dof.points16[k / 2u];
    return select(pair.xy, pair.zw, k % 2u == 1u);
}

/// 64 taps of the frame on a disc as wide as the circle (in full-size pixels times the bokeh
/// scale), at half size; the circle kept in alpha.
fn blur64(frag: vec2f, circle: f32) -> vec4f {
    let uv = frag / dof.size.zw;
    let step = dof.params.z * circle / dof.size.xy;
    var sum = vec3f(0.0);
    for (var k = 0u; k < 64u; k++) {
        sum += textureSampleLevel(source, linear, uv + step * point64(k), 0.0).rgb;
    }
    return vec4f(sum / 64.0, circle);
}

@fragment
fn fs_blur64_near(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    let circle = textureSampleLevel(coc, linear, frag.xy / dof.size.zw, 0.0).r;
    return blur64(frag.xy, circle);
}

@fragment
fn fs_blur64_far(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    let circle = textureSampleLevel(coc, linear, frag.xy / dof.size.zw, 0.0).g;
    return blur64(frag.xy, circle);
}

/// The brightest of 16 taps of the 64-tap blur on a disc as wide: bright spots grow into discs.
@fragment
fn fs_blur16(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    let uv = frag.xy / dof.size.zw;
    let centre = textureSampleLevel(source, linear, uv, 0.0);
    let step = dof.params.z * centre.a / dof.size.xy;
    var brightest = centre.rgb;
    for (var k = 0u; k < 16u; k++) {
        brightest = max(brightest, textureSampleLevel(source, linear, uv + step * point16(k), 0.0).rgb);
    }
    return vec4f(brightest, centre.a);
}

/// The far field, then the near, over the sharp frame, each by how out of focus it is (wholly
/// from half its widest circle on). The bokeh scale doesn't enter here, as in three's: even at
/// none the out-of-focus fields are the half-size copies.
@fragment
fn fs_composite(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    let uv = frag.xy / dof.size.xy;
    let sharp = textureSampleLevel(source, linear, uv, 0.0);
    let n = textureSampleLevel(near, linear, uv, 0.0);
    let f = textureSampleLevel(far, linear, uv, 0.0);
    var rgb = mix(sharp.rgb, f.rgb, min(f.a, 0.5) * 2.0);
    rgb = mix(rgb, n.rgb, min(n.a, 0.5) * 2.0);
    return vec4f(rgb, 1.0);
}
