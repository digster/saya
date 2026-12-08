// The cascades GPU test's shadow pass (tests/cascades.rs): a caster's depth into one cascade's
// layer, through the view saya-gfx's `ShadowMaps` binds as group 0.

struct ShadowView {
    view_proj: mat4x4f,
}

@group(0) @binding(0) var<uniform> shadow: ShadowView;

@vertex
fn vs(@location(0) position: vec3f) -> @builtin(position) vec4f {
    return shadow.view_proj * vec4f(position, 1.0);
}
