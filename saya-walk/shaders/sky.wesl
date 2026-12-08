// The walk's sky, the example's, painted into a cube map once at start: a gradient from the zenith to the
// horizon and down to the ground, with a soft glow round the sun. saya-gfx's `SkyLight` then
// makes its mip chain and sums its light, which lights the scene, and the backdrop draws it
// behind everything (shaders/scene.wesl). The sun's disc isn't painted here: its light is the
// directional light, and the backdrop draws the disc itself, crisp.
//
// Each face is one draw of one triangle, the face's number as the instance's, so all six can be
// recorded in one encoder (a uniform written per face would only keep the last).

import package::wgsl::cube::face_direction;

struct Paint {
    /// xyz: the unit vector toward the sun; w: a face's side in texels.
    sun: vec4f,
    /// rgb: the sky's colour straight up, at the horizon, and of the ground below.
    zenith: vec4f,
    horizon: vec4f,
    ground: vec4f,
}

@group(0) @binding(0) var<uniform> paint: Paint;

struct PaintOut {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) face: u32,
}

@vertex
fn paint_vs(@builtin(vertex_index) index: u32, @builtin(instance_index) face: u32) -> PaintOut {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: PaintOut;
    out.clip = vec4f(corner * 2.0 - 1.0, 0.0, 1.0);
    out.face = face;
    return out;
}

/// The sky's light seen looking along `dir` (unit), without the sun's disc.
fn sky_radiance(dir: vec3f) -> vec3f {
    let up = dir.y;
    var color: vec3f;
    if (up >= 0.0) {
        color = mix(paint.horizon.rgb, paint.zenith.rgb, pow(up, 0.5));
    } else {
        color = mix(paint.horizon.rgb * 0.5, paint.ground.rgb, saturate(-up * 4.0));
    }
    // A soft glow round the sun, wider and fainter, then tighter and brighter.
    let toward = max(dot(dir, paint.sun.xyz), 0.0);
    return color + vec3f(1.0, 0.85, 0.6) * (0.3 * pow(toward, 4.0) + 0.8 * pow(toward, 32.0));
}

@fragment
fn paint_fs(input: PaintOut) -> @location(0) vec4f {
    let dir = face_direction(input.face, input.clip.xy, paint.sun.w);
    return vec4f(sky_radiance(dir), 1.0);
}
