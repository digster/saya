//! Meshes built by code ([`crate::mesh::Mesh`]; the additions plan, checkpoint 4, gave them
//! one type).
//!
//! The rounded box, the box, the plane, the sphere, the cylinder and the cone follow their three.js
//! twins vertex for vertex (the plane turned to lie on the ground, as three's is with
//! `rotateX(-π / 2)`), so a shape drawn here stands exactly where three's stood (the graphics
//! library plan's parity rule: when two pictures differ, it should be the drawing that differs,
//! never the shape). The capsule is saya's own, since three's has changed its shape between
//! releases. Each is computed in double precision as JavaScript does and stored as `f32`; every
//! vertex is white until a project colours it ([`crate::mesh::Mesh::with_color`]).
//!
//! Their uvs are as WebGPU and glTF read a picture, (0, 0) at its top left and v down it: three's
//! turned over (1 − v), since three flips every picture as it uploads it and saya flips none.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use bytemuck::{Pod, Zeroable};

use crate::mesh::{Mesh, MeshVertex};

/// One vertex of a lit mesh, a place and a normal: what saya's shapes were before the mesh type,
/// and what a pipeline reading only those takes ([`Mesh::position_normals`]).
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

fn to_f32(v: [f64; 3]) -> [f32; 3] {
    v.map(|x| x as f32)
}

fn normalized(v: [f64; 3]) -> [f64; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length > 0.0 {
        v.map(|x| x / length)
    } else {
        [0.0; 3]
    }
}

/// A grid's corners, each with its uv, and its triangles by index into them.
type Grid = (Vec<([f64; 3], [f32; 2])>, Vec<u32>);

/// One side of three's `BoxGeometry` (its `buildPlane`): a `grid_x` × `grid_y` grid of corners
/// on the plane where axis `w` is `depth / 2`, each with its uv, and its quads' two triangles by
/// index into them, in three's order.
fn box_side(
    (u, v, w): (usize, usize, usize),
    (udir, vdir): (f64, f64),
    (width, height, depth): (f64, f64, f64),
    (grid_x, grid_y): (usize, usize),
) -> Grid {
    let mut corners = Vec::with_capacity((grid_x + 1) * (grid_y + 1));
    for iy in 0..=grid_y {
        let y = iy as f64 * (height / grid_y as f64) - height / 2.0;
        for ix in 0..=grid_x {
            let x = ix as f64 * (width / grid_x as f64) - width / 2.0;
            let mut p = [0.0; 3];
            p[u] = x * udir;
            p[v] = y * vdir;
            p[w] = depth / 2.0;
            let uv = [
                (ix as f64 / grid_x as f64) as f32,
                (iy as f64 / grid_y as f64) as f32,
            ];
            corners.push((p, uv));
        }
    }
    (corners, grid_indices(grid_x, grid_y, false, false))
}

/// The triangles of a grid of `rows + 1` rows of `columns + 1` corners, row by row, two to a
/// quad in three's order: (a, b, d) and (b, c, d), where a and d are a row's corners and b and c
/// the next row's. A first row that's a single point (a pole, a cone's tip) leaves out its first
/// triangles, which would have no area, as a last row that's a point leaves out its second.
fn grid_indices(columns: usize, rows: usize, top_pole: bool, bottom_pole: bool) -> Vec<u32> {
    let row = columns + 1;
    let mut indices = Vec::with_capacity(columns * rows * 6);
    for iy in 0..rows {
        for ix in 0..columns {
            let a = (ix + row * iy) as u32;
            let b = (ix + row * (iy + 1)) as u32;
            let c = (ix + 1 + row * (iy + 1)) as u32;
            let d = (ix + 1 + row * iy) as u32;
            if !(top_pole && iy == 0) {
                indices.extend([a, b, d]);
            }
            if !(bottom_pole && iy == rows - 1) {
                indices.extend([b, c, d]);
            }
        }
    }
    indices
}

