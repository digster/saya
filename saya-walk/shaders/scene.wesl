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
import package::wgsl::lights::spot_light;
import package::wgsl::shadows::{Cascades, cascaded_lit, pixel_angle};
import package::wgsl::fog::{fog_amount, fogged};
import package::wgsl::facets::facet_normal;
import package::wgsl::sky_light::{sh_irradiance, sky_diffuse, sky_specular};
import package::wgsl::transforms::{Instance, instance_model, transform_normal};
import package::wgsl::skin::{SkinVertex, SkinnedInstance, skin_matrix, skinned_model};

struct Frame {
    /// World to clip space: the camera's projection (jittered, for TRAA) times its view.
    view_proj: mat4x4f,
    /// Its inverse, from the screen back into the world (the backdrop's directions).
    inverse_view_proj: mat4x4f,
    /// xyz: the eye, in world space; w: 1 where surfaces are drawn as facets.
    eye: vec4f,
    /// xyz: which way the camera looks: how far along it a point is picks its shadow's cascade.
    forward: vec4f,
    /// xyz: the unit vector toward the sun; w: the cosine of its disc's angular radius.
    sun: vec4f,
    /// rgb: the sun's light, its colour times its intensity.
    sun_color: vec4f,
    /// rgb: the sun's disc as the backdrop draws it.
    sun_disc: vec4f,
    /// x: the sky's light's strength (0 until its map is prepared); y: its map's mip levels.
    sky: vec4f,
    /// x: the fog's thickness per metre at the ground; y: how fast it thins with height; z: the
    /// ground's height.
    fog: vec4f,
    /// rgb: the fog's colour.
    fog_color: vec4f,
    /// The lamp's spot light: xyz where it is, w how far it reaches; xyz which way it's aimed, w
    /// the cosine of its cone's outer angle; rgb its colour times its intensity, w the cosine of
    /// its cone's inner angle.
    lamp_place: vec4f,
    lamp_aim: vec4f,
    lamp_color: vec4f,
    /// The sun's cascades (saya-gfx's `CascadeBlock`): one layer of the shadow maps each.
    cascades: Cascades,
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

/// The figures' joints' matrices (saya-gfx's `JointBuffer`, `src/figures.rs`), every figure's end
/// to end: group 2 beside a material's group 1.
@group(2) @binding(0) var<storage, read> joints: array<mat4x4f>;

/// A copy of a figure's mesh (the additions plan, checkpoint 10): each vertex moved by its joints
/// (saya-wgsl's `skin`), then placed by the copy's transform, and textured as a material is.
@vertex
fn skinned_vs(vertex: MeshIn, instance: SkinnedInstance, skin: SkinVertex) -> TexturedOut {
    let first = instance.joints.x;
    let bind = skin_matrix(
        joints[first + skin.joints.x],
        joints[first + skin.joints.y],
        joints[first + skin.joints.z],
        joints[first + skin.joints.w],
        skin.weights,
    );
    let model = skinned_model(instance) * bind;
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
    var normal = surface_normal(input.world, normalize(input.normal));
    let color = material.base_color * input.color * texel;
    if (material.params.y > 0.0 && color.a < material.params.y) {
        discard;
    }
    if (!front) {
        normal = -normal;
    }
    let lit = lit_surface(input.world, normal, color.rgb, material.params.x, input.clip.xy)
        + material.emissive.rgb;
    return vec4f(with_fog(input.world, lit), select(0.0, color.a, material.params.z > 0.5));
}

@fragment
fn fs(input: VertexOut) -> @location(0) vec4f {
    let normal = surface_normal(input.world, normalize(input.normal));
    let lit = with_fog(input.world, lit_surface(input.world, normal, input.color.rgb, input.color.a, input.clip.xy));
    // Nothing on the box, the boulder or the floor glows.
    return vec4f(lit, 0.0);
}

/// A surface's light at `world` (its unit `normal`, its colour and roughness; `pixel` where on
/// the screen, for the shadow filter's reach): the sun's, through its shadow, and the sky's all
/// round, from the nine numbers and the map. The scene and the far cards share it.
fn lit_surface(world: vec3f, normal: vec3f, albedo: vec3f, roughness: f32, pixel: vec2f) -> vec3f {
    let to_eye = normalize(frame.eye.xyz - world);
    // Through the cascade that reaches as far along the camera's look as this point is.
    let distance = dot(world - frame.eye.xyz, frame.forward.xyz);
    let lit = cascaded_lit(
        shadow_maps,
        shadow_sampler,
        frame.cascades,
        0u,
        world,
        normal,
        distance,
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
    let lamp = spot_light(
        albedo,
        roughness,
        normal,
        world,
        to_eye,
        frame.lamp_place,
        frame.lamp_aim.xyz,
        vec2f(frame.lamp_aim.w, frame.lamp_color.w),
        frame.lamp_color.rgb,
    );
    let irradiance = sh_irradiance(sky_sh, normal) * frame.sky.x;
    let sky = sky_diffuse(albedo, roughness, normal, to_eye, irradiance)
        + sky_specular(sky_map, sky_sampler, frame.sky.y, frame.sky.x, irradiance, roughness, normal, to_eye);
    return sun + lamp + sky;
}

/// The normal a surface at `world` is lit by: its own (`normal`, unit length), or its face's
/// where the walk draws facets (G). A derivative: called where control flow is
/// uniform, before any `discard`.
fn surface_normal(world: vec3f, normal: vec3f) -> vec3f {
    let face = facet_normal(world, normal);
    return select(normal, face, frame.eye.w > 0.5);
}

/// `color` at `world` as the eye sees it through the walk's fog.
fn with_fog(world: vec3f, color: vec3f) -> vec3f {
    let amount = fog_amount(frame.eye.xyz, world, frame.fog.x, frame.fog.y, frame.fog.z);
    return fogged(color, frame.fog_color.rgb, amount);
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
