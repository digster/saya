//! The walk's look and feel: every number that's a matter of taste, in one place, as the
//! example keeps its own. The light is the example's; the camera is a walker's, and the floor is
//! wide enough to walk about on.

use saya_gfx::shadow::CascadeSettings;
use saya_post::post::{Bloom, Occlusion, PostSettings};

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

/// The fewest pixels a point [`MAX_PIXELS`] lowers the drawing to: one, never coarser than a plain
/// screen. A view past the budget even at one pixel a point (a big window, a whole 5K screen)
/// draws at one and asks more of the GPU, rather than blur.
pub const MIN_PIXEL_RATIO: f64 = 1.0;

/// The most pixels the drawing holds: where the view would pass them, it draws fewer pixels a
/// point (down to [`MIN_PIXEL_RATIO`]) and is stretched to the view (the additions plan,
/// checkpoint 12). A frame's cost goes with its pixels, everywhere it was measured.
///
/// On iOS a million. An iPad Air (A14) drew the walk in about 12 ms of GPU a million pixels: 50 ms
/// at its full 2× (3.9 million, 20 frames a second, nearly 30 ms of it the occlusion), 11.5 ms at
/// 1× (a steady 60, with room). A million keeps 60 there, and leaves a phone, fewer points on a
/// faster GPU, more of its sharpness (an iPhone of 402 × 874 points draws at 1.7×).
///
/// Elsewhere, a desktop's window and a page, two million. On an M4 Pro, in a window of 2304 × 1269
/// points: Safari drew the page at 2× (10.9 million pixels) in 60 ms a frame, the GPU busy the
/// whole second though the page's own script took under 1 ms of each, and at one pixel a point
/// (2.7 million) in a steady 16.7, about 14 ms of it the GPU's; the walk's own window drew at 2×
/// in 26 ms and at one pixel a point in a steady 16.6, about 8 ms the GPU's. Two million leaves
/// the walk's usual window (960 × 600 points) at 1.86×, where it has room. A page can't tell a
/// phone's GPU from a desktop's, so a phone's browser takes this number too.
#[cfg(target_os = "ios")]
pub const MAX_PIXELS: f64 = 1.0e6;
#[cfg(not(target_os = "ios"))]
pub const MAX_PIXELS: f64 = 2.0e6;

/// The output pass's exposure (1 leaves the light as it is).
pub const EXPOSURE: f32 = 1.0;
/// Each cascade's shadow map's texels a side, and the soft filter's radius in texels.
pub const SHADOW_MAP_SIZE: u32 = 2048;
pub const SHADOW_FILTER_TEXELS: f32 = 2.0;
/// The sun's cascades (the additions plan, checkpoint 7): three rings of the view, shadows out to
/// 70 m, the near rings thin, each blending into the next over its last sixth, and casters up to
/// 30 m above a ring still casting into it (the tallest tree is under 8).
pub const CASCADES: CascadeSettings = CascadeSettings {
    count: 3,
    reach: 70.0,
    split: 0.75,
    blend: 0.15,
    caster_reach: 30.0,
};

/// Fog (checkpoint 7): how thick it is at the ground (per metre), how fast it thins with height,
/// and its colour, the sky's at the horizon, so the yard's edge fades into the sky.
pub const FOG_DENSITY: f32 = 0.009;
pub const FOG_FALLOFF: f32 = 0.08;
pub const FOG_COLOR: [f32; 3] = [0.55, 0.62, 0.72];

