//! A glTF file's rigs (the additions plan, checkpoint 10, behind `scenes`): its skins, which bind
//! a mesh's vertices to joints (nodes) with weights, and its clips, which move nodes over time.
//! A clip's pose at a time is every node's translation, rotation and scale; the pose's world
//! matrices and a skin's inverse bind matrices give the joints' matrices a vertex shader blends
//! (saya-gfx's `skin`, saya-wgsl's `skin`).
//!
//! As glTF has it: a skinned vertex is `Σ weight × world(joint) × inverse_bind(joint) × position`,
//! in the scene's space, whatever node holds the mesh (that node's own transform is ignored). A
//! rotation is interpolated along the sphere (slerp); a cubic spline by its tangents; a channel's
//! time held at its first and last key outside its range. Two poses of one scene blend
//! ([`Pose::blend`]), whole or over some nodes only ([`Pose::blend_some`], with [`below`] naming a
//! limb: a kick's leg over a run's stride, arms carrying something over walking legs; soccer-sim's
//! wish). When and how much to blend is the layer above saya's; morph targets' weights aren't read.

use crate::scenes::{IDENTITY, Matrix, Scene, multiply};

/// One node's place relative to its parent, as its parts: what a clip moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trs {
    pub translation: [f32; 3],
    /// A unit quaternion: x, y, z, w.
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl Default for Trs {
    fn default() -> Self {
        Self {
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
        }
    }
}

impl Trs {
    /// `s` of the way from this to `other` (clamped to 0 to 1): the translation and the scale along
    /// a straight line, the rotation along the sphere's shorter arc.
    pub fn blend(&self, other: &Trs, s: f32) -> Trs {
        let s = s.clamp(0.0, 1.0);
        let line = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * s);
        Trs {
            translation: line(self.translation, other.translation),
            rotation: slerp(self.rotation, other.rotation, s),
            scale: line(self.scale, other.scale),
        }
    }

    /// Its matrix: translation × rotation × scale, column-major.
    pub fn matrix(&self) -> Matrix {
        let [x, y, z, w] = self.rotation;
        let [sx, sy, sz] = self.scale;
        let [tx, ty, tz] = self.translation;
        [
            [
                (1.0 - 2.0 * (y * y + z * z)) * sx,
                2.0 * (x * y + z * w) * sx,
                2.0 * (x * z - y * w) * sx,
                0.0,
            ],
            [
                2.0 * (x * y - z * w) * sy,
                (1.0 - 2.0 * (x * x + z * z)) * sy,
                2.0 * (y * z + x * w) * sy,
                0.0,
            ],
            [
                2.0 * (x * z + y * w) * sz,
                2.0 * (y * z - x * w) * sz,
                (1.0 - 2.0 * (x * x + y * y)) * sz,
                0.0,
            ],
            [tx, ty, tz, 1.0],
        ]
    }
}

/// A skin: the joints (nodes) a mesh's vertices are bound to, each with the matrix that takes the
/// mesh from its bind pose into the joint's space.
#[derive(Clone, Debug, PartialEq)]
pub struct Skin {
    pub name: Option<String>,
    /// Each joint, by index into [`Scene::nodes`]; a vertex's joint numbers index this list.
    pub joints: Vec<usize>,
    /// Each joint's inverse bind matrix (the identity where the file gives none).
    pub inverse_binds: Vec<Matrix>,
}

impl Skin {
    /// Each joint's matrix in `pose`'s world matrices (from [`Pose::world`]): what a vertex
    /// bound to it is moved by, `world(joint) × inverse_bind(joint)`.
    pub fn joint_matrices(&self, world: &[Matrix]) -> Vec<Matrix> {
        self.joints
            .iter()
            .zip(&self.inverse_binds)
            .map(|(&joint, inverse_bind)| multiply(&world[joint], inverse_bind))
            .collect()
    }
}

/// What a channel moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Translation,
    Rotation,
    Scale,
}

/// How a channel goes from one key to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interpolation {
    Linear,
    /// Each key held until the next.
    Step,
    /// A cubic Hermite spline: each key's value comes with its in and out tangents.
    CubicSpline,
}

