//! Things about the floor (the additions plan, checkpoint 4; the pack's models since checkpoint
//! 6): several hundred copies of the boulder, each with a place of its own, drawn through
//! saya-gfx's instance batches, and where Kenney's models are planted ([`scatter`]), which
//! `src/models.rs` draws. saya-gfx's own box makes the sign's wood, and its capsule stands in for
//! the walker where the camera isn't their eyes.
//!
//! Where everything stands is worked out once, from a seed, the same on every platform: clear of
//! the box, the opening place, the way between them, the sign, the town and the far boulders, and
//! each keeping its room from the rest. Half the boulders are mirrored and each is a little taller
//! or flatter than its model, which is what the transforms' normals and the mirrored pipeline are
//! for. Every frame the copies the camera may see are kept ([`saya_gfx::instances::cull`], by
//! saya-view's frustum) and written to each kind's batch, the upright before the mirrored; and
//! for each of the sun's cascades (checkpoint 7), those its map may hold, by its own box.

use glam::{Mat4, Quat, Vec2, Vec3};
use saya_gfx::instances::{Instance, InstanceBatch, cull, upright_first};
use saya_gfx::lines::LineList;
use saya_gfx::mesh::{Bounds, Mesh, MeshBuffers, MeshVertex};
use saya_gfx::pipeline::{PipelineBuilder, shader};
use saya_gfx::shapes::{capsule, cuboid};
use saya_gfx::target::DEPTH_FORMAT;
use saya_post::HDR_FORMAT;
use saya_view::Frustum;

use crate::{look, scene, shaders};

/// What a copy is a copy of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Boulder,
    /// saya-gfx's box, a unit high: the sign's board and posts.
    Box,
}

impl Kind {
    /// Every kind, in the order they're drawn.
    pub const ALL: [Kind; 2] = [Kind::Boulder, Kind::Box];

