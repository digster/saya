// Point lights on a standard surface (saya-wgsl's library, mounted at `package::wgsl`; graphics
// library plan, checkpoint 1, moved here from Rubirium's frame shader).
//
// A point light is where it is and how far it reaches (`place`: xyz, w), and its colour times its
// intensity. Its light falls off as three's does for a physically correct light (decay 2): the
// inverse square of the distance, cut smoothly to nothing at its reach. A renderer keeps its
// point lights in its own block and loops over them, calling `point_light` for each that shines.

import super::lighting::direct_standard;

/// The way from `world` toward a point light at `place` (xyz, reaching w), and how much of its
/// light gets there (three's `getDistanceAttenuation`, decay 2).
fn point_ray(place: vec4f, world: vec3f) -> vec4f {
    let offset = place.xyz - world;
    let distance = length(offset);
    let cut = saturate(1.0 - pow(distance / max(place.w, 1e-6), 4.0));
    let falloff = cut * cut / max(distance * distance, 0.01);
    return vec4f(offset / max(distance, 1e-6), falloff);
}

/// One point light at `place` (xyz, reaching w) of `color` (its colour times its intensity) on a
/// standard surface (Lambert and GGX, as three lights every standard material by it).
fn point_light(
    albedo: vec3f,
    roughness: f32,
    normal: vec3f,
    world: vec3f,
    to_eye: vec3f,
    place: vec4f,
    color: vec3f,
) -> vec3f {
    let ray = point_ray(place, world);
    return direct_standard(albedo, roughness, normal, ray.xyz, to_eye, color * ray.w);
}
