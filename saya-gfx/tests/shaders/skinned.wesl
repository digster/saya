// The skinning GPU test's pass (tests/skin.rs; the additions plan, checkpoint 10): a rigged mesh's
// copies moved by their joints with saya-wgsl's `skin`, through a camera, each in its tint, lit a
// little by its normal so a fold shows. A copy's own first number, where set, darkens it by that
// many halves, so the test sees it reach the shader.

import package::wgsl::skin::{SkinVertex, SkinnedInstance, skin_matrix, skinned_model, skinned_own};
import package::wgsl::transforms::transform_normal;

struct View {
    view_proj: mat4x4f,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> joints: array<mat4x4f>;

struct MeshIn {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
}

struct Out {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
    @location(1) tint: vec4f,
}

@vertex
fn vs(vertex: MeshIn, instance: SkinnedInstance, skin: SkinVertex) -> Out {
    let first = instance.joints.x;
    let bind = skin_matrix(
        joints[first + skin.joints.x],
        joints[first + skin.joints.y],
        joints[first + skin.joints.z],
        joints[first + skin.joints.w],
        skin.weights,
    );
    let model = skinned_model(instance) * bind;
    var out: Out;
    out.clip = view.view_proj * model * vec4f(vertex.position, 1.0);
    out.normal = transform_normal(model, vertex.normal);
    out.tint = vec4f(instance.tint.rgb / f32(1u << skinned_own(instance).x), instance.tint.a);
    return out;
}

@fragment
fn fs(input: Out) -> @location(0) vec4f {
    let light = 0.6 + 0.4 * abs(normalize(input.normal).z);
    return vec4f(input.tint.rgb * light, 1.0);
}
