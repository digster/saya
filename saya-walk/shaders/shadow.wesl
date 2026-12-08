// The walk's shadow pass, the example's: the box and the floor into the light's shadow map, depth
// only; since checkpoint 4 of the additions plan, the things about the floor, each copy placed by
// its transform; and since checkpoint 10, the figures, skinned (`src/figures.rs`). `ShadowView` is
// saya-gfx's (`shadow::ShadowView`), bound by `ShadowMaps::begin_pass`.

import package::wgsl::transforms::{Instance, instance_model};
import package::wgsl::skin::{SkinVertex, SkinnedInstance, skin_matrix, skinned_model};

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

/// The figures' joints' matrices (saya-gfx's `JointBuffer`), every figure's end to end.
@group(1) @binding(0) var<storage, read> joints: array<mat4x4f>;

/// A figure's vertex moved by its joints (saya-wgsl's `skin`; the additions plan, checkpoint 10),
/// then placed by the figure's transform.
@vertex
fn skinned_vs(
    @location(0) position: vec3f,
    instance: SkinnedInstance,
    skin: SkinVertex,
) -> @builtin(position) vec4f {
    let first = instance.joints.x;
    let bind = skin_matrix(
        joints[first + skin.joints.x],
        joints[first + skin.joints.y],
        joints[first + skin.joints.z],
        joints[first + skin.joints.w],
        skin.weights,
    );
    return shadow.view_proj * skinned_model(instance) * bind * vec4f(position, 1.0);
}
