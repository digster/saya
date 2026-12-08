// The walk's shadow pass, the example's: the box and the floor into the light's shadow map, depth only;
// and since checkpoint 4 of the additions plan, the things about the floor, each copy placed by
// its transform. `ShadowView` is saya-gfx's (`shadow::ShadowView`), bound by
// `ShadowMaps::begin_pass`.

import package::wgsl::transforms::{Instance, instance_model};

struct ShadowView {
    view_proj: mat4x4f,
}

@group(0) @binding(0) var<uniform> shadow: ShadowView;

@vertex
fn vs(@location(0) position: vec3f) -> @builtin(position) vec4f {
    return shadow.view_proj * vec4f(position, 1.0);
}

/// A copy of a thing about the floor (`src/things.rs`): its mesh's place moved by its transform
/// (saya-wgsl's `transforms`; the additions plan, checkpoint 4).
@vertex
fn things_vs(@location(0) position: vec3f, instance: Instance) -> @builtin(position) vec4f {
    return shadow.view_proj * instance_model(instance) * vec4f(position, 1.0);
}
