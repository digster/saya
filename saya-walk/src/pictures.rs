//! The walk's pictures (the additions plan, checkpoint 5): its ground and its sign, read by name
//! from `assets/` at the start (saya-run's `files::read`: beside the binary, fetched beside the
//! page, from the app's bundle), decoded in Rust (saya-assets' `images`: the ground a JPEG, the
//! sign a PNG) and put on the GPU with their mips (saya-gfx's `texture`).
//!
//! Both are copies of saya-gfx's plane drawn as materials are (`src/materials.rs`), lit as
//! everything else: the ground lying over the whole floor, its gravel repeated every
//! [`look::GROUND_TILE`] metres through a repeating, anisotropic sampler; the sign upright on its
//! board (whose wood is among the things), its picture held at its edges. `assets/pictures.py`
//! draws both files, and the leaves' picture, which `src/leaves.rs` reads through
//! [`read_picture`]. Each is read once while the walk runs, and kept for a start again after a
//! lost device.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use glam::{Mat4, Vec3};
use saya_assets::images;
use saya_gfx::instances::{Instance, InstanceBatch};
use saya_gfx::mesh::MeshBuffers;
use saya_gfx::shapes::plane;
use saya_gfx::texture::{Sampling, Texture, TextureUse};

use crate::materials::{Material, MaterialBlock, Pipelines, Seen};
use crate::{WalkError, look, scene, things};

/// One picture on one copy of a plane.
struct Picture {
    mesh: MeshBuffers,
    copy: InstanceBatch<Instance>,
    material: Material,
}

/// The ground and the sign.
pub struct Pictures {
    ground: Picture,
    sign: Picture,
}

thread_local! {
    /// Every picture read so far, by name, kept for a start again after a lost device.
    static READ: RefCell<HashMap<String, Rc<images::Pixels>>> = RefCell::default();
}

/// The file named `name`, read and decoded (or as it was kept); an error names it.
pub(crate) async fn read_picture(name: &str) -> Result<Rc<images::Pixels>, WalkError> {
    if let Some(pixels) = READ.with(|read| read.borrow().get(name).cloned()) {
        return Ok(pixels);
    }
    let bytes = saya_run::files::read(name)
        .await
        .map_err(|e| WalkError::Picture(e.to_string()))?;
    let pixels =
        Rc::new(images::decode(&bytes).map_err(|e| WalkError::Picture(format!("{name}: {e}")))?);
    READ.with(|read| {
        read.borrow_mut()
            .insert(name.to_owned(), Rc::clone(&pixels))
    });
    Ok(pixels)
}

impl Pictures {
    /// Reads both pictures and makes their materials (bound by `material_layout`) and planes.
    pub async fn load(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        material_layout: &wgpu::BindGroupLayout,
    ) -> Result<Self, WalkError> {
        // The ground: the floor's plane, its uv repeated a tile every GROUND_TILE metres.
        let side = 2.0 * scene::FLOOR_HALF;
        let tiles = side / look::GROUND_TILE;
        let ground_mesh =
            plane(f64::from(side), f64::from(side), 1, 1).with_uv_scale([tiles, tiles]);
        let [r, g, b, roughness] = look::GROUND_TINT;
        let ground = Self::picture(
            device,
            queue,
            material_layout,
            "ground",
            &*read_picture(look::GROUND_PICTURE).await?,
            Sampling::LINEAR_REPEAT.anisotropic(look::GROUND_ANISOTROPY),
            MaterialBlock::plain([r, g, b], roughness),
            &ground_mesh,
            Mat4::IDENTITY,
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
            material_layout,
            "sign",
            &*read_picture(look::SIGN_PICTURE).await?,
            Sampling::LINEAR_CLAMP.anisotropic(4),
            MaterialBlock::plain([1.0, 1.0, 1.0], 0.7),
            &sign_mesh,
            sign_place,
        )?;
        Ok(Self { ground, sign })
    }

    /// `pixels` as a colour texture with its mips, sampled as `sampling` by a material of
    /// `block`, on one copy of `mesh` at `place`.
    #[allow(clippy::too_many_arguments)]
    fn picture(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        material_layout: &wgpu::BindGroupLayout,
        label: &str,
        pixels: &images::Pixels,
        sampling: Sampling,
        block: MaterialBlock,
        mesh: &saya_gfx::mesh::Mesh,
        place: Mat4,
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
        let material = Material::new(
            device,
            material_layout,
            label,
            block,
            &texture,
            sampling,
            Seen::Front,
        );
        let mut copy = InstanceBatch::new(device, label, 1);
        copy.write(device, queue, &[Instance::new(place, [1.0; 4])]);
        Ok(Picture {
            mesh: MeshBuffers::new(device, label, mesh),
            copy,
            material,
        })
    }

    /// Draws the ground and the sign into the scene pass, whose group 0 is the frame's.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, pipelines: &Pipelines) -> u32 {
        pass.set_pipeline(&pipelines.front);
        let mut draws = 0;
        for picture in [&self.ground, &self.sign] {
            pass.set_bind_group(1, &picture.material.group, &[]);
            draws += picture.copy.draw(pass, &picture.mesh).0;
        }
        draws
    }
}
