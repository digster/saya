//! The example's scene: a rounded box (saya-gfx's, three's `RoundedBoxGeometry`) and a boulder
//! read from a file (`model.rs`) standing on a square floor, each vertex carrying its surface's
//! colour and roughness.
//!
//! The scene never moves, so it's one vertex buffer in world space and one draw.

use bytemuck::{Pod, Zeroable};
use saya_gfx::shapes::rounded_box;

use crate::look;

/// The box's size, a unit cube, with rounded edges of this radius in this many segments.
pub const BOX_SIZE: f32 = 1.0;
const BOX_RADIUS: f64 = 0.08;
const BOX_SEGMENTS: usize = 4;
/// Half the floor's side: a square 12 units across, centred under the box, wide enough that a
/// camera at its opening distance stands over it from any side.
pub const FLOOR_HALF: f32 = 6.0;

/// The box's colour (linear) and roughness: a warm orange plastic.
const BOX_COLOR: [f32; 4] = [0.80, 0.30, 0.08, 0.45];
/// The floor's: a pale, matte grey.
const FLOOR_COLOR: [f32; 4] = [0.55, 0.57, 0.60, 0.90];

/// One vertex: where it is and which way it faces (world space), and its surface's colour
/// (linear rgb) and roughness (a). Its WGSL twin is `VertexIn` in shaders/scene.wesl.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
}

impl Vertex {
    const ATTRIBUTES: [wgpu::VertexAttribute; 3] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4];
    /// The shadow pass reads only the position.
    const POSITION: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x3];

    /// The scene pass's vertex layout: position, normal and colour.
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBUTES,
        }
    }

    /// The shadow pass's: the same buffer, read for its positions alone.
    pub fn position_layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::POSITION,
        }
    }
}

/// The scene's triangles, wound counter-clockwise from outside: the box standing on the floor
/// (its base at y = 0), the boulder beside it, then the floor.
pub fn vertices() -> Vec<Vertex> {
    let mut out = box_vertices();
    out.extend(boulder_vertices());
    out.extend(floor_vertices());
    out
}

/// The box, standing on the floor at its middle.
pub fn box_vertices() -> Vec<Vertex> {
    let size = f64::from(BOX_SIZE);
    let cube = rounded_box(size, size, size, BOX_SEGMENTS, BOX_RADIUS);
    let lift = BOX_SIZE / 2.0;
    // The rounded box's triangles as a plain list, as its vertex buffer takes them.
    cube.position_normals()
        .into_iter()
        .map(|v| Vertex {
            position: [v.position[0], v.position[1] + lift, v.position[2]],
            normal: v.normal,
            color: BOX_COLOR,
        })
        .collect()
}

/// The boulder from its file, placed in the world where the look says (turned about its upright,
/// scaled, moved).
pub fn boulder_vertices() -> Vec<Vertex> {
    let model = crate::model::boulder().expect("the embedded boulder reads (model.rs's test)");
    let turn = glam::Mat3::from_rotation_y(look::BOULDER_TURN);
    let at = glam::Vec3::from(look::BOULDER_AT);
    model
        .iter()
        .map(|v| Vertex {
            position: (turn * glam::Vec3::from(v.position) * look::BOULDER_SCALE + at).into(),
            normal: (turn * glam::Vec3::from(v.normal)).into(),
            color: v.color,
        })
        .collect()
}

/// The floor: two triangles.
pub fn floor_vertices() -> Vec<Vertex> {
    let h = FLOOR_HALF;
    let corner = |x: f32, z: f32| Vertex {
        position: [x, 0.0, z],
        normal: [0.0, 1.0, 0.0],
        color: FLOOR_COLOR,
    };
    // Counter-clockwise seen from above (+Y).
    vec![
        corner(-h, -h),
        corner(-h, h),
        corner(h, h),
        corner(-h, -h),
        corner(h, h),
        corner(h, -h),
    ]
}

/// The radius of a sphere at the origin round everything that casts or catches a shadow: the
/// floor's corners, with room to spare.
pub fn radius() -> f32 {
    FLOOR_HALF * std::f32::consts::SQRT_2 + 0.1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_stands_on_the_floor_inside_it() {
        let (box_part, floor) = (box_vertices(), floor_vertices());
        let lowest = box_part
            .iter()
            .map(|v| v.position[1])
            .fold(f32::INFINITY, f32::min);
        assert!(
            lowest.abs() < 1e-5,
            "the box's base is on the floor: {lowest}"
        );
        for v in &box_part {
            assert!(v.position[0].abs() <= BOX_SIZE / 2.0 + 1e-5);
            assert!(v.position[2].abs() <= BOX_SIZE / 2.0 + 1e-5);
        }
        assert!(floor.iter().all(|v| v.position[1] == 0.0));
    }

    #[test]
    fn the_floor_faces_up_and_winds_counter_clockwise_from_above() {
        for tri in floor_vertices().chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|v| glam::Vec3::from(v.position));
            assert!((b - a).cross(c - a).y > 0.0);
        }
    }

    #[test]
    fn every_vertex_lies_inside_the_shadow_sphere() {
        let r = radius();
        assert!(
            vertices()
                .iter()
                .all(|v| glam::Vec3::from(v.position).length() < r)
        );
    }
}
