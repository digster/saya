//! Whole glTF files (the additions plan, checkpoint 6): a file's nodes with their places, names and
//! custom properties, its meshes of several primitives, its materials and their textures, read
//! with the gltf crate (decision A5) and handed over as saya's own plain types, so a renderer
//! never meets the crate. Behind the `scenes` feature, which takes `images` with it for the
//! textures. [`crate::glb::read_primitive`], the one-primitive reader, stays as it is.
//!
//! A file is a GLB or a `.gltf`; what it names beside itself (its buffers and images) is read
//! through the caller's `read`, which a project gives saya-run's `files::read`, so a window, a page
//! and a phone each read in their own way. Data URIs (`data:…;base64,…`) are decoded here.
//!
//! What saya reads, and what it refuses saying why:
//!
//! - Triangles, triangle strips and fans (turned into triangles); points and lines are refused.
//! - Positions; normals (worked out flat, as the format asks, where a primitive has none); the
//!   first uv set; the first colour set (white where none); the index (made where none).
//! - Materials: base colour and its texture, metal and roughness and their texture, the normal
//!   texture, glow (with `KHR_materials_emissive_strength`) and its texture, alpha (opaque, cut-out
//!   at a cut-off, or blended), two-sidedness, and whether it's marked unlit
//!   (`KHR_materials_unlit`). A primitive with no material takes glTF's default (white, fully
//!   metal, fully rough). A texture's uv transform (`KHR_texture_transform`) comes with its
//!   reference, for the renderer to apply.
//! - Textures: an image (PNG or JPEG, decoded by [`crate::images`]) and its sampler's filters and
//!   wraps.
//! - Nodes: their names, local transforms (as a matrix and as their parts), parents and children,
//!   meshes, skins, and custom properties (`extras`, as their JSON text, for whoever reads them
//!   later), and each one's place in the world under the file's default scene.
//! - Skins (their joints and inverse bind matrices; a primitive's first set of joints and weights)
//!   and clips (translation, rotation and scale channels, linear, stepped or cubic), since the
//!   additions plan's checkpoint 10: [`crate::rigs`] poses them. Morph targets aren't read.
//! - A required extension saya doesn't read (Draco or meshopt compression, Basis textures) refuses
//!   the whole file; one only used is ignored.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use crate::images::{self, Pixels};
use crate::rigs::{self, Clip, Skin, Trs};

/// A matrix in glTF's order: four columns of four.
pub type Matrix = [[f32; 4]; 4];

/// The identity matrix.
pub const IDENTITY: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// `a` times `b`, columns of four.
pub fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    let mut out = [[0.0; 4]; 4];
    for (column, out_column) in out.iter_mut().enumerate() {
        for (row, value) in out_column.iter_mut().enumerate() {
            *value = (0..4).map(|k| a[k][row] * b[column][k]).sum();
        }
    }
    out
}

/// The extensions a file may require that saya reads.
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "KHR_materials_emissive_strength",
    "KHR_materials_unlit",
    "KHR_texture_transform",
];

/// A whole file, read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub nodes: Vec<Node>,
    /// The default scene's top nodes (the first scene's where none is named default; every node
    /// without a parent where there's no scene at all).
    pub roots: Vec<usize>,
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub textures: Vec<Texture>,
    /// Every image, decoded: shared with other files a [`Loader`] read that name the same one.
    pub images: Vec<Arc<Pixels>>,
    /// Each image's file name, where it's a file beside this one (a pack's palette): what a
    /// renderer shares one texture by. None for one inside the file or a data URI.
    pub image_names: Vec<Option<String>>,
    /// Its skins and its clips (the additions plan, checkpoint 10; [`crate::rigs`]).
    pub skins: Vec<Skin>,
    pub clips: Vec<Clip>,
}

impl Scene {
    /// Every mesh the default scene places, with its place in the world: what a renderer draws.
    pub fn placed_meshes(&self) -> Vec<(usize, Matrix)> {
        let mut out = Vec::new();
        let mut stack: Vec<usize> = self.roots.iter().rev().copied().collect();
        while let Some(node) = stack.pop() {
            let node = &self.nodes[node];
            if let Some(mesh) = node.mesh {
                out.push((mesh, node.world));
            }
            stack.extend(node.children.iter().rev().copied());
        }
        out
    }

    /// The node named `name`, if one is.
    pub fn node(&self, name: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.name.as_deref() == Some(name))
    }

    /// The clip named `name`, if one is.
    pub fn clip(&self, name: &str) -> Option<&Clip> {
        self.clips.iter().find(|c| c.name.as_deref() == Some(name))
    }

    /// The box round every placed mesh, in the world: (smallest corner, largest), or none for a
    /// file that places nothing.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for (mesh, world) in self.placed_meshes() {
            for primitive in &self.meshes[mesh].primitives {
                for p in &primitive.positions {
                    let at = transform_point(&world, *p);
                    for axis in 0..3 {
                        min[axis] = min[axis].min(at[axis]);
                        max[axis] = max[axis].max(at[axis]);
                    }
                }
            }
        }
        min[0].is_finite().then_some((min, max))
    }
}

