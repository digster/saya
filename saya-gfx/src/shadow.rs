//! Shadow maps for directional lights (graphics library plan, checkpoint 1; moved here from
//! Rubirium's renderer, where two fixed lights cast them).
//!
//! One depth texture holds every light's map as a layer. Each light has its own view (world to
//! its map) in a small uniform buffer, bound as group 0 of the shadow pass, so a pass draws the
//! scene's casters once a light with nothing but that group changed. A lit shader reads all the
//! maps as one 2D array through a comparison sampler: `saya-wgsl`'s `shadows::shadow_lit` is the
//! lookup, percentage-closer filtered.
//!
//! A light's view is an orthographic box round the scene, seen from the light
//! ([`directional_view_proj`]): a directional light's rays are parallel, so its map needs no
//! perspective, only to hold everything that casts or catches a shadow.
//!
//! For a larger world (the additions plan, checkpoint 7, decision A10), [`cascades`] cuts a
//! camera's view into up to four rings, each with its own light's view and a layer of the maps
//! (make the maps with that many layers): the nearest ring sharpest, each fitted to a sphere round
//! its part of the view (the same size whichever way the camera turns) and moved only in whole
//! texels of its map, so a shadow's edge doesn't swim as the camera turns or walks. `saya-wgsl`'s
//! `shadows::cascaded_lit` reads them, from a [`CascadeBlock`].
//!
//! The shadow pass's vertex shaders take the view as `ShadowView` at `@group(0) @binding(0)`:
//!
//! ```wgsl
//! struct ShadowView { view_proj: mat4x4f }
//! @group(0) @binding(0) var<uniform> shadow: ShadowView;
//! ```

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

use crate::target::DEPTH_FORMAT;

/// The view a shadow pass draws through: world to one light's map. Its WGSL twin is
/// `ShadowView` (above).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ShadowView {
    pub view_proj: [[f32; 4]; 4],
}

/// Every light's shadow map (one texture, a layer each), and what draws into them.
#[derive(Debug)]
pub struct ShadowMaps {
    texture: wgpu::Texture,
    /// The maps seen as one 2D array, for lit shaders.
    array: wgpu::TextureView,
    /// Each layer as a depth attachment.
    layers: Vec<wgpu::TextureView>,
    /// Each light's view, and its group for the shadow pass.
    views: Vec<wgpu::Buffer>,
    groups: Vec<wgpu::BindGroup>,
    size: u32,
}

impl ShadowMaps {
    /// The shadow pass's group 0: one light's view, for the vertex stage.
    pub fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow view"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        })
    }

    /// The comparison sampler a lit shader reads the maps through: each tap filtered over the
    /// four texels round it, lit where the stored depth is at least the point's.
    pub fn sampler(device: &wgpu::Device) -> wgpu::Sampler {
        device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadows"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..wgpu::SamplerDescriptor::default()
        })
    }

    /// Maps for `lights` lights (at least 1), each `map_size` texels a side, with each light's
    /// view buffer and group made through `layout` (from [`Self::layout`]).
    pub fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        map_size: u32,
        lights: u32,
    ) -> Self {
        let lights = lights.max(1);
        let size = map_size.max(1);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow maps"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: lights,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2Array),
        });
        let array = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..wgpu::TextureViewDescriptor::default()
        });
        let views: Vec<wgpu::Buffer> = (0..lights)
            .map(|_| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("shadow view"),
                    size: std::mem::size_of::<ShadowView>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            })
            .collect();
        let groups = views
            .iter()
            .map(|view| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("shadow view"),
                    layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: view.as_entire_binding(),
                    }],
                })
            })
            .collect();
        let layers = (0..lights)
            .map(|light| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("shadow map"),
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: light,
                    array_layer_count: Some(1),
                    ..wgpu::TextureViewDescriptor::default()
                })
            })
            .collect();
        Self {
            texture,
            array,
            layers,
            views,
            groups,
            size,
        }
    }

    /// The maps' texture, for a census.
    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    /// Every light's map as one 2D array (layer `k` is light `k`'s), for a lit shader's group.
    pub fn array(&self) -> &wgpu::TextureView {
        &self.array
    }

    /// Texels along a map's side.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// How many lights have maps.
    pub fn lights(&self) -> usize {
        self.layers.len()
    }

    /// Sets light `light`'s view: world to its map, as [`directional_view_proj`] gives it.
    pub fn set_view(&self, queue: &wgpu::Queue, light: usize, view_proj: Mat4) {
        queue.write_buffer(
            &self.views[light],
            0,
            bytemuck::bytes_of(&ShadowView {
                view_proj: view_proj.to_cols_array_2d(),
            }),
        );
    }

    /// Light `light`'s group for the shadow pass (its view).
    pub fn group(&self, light: usize) -> &wgpu::BindGroup {
        &self.groups[light]
    }

    /// Begins light `light`'s shadow pass: its map cleared to the far plane and its view bound as
    /// group 0. Draw every caster into it with pipelines made for [`DEPTH_FORMAT`] and no colour.
    pub fn begin_pass<'encoder>(
        &self,
        encoder: &'encoder mut wgpu::CommandEncoder,
        light: usize,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> wgpu::RenderPass<'encoder> {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shadow"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.layers[light],
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.groups[light], &[]);
        pass
    }
}

