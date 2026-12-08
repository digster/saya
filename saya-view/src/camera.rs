//! A camera as a pass takes it (the additions plan, checkpoint 3): where it stands, which way it
//! looks, and how it projects, whoever steers it. The orbit camera ([`crate::OrbitCamera`]), the
//! first-person one ([`crate::FirstPersonCamera`]) and the follow one ([`crate::FollowCamera`]) each
//! give one, so a renderer draws through [`Camera`] alone and a project changes how it's steered
//! without touching its passes.
//!
//! World space is right-handed with Y up; clip space is WebGPU's and Metal's (depth 0 near, 1
//! far, Y up); screen positions are CSS pixels (points) from the drawing's top left, y down.

use glam::{Mat4, Vec2, Vec3};

use crate::frustum::Frustum;
use crate::ray::Ray;

/// How a camera projects the world onto the drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Projection {
    /// Things further off look smaller: a vertical field of view, in degrees.
    Perspective { field_of_view_deg: f32 },
    /// Everything at its own size: how many world units the drawing's height spans (a view from
    /// above, a map, a level's plan).
    Orthographic { height: f32 },
}

/// Where a camera stands, which way it looks, and how it projects.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: Vec3,
    /// Which way it looks: unit length.
    pub forward: Vec3,
    /// Which way is up on the drawing, roughly: unit length, not along `forward`.
    pub up: Vec3,
    pub projection: Projection,
    /// The clip planes, in world units along `forward`.
    pub near: f32,
    pub far: f32,
}

impl Camera {
    /// A camera at `eye` looking along `forward` with a perspective of `field_of_view_deg`
    /// (vertical) and clip planes `near` and `far`; Y is up.
    pub fn perspective(
        eye: Vec3,
        forward: Vec3,
        field_of_view_deg: f32,
        near: f32,
        far: f32,
    ) -> Self {
        Self::new(
            eye,
            forward,
            Projection::Perspective { field_of_view_deg },
            near,
            far,
        )
    }

    /// A camera at `eye` looking along `forward`, the drawing spanning `height` world units, with
    /// clip planes `near` and `far`.
    pub fn orthographic(eye: Vec3, forward: Vec3, height: f32, near: f32, far: f32) -> Self {
        Self::new(eye, forward, Projection::Orthographic { height }, near, far)
    }

    /// A camera at `eye` looking along `forward` (made unit length; −Z if it has none), Y up,
    /// unless it looks straight up or down, when −Z is up on the drawing.
    pub fn new(eye: Vec3, forward: Vec3, projection: Projection, near: f32, far: f32) -> Self {
        let forward = forward.try_normalize().unwrap_or(Vec3::NEG_Z);
        let up = if forward.cross(Vec3::Y).length_squared() < 1e-8 {
            Vec3::NEG_Z
        } else {
            Vec3::Y
        };
        Self {
            eye,
            forward,
            up,
            projection,
            near,
            far,
        }
    }

    /// A camera at `eye` looking at `target`.
    pub fn looking_at(
        eye: Vec3,
        target: Vec3,
        projection: Projection,
        near: f32,
        far: f32,
    ) -> Self {
        Self::new(eye, target - eye, projection, near, far)
    }

    /// World to view space.
    pub fn view(&self) -> Mat4 {
        glam::camera::rh::view::look_to_mat4(self.eye, self.forward, self.up)
    }

    /// View to clip space for a drawing `aspect` (width over height) wide.
    pub fn projection(&self, aspect: f32) -> Mat4 {
        let aspect = if aspect.is_finite() {
            aspect.max(1e-3)
        } else {
            1.0
        };
        match self.projection {
            Projection::Perspective { field_of_view_deg } => {
                glam::camera::rh::proj::directx::perspective(
                    field_of_view_deg.to_radians(),
                    aspect,
                    self.near,
                    self.far,
                )
            }
            Projection::Orthographic { height } => {
                let half_height = height.abs().max(1e-6) / 2.0;
                let half_width = half_height * aspect;
                glam::camera::rh::proj::directx::orthographic(
                    -half_width,
                    half_width,
                    -half_height,
                    half_height,
                    self.near,
                    self.far,
                )
            }
        }
    }

