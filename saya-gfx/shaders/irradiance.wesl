// A sky's irradiance as nine numbers (saya-gfx's `SkyLight`; graphics library plan, checkpoint 2,
// moved here from Rubirium's renderer): its spherical-harmonic projection up to the second band,
// convolved with a cosine lobe (Ramamoorthi and Hanrahan), so a surface facing n gathers
// Σ c_k Y_k(n) of light (saya-wgsl's `sky_light::sh_irradiance`). Run once, when the sky is
// painted, over a small mip of its cube map: each of 64 threads sums a share of the texels,
// weighted by the solid angle each covers, then the first adds the shares up.

import package::wgsl::cube::face_direction;

@group(0) @binding(0) var sky_faces: texture_2d_array<f32>;
@group(0) @binding(1) var<storage, read_write> coefficients: array<vec4f, 9>;

const THREADS: u32 = 64u;
const PI: f32 = 3.141592653589793;

var<workgroup> shares: array<array<vec3f, 9>, 64>;

/// The nine basis functions at direction d (`sh_irradiance` evaluates the same ones).
fn basis(d: vec3f) -> array<f32, 9> {
    return array<f32, 9>(
        0.282095,
        0.488603 * d.y,
        0.488603 * d.z,
        0.488603 * d.x,
        1.092548 * d.x * d.y,
        1.092548 * d.y * d.z,
        0.315392 * (3.0 * d.z * d.z - 1.0),
        1.092548 * d.x * d.z,
        0.546274 * (d.x * d.x - d.y * d.y),
    );
}

@compute @workgroup_size(64)
fn main(@builtin(local_invocation_index) thread: u32) {
    let size = textureDimensions(sky_faces).x;
    let per_face = size * size;
    var sum: array<vec3f, 9>;
    for (var k = 0u; k < 9u; k++) {
        sum[k] = vec3f(0.0);
    }
    for (var t = thread; t < 6u * per_face; t += THREADS) {
        let face = t / per_face;
        let x = (t % per_face) % size;
        let y = (t % per_face) / size;
        let at = vec2f(f32(x) + 0.5, f32(y) + 0.5);
        let d = face_direction(face, at, f32(size));
        // The solid angle of the texel: a face's 2 × 2 square seen from the cube's middle.
        let u = at.x / f32(size) * 2.0 - 1.0;
        let v = at.y / f32(size) * 2.0 - 1.0;
        let weight = 4.0 / (f32(per_face) * pow(1.0 + u * u + v * v, 1.5));
        let radiance = textureLoad(sky_faces, vec2u(x, y), face, 0).rgb * weight;
        let y_k = basis(d);
        for (var k = 0u; k < 9u; k++) {
            sum[k] += radiance * y_k[k];
        }
    }
    shares[thread] = sum;
    workgroupBarrier();
    if (thread == 0u) {
        // The cosine lobe's convolution, band by band: π, 2π/3, π/4.
        let band = array<f32, 9>(PI, 2.0 * PI / 3.0, 2.0 * PI / 3.0, 2.0 * PI / 3.0, PI / 4.0, PI / 4.0, PI / 4.0, PI / 4.0, PI / 4.0);
        for (var k = 0u; k < 9u; k++) {
            var total = vec3f(0.0);
            for (var i = 0u; i < THREADS; i++) {
                total += shares[i][k];
            }
            coefficients[k] = vec4f(total * band[k], 0.0);
        }
    }
}
