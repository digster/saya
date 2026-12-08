// The instances GPU test's shader (tests/instances.rs; the additions plan, checkpoint 4): each
// copy of a mesh placed by saya-wgsl's `transforms`, seen from above, its colour the world normal
// it ends up with (x, y and z from 0 to 1), so the test reads where each copy landed and which way
// its surfaces face.

import package::wgsl::transforms::{Instance, instance_model, transform_normal};

@group(0) @binding(0) var<uniform> view_proj: mat4x4f;

struct VertexIn {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) color: vec4f,
}

struct VertexOut {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
}

@vertex
fn vs(vertex: VertexIn, instance: Instance) -> VertexOut {
    let model = instance_model(instance);
    var out: VertexOut;
    out.clip = view_proj * model * vec4f(vertex.position, 1.0);
    out.normal = transform_normal(model, vertex.normal);
    return out;
}

@fragment
fn fs(input: VertexOut) -> @location(0) vec4f {
    return vec4f(normalize(input.normal) * 0.5 + 0.5, 1.0);
}