/// Where a directional light's shadow camera stands: twice `radius` out from `centre`, toward
/// the light (`direction` points from the scene toward the light, and its length scales the
/// distance, so pass a unit vector).
pub fn directional_eye(direction: Vec3, centre: Vec3, radius: f32) -> Vec3 {
    centre + direction * radius.max(1e-3) * 2.0
}

/// A directional light's view for its shadow map: an orthographic box round a sphere of
/// `radius` at `centre`, seen from [`directional_eye`]: ±radius across, from 0.1 to four radii
/// deep, as three.js fits a directional light's shadow camera round a scene. WebGPU's clip
/// space: depth 0 at the near plane, 1 at the far.
pub fn directional_view_proj(direction: Vec3, centre: Vec3, radius: f32) -> Mat4 {
    let radius = radius.max(1e-3);
    let eye = directional_eye(direction, centre, radius);
    // Up is +Y unless the light is overhead, where +Y would be the way it looks.
    let up = if direction.normalize_or_zero().y.abs() > 0.999 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let view = glam::camera::rh::view::look_at_mat4(eye, centre, up);
    let projection = glam::camera::rh::proj::directx::orthographic(
        -radius,
        radius,
        -radius,
        radius,
        0.1,
        radius * 4.0,
    );
    projection * view
}

/// How a camera's view is cut into cascades.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CascadeSettings {
    /// How many (1 to 4): one layer of the maps each.
    pub count: u32,
    /// How far along the camera's look shadows reach: the last cascade's end.
    pub reach: f32,
    /// How the cuts are spread, from 0 (even) to 1 (each ring as much further as it is wider, the
    /// near rings thin): around 0.7 suits a walk.
    pub split: f32,
    /// The share of each cascade's depth over which it blends into the next, so no seam shows.
    pub blend: f32,
    /// How far beyond a cascade toward the light a caster still casts into it: as tall as the
    /// tallest thing that can stand between the light and the ground.
    pub caster_reach: f32,
}

impl Default for CascadeSettings {
    fn default() -> Self {
        Self {
            count: 3,
            reach: 60.0,
            split: 0.7,
            blend: 0.15,
            caster_reach: 40.0,
        }
    }
}

/// A perspective camera as its cascades see it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CascadeCamera {
    pub eye: Vec3,
    /// Which way it looks, and which way is up on its drawing: unit length.
    pub forward: Vec3,
    pub up: Vec3,
    /// Its vertical field of view in degrees, its drawing's width over height, and its near
    /// plane.
    pub field_of_view_deg: f32,
    pub aspect: f32,
    pub near: f32,
}

