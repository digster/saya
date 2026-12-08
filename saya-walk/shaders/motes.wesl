// The motes (graphics library plan, checkpoint 5): soft glowing sprites, each one of saya-gfx's
// sprite instances (`Sprite`: its place and size, its light and opacity, a colour unused here)
// expanded into a quad facing the camera, a round falloff in its own light. Drawn added to what's
// behind and to the glow mask, so bloom rings them.

import package::scene::frame;

struct MoteIn {
    @builtin(vertex_index) corner_index: u32,
    /// xyz: where it floats; w: its size across.
    @location(0) place: vec4f,
    /// rgb: its light, linear HDR; a: how opaque at its middle.
    @location(1) light: vec4f,
    @location(2) unused: vec4f,
}

struct MoteOut {
    @builtin(position) clip: vec4f,
    @location(0) corner: vec2f,
    @location(1) light: vec4f,
}

/// A quad as a triangle strip (saya-gfx's batch draws four vertices an instance).
const CORNERS = array<vec2f, 4>(
    vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(-1.0, 1.0), vec2f(1.0, 1.0),
);

@vertex
fn vs(input: MoteIn) -> MoteOut {
    let corner = CORNERS[input.corner_index];
    let forward = normalize(input.place.xyz - frame.eye.xyz);
    let right = normalize(cross(forward, vec3f(0.0, 1.0, 0.0)) + vec3f(1e-6, 0.0, 0.0));
    let up = cross(right, forward);
    let world = input.place.xyz + (right * corner.x + up * corner.y) * input.place.w * 0.5;
    var out: MoteOut;
    out.clip = frame.view_proj * vec4f(world, 1.0);
    out.corner = corner;
    out.light = input.light;
    return out;
}

@fragment
fn fs(input: MoteOut) -> @location(0) vec4f {
    let fall = clamp(1.0 - length(input.corner), 0.0, 1.0);
    let a = fall * fall * input.light.a;
    return vec4f(input.light.rgb * a, a);
}
