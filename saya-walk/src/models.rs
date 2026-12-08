//! The walk's models (the additions plan, checkpoint 6): Kenney's CC0 files (`assets/kenney/`),
//! each read whole by name at the start (saya-assets' `scenes`, through saya-run's `files::read`),
//! and drawn by the hundred.
//!
//! A file becomes a model of parts, one for each primitive its default scene places: the
//! primitive as a saya-gfx mesh (its base colour texture's uv transform applied to its uvs), its
//! place within the file, and its material (`src/materials.rs`): colour, texture, roughness,
//! glow, cut-out, and whether it's seen from both sides or blended. Every material is lit as a
//! non-metal: the walk's light has no metal term, and Kenney's Nature Kit marks every material
//! fully metal, which nothing that draws it means.
//!
//! A file is read once while the walk runs: what's been read is kept for a start again after a
//! lost device (a page's software GPU may lose its device every second, and the files don't
//! change), and a picture several files name (the town's palette) is read, decoded and put on the
//! GPU once.
//!
//! The walk says where each copy of a model stands ([`Models::place`]); a copy of a model is a copy
//! of each of its parts, moved by the copy's transform after the part's own. Every frame the copies
//! the camera may see are kept, part by part (saya-gfx's `cull`, by the part's sphere), the
//! blended ones ordered furthest first; and for each of the sun's cascades (checkpoint 7), the
//! opaque copies its map may hold, by its own box.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use glam::{Mat4, Vec3};
use saya_assets::scenes::{self, Alpha, Loader, Scene};
use saya_gfx::instances::{Instance, InstanceBatch, back_to_front, cull};
use saya_gfx::lines::LineList;
use saya_gfx::mesh::{Bounds, Mesh, MeshBuffers, MeshVertex};
use saya_gfx::pipeline::{PipelineBuilder, shader};
use saya_gfx::target::DEPTH_FORMAT;
use saya_gfx::texture::{Filter, Sampling, Texture, TextureUse, Wrap};
use saya_view::Frustum;

use crate::materials::{Material, MaterialBlock, Pipelines, Seen, white};
use crate::{WalkError, shaders};

thread_local! {
    /// Every file read so far, by name, and the loader that read them (keeping the pictures
    /// they share): kept for a start again after a lost device.
    static READ: RefCell<(Loader, HashMap<String, Rc<Scene>>)> = RefCell::default();
}

/// The file named `name`, read whole: from what's kept if it's been read before.
pub(crate) async fn read_scene(name: &str) -> Result<Rc<Scene>, WalkError> {
    if let Some(scene) = READ.with(|read| read.borrow().1.get(name).cloned()) {
        return Ok(scene);
    }
    // The loader is taken out while it reads (no borrow is held across a wait) and put back.
    let mut loader = READ.with(|read| read.borrow().0.clone());
    let scene = loader
        .load(name, |file| async move {
            saya_run::files::read(&file).await.map_err(|e| e.reason)
        })
        .await
        .map_err(|e| match e {
            // Names the file it couldn't read already: the scene's own, or one beside it.
            scenes::SceneError::File { .. } => WalkError::Model(e.to_string()),
            _ => WalkError::Model(format!("{name}: {e}")),
        })?;
    let scene = Rc::new(scene);
    READ.with(|read| {
        let mut read = read.borrow_mut();
        read.0 = loader;
        read.1.insert(name.to_owned(), Rc::clone(&scene));
    });
    Ok(scene)
}

/// One primitive of a model: its mesh, where its file places it, its material, and its copies.
struct Part {
    mesh: MeshBuffers,
    /// The box round its mesh in its own space, and the copies the camera may see now.
    bounds: Bounds,
    kept: Vec<Instance>,
    local: Mat4,
    material: usize,
    all: Vec<Instance>,
    /// The copies each of the sun's cascades may hold, one batch a cascade.
    shadows: Vec<InstanceBatch<Instance>>,
    seen: InstanceBatch<Instance>,
}

/// One file, read: its parts and the box round them in its own space.
pub struct Model {
    pub name: String,
    parts: Vec<Part>,
    min: Vec3,
    max: Vec3,
}