/// Where the walker stands at the start (x, z on the floor), facing the box: turned a little to
/// the right (radians, positive to the left) and looking a little down.
pub const OPENING_AT: [f32; 2] = [1.5, 6.0];
pub const OPENING_YAW: f32 = 0.24;
pub const OPENING_PITCH: f32 = -0.12;
/// How high the walker's eye is, and their field of view (vertical, degrees).
pub const EYE_HEIGHT: f32 = 1.6;
pub const FIELD_OF_VIEW_DEG: f32 = 60.0;
/// The clip planes: near enough to walk up to the box, far enough for the floor's far corners.
pub const NEAR: f32 = 0.05;
pub const FAR: f32 = 200.0;
/// How far from the floor's middle the walker may go: short of its edge.
pub const BOUNDS: f32 = crate::scene::FLOOR_HALF - 0.5;
/// The camera following the walker: how far behind, how high above their feet it looks, how
/// far down at first (radians), and how long it takes to catch up about two thirds of the way.
pub const FOLLOW_DISTANCE: f32 = 6.0;
pub const FOLLOW_LOOK_HEIGHT: f32 = 1.0;
pub const FOLLOW_PITCH: f32 = -0.35;
pub const FOLLOW_LAG: f32 = 0.2;
/// The plan from above: how high it stands, and how many metres the drawing's height spans.
pub const ABOVE_HEIGHT: f32 = 40.0;
pub const ABOVE_SPAN: f32 = 16.0;
/// Walking and running, metres a second.
pub const WALK_SPEED: f32 = 2.5;
pub const RUN_SPEED: f32 = 6.0;
/// Turning: by the arrows (or Q and E) and a pad's right stick (radians a second at full tilt),
/// and by the mouse (radians a point it moves).
pub const KEY_TURN: f32 = 1.8;
pub const PAD_TURN: f32 = 2.4;
pub const MOUSE_TURN: f32 = 0.003;
/// On a phone: how far a walking finger moves from where it touched down for a whole stick's
/// lean (points), and how much more a looking finger turns than the mouse does for as far.
pub const TOUCH_STICK: f32 = 60.0;
pub const TOUCH_LOOK: f32 = 1.5;
/// How far a pad's stick may lean before it moves anything: a stick at rest seldom reads 0.
pub const PAD_DEAD_ZONE: f32 = 0.15;

/// The boulder (`assets/boulder.glb`, the example's): where it rests on the floor, beside the box
/// and toward the walker's first view, how far it's turned about its upright (radians), and its
/// size.
pub const BOULDER_AT: [f32; 3] = [1.15, 0.0, 0.85];
pub const BOULDER_TURN: f32 = 0.6;
pub const BOULDER_SCALE: f32 = 1.0;

/// Far boulders, drawn as far cards (the same model baked once into an atlas of views): each at
/// (x, z) on the floor, its size and its turn, spread over the floor for the walker to come up to.
pub const FAR_BOULDERS: [[f32; 4]; 8] = [
    [-15.4, -12.6, 3.2, 0.3],
    [13.6, -16.1, 4.2, 1.7],
    [-17.2, 9.1, 2.6, 2.9],
    [4.2, -30.0, 3.3, 4.1],
    [-33.2, -28.0, 4.8, 0.9],
    [36.7, -8.8, 3.6, 2.2],
    [28.0, 31.5, 4.0, 3.3],
    [-38.5, 26.2, 3.0, 5.0],
];

/// Boulders about the floor (the additions plan, checkpoint 4): copies of the boulder, each with a
/// place of its own (`src/things.rs`). How many, their size (smallest and largest), and how far
/// each keeps clear round it.
pub const SCATTERED_BOULDERS: usize = 260;
pub const SCATTERED_BOULDER_SIZE: [f32; 2] = [0.18, 0.55];
pub const BOULDER_ROOM: f32 = 0.4;
/// Where nothing is placed: round the box and the boulder beside it, round the opening place, and
/// along the way between, so the first view of the box stays open; and round each far boulder,
/// this many times its size.
pub const CLEAR_ROUND_BOX: f32 = 3.2;
pub const CLEAR_ROUND_OPENING: f32 = 2.2;
pub const CLEAR_ALONG_THE_WAY: f32 = 1.4;
pub const CLEAR_ROUND_FAR_BOULDERS: f32 = 0.9;
/// The scatter's seed: the same yard every run, on every platform.
pub const SCATTER_SEED: u64 = 0x5a7a_0007;

/// One of Kenney's models planted about the yard (the additions plan, checkpoint 6): its file
/// under `assets/`, how many copies, how tall each stands (smallest and largest, metres), and how
/// far each keeps clear round it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Planting {
    pub file: &'static str,
    pub count: usize,
    pub height: [f32; 2],
    pub room: f32,
}

const fn planting(file: &'static str, count: usize, height: [f32; 2], room: f32) -> Planting {
    Planting {
        file,
        count,
        height,
        room,
    }
}