/// three's unit box, `total` segments on every axis, in its side order (+x, −x, +y, −y, +z, −z):
/// each side's corners with their uv, and its triangles' corners by index into them.
fn unit_box_sides(total: usize) -> [Grid; 6] {
    let (x, y, z) = (0, 1, 2);
    let grid = (total, total);
    [
        box_side((z, y, x), (-1.0, -1.0), (1.0, 1.0, 1.0), grid),
        box_side((z, y, x), (1.0, -1.0), (1.0, 1.0, -1.0), grid),
        box_side((x, z, y), (1.0, 1.0), (1.0, 1.0, 1.0), grid),
        box_side((x, z, y), (1.0, -1.0), (1.0, 1.0, -1.0), grid),
        box_side((x, y, z), (1.0, -1.0), (1.0, 1.0, 1.0), grid),
        box_side((x, y, z), (-1.0, -1.0), (1.0, 1.0, -1.0), grid),
    ]
}

/// Each side's outward normal, in three's side order.
const SIDE_NORMALS: [[f32; 3]; 6] = [
    [1.0, 0.0, 0.0],
    [-1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, -1.0, 0.0],
    [0.0, 0.0, 1.0],
    [0.0, 0.0, -1.0],
];

/// three's `RoundedBoxGeometry(width, height, depth, segments, radius)`: a box with every edge
/// and corner rounded to `radius` (no more than half the shortest side), `segments` steps round
/// each curve. The same vertices in the same order as three's, a plain triangle list (three
/// unindexes it), so its index counts them. Its UVs are the box's before rounding, each side's
/// 0 to 1 across: three bends them round the rounded edges, and nothing saya draws reads a
/// rounded box's.
pub fn rounded_box(width: f64, height: f64, depth: f64, segments: usize, radius: f64) -> Mesh {
    // An odd count, so a flat strip joins the rounded corners on every side.
    let total = segments * 2 + 1;
    let radius = radius.min(width / 2.0).min(height / 2.0).min(depth / 2.0);
    // three starts from a unit box with that many segments on every axis, unindexed.
    let sides = unit_box_sides(total);
    let corners = |side: usize| {
        let (corners, indices) = &sides[side];
        indices.iter().map(move |&i| corners[i as usize])
    };

    if total == 1 {
        // No rounding: three returns the plain box, with its sides' flat normals.
        let vertices = (0..6)
            .flat_map(|side| {
                corners(side).map(move |(p, uv)| {
                    MeshVertex::new(
                        to_f32([p[0] * width, p[1] * height, p[2] * depth]),
                        SIDE_NORMALS[side],
                        uv,
                    )
                })
            })
            .collect();
        return Mesh::from_triangles(vertices);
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
    let vertices = (0..6)
        .flat_map(corners)
        .map(|(p, uv)| {
            let n = normalized([0, 1, 2].map(|axis| p[axis] - sign(p[axis]) * half_segment));
            let position = [0, 1, 2].map(|axis| inner[axis] * sign(p[axis]) + n[axis] * radius);
            MeshVertex::new(to_f32(position), to_f32(n), uv)
        })
        .collect();
    Mesh::from_triangles(vertices)
}

/// three's `BoxGeometry(width, height, depth)`: a box centred on the origin, each side two
/// triangles over four corners of its own, with the side's flat normal and its uv 0 to 1 across.
pub fn cuboid(width: f64, height: f64, depth: f64) -> Mesh {
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (side, (corners, side_indices)) in unit_box_sides(1).into_iter().enumerate() {
        let start = vertices.len() as u32;
        indices.extend(side_indices.iter().map(|i| i + start));
        vertices.extend(corners.iter().map(|(p, uv)| {
            MeshVertex::new(
                to_f32([p[0] * width, p[1] * height, p[2] * depth]),
                SIDE_NORMALS[side],
                *uv,
            )
        }));
    }
    Mesh::new(vertices, indices).expect("a box's index names its own corners")
}

/// three's `PlaneGeometry(width, depth, segments_x, segments_z)` lying on the ground: centred on
/// the origin in the XZ plane, facing +Y, its uv 0 to 1 across (u along +X, v along +Z: the
/// picture's top at −Z, so stood up with a quarter turn about X it reads the right way up).
pub fn plane(width: f64, depth: f64, segments_x: usize, segments_z: usize) -> Mesh {
    let (grid_x, grid_z) = (segments_x.max(1), segments_z.max(1));
    let mut vertices = Vec::with_capacity((grid_x + 1) * (grid_z + 1));
    for iz in 0..=grid_z {
        let z = iz as f64 * (depth / grid_z as f64) - depth / 2.0;
        for ix in 0..=grid_x {
            let x = ix as f64 * (width / grid_x as f64) - width / 2.0;
            let uv = [
                (ix as f64 / grid_x as f64) as f32,
                (iz as f64 / grid_z as f64) as f32,
            ];
            vertices.push(MeshVertex::new(to_f32([x, 0.0, z]), [0.0, 1.0, 0.0], uv));
        }
    }
    Mesh::new(vertices, grid_indices(grid_x, grid_z, false, false))
        .expect("a plane's index names its own corners")
}

/// three's `SphereGeometry(radius, width_segments, height_segments)`: rings from the top pole to
/// the bottom, `width_segments` round (at least 3) and `height_segments` down (at least 2), its
/// seam at −X; each pole's corners shifted half a segment along u, as three's are.
pub fn sphere(radius: f64, width_segments: usize, height_segments: usize) -> Mesh {
    let (columns, rows) = (width_segments.max(3), height_segments.max(2));
    let mut vertices = Vec::with_capacity((columns + 1) * (rows + 1));
    for iy in 0..=rows {
        let v = iy as f64 / rows as f64;
        let u_offset = if iy == 0 {
            0.5 / columns as f64
        } else if iy == rows {
            -0.5 / columns as f64
        } else {
            0.0
        };
        for ix in 0..=columns {
            let u = ix as f64 / columns as f64;
            let position = [
                -radius * (u * TAU).cos() * (v * PI).sin(),
                radius * (v * PI).cos(),
                radius * (u * TAU).sin() * (v * PI).sin(),
            ];
            vertices.push(MeshVertex::new(
                to_f32(position),
                to_f32(normalized(position)),
                [(u + u_offset) as f32, v as f32],
            ));
        }
    }
    // three's quads run the other way round the ring from the cylinder's: (a, b, d) over
    // (ix + 1, ix) of one ring and ix + 1 of the next.
    let row = columns + 1;
    let mut indices = Vec::with_capacity(columns * rows * 6);
    for iy in 0..rows {
        for ix in 0..columns {
            let a = (ix + 1 + row * iy) as u32;
            let b = (ix + row * iy) as u32;
            let c = (ix + row * (iy + 1)) as u32;
            let d = (ix + 1 + row * (iy + 1)) as u32;
            if iy != 0 {
                indices.extend([a, b, d]);
            }
            if iy != rows - 1 {
                indices.extend([b, c, d]);
            }
        }
    }
    Mesh::new(vertices, indices).expect("a sphere's index names its own corners")
}

/// three's `CylinderGeometry(radius_top, radius_bottom, height, radial_segments)`: centred on the
/// origin along Y, its side's normals sloped with it, and a flat cap on each end that has a
/// radius. Its seam is at +Z.
pub fn cylinder(radius_top: f64, radius_bottom: f64, height: f64, radial_segments: usize) -> Mesh {
    let columns = radial_segments.max(3);
    let half = height / 2.0;
    let slope = (radius_bottom - radius_top) / height;
    let mut vertices = Vec::new();
    // The side: a top ring and a bottom ring (three's one height segment).
    for iy in 0..=1 {
        let v = f64::from(iy);
        let radius = v * (radius_bottom - radius_top) + radius_top;
        for ix in 0..=columns {
            let u = ix as f64 / columns as f64;
            let (sin, cos) = (u * TAU).sin_cos();
            vertices.push(MeshVertex::new(
                to_f32([radius * sin, -v * height + half, radius * cos]),
                to_f32(normalized([sin, slope, cos])),
                [u as f32, v as f32],
            ));
        }
    }
    let mut indices = grid_indices(columns, 1, radius_top <= 0.0, radius_bottom <= 0.0);
    // three's `generateCap`: a centre per segment, then the rim, wound to face out.
    for (top, radius) in [(true, radius_top), (false, radius_bottom)] {
        if radius <= 0.0 {
            continue;
        }
        let sign = if top { 1.0 } else { -1.0 };
        let normal = [0.0, sign as f32, 0.0];
        let centres = vertices.len() as u32;
        for _ in 0..columns {
            vertices.push(MeshVertex::new(
                to_f32([0.0, half * sign, 0.0]),
                normal,
                [0.5, 0.5],
            ));
        }
        let rim = vertices.len() as u32;
        for ix in 0..=columns {
            let u = ix as f64 / columns as f64;
            let (sin, cos) = (u * TAU).sin_cos();
            vertices.push(MeshVertex::new(
                to_f32([radius * sin, half * sign, radius * cos]),
                normal,
                [(cos * 0.5 + 0.5) as f32, (0.5 - sin * 0.5 * sign) as f32],
            ));
        }
        for ix in 0..columns as u32 {
            let (centre, at) = (centres + ix, rim + ix);
            if top {
                indices.extend([at, at + 1, centre]);
            } else {
                indices.extend([at + 1, at, centre]);
            }
        }
    }
    Mesh::new(vertices, indices).expect("a cylinder's index names its own corners")
}

/// three's `ConeGeometry(radius, height, radial_segments)`: a cylinder with no top, its tip at
/// `height / 2` and its base, capped, at `−height / 2`.
pub fn cone(radius: f64, height: f64, radial_segments: usize) -> Mesh {
    cylinder(0.0, radius, height, radial_segments)
}

/// A capsule: a cylinder `length` long along Y with a hemisphere of `radius` on each end, centred
/// on the origin, `cap_segments` rings across each hemisphere (at least 1) and `radial_segments`
/// round (at least 3), its seam at +Z as the cylinder's. Its normals are a sphere's over the ends
/// and level along the side; v runs from 0 at the top pole to 1 at the bottom by distance along
/// its outline, so a texture isn't stretched over the ends.
pub fn capsule(radius: f64, length: f64, cap_segments: usize, radial_segments: usize) -> Mesh {
    let (caps, columns) = (cap_segments.max(1), radial_segments.max(3));
    let half = length.max(0.0) / 2.0;
    // The outline from the top pole down: each ring's radius and height, and its normal's
    // level and upward parts (the cosine and sine of its angle above the level).
    let mut rings: Vec<(f64, f64, f64, f64)> = Vec::new();
    for i in 0..=caps {
        let angle = FRAC_PI_2 * (1.0 - i as f64 / caps as f64);
        let (sin, cos) = angle.sin_cos();
        rings.push((radius * cos, half + radius * sin, cos, sin));
    }
    // With no straight part the two hemispheres share their equator.
    let first = if half > 0.0 { 0 } else { 1 };
    for i in first..=caps {
        let angle = -FRAC_PI_2 * (i as f64 / caps as f64);
        let (sin, cos) = angle.sin_cos();
        rings.push((radius * cos, -half + radius * sin, cos, sin));
    }
    // How far along the outline each ring is, for v.
    let mut along = vec![0.0f64];
    for pair in rings.windows(2) {
        let (r0, y0, ..) = pair[0];
        let (r1, y1, ..) = pair[1];
        along.push(along[along.len() - 1] + (r1 - r0).hypot(y1 - y0));
    }
    let total = along[along.len() - 1].max(f64::MIN_POSITIVE);
    let mut vertices = Vec::with_capacity(rings.len() * (columns + 1));
    for (&(radius, y, level, up), &distance) in rings.iter().zip(&along) {
        for ix in 0..=columns {
            let u = ix as f64 / columns as f64;
            let (sin, cos) = (u * TAU).sin_cos();
            vertices.push(MeshVertex::new(
                to_f32([radius * sin, y, radius * cos]),
                to_f32(normalized([level * sin, up, level * cos])),
                [u as f32, (distance / total) as f32],
            ));
        }
    }
    Mesh::new(vertices, grid_indices(columns, rings.len() - 1, true, true))
        .expect("a capsule's index names its own corners")
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use glam::Vec3;

    use super::*;

    fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    /// FNV-1a over the places' and normals' bits, as the rounded box's were fingerprinted before
    /// the mesh type.
    fn fingerprint(mesh: &Mesh) -> u64 {
        let mut hash: u64 = 0xcbf29ce484222325;
        for v in mesh.position_normals() {
            for x in v.position.iter().chain(&v.normal) {
                for byte in x.to_bits().to_le_bytes() {
                    hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
                }
            }
        }
        hash
    }

    #[test]
    fn the_rounded_box_is_vertex_for_vertex_what_it_was() {
        // Fingerprints of the plain triangle lists the rounded box gave before the mesh type,
        // taken from the code it replaced: the example's box and the edge cases.
        for ((w, h, d, segments, radius), count, expected) in [
            ((1.0, 1.0, 1.0, 3, 0.015), 1764, 0xcb9444d5ac668525),
            ((0.996, 0.8, 0.6, 3, 0.05), 1764, 0x528b137606eb0675),
            ((2.0, 1.0, 1.0, 0, 0.1), 36, 0xf7e77e187692c5e5),
            ((1.0, 1.0, 1.0, 4, 0.08), 2916, 0x285ced40e370c345),
        ] {
            let mesh = rounded_box(w, h, d, segments, radius);
            assert_eq!(mesh.position_normals().len(), count);
            assert_eq!(
                fingerprint(&mesh),
                expected,
                "{w} {h} {d} {segments} {radius}"
            );
        }
    }

    #[test]
    fn has_three_s_vertex_count() {
        // Six sides of (2s + 1)² quads, two triangles each, three vertices a triangle.
        let mesh = rounded_box(1.0, 1.0, 1.0, 3, 0.015);
        assert_eq!(mesh.vertices().len(), 6 * 7 * 7 * 6);
        assert_eq!(mesh.triangle_count(), 6 * 7 * 7 * 2);
    }

    #[test]
    fn the_rounded_box_stays_inside_its_box_and_reaches_every_face() {
        let (w, h, d) = (0.996, 0.8, 0.6);
        let bounds = rounded_box(w, h, d, 3, 0.05).bounds();
        for (axis, size) in [w, h, d].into_iter().enumerate() {
            assert!((f64::from(bounds.max[axis]) - size / 2.0).abs() < 1e-6);
            assert!((f64::from(bounds.min[axis]) + size / 2.0).abs() < 1e-6);
        }
    }

    #[test]
    fn the_radius_is_capped_at_half_the_shortest_side() {
        let capped = rounded_box(1.0, 0.2, 1.0, 2, 0.5);
        assert!((capped.bounds().max.y - 0.1).abs() < 1e-6);
    }

    #[test]
    fn no_segments_is_a_plain_box() {
        let mesh = rounded_box(2.0, 1.0, 1.0, 0, 0.1);
        assert_eq!(mesh.vertices().len(), 6 * 6);
        assert!(
            mesh.vertices()
                .iter()
                .all(|v| v.position[0].abs() == 1.0 || v.normal[0] == 0.0)
        );
    }

    /// Every shape, as a test sees it: its name and its mesh.
    fn shapes() -> Vec<(&'static str, Mesh)> {
        vec![
            ("rounded box", rounded_box(1.0, 0.8, 0.6, 3, 0.1)),
            ("box", cuboid(2.0, 1.0, 0.5)),
            ("plane", plane(4.0, 2.0, 3, 2)),
            ("sphere", sphere(0.7, 12, 8)),
            ("cylinder", cylinder(0.3, 0.6, 1.5, 10)),
            ("cone", cone(0.5, 1.2, 9)),
            ("capsule", capsule(0.4, 1.0, 4, 10)),
            ("ball capsule", capsule(0.4, 0.0, 3, 8)),
        ]
    }

    #[test]
    fn every_shape_winds_counter_clockwise_toward_unit_normals() {
        for (name, mesh) in shapes() {
            assert!(mesh.triangle_count() > 0, "{name}");
            for v in mesh.vertices() {
                assert!(
                    (dot(v.normal, v.normal) - 1.0).abs() < 1e-5,
                    "{name}: {v:?}"
                );
                // v from 0 to 1; u too, but for a sphere's poles, half a segment past as three's.
                assert!(
                    (-1e-6..=1.0 + 1e-6).contains(&v.uv[1]) && (-0.25..=1.25).contains(&v.uv[0]),
                    "{name}: {v:?}"
                );
                assert_eq!(v.color, MeshVertex::WHITE);
            }
            for tri in mesh.triangles() {
                let [a, b, c] = tri.map(|v| Vec3::from(v.position));
                let face = (b - a).cross(c - a);
                let normals: Vec3 = tri.iter().map(|v| Vec3::from(v.normal)).sum();
                assert!(
                    face.length() > 1e-9,
                    "{name}: a triangle with no area {tri:?}"
                );
                assert!(face.dot(normals) > 0.0, "{name}: {tri:?}");
            }
        }
    }

    #[test]
    fn every_closed_shape_is_watertight() {
        // Each edge, by its ends' places, borders exactly two triangles: the shape has no hole,
        // whatever seams its vertices are split along.
        for (name, mesh) in shapes().into_iter().filter(|(name, _)| *name != "plane") {
            let key = |v: MeshVertex| v.position.map(|x| (x * 1e5).round() as i64);
            let mut edges: HashMap<_, i32> = HashMap::new();
            for tri in mesh.triangles() {
                let corners = tri.map(key);
                for i in 0..3 {
                    let (p, q) = (corners[i], corners[(i + 1) % 3]);
                    *edges
                        .entry(if p < q { (p, q) } else { (q, p) })
                        .or_default() += 1;
                }
            }
            let open = edges.values().filter(|n| **n != 2).count();
            assert_eq!(open, 0, "{name}: {open} edges not shared by two triangles");
        }
    }

    #[test]
    fn every_shape_has_the_size_it_was_asked() {
        let size = |mesh: &Mesh| {
            let bounds = mesh.bounds();
            bounds.max - bounds.min
        };
        let close = |a: Vec3, b: Vec3| (a - b).length() < 1e-5;
        assert!(close(
            size(&cuboid(2.0, 1.0, 0.5)),
            Vec3::new(2.0, 1.0, 0.5)
        ));
        assert!(close(
            size(&plane(4.0, 2.0, 3, 2)),
            Vec3::new(4.0, 0.0, 2.0)
        ));
        assert!(close(size(&sphere(0.7, 32, 16)), Vec3::new(1.4, 1.4, 1.4)));
        assert!(close(
            size(&cylinder(0.3, 0.6, 1.5, 4)),
            Vec3::new(1.2, 1.5, 1.2)
        ));
        assert!(close(
            size(&capsule(0.4, 1.0, 4, 4)),
            Vec3::new(0.8, 1.8, 0.8)
        ));
        // A cone's tip is on top, its base at the bottom.
        let tip = cone(0.5, 1.2, 9).bounds();
        assert!((tip.max.y - 0.6).abs() < 1e-6 && (tip.min.y + 0.6).abs() < 1e-6);
    }

    #[test]
    fn the_box_the_plane_and_the_sphere_are_laid_out_as_three_s() {
        let box_mesh = cuboid(1.0, 1.0, 1.0);
        assert_eq!(
            (box_mesh.vertices().len(), box_mesh.triangle_count()),
            (24, 12)
        );
        // three's first side faces +X, its first corner at its top back.
        assert_eq!(box_mesh.vertices()[0].normal, [1.0, 0.0, 0.0]);
        assert_eq!(box_mesh.vertices()[0].position, [0.5, 0.5, 0.5]);
        let flat = plane(2.0, 2.0, 1, 1);
        assert_eq!(flat.indices(), &[0, 2, 1, 2, 3, 1]);
        // The picture's top left at the plane's −X, −Z corner.
        assert_eq!(flat.vertices()[0].uv, [0.0, 0.0]);
        assert_eq!(flat.vertices()[0].position, [-1.0, 0.0, -1.0]);
        // three's sphere: (width + 1) × (height + 1) corners, its poles' empty triangles left out.
        let ball = sphere(1.0, 8, 6);
        assert_eq!(ball.vertices().len(), 9 * 7);
        assert_eq!(ball.triangle_count(), 8 * 6 * 2 - 2 * 8);
    }
}