impl Model {
    /// How tall it is in its own units.
    pub fn height(&self) -> f32 {
        self.max.y - self.min.y
    }

    /// Its lowest point.
    pub fn floor(&self) -> f32 {
        self.min.y
    }
}

/// Every model, every material their files hold, and what draws their shadows.
pub struct Models {
    models: Vec<Model>,
    materials: Vec<Material>,
    shadow_pipeline: wgpu::RenderPipeline,
    seen: u32,
    cast: u32,
}

/// The sampling a file's texture asks for: its filter, and its u wrap for both axes.
pub(crate) fn sampling_of(texture: &scenes::Texture) -> Sampling {
    Sampling {
        filter: if texture.mag == scenes::Filter::Nearest {
            Filter::Nearest
        } else {
            Filter::Linear
        },
        wrap: match texture.wrap_u {
            scenes::Wrap::Repeat => Wrap::Repeat,
            scenes::Wrap::Clamp => Wrap::Clamp,
            scenes::Wrap::Mirror => Wrap::Mirror,
        },
        anisotropy: 1,
    }
}

/// How a file's material is seen.
pub(crate) fn seen_of(material: &scenes::Material) -> Seen {
    match (material.alpha, material.double_sided) {
        (Alpha::Blend, _) => Seen::Blended,
        (_, true) => Seen::BothSides,
        _ => Seen::Front,
    }
}

/// A file's material as the walk's block: its colour, glow, roughness, cut-off and blending.
pub(crate) fn block_of(material: &scenes::Material) -> MaterialBlock {
    let cutoff = match material.alpha {
        Alpha::Mask(cutoff) => cutoff.max(1e-3),
        _ => 0.0,
    };
    let [r, g, b] = material.emissive;
    MaterialBlock {
        base_color: material.base_color,
        emissive: [r, g, b, 0.0],
        params: [
            material.roughness,
            cutoff,
            f32::from(u8::from(material.alpha == Alpha::Blend)),
            0.0,
        ],
    }
}

/// `primitive` as a mesh, its uvs moved by `uv` (its base colour texture's transform).
pub(crate) fn mesh_of(primitive: &scenes::Primitive, uv: scenes::UvTransform) -> Mesh {
    let vertices = (0..primitive.positions.len())
        .map(|i| MeshVertex {
            position: primitive.positions[i],
            normal: primitive.normals[i],
            uv: uv.apply(primitive.uvs[i]),
            color: primitive.colors[i],
        })
        .collect();
    Mesh::new(vertices, primitive.indices.clone()).expect("saya-assets checks a primitive's index")
}

impl Models {
    /// Reads every file in `names` and makes what draws them: their materials bound by
    /// `material_layout`, and the shadow pass's pipeline (reading `shadow_layout`). A file that
    /// can't be read stops the start, naming it.
    pub async fn load(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        material_layout: &wgpu::BindGroupLayout,
        shadow_layout: &wgpu::BindGroupLayout,
        names: &[&str],
    ) -> Result<Self, WalkError> {
        let white = white(device, queue);
        let mut models = Vec::new();
        let mut materials = Vec::new();
        // A picture several files name, on the GPU once, by its name.
        let mut shared: HashMap<String, Texture> = HashMap::new();
        for &name in names {
            let scene = read_scene(name).await?;
            models.push(Self::read_model(
                device,
                queue,
                material_layout,
                name,
                &scene,
                &white,
                &mut shared,
                &mut materials,
            )?);
        }
        let module = shader(device, "models shadow", shaders::SHADOW);
        let shadow_pipeline = PipelineBuilder::new("models shadow", &module)
            .groups(&[shadow_layout])
            .vertex("things_vs", &[MeshVertex::layout(), Instance::layout()])
            .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
            .build(device);
        tracing::info!(
            "read {} models: {} parts, {} materials",
            models.len(),
            models.iter().map(|m| m.parts.len()).sum::<usize>(),
            materials.len()
        );
        Ok(Self {
            models,
            materials,
            shadow_pipeline,
            seen: 0,
            cast: 0,
        })
    }