/// `point` moved by `matrix`.
pub fn transform_point(matrix: &Matrix, point: [f32; 3]) -> [f32; 3] {
    let mut out = [0.0; 3];
    for (row, value) in out.iter_mut().enumerate() {
        *value = matrix[3][row] + (0..3).map(|k| matrix[k][row] * point[k]).sum::<f32>();
    }
    out
}

/// One node: where it is relative to its parent, what it holds and what it's called.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub name: Option<String>,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// Its transform relative to its parent, and the same as its parts, which a clip moves.
    pub local: Matrix,
    pub rest: Trs,
    /// Its place in the world under the default scene (its parents' transforms and its own); its
    /// own alone if the default scene doesn't hold it.
    pub world: Matrix,
    pub mesh: Option<usize>,
    /// The skin its mesh is bound by, by index into [`Scene::skins`]: where it's set, the mesh is
    /// placed by its joints, and this node's own transform is ignored.
    pub skin: Option<usize>,
    /// Its custom properties, as their JSON text: kept for a project to read (a trigger, a spawn
    /// point, a door's key).
    pub extras: Option<String>,
}

/// One mesh: its primitives, each drawn with its own material.
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    pub name: Option<String>,
    pub primitives: Vec<Primitive>,
}

/// One primitive's triangles, every attribute as long as `positions`.
#[derive(Clone, Debug, PartialEq)]
pub struct Primitive {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// The first uv set ((0, 0) where it has none), v down the picture as glTF writes it.
    pub uvs: Vec<[f32; 2]>,
    /// The first colour set, linear RGBA (white where it has none).
    pub colors: Vec<[f32; 4]>,
    /// Where it's skinned: each vertex's four joints (into its skin's joint list) and their
    /// weights, summing to 1. Empty where it isn't.
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    /// Three a triangle, wound counter-clockwise from its front.
    pub indices: Vec<u32>,
    /// Its material, by index into [`Scene::materials`]; none for glTF's default.
    pub material: Option<usize>,
}

/// How a material lets what's behind it through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alpha {
    Opaque,
    /// Cut out where the alpha is below the cut-off: leaves, fences.
    Mask(f32),
    /// Blended over what's behind: glass, water.
    Blend,
}

/// A texture a material reads, which uv set it reads it by, and how those uvs are moved first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextureRef {
    /// Into [`Scene::textures`].
    pub texture: usize,
    pub uv_set: u32,
    pub transform: UvTransform,
}

/// A uv transform (`KHR_texture_transform`): scaled, then turned, then moved, as the extension
/// orders them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UvTransform {
    pub offset: [f32; 2],
    /// Radians, counter-clockwise in uv space.
    pub rotation: f32,
    pub scale: [f32; 2],
}

impl UvTransform {
    /// No change.
    pub const IDENTITY: Self = Self {
        offset: [0.0, 0.0],
        rotation: 0.0,
        scale: [1.0, 1.0],
    };

    /// `uv` moved by it.
    pub fn apply(&self, uv: [f32; 2]) -> [f32; 2] {
        let (sin, cos) = self.rotation.sin_cos();
        let [u, v] = [uv[0] * self.scale[0], uv[1] * self.scale[1]];
        [
            cos * u + sin * v + self.offset[0],
            -sin * u + cos * v + self.offset[1],
        ]
    }

    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }
}

/// A material: glTF's metallic-roughness model.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub name: Option<String>,
    /// Linear RGBA, multiplied by the texture's and the vertices' colours.
    pub base_color: [f32; 4],
    pub base_color_texture: Option<TextureRef>,
    pub metallic: f32,
    pub roughness: f32,
    /// Metal in its blue channel, roughness in its green, as glTF packs them.
    pub metallic_roughness_texture: Option<TextureRef>,
    pub normal_texture: Option<TextureRef>,
    /// Its glow, linear, its strength (`KHR_materials_emissive_strength`) multiplied in.
    pub emissive: [f32; 3],
    pub emissive_texture: Option<TextureRef>,
    pub alpha: Alpha,
    /// Drawn from behind too, its back lit as its front.
    pub double_sided: bool,
    /// Marked to be drawn without light (`KHR_materials_unlit`); the renderer's to honour or not.
    pub unlit: bool,
}

impl Default for Material {
    /// glTF's default material.
    fn default() -> Self {
        Self {
            name: None,
            base_color: [1.0; 4],
            base_color_texture: None,
            metallic: 1.0,
            roughness: 1.0,
            metallic_roughness_texture: None,
            normal_texture: None,
            emissive: [0.0; 3],
            emissive_texture: None,
            alpha: Alpha::Opaque,
            double_sided: false,
            unlit: false,
        }
    }
}