/// One channel of a clip: a node's translation, rotation or scale at each key's time.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    /// The node it moves, by index into [`Scene::nodes`].
    pub node: usize,
    pub target: Target,
    pub interpolation: Interpolation,
    /// Each key's time in seconds, rising.
    pub times: Vec<f32>,
    /// Each key's value (xyz, or a quaternion's xyzw); for a cubic spline three a key: its in
    /// tangent, its value, its out tangent.
    pub values: Vec<[f32; 4]>,
}

impl Channel {
    /// Its value at `time`: held at its first key before it and at its last after.
    pub fn value_at(&self, time: f32) -> [f32; 4] {
        let stride = if self.interpolation == Interpolation::CubicSpline {
            3
        } else {
            1
        };
        let value = |key: usize| self.values[key * stride + stride / 2];
        let last = self.times.len().saturating_sub(1);
        if self.times.is_empty() || self.values.len() < self.times.len() * stride {
            return self.rest();
        }
        if time <= self.times[0] || last == 0 {
            return value(0);
        }
        if time >= self.times[last] {
            return value(last);
        }
        // The key before `time` (the times rise).
        let key = self.times.partition_point(|&t| t <= time) - 1;
        let (t0, t1) = (self.times[key], self.times[key + 1]);
        let span = (t1 - t0).max(1e-9);
        let s = (time - t0) / span;
        let rotation = self.target == Target::Rotation;
        match self.interpolation {
            Interpolation::Step => value(key),
            Interpolation::Linear => {
                if rotation {
                    slerp(value(key), value(key + 1), s)
                } else {
                    lerp(value(key), value(key + 1), s)
                }
            }
            Interpolation::CubicSpline => {
                // glTF's Hermite spline: this key's value and out tangent, the next's in tangent
                // and value, the tangents scaled by the keys' span.
                let (v0, b0) = (self.values[key * 3 + 1], self.values[key * 3 + 2]);
                let (a1, v1) = (self.values[key * 3 + 3], self.values[key * 3 + 4]);
                let (s2, s3) = (s * s, s * s * s);
                let mut out = [0.0; 4];
                for i in 0..4 {
                    out[i] = (2.0 * s3 - 3.0 * s2 + 1.0) * v0[i]
                        + (s3 - 2.0 * s2 + s) * span * b0[i]
                        + (-2.0 * s3 + 3.0 * s2) * v1[i]
                        + (s3 - s2) * span * a1[i];
                }
                if rotation { normalize(out) } else { out }
            }
        }
    }

    /// What a channel with no keys leaves its target at.
    fn rest(&self) -> [f32; 4] {
        match self.target {
            Target::Rotation => [0.0, 0.0, 0.0, 1.0],
            Target::Scale => [1.0, 1.0, 1.0, 0.0],
            Target::Translation => [0.0; 4],
        }
    }
}

/// A clip: channels moving nodes over its length.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub name: Option<String>,
    pub channels: Vec<Channel>,
    /// Its length in seconds: its last key's time.
    pub duration: f32,
}

impl Clip {
    /// Every node's place at `time` seconds into the clip: what its channels say, and the rest of
    /// each node's parts as `scene` has them. A loop is the caller's: `time % duration`.
    pub fn pose(&self, scene: &Scene, time: f32) -> Pose {
        let mut pose = Pose::rest(scene);
        for channel in &self.channels {
            let Some(trs) = pose.local.get_mut(channel.node) else {
                continue;
            };
            let [x, y, z, w] = channel.value_at(time);
            match channel.target {
                Target::Translation => trs.translation = [x, y, z],
                Target::Rotation => trs.rotation = normalize([x, y, z, w]),
                Target::Scale => trs.scale = [x, y, z],
            }
        }
        pose
    }
}

/// Every node's place relative to its parent: a clip's at a time, or the file's own.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub local: Vec<Trs>,
}

