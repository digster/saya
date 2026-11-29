// A mip level from the one before (saya-gfx's `Mips`; graphics library plan, checkpoint 2, moved
// here from Rubirium's renderer): a full-screen triangle sampling the larger level linearly at
// each new texel's middle, so each texel is the mean of the 2 × 2 under it, as three's
// `WebGPUTexturePassUtils.generateMipmaps` blits.

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;

struct BlitOut {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) index: u32) -> BlitOut {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: BlitOut;
    out.clip = vec4f(corner * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2f(corner.x, 1.0 - corner.y);
    return out;
}

@fragment
fn fs(input: BlitOut) -> @location(0) vec4f {
    return textureSampleLevel(source, source_sampler, input.uv, 0.0);
}