/// How a texture is filtered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Linear,
    Nearest,
}

/// What a texture does past its edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrap {
    Repeat,
    Clamp,
    Mirror,
}

/// A texture: an image and how it's sampled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Texture {
    /// Into [`Scene::images`].
    pub image: usize,
    pub mag: Filter,
    pub min: Filter,
    /// Whether it's read through its mips (a minifying filter that names them, or none given).
    pub mipmaps: bool,
    pub wrap_u: Wrap,
    pub wrap_v: Wrap,
}

/// Why a file couldn't be read.
#[derive(Clone, Debug, PartialEq)]
pub enum SceneError {
    /// A file (the scene's own, or one it names) couldn't be read: its name and why.
    File { name: String, why: String },
    /// The file isn't glTF saya can parse: the crate's words.
    Parse(String),
    /// The file asks for something saya doesn't read.
    Unsupported(String),
    /// The file's own data is wrong: an accessor past its buffer, an image that won't decode.
    Broken(String),
}

impl std::fmt::Display for SceneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::File { name, why } => write!(f, "{name}: {why}"),
            Self::Parse(why) => write!(f, "not glTF saya can read: {why}"),
            Self::Unsupported(what) => write!(f, "saya doesn't read {what}"),
            Self::Broken(what) => write!(f, "a broken file: {what}"),
        }
    }
}

impl std::error::Error for SceneError {}

/// The folder part of `name`, with its slash: `trees/oak.glb` → `trees/`.
fn folder_of(name: &str) -> &str {
    name.rfind('/').map_or("", |at| &name[..=at])
}

/// `uri` (relative to the file named `from`) as a name inside the assets folder, its `..`s taken
/// back and its percent-escapes decoded; none for one that would leave the folder or isn't
/// relative.
pub fn resolve(from: &str, uri: &str) -> Option<String> {
    let decoded = percent_decode(uri)?;
    if decoded.contains("://") || decoded.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = folder_of(from)
        .split('/')
        .filter(|p| !p.is_empty())
        .collect();
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The bytes of a `data:` URI's base64 payload, or none if it isn't one.
pub fn data_uri(uri: &str) -> Option<Result<Vec<u8>, String>> {
    let rest = uri.strip_prefix("data:")?;
    let (header, payload) = rest.split_once(',')?;
    if !header.ends_with(";base64") {
        return Some(Err("a data URI that isn't base64".into()));
    }
    Some(base64(payload))
}

/// Standard base64 (padding optional), as a data URI writes it.
fn base64(text: &str) -> Result<Vec<u8>, String> {
    let value = |c: u8| -> Result<u32, String> {
        Ok(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            other => return Err(format!("{:?} in base64", other as char)),
        } as u32)
    };
    let digits: Vec<u8> = text
        .bytes()
        .filter(|b| *b != b'=' && !b.is_ascii_whitespace())
        .collect();
    let mut out = Vec::with_capacity(digits.len() * 3 / 4);
    for chunk in digits.chunks(4) {
        let mut bits = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            bits |= value(c)? << (18 - 6 * i);
        }
        let bytes = bits.to_be_bytes();
        out.extend_from_slice(&bytes[1..chunk.len()]);
    }
    Ok(out)
}

/// Reads the glTF file named `name` (a GLB or a `.gltf`) and whatever it names beside itself,
/// each through `read` (a file's bytes by name, or why not).
pub async fn load<R, F>(name: &str, read: R) -> Result<Scene, SceneError>
where
    R: FnMut(String) -> F,
    F: Future<Output = Result<Vec<u8>, String>>,
{
    Loader::default().load(name, read).await
}

/// Reads files one after another, reading and decoding a picture several of them name beside
/// themselves (a pack's palette, named by each of its models) only once.
#[derive(Clone, Debug, Default)]
pub struct Loader {
    pictures: HashMap<String, Arc<Pixels>>,
}

impl Loader {
    pub fn new() -> Self {
        Self::default()
    }

    /// The pictures it has decoded so far, by name.
    pub fn pictures(&self) -> usize {
        self.pictures.len()
    }

    /// Reads the glTF file named `name` and what it names beside itself through `read`, as
    /// [`load`] does, taking a picture this loader has decoded before from what it kept.
    pub async fn load<R, F>(&mut self, name: &str, read: R) -> Result<Scene, SceneError>
    where
        R: FnMut(String) -> F,
        F: Future<Output = Result<Vec<u8>, String>>,
    {
        read_scene(name, read, &mut self.pictures).await
    }
}

