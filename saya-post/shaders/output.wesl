// The output pass: the frame's linear HDR light, tone mapped for the screen.
//
// One triangle covering the target. Each pixel reads the same pixel of the scene's HDR target
// (they're the same size), scales it by the exposure and tone maps it with AgX, as three.js's
// renderer does in its output pass. The target's sRGB format encodes the result.
//
// With a spotlight on, everything outside a circle round a point on the screen is first darkened
// (Rubirium's inspect mode puts it round the inspected face, as the lab's final quad did before
// `renderOutput`).

import package::wgsl::tonemap::agx;

struct Output {
    /// x: the exposure, 2 to the power of the tier's exposureEv; y: the drawing's width over its
    /// height.
    settings: vec4f,
    /// The spotlight: xy its centre (0 to 1 from the top left), z its radius (a share of the
    /// view's height), w how far it's eased in (0: none).
    spotlight: vec4f,
}

@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var<uniform> output: Output;

/// How dark it gets outside a spotlight at full amount, and how far out (in radii) the darkening
/// is whole: the lab's own constants in code (`DIM` and the ring in post.ts), not a tier's.
const SPOTLIGHT_DARKNESS: f32 = 0.55;
const SPOTLIGHT_RING: f32 = 1.8;

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    // A triangle twice the screen's size, so one draw covers it with no seam down the middle.
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) at: vec4f) -> @location(0) vec4f {
    var light = textureLoad(scene, vec2i(at.xy), 0).rgb;
    let spotlight = output.spotlight;
    if (spotlight.w > 0.0) {
        let uv = at.xy / vec2f(textureDimensions(scene));
        let offset = (uv - spotlight.xy) * vec2f(output.settings.y, 1.0);
        let away = smoothstep(spotlight.z, spotlight.z * SPOTLIGHT_RING, length(offset));
        light *= 1.0 - SPOTLIGHT_DARKNESS * away * spotlight.w;
    }
    return vec4f(agx(light, output.settings.x), 1.0);
}

// The tier's colour grade (wgpu renderer plan, checkpoint 13; post.ts `lut3D` after
// `renderOutput`): low poly keeps Lab High's. Built only where the `grade` switch is on, so the
// plain output pass above stays as it is. The grade works on display colours, so the tone mapped
// light is encoded to sRGB, looked up in the grade's table (three's half-texel pull-in), and
// decoded again for the target to encode.

@if(grade) @group(1) @binding(0) var grade_lut: texture_3d<f32>;
@if(grade) @group(1) @binding(1) var grade_sampler: sampler;

/// The grade's table's size on each axis (post.ts `LUT_SIZE`).
@if(grade) const GRADE_SIZE: f32 = 32.0;

/// Linear light to sRGB's display values, and back (the standard's transfer, as the target's).
@if(grade) fn to_display(c: vec3f) -> vec3f {
    let x = max(c, vec3f(0.0));
    return select(1.055 * pow(x, vec3f(1.0 / 2.4)) - 0.055, x * 12.92, x <= vec3f(0.0031308));
}

@if(grade) fn to_linear(c: vec3f) -> vec3f {
    return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}

/// `fs` with the grade after the tone mapping. Its dimming is `fs`'s, kept beside it so the plain
/// pass's text doesn't change.
@if(grade) @fragment
fn fs_graded(@builtin(position) at: vec4f) -> @location(0) vec4f {
    var light = textureLoad(scene, vec2i(at.xy), 0).rgb;
    let spotlight = output.spotlight;
    if (spotlight.w > 0.0) {
        let uv = at.xy / vec2f(textureDimensions(scene));
        let offset = (uv - spotlight.xy) * vec2f(output.settings.y, 1.0);
        let away = smoothstep(spotlight.z, spotlight.z * SPOTLIGHT_RING, length(offset));
        light *= 1.0 - SPOTLIGHT_DARKNESS * away * spotlight.w;
    }
    let display = to_display(agx(light, output.settings.x));
    let uvw = vec3f(0.5 / GRADE_SIZE) + display * (1.0 - 1.0 / GRADE_SIZE);
    let graded = textureSampleLevel(grade_lut, grade_sampler, uvw, 0.0).rgb;
    return vec4f(to_linear(graded), 1.0);
}
