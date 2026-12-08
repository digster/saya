// Copies of a mesh placed by a transform (saya-wgsl's library, mounted at `package::wgsl`; the
// additions plan, checkpoint 4).
//
// `Instance` is saya-gfx's `Instance` as a vertex shader reads it from vertex buffer 1: its
// transform's four columns at locations 4 to 7, then its tint at 8, after a mesh vertex's four
// (saya-gfx's `MeshVertex`, locations 0 to 3). A shader takes it beside its vertex:
//
//     @vertex fn vs(vertex: VertexIn, instance: Instance) -> VertexOut {
//         let model = instance_model(instance);
//         let world = (model * vec4f(vertex.position, 1.0)).xyz;
//         let normal = transform_normal(model, vertex.normal);
//
// A normal is turned by the inverse transpose of the transform's upper 3 × 3, so it stays square
// to its surface under an uneven scale. WGSL has no inverse; the cofactor matrix is the inverse
// transpose times the determinant, which normalizing undoes but for its sign, so a mirroring
// transform's is taken back.

/// One copy's numbers, as saya-gfx's `Instance` lays them out.
struct Instance {
    @location(4) model_x: vec4f,
    @location(5) model_y: vec4f,
    @location(6) model_z: vec4f,
    @location(7) model_w: vec4f,
    /// Four numbers the shader reads as it likes: usually a colour to multiply the mesh's by.
    @location(8) tint: vec4f,
}

/// The copy's transform, from its mesh's space to the world's.
fn instance_model(instance: Instance) -> mat4x4f {
    return mat4x4f(instance.model_x, instance.model_y, instance.model_z, instance.model_w);
}

/// What turns a normal under `model`: its upper 3 × 3's cofactor matrix, signed by its
/// determinant, which is its inverse transpose up to a positive scale.
fn normal_matrix(model: mat4x4f) -> mat3x3f {
    let x = model[0].xyz;
    let y = model[1].xyz;
    let z = model[2].xyz;
    let cofactors = mat3x3f(cross(y, z), cross(z, x), cross(x, y));
    let mirrored = dot(x, cross(y, z)) < 0.0;
    return cofactors * select(1.0, -1.0, mirrored);
}

/// `normal` (in the mesh's space) in the world's under `model`, unit length.
fn transform_normal(model: mat4x4f, normal: vec3f) -> vec3f {
    return normalize(normal_matrix(model) * normal);
}
