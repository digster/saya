// A multisampled depth resolved to one sample a pixel (saya-gfx's `target::DepthResolve`; the
// additions plan, checkpoint 8): a full-screen triangle writing each pixel's first sample as its
// depth, so a pass after the scene (occlusion, depth of field, a see-through surface's copy) reads
// depth as it would without MSAA. WebGPU resolves colour in the pass that draws it, but not depth.
//
// Sample 0, as a GPU's own depth blit takes it: its place in a pixel is the same on every GPU
// (WebGPU's standard four-sample pattern), so the resolved depth is too.

@group(0) @binding(0) var samples: texture_depth_multisampled_2d;

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) at: vec4f) -> @builtin(frag_depth) f32 {
    return textureLoad(samples, vec2i(at.xy), 0);
}
