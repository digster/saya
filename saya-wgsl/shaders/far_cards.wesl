// The hemi-octahedral map far cards are baked and drawn with (graphics library plan, checkpoint 5:
// moved from Rubirium's tree cards, the lab's impostors). The Rust twins are saya-gfx's
// `far_cards::{hemi_oct_decode, hemi_oct_encode, frame_basis, CardModel}`.

/// Frames per side of an atlas (`saya_gfx::far_cards::FRAMES`).
const FRAMES: f32 = 8.0;

/// The direction at a point of the unit square.
fn hemi_oct_decode(uv: vec2f) -> vec3f {
    let a = uv.x * 2.0 - 1.0;
    let b = uv.y * 2.0 - 1.0;
    let px = (a + b) * 0.5;
    let pz = (a - b) * 0.5;
    let py = 1.0 - abs(px) - abs(pz);
    return normalize(vec3f(px, py, pz));
}

/// The point of the unit square for a direction on the upper hemisphere.
fn hemi_oct_encode(d: vec3f) -> vec2f {
    let s = max(abs(d.x) + max(d.y, 0.0) + abs(d.z), 1e-6);
    let px = d.x / s;
    let pz = d.z / s;
    return vec2f(px + pz, px - pz) * 0.5 + 0.5;
}

/// A frame's picture plane seen from `d`: right across it (level), and up.
struct Basis {
    right: vec3f,
    up: vec3f,
}

fn frame_basis(d: vec3f) -> Basis {
    var out: Basis;
    out.right = normalize(vec3f(d.z, 0.0, -d.x) + vec3f(1e-6, 0.0, 0.0));
    out.up = cross(d, out.right);
    return out;
}

/// One baked model (`saya_gfx::far_cards::CardModel`): xyz its bounds' centre, w its radius;
/// x its layer in the atlases.
struct CardModel {
    sphere: vec4f,
    layer: vec4f,
}