async fn read_scene<R, F>(
    name: &str,
    mut read: R,
    pictures: &mut HashMap<String, Arc<Pixels>>,
) -> Result<Scene, SceneError>
where
    R: FnMut(String) -> F,
    F: Future<Output = Result<Vec<u8>, String>>,
{
    let bytes = read(name.to_owned())
        .await
        .map_err(|why| SceneError::File {
            name: name.to_owned(),
            why,
        })?;
    let gltf = gltf::Gltf::from_slice(&bytes).map_err(|e| SceneError::Parse(e.to_string()))?;
    check_supported(&gltf)?;

    // Every buffer's bytes: the GLB's own, a data URI's, or a file beside this one.
    let mut buffers = Vec::new();
    for buffer in gltf.buffers() {
        let data = match buffer.source() {
            gltf::buffer::Source::Bin => gltf.blob.clone().ok_or_else(|| {
                SceneError::Broken("a buffer in a GLB with no binary chunk".into())
            })?,
            gltf::buffer::Source::Uri(uri) => fetch(name, uri, &mut read).await?,
        };
        if data.len() < buffer.length() {
            return Err(SceneError::Broken(format!(
                "buffer {} holds {} bytes of its {}",
                buffer.index(),
                data.len(),
                buffer.length()
            )));
        }
        buffers.push(data);
    }

    // Every image, decoded: one beside the file that's been decoded before taken from `pictures`.
    let mut decoded = Vec::new();
    let mut image_names = Vec::new();
    for image in gltf.images() {
        let (label, bytes, named) = match image.source() {
            gltf::image::Source::View { view, .. } => {
                let buffer = &buffers[view.buffer().index()];
                let range = view.offset()..view.offset() + view.length();
                let bytes = buffer.get(range).ok_or_else(|| {
                    SceneError::Broken(format!("image {}'s view past its buffer", image.index()))
                })?;
                (format!("image {}", image.index()), bytes.to_vec(), None)
            }
            gltf::image::Source::Uri { uri, .. } => {
                let named = (data_uri(uri).is_none())
                    .then(|| resolve(name, uri))
                    .flatten();
                if let Some(kept) = named.as_ref().and_then(|n| pictures.get(n)) {
                    decoded.push(Arc::clone(kept));
                    image_names.push(named);
                    continue;
                }
                let label = named.clone().unwrap_or_else(|| uri.to_owned());
                (label, fetch(name, uri, &mut read).await?, named)
            }
        };
        let pixels = Arc::new(
            images::decode(&bytes).map_err(|e| SceneError::Broken(format!("{label}: {e}")))?,
        );
        if let Some(named) = &named {
            pictures.insert(named.clone(), Arc::clone(&pixels));
        }
        decoded.push(pixels);
        image_names.push(named);
    }

    let textures = gltf
        .textures()
        .map(|texture| {
            use gltf::texture::{MagFilter, MinFilter, WrappingMode};
            let sampler = texture.sampler();
            let wrap = |mode| match mode {
                WrappingMode::Repeat => Wrap::Repeat,
                WrappingMode::ClampToEdge => Wrap::Clamp,
                WrappingMode::MirroredRepeat => Wrap::Mirror,
            };
            let min = sampler.min_filter();
            Texture {
                image: texture.source().index(),
                mag: match sampler.mag_filter() {
                    Some(MagFilter::Nearest) => Filter::Nearest,
                    _ => Filter::Linear,
                },
                min: match min {
                    Some(
                        MinFilter::Nearest
                        | MinFilter::NearestMipmapNearest
                        | MinFilter::NearestMipmapLinear,
                    ) => Filter::Nearest,
                    _ => Filter::Linear,
                },
                mipmaps: !matches!(min, Some(MinFilter::Nearest | MinFilter::Linear)),
                wrap_u: wrap(sampler.wrap_s()),
                wrap_v: wrap(sampler.wrap_t()),
            }
        })
        .collect();

    let materials = gltf.materials().map(material).collect();
    let skins = rigs::read_skins(&gltf, |b| buffers.get(b.index()).map(Vec::as_slice))
        .map_err(SceneError::Broken)?;
    let clips = rigs::read_clips(&gltf, |b| buffers.get(b.index()).map(Vec::as_slice))
        .map_err(SceneError::Broken)?;

    let get = |buffer: gltf::Buffer| buffers.get(buffer.index()).map(Vec::as_slice);
    let mut meshes = Vec::new();
    for mesh in gltf.meshes() {
        let mut primitives = Vec::new();
        for primitive in mesh.primitives() {
            primitives.push(read_primitive(&primitive, get).map_err(|why| {
                SceneError::Broken(format!(
                    "mesh {} ({}), primitive {}: {why}",
                    mesh.index(),
                    mesh.name().unwrap_or("unnamed"),
                    primitive.index()
                ))
            })?);
        }
        meshes.push(Mesh {
            name: mesh.name().map(str::to_owned),
            primitives,
        });
    }

    let mut nodes: Vec<Node> = gltf
        .nodes()
        .map(|node| {
            let (translation, rotation, scale) = node.transform().decomposed();
            Node {
                name: node.name().map(str::to_owned),
                parent: None,
                children: node.children().map(|c| c.index()).collect(),
                local: node.transform().matrix(),
                rest: Trs {
                    translation,
                    rotation,
                    scale,
                },
                world: node.transform().matrix(),
                mesh: node.mesh().map(|m| m.index()),
                skin: node.skin().map(|s| s.index()),
                extras: node.extras().as_ref().map(|raw| raw.get().to_owned()),
            }
        })
        .collect();
    for index in 0..nodes.len() {
        for child in nodes[index].children.clone() {
            nodes[child].parent = Some(index);
        }
    }
    let roots: Vec<usize> = match gltf.default_scene().or_else(|| gltf.scenes().next()) {
        Some(scene) => scene.nodes().map(|n| n.index()).collect(),
        None => (0..nodes.len())
            .filter(|&i| nodes[i].parent.is_none())
            .collect(),
    };
    // Each node's place in the world, down from the roots.
    let mut stack: Vec<(usize, Matrix)> = roots.iter().map(|&r| (r, IDENTITY)).collect();
    let mut seen = vec![false; nodes.len()];
    while let Some((index, above)) = stack.pop() {
        if std::mem::replace(&mut seen[index], true) {
            return Err(SceneError::Broken(format!("node {index} is reached twice")));
        }
        let world = multiply(&above, &nodes[index].local);
        nodes[index].world = world;
        stack.extend(nodes[index].children.iter().map(|&c| (c, world)));
    }

    Ok(Scene {
        nodes,
        roots,
        meshes,
        materials,
        textures,
        images: decoded,
        image_names,
        skins,
        clips,
    })
}

