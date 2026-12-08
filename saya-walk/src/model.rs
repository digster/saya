//! A model from a file (graphics library plan, checkpoint 5): the boulder, `assets/boulder.glb`,
//! read with saya-assets. The file is made by code (`assets/boulder.py`) as a triangle soup, each
//! triangle carrying its own normal; saya-assets' smooth normals round it at load, as Rubirium's
//! smooth look rounds its plants. The bytes are embedded, so the desktop window, the page and the
//! iOS app all have it without loading files of their own.

use saya_assets::glb::{GlbError, error, read_primitive};
use saya_assets::normals::smooth_normals;

use crate::scene::Vertex;

/// The boulder's file, as `assets/boulder.py` writes it.
pub const BOULDER_GLB: &[u8] = include_bytes!("../assets/boulder.glb");

/// How far a bend between two of its triangles is rounded, in degrees: its lumps round, its flat
/// base keeps an edge where it meets the sides.
const CREASE_DEG: f64 = 60.0;

/// The boulder in its own space (resting on y = 0), its normals smoothed.
pub fn boulder() -> Result<Vec<Vertex>, GlbError> {
    let primitive = read_primitive(BOULDER_GLB)?;
    let attribute = |name: &str| {
        primitive
            .attribute(name)
            .ok_or_else(|| error(format!("no {name}")))
    };
    let (positions, normals, colors) = (
        attribute("POSITION")?,
        attribute("NORMAL")?,
        attribute("COLOR_0")?,
    );
    let count = positions.count();
    if count % 3 != 0 || normals.count() != count || colors.count() != count {
        return Err(error("a triangle soup with a normal and a colour a corner"));
    }
    let three = |a: &saya_assets::glb::Attribute, i: usize| [a.get(i, 0), a.get(i, 1), a.get(i, 2)];
    let at: Vec<[f32; 3]> = (0..count).map(|i| three(positions, i)).collect();
    let faces: Vec<[f32; 3]> = (0..count).map(|i| three(normals, i)).collect();
    let smooth = smooth_normals(&at, &faces, |_| 0, CREASE_DEG);
    Ok((0..count)
        .map(|i| Vertex {
            position: at[i],
            normal: smooth[i],
            color: [
                colors.get(i, 0),
                colors.get(i, 1),
                colors.get(i, 2),
                colors.get(i, 3),
            ],
        })
        .collect())
}

/// The positions of `vertices`, which bound a model for a far card.
pub fn positions(vertices: &[Vertex]) -> Vec<[f32; 3]> {
    vertices.iter().map(|v| v.position).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_boulder_reads_as_a_smoothed_soup_resting_on_the_ground() {
        let vertices = boulder().expect("the boulder's file reads");
        assert_eq!(vertices.len(), 320 * 3, "its 320 triangles");
        let lowest = vertices
            .iter()
            .map(|v| v.position[1])
            .fold(f32::INFINITY, f32::min);
        assert!(lowest.abs() < 1e-5, "it rests on y = 0: {lowest}");
        // Smoothed: corners of one triangle no longer share one normal everywhere.
        let normals: Vec<[f32; 3]> = vertices.iter().map(|v| v.normal).collect();
        assert!(!saya_assets::normals::is_faceted(&normals));
        for v in &vertices {
            let n = glam::Vec3::from(v.normal);
            assert!((n.length() - 1.0).abs() < 1e-3, "unit normals");
            assert!(v.color[3] > 0.0 && v.color[3] <= 1.0, "a roughness");
        }
    }
}
