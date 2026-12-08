//! Models and pictures read from files (graphics library plan, checkpoint 5): saya's, the graphics library
//! other projects build on (docs/plan/graphics-library-plan.html).
//!
//! Generic: nothing here knows about Rubirium, and no GPU is touched; the boundary test
//! (`tests/boundaries.rs`) keeps it that way. A host reads a file's bytes (natively from disk, in
//! a page with `fetch`) and hands them here; a renderer turns what comes out into its own vertex
//! buffers.
//!
//! - [`glb`]: binary glTF 2.0 as the plants' and animals' models are written: one mesh, one
//!   triangle primitive, its attributes by name (custom ones included) and its index. It grows
//!   when a project needs more of glTF.
//! - [`normals`]: smooth normals worked out at load, for a model whose normals are its faces'
//!   (three.js's `toCreasedNormals`, as the lab smoothed them).
//! - `images`, behind the feature of its name (the additions plan, checkpoint 5): PNG and JPEG
//!   decoded to RGBA pixels in Rust, so a window, a page and a phone get the same pixels from the
//!   same bytes; saya-gfx's `texture` puts them on the GPU.
//! - `scenes`, behind the feature of its name (the additions plan, checkpoint 6): whole glTF
//!   files, their nodes, meshes of several primitives, materials and textures, read with the gltf
//!   crate and whatever they name beside themselves read through the project's own `read`; and
//!   `rigs` with it (checkpoint 10), their skins and clips, and a clip's pose at a time.

pub mod glb;
#[cfg(feature = "images")]
pub mod images;
pub mod normals;
#[cfg(feature = "scenes")]
pub mod rigs;
#[cfg(feature = "scenes")]
pub mod scenes;