    /// One file's model: its materials added to `materials`, its parts made.
    #[allow(clippy::too_many_arguments)]
    fn read_model(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        material_layout: &wgpu::BindGroupLayout,
        name: &str,
        scene: &Scene,
        white: &Texture,
        shared: &mut HashMap<String, Texture>,
        materials: &mut Vec<Material>,
    ) -> Result<Model, WalkError> {
        // Each texture a base colour reads, on the GPU once: a picture named beside the file in
        // `shared`, by its name; one inside the file here, by the texture's index.
        let mut textures: HashMap<usize, Texture> = HashMap::new();
        for material in &scene.materials {
            let Some(reference) = material.base_color_texture else {
                continue;
            };
            if reference.uv_set != 0 {
                tracing::warn!(
                    "{name}: a texture read by uv set {}, drawn by the first",
                    reference.uv_set
                );
            }
            let texture = &scene.textures[reference.texture];
            let named = scene.image_names[texture.image].as_ref();
            if textures.contains_key(&reference.texture)
                || named.is_some_and(|n| shared.contains_key(n))
            {
                continue;
            }
            let pixels = &scene.images[texture.image];
            let made = Texture::from_pixels(
                device,
                queue,
                name,
                (pixels.width, pixels.height),
                &pixels.rgba,
                TextureUse::Color,
                texture.mipmaps,
            )
            .map_err(|e| WalkError::Model(format!("{name}: {e}")))?;
            match named {
                Some(named) => {
                    shared.insert(named.clone(), made);
                }
                None => {
                    textures.insert(reference.texture, made);
                }
            }
        }
        // Its materials, glTF's default last (for a primitive that names none).
        let first = materials.len();
        let default = scenes::Material::default();
        for material in scene.materials.iter().chain(std::iter::once(&default)) {
            let (texture, sampling) = match material.base_color_texture {
                Some(reference) => {
                    let texture = &scene.textures[reference.texture];
                    let made = match &scene.image_names[texture.image] {
                        Some(named) => &shared[named],
                        None => &textures[&reference.texture],
                    };
                    (made, sampling_of(texture))
                }
                None => (white, Sampling::LINEAR_CLAMP),
            };
            let label = format!("{name}: {}", material.name.as_deref().unwrap_or("material"));
            materials.push(Material::new(
                device,
                material_layout,
                &label,
                block_of(material),
                texture,
                sampling,
                seen_of(material),
            ));
        }
        // Its parts: each primitive the default scene places.
        let mut parts = Vec::new();
        let (mut min, mut max) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for (mesh, world) in scene.placed_meshes() {
            let local = Mat4::from_cols_array_2d(&world);
            for primitive in &scene.meshes[mesh].primitives {
                let material = primitive.material.unwrap_or(scene.materials.len());
                let uv = scene
                    .materials
                    .get(material)
                    .and_then(|m| m.base_color_texture)
                    .map_or(scenes::UvTransform::IDENTITY, |r| r.transform);
                for p in &primitive.positions {
                    let at = local.transform_point3(Vec3::from(*p));
                    (min, max) = (min.min(at), max.max(at));
                }
                let mesh = mesh_of(primitive, uv);
                parts.push(Part {
                    bounds: mesh.bounds(),
                    kept: Vec::new(),
                    mesh: MeshBuffers::new(device, name, &mesh),
                    local,
                    material: first + material,
                    all: Vec::new(),
                    shadows: Vec::new(),
                    seen: InstanceBatch::new(device, name, 1),
                });
            }
        }
        Ok(Model {
            name: name.to_owned(),
            parts,
            min,
            max,
        })
    }