/// What's planted: trees, rocks and stones, bushes, grass, flowers and mushrooms, logs and
/// stumps, from Kenney's Nature Kit.
pub const PLANTINGS: &[Planting] = &[
    planting("kenney/nature/tree_default.glb", 15, [3.5, 5.5], 1.0),
    planting("kenney/nature/tree_default_fall.glb", 12, [3.5, 5.5], 1.0),
    planting("kenney/nature/tree_oak.glb", 15, [3.0, 4.5], 1.0),
    planting("kenney/nature/tree_oak_dark.glb", 12, [3.0, 4.5], 1.0),
    planting("kenney/nature/tree_detailed.glb", 12, [3.5, 5.0], 1.0),
    planting("kenney/nature/tree_fat.glb", 12, [2.5, 3.5], 1.0),
    planting("kenney/nature/tree_tall.glb", 12, [4.5, 6.5], 0.9),
    planting("kenney/nature/tree_simple.glb", 12, [4.0, 6.0], 0.8),
    planting("kenney/nature/tree_pineDefaultA.glb", 15, [5.0, 7.0], 0.9),
    planting("kenney/nature/tree_pineRoundA.glb", 12, [4.0, 6.0], 0.9),
    planting(
        "kenney/nature/tree_pineTallA_detailed.glb",
        12,
        [5.5, 7.5],
        0.8,
    ),
    planting("kenney/nature/rock_largeA.glb", 12, [0.5, 0.9], 0.7),
    planting("kenney/nature/rock_largeB.glb", 12, [0.7, 1.2], 0.7),
    planting("kenney/nature/rock_tallA.glb", 9, [1.2, 2.0], 0.6),
    planting("kenney/nature/rock_smallA.glb", 18, [0.25, 0.45], 0.35),
    planting("kenney/nature/rock_smallFlatA.glb", 15, [0.08, 0.15], 0.35),
    planting("kenney/nature/stone_largeA.glb", 9, [0.5, 0.9], 0.7),
    planting("kenney/nature/stone_tallA.glb", 9, [1.0, 1.8], 0.6),
    planting("kenney/nature/plant_bush.glb", 24, [0.5, 0.8], 0.4),
    planting("kenney/nature/plant_bushLarge.glb", 18, [0.7, 1.1], 0.45),
    planting("kenney/nature/plant_bushDetailed.glb", 18, [0.8, 1.2], 0.45),
    planting("kenney/nature/grass_large.glb", 36, [0.35, 0.6], 0.3),
    planting("kenney/nature/flower_redA.glb", 24, [0.3, 0.45], 0.2),
    planting("kenney/nature/flower_yellowA.glb", 24, [0.3, 0.45], 0.2),
    planting("kenney/nature/mushroom_red.glb", 15, [0.18, 0.3], 0.2),
    planting("kenney/nature/mushroom_tanGroup.glb", 15, [0.2, 0.32], 0.2),
    planting("kenney/nature/log.glb", 12, [0.35, 0.5], 0.6),
    planting("kenney/nature/log_stack.glb", 6, [0.6, 0.9], 0.7),
    planting("kenney/nature/stump_round.glb", 15, [0.35, 0.5], 0.4),
];

/// The town (the additions plan, checkpoint 6): a small house of the Fantasy Town Kit's wall and
/// roof pieces and its props, each read from its own file. Where it stands on the floor (x, z),
/// its turn about the upright (radians: its front, +Z, toward the opening place), how many metres
/// a unit of the kit is, and how far round it the yard is kept clear.
pub const TOWN_AT: [f32; 2] = [8.0, -8.5];
pub const TOWN_TURN: f32 = -0.42;
pub const TOWN_SCALE: f32 = 2.2;
pub const CLEAR_ROUND_TOWN: f32 = 7.5;

/// One piece of the town: its file, its place in kit units (x, z, and its height for a roof),
/// and its turn in quarters (a wall stands on its cell's +X edge: one quarter puts it on −Z, two
/// on −X, three on +Z).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub file: &'static str,
    pub at: [f32; 3],
    pub quarters: u8,
}

const fn piece(file: &'static str, at: [f32; 3], quarters: u8) -> Piece {
    Piece { file, at, quarters }
}

