//! Things about the floor (the additions plan, checkpoint 4): several hundred copies of the
//! boulder and of saya-gfx's shapes (boxes, balls, cylinders, cones, capsules), each with a place
//! of its own, drawn through saya-gfx's instance batches, one call a kind.
//!
//! Where they stand is worked out once, from a seed, the same on every platform ([`scatter`]):
//! clear of the box, the opening place, the way between them and the far boulders, and apart from
//! one another. Some are scaled unevenly and half the boulders are mirrored, which is what the
//! transforms' normals and the mirrored pipeline are for. Every frame the copies the camera may
//! see are kept ([`saya_gfx::instances::cull`], by saya-view's frustum) and written to each kind's
//! batch, the upright before the mirrored; the shadow pass draws them all, from batches written
//! once. A capsule stands in for the walker where the camera isn't their eyes.

use glam::{Mat4, Quat, Vec2, Vec3};
use saya_gfx::instances::{Instance, InstanceBatch, cull, upright_first};
use saya_gfx::mesh::{Mesh, MeshBuffers, MeshVertex};
use saya_gfx::pipeline::{PipelineBuilder, shader};
use saya_gfx::shapes::{capsule, cone, cuboid, cylinder, sphere};
use saya_gfx::target::DEPTH_FORMAT;
use saya_post::HDR_FORMAT;
use saya_view::Frustum;

use crate::{look, scene, shaders};

/// What a copy is a copy of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Boulder,
    Box,
    Ball,
    Cylinder,
    Cone,
    Capsule,
}

impl Kind {
    /// Every kind, in the order they're drawn.
    pub const ALL: [Kind; 6] = [
        Kind::Boulder,
        Kind::Box,
        Kind::Ball,
        Kind::Cylinder,
        Kind::Cone,
        Kind::Capsule,
    ];

    /// The library's shapes, which the scatter picks among.
    const SHAPES: [Kind; 5] = [
        Kind::Box,
        Kind::Ball,
        Kind::Cylinder,
        Kind::Cone,
        Kind::Capsule,
    ];

    /// Its mesh, a unit high and standing on y = 0 (the boulder at its own size, resting there).
    pub fn mesh(self) -> Mesh {
        let standing = |mesh: Mesh| mesh.transformed(Mat4::from_translation(Vec3::Y * 0.5));
        match self {
            Kind::Boulder => boulder_mesh(),
            Kind::Box => standing(cuboid(1.0, 1.0, 1.0)),
            Kind::Ball => standing(sphere(0.5, 24, 16)),
            Kind::Cylinder => standing(cylinder(0.35, 0.35, 1.0, 20)),
            Kind::Cone => standing(cone(0.4, 1.0, 20)),
            Kind::Capsule => standing(capsule(0.25, 0.5, 6, 16)),
        }
    }
}

/// The boulder's model as a mesh: its smoothed triangles, each vertex's colour and roughness kept.
fn boulder_mesh() -> Mesh {
    let model = crate::model::boulder().expect("the embedded boulder reads (model.rs's test)");
    Mesh::from_triangles(
        model
            .iter()
            .map(|v| MeshVertex {
                position: v.position,
                normal: v.normal,
                uv: [0.0, 0.0],
                color: v.color,
            })
            .collect(),
    )
}

/// The scatter's numbers: splitmix64, the same sequence on every platform.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number from 0 up to 1.
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// A number from `range[0]` up to `range[1]`.
    fn between(&mut self, range: [f32; 2]) -> f32 {
        range[0] + (range[1] - range[0]) * self.unit()
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[(self.next() % items.len() as u64) as usize]
    }
}

/// How far `point` is from the segment `a` to `b`.
fn distance_to_segment(point: Vec2, a: Vec2, b: Vec2) -> f32 {
    let along = (point - a).dot(b - a) / (b - a).length_squared().max(1e-9);
    point.distance(a + (b - a) * along.clamp(0.0, 1.0))
}