/// One cascade: its light's view (world to its map), how far along the camera's look it
/// reaches, the world size of its map's texels, and the sphere it was fitted to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cascade {
    pub view_proj: Mat4,
    pub far: f32,
    pub texel: f32,
    pub centre: Vec3,
    pub radius: f32,
}

/// Where each cascade ends along the camera's look: `count` cuts from `near` to `reach`, spread
/// between even (`split` 0) and logarithmic (1), the last at `reach`.
pub fn cascade_splits(near: f32, settings: &CascadeSettings) -> Vec<f32> {
    let count = settings.count.clamp(1, 4);
    let near = near.max(1e-3);
    let reach = settings.reach.max(near * 2.0);
    (1..=count)
        .map(|i| {
            let share = i as f32 / count as f32;
            let even = near + (reach - near) * share;
            let logarithmic = near * (reach / near).powf(share);
            even + (logarithmic - even) * settings.split.clamp(0.0, 1.0)
        })
        .collect()
}

/// The sphere round the part of a camera's view from `start` to `end` along its look: its
/// distance along the look and its radius. Only the lens decides it, never which way the camera
/// faces, so a cascade's size, and so its texels, stay the same as it turns.
fn slice_sphere(camera: &CascadeCamera, start: f32, end: f32) -> (f32, f32) {
    let tan = (camera.field_of_view_deg.to_radians() / 2.0).tan();
    let corner = (1.0 + camera.aspect * camera.aspect).sqrt() * tan;
    // The half diagonals of the slice's near and far ends.
    let (near_half, far_half) = (start * corner, end * corner);
    // The point on the look as far from the near end's corners as from the far end's, held
    // within the slice.
    let along = ((end * end + far_half * far_half - start * start - near_half * near_half)
        / (2.0 * (end - start).max(1e-6)))
    .clamp(start, end);
    let radius = ((along - start).powi(2) + near_half * near_half)
        .sqrt()
        .max(((end - along).powi(2) + far_half * far_half).sqrt());
    (along, radius)
}

/// The light's turn alone (its view with no move): what a cascade's centre is snapped in.
fn light_turn(toward_light: Vec3) -> Mat4 {
    let toward = toward_light.normalize_or_zero();
    let up = if toward.y.abs() > 0.999 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    glam::camera::rh::view::look_to_mat4(Vec3::ZERO, -toward, up)
}

/// The camera's cascades for a directional light shining from `toward_light` (from the scene
/// toward the light), each its own layer of maps `map_size` texels a side.
pub fn cascades(
    camera: &CascadeCamera,
    toward_light: Vec3,
    settings: &CascadeSettings,
    map_size: u32,
) -> Vec<Cascade> {
    let toward = toward_light.normalize_or_zero();
    let turn = light_turn(toward);
    let back = turn.inverse();
    let size = map_size.max(1) as f32;
    let mut start = camera.near.max(1e-3);
    cascade_splits(camera.near, settings)
        .into_iter()
        .map(|end| {
            let (along, radius) = slice_sphere(camera, start, end);
            start = end;
            let texel = 2.0 * radius / size;
            // The centre, moved in the light's view to the nearest whole texel of the map.
            let centre = camera.eye + camera.forward * along;
            let mut seen = turn.transform_point3(centre);
            seen.x = (seen.x / texel).round() * texel;
            seen.y = (seen.y / texel).round() * texel;
            let centre = back.transform_point3(seen);
            let eye = centre + toward * (radius + settings.caster_reach);
            let up = if toward.y.abs() > 0.999 {
                Vec3::Z
            } else {
                Vec3::Y
            };
            let view = glam::camera::rh::view::look_to_mat4(eye, -toward, up);
            let projection = glam::camera::rh::proj::directx::orthographic(
                -radius,
                radius,
                -radius,
                radius,
                0.0,
                2.0 * radius + settings.caster_reach,
            );
            Cascade {
                view_proj: projection * view,
                far: end,
                texel,
                centre,
                radius,
            }
        })
        .collect()
}

