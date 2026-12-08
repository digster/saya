// The walk's scene, the example's: the box, the boulder and the floor, lit by the sun (a directional light with its
// shadow) and by the sky all round, and the sky drawn behind them, into the scene's linear HDR
// light; the things about the floor, copies of saya-gfx's meshes lit the same way; and textured
// surfaces with their materials (the ground, the sign, Kenney's models). The post-processing and the output pass take it from there.
//
// The scene's alpha is its glow mask, as saya-post's bloom reads it: the sun's disc glows (1),
// nothing else does (0).
//
// The lighting, the shadow lookup and the sky's light are saya-wgsl's (`lighting`, `shadows`,
// `sky_light`): this file says which light, map and numbers they take. `Frame`'s Rust twin is
// `FrameBlock` in src/lib.rs, and a test holds the two to the same layout.

import package::wgsl::lighting::direct_standard;
import package::wgsl::shadows::{shadow_lit, pixel_angle};
import package::wgsl::sky_light::{sh_irradiance, sky_diffuse, sky_specular};
import package::wgsl::transforms::{Instance, instance_model, transform_normal};

struct Frame {
    /// World to clip space: the camera's projection (jittered, for TRAA) times its view.
    view_proj: mat4x4f,
    /// Its inverse, from the screen back into the world (the backdrop's directions).
    inverse_view_proj: mat4x4f,
    /// World to the sun's shadow map.
    shadow_view_proj: mat4x4f,
    /// xyz: the eye, in world space.
    eye: vec4f,
    /// xyz: the unit vector toward the sun; w: the cosine of its disc's angular radius.
    sun: vec4f,
    /// rgb: the sun's light, its colour times its intensity.
    sun_color: vec4f,
    /// rgb: the sun's disc as the backdrop draws it.
    sun_disc: vec4f,
    /// x: the sky's light's strength (0 until its map is prepared); y: its map's mip levels.
    sky: vec4f,
    /// x: the shadow filter's radius in texels; y: the map's size in texels.
    shadow: vec4f,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var shadow_maps: texture_depth_2d_array;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;
@group(0) @binding(3) var sky_map: texture_cube<f32>;
@group(0) @binding(4) var sky_sampler: sampler;
@group(0) @binding(5) var<storage, read> sky_sh: array<vec4f, 9>;

struct VertexIn {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    /// rgb: the surface's colour, linear; a: its roughness.
    @location(2) color: vec4f,
}

struct VertexOut {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) color: vec4f,
}

@vertex
fn vs(vertex: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip = frame.view_proj * vec4f(vertex.position, 1.0);
    out.world = vertex.position;
    out.normal = vertex.normal;
    out.color = vertex.color;
    return out;
}

/// A vertex of saya-gfx's meshes (`MeshVertex`): the things about the floor are copies of them.
struct MeshIn {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    /// rgb: the surface's colour, linear; a: its roughness (1 for the library's shapes, which
    /// are white).
    @location(3) color: vec4f,
}

/// A copy of a thing about the floor (`src/things.rs`; the additions plan, checkpoint 4): its
/// mesh placed by its transform, its normal turned to stay square to its surface however it's
/// scaled, and its colour and roughness the mesh's times its tint's.
@vertex
fn things_vs(vertex: MeshIn, instance: Instance) -> VertexOut {
    let model = instance_model(instance);
    let world = (model * vec4f(vertex.position, 1.0)).xyz;
    var out: VertexOut;
    out.clip = frame.view_proj * vec4f(world, 1.0);
    out.world = world;
    out.normal = transform_normal(model, vertex.normal);
    out.color = vertex.color * instance.tint;
    return out;
}

/// A material (`src/materials.rs`; the additions plan, checkpoints 5 and 6): the ground's gravel,
/// the sign, and every material of Kenney's files. Its Rust twin is `MaterialBlock`, which a test
/// holds to the same layout.
struct MaterialBlock {
    /// Linear RGBA, multiplied by the texture's, the vertices' and the copy's tint.
    base_color: vec4f,
    /// rgb: the glow it adds.
    emissive: vec4f,
    /// x: roughness; y: the alpha below which it's cut out (0 for none); z: 1 where it's blended.
    params: vec4f,
}

@group(1) @binding(0) var<uniform> material: MaterialBlock;
/// Its texture (one white pixel where it has none), sRGB, read back as linear light.
@group(1) @binding(1) var material_texture: texture_2d<f32>;
@group(1) @binding(2) var material_sampler: sampler;

