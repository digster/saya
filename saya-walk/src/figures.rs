//! The walk's figures (the additions plan, checkpoint 10): Kenney's Mini Characters' rigged
//! figure (`assets/kenney/characters/`, CC0; A11, A12), read whole by name at the start and drawn
//! skinned on the GPU. Figures walk a loop round the yard, and the walker is one in the views that
//! see them (it stood in for by a capsule until now), walking, running or standing as they do.
//!
//! Each frame every figure's clip is posed at its time (saya-assets' `rigs`), its joints'
//! matrices written end to end into one buffer (saya-gfx's `JointBuffer`), and each of the file's
//! meshes drawn for every figure in one call, its copies pointing at their own matrices
//! (saya-gfx's `SkinnedInstance`, saya-wgsl's `skin`); the shadow passes draw them the same way.
//! A clip loops by its length; blending one into another is the layer above saya's to do.

use std::collections::HashMap;

use glam::{Mat4, Vec3};
use saya_assets::rigs::Pose;
use saya_assets::scenes::{self, Scene, transform_point};
use saya_gfx::instances::InstanceBatch;
use saya_gfx::mesh::{MeshBuffers, MeshVertex};
use saya_gfx::pipeline::{LayoutBuilder, PipelineBuilder, shader};
use saya_gfx::skin::{JointBuffer, JointMatrix, SkinBuffer, SkinVertex, SkinnedInstance};
use saya_gfx::target::DEPTH_FORMAT;
use saya_gfx::texture::{Sampling, Texture, TextureUse};
use saya_post::HDR_FORMAT;

use crate::materials::{Material, white};
use crate::models::{block_of, mesh_of, read_scene, sampling_of, seen_of};
use crate::{WalkError, look, shaders};

/// What a figure is doing, and so which of the file's clips it plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gait {
    Idle,
    Walk,
    Sprint,
}

/// One figure this frame: where it stands, which way it faces (its turn about the upright from
/// facing +Z), what it's doing, and how far into that clip it is (seconds; looped).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Figure {
    pub at: Vec3,
    pub facing: f32,
    pub gait: Gait,
    pub time: f32,
}

/// One of the file's skinned meshes: its buffers, its skin, its material, and its copies.
struct Part {
    mesh: MeshBuffers,
    skin: SkinBuffer,
    skin_index: usize,
    material: usize,
    copies: InstanceBatch<SkinnedInstance>,
}

/// The figure's file, its parts, and what poses and draws every figure.
pub struct Figures {
    /// The file, kept to pose (its own: the walk is handed between threads on iOS).
    scene: Scene,
    parts: Vec<Part>,
    materials: Vec<Material>,
    /// Each skin's first matrix within a figure's, and a figure's matrices in all.
    skin_starts: Vec<usize>,
    per_figure: usize,
    /// Each gait's clip, by index into the file's.
    clips: HashMap<Gait, usize>,
    /// What scales and lifts the file's figure to stand `look::FIGURE_HEIGHT` tall on the floor.
    fit: Mat4,
    joints: JointBuffer,
    joints_layout: wgpu::BindGroupLayout,
    joints_group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    count: usize,
}

