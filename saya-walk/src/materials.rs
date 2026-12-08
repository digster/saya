//! The walk's materials (the additions plan, checkpoints 5 and 6): what a textured surface is drawn
//! with, whether it's the ground's gravel, the sign or a material from one of Kenney's files. A
//! material is a small block (its colour, its glow, its roughness, its cut-off and how it's
//! blended), a texture (white where it has none) and a sampler, bound as group 1 beside the
//! frame's group 0, and drawn by the scene shader's `textured_vs` and `textured_fs`.
//!
//! Three pipelines draw them, by how the material says it's seen: from the front only, from both
//! sides (its back faces lit as its front), or blended over what's behind (drawn after everything
//! opaque, furthest first, writing no depth). A cut-out material is drawn as an opaque one that
//! discards below its cut-off.

use bytemuck::{Pod, Zeroable};
use saya_gfx::blend;
use saya_gfx::instances::Instance;
use saya_gfx::mesh::MeshVertex;
use saya_gfx::pipeline::{LayoutBuilder, PipelineBuilder, shader};
use saya_gfx::target::DEPTH_FORMAT;
use saya_gfx::texture::{Sampling, Texture, TextureUse, sampler};
use saya_post::HDR_FORMAT;

use crate::shaders;

/// How a material is seen, and so which pipeline draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Seen {
    /// From the front only: its back faces culled.
    Front,
    /// From both sides, its back faces lit as its front.
    BothSides,
    /// Blended over what's behind it, after everything opaque, furthest first.
    Blended,
}

/// A material's block. Its WGSL twin is `MaterialBlock` in shaders/scene.wesl; a test holds the
/// two to the same layout.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct MaterialBlock {
    /// Linear RGBA, multiplied by the texture's, the vertices' and the copy's tint.
    pub base_color: [f32; 4],
    /// rgb: the glow it adds, linear.
    pub emissive: [f32; 4],
    /// x: roughness; y: the alpha below which it's cut out (0 for none); z: 1 where it's blended
    /// (its alpha drives the blend rather than the glow mask).
    pub params: [f32; 4],
}

impl MaterialBlock {
    /// A material of `color` (linear rgb) and `roughness`, opaque, glowing not at all.
    pub fn plain(color: [f32; 3], roughness: f32) -> Self {
        Self {
            base_color: [color[0], color[1], color[2], 1.0],
            emissive: [0.0; 4],
            params: [roughness, 0.0, 0.0, 0.0],
        }
    }
}

/// The group-1 layout every material binds.
pub fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    LayoutBuilder::new("material")
        .uniform::<MaterialBlock>(0, wgpu::ShaderStages::FRAGMENT)
        .float_texture(
            1,
            wgpu::ShaderStages::FRAGMENT,
            wgpu::TextureViewDimension::D2,
        )
        .sampler(
            2,
            wgpu::ShaderStages::FRAGMENT,
            wgpu::SamplerBindingType::Filtering,
        )
        .build(device)
}

/// One white pixel: the texture of a material that has none.
pub fn white(device: &wgpu::Device, queue: &wgpu::Queue) -> Texture {
    Texture::from_pixels(
        device,
        queue,
        "white",
        (1, 1),
        &[255; 4],
        TextureUse::Color,
        false,
    )
    .expect("a texture of one pixel")
}

/// A material bound: its block, texture and sampler as one group, and how it's seen.
pub struct Material {
    pub group: wgpu::BindGroup,
    pub seen: Seen,
}

impl Material {
    /// `block` with `texture`, sampled as `sampling`, seen as `seen`.
    pub fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        label: &str,
        block: MaterialBlock,
        texture: &Texture,
        sampling: Sampling,
        seen: Seen,
    ) -> Self {
        use wgpu::util::DeviceExt;
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::bytes_of(&block),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let sampler = sampler(device, label, sampling);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(texture.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Self { group, seen }
    }
}

/// The pipelines materials are drawn with: one for each way a material is seen.
pub struct Pipelines {
    pub front: wgpu::RenderPipeline,
    pub both_sides: wgpu::RenderPipeline,
    pub blended: wgpu::RenderPipeline,
}

impl Pipelines {
    /// The three, reading the frame's group 0 and a material's group 1, drawing at `samples` a
    /// pixel.
    pub fn new(
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        material_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let module = shader(device, "textured", shaders::SCENE);
        let opaque = |label, cull: Option<wgpu::Face>| {
            let builder = PipelineBuilder::new(label, &module)
                .groups(&[frame_layout, material_layout])
                .vertex("textured_vs", &[MeshVertex::layout(), Instance::layout()])
                .fragment("textured_fs", &[HDR_FORMAT.into()])
                .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
                .samples(samples);
            match cull {
                Some(face) => builder.cull(face),
                None => builder,
            }
            .build(device)
        };
        let blended = PipelineBuilder::new("textured, blended", &module)
            .groups(&[frame_layout, material_layout])
            .vertex("textured_vs", &[MeshVertex::layout(), Instance::layout()])
            .fragment(
                "textured_fs",
                &[wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: Some(blend::OVER),
                    write_mask: wgpu::ColorWrites::ALL,
                }],
            )
            .depth(DEPTH_FORMAT, false, wgpu::CompareFunction::Less)
            .samples(samples)
            .build(device);
        Self {
            front: opaque("textured", Some(wgpu::Face::Back)),
            both_sides: opaque("textured, both sides", None),
            blended,
        }
    }

    /// The pipeline for a material seen as `seen`.
    pub fn for_seen(&self, seen: Seen) -> &wgpu::RenderPipeline {
        match seen {
            Seen::Front => &self.front,
            Seen::BothSides => &self.both_sides,
            Seen::Blended => &self.blended,
        }
    }
}
