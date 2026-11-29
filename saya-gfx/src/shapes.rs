//! Meshes built by code.
//!
//! Each follows its three.js twin vertex for vertex, so a shape drawn by the new renderer stands
//! exactly where the old one stood (the plan's parity rule: when two pictures differ, it should be
//! the drawing that differs, never the shape).

use bytemuck::{Pod, Zeroable};

/// One vertex of a lit mesh: where it is and which way it faces, both in the mesh's own space.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct PositionNormal {
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

impl PositionNormal {
    /// The vertex layout's attributes: position at `@location(0)`, normal at `@location(1)`.
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];

    /// The vertex buffer layout for a buffer of these, one per vertex.
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// A triangle list with no index: every three vertices are one triangle, wound
/// counter-clockwise seen from outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<PositionNormal>,
}

impl Mesh {
    pub fn triangle_count(&self) -> usize {
        self.vertices.len() / 3
    }
}

/// `Math.sign`: 0 stays 0 (Rust's `signum` would give 1).
fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// One side of three's `BoxGeometry` (its `buildPlane`): a `grid_x` × `grid_y` grid of quads on
/// the plane where axis `w` is `depth / 2`, two triangles a quad, in three's order. Appends the
/// side's vertices (expanded from three's index, as `toNonIndexed` does) to `out`.
#[allow(clippy::too_many_arguments)]
fn box_side(
    (u, v, w): (usize, usize, usize),
    (udir, vdir): (f64, f64),
    (width, height, depth): (f64, f64, f64),
    (grid_x, grid_y): (usize, usize),
    out: &mut Vec<[f64; 3]>,
) {
    let mut corners = Vec::with_capacity((grid_x + 1) * (grid_y + 1));
    for iy in 0..=grid_y {
        let y = iy as f64 * (height / grid_y as f64) - height / 2.0;
        for ix in 0..=grid_x {
            let x = ix as f64 * (width / grid_x as f64) - width / 2.0;
            let mut p = [0.0; 3];
            p[u] = x * udir;
            p[v] = y * vdir;
            p[w] = depth / 2.0;
            corners.push(p);
        }
    }
    let row = grid_x + 1;
    for iy in 0..grid_y {
        for ix in 0..grid_x {
            let a = ix + row * iy;
            let b = ix + row * (iy + 1);
            let c = (ix + 1) + row * (iy + 1);
            let d = (ix + 1) + row * iy;
            for i in [a, b, d, b, c, d] {
                out.push(corners[i]);
            }
        }
    }
}

/// three's `RoundedBoxGeometry(width, height, depth, segments, radius)`: a box with every edge
/// and corner rounded to `radius` (no more than half the shortest side), `segments` steps round
/// each curve. The same vertices in the same order, computed in double precision as JavaScript
/// does and stored as `f32` as three's `Float32Array` stores them. UVs are left out: nothing that
/// draws a rounded box reads them.
pub fn rounded_box(width: f64, height: f64, depth: f64, segments: usize, radius: f64) -> Mesh {
    // An odd count, so a flat strip joins the rounded corners on every side.
    let total = segments * 2 + 1;
    let radius = radius.min(width / 2.0).min(height / 2.0).min(depth / 2.0);

    // three starts from a unit box with that many segments on every axis, in its side order:
    // +x, −x, +y, −y, +z, −z.
    let (x, y, z) = (0, 1, 2);
    let mut unit = Vec::new();
    box_side(
        (z, y, x),
        (-1.0, -1.0),
        (1.0, 1.0, 1.0),
        (total, total),
        &mut unit,
    );
    box_side(
        (z, y, x),
        (1.0, -1.0),
        (1.0, 1.0, -1.0),
        (total, total),
        &mut unit,
    );
    box_side(
        (x, z, y),
        (1.0, 1.0),
        (1.0, 1.0, 1.0),
        (total, total),
        &mut unit,
    );
    box_side(
        (x, z, y),
        (1.0, -1.0),
        (1.0, 1.0, -1.0),
        (total, total),
        &mut unit,
    );
    box_side(
        (x, y, z),
        (1.0, -1.0),
        (1.0, 1.0, 1.0),
        (total, total),
        &mut unit,
    );
    box_side(
        (x, y, z),
        (-1.0, -1.0),
        (1.0, 1.0, -1.0),
        (total, total),
        &mut unit,
    );

    if total == 1 {
        // No rounding: three returns the plain box, with its sides' flat normals.
        return plain_box(&unit, width, height, depth);
    }

    // Each vertex moves to the inner box's corner on its side, then out by `radius` along the
    // direction from the vertex's segment centre (three's `halfSegmentSize` nudge), which is
    // also its normal.
    let inner = [
        width / 2.0 - radius,
        height / 2.0 - radius,
        depth / 2.0 - radius,
    ];
    let half_segment = 0.5 / total as f64;
    let vertices = unit
        .iter()
        .map(|p| {
            let mut n = [0.0; 3];
            for axis in 0..3 {
                n[axis] = p[axis] - sign(p[axis]) * half_segment;
            }
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            for value in &mut n {
                *value /= length;
            }
            let mut position = [0.0f32; 3];
            let mut normal = [0.0f32; 3];
            for axis in 0..3 {
                position[axis] = (inner[axis] * sign(p[axis]) + n[axis] * radius) as f32;
                normal[axis] = n[axis] as f32;
            }
            PositionNormal { position, normal }
        })
        .collect();
    Mesh { vertices }
}

