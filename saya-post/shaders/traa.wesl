// Temporal anti-aliasing (wgpu renderer plan, checkpoint 10): three r186's TRAA (its TSL
// `TRAANode` with `TAAUtils`), as the lab runs it. The scene is drawn a sub-pixel off each frame
// (Halton 2, 3); each pixel blends this frame's light with last frame's, found where the surface
// it shows was then, kept only where that surface was seen too, and clipped to what this frame's
// neighbours allow (variance clipping), with the bright weighed down (flicker reduction).
//
// One difference from the lab: where the surface was is worked out from the depth and the two
// frames' cameras (the camera's motion), where the lab reads a velocity buffer. So a turning layer
// or a moving animal is followed by the clipping, not by its motion. (The lab's own velocities
// miss everything a shader places, plants, animals and water, so it draws those without
// anti-aliasing at all.)

import package::screen::{fullscreen, luminance};

struct Traa {
    /// Clip to world through the jittered view-projection, this frame and last.
    current_inverse: mat4x4f,
    previous_inverse: mat4x4f,
    /// World to clip, unjittered, this frame and last: where a surface moved on the screen.
    current: mat4x4f,
    previous: mat4x4f,
    /// xy: the frame's size in pixels; z: 1 when there's a history to blend with.
    size: vec4f,
}

@group(0) @binding(0) var<uniform> traa: Traa;
@group(0) @binding(1) var beauty: texture_2d<f32>;
@group(0) @binding(2) var history: texture_2d<f32>;
@group(0) @binding(3) var depth: texture_depth_2d;
@group(0) @binding(4) var previous_depth: texture_depth_2d;
@group(0) @binding(5) var linear: sampler;
@group(0) @binding(6) var nearest: sampler;

/// three's thresholds, in the depth buffer's own (perspective) values.
const DEPTH_THRESHOLD: f32 = 0.0005;
const EDGE_DEPTH_DIFF: f32 = 0.001;
/// Motion this many pixels or more trusts this frame alone.
const MAX_VELOCITY_LENGTH: f32 = 128.0;

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    return fullscreen(index);
}

/// The world point at screen `uv` (from the top left) and depth `d`, through `inverse`.
fn world_at(inverse: mat4x4f, uv: vec2f, d: f32) -> vec3f {
    let clip = vec4f(uv.x * 2.0 - 1.0, (1.0 - uv.y) * 2.0 - 1.0, d, 1.0);
    let world = inverse * clip;
    return world.xyz / world.w;
}

fn ndc_of(m: mat4x4f, p: vec3f) -> vec2f {
    let clip = m * vec4f(p, 1.0);
    return clip.xy / clip.w;
}

/// three's `clipAABB`: `history` pulled toward the box's middle until it lies within it.
fn clip_aabb(mean: vec4f, history: vec4f, low: vec4f, high: vec4f) -> vec4f {
    let centre = (high.rgb + low.rgb) * 0.5;
    let extent = (high.rgb - low.rgb) * 0.5 + 1e-7;
    let v = history - vec4f(centre, mean.a);
    let units = abs(v.xyz / extent);
    let most = max(units.x, max(units.y, units.z));
    if (most > 1.0) {
        return vec4f(centre, mean.a) + v / most;
    }
    return history;
}

/// three's subpixel correction: how far off a texel's centre the history is read.
fn subpixel(offset: vec2f, size: vec2f) -> f32 {
    let p = abs(fract(offset * size));
    let q = max(p, 1.0 - p);
    return (1.0 - q.x * q.y) / 0.75;
}

@fragment
fn fs(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    let size = traa.size.xy;
    let uv = frag.xy / size;
    let texel = vec2i(frag.xy);
    let last = vec2i(size) - 1;

    // The 3×3's nearest and farthest depths, and where the nearest is.
    var closest = 2.0;
    var farthest = -1.0;
    var closest_texel = texel;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let at = clamp(texel + vec2i(dx, dy), vec2i(0), last);
            let d = textureLoad(depth, at, 0);
            if (d < closest) {
                closest = d;
                closest_texel = at;
            }
            farthest = max(farthest, d);
        }
    }
    // Where the nearest surface was last frame: its motion on the screen, unjittered.
    let closest_uv = (vec2f(closest_texel) + 0.5) / size;
    let surface = world_at(traa.current_inverse, closest_uv, closest);
    let motion_ndc = ndc_of(traa.current, surface) - ndc_of(traa.previous, surface);
    let offset = motion_ndc * vec2f(0.5, -0.5);
    let history_uv = uv - offset;

    // Was it seen there? Last frame's depth, brought into this frame's view.
    let previous_d = textureSampleLevel(previous_depth, nearest, history_uv, 0);
    let previous_world = world_at(traa.previous_inverse, history_uv, previous_d);
    let previous_clip = traa.current * vec4f(previous_world, 1.0);
    let reprojected = previous_clip.z / previous_clip.w;
    let inside = all(history_uv >= vec2f(0.0)) && all(history_uv <= vec2f(1.0));
    let edge = farthest - closest > EDGE_DEPTH_DIFF;
    let disoccluded = closest - reprojected > DEPTH_THRESHOLD;
    let valid = traa.size.z > 0.5 && inside && (edge || !disoccluded);

    let current = textureLoad(beauty, texel, 0);
    let previous = textureSampleLevel(history, linear, history_uv, 0.0);

    // This frame's weight: a little always, more off a texel's centre, all of it when moving
    // fast or when last frame can't be used.
    let motion = saturate(length((uv - history_uv) * size) / MAX_VELOCITY_LENGTH);
    var weight = 0.05 + subpixel(offset, size) * 0.25;
    weight = select(1.0, saturate(weight + motion), valid);
    let gamma = mix(0.5, 1.0, (1.0 - motion) * (1.0 - motion));

    // Variance clipping over the 3×3.
    var m1 = current;
    var m2 = current * current;
    let neighbours = array<vec2i, 8>(
        vec2i(-1, -1), vec2i(-1, 1), vec2i(1, -1), vec2i(1, 1),
        vec2i(1, 0), vec2i(0, -1), vec2i(0, 1), vec2i(-1, 0),
    );
    for (var k = 0u; k < 8u; k++) {
        let n = max(textureLoad(beauty, clamp(texel + neighbours[k], vec2i(0), last), 0), vec4f(0.0));
        m1 += n;
        m2 += n * n;
    }
    let mean = m1 / 9.0;
    let sigma = sqrt(max(m2 / 9.0 - mean * mean, vec4f(0.0))) * gamma;
    let clipped = clip_aabb(mean, previous, mean - sigma, mean + sigma);

    // Flicker reduction: each weighed down by its brightness, on compressed colours.
    let current_c = current / (max(current.r, max(current.g, current.b)) + 1.0);
    let history_c = clipped / (max(clipped.r, max(clipped.g, clipped.b)) + 1.0);
    let wc = weight / (luminance(current_c.rgb) + 1.0);
    let wh = (1.0 - weight) / (luminance(history_c.rgb) + 1.0);
    return (current * wc + clipped * wh) / max(wc + wh, 1e-5);
}
