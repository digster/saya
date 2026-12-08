//! Falling leaves (the additions plan, checkpoint 7): a few thousand textured leaves drifting
//! down through the yard, each placed on the CPU every frame and all drawn in one call through
//! saya-gfx's `InstanceBatch` (checkpoint 4), with a picture read by name (`assets/leaf.png`,
//! checkpoint 5). They're the proof that sprites by the thousand need no step on the GPU: three
//! thousand are 240 KB written a frame.
//!
//! Each leaf's path is a function of its number and the time alone, so a frame drawn at the same
//! time is the same on every platform and a capture needs no history: it falls from
//! [`look::LEAF_TOP`] to the ground at its own speed and starts again at the top, swaying and
//! tumbling as it goes, blown along by the drift. The leaves fill a square round the walker; one
//! that drifts out of it comes in at the other side, so wherever the walker goes it's among them.
//!
//! A leaf is a copy of one small plane: its picture cut out by its alpha, seen from both sides,
//! its colour the copy's tint, lit and fogged as everything else (`textured_fs`). Leaves cast no
//! shadow.

use glam::{Mat4, Quat, Vec2, Vec3};
use saya_gfx::instances::{Instance, InstanceBatch};
use saya_gfx::mesh::MeshBuffers;
use saya_gfx::shapes::plane;
use saya_gfx::texture::{Sampling, Texture, TextureUse};

use crate::materials::{Material, MaterialBlock, Pipelines, Seen};
use crate::{WalkError, look, pictures};

/// The leaves: one plane, its material, and the batch of copies written every frame.
pub struct Leaves {
    mesh: MeshBuffers,
    material: Material,
    batch: InstanceBatch<Instance>,
    /// The copies placed last, kept so each frame writes into the same allocation.
    placed: Vec<Instance>,
}

/// A number from 0 up to 1 for leaf `leaf`'s `salt`th choice: a hash of the two (SplitMix64's
/// finaliser), the same on every platform.
fn choice(leaf: u32, salt: u32) -> f32 {
    let mut x = (u64::from(leaf) << 32 | u64::from(salt)).wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    // The top 24 bits, as an f32 holds them exactly.
    (x >> 40) as f32 / (1u64 << 24) as f32
}

/// `value` moved by whole `side`s into the span from −side/2 up to side/2.
fn wrapped(value: f64, side: f64) -> f64 {
    value - side * (value / side + 0.5).floor()
}

/// Where leaf `leaf` is at `time` seconds, round the walker at `centre` (x, z on the floor): its
/// copy, placed, turned and tinted.
pub fn leaf_at(leaf: u32, time: f64, centre: Vec2) -> Instance {
    let side = f64::from(look::LEAF_SQUARE);
    let [slowest, fastest] = look::LEAF_FALL;
    let speed = f64::from(slowest + (fastest - slowest) * choice(leaf, 2));
    // Its height: from the top down to the ground, then the top again, each leaf at its own
    // point in its fall.
    let fallen = (f64::from(choice(leaf, 3)) + speed * time / f64::from(look::LEAF_TOP)).fract();
    let height = look::LEAF_TOP * (1.0 - fallen as f32);
    // Across the floor: where it started, blown along by the drift and swaying about that.
    let sway_rate = 0.5 + 0.9 * f64::from(choice(leaf, 4));
    let sway_phase = std::f64::consts::TAU * f64::from(choice(leaf, 5));
    let sway = f64::from(look::LEAF_SWAY);
    let [drift_x, drift_z] = look::LEAF_DRIFT.map(f64::from);
    let x = f64::from(choice(leaf, 0)) * side
        + drift_x * time
        + sway * (sway_rate * time + sway_phase).sin();
    let z = f64::from(choice(leaf, 1)) * side
        + drift_z * time
        + sway * (0.8 * sway_rate * time + sway_phase).cos();
    // Kept in the square round the walker: out at one side, in at the other.
    let at = Vec3::new(
        centre.x + wrapped(x - f64::from(centre.x), side) as f32,
        height,
        centre.y + wrapped(z - f64::from(centre.y), side) as f32,
    );
    // Tumbling about an axis of its own, at its own rate.
    let axis = Vec3::new(
        choice(leaf, 6) * 2.0 - 1.0,
        0.4,
        choice(leaf, 7) * 2.0 - 1.0,
    )
    .normalize();
    let spin = (1.2 + 2.4 * f64::from(choice(leaf, 8))) * time
        + std::f64::consts::TAU * f64::from(choice(leaf, 9));
    let turn = Quat::from_axis_angle(axis, (spin % std::f64::consts::TAU) as f32);
    let colors = &look::LEAF_COLORS;
    let [r, g, b] =
        colors[((choice(leaf, 10) * colors.len() as f32) as usize).min(colors.len() - 1)];
    Instance::new(
        Mat4::from_scale_rotation_translation(Vec3::splat(look::LEAF_SIZE), turn, at),
        [r, g, b, 1.0],
    )
}

/// Every leaf at `time` round `centre`, into `placed` (emptied first).
pub fn place(placed: &mut Vec<Instance>, time: f64, centre: Vec2) {
    placed.clear();
    placed.extend((0..look::LEAVES as u32).map(|leaf| leaf_at(leaf, time, centre)));
}

