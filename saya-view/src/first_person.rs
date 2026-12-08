//! A first-person camera (the additions plan, checkpoint 3; the walk's walker, moved here): a
//! person standing somewhere, looking where they turn, walking along the ground whatever they look
//! at. What's under their feet, and how far they may go, is the project's: it sets their place
//! ([`FirstPersonCamera::set_position`]) after each step.
//!
//! `yaw` turns them about the upright (0 faces −Z; positive turns left, counter-clockwise seen
//! from above); `pitch` tips their look up (positive) or down, short of straight up or down.

use glam::{Vec2, Vec3};

use crate::camera::Camera;

/// The steepest a person looks up or down: short of straight, so the view never flips.
const MOST_PITCH: f32 = 85.0 * std::f32::consts::PI / 180.0;

/// What the person is like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FirstPersonSettings {
    /// How high their eye is above where they stand.
    pub eye_height: f32,
    /// Vertical field of view, in degrees.
    pub field_of_view_deg: f32,
    /// The clip planes.
    pub near: f32,
    pub far: f32,
}

impl Default for FirstPersonSettings {
    fn default() -> Self {
        Self {
            eye_height: 1.6,
            field_of_view_deg: 60.0,
            near: 0.05,
            far: 500.0,
        }
    }
}

/// A person, where they stand and where they look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FirstPersonCamera {
    position: Vec3,
    yaw: f32,
    pitch: f32,
    pub settings: FirstPersonSettings,
}

impl FirstPersonCamera {
    /// A person standing at `position`, turned `yaw` and looking `pitch` up (radians).
    pub fn new(position: Vec3, yaw: f32, pitch: f32, settings: FirstPersonSettings) -> Self {
        let mut camera = Self {
            position: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            settings,
        };
        camera.set_position(position);
        camera.turn(yaw, pitch);
        camera
    }

    /// Where they stand.
    pub fn position(&self) -> Vec3 {
        self.position
    }

    /// Puts them at `position` (one that isn't finite is ignored).
    pub fn set_position(&mut self, position: Vec3) {
        if position.is_finite() {
            self.position = position;
        }
    }

    /// Their turn about the upright, radians, from 0 to a full turn.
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

    /// Ahead of them and to their right along the ground, unit length.
    pub fn ground_axes(&self) -> (Vec3, Vec3) {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        (
            Vec3::new(-sin_yaw, 0.0, -cos_yaw),
            Vec3::new(cos_yaw, 0.0, -sin_yaw),
        )
    }

    /// Turns `yaw` more to the left and tips `pitch` more up (radians).
    pub fn turn(&mut self, yaw: f32, pitch: f32) {
        if yaw.is_finite() {
            self.yaw = (self.yaw + yaw).rem_euclid(std::f32::consts::TAU);
        }
        if pitch.is_finite() {
            self.pitch = (self.pitch + pitch).clamp(-MOST_PITCH, MOST_PITCH);
        }
    }

    /// Walks `distance` along `way` (x to their right, y ahead; at most unit length), along the
    /// ground whatever their pitch: their height stays.
    pub fn walk(&mut self, way: Vec2, distance: f32) {
        if !(distance.is_finite() && way.is_finite()) {
            return;
        }
        let way = way.clamp_length_max(1.0);
        let (ahead, right) = self.ground_axes();
        self.position += (ahead * way.y + right * way.x) * distance;
    }

    /// The camera at their eye.
    pub fn camera(&self) -> Camera {
        Camera::perspective(
            self.eye(),
            self.forward(),
            self.settings.field_of_view_deg,
            self.settings.near,
            self.settings.far,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-5
    }

    fn person() -> FirstPersonCamera {
        FirstPersonCamera::new(Vec3::ZERO, 0.0, 0.0, FirstPersonSettings::default())
    }

    #[test]
    fn stands_with_its_eye_above_and_faces_minus_z() {
        let person = FirstPersonCamera::new(
            Vec3::new(1.0, 2.0, 6.0),
            0.0,
            0.0,
            FirstPersonSettings::default(),
        );
        assert!(close(person.eye(), Vec3::new(1.0, 3.6, 6.0)));
        assert!(close(person.forward(), Vec3::NEG_Z));
        assert!(close(person.camera().eye, person.eye()));
    }

    #[test]
    fn walks_ahead_and_to_its_right_along_the_ground_whatever_it_looks_at() {
        let mut walker = person();
        walker.turn(0.0, -0.5);
        walker.walk(Vec2::new(0.0, 1.0), 2.0);
        assert!(close(walker.position(), Vec3::new(0.0, 0.0, -2.0)));
        walker.walk(Vec2::new(1.0, 0.0), 1.0);
        assert!(close(walker.position(), Vec3::new(1.0, 0.0, -2.0)));
        walker.turn(std::f32::consts::FRAC_PI_2, 0.0);
        walker.walk(Vec2::new(0.0, 1.0), 1.0);
        assert!(close(walker.position(), Vec3::new(0.0, 0.0, -2.0)));
        let mut diagonal = person();
        diagonal.walk(Vec2::new(1.0, 1.0), 1.0);
        assert!((diagonal.position().length() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn stops_short_of_looking_straight_up_and_ignores_what_isnt_finite() {
        let mut walker = person();
        walker.turn(0.0, 10.0);
        assert!(walker.pitch() < std::f32::consts::FRAC_PI_2);
        walker.turn(f32::NAN, f32::INFINITY);
        walker.walk(Vec2::new(f32::NAN, 0.0), 1.0);
        walker.set_position(Vec3::splat(f32::NAN));
        assert!(walker.eye().is_finite());
        walker.turn(-1.0, 0.0);
        assert!((0.0..std::f32::consts::TAU).contains(&walker.yaw()));
    }
}
