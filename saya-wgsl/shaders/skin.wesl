// Skinning (saya-wgsl's library, mounted at `package::wgsl`; the additions plan, checkpoint 10): a
// rigged mesh's vertices moved by their joints, for the scene pass and the shadow pass alike.
//
// `SkinnedInstance` is saya-gfx's `SkinnedInstance` as a vertex shader reads it from vertex buffer
// 1: a copy's transform at locations 4 to 7, its tint at 8, and at 9 where its joints' matrices
// start in the joints' buffer. `SkinVertex` is saya-gfx's `SkinVertex` from vertex buffer 2: four
// joints (into the skin's list) and their weights, at 10 and 11. The joints' matrices are the
// renderer's own storage buffer (the library declares no bindings), read by index and blended
// here:
//
//     @group(2) @binding(0) var<storage, read> joints: array<mat4x4f>;
//
//     @vertex fn vs(vertex: MeshIn, instance: SkinnedInstance, skin: SkinVertex) -> VertexOut {
//         let first = instance.joints.x;
//         let bind = skin_matrix(
//             joints[first + skin.joints.x], joints[first + skin.joints.y],
//             joints[first + skin.joints.z], joints[first + skin.joints.w],
//             skin.weights,
//         );
//         let model = skinned_model(instance) * bind;
//         let world = (model * vec4f(vertex.position, 1.0)).xyz;
//         let normal = transform_normal(model, vertex.normal); // `transforms`
//
// A joint's matrix is its place in the pose times its inverse bind matrix (saya-assets' `rigs`),
// so the blend takes a vertex from where it was bound to where the pose puts it, in the file's
// space; the copy's transform then places the whole figure.

/// One skinned copy's numbers, as saya-gfx's `SkinnedInstance` lays them out.
struct SkinnedInstance {
    @location(4) model_x: vec4f,
    @location(5) model_y: vec4f,
    @location(6) model_z: vec4f,
    @location(7) model_w: vec4f,
    /// Four numbers the shader reads as it likes: usually a colour to multiply the mesh's by.
    @location(8) tint: vec4f,
    /// x: where its joints' matrices start in the joints' buffer; y: how many it has; z and w:
    /// two numbers of the project's own (`skinned_own`).
    @location(9) joints: vec4<u32>,
}

/// A skinned vertex's joints and their weights, as saya-gfx's `SkinVertex` lays them out.
struct SkinVertex {
    /// Four joints, into the skin's list (and so from the copy's first in the buffer).
    @location(10) joints: vec4<u32>,
    /// Their weights, summing to 1.
    @location(11) weights: vec4f,
}

/// The copy's transform, from the file's space to the world's.
fn skinned_model(instance: SkinnedInstance) -> mat4x4f {
    return mat4x4f(instance.model_x, instance.model_y, instance.model_z, instance.model_w);
}

/// The copy's two numbers of the project's own (saya-gfx's `SkinnedInstance::with_own`): a row of
/// colours, a material's slot, a variant; 0 and 0 unless the project set them.
fn skinned_own(instance: SkinnedInstance) -> vec2<u32> {
    return instance.joints.zw;
}

/// Four joints' matrices blended by `weights`: what moves a vertex bound to them.
fn skin_matrix(a: mat4x4f, b: mat4x4f, c: mat4x4f, d: mat4x4f, weights: vec4f) -> mat4x4f {
    return a * weights.x + b * weights.y + c * weights.z + d * weights.w;
}
