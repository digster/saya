//! Rays from the eye into the scene, and what they meet: boxes and planes. The maths three.js's
//! `Ray` does for the lab's picking today, ported so a pick lands where it did.

use glam::{Mat4, Vec2, Vec3};

/// A half-line from `origin` along `direction` (a unit vector).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
}

impl Ray {
    /// A ray from `origin` toward `direction`, which needn't be unit length (it's normalised).
    pub fn new(origin: Vec3, direction: Vec3) -> Self {
        Self {
            origin,
            direction: direction.normalize_or_zero(),
        }
    }

    /// The ray from `eye` through a point on the screen, given as normalised device coordinates
    /// (x and y from −1 to 1, y up) and the inverse of the camera's view-projection matrix.
    pub fn through_screen(eye: Vec3, inverse_view_proj: Mat4, ndc: Vec2) -> Self {
        // Any depth inside the clip range lies on the same line from the eye; mid-range is safe.
        let point = inverse_view_proj.project_point3(Vec3::new(ndc.x, ndc.y, 0.5));
        Self::new(eye, point - eye)
    }

    /// The point `t` along the ray.
    pub fn at(&self, t: f32) -> Vec3 {
        self.origin + self.direction * t
    }

    /// The ray carried by `matrix` (an affine transform): its origin moved as a point, its
    /// direction turned and normalised again, as three's `Ray.applyMatrix4` does.
    pub fn transformed(&self, matrix: &Mat4) -> Self {
        let origin = matrix.transform_point3(self.origin);
        let tip = matrix.transform_point3(self.origin + self.direction);
        Self::new(origin, tip - origin)
    }

    /// How far along the ray it meets the axis-aligned box `min`..`max`: where it enters, or
    /// where it leaves when it starts inside. `None` when it misses or the box is behind it.
    ///
    /// The slab method, step for step as three's `Ray.intersectBox`, so a ray along a box's edge
    /// or parallel to a face picks what three.js picked.
    pub fn intersect_box(&self, min: Vec3, max: Vec3) -> Option<f32> {
        let inv = Vec3::ONE / self.direction;
        let slab = |inv: f32, origin: f32, min: f32, max: f32| {
            if inv >= 0.0 {
                ((min - origin) * inv, (max - origin) * inv)
            } else {
                ((max - origin) * inv, (min - origin) * inv)
            }
        };
        let (mut t_min, mut t_max) = slab(inv.x, self.origin.x, min.x, max.x);
        let (ty_min, ty_max) = slab(inv.y, self.origin.y, min.y, max.y);
        if t_min > ty_max || ty_min > t_max {
            return None;
        }
        if ty_min > t_min || t_min.is_nan() {
            t_min = ty_min;
        }
        if ty_max < t_max || t_max.is_nan() {
            t_max = ty_max;
        }
        let (tz_min, tz_max) = slab(inv.z, self.origin.z, min.z, max.z);
        if t_min > tz_max || tz_min > t_max {
            return None;
        }
        if tz_min > t_min || t_min.is_nan() {
            t_min = tz_min;
        }
        if tz_max < t_max || t_max.is_nan() {
            t_max = tz_max;
        }
        if t_max < 0.0 {
            return None;
        }
        Some(if t_min >= 0.0 { t_min } else { t_max })
    }

    /// How far along the ray it crosses the plane through `point` facing `normal`, if it does
    /// ahead of its origin. A ray lying in the plane counts as crossing at its origin.
    pub fn intersect_plane(&self, normal: Vec3, point: Vec3) -> Option<f32> {
        let facing = normal.dot(self.direction);
        let offset = normal.dot(point - self.origin);
        if facing.abs() < f32::EPSILON {
            return (offset.abs() < f32::EPSILON).then_some(0.0);
        }
        let t = offset / facing;
        (t >= 0.0).then_some(t)
    }

    /// How far along the ray it meets the triangle `a`, `b`, `c` from either side, if it does
    /// ahead of its origin (Möller and Trumbore's test; the additions plan, checkpoint 3). A ray
    /// along the triangle's plane misses it.
    pub fn intersect_triangle(&self, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
        let (ab, ac) = (b - a, c - a);
        let p = self.direction.cross(ac);
        let det = ab.dot(p);
        if det.abs() < 1e-9 {
            return None;
        }
        let inverse = 1.0 / det;
        let to_origin = self.origin - a;
        let u = to_origin.dot(p) * inverse;
        if !(0.0..=1.0).contains(&u) {
            return None;
        }
        let q = to_origin.cross(ab);
        let v = self.direction.dot(q) * inverse;
        if v < 0.0 || u + v > 1.0 {
            return None;
        }
        let t = ac.dot(q) * inverse;
        (t >= 0.0).then_some(t)
    }