/// The bytes `uri` names, from the file named `from`: a data URI's, or a file's beside it.
async fn fetch<R, F>(from: &str, uri: &str, read: &mut R) -> Result<Vec<u8>, SceneError>
where
    R: FnMut(String) -> F,
    F: Future<Output = Result<Vec<u8>, String>>,
{
    if let Some(data) = data_uri(uri) {
        return data.map_err(|why| SceneError::Broken(format!("{from}: {why}")));
    }
    let name = resolve(from, uri).ok_or_else(|| SceneError::File {
        name: uri.to_owned(),
        why: format!("named by {from}, outside the assets folder"),
    })?;
    read(name.clone())
        .await
        .map_err(|why| SceneError::File { name, why })
}

/// Refuses a file that requires an extension saya doesn't read, or a primitive that isn't
/// triangles.
fn check_supported(gltf: &gltf::Gltf) -> Result<(), SceneError> {
    if let Some(missing) = gltf
        .extensions_required()
        .find(|e| !SUPPORTED_EXTENSIONS.contains(e))
    {
        return Err(SceneError::Unsupported(format!(
            "the extension {missing}, which the file requires"
        )));
    }
    for mesh in gltf.meshes() {
        for primitive in mesh.primitives() {
            use gltf::mesh::Mode;
            if matches!(
                primitive.mode(),
                Mode::Points | Mode::Lines | Mode::LineLoop | Mode::LineStrip
            ) {
                return Err(SceneError::Unsupported(format!(
                    "{:?}, in mesh {} ({}): saya draws triangles",
                    primitive.mode(),
                    mesh.index(),
                    mesh.name().unwrap_or("unnamed")
                )));
            }
        }
    }
    Ok(())
}

fn texture_ref(info: Option<gltf::texture::Info>) -> Option<TextureRef> {
    info.map(|info| {
        let moved = info.texture_transform();
        TextureRef {
            texture: info.texture().index(),
            uv_set: moved
                .as_ref()
                .and_then(|t| t.tex_coord())
                .unwrap_or(info.tex_coord()),
            transform: moved.map_or(UvTransform::IDENTITY, |t| UvTransform {
                offset: t.offset(),
                rotation: t.rotation(),
                scale: t.scale(),
            }),
        }
    })
}

fn material(material: gltf::Material) -> Material {
    let pbr = material.pbr_metallic_roughness();
    let strength = material.emissive_strength().unwrap_or(1.0);
    Material {
        name: material.name().map(str::to_owned),
        base_color: pbr.base_color_factor(),
        base_color_texture: texture_ref(pbr.base_color_texture()),
        metallic: pbr.metallic_factor(),
        roughness: pbr.roughness_factor(),
        metallic_roughness_texture: texture_ref(pbr.metallic_roughness_texture()),
        normal_texture: material.normal_texture().map(|n| TextureRef {
            texture: n.texture().index(),
            uv_set: n.tex_coord(),
            transform: UvTransform::IDENTITY,
        }),
        emissive: material.emissive_factor().map(|c| c * strength),
        emissive_texture: texture_ref(material.emissive_texture()),
        alpha: match material.alpha_mode() {
            gltf::material::AlphaMode::Opaque => Alpha::Opaque,
            gltf::material::AlphaMode::Mask => Alpha::Mask(material.alpha_cutoff().unwrap_or(0.5)),
            gltf::material::AlphaMode::Blend => Alpha::Blend,
        },
        double_sided: material.double_sided(),
        unlit: material.unlit(),
    }
}