/// Whether a thing may stand at `at` on the floor: inside it, and clear of the box, the opening
/// place, the way between, the sign and the far boulders.
pub fn may_stand(at: Vec2) -> bool {
    let edge = scene::FLOOR_HALF - 0.6;
    let opening = Vec2::from(look::OPENING_AT);
    at.x.abs() < edge
        && at.y.abs() < edge
        && at.length() > look::CLEAR_ROUND_BOX
        && at.distance(opening) > look::CLEAR_ROUND_OPENING
        && at.distance(Vec2::from(look::SIGN_AT)) > look::CLEAR_ROUND_SIGN
        && distance_to_segment(at, opening, Vec2::ZERO) > look::CLEAR_ALONG_THE_WAY
        && look::FAR_BOULDERS.iter().all(|&[x, z, size, _]| {
            at.distance(Vec2::new(x, z)) > size * look::CLEAR_ROUND_FAR_BOULDERS + 0.5
        })
}

/// Every thing about the floor, its kind and its copy: the boulders, then the shapes, each where
/// a thing may stand and at least [`look::SCATTER_SPACING`] from the rest. The same every time.
pub fn scatter() -> Vec<(Kind, Instance)> {
    let mut numbers = Seeded(look::SCATTER_SEED);
    let mut taken: Vec<Vec2> = Vec::new();
    let mut things = Vec::new();
    // The boulders first, then the shapes, into the places the boulders left.
    for (boulders, count) in [
        (true, look::SCATTERED_BOULDERS),
        (false, look::SCATTERED_SHAPES),
    ] {
        let mut placed = 0;
        // Plenty of tries: a place too near another is tried again elsewhere.
        for _ in 0..count * 60 {
            if placed == count {
                break;
            }
            let edge = scene::FLOOR_HALF;
            let at = Vec2::new(
                numbers.between([-edge, edge]),
                numbers.between([-edge, edge]),
            );
            if !may_stand(at) || taken.iter().any(|t| t.distance(at) < look::SCATTER_SPACING) {
                continue;
            }
            taken.push(at);
            placed += 1;
            let turn = Quat::from_rotation_y(numbers.between([0.0, std::f32::consts::TAU]));
            let place = Vec3::new(at.x, 0.0, at.y);
            things.push(if boulders {
                // Every other boulder mirrored, each a little taller or flatter than its model.
                let size = numbers.between(look::SCATTERED_BOULDER_SIZE);
                let mirror = if placed % 2 == 0 { -1.0 } else { 1.0 };
                let scale = Vec3::new(mirror * size, size * numbers.between([0.7, 1.3]), size);
                let shade = numbers.between([0.8, 1.1]);
                (
                    Kind::Boulder,
                    Instance::placed(scale, turn, place).tinted([shade, shade, shade, 1.0]),
                )
            } else {
                // A shape, its height from the look, a box sometimes stretched into a slab.
                let kind = numbers.pick(&Kind::SHAPES);
                let height = numbers.between(look::SCATTERED_SHAPE_SIZE);
                let across = height * numbers.between([0.6, 1.0]);
                let scale = match kind {
                    Kind::Box => Vec3::new(
                        across * numbers.between([0.8, 2.2]),
                        height,
                        across * numbers.between([0.5, 1.0]),
                    ),
                    _ => Vec3::new(across, height, across),
                };
                let tint = numbers.pick(&look::SHAPE_COLORS);
                (kind, Instance::placed(scale, turn, place).tinted(tint))
            });
        }
    }
    things
}

/// Where the sign stands on the floor, turned to face the opening place: its own space's origin
/// at its foot, its picture facing +Z.
pub fn sign_place() -> Mat4 {
    let at = Vec2::from(look::SIGN_AT);
    let toward = Vec2::from(look::OPENING_AT) - at;
    Mat4::from_translation(Vec3::new(at.x, 0.0, at.y))
        * Mat4::from_rotation_y(toward.x.atan2(toward.y))
}

/// The sign's wood, as boxes among the things: the board behind its picture and two posts.
pub fn sign_parts() -> Vec<(Kind, Instance)> {
    let [width, height] = look::SIGN_SIZE;
    let place = sign_place();
    let part = |scale: Vec3, at: Vec3| {
        Instance::new(
            place * Mat4::from_translation(at) * Mat4::from_scale(scale),
            look::SIGN_WOOD,
        )
    };
    let post_height = look::SIGN_HEIGHT + height + 0.05;
    let post_x = width / 2.0 - 0.15;
    vec![
        (
            Kind::Box,
            part(
                Vec3::new(width + 0.1, height + 0.1, 0.05),
                Vec3::new(0.0, look::SIGN_HEIGHT - 0.05, -0.03),
            ),
        ),
        (
            Kind::Box,
            part(
                Vec3::new(0.09, post_height, 0.09),
                Vec3::new(-post_x, 0.0, -0.09),
            ),
        ),
        (
            Kind::Box,
            part(
                Vec3::new(0.09, post_height, 0.09),
                Vec3::new(post_x, 0.0, -0.09),
            ),
        ),
    ]
}