/// The unrounded box: the unit grid scaled to size, each side's vertices with its flat normal.
fn plain_box(unit: &[[f64; 3]], width: f64, height: f64, depth: f64) -> Mesh {
    let per_side = unit.len() / 6;
    let normals = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    let vertices = unit
        .iter()
        .enumerate()
        .map(|(i, p)| PositionNormal {
            position: [
                (p[0] * width) as f32,
                (p[1] * height) as f32,
                (p[2] * depth) as f32,
            ],
            normal: normals[i / per_side],
        })
        .collect();
    Mesh { vertices }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    #[test]
    fn has_three_s_vertex_count() {
        // Six sides of (2s + 1)² quads, two triangles each, three vertices a triangle.
        let mesh = rounded_box(1.0, 1.0, 1.0, 3, 0.015);
        assert_eq!(mesh.vertices.len(), 6 * 7 * 7 * 6);
        assert_eq!(mesh.triangle_count(), 6 * 7 * 7 * 2);
    }

    #[test]
    fn stays_inside_its_box_and_reaches_every_face() {
        let (w, h, d) = (0.996, 0.8, 0.6);
        let mesh = rounded_box(w, h, d, 3, 0.05);
        let mut max = [0.0f32; 3];
        for v in &mesh.vertices {
            for (furthest, coordinate) in max.iter_mut().zip(v.position) {
                *furthest = furthest.max(coordinate.abs());
            }
        }
        for (axis, size) in [w, h, d].into_iter().enumerate() {
            assert!(
                (f64::from(max[axis]) - size / 2.0).abs() < 1e-6,
                "axis {axis}: {max:?}"
            );
        }
    }

    #[test]
    fn normals_are_unit_length_and_point_outward() {
        let mesh = rounded_box(1.0, 1.0, 1.0, 3, 0.1);
        for v in &mesh.vertices {
            assert!((dot(v.normal, v.normal) - 1.0).abs() < 1e-5);
            assert!(dot(v.normal, v.position) > 0.0, "{v:?}");
        }
    }

    #[test]
    fn triangles_wind_counter_clockwise_from_outside() {
        let mesh = rounded_box(1.0, 1.0, 1.0, 2, 0.1);
        for tri in mesh.vertices.as_chunks::<3>().0 {
            let [a, b, c] = [tri[0].position, tri[1].position, tri[2].position];
            let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let face = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            // Facing the same way as the vertices' own normals (degenerate slivers aside).
            let normal = tri[0].normal;
            if dot(face, face) > 1e-12 {
                assert!(dot(face, normal) > 0.0, "{tri:?}");
            }
        }
    }

    #[test]
    fn the_radius_is_capped_at_half_the_shortest_side() {
        let capped = rounded_box(1.0, 0.2, 1.0, 2, 0.5);
        let max_y = capped
            .vertices
            .iter()
            .map(|v| v.position[1].abs())
            .fold(0.0, f32::max);
        assert!((max_y - 0.1).abs() < 1e-6);
    }

    #[test]
    fn no_segments_is_a_plain_box() {
        let mesh = rounded_box(2.0, 1.0, 1.0, 0, 0.1);
        assert_eq!(mesh.vertices.len(), 6 * 6);
        assert!(
            mesh.vertices
                .iter()
                .all(|v| v.position[0].abs() == 1.0 || v.normal[0] == 0.0)
        );
    }
}