impl Pose {
    /// The file's own: each node as it was read.
    pub fn rest(scene: &Scene) -> Self {
        Self {
            local: scene.nodes.iter().map(|n| n.rest).collect(),
        }
    }

    /// `s` of the way from this pose to `other`, a pose of the same scene: every node's parts
    /// blended ([`Trs::blend`]).
    pub fn blend(&self, other: &Pose, s: f32) -> Pose {
        Pose {
            local: self
                .local
                .iter()
                .zip(&other.local)
                .map(|(a, b)| a.blend(b, s))
                .collect(),
        }
    }

    /// `s` of the way from this pose to `other` for `nodes` alone (indices into the scene's
    /// nodes; [`below`] gives a limb's), every other node as this pose has it: a layer over a
    /// whole clip. A node out of range is left out.
    pub fn blend_some(&self, other: &Pose, s: f32, nodes: &[usize]) -> Pose {
        let mut blended = self.clone();
        for &node in nodes {
            if let (Some(mine), Some(theirs)) = (blended.local.get_mut(node), other.local.get(node))
            {
                *mine = mine.blend(theirs, s);
            }
        }
        blended
    }

    /// Each node's place in the world in this pose, down from `scene`'s roots (a node the default
    /// scene doesn't hold: its own alone).
    pub fn world(&self, scene: &Scene) -> Vec<Matrix> {
        let mut world: Vec<Matrix> = self.local.iter().map(Trs::matrix).collect();
        let mut stack: Vec<(usize, Matrix)> = scene.roots.iter().map(|&r| (r, IDENTITY)).collect();
        while let Some((index, above)) = stack.pop() {
            let placed = multiply(&above, &self.local[index].matrix());
            world[index] = placed;
            stack.extend(scene.nodes[index].children.iter().map(|&c| (c, placed)));
        }
        world
    }
}

fn lerp(a: [f32; 4], b: [f32; 4], s: f32) -> [f32; 4] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * s)
}

