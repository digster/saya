// What every full-screen pass shares: one triangle covering the target.

/// Corner `index` (0 to 2) of a triangle twice the target's size, so one draw covers it with no
/// seam down the middle.
fn fullscreen(index: u32) -> vec4f {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(corner * 2.0 - 1.0, 0.0, 1.0);
}

/// Rec. 709's luminance of linear light (three's `luminance`).
fn luminance(rgb: vec3f) -> f32 {
    return dot(rgb, vec3f(0.2126, 0.7152, 0.0722));
}
