//! The example's look: every number that's a matter of taste, in one place. A real project would
//! load these from its own settings (Rubirium's content files); the example keeps them as
//! constants so a reader sees the whole look at once.

use saya_post::post::{Bloom, DepthOfField, Occlusion, PostSettings};

/// Toward the sun, before it's made unit length: low (about 23° up), from the left and in front
/// of the camera's first view, so the lit side of the box faces the camera, its shadow falls long
/// to the right, and a camera low on the far side can see the sun itself.
pub const SUN_TOWARD: [f32; 3] = [-0.70, 0.36, 0.45];
/// The sun's light: its colour times its intensity (three's units for a directional light).
/// Several times the sky's, as outdoors, so its shadows read.
pub const SUN_COLOR: [f32; 3] = [6.0, 5.6, 5.0];
/// The sun's disc as the backdrop draws it: its angular radius (radians) and its radiance. Its
/// light on the scene is the directional light; the disc is what bloom glows round.
pub const SUN_RADIUS: f32 = 0.025;
pub const SUN_RADIANCE: [f32; 3] = [40.0, 36.0, 30.0];

/// The sky's colours, linear: straight up, at the horizon, and the ground below it.
pub const ZENITH: [f32; 3] = [0.16, 0.30, 0.62];
pub const HORIZON: [f32; 3] = [0.72, 0.80, 0.90];
pub const GROUND: [f32; 3] = [0.40, 0.39, 0.37];
/// How strongly the sky lights the scene (three's `environmentIntensity`).
pub const SKY_LIGHT: f32 = 0.7;
/// The sky's cube map: texels along a face's side (its mip chain runs down to one texel).
pub const SKY_SIZE: u32 = 128;

/// The most pixels a point is drawn with: enough for a sharp edge on a phone's or a Mac's screen,
/// no more (a 3× phone draws at 2×).
pub const MAX_PIXEL_RATIO: f64 = 2.0;

/// The output pass's exposure (1 leaves the light as it is).
pub const EXPOSURE: f32 = 1.0;
/// The shadow map's texels a side, and the soft filter's radius in texels.
pub const SHADOW_MAP_SIZE: u32 = 2048;
pub const SHADOW_FILTER_TEXELS: f32 = 2.0;

/// Where the camera opens, and what it orbits: the box's middle.
pub const OPENING_EYE: [f32; 3] = [3.5, 2.5, 4.0];
pub const TARGET: [f32; 3] = [0.0, 0.5, 0.0];
/// How near and far the camera may come, from what it orbits.
pub const NEAREST: f32 = 1.8;
pub const FARTHEST: f32 = 14.0;

/// The boulder (`assets/boulder.glb`, graphics library plan, checkpoint 5): where it rests on the
/// floor, beside the box and toward the camera's first view, how far it's turned about its
/// upright (radians), and its size.
pub const BOULDER_AT: [f32; 3] = [1.15, 0.0, 0.85];
pub const BOULDER_TURN: f32 = 0.6;
pub const BOULDER_SCALE: f32 = 1.0;

/// Far boulders, drawn as far cards (the same model baked once into an atlas of views): each at
/// (x, z) on the floor, its size and its turn. Out toward the floor's edges, where a full model
/// would cost more than it shows.
pub const FAR_BOULDERS: [[f32; 4]; 4] = [
    [-4.4, -3.6, 1.6, 0.3],
    [3.9, -4.6, 2.1, 1.7],
    [-4.9, 2.6, 1.3, 2.9],
    [1.2, -5.2, 1.1, 4.1],
];

/// Motes: soft glowing sprites drifting over the floor round the box (saya-gfx's sprite
/// batches). How many, how high they float (their lowest and how far they bob), how far out they
/// circle, how fast they go round (radians a second), how big they are (across, in world units),
/// their light (linear HDR, which blooms) and how opaque at their middle.
pub const MOTES: usize = 14;
pub const MOTE_HEIGHT: [f32; 2] = [0.35, 0.5];
pub const MOTE_ORBIT: [f32; 2] = [1.1, 2.6];
pub const MOTE_SPEED: f32 = 0.25;
pub const MOTE_SIZE: f32 = 0.09;
pub const MOTE_LIGHT: [f32; 3] = [3.2, 2.4, 0.9];
pub const MOTE_OPACITY: f32 = 0.9;

/// The post-processing, at Rubirium's high tier's values where the scene's scale allows: soft
/// occlusion in the creases, bloom round what glows (the sun's disc), TRAA, and depth of field
/// focused on the box, softening what's far behind it.
pub const POST: PostSettings = PostSettings {
    occlusion: Some(Occlusion {
        radius: 0.4,
        resolution: 1.0,
        samples: 16,
        scale: 1.0,
        thickness: 1.0,
    }),
    bloom: Some(Bloom {
        threshold: 0.1,
        strength: 0.6,
        radius: 0.5,
    }),
    traa: true,
    depth_of_field: Some(DepthOfField {
        focus_range: 3.0,
        bokeh: 2.0,
    }),
};