struct TexturedOut {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    /// The vertices' colour times the copy's tint.
    @location(2) color: vec4f,
    @location(3) uv: vec2f,
}

/// A copy of a textured mesh, placed by its transform as the things are.
@vertex
fn textured_vs(vertex: MeshIn, instance: Instance) -> TexturedOut {
    let model = instance_model(instance);
    let world = (model * vec4f(vertex.position, 1.0)).xyz;
    var out: TexturedOut;
    out.clip = frame.view_proj * vec4f(world, 1.0);
    out.world = world;
    out.normal = transform_normal(model, vertex.normal);
    out.color = vertex.color * instance.tint;
    out.uv = vertex.uv;
    return out;
}

/// A material lit as everything else: cut out below its cut-off, its back faces (where they're
/// drawn) lit as its front, its glow added. Opaque, it leaves the glow mask alone (0); blended,
/// its alpha is the blend's.
@fragment
fn textured_fs(input: TexturedOut, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let texel = textureSample(material_texture, material_sampler, input.uv);
    let color = material.base_color * input.color * texel;
    if (material.params.y > 0.0 && color.a < material.params.y) {
        discard;
    }
    var normal = normalize(input.normal);
    if (!front) {
        normal = -normal;
    }
    let lit = lit_surface(input.world, normal, color.rgb, material.params.x, input.clip.xy)
        + material.emissive.rgb;
    return vec4f(lit, select(0.0, color.a, material.params.z > 0.5));
}

@fragment
fn fs(input: VertexOut) -> @location(0) vec4f {
    let lit = lit_surface(input.world, normalize(input.normal), input.color.rgb, input.color.a, input.clip.xy);
    // Nothing on the box, the boulder or the floor glows.
    return vec4f(lit, 0.0);
}

/// A surface's light at `world` (its unit `normal`, its colour and roughness; `pixel` where on
/// the screen, for the shadow filter's reach): the sun's, through its shadow, and the sky's all
/// round, from the nine numbers and the map. The scene and the far cards share it.
fn lit_surface(world: vec3f, normal: vec3f, albedo: vec3f, roughness: f32, pixel: vec2f) -> vec3f {
    let to_eye = normalize(frame.eye.xyz - world);
    let lit = shadow_lit(
        shadow_maps,
        shadow_sampler,
        0u,
        frame.shadow_view_proj,
        world,
        normal,
        frame.shadow.xy,
        pixel_angle(pixel),
    );
    let sun = direct_standard(
        albedo,
        roughness,
        normal,
        frame.sun.xyz,
        to_eye,
        frame.sun_color.rgb * lit,
    );
    let irradiance = sh_irradiance(sky_sh, normal) * frame.sky.x;
    let sky = sky_diffuse(albedo, roughness, normal, to_eye, irradiance)
        + sky_specular(sky_map, sky_sampler, frame.sky.y, frame.sky.x, irradiance, roughness, normal, to_eye);
    return sun + sky;
}

struct BackdropOut {
    @builtin(position) clip: vec4f,
    /// Where on the screen, in clip space, so the direction can be found per pixel.
    @location(0) ndc: vec2f,
}

/// The backdrop: one triangle over the whole screen, drawn first and behind everything.
@vertex
fn backdrop_vs(@builtin(vertex_index) index: u32) -> BackdropOut {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: BackdropOut;
    out.ndc = corner * 2.0 - 1.0;
    out.clip = vec4f(out.ndc, 1.0, 1.0);
    return out;
}

/// The sky behind everything: its map along each pixel's direction, and the sun's disc over it,
/// which glows (its alpha) for bloom.
@fragment
fn backdrop_fs(input: BackdropOut) -> @location(0) vec4f {
    let far = frame.inverse_view_proj * vec4f(input.ndc, 1.0, 1.0);
    let dir = normalize(far.xyz / far.w - frame.eye.xyz);
    let sky = textureSampleLevel(sky_map, sky_sampler, dir, 0.0).rgb;
    // The disc, its edge softened over a few hundredths of its radius.
    let edge = 1.0 - frame.sun.w;
    let disc = smoothstep(frame.sun.w - edge * 0.1, frame.sun.w + edge * 0.1, dot(dir, frame.sun.xyz));
    return vec4f(mix(sky, frame.sun_disc.rgb, disc), disc);
}
