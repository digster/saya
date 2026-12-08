//! The walk's pictures (the additions plan, checkpoint 5): its ground and its sign, read by name
//! from `assets/` at the start (saya-run's `files::read`: beside the binary, fetched beside the
//! page, from the app's bundle), decoded in Rust (saya-assets' `images`: the ground a JPEG, the
//! sign a PNG) and put on the GPU with their mips (saya-gfx's `texture`).
//!
//! Both are drawn as copies of saya-gfx's plane through one pipeline, lit as everything else is:
//! the ground lying over the whole floor, its gravel repeated every [`look::GROUND_TILE`] metres
//! through a repeating, anisotropic sampler; the sign upright on its board (whose wood is among
//! the things), its picture held at its edges. `assets/pictures.py` draws both files.

use glam::{Mat4, Vec3};
use saya_assets::images;
use saya_gfx::instances::{Instance, InstanceBatch};
use saya_gfx::mesh::{MeshBuffers, MeshVertex};
use saya_gfx::pipeline::{LayoutBuilder, PipelineBuilder, shader};
use saya_gfx::shapes::plane;
use saya_gfx::target::DEPTH_FORMAT;
use saya_gfx::texture::{Sampling, Texture, TextureUse, sampler};
use saya_post::HDR_FORMAT;

use crate::{WalkError, look, scene, shaders, things};

/// One picture on one copy of a plane.
struct Picture {
    mesh: MeshBuffers,
    copy: InstanceBatch<Instance>,
    group: wgpu::BindGroup,
}

/// The ground and the sign, and the pipeline that draws them.
pub struct Pictures {
    pipeline: wgpu::RenderPipeline,
    ground: Picture,
    sign: Picture,
}

/// The file named `name`, read and decoded; an error names it.
async fn read_picture(name: &str) -> Result<images::Pixels, WalkError> {
    let bytes = saya_run::files::read(name)
        .await
        .map_err(|e| WalkError::Picture(e.to_string()))?;
    images::decode(&bytes).map_err(|e| WalkError::Picture(format!("{name}: {e}")))
}

impl Pictures {
    /// Reads both pictures and makes everything that draws them, in the scene pass (whose group 0
    /// is `frame_layout`).
    pub async fn load(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame_layout: &wgpu::BindGroupLayout,
    ) -> Result<Self, WalkError> {
        let layout = LayoutBuilder::new("picture")
            .float_texture(
                0,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::TextureViewDimension::D2,
            )
            .sampler(
                1,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::SamplerBindingType::Filtering,
            )
            .build(device);
        let module = shader(device, "pictures", shaders::SCENE);
        let pipeline = PipelineBuilder::new("pictures", &module)
            .groups(&[frame_layout, &layout])
            .vertex("textured_vs", &[MeshVertex::layout(), Instance::layout()])
            .fragment("textured_fs", &[HDR_FORMAT.into()])
            .cull(wgpu::Face::Back)
            .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
            .build(device);

        // The ground: the floor's plane, its uv repeated a tile every GROUND_TILE metres.
        let side = 2.0 * scene::FLOOR_HALF;
        let tiles = side / look::GROUND_TILE;
        let ground_mesh =
            plane(f64::from(side), f64::from(side), 1, 1).with_uv_scale([tiles, tiles]);
        let ground = Self::picture(
            device,
            queue,
            &layout,
            "ground",
            &read_picture(look::GROUND_PICTURE).await?,
            Sampling::LINEAR_REPEAT.anisotropic(look::GROUND_ANISOTROPY),
            &ground_mesh,
            Instance::new(Mat4::IDENTITY, look::GROUND_TINT),
        )?;

        // The sign: a plane stood upright facing +Z, on its board where the things put it.
        let [width, height] = look::SIGN_SIZE;
        let sign_mesh = plane(f64::from(width), f64::from(height), 1, 1)
            .transformed(Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2));
        let sign_place = things::sign_place()
            * Mat4::from_translation(Vec3::new(0.0, look::SIGN_HEIGHT + height / 2.0, 0.0));
        let sign = Self::picture(
            device,
            queue,
            &layout,
            "sign",
            &read_picture(look::SIGN_PICTURE).await?,
            Sampling::LINEAR_CLAMP.anisotropic(4),
            &sign_mesh,
            Instance::new(sign_place, [1.0, 1.0, 1.0, 0.7]),
        )?;
        Ok(Self {
            pipeline,
            ground,
            sign,
        })
    }

    /// `pixels` as a colour texture with its mips, bound with a sampler for `sampling`, on one
    /// copy of `mesh` placed as `copy` says.
    #[allow(clippy::too_many_arguments)]
    fn picture(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        label: &str,
        pixels: &images::Pixels,
        sampling: Sampling,
        mesh: &saya_gfx::mesh::Mesh,
        copy: Instance,
    ) -> Result<Picture, WalkError> {
        let texture = Texture::from_pixels(
            device,
            queue,
            label,
            (pixels.width, pixels.height),
            &pixels.rgba,
            TextureUse::Color,
            true,
        )
        .map_err(|e| WalkError::Picture(format!("{label}: {e}")))?;
        let sampler = sampler(device, label, sampling);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(texture.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let mut batch = InstanceBatch::new(device, label, 1);
        batch.write(device, queue, &[copy]);
        Ok(Picture {
            mesh: MeshBuffers::new(device, label, mesh),
            copy: batch,
            group,
        })
    }

    /// Draws the ground and the sign into the scene pass, whose group 0 is the frame's.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        for picture in [&self.ground, &self.sign] {
            pass.set_bind_group(1, &picture.group, &[]);
            picture.copy.draw(pass, &picture.mesh);
        }
    }
}
