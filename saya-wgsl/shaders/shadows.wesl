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
//
// For a larger world (the additions plan, checkpoint 7), `cascaded_lit` reads a directional
// light's cascades (saya-gfx's `shadow::cascades`): one layer of the maps for each ring of the
// camera's view, the nearest sharpest, each blending into the next over the end of its reach so
// no seam shows. Both lookups share one soft filter, `soft_shadow`.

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
    return soft_shadow(maps, compare, layer, uv, depth, spread.x / max(spread.y, 1.0), phi);
}

/// The soft filter every lookup shares: layer `layer` of `maps` compared with `depth` at eight
/// taps over a Vogel disc `radius` across in uv, turned by `phi`. 0 in full shadow to 1.
fn soft_shadow(
    maps: texture_depth_2d_array,
    compare: sampler_comparison,
    layer: u32,
    uv: vec2f,
    depth: f32,
    radius: f32,
    phi: f32,
) -> f32 {
    var lit = 0.0;
    for (var i = 0u; i < SHADOW_TAPS; i++) {
        let offset = vogel_disk(i, SHADOW_TAPS, phi) * radius;
        lit += textureSampleCompareLevel(maps, compare, uv + offset, layer, depth);
    }
    return lit / f32(SHADOW_TAPS);
}

/// A directional light's cascades, as saya-gfx's `CascadeBlock` lays them out (a test holds the
/// two to the same layout): each one's view, world to its layer of the maps; how far along the
/// camera's look each reaches; the world size of each one's texel; and how they're read.
struct Cascades {
    view_proj: array<mat4x4f, 4>,
    /// x to w: how far along the camera's look each cascade reaches.
    far: vec4f,
    /// x to w: each cascade's texel, in world units, which its normal bias grows with.
    texel: vec4f,
    /// x: how many there are (1 to 4); y: the share of each one's reach over which it blends into
    /// the next; z: the filter's spread in texels; w: the maps' size in texels.
    params: vec4f,
}

/// How lit `world` (with `normal`) is through cascade `cascade`, layer `first + cascade` of
/// `maps`: 1 where it's off that cascade's map.
fn cascade_lit(
    maps: texture_depth_2d_array,
    compare: sampler_comparison,
    cascades: Cascades,
    first: u32,
    cascade: u32,
    world: vec3f,
    normal: vec3f,
    phi: f32,
) -> f32 {
    let bias = max(SHADOW_NORMAL_BIAS, cascades.texel[cascade] * 1.5);
    let at = cascades.view_proj[cascade] * vec4f(world + normal * bias, 1.0);
    let ndc = at.xyz / at.w;
    let uv = vec2f(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let depth = ndc.z + SHADOW_BIAS;
    if (any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) || depth > 1.0) {
        return 1.0;
    }
    let radius = cascades.params.z / max(cascades.params.w, 1.0);
    return soft_shadow(maps, compare, first + cascade, uv, depth, radius, phi);
}

/// How lit `world` (with `normal`, `distance` along the camera's look) is by the light whose
/// cascades are `cascades`, layers `first` on of `maps`: through the nearest cascade that reaches
/// it, blended into the next over the end of its reach, and fading to fully lit beyond the last.
fn cascaded_lit(
    maps: texture_depth_2d_array,
    compare: sampler_comparison,
    cascades: Cascades,
    first: u32,
    world: vec3f,
    normal: vec3f,
    distance: f32,
    phi: f32,
) -> f32 {
    let count = u32(clamp(cascades.params.x, 1.0, 4.0));
    var cascade = 0u;
    loop {
        if (cascade + 1u >= count || distance < cascades.far[cascade]) {
            break;
        }
        cascade += 1u;
    }
    let far = cascades.far[cascade];
    var start = 0.0;
    if (cascade > 0u) {
        start = cascades.far[cascade - 1u];
    }
    let band = max((far - start) * cascades.params.y, 1e-4);
    let fade = clamp((distance - (far - band)) / band, 0.0, 1.0);
    var lit = cascade_lit(maps, compare, cascades, first, cascade, world, normal, phi);
    if (fade > 0.0) {
        var next = 1.0;
        if (cascade + 1u < count) {
            next = cascade_lit(maps, compare, cascades, first, cascade + 1u, world, normal, phi);
        }
        lit = mix(lit, next, fade);
    }
    return lit;
}

/// A per-pixel angle from its screen position `at` (interleaved gradient noise), to turn a
/// filter's pattern so neighbouring pixels sample differently.
fn pixel_angle(at: vec2f) -> f32 {
    return 6.283185307 * fract(52.9829189 * fract(dot(at, vec2f(0.06711056, 0.00583715))));
}