fn normalize(q: [f32; 4]) -> [f32; 4] {
    let length = q.iter().map(|v| v * v).sum::<f32>().sqrt();
    if length > 0.0 {
        q.map(|v| v / length)
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

/// `node` and every node under it in `scene`, parents before their children: a limb from its
/// first joint, to blend alone ([`Pose::blend_some`]). Empty for a node the scene doesn't have.
pub fn below(scene: &Scene, node: usize) -> Vec<usize> {
    let mut nodes = Vec::new();
    let mut stack = vec![node];
    while let Some(index) = stack.pop() {
        let Some(found) = scene.nodes.get(index) else {
            continue;
        };
        nodes.push(index);
        stack.extend(found.children.iter().rev());
    }
    nodes
}

/// The rotation `s` of the way from `a` to `b` along the shorter arc of the sphere.
pub fn slerp(a: [f32; 4], b: [f32; 4], s: f32) -> [f32; 4] {
    let mut dot: f32 = (0..4).map(|i| a[i] * b[i]).sum();
    let mut b = b;
    if dot < 0.0 {
        b = b.map(|v| -v);
        dot = -dot;
    }
    if dot > 0.9995 {
        // Nearly the same: a straight line, normalized, is as good and stays finite.
        return normalize(lerp(a, b, s));
    }
    let angle = dot.clamp(-1.0, 1.0).acos();
    let sin = angle.sin();
    let (wa, wb) = (((1.0 - s) * angle).sin() / sin, (s * angle).sin() / sin);
    std::array::from_fn(|i| a[i] * wa + b[i] * wb)
}

/// The file's skins, read with the buffers `get` gives.
pub(crate) fn read_skins<'s, F>(gltf: &gltf::Gltf, get: F) -> Result<Vec<Skin>, String>
where
    F: Clone + for<'b> Fn(gltf::Buffer<'b>) -> Option<&'s [u8]>,
{
    let skins: Vec<gltf::Skin<'_>> = gltf.skins().collect();
    skins
        .iter()
        .map(|skin| {
            let joints: Vec<usize> = skin.joints().map(|j| j.index()).collect();
            let inverse_binds: Vec<Matrix> = skin
                .reader(get.clone())
                .read_inverse_bind_matrices()
                .map_or_else(|| vec![IDENTITY; joints.len()], Iterator::collect);
            if inverse_binds.len() != joints.len() {
                return Err(format!(
                    "skin {} has {} inverse bind matrices for its {} joints",
                    skin.index(),
                    inverse_binds.len(),
                    joints.len()
                ));
            }
            Ok(Skin {
                name: skin.name().map(str::to_owned),
                joints,
                inverse_binds,
            })
        })
        .collect()
}

/// The file's clips, read with the buffers `get` gives. A channel moving a morph target's
/// weights is left out.
pub(crate) fn read_clips<'s, F>(gltf: &gltf::Gltf, get: F) -> Result<Vec<Clip>, String>
where
    F: Clone + for<'b> Fn(gltf::Buffer<'b>) -> Option<&'s [u8]>,
{
    use gltf::animation::util::ReadOutputs;
    use gltf::animation::{Interpolation as Gi, Property};
    let mut clips = Vec::new();
    for animation in gltf.animations() {
        let mut channels = Vec::new();
        let mut duration: f32 = 0.0;
        let listed: Vec<gltf::animation::Channel<'_>> = animation.channels().collect();
        for channel in &listed {
            let target = match channel.target().property() {
                Property::Translation => Target::Translation,
                Property::Rotation => Target::Rotation,
                Property::Scale => Target::Scale,
                Property::MorphTargetWeights => continue,
            };
            let reader = channel.reader(get.clone());
            let times: Vec<f32> = reader
                .read_inputs()
                .ok_or_else(|| format!("clip {}: a channel with no times", animation.index()))?
                .collect();
            let values: Vec<[f32; 4]> = match reader.read_outputs() {
                Some(ReadOutputs::Translations(t)) => t.map(|[x, y, z]| [x, y, z, 0.0]).collect(),
                Some(ReadOutputs::Scales(s)) => s.map(|[x, y, z]| [x, y, z, 0.0]).collect(),
                Some(ReadOutputs::Rotations(r)) => r.into_f32().collect(),
                _ => {
                    return Err(format!(
                        "clip {}: a channel with no values",
                        animation.index()
                    ));
                }
            };
            let interpolation = match channel.sampler().interpolation() {
                Gi::Linear => Interpolation::Linear,
                Gi::Step => Interpolation::Step,
                Gi::CubicSpline => Interpolation::CubicSpline,
            };
            let stride = if interpolation == Interpolation::CubicSpline {
                3
            } else {
                1
            };
            if values.len() != times.len() * stride || times.windows(2).any(|w| w[1] < w[0]) {
                return Err(format!(
                    "clip {}: a channel's {} values for its {} times, or its times out of order",
                    animation.index(),
                    values.len(),
                    times.len()
                ));
            }
            duration = duration.max(times.last().copied().unwrap_or(0.0));
            channels.push(Channel {
                node: channel.target().node().index(),
                target,
                interpolation,
                times,
                values,
            });
        }
        clips.push(Clip {
            name: animation.name().map(str::to_owned),
            channels,
            duration,
        });
    }
    Ok(clips)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        (0..4).all(|i| (a[i] - b[i]).abs() < 1e-5)
    }

    #[test]
    fn a_quarter_turn_s_matrix_turns_x_to_y() {
        let half = std::f32::consts::FRAC_PI_4;
        let trs = Trs {
            translation: [1.0, 2.0, 3.0],
            rotation: [0.0, 0.0, half.sin(), half.cos()],
            scale: [2.0, 1.0, 1.0],
        };
        let m = trs.matrix();
        // x (scaled by 2) turned a quarter about z is 2y; then moved.
        assert!(close(m[0], [0.0, 2.0, 0.0, 0.0]));
        assert!(close(m[1], [-1.0, 0.0, 0.0, 0.0]));
        assert!(close(m[3], [1.0, 2.0, 3.0, 1.0]));
        assert_eq!(Trs::default().matrix(), IDENTITY);
    }

    #[test]
    fn parts_blend_along_a_line_and_a_rotation_along_the_sphere() {
        let quarter = std::f32::consts::FRAC_PI_4;
        let from = Trs::default();
        let to = Trs {
            translation: [2.0, 0.0, -4.0],
            rotation: [0.0, quarter.sin(), 0.0, quarter.cos()],
            scale: [3.0, 1.0, 1.0],
        };
        let half = from.blend(&to, 0.5);
        assert_eq!(half.translation, [1.0, 0.0, -2.0]);
        assert_eq!(half.scale, [2.0, 1.0, 1.0]);
        let eighth = std::f32::consts::FRAC_PI_8;
        assert!(close(half.rotation, [0.0, eighth.sin(), 0.0, eighth.cos()]));
        // Held to the ends.
        assert_eq!(from.blend(&to, -1.0), from);
        assert_eq!(from.blend(&to, 2.0).translation, to.translation);
    }

    #[test]
    fn a_pose_blends_some_nodes_and_leaves_the_rest() {
        let moved = Trs {
            translation: [0.0, 2.0, 0.0],
            ..Trs::default()
        };
        let rest = Pose {
            local: vec![Trs::default(); 3],
        };
        let kick = Pose {
            local: vec![moved; 3],
        };
        let whole = rest.blend(&kick, 0.5);
        assert!(whole.local.iter().all(|t| t.translation == [0.0, 1.0, 0.0]));
        let some = rest.blend_some(&kick, 0.5, &[2, 9]);
        assert_eq!(some.local[0], Trs::default());
        assert_eq!(some.local[1], Trs::default());
        assert_eq!(some.local[2].translation, [0.0, 1.0, 0.0]);
    }

    #[test]
    fn slerp_goes_along_the_shorter_arc_at_an_even_pace() {
        let quarter = [
            0.0,
            0.0,
            std::f32::consts::FRAC_PI_4.sin(),
            std::f32::consts::FRAC_PI_4.cos(),
        ];
        let identity = [0.0, 0.0, 0.0, 1.0];
        // Half of a quarter turn is an eighth.
        let eighth = std::f32::consts::FRAC_PI_8;
        assert!(close(
            slerp(identity, quarter, 0.5),
            [0.0, 0.0, eighth.sin(), eighth.cos()]
        ));
        // The same rotation written with every sign flipped is the same arc.
        let flipped = quarter.map(|v| -v);
        assert!(close(
            slerp(identity, flipped, 0.5),
            [0.0, 0.0, eighth.sin(), eighth.cos()]
        ));
        assert!(close(slerp(identity, quarter, 0.0), identity));
        assert!(close(slerp(identity, quarter, 1.0), quarter));
    }

    #[test]
    fn a_channel_holds_its_ends_and_interpolates_as_it_says() {
        let linear = Channel {
            node: 0,
            target: Target::Translation,
            interpolation: Interpolation::Linear,
            times: vec![1.0, 2.0],
            values: vec![[0.0; 4], [4.0, 2.0, 0.0, 0.0]],
        };
        assert!(close(linear.value_at(0.0), [0.0; 4]));
        assert!(close(linear.value_at(1.25), [1.0, 0.5, 0.0, 0.0]));
        assert!(close(linear.value_at(9.0), [4.0, 2.0, 0.0, 0.0]));
        let step = Channel {
            interpolation: Interpolation::Step,
            ..linear.clone()
        };
        assert!(close(step.value_at(1.9), [0.0; 4]));
        // A spline with flat tangents eases: a quarter of the way along in time is less than a
        // quarter of the way in value, half is half.
        let spline = Channel {
            interpolation: Interpolation::CubicSpline,
            values: vec![
                [0.0; 4],
                [0.0; 4],
                [0.0; 4],
                [0.0; 4],
                [4.0, 0.0, 0.0, 0.0],
                [0.0; 4],
            ],
            ..linear
        };
        assert!(close(spline.value_at(1.5), [2.0, 0.0, 0.0, 0.0]));
        assert!(spline.value_at(1.25)[0] < 1.0);
    }
}
