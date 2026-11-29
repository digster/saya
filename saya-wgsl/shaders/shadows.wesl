// Shadows from directional lights' maps (saya-wgsl's library, mounted at `package::wgsl`;
// graphics library plan, checkpoint 1, moved here from Rubirium's frame shader).
//
// saya-gfx's `ShadowMaps` keeps every light's map as one layer of a depth texture, read here as
// a `texture_depth_2d_array` through its comparison sampler. `shadow_lit` is three.js's soft PCF
// shadow: the point moved out along its normal against acne, its depth pulled toward the light,
// and the map read at eight taps over a Vogel disc, turned per pixel (`pixel_angle`) so the
// taps' pattern never shows.
//
// A renderer binds the maps and the sampler itself and passes them in, with the light's view
// and how far its filter spreads: textures and samplers can be function arguments in WGSL.

import super::lighting::vogel_disk;

/// three's shadow bias for a directional light: depth pulled toward the light, against acne.
const SHADOW_BIAS: f32 = -0.0004;
/// And its normal bias: the point looked up is moved this far out along the surface normal.
const SHADOW_NORMAL_BIAS: f32 = 0.02;
/// Samples in the soft shadow's filter.
const SHADOW_TAPS: u32 = 8u;

/// How lit `world` (with `normal`) is by the light whose map is layer `layer` of `maps`, seen
/// through `view_proj` (world to its map, saya-gfx's `directional_view_proj`): 0 in full shadow
/// to 1, percentage-closer filtered over a Vogel disc `spread.x` texels across on a map
/// `spread.y` texels a side, turned by `phi`. 1 where the point is off the map.
fn shadow_lit(
    maps: texture_depth_2d_array,
    compare: sampler_comparison,
    layer: u32,
    view_proj: mat4x4f,
    world: vec3f,
    normal: vec3f,
    spread: vec2f,
    phi: f32,
) -> f32 {
    let at = view_proj * vec4f(world + normal * SHADOW_NORMAL_BIAS, 1.0);
    let ndc = at.xyz / at.w;
    let uv = vec2f(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let depth = ndc.z + SHADOW_BIAS;
    if (any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) || depth > 1.0) {
        return 1.0;
    }
    let radius = spread.x / max(spread.y, 1.0);
    var lit = 0.0;
    for (var i = 0u; i < SHADOW_TAPS; i++) {
        let offset = vogel_disk(i, SHADOW_TAPS, phi) * radius;
        lit += textureSampleCompareLevel(maps, compare, uv + offset, layer, depth);
    }
    return lit / f32(SHADOW_TAPS);
}

/// A per-pixel angle from its screen position `at` (interleaved gradient noise), to turn a
/// filter's pattern so neighbouring pixels sample differently.
fn pixel_angle(at: vec2f) -> f32 {
    return 6.283185307 * fract(52.9829189 * fract(dot(at, vec2f(0.06711056, 0.00583715))));
}
