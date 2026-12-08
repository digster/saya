//! The walk's camera (the additions plan, checkpoint 2): a person standing on the floor, looking
//! where they turn. Its own until checkpoint 3 gives saya-view cameras of this kind.
//!
//! World space is saya's: right-handed, Y up. The walker stands at `position` (on the floor, y 0)
//! with their eye `eye_height` above it; `yaw` turns them about the upright (0 faces −Z, and a
//! positive yaw turns left, counter-clockwise seen from above), `pitch` tips their look up
//! (positive) or down, short of straight up or down.

use glam::{Mat4, Vec2, Vec3};

/// The steepest the walker looks up or down: short of straight, so the view never flips.
const MOST_PITCH: f32 = 85.0 * std::f32::consts::PI / 180.0;

/// What the walker is like, from the walk's look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkerSettings {
    /// How high the eye is above the floor.
    pub eye_height: f32,
    /// Vertical field of view, in degrees.
    pub field_of_view_deg: f32,
    /// The clip planes.
    pub near: f32,
    pub far: f32,
    /// How far from the middle of the floor the walker may go, along x and along z.
    pub bounds: f32,
}

/// A person on the floor, and where they look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walker {
    /// Where they stand, on the floor.
    position: Vec3,
    /// Their turn about the upright, radians: 0 faces −Z, positive turns left.
    yaw: f32,
    /// Their look up (positive) or down, radians.
    pitch: f32,
    settings: WalkerSettings,
}

impl Walker {
    /// A walker standing at (`x`, `z`), turned `yaw` and looking `pitch` up (radians).
    pub fn new(at: [f32; 2], yaw: f32, pitch: f32, settings: WalkerSettings) -> Self {
        let mut walker = Self {
            position: Vec3::new(at[0], 0.0, at[1]),
            yaw: 0.0,
            pitch: 0.0,
            settings,
        };
        walker.clamp_position();
        walker.turn(yaw, pitch);
        walker
    }

    /// Where they stand, on the floor.
    pub fn position(&self) -> Vec3 {
        self.position
    }

    /// Their turn about the upright, radians.
    pub fn yaw(&self) -> f32 {
        self.yaw
    }

    /// Their look up or down, radians.
    pub fn pitch(&self) -> f32 {
        self.pitch
    }

    /// Their eye.
    pub fn eye(&self) -> Vec3 {
        self.position + Vec3::Y * self.settings.eye_height
    }

    /// Which way they look, unit length.
    pub fn forward(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        Vec3::new(-sin_yaw * cos_pitch, sin_pitch, -cos_yaw * cos_pitch)
    }

    /// Ahead and to their right along the floor, unit length: what walking moves along.
    fn ground_axes(&self) -> (Vec3, Vec3) {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        (
            Vec3::new(-sin_yaw, 0.0, -cos_yaw),
            Vec3::new(cos_yaw, 0.0, -sin_yaw),
        )
    }

    /// Turns `yaw` more to the left and tips `pitch` more up (radians); the pitch stays short of
    /// straight up or down, and the yaw within one turn.
    pub fn turn(&mut self, yaw: f32, pitch: f32) {
        if yaw.is_finite() {
            self.yaw = (self.yaw + yaw).rem_euclid(std::f32::consts::TAU);
        }
        if pitch.is_finite() {
            self.pitch = (self.pitch + pitch).clamp(-MOST_PITCH, MOST_PITCH);
        }
    }

    /// Walks `distance` along `way` (x to their right, y ahead; at most unit length), along the
    /// floor whatever their pitch, and no further than the floor's bounds.
    pub fn walk(&mut self, way: Vec2, distance: f32) {
        if !(distance.is_finite() && way.is_finite()) {
            return;
        }
        let way = way.clamp_length_max(1.0);
        let (ahead, right) = self.ground_axes();
        self.position += (ahead * way.y + right * way.x) * distance;
        self.clamp_position();
    }

    fn clamp_position(&mut self) {
        let bounds = self.settings.bounds;
        self.position.x = self.position.x.clamp(-bounds, bounds);
        self.position.z = self.position.z.clamp(-bounds, bounds);
        self.position.y = 0.0;
    }

