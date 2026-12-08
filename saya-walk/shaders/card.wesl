// The far cards (graphics library plan, checkpoint 5): each far boulder one card facing the
// camera, showing the baked frame nearest the way it's seen from (saya-wgsl's `far_cards`), lit
// as the scene is (`lit_surface`) from the colour, roughness and normal the bake kept.

import package::wgsl::far_cards::{FRAMES, CardModel, hemi_oct_decode, hemi_oct_encode, frame_basis};
import package::scene::{frame, lit_surface, with_fog};

@group(1) @binding(0) var<uniform> card: CardModel;
@group(1) @binding(1) var card_color: texture_2d_array<f32>;
@group(1) @binding(2) var card_normal: texture_2d_array<f32>;
@group(1) @binding(3) var card_sampler: sampler;

/// A card's instance (`CardInstance` in src/cards.rs).
struct CardIn {
    @builtin(vertex_index) corner_index: u32,
    /// xyz: where it stands; w: its size.
    @location(0) place: vec4f,
    /// x: its turn about its upright, radians.
    @location(1) turn: vec4f,
}

struct CardOut {
    @builtin(position) clip: vec4f,
    /// xy: where it reads its frame (v up, as the bake wrote it); zw: its turn's cosine and sine.
    @location(0) uv_turn: vec4f,
    @location(1) world: vec3f,
}

/// A card's corners, two triangles.
const CORNERS = array<vec2f, 6>(
    vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
    vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
);

/// `v` turned about the upright by the angle whose cosine and sine are `c` and `s` (glam's
/// `Mat3::from_rotation_y`, as src/scene.rs turns the boulder).
fn turn_y(v: vec3f, c: f32, s: f32) -> vec3f {
    return vec3f(c * v.x + s * v.z, v.y, -s * v.x + c * v.z);
}

@vertex
fn vs(input: CardIn) -> CardOut {
    let corner = CORNERS[input.corner_index];
    let c = cos(input.turn.x);
    let s = sin(input.turn.x);
    let size = input.place.w;
    // The camera in the model's own space, as it was baked: unmoved, unturned, unscaled.
    let camera = turn_y(frame.eye.xyz - input.place.xyz, c, -s) / size;
    let centre = card.sphere.xyz;
    let to_camera = camera - centre;
    let view = normalize(vec3f(to_camera.x, max(to_camera.y, 0.02), to_camera.z));
    let cell = clamp(floor(hemi_oct_encode(view) * FRAMES), vec2f(0.0), vec2f(FRAMES - 1.0));
    let d = hemi_oct_decode((cell + 0.5) / FRAMES);
    let basis = frame_basis(d);
    // The card in the model's space, in the frame's plane through its middle, its radius wide.
    let p = centre + (basis.right * corner.x + basis.up * corner.y) * card.sphere.w;
    let world = input.place.xyz + turn_y(p * size, c, s);
    var out: CardOut;
    out.clip = frame.view_proj * vec4f(world, 1.0);
    out.uv_turn = vec4f((cell + corner * 0.5 + 0.5) / FRAMES, c, s);
    out.world = world;
    return out;
}

@fragment
fn fs(input: CardOut) -> @location(0) vec4f {
    // The bake wrote frame row 0 at the atlas's bottom.
    let uv = vec2f(input.uv_turn.x, 1.0 - input.uv_turn.y);
    let layer = i32(card.layer.x + 0.5);
    let color = textureSample(card_color, card_sampler, uv, layer);
    let packed = textureSample(card_normal, card_sampler, uv, layer);
    // Where the frame is mostly clear, nothing; elsewhere its premultiplied edges undone.
    let coverage = color.a;
    if (coverage < 0.5) {
        discard;
    }
    let inverse = 1.0 / coverage;
    let model_normal = packed.rgb * inverse * 2.0 - 1.0;
    let normal = normalize(turn_y(model_normal, input.uv_turn.z, input.uv_turn.w));
    let lit = with_fog(input.world, lit_surface(input.world, normal, color.rgb * inverse, packed.a * inverse, input.clip.xy));
    return vec4f(lit, 0.0);
}
