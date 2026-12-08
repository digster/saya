// The walk's shadow pass, the example's: the box and the floor into the light's shadow map, depth only.
// `ShadowView` is saya-gfx's (`shadow::ShadowView`), bound by `ShadowMaps::begin_pass`.

struct ShadowView {
    view_proj: mat4x4f,
}

@group(0) @binding(0) var<uniform> shadow: ShadowView;

@vertex
fn vs(@location(0) position: vec3f) -> @builtin(position) vec4f {
    return shadow.view_proj * vec4f(position, 1.0);
}
