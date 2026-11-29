//! Models read from files (graphics library plan, checkpoint 5): saya's, the graphics library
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

pub mod glb;
pub mod normals;
