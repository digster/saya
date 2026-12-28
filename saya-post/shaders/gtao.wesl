// Ambient occlusion in creases (wgpu renderer plan, checkpoint 10): three r186's GTAO (its TSL
// `GTAONode`), as the lab runs it. Drawn at a share of the frame's size into an r8 target cleared
// white: per pixel, a few directions round the view, a few quadratic steps each way along them,
// the horizon found in the depth, and the visible arc integrated in closed form (Activision's,
// with foreshortening). The steps' phase is jittered per pixel and the directions turned by a
// fixed 5×5 pattern; there's no denoise, as in the lab (its occlusion is never smoothed).
//
// One difference from the lab: the normal is reconstructed from the depth (the flatter side of
// each pixel's neighbours), where the lab reads its shading normals from a buffer. The diorama's
// surfaces are faceted, so the two mostly agree.

import package::screen::fullscreen;

struct Gtao {
    /// View to clip, and back: the frame's (jittered, as the scene was drawn).
    projection: mat4x4f,
    inverse_projection: mat4x4f,
    /// x: how far it reaches, in view units; y: how thick a surface is taken to be behind what's
    /// seen; z: how dark (a power); w: the directions round each pixel.
    params: vec4f,
    /// xy: this target's size in pixels; zw: the depth's.
    size: vec4f,
    /// x: the steps along each direction.
    steps: vec4f,
}

@group(0) @binding(0) var<uniform> gtao: Gtao;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var nearest: sampler;

const PI: f32 = 3.141592653589793;

/// three's 5×5 noise texture (a magic square of angles, `GTAONode`'s `generateMagicSquareNoise`):
/// each texel's red and green bytes, cos and sin of 2π·m/25 at 0.5 ± 0.5, rows top to bottom.
const NOISE = array<vec2f, 25>(
    vec2f(46.0, 225.0), vec2f(220.0, 214.0), vec2f(220.0, 40.0), vec2f(46.0, 29.0), vec2f(24.0, 52.0),
    vec2f(239.0, 188.0), vec2f(195.0, 19.0), vec2f(166.0, 6.0), vec2f(8.0, 80.0), vec2f(73.0, 242.0),
    vec2f(255.0, 127.0), vec2f(135.0, 0.0), vec2f(1.0, 111.0), vec2f(103.0, 252.0), vec2f(250.0, 159.0),
    vec2f(103.0, 2.0), vec2f(1.0, 143.0), vec2f(135.0, 254.0), vec2f(166.0, 248.0), vec2f(250.0, 95.0),
    vec2f(8.0, 174.0), vec2f(24.0, 202.0), vec2f(195.0, 235.0), vec2f(239.0, 66.0), vec2f(73.0, 12.0),
);

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    return fullscreen(index);
}

/// The view-space point at screen `uv` (from the top left) and depth `d` (0 near, 1 far).
fn view_position(uv: vec2f, d: f32) -> vec3f {
    let clip = vec4f(uv.x * 2.0 - 1.0, (1.0 - uv.y) * 2.0 - 1.0, d, 1.0);
    let view = gtao.inverse_projection * clip;
    return view.xyz / view.w;
}

/// Where a clip-space point lands on the screen, 0 to 1 from the top left.
fn screen_uv(clip: vec4f) -> vec2f {
    let ndc = clip.xy / clip.w;
    return vec2f(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
}

/// The view-space point at full-size texel `texel` (clamped to the edge).
fn texel_position(texel: vec2i) -> vec3f {
    let full = vec2i(gtao.size.zw);
    let at = clamp(texel, vec2i(0), full - 1);
    let d = textureLoad(depth, at, 0);
    return view_position((vec2f(at) + 0.5) / gtao.size.zw, d);
}

/// The surface's view-space normal at full-size texel `texel`, from the depth: across each axis,
/// the side whose depth changes least (an edge's far side is another surface), facing the eye. On
/// the drawing's own first and last texels there's one side only: the other, clamped, is the texel
/// itself, whose difference of nothing would always win and leave no normal at all (a black line
/// round the frame).
fn reconstructed_normal(texel: vec2i, p: vec3f) -> vec3f {
    let last = vec2i(gtao.size.zw) - 1;
    let right = texel_position(texel + vec2i(1, 0)) - p;
    let left = p - texel_position(texel - vec2i(1, 0));
    let down = texel_position(texel + vec2i(0, 1)) - p;
    let up = p - texel_position(texel - vec2i(0, 1));
    let rightward = texel.x <= 0 || (texel.x < last.x && abs(right.z) < abs(left.z));
    let downward = texel.y <= 0 || (texel.y < last.y && abs(down.z) < abs(up.z));
    let dx = select(left, right, rightward);
    let dy = select(up, down, downward);
    var n = normalize(cross(dx, dy));
    if (dot(n, -p) < 0.0) {
        n = -n;
    }
    return n;
}

/// Interleaved gradient noise (three's `interleavedGradientNoise`).
fn interleaved_gradient_noise(p: vec2f) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715))));
}