    /// Its mesh, standing on y = 0 (the box a unit high, the boulder at its own size).
    pub fn mesh(self) -> Mesh {
        match self {
            Kind::Boulder => boulder_mesh(),
            Kind::Box => cuboid(1.0, 1.0, 1.0).transformed(Mat4::from_translation(Vec3::Y * 0.5)),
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
}

/// How far `point` is from the segment `a` to `b`.
fn distance_to_segment(point: Vec2, a: Vec2, b: Vec2) -> f32 {
    let along = (point - a).dot(b - a) / (b - a).length_squared().max(1e-9);
    point.distance(a + (b - a) * along.clamp(0.0, 1.0))
}

/// Where the camera following the walker stands at the opening place: behind them, a little
/// further out than its distance.
fn behind_the_opening_place() -> Vec2 {
    let back = Vec2::new(look::OPENING_YAW.sin(), look::OPENING_YAW.cos());
    Vec2::from(look::OPENING_AT) + back * look::FOLLOW_DISTANCE * 1.1
}

/// Whether a thing may stand at `at` on the floor, keeping `room` round it: inside the floor, and
/// clear of the box, the opening place, the way between, the way back to where the following
/// camera stands, the sign, the town, the lamp and the far boulders.
pub fn may_stand(at: Vec2, room: f32) -> bool {
    let edge = scene::FLOOR_HALF - 0.6 - room;
    let opening = Vec2::from(look::OPENING_AT);
    at.x.abs() < edge
        && at.y.abs() < edge
        && at.length() > look::CLEAR_ROUND_BOX + room
        && at.distance(opening) > look::CLEAR_ROUND_OPENING + room
        && at.distance(Vec2::from(look::SIGN_AT)) > look::CLEAR_ROUND_SIGN + room
        && at.distance(Vec2::from(look::TOWN_AT)) > look::CLEAR_ROUND_TOWN + room
        && at.distance(Vec2::from(look::LAMP_AT)) > look::CLEAR_ROUND_LAMP + room
        && distance_to_segment(at, opening, Vec2::ZERO) > look::CLEAR_ALONG_THE_WAY + room
        && distance_to_segment(at, opening, behind_the_opening_place())
            > look::CLEAR_ALONG_THE_WAY + room
        && look::FAR_BOULDERS.iter().all(|&[x, z, size, _]| {
            at.distance(Vec2::new(x, z)) > size * look::CLEAR_ROUND_FAR_BOULDERS + 0.5 + room
        })
}

/// One of Kenney's models planted: which planting (into [`look::PLANTINGS`]), where on the floor,
/// its turn about the upright, and how tall it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Planted {
    pub planting: usize,
    pub at: Vec2,
    pub turn: f32,
    pub height: f32,
}

/// The yard's scatter: the boulders' copies and the plantings.
#[derive(Clone, Debug, PartialEq)]
pub struct Scattered {
    pub boulders: Vec<Instance>,
    pub planted: Vec<Planted>,
}

/// Everything scattered about the floor: the trees first (the roomiest), then the rest of the
/// plantings in the look's order, then the boulders into the places left, each where a thing may
/// stand and keeping its room from the rest. The same every time.
pub fn scatter() -> Scattered {
    let mut numbers = Seeded(look::SCATTER_SEED);
    let mut taken: Vec<(Vec2, f32)> = Vec::new();
    let edge = scene::FLOOR_HALF;
    // A free place keeping `room`, or none after plenty of tries.
    let place = |numbers: &mut Seeded, taken: &mut Vec<(Vec2, f32)>, room: f32| {
        for _ in 0..400 {
            let at = Vec2::new(
                numbers.between([-edge, edge]),
                numbers.between([-edge, edge]),
            );
            if may_stand(at, room) && taken.iter().all(|(t, r)| t.distance(at) >= r + room) {
                taken.push((at, room));
                return Some(at);
            }
        }
        None
    };
    let mut order: Vec<usize> = (0..look::PLANTINGS.len()).collect();
    order.sort_by(|a, b| {
        look::PLANTINGS[*b]
            .room
            .total_cmp(&look::PLANTINGS[*a].room)
    });
    let mut planted = Vec::new();
    for planting in order {
        let kind = look::PLANTINGS[planting];
        for _ in 0..kind.count {
            let Some(at) = place(&mut numbers, &mut taken, kind.room) else {
                break;
            };
            planted.push(Planted {
                planting,
                at,
                turn: numbers.between([0.0, std::f32::consts::TAU]),
                height: numbers.between(kind.height),
            });
        }
    }
    let mut boulders = Vec::new();
    for placed in 1..=look::SCATTERED_BOULDERS {
        let Some(at) = place(&mut numbers, &mut taken, look::BOULDER_ROOM) else {
            break;
        };
        // Every other boulder mirrored, each a little taller or flatter than its model.
        let turn = Quat::from_rotation_y(numbers.between([0.0, std::f32::consts::TAU]));
        let size = numbers.between(look::SCATTERED_BOULDER_SIZE);
        let mirror = if placed % 2 == 0 { -1.0 } else { 1.0 };
        let scale = Vec3::new(mirror * size, size * numbers.between([0.7, 1.3]), size);
        let shade = numbers.between([0.8, 1.1]);
        boulders.push(
            Instance::placed(scale, turn, Vec3::new(at.x, 0.0, at.y))
                .tinted([shade, shade, shade, 1.0]),
        );
    }
    Scattered { boulders, planted }
}

/// Where a piece of the town stands in the world: the town's place, turn and scale, then the
/// piece's own place and quarter turns in kit units.
pub fn town_place(piece: &look::Piece) -> Mat4 {
    let [x, z] = look::TOWN_AT;
    Mat4::from_translation(Vec3::new(x, 0.0, z))
        * Mat4::from_rotation_y(look::TOWN_TURN)
        * Mat4::from_scale(Vec3::splat(look::TOWN_SCALE))
        * Mat4::from_translation(Vec3::from(piece.at))
        * Mat4::from_rotation_y(f32::from(piece.quarters) * std::f32::consts::FRAC_PI_2)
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

/// One kind's copies: its mesh, all of them, the batches each of the sun's cascades draws (those
/// its map may hold) and the one the scene pass draws (those the camera may see, the upright
/// first), each written every frame.
struct Copies {
    kind: Kind,
    mesh: MeshBuffers,
    /// The box round the mesh in its own space, and the copies the camera may see now.
    bounds: Bounds,
    kept: Vec<Instance>,
    all: Vec<Instance>,
    shadows: Vec<InstanceBatch<Instance>>,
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
    /// The copies the cascades' maps draw now, all together.
    cast: u32,
}

impl Things {
    /// Every kind's mesh and copies on `device`, and the pipelines that draw them: the scene
    /// pass's (reading `frame_layout`, as the scene's own pipeline does, at `samples` a pixel),
    /// upright and mirrored, and the shadow pass's.
    pub fn new(
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        shadow_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let mut scattered: Vec<(Kind, Instance)> = scatter()
            .boulders
            .into_iter()
            .map(|boulder| (Kind::Boulder, boulder))
            .collect();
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
                let mesh = kind.mesh();
                Copies {
                    kind,
                    bounds: mesh.bounds(),
                    kept: Vec::new(),
                    mesh: MeshBuffers::new(device, &format!("{kind:?}"), &mesh),
                    seen: InstanceBatch::new(device, &label, all.len()),
                    all,
                    shadows: Vec::new(),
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
            .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
            .samples(samples);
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
            cast: 0,
        }
    }

    /// Keeps the copies `frustum` may see for the scene pass and those each of the sun's
    /// cascades may hold (by its box, `cascades`), and stands the walker's stand-in at `stand_in`
    /// (none: not drawn).
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frustum: &Frustum,
        cascades: &[Frustum],
        stand_in: Option<Vec3>,
    ) {
        self.seen = 0;
        self.cast = 0;
        for copies in &mut self.copies {
            let mut seen = copies.all.clone();
            cull(&mut seen, copies.mesh.sphere(), |centre, radius| {
                frustum.sees_sphere(centre, radius)
            });
            copies.upright = upright_first(&mut seen) as u32;
            copies.seen.write(device, queue, &seen);
            self.seen += seen.len() as u32;
            copies.kept = seen;

            while copies.shadows.len() < cascades.len() {
                let label = format!("{:?} shadow", copies.kind);
                copies
                    .shadows
                    .push(InstanceBatch::new(device, &label, copies.all.len()));
            }
            for (shadow, cascade) in copies.shadows.iter_mut().zip(cascades) {
                let mut cast = copies.all.clone();
                cull(&mut cast, copies.mesh.sphere(), |centre, radius| {
                    cascade.sees_sphere(centre, radius)
                });
                shadow.write(device, queue, &cast);
                self.cast += cast.len() as u32;
            }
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
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> u32 {
        let mut draws = 0;
        pass.set_pipeline(&self.upright_pipeline);
        for copies in &self.copies {
            draws += copies
                .seen
                .draw_range(pass, &copies.mesh, 0..copies.upright)
                .0;
        }
        draws += self.stand_in.draw(pass, &self.stand_in_mesh).0;
        pass.set_pipeline(&self.mirrored_pipeline);
        for copies in &self.copies {
            draws += copies
                .seen
                .draw_range(pass, &copies.mesh, copies.upright..copies.seen.count())
                .0;
        }
        draws
    }

    /// Draws the copies cascade `cascade`'s map may hold, and the stand-in, into it; returns the
    /// draws.
    pub fn draw_shadows(&self, pass: &mut wgpu::RenderPass<'_>, cascade: usize) -> u32 {
        pass.set_pipeline(&self.shadow_pipeline);
        let mut draws = 0;
        for copies in &self.copies {
            if let Some(shadow) = copies.shadows.get(cascade) {
                draws += shadow.draw(pass, &copies.mesh).0;
            }
        }
        draws + self.stand_in.draw(pass, &self.stand_in_mesh).0
    }

    /// Adds the box of every copy the camera may see now (its mesh's box, placed as it is) to
    /// `list`, in `color`.
    pub fn boxes(&self, list: &mut LineList, color: [f32; 4]) {
        for copies in &self.copies {
            for copy in &copies.kept {
                list.cuboid(copy.model(), copies.bounds.min, copies.bounds.max, color);
            }
        }
    }

    /// The copies the last update kept for the sun's cascades, all together.
    pub fn cast(&self) -> u32 {
        self.cast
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
    fn the_scatter_is_the_same_every_time_and_has_everything_asked_for() {
        let scattered = scatter();
        assert_eq!(scattered, scatter());
        assert_eq!(scattered.boulders.len(), look::SCATTERED_BOULDERS);
        for (index, planting) in look::PLANTINGS.iter().enumerate() {
            let planted: Vec<&Planted> = scattered
                .planted
                .iter()
                .filter(|p| p.planting == index)
                .collect();
            assert_eq!(planted.len(), planting.count, "{}", planting.file);
            for p in planted {
                assert!((planting.height[0]..=planting.height[1]).contains(&p.height));
            }
        }
        // Half the boulders mirrored.
        let mirrored = scattered.boulders.iter().filter(|i| i.mirrored()).count();
        assert_eq!(mirrored, look::SCATTERED_BOULDERS / 2);
    }

    #[test]
    fn everything_stands_on_the_floor_clear_of_the_way_keeping_its_room() {
        let scattered = scatter();
        let mut places: Vec<(Vec2, f32)> = scattered
            .boulders
            .iter()
            .map(|i| {
                let t = i.translation();
                assert_eq!(t.y, 0.0);
                (Vec2::new(t.x, t.z), look::BOULDER_ROOM)
            })
            .collect();
        places.extend(
            scattered
                .planted
                .iter()
                .map(|p| (p.at, look::PLANTINGS[p.planting].room)),
        );
        for (i, (a, room_a)) in places.iter().enumerate() {
            assert!(may_stand(*a, *room_a), "{a}");
            for (b, room_b) in &places[i + 1..] {
                assert!(a.distance(*b) >= room_a + room_b - 1e-5, "{a} and {b}");
            }
        }
        // The opening view of the box, the floor the walk's check reads, the sign and the town,
        // are clear.
        for clear in [
            Vec2::new(-1.0, 3.0),
            Vec2::from(look::OPENING_AT),
            Vec2::from(look::SIGN_AT),
            Vec2::from(look::TOWN_AT),
            behind_the_opening_place(),
        ] {
            assert!(!may_stand(clear, 0.0), "{clear}");
        }
    }

    #[test]
    fn the_town_stands_round_its_place_inside_its_clear_ground() {
        for piece in look::TOWN {
            let at = town_place(piece).transform_point3(Vec3::ZERO);
            let from = Vec2::new(at.x, at.z).distance(Vec2::from(look::TOWN_AT));
            assert!(
                from < look::CLEAR_ROUND_TOWN - 0.5,
                "{} at {from} m",
                piece.file
            );
            let edge = scene::FLOOR_HALF - 0.5;
            assert!(
                at.x.abs() < edge && at.z.abs() < edge,
                "{} off the floor",
                piece.file
            );
            assert!(at.y.abs() < 1e-4 || piece.at[1] > 0.0, "{}", piece.file);
        }
        // Its front (+Z, unturned) faces the opening place, near enough.
        let unturned = look::Piece {
            file: "",
            at: [0.0; 3],
            quarters: 0,
        };
        let front = town_place(&unturned).transform_vector3(Vec3::Z).normalize();
        let toward = (Vec2::from(look::OPENING_AT) - Vec2::from(look::TOWN_AT)).normalize();
        assert!(front.x * toward.x + front.z * toward.y > 0.99);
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
    fn each_kind_stands_on_the_floor() {
        let bounds = Kind::Box.mesh().bounds();
        assert!(bounds.min.y.abs() < 1e-5 && (bounds.max.y - 1.0).abs() < 1e-5);
        assert!(Kind::Boulder.mesh().bounds().min.y.abs() < 1e-5);
    }
}
