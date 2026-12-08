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

#[cfg(test)]
mod tests {
    use super::*;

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
