// Tone mapping: from the scene's linear light, which may be far brighter than 1, to what a
// display can show (saya-wgsl's library, mounted at `package::wgsl`).
//
// AgX, exactly as three.js computes it (`agxToneMapping` in ToneMappingFunctions.js), so the lab's
// looks, tuned under three's AgX, keep their colours: into Rec. 2020, through AgX's inset matrix
// and a log2 encoding between −12.47 and +4.03 EV, its sigmoid's polynomial, the outset matrix,
// a 2.2 gamma back to linear, and into sRGB's primaries. The surface's sRGB format then encodes it.

/// Linear sRGB primaries to linear Rec. 2020, and back (three's constants, by columns).
const LINEAR_SRGB_TO_LINEAR_REC2020: mat3x3f = mat3x3f(
    vec3f(0.6274, 0.0691, 0.0164),
    vec3f(0.3293, 0.9195, 0.0880),
    vec3f(0.0433, 0.0113, 0.8956),
);
const LINEAR_REC2020_TO_LINEAR_SRGB: mat3x3f = mat3x3f(
    vec3f(1.6605, -0.1246, -0.0182),
    vec3f(-0.5876, 1.1329, -0.1006),
    vec3f(-0.0728, -0.0083, 1.1187),
);

const AGX_INSET: mat3x3f = mat3x3f(
    vec3f(0.856627153315983, 0.137318972929847, 0.11189821299995),
    vec3f(0.0951212405381588, 0.761241990602591, 0.0767994186031903),
    vec3f(0.0482516061458583, 0.101439036467562, 0.811302368396859),
);
const AGX_OUTSET: mat3x3f = mat3x3f(
    vec3f(1.1271005818144368, -0.1413297634984383, -0.14132976349843826),
    vec3f(-0.11060664309660323, 1.157823702216272, -0.11060664309660294),
    vec3f(-0.016493938717834573, -0.016493938717834257, 1.2519364065950405),
);
const AGX_MIN_EV: f32 = -12.47393;
const AGX_MAX_EV: f32 = 4.026069;

/// AgX's default contrast curve, as a sixth-order polynomial.
fn agx_contrast(x: vec3f) -> vec3f {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2
        + 0.1191 * x - vec3f(0.00232);
}

/// `color` (linear sRGB, any brightness) times `exposure`, tone mapped to 0..1 linear sRGB.
fn agx(color: vec3f, exposure: f32) -> vec3f {
    var tone = LINEAR_SRGB_TO_LINEAR_REC2020 * (color * exposure);
    tone = AGX_INSET * tone;
    tone = max(tone, vec3f(1e-10));
    tone = log2(tone);
    tone = clamp((tone - AGX_MIN_EV) / (AGX_MAX_EV - AGX_MIN_EV), vec3f(0.0), vec3f(1.0));
    tone = agx_contrast(tone);
    tone = AGX_OUTSET * tone;
    tone = pow(max(vec3f(0.0), tone), vec3f(2.2));
    tone = LINEAR_REC2020_TO_LINEAR_SRGB * tone;
    return clamp(tone, vec3f(0.0), vec3f(1.0));
}