    /// The model read from the file `name`, by its index.
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.models.iter().position(|m| m.name == name)
    }

    pub fn model(&self, index: usize) -> &Model {
        &self.models[index]
    }

    /// Stands `copies` (a model by index, its transform, its tint) about the yard, from now on.
    pub fn place(&mut self, copies: &[(usize, Mat4, [f32; 4])]) {
        for (index, model) in self.models.iter_mut().enumerate() {
            for part in &mut model.parts {
                part.all = copies
                    .iter()
                    .filter(|(m, _, _)| *m == index)
                    .map(|(_, place, tint)| Instance::new(*place * part.local, *tint))
                    .collect();
            }
        }
    }

    /// Keeps the copies `frustum` may see, the blended ordered furthest from `eye` first, and
    /// for each of the sun's cascades (by its box, `cascades`) the opaque copies its map may
    /// hold: a blended part casts no shadow (water, glass).
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frustum: &Frustum,
        eye: Vec3,
        cascades: &[Frustum],
    ) {
        self.seen = 0;
        self.cast = 0;
        for model in &mut self.models {
            for part in &mut model.parts {
                let blended = self.materials[part.material].seen == Seen::Blended;
                let mut seen = part.all.clone();
                cull(&mut seen, part.mesh.sphere(), |centre, radius| {
                    frustum.sees_sphere(centre, radius)
                });
                if blended {
                    back_to_front(&mut seen, eye);
                }
                part.seen.write(device, queue, &seen);
                self.seen += seen.len() as u32;
                part.kept = seen;

                while part.shadows.len() < cascades.len() {
                    part.shadows
                        .push(InstanceBatch::new(device, &model.name, 1));
                }
                for (shadow, cascade) in part.shadows.iter_mut().zip(cascades) {
                    let mut cast = if blended {
                        Vec::new()
                    } else {
                        part.all.clone()
                    };
                    cull(&mut cast, part.mesh.sphere(), |centre, radius| {
                        cascade.sees_sphere(centre, radius)
                    });
                    shadow.write(device, queue, &cast);
                    self.cast += cast.len() as u32;
                }
            }
        }
    }

    /// Draws every opaque part the camera may see into the scene pass (whose group 0 is the
    /// frame's), those seen from the front, then those seen from both sides.
    pub fn draw_opaque(&self, pass: &mut wgpu::RenderPass<'_>, pipelines: &Pipelines) -> u32 {
        [Seen::Front, Seen::BothSides]
            .into_iter()
            .map(|seen| self.draw_seen(pass, pipelines, seen))
            .sum()
    }

    /// Draws the blended parts, after everything opaque.
    pub fn draw_blended(&self, pass: &mut wgpu::RenderPass<'_>, pipelines: &Pipelines) -> u32 {
        self.draw_seen(pass, pipelines, Seen::Blended)
    }

    /// Draws the parts seen as `seen`; returns the draws.
    fn draw_seen(&self, pass: &mut wgpu::RenderPass<'_>, pipelines: &Pipelines, seen: Seen) -> u32 {
        pass.set_pipeline(pipelines.for_seen(seen));
        let mut draws = 0;
        for part in self.models.iter().flat_map(|m| &m.parts) {
            let material = &self.materials[part.material];
            if material.seen == seen && part.seen.count() > 0 {
                pass.set_bind_group(1, &material.group, &[]);
                draws += part.seen.draw(pass, &part.mesh).0;
            }
        }
        draws
    }

    /// Draws the opaque copies cascade `cascade`'s map may hold into it.
    pub fn draw_shadows(&self, pass: &mut wgpu::RenderPass<'_>, cascade: usize) -> u32 {
        pass.set_pipeline(&self.shadow_pipeline);
        let mut draws = 0;
        for part in self.models.iter().flat_map(|m| &m.parts) {
            if let Some(shadow) = part.shadows.get(cascade)
                && shadow.count() > 0
            {
                draws += shadow.draw(pass, &part.mesh).0;
            }
        }
        draws
    }

    /// Adds the box of every copy of a part the camera may see now (its mesh's box, placed as it
    /// is) to `list`, in `color`.
    pub fn boxes(&self, list: &mut LineList, color: [f32; 4]) {
        for part in self.models.iter().flat_map(|m| &m.parts) {
            for copy in &part.kept {
                list.cuboid(copy.model(), part.bounds.min, part.bounds.max, color);
            }
        }
    }

    /// The copies of parts the last update kept for the sun's cascades, all together.
    pub fn cast(&self) -> u32 {
        self.cast
    }

    /// The copies of parts the scene pass draws now.
    pub fn seen(&self) -> u32 {
        self.seen
    }

    /// Every copy of a part about the yard.
    pub fn total(&self) -> usize {
        self.models
            .iter()
            .flat_map(|m| &m.parts)
            .map(|p| p.all.len())
            .sum()
    }
}