impl Figures {
    /// Reads the figure's file and builds what draws it: in the scene pass (reading the frame's
    /// group 0 and a material's group 1, at `samples` a pixel) and the shadow pass (reading
    /// `shadow_layout`). A file that can't be read, or has no rig, stops the start, naming it.
    pub async fn load(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame_layout: &wgpu::BindGroupLayout,
        material_layout: &wgpu::BindGroupLayout,
        shadow_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Result<Self, WalkError> {
        let name = look::FIGURE_FILE;
        let scene: Scene = (*read_scene(name).await?).clone();
        let refused = |why: &str| WalkError::Model(format!("{name}: {why}"));

        // Its materials, each base colour's picture on the GPU once.
        let white = white(device, queue);
        let mut textures: HashMap<usize, Texture> = HashMap::new();
        let mut materials = Vec::new();
        let default = scenes::Material::default();
        for material in scene.materials.iter().chain(std::iter::once(&default)) {
            let (texture, sampling) = match material.base_color_texture {
                Some(reference) => {
                    let texture = &scene.textures[reference.texture];
                    if let std::collections::hash_map::Entry::Vacant(entry) =
                        textures.entry(texture.image)
                    {
                        let pixels = &scene.images[texture.image];
                        entry.insert(
                            Texture::from_pixels(
                                device,
                                queue,
                                name,
                                (pixels.width, pixels.height),
                                &pixels.rgba,
                                TextureUse::Color,
                                texture.mipmaps,
                            )
                            .map_err(|e| refused(&e.to_string()))?,
                        );
                    }
                    (&textures[&texture.image], sampling_of(texture))
                }
                None => (&white, Sampling::LINEAR_CLAMP),
            };
            materials.push(Material::new(
                device,
                material_layout,
                name,
                block_of(material),
                texture,
                sampling,
                seen_of(material),
            ));
        }

        // Its skinned meshes, each primitive a part.
        let mut parts = Vec::new();
        for node in &scene.nodes {
            let (Some(mesh), Some(skin_index)) = (node.mesh, node.skin) else {
                continue;
            };
            for primitive in &scene.meshes[mesh].primitives {
                if primitive.joints.is_empty() {
                    return Err(refused("a skinned node's mesh has no joints"));
                }
                let material = primitive.material.unwrap_or(scene.materials.len());
                let uv = scene
                    .materials
                    .get(material)
                    .and_then(|m| m.base_color_texture)
                    .map_or(scenes::UvTransform::IDENTITY, |r| r.transform);
                parts.push(Part {
                    mesh: MeshBuffers::new(device, name, &mesh_of(primitive, uv)),
                    skin: SkinBuffer::from_parts(
                        device,
                        name,
                        &primitive.joints,
                        &primitive.weights,
                    ),
                    skin_index,
                    material,
                    copies: InstanceBatch::new(device, name, 1),
                });
            }
        }
        if parts.is_empty() {
            return Err(refused("no skinned mesh"));
        }
        let mut skin_starts = Vec::new();
        let mut per_figure = 0;
        for skin in &scene.skins {
            skin_starts.push(per_figure);
            per_figure += skin.joints.len();
        }
        let mut clips = HashMap::new();
        for (gait, clip) in [
            (Gait::Idle, look::FIGURE_IDLE),
            (Gait::Walk, look::FIGURE_WALK),
            (Gait::Sprint, look::FIGURE_SPRINT),
        ] {
            let index = scene
                .clips
                .iter()
                .position(|c| c.name.as_deref() == Some(clip))
                .ok_or_else(|| refused(&format!("no clip named {clip}")))?;
            clips.insert(gait, index);
        }
        let fit = fit(&scene);

        let joints_layout = LayoutBuilder::new("figure joints")
            .entry(JointBuffer::layout_entry(0))
            .build(device);
        let joints = JointBuffer::new(device, "figure joints", per_figure * 4);
        let joints_group = joints_group(device, &joints_layout, &joints);
        let module = shader(device, "figures", shaders::SCENE);
        let buffers = [
            MeshVertex::layout(),
            SkinnedInstance::layout(),
            SkinVertex::layout(),
        ];
        let pipeline = PipelineBuilder::new("figures", &module)
            .groups(&[frame_layout, material_layout, &joints_layout])
            .vertex("skinned_vs", &buffers)
            .fragment("textured_fs", &[HDR_FORMAT.into()])
            .cull(wgpu::Face::Back)
            .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
            .samples(samples)
            .build(device);
        let shadow_module = shader(device, "figures shadow", shaders::SHADOW);
        let shadow_pipeline = PipelineBuilder::new("figures shadow", &shadow_module)
            .groups(&[shadow_layout, &joints_layout])
            .vertex("skinned_vs", &buffers)
            .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
            .build(device);
        tracing::info!(
            "read the figure {name}: {} parts, {} joints, {} clips",
            parts.len(),
            per_figure,
            scene.clips.len()
        );
        Ok(Self {
            scene,
            parts,
            materials,
            skin_starts,
            per_figure,
            clips,
            fit,
            joints,
            joints_layout,
            joints_group,
            pipeline,
            shadow_pipeline,
            count: 0,
        })
    }

    /// Poses every one of `figures` and writes their joints' matrices and copies for the next
    /// draws.
    pub fn update(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, figures: &[Figure]) {
        let mut matrices: Vec<JointMatrix> = Vec::with_capacity(figures.len() * self.per_figure);
        let mut copies: Vec<Vec<SkinnedInstance>> = vec![Vec::new(); self.parts.len()];
        for figure in figures {
            let clip = &self.scene.clips[self.clips[&figure.gait]];
            let time = if clip.duration > 0.0 {
                figure.time.rem_euclid(clip.duration)
            } else {
                0.0
            };
            let world = clip.pose(&self.scene, time).world(&self.scene);
            let first = matrices.len();
            for skin in &self.scene.skins {
                matrices.extend(skin.joint_matrices(&world));
            }
            let place =
                Mat4::from_translation(figure.at) * Mat4::from_rotation_y(figure.facing) * self.fit;
            for (part, copies) in self.parts.iter().zip(&mut copies) {
                let start = first + self.skin_starts[part.skin_index];
                let count = self.scene.skins[part.skin_index].joints.len();
                copies.push(SkinnedInstance::new(
                    place,
                    [1.0; 4],
                    start as u32,
                    count as u32,
                ));
            }
        }
        if self.joints.write(device, queue, &matrices) {
            self.joints_group = joints_group(device, &self.joints_layout, &self.joints);
        }
        for (part, copies) in self.parts.iter_mut().zip(&copies) {
            part.copies.write(device, queue, copies);
        }
        self.count = figures.len();
    }

    /// Draws every figure into the scene pass (whose group 0 is the frame's); returns the draws.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> u32 {
        if self.count == 0 {
            return 0;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(2, &self.joints_group, &[]);
        let mut draws = 0;
        for part in &self.parts {
            pass.set_bind_group(1, &self.materials[part.material].group, &[]);
            part.skin.bind(pass);
            draws += part.copies.draw(pass, &part.mesh).0;
        }
        draws
    }

    /// Draws every figure into a shadow pass (whose group 0 is its light's view); returns the
    /// draws.
    pub fn draw_shadows(&self, pass: &mut wgpu::RenderPass<'_>) -> u32 {
        if self.count == 0 {
            return 0;
        }
        pass.set_pipeline(&self.shadow_pipeline);
        pass.set_bind_group(1, &self.joints_group, &[]);
        let mut draws = 0;
        for part in &self.parts {
            part.skin.bind(pass);
            draws += part.copies.draw(pass, &part.mesh).0;
        }
        draws
    }

    /// How many figures the last update placed.
    pub fn count(&self) -> usize {
        self.count
    }

    /// How many joints' matrices a figure has.
    pub fn joints_per_figure(&self) -> usize {
        self.per_figure
    }

    /// How long `gait`'s clip is, in seconds.
    pub fn clip_length(&self, gait: Gait) -> f32 {
        self.scene.clips[self.clips[&gait]].duration
    }
}

/// The joints' buffer bound as the figures' group.
fn joints_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    joints: &JointBuffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figure joints"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: joints.buffer().as_entire_binding(),
        }],
    })
}

