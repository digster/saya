// Noise for shaders (saya-wgsl's library, mounted at `package::wgsl`).
//
// MaterialX's Perlin noise, as three.js's TSL carries it (`mx_noise_float`, `mx_fractal_noise_float`
// in MaterialXNodes / mx_noise.js), so a sky or a ground painted with it in the old renderer gets
// the same pattern here: Bob Jenkins' lookup3 final mix as the lattice hash, Perlin's improved
// gradients and fade curve, and MaterialX's 3D scale of 0.982.

fn mx_rotl32(x: u32, k: u32) -> u32 {
    return (x << k) | (x >> (32u - k));
}

/// lookup3's `final(a, b, c)`: mixes three words into the last (MaterialX's `mx_bjfinal`).
fn mx_bjfinal(a_in: u32, b_in: u32, c_in: u32) -> u32 {
    var a = a_in;
    var b = b_in;
    var c = c_in;
    c ^= b; c -= mx_rotl32(b, 14u);
    a ^= c; a -= mx_rotl32(c, 11u);
    b ^= a; b -= mx_rotl32(a, 25u);
    c ^= b; c -= mx_rotl32(b, 16u);
    a ^= c; a -= mx_rotl32(c, 4u);
    b ^= a; b -= mx_rotl32(a, 14u);
    c ^= b; c -= mx_rotl32(b, 24u);
    return c;
}

/// lookup3's `mix(a, b, c)` (MaterialX's `mx_bjmix`): stirs three words together.
fn mx_bjmix(a_in: u32, b_in: u32, c_in: u32) -> vec3u {
    var a = a_in;
    var b = b_in;
    var c = c_in;
    a -= c; a ^= mx_rotl32(c, 4u); c += b;
    b -= a; b ^= mx_rotl32(a, 6u); a += c;
    c -= b; c ^= mx_rotl32(b, 8u); b += a;
    a -= c; a ^= mx_rotl32(c, 16u); c += b;
    b -= a; b ^= mx_rotl32(a, 19u); a += c;
    c -= b; c ^= mx_rotl32(b, 4u); b += a;
    return vec3u(a, b, c);
}

/// lookup3's hash of three words (MaterialX's `mx_hash_int` of three ints).
fn mx_hash_int3(x: i32, y: i32, z: i32) -> u32 {
    let start = 0xdeadbeefu + (3u << 2u) + 13u;
    var a = start + bitcast<u32>(x);
    var b = start + bitcast<u32>(y);
    var c = start + bitcast<u32>(z);
    c ^= b; c -= mx_rotl32(b, 14u);
    a ^= c; a -= mx_rotl32(c, 11u);
    b ^= a; b -= mx_rotl32(a, 25u);
    c ^= b; c -= mx_rotl32(b, 16u);
    a ^= c; a -= mx_rotl32(c, 4u);
    b ^= a; b -= mx_rotl32(a, 14u);
    c ^= b; c -= mx_rotl32(b, 24u);
    return c;
}

/// Perlin's improved fade curve: 6t⁵ − 15t⁴ + 10t³.
fn mx_fade(t: f32) -> f32 {
    return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}

/// One of Perlin's twelve gradients (of sixteen, four repeated), picked by `hash`, dotted with
/// the offset from its lattice point.
fn mx_gradient(hash: u32, x: f32, y: f32, z: f32) -> f32 {
    let h = hash & 15u;
    let u = select(y, x, h < 8u);
    let v = select(select(z, x, h == 12u || h == 14u), y, h < 4u);
    return select(u, -u, (h & 1u) != 0u) + select(v, -v, (h & 2u) != 0u);
}

/// MaterialX's 3D Perlin noise at `p`: roughly −1 to 1, 0 on the lattice.
fn mx_perlin_noise(p: vec3f) -> f32 {
    let cell = floor(p);
    let f = p - cell;
    let i = vec3i(cell);
    let u = mx_fade(f.x);
    let v = mx_fade(f.y);
    let w = mx_fade(f.z);
    let n000 = mx_gradient(mx_hash_int3(i.x, i.y, i.z), f.x, f.y, f.z);
    let n100 = mx_gradient(mx_hash_int3(i.x + 1, i.y, i.z), f.x - 1.0, f.y, f.z);
    let n010 = mx_gradient(mx_hash_int3(i.x, i.y + 1, i.z), f.x, f.y - 1.0, f.z);
    let n110 = mx_gradient(mx_hash_int3(i.x + 1, i.y + 1, i.z), f.x - 1.0, f.y - 1.0, f.z);
    let n001 = mx_gradient(mx_hash_int3(i.x, i.y, i.z + 1), f.x, f.y, f.z - 1.0);
    let n101 = mx_gradient(mx_hash_int3(i.x + 1, i.y, i.z + 1), f.x - 1.0, f.y, f.z - 1.0);
    let n011 = mx_gradient(mx_hash_int3(i.x, i.y + 1, i.z + 1), f.x, f.y - 1.0, f.z - 1.0);
    let n111 = mx_gradient(mx_hash_int3(i.x + 1, i.y + 1, i.z + 1), f.x - 1.0, f.y - 1.0, f.z - 1.0);
    let s1 = 1.0 - u;
    let t1 = 1.0 - v;
    let r1 = 1.0 - w;
    let near = t1 * (n000 * s1 + n100 * u) + v * (n010 * s1 + n110 * u);
    let far = t1 * (n001 * s1 + n101 * u) + v * (n011 * s1 + n111 * u);
    return 0.982 * (r1 * near + w * far);
}

