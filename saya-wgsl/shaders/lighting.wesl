// Lighting shared by every lit surface (saya-wgsl's library, mounted at `package::wgsl`).
//
// The terms follow three.js's physically based lighting model, which the lab's looks were tuned
// against, so the same numbers give the same light: a directional light's colour is its colour
// times its intensity, a surface takes `colour × N·L` of it, and a diffuse surface returns
// `albedo / π` of what it takes (three's `BRDF_Lambert`). Hemisphere light (the fill) is
// indirect light, mixed from ground to sky by how far the normal faces up, and lands through the
// same Lambert term.
//
// The specular term is three's GGX (`BRDF_GGX`: Schlick's Fresnel, the height-correlated Smith
// visibility and the GGX distribution), and a clearcoat is a second, smoother GGX lobe over the
// base, which takes away what its Fresnel reflects (`MeshPhysicalMaterial`). Shadows are a
// percentage-closer filter over a Vogel disc, as three's soft PCF shadows are.

const PI: f32 = 3.141592653589793;
const RECIPROCAL_PI: f32 = 0.3183098861837907;

/// three's `BRDF_Lambert`: the share of incoming light a matte surface sends to the eye.
fn brdf_lambert(albedo: vec3f) -> vec3f {
    return albedo * RECIPROCAL_PI;
}

/// The diffuse light from one directional light. `to_light` is the unit vector from the surface
/// toward the light; `light` is its colour times its intensity.
fn direct_diffuse(albedo: vec3f, normal: vec3f, to_light: vec3f, light: vec3f) -> vec3f {
    let irradiance = light * max(dot(normal, to_light), 0.0);
    return irradiance * brdf_lambert(albedo);
}

/// The diffuse light from a hemisphere light: `sky` overhead, `ground` below, each already
/// multiplied by the light's intensity, blended by how far `normal` faces `up` (three's
/// `getHemisphereLightIrradiance`).
fn hemisphere_diffuse(albedo: vec3f, normal: vec3f, up: vec3f, sky: vec3f, ground: vec3f) -> vec3f {
    let weight = 0.5 * dot(normal, up) + 0.5;
    return mix(ground, sky, weight) * brdf_lambert(albedo);
}

/// three keeps a surface's roughness above this: a perfect mirror's highlight is a single point.
const MIN_ROUGHNESS: f32 = 0.0525;

/// three's `F_Schlick`: the share of light reflected at `dot_vh`, from `f0` head-on to `f90` at a
/// grazing angle, with three's spherical-Gaussian approximation of the fifth power.
fn f_schlick(f0: vec3f, f90: f32, dot_vh: f32) -> vec3f {
    let fresnel = exp2((-5.55473 * dot_vh - 6.98316) * dot_vh);
    return f0 * (1.0 - fresnel) + vec3f(f90 * fresnel);
}

/// three's `V_GGX_SmithCorrelated`: how much of a microfacet surface is neither shadowed nor
/// masked, divided by the usual 4·N·L·N·V.
fn v_ggx_smith_correlated(alpha: f32, dot_nl: f32, dot_nv: f32) -> f32 {
    let a2 = alpha * alpha;
    let gv = dot_nl * sqrt(a2 + (1.0 - a2) * dot_nv * dot_nv);
    let gl = dot_nv * sqrt(a2 + (1.0 - a2) * dot_nl * dot_nl);
    return 0.5 / max(gv + gl, 1e-6);
}

/// three's `D_GGX`: the share of microfacets facing along the half vector.
fn d_ggx(alpha: f32, dot_nh: f32) -> f32 {
    let a2 = alpha * alpha;
    let denom = dot_nh * dot_nh * (a2 - 1.0) + 1.0;
    return RECIPROCAL_PI * a2 / (denom * denom);
}

/// three's `BRDF_GGX` for one light: `to_light` and `to_eye` unit vectors from the surface,
/// `f0` the colour reflected head-on (0.04 for plastic), `roughness` 0 to 1.
fn brdf_ggx(normal: vec3f, to_light: vec3f, to_eye: vec3f, f0: vec3f, roughness: f32) -> vec3f {
    let alpha = pow(max(roughness, MIN_ROUGHNESS), 2.0);
    let half_dir = normalize(to_light + to_eye);
    let dot_nl = clamp(dot(normal, to_light), 0.0, 1.0);
    let dot_nv = clamp(dot(normal, to_eye), 0.0, 1.0);
    let dot_nh = clamp(dot(normal, half_dir), 0.0, 1.0);
    let dot_vh = clamp(dot(to_eye, half_dir), 0.0, 1.0);
    let f = f_schlick(f0, 1.0, dot_vh);
    return f * v_ggx_smith_correlated(alpha, dot_nl, dot_nv) * d_ggx(alpha, dot_nh);
}

/// A dielectric surface (no metal) under one directional light: Lambert plus GGX, as three's
/// standard material lights it. `light` is the light's colour times its intensity, already
/// darkened by any shadow.
fn direct_standard(
    albedo: vec3f,
    roughness: f32,
    normal: vec3f,
    to_light: vec3f,
    to_eye: vec3f,
    light: vec3f,
) -> vec3f {
    let irradiance = light * max(dot(normal, to_light), 0.0);
    let specular = brdf_ggx(normal, to_light, to_eye, vec3f(0.04), roughness);
    return irradiance * (brdf_lambert(albedo) + specular);
}

/// What a clearcoat of `roughness` reflects of one directional light (before its strength).
fn direct_clearcoat(normal: vec3f, to_light: vec3f, to_eye: vec3f, light: vec3f, roughness: f32) -> vec3f {
    let irradiance = light * max(dot(normal, to_light), 0.0);
    return irradiance * brdf_ggx(normal, to_light, to_eye, vec3f(0.04), roughness);
}

/// The base layer under a clearcoat of `strength`: three's physical material takes away what the
/// coat's Fresnel reflects, then adds the coat's own reflection.
fn under_clearcoat(base: vec3f, coat: vec3f, strength: f32, normal: vec3f, to_eye: vec3f) -> vec3f {
    let fresnel = f_schlick(vec3f(0.04), 1.0, clamp(dot(normal, to_eye), 0.0, 1.0));
    return base * (vec3f(1.0) - strength * fresnel) + coat * strength;
}

/// The i-th of `count` points of a Vogel disc (a golden-angle spiral) of radius 1, turned by
/// `phi`: an even scatter of samples for a soft shadow's filter.
fn vogel_disk(i: u32, count: u32, phi: f32) -> vec2f {
    let golden_angle = 2.399963229728653;
    let r = sqrt((f32(i) + 0.5) / f32(count));
    let theta = f32(i) * golden_angle + phi;
    return vec2f(cos(theta), sin(theta)) * r;
}