/// What scales the file's figure to `look::FIGURE_HEIGHT` and stands its lowest point on the
/// floor: from its parts skinned in the file's rest pose.
fn fit(scene: &Scene) -> Mat4 {
    let world = Pose::rest(scene).world(scene);
    let joints: Vec<Vec<JointMatrix>> = scene
        .skins
        .iter()
        .map(|skin| skin.joint_matrices(&world))
        .collect();
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for node in &scene.nodes {
        let (Some(mesh), Some(skin)) = (node.mesh, node.skin) else {
            continue;
        };
        for primitive in &scene.meshes[mesh].primitives {
            for (p, (j, w)) in primitive
                .positions
                .iter()
                .zip(primitive.joints.iter().zip(&primitive.weights))
            {
                let y: f32 = (0..4)
                    .map(|k| w[k] * transform_point(&joints[skin][j[k] as usize], *p)[1])
                    .sum();
                (low, high) = (low.min(y), high.max(y));
            }
        }
    }
    let height = (high - low).max(1e-3);
    let scale = look::FIGURE_HEIGHT / height;
    Mat4::from_scale(Vec3::splat(scale)) * Mat4::from_translation(Vec3::new(0.0, -low, 0.0))
}

/// Where the `index`th of `count` figures walking the yard's loop is at `time` seconds, which way
/// it faces (along the loop), and how far into its walk it is.
pub fn on_the_loop(index: usize, count: usize, time: f64) -> Figure {
    let [x, z] = look::FIGURE_LOOP_CENTRE;
    let radius = f64::from(look::FIGURE_LOOP_RADIUS);
    let start = std::f64::consts::TAU * index as f64 / count.max(1) as f64;
    // Anticlockwise seen from above, at the walking speed.
    let angle = start + f64::from(look::FIGURE_SPEED) * time / radius;
    let (sin, cos) = angle.sin_cos();
    let at = Vec3::new(x + (radius * cos) as f32, 0.0, z + (radius * sin) as f32);
    // Its way: along the loop's tangent, (−sin, cos) in x and z.
    let facing = (-sin as f32).atan2(cos as f32);
    Figure {
        at,
        facing,
        gait: Gait::Walk,
        time: (time + index as f64 * 0.37) as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_on_the_loop_stays_on_it_and_faces_along_it() {
        let centre = Vec3::new(
            look::FIGURE_LOOP_CENTRE[0],
            0.0,
            look::FIGURE_LOOP_CENTRE[1],
        );
        for time in [0.0, 1.7, 30.0] {
            for index in 0..3 {
                let figure = on_the_loop(index, 3, time);
                let out = figure.at - centre;
                assert!((out.length() - look::FIGURE_LOOP_RADIUS).abs() < 1e-3);
                // Facing +Z turned by `facing` is square to the way out from the centre.
                let way = Mat4::from_rotation_y(figure.facing).transform_vector3(Vec3::Z);
                assert!(way.dot(out).abs() < 1e-3, "{way} against {out}");
                // A moment later it's further along the way it faces.
                let next = on_the_loop(index, 3, time + 0.1).at;
                assert!((next - figure.at).dot(way) > 0.0);
            }
        }
        // Spaced evenly: the three start a third of the loop apart.
        let a = on_the_loop(0, 3, 0.0).at - centre;
        let b = on_the_loop(1, 3, 0.0).at - centre;
        assert!((a.angle_between(b) - std::f32::consts::TAU / 3.0).abs() < 1e-3);
    }
}