    /// World to view space.
    pub fn view(&self) -> Mat4 {
        glam::camera::rh::view::look_to_mat4(self.eye(), self.forward(), Vec3::Y)
    }

    /// View to clip space for a drawing `aspect` (width over height) wide: WebGPU's and Metal's
    /// clip space, depth 0 near and 1 far, as saya-view's orbit camera gives it.
    pub fn projection(&self, aspect: f32) -> Mat4 {
        glam::camera::rh::proj::directx::perspective(
            self.settings.field_of_view_deg.to_radians(),
            aspect.max(1e-3),
            self.settings.near,
            self.settings.far,
        )
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.projection(aspect) * self.view()
    }

    /// Where world point `point` falls on a drawing `size` pixels big, from its top left.
    pub fn to_screen(&self, point: Vec3, size: Vec2) -> Vec2 {
        let clip = self
            .view_proj(size.x / size.y.max(1.0))
            .project_point3(point);
        Vec2::new((clip.x + 1.0) * 0.5 * size.x, (1.0 - clip.y) * 0.5 * size.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTINGS: WalkerSettings = WalkerSettings {
        eye_height: 1.6,
        field_of_view_deg: 60.0,
        near: 0.05,
        far: 400.0,
        bounds: 10.0,
    };

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-5
    }

    #[test]
    fn stands_on_the_floor_with_its_eye_above() {
        let walker = Walker::new([1.0, 6.0], 0.0, 0.0, SETTINGS);
        assert!(close(walker.position(), Vec3::new(1.0, 0.0, 6.0)));
        assert!(close(walker.eye(), Vec3::new(1.0, 1.6, 6.0)));
        assert!(close(walker.forward(), Vec3::NEG_Z));
    }

    #[test]
    fn walks_ahead_and_to_its_right_along_the_floor_whatever_it_looks_at() {
        let mut walker = Walker::new([0.0, 0.0], 0.0, -0.5, SETTINGS);
        walker.walk(Vec2::new(0.0, 1.0), 2.0);
        assert!(close(walker.position(), Vec3::new(0.0, 0.0, -2.0)));
        walker.walk(Vec2::new(1.0, 0.0), 1.0);
        assert!(close(walker.position(), Vec3::new(1.0, 0.0, -2.0)));
        // Turned a quarter left, ahead is −X.
        walker.turn(std::f32::consts::FRAC_PI_2, 0.0);
        walker.walk(Vec2::new(0.0, 1.0), 1.0);
        assert!(close(walker.position(), Vec3::new(0.0, 0.0, -2.0)));
        // A diagonal is no faster than straight ahead.
        let mut diagonal = Walker::new([0.0, 0.0], 0.0, 0.0, SETTINGS);
        diagonal.walk(Vec2::new(1.0, 1.0), 1.0);
        assert!((diagonal.position().length() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn stays_inside_the_floor_and_short_of_looking_straight_up() {
        let mut walker = Walker::new([0.0, 0.0], 0.0, 0.0, SETTINGS);
        walker.walk(Vec2::new(0.0, 1.0), 100.0);
        assert_eq!(walker.position().z, -SETTINGS.bounds);
        walker.turn(0.0, 10.0);
        assert!(walker.pitch() < std::f32::consts::FRAC_PI_2);
        assert!(walker.forward().y < 1.0);
        walker.turn(f32::NAN, f32::INFINITY);
        walker.walk(Vec2::new(f32::NAN, 0.0), 1.0);
        assert!(walker.eye().is_finite());
    }

    #[test]
    fn what_it_looks_at_falls_in_the_middle_of_the_drawing() {
        let walker = Walker::new([0.0, 6.0], 0.0, 0.0, SETTINGS);
        let ahead = walker.eye() + walker.forward() * 4.0;
        let at = walker.to_screen(ahead, Vec2::new(800.0, 600.0));
        assert!((at - Vec2::new(400.0, 300.0)).length() < 1e-2, "{at}");
        // Something to its right falls right of the middle.
        let right = walker.to_screen(Vec3::new(1.0, 1.6, 2.0), Vec2::new(800.0, 600.0));
        assert!(right.x > 400.0);
    }
}