impl Leaves {
    /// Reads the leaf's picture and makes its material (bound by `material_layout`) and plane.
    pub async fn load(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        material_layout: &wgpu::BindGroupLayout,
    ) -> Result<Self, WalkError> {
        let pixels = pictures::read_picture(look::LEAF_PICTURE).await?;
        let texture = Texture::from_pixels(
            device,
            queue,
            "leaf",
            (pixels.width, pixels.height),
            &pixels.rgba,
            TextureUse::Color,
            true,
        )
        .map_err(|e| WalkError::Picture(format!("{}: {e}", look::LEAF_PICTURE)))?;
        // White, multiplied by each copy's tint; cut out where the picture's alpha is under half.
        let block = MaterialBlock {
            base_color: [1.0; 4],
            emissive: [0.0; 4],
            params: [look::LEAF_ROUGHNESS, 0.5, 0.0, 0.0],
        };
        let material = Material::new(
            device,
            material_layout,
            "leaf",
            block,
            &texture,
            Sampling::LINEAR_CLAMP,
            Seen::BothSides,
        );
        Ok(Self {
            mesh: MeshBuffers::new(device, "leaf", &plane(1.0, 1.0, 1, 1)),
            material,
            batch: InstanceBatch::new(device, "leaves", look::LEAVES),
            placed: Vec::with_capacity(look::LEAVES),
        })
    }

    /// Places every leaf at `time` round the walker at `centre` and writes them for the next draw.
    pub fn update(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, time: f64, centre: Vec2) {
        place(&mut self.placed, time, centre);
        self.batch.write(device, queue, &self.placed);
    }

    /// Draws every leaf into the scene pass (whose group 0 is the frame's) in one call. Returns
    /// the draws and the triangles.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, pipelines: &Pipelines) -> (u32, u64) {
        pass.set_pipeline(pipelines.for_seen(self.material.seen));
        pass.set_bind_group(1, &self.material.group, &[]);
        self.batch.draw(pass, &self.mesh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_are_spread_from_zero_up_to_one() {
        let all: Vec<f32> = (0..10_000).map(|leaf| choice(leaf, 3)).collect();
        assert!(all.iter().all(|c| (0.0..1.0).contains(c)));
        let mean = all.iter().sum::<f32>() / all.len() as f32;
        assert!((mean - 0.5).abs() < 0.02, "mean {mean}");
        // Each salt is its own choice.
        assert_ne!(choice(7, 0), choice(7, 1));
        assert_ne!(choice(7, 0), choice(8, 0));
    }

    #[test]
    fn leaves_stay_in_the_square_round_the_walker_and_fall() {
        let half = look::LEAF_SQUARE / 2.0 + 1e-3;
        for centre in [Vec2::ZERO, Vec2::new(30.0, -41.5)] {
            for time in [0.0, 3.7, 1000.25] {
                for leaf in 0..500 {
                    let at = leaf_at(leaf, time, centre).translation();
                    assert!((at.x - centre.x).abs() <= half, "{at} round {centre}");
                    assert!((at.z - centre.y).abs() <= half, "{at} round {centre}");
                    assert!((0.0..=look::LEAF_TOP).contains(&at.y), "{at}");
                }
            }
        }
        // A moment on, a leaf is lower, unless it reached the ground and started again at the
        // top: no more than twice the share the fastest fall would take there.
        let moment = 0.1;
        let lower = (0..500)
            .filter(|&leaf| {
                leaf_at(leaf, moment, Vec2::ZERO).translation().y
                    < leaf_at(leaf, 0.0, Vec2::ZERO).translation().y
            })
            .count();
        let again = 2.0 * look::LEAF_FALL[1] as f64 * moment / f64::from(look::LEAF_TOP);
        assert!(lower as f64 > 500.0 * (1.0 - again), "{lower} of 500 fell");
    }

    #[test]
    fn a_leaf_is_where_its_time_says_whatever_came_before() {
        // No state: the same time places the same leaf, so a capture needs no history.
        let mut placed = Vec::new();
        place(&mut placed, 12.5, Vec2::new(1.0, 2.0));
        let again = leaf_at(1234, 12.5, Vec2::new(1.0, 2.0));
        assert_eq!(placed.len(), look::LEAVES);
        assert_eq!(placed[1234], again);
    }

    #[test]
    fn placing_every_leaf_takes_well_under_a_frame() {
        // The checkpoint's measure, read here: three thousand leaves placed on the CPU. A debug
        // build is many times slower than the release a game ships, so this bound is loose; the
        // time is printed (`cargo test -p saya-walk --release -- --nocapture placing`).
        let mut placed = Vec::with_capacity(look::LEAVES);
        let runs = 20;
        let start = std::time::Instant::now();
        for run in 0..runs {
            place(&mut placed, f64::from(run) / 60.0, Vec2::ZERO);
            // Kept from the optimizer, which would otherwise drop leaves nothing reads.
            std::hint::black_box(&placed);
        }
        let each = start.elapsed() / runs;
        println!("{} leaves placed in {each:?}", placed.len());
        assert!(each.as_secs_f64() < 0.05, "{each:?} to place the leaves");
    }
}