/// One primitive's attributes and triangles.
fn read_primitive<'a, 's, F>(
    primitive: &'a gltf::Primitive<'a>,
    get: F,
) -> Result<Primitive, String>
where
    F: Clone + Fn(gltf::Buffer<'a>) -> Option<&'s [u8]>,
{
    let reader = primitive.reader(get);
    let positions: Vec<[f32; 3]> = reader.read_positions().ok_or("no positions")?.collect();
    let count = positions.len();
    let normals: Option<Vec<[f32; 3]>> = reader.read_normals().map(Iterator::collect);
    let uvs: Vec<[f32; 2]> = reader
        .read_tex_coords(0)
        .map(|t| t.into_f32().collect())
        .unwrap_or_else(|| vec![[0.0, 0.0]; count]);
    let colors: Vec<[f32; 4]> = reader
        .read_colors(0)
        .map(|c| c.into_rgba_f32().collect())
        .unwrap_or_else(|| vec![[1.0; 4]; count]);
    let listed: Vec<u32> = reader
        .read_indices()
        .map(|i| i.into_u32().collect())
        .unwrap_or_else(|| (0..count as u32).collect());
    // A skinned primitive's first set of joints and weights; the weights made to sum to 1.
    let joints: Vec<[u16; 4]> = reader
        .read_joints(0)
        .map(|j| j.into_u16().collect())
        .unwrap_or_default();
    let weights: Vec<[f32; 4]> = reader
        .read_weights(0)
        .map(|w| {
            w.into_f32()
                .map(|w| {
                    let sum: f32 = w.iter().sum();
                    if sum > 0.0 {
                        w.map(|v| v / sum)
                    } else {
                        [1.0, 0.0, 0.0, 0.0]
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    if normals.as_ref().is_some_and(|n| n.len() != count)
        || uvs.len() != count
        || colors.len() != count
        || joints.len() != weights.len()
        || (!joints.is_empty() && joints.len() != count)
    {
        return Err("attributes of different lengths".into());
    }
    if let Some(bad) = listed.iter().find(|&&i| i as usize >= count) {
        return Err(format!("index {bad} past its {count} vertices"));
    }
    let indices = triangles(primitive.mode(), &listed);
    let material = primitive.material().index();
    Ok(match normals {
        Some(normals) => Primitive {
            positions,
            normals,
            uvs,
            colors,
            joints,
            weights,
            indices,
            material,
        },
        None => flat(
            &positions, &uvs, &colors, &joints, &weights, &indices, material,
        ),
    })
}

/// `listed` as a triangle list, from `mode`'s strips or fans where it's one of them.
fn triangles(mode: gltf::mesh::Mode, listed: &[u32]) -> Vec<u32> {
    use gltf::mesh::Mode;
    match mode {
        Mode::TriangleStrip => (2..listed.len())
            .flat_map(|i| {
                // Every other triangle of a strip is wound the other way: turned back here.
                if i % 2 == 0 {
                    [listed[i - 2], listed[i - 1], listed[i]]
                } else {
                    [listed[i - 1], listed[i - 2], listed[i]]
                }
            })
            .collect(),
        Mode::TriangleFan => (2..listed.len())
            .flat_map(|i| [listed[0], listed[i - 1], listed[i]])
            .collect(),
        _ => listed[..listed.len() / 3 * 3].to_vec(),
    }
}

/// A primitive with no normals, as glTF asks one drawn: flat, each triangle's corners its own,
/// facing the way it's wound.
fn flat(
    positions: &[[f32; 3]],
    uvs: &[[f32; 2]],
    colors: &[[f32; 4]],
    joints: &[[u16; 4]],
    weights: &[[f32; 4]],
    indices: &[u32],
    material: Option<usize>,
) -> Primitive {
    let skinned = !joints.is_empty();
    let mut out = Primitive {
        positions: Vec::with_capacity(indices.len()),
        normals: Vec::with_capacity(indices.len()),
        uvs: Vec::with_capacity(indices.len()),
        colors: Vec::with_capacity(indices.len()),
        joints: Vec::new(),
        weights: Vec::new(),
        indices: (0..indices.len() as u32).collect(),
        material,
    };
    for tri in indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| positions[tri[k] as usize]);
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let normal = if length > 0.0 {
            n.map(|x| x / length)
        } else {
            [0.0, 1.0, 0.0]
        };
        for &i in tri {
            out.positions.push(positions[i as usize]);
            out.normals.push(normal);
            out.uvs.push(uvs[i as usize]);
            out.colors.push(colors[i as usize]);
            if skinned {
                out.joints.push(joints[i as usize]);
                out.weights.push(weights[i as usize]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `future` to its end: every read in these tests is ready at once.
    fn ready<T>(future: impl Future<Output = T>) -> T {
        let mut future = std::pin::pin!(future);
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        loop {
            if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut context) {
                return value;
            }
        }
    }

    fn encode64(bytes: &[u8]) -> String {
        const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let b = [
                chunk[0],
                *chunk.get(1).unwrap_or(&0),
                *chunk.get(2).unwrap_or(&0),
            ];
            let bits = u32::from_be_bytes([0, b[0], b[1], b[2]]);
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(DIGITS[(bits >> (18 - 6 * i) & 63) as usize] as char);
                } else {
                    out.push('=');
                }
            }
        }
        out
    }

    /// A `.gltf` of one triangle at `positions`, its buffer a data URI, with `extra` JSON added
    /// at the top level and the primitive's own fields `primitive`.
    fn triangle_gltf(extra: &str, primitive: &str, node: &str) -> String {
        let positions: Vec<u8> = [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect();
        format!(
            r#"{{"asset":{{"version":"2.0"}},
            "buffers":[{{"byteLength":36,"uri":"data:application/octet-stream;base64,{}"}}],
            "bufferViews":[{{"buffer":0,"byteLength":36}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3",
                "min":[0,0,0],"max":[1,1,0]}}],
            "meshes":[{{"name":"tri","primitives":[{{"attributes":{{"POSITION":0}}{primitive}}}]}}],
            "nodes":[{{"name":"parent","translation":[10,0,0],"children":[1]}},
                     {{"name":"child","mesh":0,"scale":[2,2,2]{node}}}],
            "scenes":[{{"nodes":[0]}}],"scene":0{extra}}}"#,
            encode64(&positions)
        )
    }

    fn from_text(text: String) -> Result<Scene, SceneError> {
        ready(load("models/tri.gltf", move |name| {
            let text = text.clone();
            async move {
                if name == "models/tri.gltf" {
                    Ok(text.into_bytes())
                } else {
                    Err(format!("no file {name}"))
                }
            }
        }))
    }

    #[test]
    fn a_triangle_with_no_normals_is_flat_placed_under_its_parent() {
        let scene = from_text(triangle_gltf("", "", r#","extras":{"door":"red"}"#)).unwrap();
        let primitive = &scene.meshes[0].primitives[0];
        assert_eq!(primitive.indices, [0, 1, 2]);
        assert_eq!(
            primitive.normals,
            [[0.0, 0.0, 1.0]; 3],
            "facing its winding"
        );
        assert_eq!(primitive.colors, [[1.0; 4]; 3]);
        let child = scene.node("child").unwrap();
        assert_eq!(child.parent, Some(0));
        assert_eq!(child.extras.as_deref(), Some(r#"{"door":"red"}"#));
        // Scaled by two, then moved ten along x by its parent.
        assert_eq!(
            transform_point(&child.world, [1.0, 0.0, 0.0]),
            [12.0, 0.0, 0.0]
        );
        assert_eq!(scene.placed_meshes().len(), 1);
        assert_eq!(scene.bounds(), Some(([10.0, 0.0, 0.0], [12.0, 2.0, 0.0])));
        assert_eq!(scene.materials, []);
    }

    #[test]
    fn lines_and_required_extensions_it_doesnt_read_are_refused_saying_why() {
        let lines = from_text(triangle_gltf("", r#","mode":1"#, "")).unwrap_err();
        assert!(
            lines.to_string().contains("Lines, in mesh 0 (tri)"),
            "{lines}"
        );
        let draco = from_text(triangle_gltf(
            r#","extensionsUsed":["KHR_draco_mesh_compression"],"extensionsRequired":["KHR_draco_mesh_compression"]"#,
            "",
            "",
        ))
        .unwrap_err();
        assert!(
            draco.to_string().contains("KHR_draco_mesh_compression"),
            "{draco}"
        );
        // Used but not required: read, the extension ignored.
        assert!(
            from_text(triangle_gltf(
                r#","extensionsUsed":["KHR_texture_transform"]"#,
                "",
                ""
            ))
            .is_ok()
        );
        assert!(matches!(
            from_text("{not json".into()).unwrap_err(),
            SceneError::Parse(_)
        ));
    }

    #[test]
    fn a_missing_file_beside_it_is_named() {
        let text = triangle_gltf("", "", "").replace(
            "data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAA",
            "../buffers/tri.bin",
        );
        let error = from_text(text).unwrap_err();
        assert_eq!(
            error,
            SceneError::File {
                name: "buffers/tri.bin".into(),
                why: "no file buffers/tri.bin".into()
            }
        );
    }

    #[test]
    fn a_loader_reads_a_picture_two_files_name_once() {
        // Two files naming one palette beside them, as a pack's models do.
        let png = {
            let mut bytes = Vec::new();
            let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&[9, 8, 7, 255])
                .unwrap();
            bytes
        };
        let with_image = triangle_gltf(r#","images":[{"uri":"../Textures/palette.png"}]"#, "", "");
        let mut asked = Vec::new();
        let mut loader = Loader::new();
        for file in ["kit/a.gltf", "kit/b.gltf"] {
            let scene = ready(loader.load(file, |name| {
                asked.push(name.clone());
                let bytes = if name.ends_with(".png") {
                    Ok(png.clone())
                } else {
                    Ok(with_image.clone().into_bytes())
                };
                async move { bytes }
            }))
            .unwrap();
            assert_eq!(scene.images[0].rgba, [9, 8, 7, 255]);
            assert_eq!(scene.image_names, [Some("Textures/palette.png".to_owned())]);
        }
        assert_eq!(asked, ["kit/a.gltf", "Textures/palette.png", "kit/b.gltf"]);
        assert_eq!(loader.pictures(), 1);
    }

    #[test]
    fn strips_and_fans_become_triangles_wound_alike() {
        use gltf::mesh::Mode;
        assert_eq!(
            triangles(Mode::TriangleStrip, &[0, 1, 2, 3]),
            [0, 1, 2, 2, 1, 3]
        );
        assert_eq!(
            triangles(Mode::TriangleFan, &[0, 1, 2, 3]),
            [0, 1, 2, 0, 2, 3]
        );
        assert_eq!(triangles(Mode::Triangles, &[0, 1, 2, 3]), [0, 1, 2]);
    }

    #[test]
    fn names_beside_a_file_stay_inside_the_folder() {
        assert_eq!(
            resolve("trees/oak.glb", "oak.bin").as_deref(),
            Some("trees/oak.bin")
        );
        assert_eq!(
            resolve("kit/models/a.glb", "../Textures/colormap.png").as_deref(),
            Some("kit/Textures/colormap.png")
        );
        assert_eq!(
            resolve("a.gltf", "my%20file.bin").as_deref(),
            Some("my file.bin")
        );
        assert_eq!(resolve("a.gltf", "../outside.bin"), None);
        assert_eq!(resolve("a.gltf", "/etc/passwd"), None);
        assert_eq!(resolve("a.gltf", "https://example.com/x.bin"), None);
    }

    #[test]
    fn base64_reads_what_it_writes_with_or_without_padding() {
        for bytes in [&b""[..], b"a", b"ab", b"abc", b"abcd", &[0, 255, 128, 7, 9]] {
            let text = encode64(bytes);
            assert_eq!(base64(&text).unwrap(), bytes);
            assert_eq!(base64(text.trim_end_matches('=')).unwrap(), bytes);
        }
        assert!(base64("ab*d").is_err());
        assert!(data_uri("data:text/plain,hello").unwrap().is_err());
        assert!(data_uri("file.bin").is_none());
    }

    #[test]
    fn a_uv_transform_scales_turns_then_moves() {
        assert_eq!(UvTransform::IDENTITY.apply([0.3, 0.7]), [0.3, 0.7]);
        let moved = UvTransform {
            offset: [0.5, 0.25],
            rotation: 0.0,
            scale: [2.0, 0.5],
        };
        assert_eq!(moved.apply([1.0, 1.0]), [2.5, 0.75]);
        // The extension's own example: half scale, a quarter turn and an offset of (0, 1) show the
        // picture's lower left quadrant, turned. Its README's GLSL, read as GLSL (by columns),
        // would send these corners off the picture; this sense, three.js's, keeps them on it.
        let quadrant = UvTransform {
            offset: [0.0, 1.0],
            rotation: std::f32::consts::FRAC_PI_2,
            scale: [0.5, 0.5],
        };
        for (corner, expected) in [
            ([0.0, 0.0], [0.0, 1.0]),
            ([1.0, 0.0], [0.0, 0.5]),
            ([0.0, 1.0], [0.5, 1.0]),
            ([1.0, 1.0], [0.5, 0.5]),
        ] {
            let [u, v] = quadrant.apply(corner);
            assert!(
                (u - expected[0]).abs() < 1e-6 && (v - expected[1]).abs() < 1e-6,
                "{corner:?} → {u}, {v}"
            );
        }
    }

    #[test]
    fn matrices_multiply_in_gltfs_column_order() {
        let move_x: Matrix = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [5.0, 0.0, 0.0, 1.0],
        ];
        let scale: Matrix = [
            [2.0, 0.0, 0.0, 0.0],
            [0.0, 2.0, 0.0, 0.0],
            [0.0, 0.0, 2.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        // Scaled first, then moved.
        assert_eq!(
            transform_point(&multiply(&move_x, &scale), [1.0, 1.0, 1.0]),
            [7.0, 2.0, 2.0]
        );
        assert_eq!(multiply(&IDENTITY, &scale), scale);
    }
}
