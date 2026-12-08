//! The walk's sky, the example's (graphics library plan, checkpoint 2): a cube map painted once by
//! `shaders/sky.wesl`, then handed to saya-gfx's [`SkyLight`], which makes its mip chain and sums
//! its light into nine numbers. The scene is lit by it all round, and the backdrop draws it.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use saya_gfx::pipeline::{LayoutBuilder, PipelineBuilder, shader};
use saya_gfx::sky_light::SkyLight;
use saya_post::HDR_FORMAT;

use crate::{look, shaders};

/// What the painter reads. Its WGSL twin is `Paint` in shaders/sky.wesl.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct PaintBlock {
    sun: [f32; 4],
    zenith: [f32; 4],
    horizon: [f32; 4],
    ground: [f32; 4],
}

/// The sky's cube map, and its light ready to bind.
pub struct Sky {
    /// Kept for a census and for as long as the light's view of it is bound.
    texture: wgpu::Texture,
    light: SkyLight,
}

impl Sky {
    /// Paints the sky toward `sun` (unit) and prepares its light, on the GPU, before returning.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, sun: Vec3) -> Self {
        let levels = look::SKY_SIZE.ilog2() + 1;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sky"),
            size: wgpu::Extent3d {
                width: look::SKY_SIZE,
                height: look::SKY_SIZE,
                depth_or_array_layers: 6,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::Cube),
        });
        let mut light = SkyLight::new(device, HDR_FORMAT);
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("sky") });
        paint(device, queue, &mut encoder, &texture, sun);
        light.prepare(device, &mut encoder, &texture, levels);
        queue.submit([encoder.finish()]);
        Self { texture, light }
    }

    /// The sky's light, to bind with [`SkyLight::group_entries`].
    pub fn light(&self) -> &SkyLight {
        &self.light
    }

    /// The map's mip levels, as the shaders' `sky_specular` takes them.
    pub fn levels(&self) -> u32 {
        self.texture.mip_level_count()
    }
}

fn four(v: [f32; 3], w: f32) -> [f32; 4] {
    [v[0], v[1], v[2], w]
}

/// Paints each face's first level with the sky toward `sun`: one draw a face.
fn paint(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    texture: &wgpu::Texture,
    sun: Vec3,
) {
    let block = PaintBlock {
        sun: four(sun.to_array(), look::SKY_SIZE as f32),
        zenith: four(look::ZENITH, 0.0),
        horizon: four(look::HORIZON, 0.0),
        ground: four(look::GROUND, 0.0),
    };
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sky paint"),
        size: std::mem::size_of::<PaintBlock>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, bytemuck::bytes_of(&block));
    let layout = LayoutBuilder::new("sky paint")
        .uniform::<PaintBlock>(0, wgpu::ShaderStages::FRAGMENT)
        .build(device);
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sky paint"),
        layout: &layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    });
    let module = shader(device, "sky paint", shaders::SKY);
    let pipeline = PipelineBuilder::new("sky paint", &module)
        .groups(&[&layout])
        .vertex("paint_vs", &[])
        .fragment("paint_fs", &[HDR_FORMAT.into()])
        .build(device);
    for face in 0..6 {
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("sky face"),
            dimension: Some(wgpu::TextureViewDimension::D2),
            base_array_layer: face,
            array_layer_count: Some(1),
            base_mip_level: 0,
            mip_level_count: Some(1),
            ..wgpu::TextureViewDescriptor::default()
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sky paint"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        // The face's number is the instance's, which the shader reads.
        pass.draw(0..3, face..face + 1);
    }
}
