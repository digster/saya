// Cube maps (saya-wgsl's library, mounted at `package::wgsl`; graphics library plan, checkpoint 2,
// moved here from Rubirium's sky shaders): which way a texel of a face looks, in WebGPU's face
// order and orientation, so code that paints a cube map's faces and code that sums them agree
// with what `textureSample` on a `texture_cube` reads.

/// The direction through texel `at` of cube face `face` (0 +X, 1 −X, 2 +Y, 3 −Y, 4 +Z, 5 −Z),
/// `size` texels across.
fn face_direction(face: u32, at: vec2f, size: f32) -> vec3f {
    let u = at.x / size * 2.0 - 1.0;
    let v = at.y / size * 2.0 - 1.0;
    switch face {
        case 0u: { return normalize(vec3f(1.0, -v, -u)); }
        case 1u: { return normalize(vec3f(-1.0, -v, u)); }
        case 2u: { return normalize(vec3f(u, 1.0, v)); }
        case 3u: { return normalize(vec3f(u, -1.0, -v)); }
        case 4u: { return normalize(vec3f(u, -v, 1.0)); }
        default: { return normalize(vec3f(-u, -v, -1.0)); }
    }
}