/// One kind's copies: its mesh, all of them, the batch the shadow pass draws (all, written once)
/// and the one the scene pass draws (those the camera may see, written each frame, the upright
/// first).
struct Copies {
    kind: Kind,
    mesh: MeshBuffers,
    all: Vec<Instance>,
    shadow: InstanceBatch<Instance>,
    seen: InstanceBatch<Instance>,
    upright: u32,
}

/// The things about the floor, and the walker's stand-in.
pub struct Things {
    copies: Vec<Copies>,
    stand_in_mesh: MeshBuffers,
    stand_in: InstanceBatch<Instance>,
    upright_pipeline: wgpu::RenderPipeline,
    mirrored_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    /// The copies the scene pass draws now, the stand-in left out.
    seen: u32,
}

impl Things {
    /// Every kind's mesh and copies on `device`, and the pipelines that draw them: the scene
    /// pass's (reading `frame_layout`, as the scene's own pipeline does), upright and mirrored,
    /// and the shadow pass's.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame_layout: &wgpu::BindGroupLayout,
        shadow_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let mut scattered = scatter();
        scattered.extend(sign_parts());
        let copies = Kind::ALL
            .iter()
            .map(|&kind| {
                let all: Vec<Instance> = scattered
                    .iter()
                    .filter(|(k, _)| *k == kind)
                    .map(|(_, instance)| *instance)
                    .collect();
                let label = format!("{kind:?} copies");
                let mut shadow = InstanceBatch::new(device, &label, all.len());
                shadow.write(device, queue, &all);
                Copies {
                    kind,
                    mesh: MeshBuffers::new(device, &format!("{kind:?}"), &kind.mesh()),
                    seen: InstanceBatch::new(device, &label, all.len()),
                    all,
                    shadow,
                    upright: 0,
                }
            })
            .collect();
        let stand_in_mesh = capsule(
            f64::from(look::STAND_IN_RADIUS),
            f64::from(look::STAND_IN_HEIGHT - 2.0 * look::STAND_IN_RADIUS),
            6,
            16,
        )
        .transformed(Mat4::from_translation(
            Vec3::Y * look::STAND_IN_HEIGHT / 2.0,
        ));
        let scene_module = shader(device, "things", shaders::SCENE);
        let builder = PipelineBuilder::new("things", &scene_module)
            .groups(&[frame_layout])
            .vertex("things_vs", &[MeshVertex::layout(), Instance::layout()])
            .fragment("fs", &[HDR_FORMAT.into()])
            .cull(wgpu::Face::Back)
            .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less);
        let shadow_module = shader(device, "things shadow", shaders::SHADOW);
        Self {
            copies,
            stand_in_mesh: MeshBuffers::new(device, "stand-in", &stand_in_mesh),
            stand_in: InstanceBatch::new(device, "stand-in", 1),
            upright_pipeline: builder.build(device),
            mirrored_pipeline: builder.front_face(wgpu::FrontFace::Cw).build(device),
            // Nothing culled, as the scene's own shadow pipeline: a face turned from the light
            // still casts.
            shadow_pipeline: PipelineBuilder::new("things shadow", &shadow_module)
                .groups(&[shadow_layout])
                .vertex("things_vs", &[MeshVertex::layout(), Instance::layout()])
                .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
                .build(device),
            seen: 0,
        }
    }

    /// Keeps the copies `frustum` may see for the scene pass, and stands the walker's stand-in at
    /// `stand_in` (none: not drawn).
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frustum: &Frustum,
        stand_in: Option<Vec3>,
    ) {
        self.seen = 0;
        for copies in &mut self.copies {
            let mut seen = copies.all.clone();
            cull(&mut seen, copies.mesh.sphere(), |centre, radius| {
                frustum.sees_sphere(centre, radius)
            });
            copies.upright = upright_first(&mut seen) as u32;
            copies.seen.write(device, queue, &seen);
            self.seen += seen.len() as u32;
        }
        let figure: Vec<Instance> = stand_in
            .map(|at| Instance::new(Mat4::from_translation(at), look::STAND_IN_COLOR))
            .into_iter()
            .collect();
        self.stand_in.write(device, queue, &figure);
        tracing::trace!(
            "{} of {} things in view: {:?}",
            self.seen,
            self.total(),
            self.copies
                .iter()
                .map(|c| (c.kind, c.seen.count()))
                .collect::<Vec<_>>()
        );
    }

    /// Draws the copies the camera may see, and the stand-in, into the scene pass (whose group 0
    /// is the frame's).
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.upright_pipeline);
        for copies in &self.copies {
            copies
                .seen
                .draw_range(pass, &copies.mesh, 0..copies.upright);
        }
        self.stand_in.draw(pass, &self.stand_in_mesh);
        pass.set_pipeline(&self.mirrored_pipeline);
        for copies in &self.copies {
            copies
                .seen
                .draw_range(pass, &copies.mesh, copies.upright..copies.seen.count());
        }
    }

    /// Draws every copy, and the stand-in, into the sun's shadow map.
    pub fn draw_shadows(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.shadow_pipeline);
        for copies in &self.copies {
            copies.shadow.draw(pass, &copies.mesh);
        }
        self.stand_in.draw(pass, &self.stand_in_mesh);
    }

    /// The copies the scene pass draws now.
    pub fn seen(&self) -> u32 {
        self.seen
    }

    /// Every copy about the floor.
    pub fn total(&self) -> usize {
        self.copies.iter().map(|c| c.all.len()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scatter_is_the_same_every_time_and_has_every_thing_asked_for() {
        let things = scatter();
        assert_eq!(things, scatter());
        let boulders = things.iter().filter(|(k, _)| *k == Kind::Boulder).count();
        assert_eq!(boulders, look::SCATTERED_BOULDERS);
        assert_eq!(
            things.len(),
            look::SCATTERED_BOULDERS + look::SCATTERED_SHAPES
        );
        for kind in Kind::SHAPES {
            assert!(things.iter().any(|(k, _)| *k == kind), "{kind:?}");
        }
        // Half the boulders mirrored, and no shape.
        let mirrored = things.iter().filter(|(_, i)| i.mirrored()).count();
        assert_eq!(mirrored, look::SCATTERED_BOULDERS / 2);
    }

    #[test]
    fn every_thing_stands_on_the_floor_clear_of_the_way_and_apart() {
        let things = scatter();
        let places: Vec<Vec2> = things
            .iter()
            .map(|(_, i)| {
                let t = i.translation();
                assert_eq!(t.y, 0.0);
                Vec2::new(t.x, t.z)
            })
            .collect();
        for (i, a) in places.iter().enumerate() {
            assert!(may_stand(*a), "{a}");
            for b in &places[i + 1..] {
                assert!(a.distance(*b) >= look::SCATTER_SPACING, "{a} and {b}");
            }
        }
        // The opening view of the box, the floor the walk's check reads, and the sign, are clear.
        assert!(!may_stand(Vec2::new(-1.0, 3.0)));
        assert!(!may_stand(Vec2::from(look::OPENING_AT)));
        assert!(!may_stand(Vec2::from(look::SIGN_AT)));
    }

    #[test]
    fn the_sign_faces_the_opening_place() {
        let facing = sign_place().transform_vector3(Vec3::Z);
        let toward = Vec3::new(
            look::OPENING_AT[0] - look::SIGN_AT[0],
            0.0,
            look::OPENING_AT[1] - look::SIGN_AT[1],
        )
        .normalize();
        assert!(facing.dot(toward) > 0.9999, "{facing} against {toward}");
        assert_eq!(sign_parts().len(), 3);
    }

    #[test]
    fn each_kind_stands_on_the_floor_a_unit_high() {
        for kind in Kind::SHAPES {
            let bounds = kind.mesh().bounds();
            assert!(bounds.min.y.abs() < 1e-5, "{kind:?}: {bounds:?}");
            assert!((bounds.max.y - 1.0).abs() < 1e-5, "{kind:?}: {bounds:?}");
        }
        assert!(Kind::Boulder.mesh().bounds().min.y.abs() < 1e-5);
    }
}