    /// How far along the ray it meets the sphere at `centre` of `radius`: where it enters, or
    /// where it leaves when it starts inside. `None` when it misses or the sphere is behind it.
    pub fn intersect_sphere(&self, centre: Vec3, radius: f32) -> Option<f32> {
        let to_centre = centre - self.origin;
        let along = to_centre.dot(self.direction);
        let off_square = to_centre.length_squared() - along * along;
        let reach_square = radius * radius - off_square;
        if reach_square < 0.0 {
            return None;
        }
        let reach = reach_square.sqrt();
        let (enter, leave) = (along - reach, along + reach);
        if leave < 0.0 {
            None
        } else if enter >= 0.0 {
            Some(enter)
        } else {
            Some(leave)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meets_a_triangle_from_either_side_inside_its_edges() {
        let (a, b, c) = (
            Vec3::new(-1.0, 0.0, -1.0),
            Vec3::new(1.0, 0.0, -1.0),
            Vec3::new(0.0, 0.0, 1.0),
        );
        let down = Ray::new(Vec3::new(0.0, 3.0, 0.0), Vec3::NEG_Y);
        assert_eq!(down.intersect_triangle(a, b, c), Some(3.0));
        let up = Ray::new(Vec3::new(0.0, -2.0, 0.0), Vec3::Y);
        assert_eq!(up.intersect_triangle(a, b, c), Some(2.0));
        let outside = Ray::new(Vec3::new(0.9, 3.0, 0.9), Vec3::NEG_Y);
        assert_eq!(outside.intersect_triangle(a, b, c), None);
        let away = Ray::new(Vec3::new(0.0, 3.0, 0.0), Vec3::Y);
        assert_eq!(away.intersect_triangle(a, b, c), None);
        let along = Ray::new(Vec3::new(-5.0, 0.0, 0.0), Vec3::X);
        assert_eq!(along.intersect_triangle(a, b, c), None);
    }

    #[test]
    fn meets_a_sphere_where_it_enters_or_leaves_from_inside() {
        let ray = Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::NEG_Z);
        assert_eq!(ray.intersect_sphere(Vec3::ZERO, 1.0), Some(4.0));
        let inside = Ray::new(Vec3::ZERO, Vec3::X);
        assert_eq!(inside.intersect_sphere(Vec3::ZERO, 2.0), Some(2.0));
        assert_eq!(ray.intersect_sphere(Vec3::new(3.0, 0.0, 0.0), 1.0), None);
        let behind = Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::Z);
        assert_eq!(behind.intersect_sphere(Vec3::ZERO, 1.0), None);
    }

    const UNIT_MIN: Vec3 = Vec3::splat(-0.5);
    const UNIT_MAX: Vec3 = Vec3::splat(0.5);

    #[test]
    fn meets_a_box_where_it_enters() {
        let ray = Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::NEG_Z);
        assert_eq!(ray.intersect_box(UNIT_MIN, UNIT_MAX), Some(4.5));
        assert_eq!(ray.at(4.5), Vec3::new(0.0, 0.0, 0.5));
    }

    #[test]
    fn from_inside_it_meets_the_box_where_it_leaves() {
        let ray = Ray::new(Vec3::ZERO, Vec3::X);
        assert_eq!(ray.intersect_box(UNIT_MIN, UNIT_MAX), Some(0.5));
    }

    #[test]
    fn misses_a_box_beside_or_behind_it() {
        let beside = Ray::new(Vec3::new(2.0, 0.0, 5.0), Vec3::NEG_Z);
        assert_eq!(beside.intersect_box(UNIT_MIN, UNIT_MAX), None);
        let behind = Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::Z);
        assert_eq!(behind.intersect_box(UNIT_MIN, UNIT_MAX), None);
    }

    #[test]
    fn a_ray_along_an_axis_with_negative_zero_still_hits() {
        // Directions with −0 components divide to −∞, as in JavaScript; the slabs still work.
        let ray = Ray {
            origin: Vec3::new(0.2, 0.1, 3.0),
            direction: Vec3::new(-0.0, -0.0, -1.0),
        };
        assert_eq!(ray.intersect_box(UNIT_MIN, UNIT_MAX), Some(2.5));
    }

    #[test]
    fn a_transformed_ray_is_the_same_line_in_the_new_frame() {
        let ray = Ray::new(Vec3::new(1.0, 2.0, 3.0), Vec3::new(0.0, -1.0, -1.0));
        let matrix = Mat4::from_scale_rotation_translation(
            Vec3::splat(2.0),
            glam::Quat::from_rotation_y(0.7),
            Vec3::new(-1.0, 0.5, 4.0),
        );
        let moved = ray.transformed(&matrix);
        let point = matrix.transform_point3(ray.at(1.3));
        // The moved point lies on the moved ray.
        let along = (point - moved.origin).dot(moved.direction);
        assert!((moved.at(along) - point).length() < 1e-4);
        assert!((moved.direction.length() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn crosses_a_plane_ahead_only() {
        let ray = Ray::new(Vec3::new(0.0, 3.0, 0.0), Vec3::NEG_Y);
        assert_eq!(
            ray.intersect_plane(Vec3::Y, Vec3::new(5.0, 1.0, 5.0)),
            Some(2.0)
        );
        let away = Ray::new(Vec3::new(0.0, 3.0, 0.0), Vec3::Y);
        assert_eq!(away.intersect_plane(Vec3::Y, Vec3::ZERO), None);
    }

    #[test]
    fn a_screen_ray_through_the_middle_points_at_what_the_camera_looks_at() {
        let eye = Vec3::new(4.2, 3.0, 6.0);
        let view = glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y);
        let projection =
            glam::camera::rh::proj::directx::perspective(45f32.to_radians(), 1.5, 0.1, 2000.0);
        let ray = Ray::through_screen(eye, (projection * view).inverse(), Vec2::ZERO);
        assert!((ray.direction - (-eye).normalize()).length() < 1e-5);
        assert_eq!(ray.origin, eye);
    }
}