/// The house at the back of its ground, two cells along x with its door to the front (+Z), and
/// its props before it and to its sides.
pub const TOWN: &[Piece] = &[
    piece("kenney/town/wall-door.glb", [-0.5, 0.0, -1.0], 3),
    piece("kenney/town/wall-window-glass.glb", [0.5, 0.0, -1.0], 3),
    piece("kenney/town/wall-window-shutters.glb", [0.5, 0.0, -1.0], 0),
    piece("kenney/town/wall-window-shutters.glb", [-0.5, 0.0, -1.0], 2),
    piece("kenney/town/wall.glb", [-0.5, 0.0, -1.0], 1),
    piece("kenney/town/wall-window-shutters.glb", [0.5, 0.0, -1.0], 1),
    piece("kenney/town/roof-gable.glb", [-0.5, 1.0, -1.0], 0),
    piece("kenney/town/roof-gable.glb", [0.5, 1.0, -1.0], 0),
    piece("kenney/town/chimney.glb", [0.5, 1.0, -1.0], 0),
    piece("kenney/town/fountain-round.glb", [0.0, 0.0, 1.4], 0),
    piece("kenney/town/stall-red.glb", [-2.0, 0.0, 0.2], 1),
    piece("kenney/town/stall-bench.glb", [-2.0, 0.0, 1.1], 0),
    piece("kenney/town/cart.glb", [2.0, 0.0, 0.0], 1),
    piece("kenney/town/wheel.glb", [2.3, 0.0, -0.9], 0),
    piece("kenney/town/lantern.glb", [-1.1, 0.0, -0.2], 0),
    piece("kenney/town/lantern.glb", [1.1, 0.0, -0.2], 0),
    piece("kenney/town/banner-red.glb", [-1.3, 0.0, -0.9], 0),
    piece("kenney/town/fence.glb", [-1.6, 0.0, 2.4], 1),
    piece("kenney/town/fence.glb", [1.6, 0.0, 2.4], 1),
    piece("kenney/town/hedge.glb", [-2.6, 0.0, -1.0], 0),
    piece("kenney/town/hedge.glb", [2.6, 0.0, -1.0], 0),
];

/// The ground (the additions plan, checkpoint 5): `assets/ground.jpg`, read by name at the start,
/// repeated every this many metres across the floor, its colour multiplied by this tint (linear
/// rgb) and its roughness (a).
pub const GROUND_PICTURE: &str = "ground.jpg";
pub const GROUND_TILE: f32 = 2.5;
pub const GROUND_TINT: [f32; 4] = [0.78, 0.80, 0.84, 0.92];
/// The anisotropic samples the ground's sampler may take, so the gravel stays sharp far off along
/// the floor.
pub const GROUND_ANISOTROPY: u16 = 8;

/// The sign: `assets/sign.png`, read by name at the start, on a board where it stands (x, z), its
/// picture's size (metres), how high its bottom edge is, and which way it faces: toward the
/// opening place, so it's read from there.
pub const SIGN_PICTURE: &str = "sign.png";
pub const SIGN_AT: [f32; 2] = [2.8, 2.0];
pub const SIGN_SIZE: [f32; 2] = [1.6, 0.8];
pub const SIGN_HEIGHT: f32 = 1.0;
/// The posts' and the board's colour (linear rgb) and roughness: dark wood.
pub const SIGN_WOOD: [f32; 4] = [0.22, 0.13, 0.07, 0.8];
/// Where nothing else is placed round it.
pub const CLEAR_ROUND_SIGN: f32 = 1.6;

/// The lamp (checkpoint 7): a lantern of the Fantasy Town Kit standing near the opening place,
/// its spot light aimed down from its head. Where it stands (x, z), how tall the lantern stands,
/// the light's height, colour (times its intensity), reach, and its cone's outer and inner
/// half-angles in degrees.
pub const LAMP_AT: [f32; 2] = [-2.6, 4.4];
pub const LAMP_FILE: &str = "kenney/town/lantern.glb";
pub const LAMP_STANDS: f32 = 3.4;
pub const LAMP_HEIGHT: f32 = 3.0;
pub const LAMP_COLOR: [f32; 3] = [60.0, 42.0, 24.0];
pub const LAMP_REACH: f32 = 14.0;
pub const LAMP_CONE_DEG: [f32; 2] = [55.0, 32.0];
pub const CLEAR_ROUND_LAMP: f32 = 1.2;

