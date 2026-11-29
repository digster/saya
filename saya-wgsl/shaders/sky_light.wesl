// A sky's light on a standard surface (saya-wgsl's library, mounted at `package::wgsl`; graphics
// library plan, checkpoint 2, moved here from Rubirium's frame shader): three.js's
// `scene.environment`, as saya-gfx's `SkyLight` prepares it. Nine numbers sum up the diffuse
// light (the sky's irradiance as spherical harmonics, in place of three's roughest PMREM level),
// and the sky's cube map with a box-filtered mip chain gives the reflections (in place of three's
// GGX-filtered PMREM).
//
// A renderer binds the map, its sampler and the nine numbers itself, and passes them in with the
// light's strength: `sky_diffuse` and `sky_specular` take the irradiance already worked out (by
// `sh_irradiance`, times the strength), so a surface reads the nine numbers once for both.

const INVERSE_PI: f32 = 0.3183098861837907;

/// The sky's irradiance on a surface facing `n` (world, unit), from its nine numbers: three's
/// `iblIrradiance` (its environment's roughest level × π), never below zero. Times the light's
/// strength, it's what `sky_diffuse` and `sky_specular` take.
fn sh_irradiance(sh: array<vec4f, 9>, n: vec3f) -> vec3f {
    let e = sh[0].rgb * 0.282095
        + sh[1].rgb * (0.488603 * n.y)
        + sh[2].rgb * (0.488603 * n.z)
        + sh[3].rgb * (0.488603 * n.x)
        + sh[4].rgb * (1.092548 * n.x * n.y)
        + sh[5].rgb * (1.092548 * n.y * n.z)
        + sh[6].rgb * (0.315392 * (3.0 * n.z * n.z - 1.0))
        + sh[7].rgb * (1.092548 * n.x * n.z)
        + sh[8].rgb * (0.546274 * (n.x * n.x - n.y * n.y));
    return max(e, vec3f(0.0));
}

/// three's split-sum environment BRDF (its `DFGApprox`): a dielectric's reflectance seen at
/// `dot_nv` through `roughness`, as scale and bias of F0.
fn environment_brdf(roughness: f32, dot_nv: f32) -> vec2f {
    let c0 = vec4f(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4f(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * dot_nv)) * r.x + r.y;
    return vec2f(-1.04, 1.04) * a004 + r.zw;
}

/// The mip of a sky map with `levels` levels that a reflection through `roughness` reads: three's
/// `roughnessToMip` (its PMREM's levels by face size, the roughest two blurred further at 16),
/// mapped onto the map's box-filtered chain (level 0 its full size).
fn environment_lod(roughness: f32, levels: f32) -> f32 {
    var mip: f32;
    if (roughness >= 0.8) {
        mip = -2.0 + (1.0 - roughness) * 5.0;
    } else if (roughness >= 0.4) {
        mip = -1.0 + (0.8 - roughness) * 7.5;
    } else if (roughness >= 0.305) {
        mip = 2.0 + (0.4 - roughness) / 0.095;
    } else if (roughness >= 0.21) {
        mip = 3.0 + (0.305 - roughness) / 0.095;
    } else {
        mip = -2.0 * log2(1.16 * roughness);
    }
    // Sizes from 16 up are the map's own levels; three's blurrier ones below 16 run on down the
    // chain to its last texel.
    let top = levels - 1.0;
    var lod = top - mip;
    if (mip < 4.0) {
        lod = (top - 4.0) + (4.0 - mip) * (4.0 / 6.0);
    }
    return clamp(lod, 0.0, top);
}

/// What the sky reflects off a dielectric surface (F0 0.04): its blurred radiance along the
/// reflection, read from `map` (with `levels` mips) and scaled by `strength`, and the light
/// scattered more than once, from `irradiance` (three's `PhysicalLightingModel`'s indirect
/// specular with multiple scattering).
fn sky_specular(
    map: texture_cube<f32>,
    map_sampler: sampler,
    levels: f32,
    strength: f32,
    irradiance: vec3f,
    roughness: f32,
    normal: vec3f,
    to_eye: vec3f,
) -> vec3f {
    let r = max(roughness, 0.0525);
    let dot_nv = clamp(dot(normal, to_eye), 0.0, 1.0);
    let reflected = normalize(mix(reflect(-to_eye, normal), normal, r * r * r * r));
    let radiance = textureSampleLevel(map, map_sampler, reflected, environment_lod(r, levels)).rgb
        * strength;
    let ab = environment_brdf(r, dot_nv);
    let f0 = vec3f(0.04);
    let fss_ess = f0 * ab.x + vec3f(ab.y);
    let ems = 1.0 - (ab.x + ab.y);
    let f_avg = f0 + (1.0 - f0) / 21.0;
    let fms = fss_ess * f_avg / (1.0 - ems * f_avg);
    return radiance * fss_ess + fms * ems * irradiance * INVERSE_PI;
}

/// What the sky lights of a surface's colour `albedo` from `irradiance` (three's indirect
/// diffuse: the albedo times the irradiance over π, less what the surface reflects).
fn sky_diffuse(albedo: vec3f, roughness: f32, normal: vec3f, to_eye: vec3f, irradiance: vec3f) -> vec3f {
    let r = max(roughness, 0.0525);
    let ab = environment_brdf(r, clamp(dot(normal, to_eye), 0.0, 1.0));
    let f0 = vec3f(0.04);
    let fss_ess = f0 * ab.x + vec3f(ab.y);
    let ems = 1.0 - (ab.x + ab.y);
    let f_avg = f0 + (1.0 - f0) / 21.0;
    let fms = fss_ess * f_avg / (1.0 - ems * f_avg);
    return albedo * (1.0 - (fss_ess + fms * ems)) * irradiance * INVERSE_PI;
}