/// lookup3's hash of two words (MaterialX's `mx_hash_int` of two ints): the third word stays at
/// the start value.
fn mx_hash_int2(x: i32, y: i32) -> u32 {
    let start = 0xdeadbeefu + (2u << 2u) + 13u;
    return mx_bjfinal(start + bitcast<u32>(x), start + bitcast<u32>(y), start);
}

/// One of MaterialX's eight 2D gradients, picked by `hash`, dotted with the offset from its
/// lattice point (`mx_gradient_float` of two coordinates).
fn mx_gradient2(hash: u32, x: f32, y: f32) -> f32 {
    let h = hash & 7u;
    let u = select(y, x, h < 4u);
    let v = 2.0 * select(x, y, h < 4u);
    return select(u, -u, (h & 1u) != 0u) + select(v, -v, (h & 2u) != 0u);
}

/// MaterialX's 2D Perlin noise at `p` (`mx_noise_float` of a vec2): roughly −1 to 1, 0 on the
/// lattice, scaled by MaterialX's 2D 0.6616.
fn mx_perlin_noise_2d(p: vec2f) -> f32 {
    let cell = floor(p);
    let f = p - cell;
    let i = vec2i(cell);
    let u = mx_fade(f.x);
    let v = mx_fade(f.y);
    let n00 = mx_gradient2(mx_hash_int2(i.x, i.y), f.x, f.y);
    let n10 = mx_gradient2(mx_hash_int2(i.x + 1, i.y), f.x - 1.0, f.y);
    let n01 = mx_gradient2(mx_hash_int2(i.x, i.y + 1), f.x, f.y - 1.0);
    let n11 = mx_gradient2(mx_hash_int2(i.x + 1, i.y + 1), f.x - 1.0, f.y - 1.0);
    let s1 = 1.0 - u;
    return 0.6616 * ((1.0 - v) * (n00 * s1 + n10 * u) + v * (n01 * s1 + n11 * u));
}

/// `octaves` of Perlin noise, each `lacunarity` times finer and `diminish` times fainter.
fn mx_fractal_noise(p: vec3f, octaves: i32, lacunarity: f32, diminish: f32) -> f32 {
    var result = 0.0;
    var amplitude = 1.0;
    var at = p;
    for (var octave = 0; octave < octaves; octave++) {
        result += amplitude * mx_perlin_noise(at);
        amplitude *= diminish;
        at *= lacunarity;
    }
    return result;
}

/// lookup3's hash of three words as a number from 0 to 1 (MaterialX's `mx_bits_to_01`).
fn mx_bits_to_01(bits: u32) -> f32 {
    return f32(bits) / 4294967295.0;
}

/// MaterialX's 2D Worley (cellular) noise at `p`, as three.js's `mx_worley_noise_vec2` draws it:
/// the distances to the nearest feature point (x) and the second nearest (y), over the 3 × 3
/// cells round `p`, each cell's point jittered by `jitter` (1 anywhere in the cell).
///
/// Mind the metric: three's wrapper always asks for MaterialX's metric 1, so these are the
/// **squared** distances, and every threshold the lab tuned against them is too.
fn mx_worley_noise_vec2(p: vec2f, jitter: f32) -> vec2f {
    let cell = vec2i(floor(p));
    let local = p - floor(p);
    var nearest = vec2f(1e6, 1e6);
    // x outer, y inner, and only a strictly nearer point replaces one: three's order, so a tie
    // goes the same way.
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            let at = cell + vec2i(x, y);
            let jittered = vec2f(
                mx_bits_to_01(mx_hash_int3(at.x, at.y, 0)),
                mx_bits_to_01(mx_hash_int3(at.x, at.y, 1)),
            );
            let offset = (jittered - 0.5) * jitter + 0.5;
            let diff = vec2f(f32(x), f32(y)) + offset - local;
            let distance = dot(diff, diff);
            if (distance < nearest.x) {
                nearest.y = nearest.x;
                nearest.x = distance;
            } else if (distance < nearest.y) {
                nearest.y = distance;
            }
        }
    }
    return nearest;
}

/// MaterialX's 3D cell noise (three's `mx_cell_noise_float` of a vec3): one number from 0 to 1
/// per unit cell.
fn mx_cell_noise_float(p: vec3f) -> f32 {
    let cell = vec3i(floor(p));
    return mx_bits_to_01(mx_hash_int3(cell.x, cell.y, cell.z));
}

/// MaterialX's 3D vector cell noise (three's `mx_cell_noise_vec3` of a vec3): three numbers from 0
/// to 1 per unit cell, from lookup3's mix then its final, as MaterialX hashes four words.
fn mx_cell_noise_vec3(p: vec3f) -> vec3f {
    let cell = vec3i(floor(p));
    let seed = 0xdeadbeefu + (4u << 2u) + 13u;
    let mixed = mx_bjmix(seed + bitcast<u32>(cell.x), seed + bitcast<u32>(cell.y), seed + bitcast<u32>(cell.z));
    return vec3f(
        mx_bits_to_01(mx_bjfinal(mixed.x, mixed.y, mixed.z)),
        mx_bits_to_01(mx_bjfinal(mixed.x + 1u, mixed.y, mixed.z)),
        mx_bits_to_01(mx_bjfinal(mixed.x + 2u, mixed.y, mixed.z)),
    );
}