/// A camera's cascades as `saya-wgsl`'s `shadows::Cascades` reads them. Its WGSL twin is that
/// struct; a test holds the two to the same layout.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct CascadeBlock {
    pub view_proj: [[[f32; 4]; 4]; 4],
    /// How far along the camera's look each reaches.
    pub far: [f32; 4],
    /// Each one's texel, in world units.
    pub texel: [f32; 4],
    /// How many; the share of each one's reach it blends over; the filter's spread in texels;
    /// the maps' size in texels.
    pub params: [f32; 4],
}

impl CascadeBlock {
    /// `cascades` (up to four) as the block, blended as `settings` says, filtered over
    /// `filter_texels` of maps `map_size` texels a side.
    pub fn new(
        cascades: &[Cascade],
        settings: &CascadeSettings,
        filter_texels: f32,
        map_size: u32,
    ) -> Self {
        let mut block = Self {
            params: [
                cascades.len().clamp(1, 4) as f32,
                settings.blend,
                filter_texels,
                map_size as f32,
            ],
            ..Self::default()
        };
        for (i, cascade) in cascades.iter().take(4).enumerate() {
            block.view_proj[i] = cascade.view_proj.to_cols_array_2d();
            block.far[i] = cascade.far;
            block.texel[i] = cascade.texel;
        }
        block
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera(yaw: f32) -> CascadeCamera {
        let forward = Vec3::new(-yaw.sin(), -0.1, -yaw.cos()).normalize();
        CascadeCamera {
            eye: Vec3::new(1.0, 1.6, 4.0),
            forward,
            up: Vec3::Y,
            field_of_view_deg: 60.0,
            aspect: 1.6,
            near: 0.1,
        }
    }

    const TOWARD_SUN: Vec3 = Vec3::new(-0.7, 0.4, 0.5);

    /// The eight corners of the part of `camera`'s view from `start` to `end`.
    fn corners(camera: &CascadeCamera, start: f32, end: f32) -> Vec<Vec3> {
        let right = camera.forward.cross(camera.up).normalize();
        let up = right.cross(camera.forward);
        let tan = (camera.field_of_view_deg.to_radians() / 2.0).tan();
        let mut out = Vec::new();
        for d in [start, end] {
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                out.push(
                    camera.eye
                        + camera.forward * d
                        + right * (x * d * tan * camera.aspect)
                        + up * (y * d * tan),
                );
            }
        }
        out
    }

    #[test]
    fn the_cuts_run_from_near_to_the_reach_thinner_near_the_camera() {
        let settings = CascadeSettings::default();
        let splits = cascade_splits(0.1, &settings);
        assert_eq!(splits.len(), 3);
        assert!((splits[2] - settings.reach).abs() < 1e-3);
        assert!(splits[0] < splits[1] - splits[0] && splits[1] - splits[0] < splits[2] - splits[1]);
        let even = cascade_splits(
            0.0,
            &CascadeSettings {
                split: 0.0,
                count: 4,
                reach: 40.0,
                ..settings
            },
        );
        assert!((even[1] - 20.0).abs() < 0.01, "{even:?}");
    }

    #[test]
    fn each_cascade_holds_its_part_of_the_view() {
        let settings = CascadeSettings::default();
        let camera = camera(0.4);
        let mut start = camera.near;
        for cascade in cascades(&camera, TOWARD_SUN, &settings, 2048) {
            for corner in corners(&camera, start, cascade.far) {
                let ndc = cascade.view_proj.project_point3(corner);
                assert!(ndc.x.abs() <= 1.0 && ndc.y.abs() <= 1.0, "{ndc}");
                assert!((0.0..=1.0).contains(&ndc.z), "{ndc}");
            }
            // A caster up to its reach further toward the light still lands on the map.
            let above = cascade.centre
                + TOWARD_SUN.normalize() * (cascade.radius + settings.caster_reach * 0.9);
            assert!(cascade.view_proj.project_point3(above).z >= 0.0);
            start = cascade.far;
        }
    }

