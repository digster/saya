// Fog (saya-wgsl's library, mounted at `package::wgsl`; the additions plan, checkpoint 7): the air
// between the eye and what it sees, thicker with distance and thinner with height, toward a colour
// (usually the sky's at the horizon), so a large world's edge fades into its sky.
//
// The fog's density falls off exponentially with height above `base`; how much of it a ray
// passes through is that density integrated along the ray, which has a closed form, so a fragment
// pays one exp for its fog whatever its distance:
//
//     let amount = fog_amount(eye, world, density, falloff, base);
//     colour = mix(colour, fog_colour, amount);

/// How much of what's at `world` the fog hides, seen from `eye`: 0 (none) to 1. `density` is the
/// fog's thickness per world unit at height `base`; `falloff` how fast it thins with height
/// above it (0 for fog alike at every height).
fn fog_amount(eye: vec3f, world: vec3f, density: f32, falloff: f32, base: f32) -> f32 {
    let ray = world - eye;
    let distance = length(ray);
    // The density's integral along the ray, as a share of its density at the eye: where the ray
    // rises or falls little, the density at the eye throughout.
    let change = falloff * ray.y;
    var along = 1.0;
    if (abs(change) > 1e-4) {
        along = (1.0 - exp(-change)) / change;
    }
    let thickness = density * exp(-falloff * (eye.y - base)) * along * distance;
    return 1.0 - exp(-max(thickness, 0.0));
}

/// `color` seen through fog of `amount` (from `fog_amount`) toward `fog_color`.
fn fogged(color: vec3f, fog_color: vec3f, amount: f32) -> vec3f {
    return mix(color, fog_color, clamp(amount, 0.0, 1.0));
}
