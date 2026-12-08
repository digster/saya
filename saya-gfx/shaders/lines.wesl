// saya-gfx's lines in the world (`lines::Lines`; the additions plan, checkpoint 9): for seeing what
// the code thinks (a copy's box, a bounding sphere, a ray), drawn over the finished frame through
// the camera's view, a pixel wide, over everything. Its colour is linear light, straight alpha.

struct View {
    view_proj: mat4x4f,
}

@group(0) @binding(0) var<uniform> view: View;

struct LineIn {
    @location(0) position: vec3f,
    @location(1) color: vec4f,
}

struct LineOut {
    @builtin(position) clip: vec4f,
    @location(0) color: vec4f,
}

@vertex
fn vs(vertex: LineIn) -> LineOut {
    var out: LineOut;
    out.clip = view.view_proj * vec4f(vertex.position, 1.0);
    out.color = vertex.color;
    return out;
}

@fragment
fn fs(input: LineOut) -> @location(0) vec4f {
    return input.color;
}
