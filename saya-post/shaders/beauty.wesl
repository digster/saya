// The frame before anti-aliasing (wgpu renderer plan, checkpoint 10; the lab's `post.beauty`):
// the scene's light darkened by the occlusion in its creases, with the bloom added, before tone
// mapping. Its alpha is the scene's.

import package::screen::fullscreen;

struct Beauty {
    /// xy: the frame's size in pixels.
    size: vec4f,
}

@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var occlusion: texture_2d<f32>;
@group(0) @binding(2) var bloom: texture_2d<f32>;
@group(0) @binding(3) var linear: sampler;
@group(0) @binding(4) var<uniform> beauty: Beauty;

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    return fullscreen(index);
}

@fragment
fn fs(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    let uv = frag.xy / beauty.size.xy;
    let light = textureLoad(scene, vec2i(frag.xy), 0);
    // The occlusion and the bloom are smaller: read between their texels.
    let ao = textureSampleLevel(occlusion, linear, uv, 0.0).r;
    let glow = textureSampleLevel(bloom, linear, uv, 0.0).rgb;
    return vec4f(light.rgb * ao + glow, light.a);
}
