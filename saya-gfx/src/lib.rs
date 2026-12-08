//! The frame's plumbing on wgpu (wgpu renderer plan, W20): saya's, the graphics library other
//! projects build on (docs/plan/graphics-library-plan.html).
//!
//! Generic: nothing here knows about Rubirium's cube, its worlds or its simulation, and the
//! boundary test (`tests/boundaries.rs`) keeps it that way, so another project could take it.
//! A renderer built on it decides what to draw; this crate supplies the parts any such renderer
//! needs:
//!
//! - [`gpu`]: an adapter, and a device with the limits and features a renderer asks for.
//! - [`screen`]: a surface configured, resized, and a frame taken from it, or skipped when the
//!   surface can't give one.
//! - [`mesh`]: one mesh type, triangles by an index into vertices with a place, a normal, a uv and
//!   a colour, and its buffers on the GPU (the additions plan, checkpoint 4).
//! - [`shapes`]: meshes built by code (a rounded box, a box, a plane, a sphere, a cylinder, a
//!   cone and a capsule), as three.js builds them.
//! - [`instances`]: many copies of a mesh, each with a transform and a tint, drawn in one call;
//!   the upright before the mirrored, what's see-through back to front, and culling.
//! - [`skin`]: rigged meshes' copies, each vertex's joints and weights, and every figure's joints'
//!   matrices in one buffer (the additions plan, checkpoint 10).
//! - [`target`]: the textures a frame draws into besides the screen: a depth buffer, and a
//!   scene's light and depth with the copies of both that see-through surfaces read, at one
//!   sample a pixel or four (MSAA, the additions plan, checkpoint 8).
//! - [`shadow`]: shadow maps for directional lights, one layer each, their pass, and a light's
//!   view round the scene, or a camera's cascades (the additions plan, checkpoint 7).
//! - [`overlay`], [`lines`] and, with the `text` feature, `text`: what's drawn over the finished
//!   frame (the additions plan, checkpoint 9): quads in points over an atlas, a font's glyphs made
//!   at the screen's scale, and lines in the world for seeing what the code thinks.
//! - [`sky_light`]: a sky's light on a scene, prepared from its cube map: nine numbers for the
//!   diffuse light and a mip chain for the reflections.
//! - [`mips`]: mip chains made on the GPU, each level the mean of the one above.
//! - [`blend`]: blend presets for what's drawn over a scene, the alpha kept free for a mask.
//! - [`sprites`]: soft camera-facing sprites, an instance each, drawn in batches rewritten every
//!   frame.
//! - [`far_cards`]: a model baked into an atlas of views from over its upper hemisphere, and the
//!   maths that picks the view a far card shows.
//! - [`texture`]: a picture's pixels on the GPU with their mip chain, as colour or data, or levels
//!   made elsewhere in a named format; and the usual samplers (the additions plan, checkpoint 5).
//! - [`capture`]: a frame drawn into a texture and read back as RGBA pixels, on the web and
//!   natively alike. Tests and the visual stills are made from these, never from screenshots of
//!   a canvas (a headless browser's software WebGPU never shows one).
//! - [`census`]: what each live texture costs, counted as the lab's census counts it.
//! - [`timer`]: a frame's GPU time, the span of its render passes' timestamps.
//! - [`kept`]: pipelines and layouts made once, by name, and kept while a renderer rebuilds its
//!   parts for new data.

pub mod blend;
pub mod capture;
pub mod census;
pub mod far_cards;
pub mod gpu;
pub mod instances;
pub mod kept;
pub mod lines;
pub mod mesh;
pub mod mips;
pub mod overlay;
pub mod pipeline;
pub mod screen;
pub mod settle;
pub mod shadow;
pub mod shapes;
#[cfg(all(target_vendor = "apple", target_abi = "sim"))]
mod simulator;
pub mod skin;
pub mod sky_light;
pub mod sprites;
pub mod target;
#[cfg(feature = "text")]
pub mod text;
pub mod texture;
pub mod timer;

pub mod shaders {
    //! saya-gfx's own shaders as finished WGSL, joined by `build.rs` from `shaders/`.
    include!(concat!(env!("OUT_DIR"), "/shaders.rs"));
}
