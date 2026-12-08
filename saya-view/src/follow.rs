//! A follow camera (the additions plan, checkpoint 3): behind and above something that moves (a
//! character, a car), easing after it so a step or a jolt doesn't jerk the view, and turned round
//! it by the person (the mouse, a stick). What it follows is the project's to say each frame
//! ([`FollowCamera::update`]).
//!
//! `yaw` is which way the camera looks, as a first-person camera's is (0 faces −Z, positive turns
//! left); `pitch` is how far it looks down at what it follows (negative), short of straight down.

use glam::Vec3;

use crate::camera::Camera;

/// How the camera follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FollowSettings {
    /// How far behind what it follows the camera stands, along its look.
    pub distance: f32,
    /// How high above what it follows (its feet) the camera looks at: a character's chest.
    pub look_height: f32,
    /// How long the camera takes to come about two thirds of the way to where it should be, in
    /// seconds: 0 keeps up at once.
    pub lag: f32,
    /// How far down it may look (radians, negative) and how far up.
    pub lowest_pitch: f32,
    pub highest_pitch: f32,
    /// Vertical field of view, in degrees, and the clip planes.
    pub field_of_view_deg: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for FollowSettings {
    fn default() -> Self {
        Self {
            distance: 5.0,
            look_height: 1.2,
            lag: 0.15,
            lowest_pitch: -1.3,
            highest_pitch: 0.4,
            field_of_view_deg: 60.0,
            near: 0.05,
            far: 500.0,
        }
    }
}

/// A camera following something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FollowCamera {
    /// Where it follows to, eased: what it looks at, less `look_height`.
    followed: Vec3,
    yaw: f32,
    pitch: f32,
    pub settings: FollowSettings,
}

impl FollowCamera {
    /// A camera following `target`, looking `yaw` round and `pitch` down at it (radians), already
    /// where it should be.
    pub fn new(target: Vec3, yaw: f32, pitch: f32, settings: FollowSettings) -> Self {
        let mut camera = Self {
            followed: if target.is_finite() {
                target
            } else {
                Vec3::ZERO
            },
            yaw: 0.0,
            pitch: 0.0,
            settings,
        };
        camera.turn(yaw, pitch);
        camera
    }

    /// Eases after `target`, `dt` seconds on: frame-rate alike, the same at 30 frames a second as
    /// at 120.
    pub fn update(&mut self, target: Vec3, dt: f32) {
        if !target.is_finite() {
            return;
        }
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        let share = if self.settings.lag <= 0.0 {
            1.0
        } else {
            1.0 - (-dt / self.settings.lag).exp()
        };
        self.followed += (target - self.followed) * share;
    }

    /// Comes to `target` at once (a new level, a respawn).
    pub fn snap(&mut self, target: Vec3) {
        if target.is_finite() {
            self.followed = target;
        }
    }

    /// Turns round what it follows: `yaw` more to the left, `pitch` more up (radians).
    pub fn turn(&mut self, yaw: f32, pitch: f32) {
        if yaw.is_finite() {
            self.yaw = (self.yaw + yaw).rem_euclid(std::f32::consts::TAU);
        }
        if pitch.is_finite() {
            self.pitch =
                (self.pitch + pitch).clamp(self.settings.lowest_pitch, self.settings.highest_pitch);
        }
    }

    /// Which way the camera looks round what it follows, radians.
    pub fn yaw(&self) -> f32 {
        self.yaw
    }

    pub fn pitch(&self) -> f32 {
        self.pitch
    }

    /// What it looks at: the followed point, raised by `look_height`.
    pub fn look_at(&self) -> Vec3 {
        self.followed + Vec3::Y * self.settings.look_height
    }

    /// Which way it looks, unit length.
    pub fn forward(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        Vec3::new(-sin_yaw * cos_pitch, sin_pitch, -cos_yaw * cos_pitch)
    }

    /// Where the camera stands: `distance` back along its look from what it looks at.
    pub fn eye(&self) -> Vec3 {
        self.look_at() - self.forward() * self.settings.distance
    }

    /// The camera.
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

    #[test]
    fn stands_behind_and_above_what_it_follows_looking_at_it() {
        let camera = FollowCamera::new(Vec3::ZERO, 0.0, -0.4, FollowSettings::default());
        let eye = camera.eye();
        assert!(
            eye.z > 0.0 && eye.y > camera.look_at().y,
            "behind (+Z) and above: {eye}"
        );
        assert!(((camera.look_at() - eye).length() - 5.0).abs() < 1e-5);
        let seen = camera
            .camera()
            .to_screen(camera.look_at(), glam::Vec2::new(800.0, 600.0));
        assert!((seen - glam::Vec2::new(400.0, 300.0)).length() < 1e-2);
    }

    #[test]
    fn eases_after_what_it_follows_alike_at_any_frame_rate() {
        let settings = FollowSettings::default();
        let mut slow = FollowCamera::new(Vec3::ZERO, 0.0, -0.4, settings);
        let mut fast = slow;
        let target = Vec3::new(2.0, 0.0, 0.0);
        for _ in 0..30 {
            slow.update(target, 1.0 / 30.0);
        }
        for _ in 0..120 {
            fast.update(target, 1.0 / 120.0);
        }
        assert!((slow.look_at() - fast.look_at()).length() < 1e-4);
        // After its lag it has come about two thirds of the way.
        let mut once = FollowCamera::new(Vec3::ZERO, 0.0, -0.4, settings);
        once.update(target, settings.lag);
        assert!((once.look_at().x - 2.0 * (1.0 - (-1.0f32).exp())).abs() < 1e-5);
        once.snap(target);
        assert_eq!(once.look_at().x, 2.0);
    }

    #[test]
    fn turns_round_within_its_pitches() {
        let mut camera = FollowCamera::new(Vec3::ZERO, 0.0, 0.0, FollowSettings::default());
        camera.turn(std::f32::consts::FRAC_PI_2, -5.0);
        assert_eq!(camera.pitch(), camera.settings.lowest_pitch);
        // Turned a quarter left, it looks along −X from +X.
        assert!(camera.eye().x > 0.0);
        camera.turn(f32::NAN, f32::NAN);
        camera.update(Vec3::splat(f32::INFINITY), 0.1);
        assert!(camera.eye().is_finite());
    }
}