/// Falling leaves (checkpoint 7, `src/leaves.rs`): their picture, how many, the square round the
/// walker they fall through (its side, metres; leaves that drift out come in at the other side),
/// how high they start, their size, how fast they fall (slowest, fastest, metres a second), how
/// far they sway, the drift blowing them along (x, z, metres a second), their colours (linear rgb,
/// multiplying the leaf's pale picture) and their roughness.
pub const LEAF_PICTURE: &str = "leaf.png";
pub const LEAVES: usize = 3000;
pub const LEAF_SQUARE: f32 = 40.0;
pub const LEAF_TOP: f32 = 8.0;
pub const LEAF_SIZE: f32 = 0.2;
pub const LEAF_FALL: [f32; 2] = [0.45, 1.0];
pub const LEAF_SWAY: f32 = 0.6;
pub const LEAF_DRIFT: [f32; 2] = [0.35, 0.12];
pub const LEAF_COLORS: [[f32; 3]; 4] = [
    [0.85, 0.42, 0.10],
    [0.92, 0.70, 0.18],
    [0.70, 0.20, 0.08],
    [0.55, 0.62, 0.20],
];
pub const LEAF_ROUGHNESS: f32 = 0.8;

/// The readout (checkpoint 9, `src/readout.rs`): its font, read by name; the glyph atlas's side
/// (texels); its text's size (points a em), how far in from the safe area's corner it stands and
/// how far its panel reaches round the text (points); its text's and its panel's colours (linear,
/// straight alpha); and the boxes' colour (B).
pub const READOUT_FONT: &str = "fonts/DMMono-Regular.ttf";
pub const GLYPH_ATLAS: u32 = 256;
pub const READOUT_SIZE: f32 = 13.0;
pub const READOUT_MARGIN: f32 = 10.0;
pub const READOUT_PAD: f32 = 6.0;
pub const READOUT_TEXT_COLOR: [f32; 4] = [0.92, 0.92, 0.88, 1.0];
pub const READOUT_PANEL_COLOR: [f32; 4] = [0.01, 0.012, 0.02, 0.6];
pub const BOX_COLOR: [f32; 4] = [1.0, 0.7, 0.1, 0.85];
/// How much of each new frame's time the readout's time takes (the rest is the time before), so
/// it reads steadily.
pub const FRAME_TIME_SMOOTHING: f32 = 0.1;

/// The figures (checkpoint 10, `src/figures.rs`): Kenney's rigged character, read by name, and its
/// clips for standing, walking and running; how tall a figure stands (metres); the loop the
/// figures walk round the yard (its middle, x and z, and its radius), how fast (metres a second)
/// and how many walk it unless asked (`figures=`); how far either side of it nothing is planted;
/// and the walker's speeds at which their own figure walks and runs.
pub const FIGURE_FILE: &str = "kenney/characters/character-female-a.glb";
pub const FIGURE_IDLE: &str = "idle";
pub const FIGURE_WALK: &str = "walk";
pub const FIGURE_SPRINT: &str = "sprint";
pub const FIGURE_HEIGHT: f32 = 1.7;
pub const FIGURE_LOOP_CENTRE: [f32; 2] = [-5.5, -1.0];
pub const FIGURE_LOOP_RADIUS: f32 = 2.6;
pub const FIGURE_SPEED: f32 = 1.3;
pub const FIGURES: usize = 1;
pub const CLEAR_ALONG_THE_LOOP: f32 = 0.9;
pub const FIGURE_WALKS_FROM: f32 = 0.2;
pub const FIGURE_RUNS_FROM: f32 = 4.0;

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

/// The post-processing: the example's soft occlusion in the creases and bloom round what glows
/// (the sun's disc), but no depth of field: a walker looks wherever they turn. TRAA is on only
/// where the walk is asked to smooth edges that way (`Antialias::Traa`); it draws with MSAA
/// (checkpoint 8).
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
    // Turned on by `Antialias::Traa` alone (`post_settings` in src/lib.rs).
    traa: false,
    depth_of_field: None,
};
