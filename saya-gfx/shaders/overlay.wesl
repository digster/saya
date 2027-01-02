// saya-gfx's overlay (`overlay::Overlay`; the additions plan, checkpoint 9): quads over the
// finished frame, after the output pass, so nothing in them is tone mapped or bloomed. A quad is
// placed in points from the drawing's top left, as a page lays out CSS pixels, and the screen's
// pixels per point put it on the drawing: text made at that scale lands texel for pixel.
//
// Its colour is linear light with straight alpha, multiplied by the atlas: an image's texels
// (`fs_image`), or a glyph's coverage, its red channel (`fs_coverage`).

struct Screen {
    /// xy: the drawing's size in pixels; z: its pixels per point.
    size: vec4f,
}

@group(0) @binding(0) var<uniform> screen: Screen;
@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var atlas_sampler: sampler;

struct QuadIn {
    /// x, y: its top left, in points from the drawing's; z, w: its width and height, in points.
    @location(0) rect: vec4f,
    /// Its corners in the atlas: the top left's u and v, then the bottom right's.
    @location(1) uv: vec4f,
    /// Linear rgb, straight alpha.
    @location(2) color: vec4f,
    /// x: how far it's turned, in radians, clockwise as it's seen; y, z: the point it turns about,
    /// in points from the drawing's top left.
    @location(3) turn: vec3f,
}

struct QuadOut {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) color: vec4f,
}

/// One corner of four, as a triangle strip: top left, top right, bottom left, bottom right.
@vertex
fn vs(@builtin(vertex_index) index: u32, quad: QuadIn) -> QuadOut {
    let corner = vec2f(f32(index & 1u), f32(index >> 1u));
    var at = quad.rect.xy + corner * quad.rect.zw;
    // One that isn't turned is left alone, never turned by nothing, so it lands on its pixels.
    if quad.turn.x != 0.0 {
        let arm = at - quad.turn.yz;
        let across = vec2f(cos(quad.turn.x), sin(quad.turn.x));
        // y runs down the drawing, so this is clockwise.
        at = quad.turn.yz + vec2f(dot(arm, vec2f(across.x, -across.y)), dot(arm, across.yx));
    }
    let pixels = at * screen.size.z;
    var out: QuadOut;
    out.clip = vec4f(
        pixels.x / screen.size.x * 2.0 - 1.0,
        1.0 - pixels.y / screen.size.y * 2.0,
        0.0,
        1.0,
    );
    out.uv = mix(quad.uv.xy, quad.uv.zw, corner);
    out.color = quad.color;
    return out;
}

/// A quad's colour times its image's texel.
@fragment
fn fs_image(input: QuadOut) -> @location(0) vec4f {
    return input.color * textureSample(atlas, atlas_sampler, input.uv);
}

/// A quad's colour, covering as much as its glyph covers (the atlas's red channel).
@fragment
fn fs_coverage(input: QuadOut) -> @location(0) vec4f {
    let coverage = textureSample(atlas, atlas_sampler, input.uv).r;
    return vec4f(input.color.rgb, input.color.a * coverage);
}