/// three's `rand`: a sine hash, its argument wrapped by π first (TSL's `mod`).
fn sine_hash(v: vec2f) -> f32 {
    let x = dot(v, vec2f(12.9898, 78.233));
    let wrapped = x - PI * floor(x / PI);
    return fract(sin(wrapped) * 43758.5453);
}

/// The horizon's cosine one step along `offset` (clip space), from `p` toward the eye `v`: the
/// larger of the one so far and the sample's, faded back to the old as the sample nears `radius`.
fn horizon(cos_h: f32, clip_p: vec4f, offset: vec4f, p: vec3f, v: vec3f) -> f32 {
    let uv = screen_uv(clip_p + offset);
    let d = textureSampleLevel(depth, nearest, uv, 0);
    let delta = view_position(uv, d) - p;
    let len = length(delta);
    let sample_h = dot(v, delta) / max(len, 1e-4);
    var falloff = min(len / gtao.params.x, 1.0);
    falloff *= falloff;
    if (abs(delta.z) < gtao.params.y) {
        return mix(max(cos_h, sample_h), cos_h, falloff);
    }
    return cos_h;
}

@fragment
fn fs(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    let uv = frag.xy / gtao.size.xy;
    // The centre's depth: at less than full size, the nearest of the texels it covers.
    let gathered = textureGather(depth, nearest, uv);
    let d = min(min(gathered.x, gathered.y), min(gathered.z, gathered.w));
    // The sky: nothing to occlude (the target stays clear, white).
    if (d >= 1.0) {
        discard;
    }
    let p = view_position(uv, d);
    let texel = vec2i(uv * gtao.size.zw);
    let n = reconstructed_normal(texel, texel_position(texel));
    let v = normalize(-p);
    let clip_p = gtao.projection * vec4f(p, 1.0);

    // The directions' turn: the 5×5 pattern, tiled down from the top of the target as three's
    // texture (flipped) is.
    let pixel = vec2i(frag.xy);
    let row = (i32(gtao.size.y) - 1 - pixel.y) % 5;
    let column = pixel.x % 5;
    let noise = NOISE[u32(row * 5 + column)] / 255.0 * 2.0 - 1.0;
    let tangent = normalize(vec3f(noise, 0.0));
    let bitangent = vec3f(-tangent.y, tangent.x, 0.0);

    // Each pixel's steps start a little further out or in.
    let jitter = interleaved_gradient_noise(frag.xy + 1.0) + sine_hash(uv * 2.0 - 1.0);
    let directions = u32(gtao.params.w);
    let steps = u32(gtao.steps.x);
    var ao = 0.0;
    for (var i = 0u; i < directions; i++) {
        let angle = f32(i) / f32(directions) * PI;
        let dir = tangent * cos(angle) + bitangent * sin(angle);
        let clip_dir = (gtao.projection * vec4f(dir, 0.0)) * gtao.params.x;
        let slice_bitangent = normalize(cross(dir, v));
        let slice_tangent = cross(slice_bitangent, v);
        let projected_raw = n - slice_bitangent * dot(n, slice_bitangent);
        let projected_length = length(projected_raw);
        let projected = projected_raw / max(projected_length, 1e-4);
        let n_sin = dot(projected, slice_tangent);
        let n_cos = clamp(dot(projected, v), 0.0, 1.0);
        let gamma = select(-1.0, 1.0, n_sin >= 0.0) * acos(n_cos);
        let cos_h0 = dot(v, cross(projected, slice_bitangent));
        var cos_h = vec2f(cos_h0, -cos_h0);
        for (var j = 0u; j < steps; j++) {
            // Quadratic steps: denser near the pixel.
            let t = (f32(j) + 1.0 + jitter) / f32(steps);
            let offset = clip_dir * (t * t);
            cos_h.x = horizon(cos_h.x, clip_p, offset, p, v);
            cos_h.y = horizon(cos_h.y, clip_p, -offset, p, v);
        }
        let h_pos = acos(clamp(cos_h.y, -1.0, 1.0));
        let h_neg = -acos(clamp(cos_h.x, -1.0, 1.0));
        let term_pos = -cos(2.0 * h_pos - gamma) + n_cos + 2.0 * h_pos * n_sin;
        let term_neg = -cos(2.0 * h_neg - gamma) + n_cos + 2.0 * h_neg * n_sin;
        ao += projected_length * (term_pos + term_neg) * 0.25;
    }
    ao = clamp(ao / f32(directions), 0.0, 1.0);
    return vec4f(pow(ao, gtao.params.z), 0.0, 0.0, 1.0);
}