    #[test]
    fn a_turn_of_the_camera_moves_a_cascade_only_in_whole_texels() {
        let settings = CascadeSettings::default();
        let size = 2048;
        let a = cascades(&camera(0.3), TOWARD_SUN, &settings, size);
        let b = cascades(&camera(0.9), TOWARD_SUN, &settings, size);
        for (a, b) in a.iter().zip(&b) {
            // Its size is the lens's alone.
            assert!((a.radius - b.radius).abs() < 1e-4 && (a.texel - b.texel).abs() < 1e-6);
            // A point on the ground falls at the same place within a texel in both maps: the
            // shadow's edge stays where it is.
            let point = Vec3::new(2.0, 0.0, -3.0);
            let texel_of = |cascade: &Cascade| {
                let ndc = cascade.view_proj.project_point3(point);
                ((ndc.x + 1.0) / 2.0 * size as f32).fract()
            };
            assert!(
                (texel_of(a) - texel_of(b)).abs() < 2e-2,
                "{} vs {}",
                texel_of(a),
                texel_of(b)
            );
        }
    }

    #[test]
    fn the_block_holds_up_to_four_in_order() {
        let settings = CascadeSettings {
            count: 4,
            ..CascadeSettings::default()
        };
        let made = cascades(&camera(0.0), TOWARD_SUN, &settings, 1024);
        let block = CascadeBlock::new(&made, &settings, 2.0, 1024);
        assert_eq!(std::mem::size_of::<CascadeBlock>(), 4 * 64 + 48);
        assert_eq!(block.params, [4.0, settings.blend, 2.0, 1024.0]);
        assert_eq!(block.far[3], made[3].far);
        assert_eq!(block.view_proj[1], made[1].view_proj.to_cols_array_2d());
    }

    #[test]
    fn a_light_s_view_holds_the_whole_scene() {
        for direction in [
            Vec3::new(1.0, 1.0, -1.0).normalize(),
            Vec3::new(-1.0, -1.0, 1.0).normalize(),
            Vec3::Y,
            Vec3::NEG_Y,
        ] {
            let centre = Vec3::new(0.5, -1.0, 2.0);
            let view_proj = directional_view_proj(direction, centre, 3.0);
            // Every corner of the cube inside the sphere of radius 3 lands inside the map.
            for x in [-1.0, 1.0] {
                for y in [-1.0, 1.0] {
                    for z in [-1.0, 1.0] {
                        let corner = centre + Vec3::new(x, y, z) * 3.0 / 3f32.sqrt();
                        let ndc = view_proj.project_point3(corner);
                        assert!(
                            ndc.x.abs() <= 1.0 && ndc.y.abs() <= 1.0,
                            "{direction} {ndc}"
                        );
                        assert!((0.0..=1.0).contains(&ndc.z), "{direction} {ndc}");
                    }
                }
            }
        }
    }

    #[test]
    fn what_faces_the_light_is_nearer_it() {
        let direction = Vec3::new(0.3, 1.0, 0.2).normalize();
        let view_proj = directional_view_proj(direction, Vec3::ZERO, 2.0);
        let toward = view_proj.project_point3(direction);
        let away = view_proj.project_point3(-direction);
        assert!(toward.z < away.z);
    }

    #[test]
    fn the_eye_is_two_radii_out_toward_the_light() {
        let eye = directional_eye(Vec3::X, Vec3::new(0.0, 1.0, 0.0), 1.5);
        assert_eq!(eye, Vec3::new(3.0, 1.0, 0.0));
        // A scene of no size still has a camera a little way off.
        assert!(directional_eye(Vec3::Y, Vec3::ZERO, 0.0).y > 0.0);
    }
}
