// The far cards' bake (graphics library plan, checkpoint 5): the boulder drawn into each of its
// frames' cells, seen from that frame's direction over the upper hemisphere (saya-wgsl's
// `far_cards`), its colour and roughness into one atlas and its normal into the other, as
// saya-gfx's `FarCards::bake` asks: group 0 the model's sphere and layer, a frame a draw's
// instance, two targets and a depth.

import package::wgsl::far_cards::{FRAMES, CardModel, hemi_oct_decode, frame_basis};

@group(0) @binding(0) var<uniform> model: CardModel;

struct BakeIn {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    /// rgb: the surface's colour, linear; a: its roughness.
    @location(2) color: vec4f,
    @builtin(instance_index) frame: u32,
}

struct BakeOut {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
    @location(1) color: vec4f,
}

struct Atlases {
    @location(0) color: vec4f,
    @location(1) normal: vec4f,
}

@vertex
fn vs(input: BakeIn) -> BakeOut {
    let frame = f32(input.frame);
    let j = floor(frame / FRAMES);
    let i = frame - j * FRAMES;
    let d = hemi_oct_decode((vec2f(i, j) + 0.5) / FRAMES);
    let basis = frame_basis(d);
    let rel = (input.position - model.sphere.xyz) / model.sphere.w;
    let x = dot(rel, basis.right);
    let y = dot(rel, basis.up);
    let z = dot(rel, d);
    let ndc = (vec2f(i, j) + vec2f(x, y) * 0.5 + 0.5) / FRAMES * 2.0 - 1.0;
    var out: BakeOut;
    // Nearer the frame's viewer is nearer: 0 at the front to 1 at the back.
    out.clip = vec4f(ndc, 0.5 - z * 0.5, 1.0);
    out.normal = input.normal;
    out.color = input.color;
    return out;
}

/// Colour with full coverage (the atlas's mips leave its edges premultiplied by how much a texel
/// covers), and the normal packed into 0 to 1 with the roughness beside it.
@fragment
fn fs(input: BakeOut) -> Atlases {
    var out: Atlases;
    out.color = vec4f(input.color.rgb, 1.0);
    out.normal = vec4f(normalize(input.normal) * 0.5 + 0.5, input.color.a);
    return out;
}