    /// World to clip space for a drawing `aspect` wide.
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.projection(aspect) * self.view()
    }

    /// The ray through `point` (points from the top left) of a drawing `size` points big: from the
    /// eye for a perspective, from the near plane along `forward` for an orthographic camera.
    pub fn ray(&self, point: Vec2, size: Vec2) -> Ray {
        let ndc = Vec2::new(
            point.x / size.x.max(1.0) * 2.0 - 1.0,
            1.0 - point.y / size.y.max(1.0) * 2.0,
        );
        let inverse = self.view_proj(size.x.max(1.0) / size.y.max(1.0)).inverse();
        let near = inverse.project_point3(ndc.extend(0.0));
        let far = inverse.project_point3(ndc.extend(1.0));
        Ray::new(near, far - near)
    }

    /// Where world point `point` lands on a drawing `size` points big, from the top left.
    pub fn to_screen(&self, point: Vec3, size: Vec2) -> Vec2 {
        let ndc = self
            .view_proj(size.x.max(1.0) / size.y.max(1.0))
            .project_point3(point);
        Vec2::new((ndc.x + 1.0) / 2.0 * size.x, (1.0 - ndc.y) / 2.0 * size.y)
    }

    /// Whether `point` is in front of the camera (past its eye along `forward`).
    pub fn ahead(&self, point: Vec3) -> bool {
        (point - self.eye).dot(self.forward) > 0.0
    }

    /// What the camera sees, for a drawing `aspect` wide: to cull what's outside it.
    pub fn frustum(&self, aspect: f32) -> Frustum {
        Frustum::from_view_proj(self.view_proj(aspect))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Vec2 = Vec2::new(800.0, 600.0);

    fn close(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 1e-2
    }

    #[test]
    fn what_it_looks_at_lands_in_the_middle() {
        let camera = Camera::perspective(Vec3::new(0.0, 1.0, 5.0), Vec3::NEG_Z, 60.0, 0.1, 100.0);
        assert!(close(
            camera.to_screen(Vec3::new(0.0, 1.0, 0.0), SIZE),
            SIZE / 2.0
        ));
        // Right of it lands right; above lands above (smaller y).
        let right = camera.to_screen(Vec3::new(1.0, 1.0, 0.0), SIZE);
        let above = camera.to_screen(Vec3::new(0.0, 2.0, 0.0), SIZE);
        assert!(right.x > 400.0 && above.y < 300.0);
        assert!(camera.ahead(Vec3::ZERO) && !camera.ahead(Vec3::new(0.0, 0.0, 9.0)));
    }

    #[test]
    fn an_orthographic_camera_draws_everything_at_its_own_size() {
        let above = Camera::orthographic(Vec3::new(0.0, 20.0, 0.0), Vec3::NEG_Y, 10.0, 0.1, 50.0);
        // Looking straight down, −Z is up on the drawing.
        assert_eq!(above.up, Vec3::NEG_Z);
        // The drawing spans 10 units high: a point 2.5 units toward −Z lands a quarter of the
        // height above the middle, at any distance below.
        for y in [0.0, -10.0] {
            let at = above.to_screen(Vec3::new(0.0, y, -2.5), SIZE);
            assert!(close(at, Vec2::new(400.0, 150.0)), "{at}");
        }
    }

    #[test]
    fn a_ray_through_the_screen_hits_what_lands_there() {
        for camera in [
            Camera::perspective(
                Vec3::new(3.0, 2.0, 6.0),
                Vec3::new(-0.4, -0.2, -1.0),
                50.0,
                0.1,
                100.0,
            ),
            Camera::orthographic(Vec3::new(0.0, 20.0, 0.5), Vec3::NEG_Y, 12.0, 0.1, 50.0),
        ] {
            let point = Vec3::new(0.7, 0.0, -0.3);
            let ray = camera.ray(camera.to_screen(point, SIZE), SIZE);
            let t = ray.intersect_plane(Vec3::Y, Vec3::ZERO).expect("the floor");
            assert!((ray.at(t) - point).length() < 1e-3, "{camera:?}");
        }
    }

    #[test]
    fn a_camera_with_no_direction_looks_down_minus_z() {
        let camera = Camera::perspective(Vec3::ZERO, Vec3::ZERO, 60.0, 0.1, 10.0);
        assert_eq!(camera.forward, Vec3::NEG_Z);
        assert!(camera.view_proj(f32::NAN).is_finite());
    }
}
