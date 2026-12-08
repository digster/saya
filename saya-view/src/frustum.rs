//! What a camera sees (the additions plan, checkpoint 3): the six planes round its view, to cull
//! what's outside it before it's drawn. Made from a view-projection matrix in WebGPU's clip space
//! (depth 0 near, 1 far), so any camera's works: [`crate::Camera::frustum`].
//!
//! A test is conservative: what it says is outside is outside, and something it says is inside
//! may still be just outside a corner (a box near two planes at once). Culling only needs the
//! first.

use glam::{Mat4, Vec3, Vec4};

/// Six planes, each `normal · p + d ≥ 0` for a point inside: left, right, bottom, top, near, far.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frustum {
    planes: [Vec4; 6],
}

impl Frustum {
    /// The frustum of `view_proj` (world to clip space, depth 0 to 1), its planes unit length.
    pub fn from_view_proj(view_proj: Mat4) -> Self {
        let [r0, r1, r2, r3] = [0, 1, 2, 3].map(|i| view_proj.row(i));
        let planes = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2].map(|plane| {
            let length = plane.truncate().length();
            if length > 0.0 && length.is_finite() {
                plane / length
            } else {
                plane
            }
        });
        Self { planes }
    }

    /// The planes, as (normal, distance): left, right, bottom, top, near, far.
    pub fn planes(&self) -> [Vec4; 6] {
        self.planes
    }

    /// Whether `point` is inside.
    pub fn contains(&self, point: Vec3) -> bool {
        self.planes
            .iter()
            .all(|plane| plane.truncate().dot(point) + plane.w >= 0.0)
    }

    /// Whether any of the sphere at `centre` of `radius` may be inside.
    pub fn sees_sphere(&self, centre: Vec3, radius: f32) -> bool {
        self.planes
            .iter()
            .all(|plane| plane.truncate().dot(centre) + plane.w >= -radius)
    }

    /// Whether any of the axis-aligned box `min`..`max` may be inside: for each plane, the box's
    /// corner furthest along its normal is on its inside.
    pub fn sees_box(&self, min: Vec3, max: Vec3) -> bool {
        self.planes.iter().all(|plane| {
            let normal = plane.truncate();
            let corner = Vec3::select(normal.cmpge(Vec3::ZERO), max, min);
            normal.dot(corner) + plane.w >= 0.0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Camera;

    /// A camera at z 5 looking down −Z, 90° high, from 1 to 20.
    fn camera() -> Camera {
        Camera::perspective(Vec3::new(0.0, 0.0, 5.0), Vec3::NEG_Z, 90.0, 1.0, 20.0)
    }

    #[test]
    fn holds_what_the_camera_sees_and_nothing_behind_or_beyond() {
        let frustum = camera().frustum(1.0);
        assert!(frustum.contains(Vec3::ZERO));
        assert!(frustum.contains(Vec3::new(2.0, -2.0, 0.0)), "inside 90°");
        assert!(!frustum.contains(Vec3::new(6.0, 0.0, 0.0)), "outside 90°");
        assert!(
            !frustum.contains(Vec3::new(0.0, 0.0, 4.5)),
            "nearer than the near plane"
        );
        assert!(!frustum.contains(Vec3::new(0.0, 0.0, 9.0)), "behind");
        assert!(
            !frustum.contains(Vec3::new(0.0, 0.0, -16.0)),
            "beyond the far plane"
        );
    }

    #[test]
    fn a_sphere_or_a_box_reaching_in_is_seen() {
        let frustum = camera().frustum(1.0);
        // Just outside the right plane, the sphere's edge reaches back in.
        assert!(!frustum.sees_sphere(Vec3::new(8.0, 0.0, 0.0), 1.0));
        assert!(frustum.sees_sphere(Vec3::new(8.0, 0.0, 0.0), 3.0));
        assert!(frustum.sees_box(Vec3::new(4.0, -1.0, -1.0), Vec3::new(6.0, 1.0, 1.0)));
        assert!(!frustum.sees_box(Vec3::new(7.0, -1.0, -1.0), Vec3::new(9.0, 1.0, 1.0)));
        // A box behind the camera isn't, however large across.
        assert!(!frustum.sees_box(Vec3::new(-50.0, -50.0, 6.0), Vec3::new(50.0, 50.0, 8.0)));
    }

    #[test]
    fn an_orthographic_cameras_is_a_box() {
        let above = Camera::orthographic(Vec3::new(0.0, 10.0, 0.0), Vec3::NEG_Y, 4.0, 0.5, 30.0);
        let frustum = above.frustum(2.0);
        assert!(
            frustum.contains(Vec3::new(3.9, 0.0, 0.0)),
            "4 wide each side"
        );
        assert!(!frustum.contains(Vec3::new(4.1, 0.0, 0.0)));
        assert!(frustum.contains(Vec3::new(0.0, -15.0, 1.9)));
        assert!(!frustum.contains(Vec3::new(0.0, -15.0, 2.1)));
    }
}
