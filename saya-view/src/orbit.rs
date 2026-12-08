//! The orbit camera: round a target, at a distance kept between two limits, gliding on after a
//! drag. A port of what three.js's `OrbitControls` does for the lab (no panning, Y up), so the
//! camera feels as it does today:
//!
//! - a drag of one viewport height turns the camera a full circle at a rotate speed of 1, across
//!   and up alike ("yes, height", as three's source says);
//! - a wheel notch or a pinch moves it by a factor of 0.95 per 100 pixels of wheel at a zoom
//!   speed of 1, at once;
//! - with damping on, each step applies `damping` of the rotation still to come, and the rest
//!   glides on. three steps once per frame and once per pointer move; so does this, and its frame
//!   steps are measured in sixtieths of a second, so the glide is the same at 60 Hz and doesn't
//!   halve on a 120 Hz screen.
//!
//! [`OrbitCamera`] holds the pose and what's still to come; [`OrbitDrive`] turns pointers on
//! empty space into rotation and zoom, as `OrbitControls`' own listeners do.

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec2, Vec3};

use crate::press::PointerKind;
use crate::ray::Ray;

/// three.js keeps the polar angle this far off the poles, so the view never flips.
const POLE_EPSILON: f32 = 1e-6;
/// Frame steps are measured against this rate: three's damping is per frame at 60 Hz.
const STEPS_PER_SEC: f32 = 60.0;
/// The most steps one frame may take: a long stall (a hidden tab) shouldn't fling the camera.
const MOST_STEPS: f32 = 6.0;

/// How the camera feels, from the content's `view.camera`, and its clip planes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitSettings {
    /// Vertical field of view, in degrees.
    pub field_of_view_deg: f32,
    /// The share of the rotation still to come applied each step: 0.01 glides on, 1 stops dead.
    pub damping: f32,
    pub rotate_speed: f32,
    pub zoom_speed: f32,
    /// How close and how far the camera may be from its target.
    pub min_distance: f32,
    pub max_distance: f32,
    /// Whether it glides on after a drag (off with reduced motion: it stops where it's let go).
    pub smooth: bool,
    /// The clip planes.
    pub near: f32,
    pub far: f32,
}

impl Default for OrbitSettings {
    /// three's defaults, with the lab's clip planes.
    fn default() -> Self {
        Self {
            field_of_view_deg: 45.0,
            damping: 0.05,
            rotate_speed: 1.0,
            zoom_speed: 1.0,
            min_distance: 0.0,
            max_distance: f32::INFINITY,
            smooth: true,
            near: 0.1,
            far: 2000.0,
        }
    }
}

/// What a wheel's delta counts in (`WheelEvent.deltaMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelMode {
    Pixel,
    Line,
    Page,
}

impl WheelMode {
    /// From `WheelEvent.deltaMode`: 0 pixels, 1 lines, 2 pages.
    pub fn from_dom(mode: u32) -> Self {
        match mode {
            1 => Self::Line,
            2 => Self::Page,
            _ => Self::Pixel,
        }
    }
}

/// Spherical coordinates as three.js has them: `theta` round Y from +Z toward +X, `phi` down
/// from +Y.
#[derive(Clone, Copy, Debug)]
struct Spherical {
    radius: f32,
    theta: f32,
    phi: f32,
}

impl Spherical {
    fn from_offset(offset: Vec3) -> Self {
        let radius = offset.length();
        if radius == 0.0 {
            return Self {
                radius,
                theta: 0.0,
                phi: 0.0,
            };
        }
        Self {
            radius,
            theta: offset.x.atan2(offset.z),
            phi: (offset.y / radius).clamp(-1.0, 1.0).acos(),
        }
    }

    fn offset(&self) -> Vec3 {
        let ring = self.phi.sin() * self.radius;
        Vec3::new(
            ring * self.theta.sin(),
            self.phi.cos() * self.radius,
            ring * self.theta.cos(),
        )
    }
}

/// A camera orbiting a target.
#[derive(Clone, Debug)]
pub struct OrbitCamera {
    pub settings: OrbitSettings,
    target: Vec3,
    eye: Vec3,
    /// Rotation still to come, radians.
    delta_theta: f32,
    delta_phi: f32,
    /// How far zooming out has asked to go past `max_distance` since the camera last zoomed in
    /// (or since [`OrbitCamera::reset_pull`]), in world units: the distance it held at its limit.
    /// Inspect mode reads it to fly home when the user keeps zooming out of a face.
    pulled_out: f32,
}

impl OrbitCamera {
    pub fn new(eye: Vec3, target: Vec3, settings: OrbitSettings) -> Self {
        Self {
            settings,
            target,
            eye,
            delta_theta: 0.0,
            delta_phi: 0.0,
            pulled_out: 0.0,
        }
    }

    pub fn eye(&self) -> Vec3 {
        self.eye
    }

    pub fn target(&self) -> Vec3 {
        self.target
    }

    /// How far the camera is from its target.
    pub fn distance(&self) -> f32 {
        (self.eye - self.target).length()
    }

    /// Puts the camera at `eye` looking at `target`, and stops any glide (a flight, a reset).
    pub fn place(&mut self, eye: Vec3, target: Vec3) {
        self.eye = eye;
        self.target = target;
        self.stop();
    }

    /// Turns the orbit about `target` from where the eye is now, keeping any glide (three's
    /// `controls.target = …`: inspect mode keeps the face's centre as the target while the user
    /// looks round it).
    pub fn set_target(&mut self, target: Vec3) {
        self.target = target;
    }

    /// Stops the glide: no rotation is still to come.
    pub fn stop(&mut self) {
        self.delta_theta = 0.0;
        self.delta_phi = 0.0;
    }

    /// Whether rotation is still to come (the camera is gliding).
    pub fn gliding(&self) -> bool {
        self.delta_theta.abs() > 1e-7 || self.delta_phi.abs() > 1e-7
    }

    /// How far zooming out has pulled past the far limit since the camera last zoomed in, in
    /// world units: each zoom out at the limit adds the distance the limit held back, and any
    /// zoom in starts it again from 0. Rotating leaves it as it is.
    pub fn pulled_out(&self) -> f32 {
        self.pulled_out
    }

    /// Forgets the pull past the far limit (a new limit, or the pull just acted on).
    pub fn reset_pull(&mut self) {
        self.pulled_out = 0.0;
    }

    /// A drag of (`dx`, `dy`) CSS pixels on a drawing `viewport_height` pixels tall: right turns
    /// the camera left round the target, down tips it up over the top.
    pub fn rotate(&mut self, dx: f32, dy: f32, viewport_height: f32) {
        let per_pixel = TAU * self.settings.rotate_speed / viewport_height.max(1.0);
        self.delta_theta -= dx * per_pixel;
        self.delta_phi -= dy * per_pixel;
        // three updates in its pointer handler too: one step per move.
        self.step(1.0, 1.0);
    }

    /// Moves the camera toward the target by `factor` of its distance (below 1 closer, above
    /// farther), within the limits, at once.
    pub fn dolly(&mut self, factor: f32) {
        self.step(1.0, factor);
    }

    /// A wheel's turn: `delta_y` in `mode`'s units, positive away (pulling back). A trackpad's
    /// pinch reaches a browser as a wheel with Ctrl held (`pinch`), which three makes ten times
    /// stronger.
    pub fn wheel(&mut self, delta_y: f32, mode: WheelMode, pinch: bool) {
        let mut delta = delta_y
            * match mode {
                WheelMode::Pixel => 1.0,
                WheelMode::Line => 16.0,
                WheelMode::Page => 100.0,
            };
        if pinch {
            delta *= 10.0;
        }
        if delta == 0.0 {
            return;
        }
        let scale = self.zoom_scale(delta);
        // Toward the screen (negative) comes closer.
        self.dolly(if delta < 0.0 { scale } else { 1.0 / scale });
    }

    /// Two fingers moved from `from_px` apart to `to_px` apart: spreading them comes closer.
    pub fn pinch(&mut self, from_px: f32, to_px: f32) {
        if from_px <= 0.0 || to_px <= 0.0 {
            return;
        }
        self.dolly(1.0 / (to_px / from_px).powf(self.settings.zoom_speed));
    }

    /// The frame's step, `dt_sec` after the last: the glide goes on. Returns whether the camera
    /// moved.
    pub fn update(&mut self, dt_sec: f32) -> bool {
        let steps = (dt_sec.max(0.0) * STEPS_PER_SEC).min(MOST_STEPS);
        self.step(steps, 1.0)
    }

    /// World to view space.
    pub fn view(&self) -> Mat4 {
        glam::camera::rh::view::look_at_mat4(self.eye, self.target, Vec3::Y)
    }

    /// View to clip space for a drawing `aspect` (width over height) wide. WebGPU's and Metal's
    /// clip space: depth 0 at the near plane, 1 at the far, Y up.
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

    /// The camera as a pass takes it ([`crate::Camera`]; the additions plan, checkpoint 3): its
    /// eye, looking at its target, with its field of view and clip planes.
    pub fn camera(&self) -> crate::Camera {
        crate::Camera::perspective(
            self.eye,
            self.target - self.eye,
            self.settings.field_of_view_deg,
            self.settings.near,
            self.settings.far,
        )
    }

    /// The ray from the eye through `point` (CSS pixels from the top-left) of a drawing `size`
    /// CSS pixels big.
    pub fn ray(&self, point: Vec2, size: Vec2) -> Ray {
        let ndc = Vec2::new(
            point.x / size.x.max(1.0) * 2.0 - 1.0,
            1.0 - point.y / size.y.max(1.0) * 2.0,
        );
        let aspect = size.x.max(1.0) / size.y.max(1.0);
        Ray::through_screen(self.eye, self.view_proj(aspect).inverse(), ndc)
    }

    /// Where `point` (world space) lands on a drawing `size` CSS pixels big, from the top-left.
    pub fn to_screen(&self, point: Vec3, size: Vec2) -> Vec2 {
        let aspect = size.x.max(1.0) / size.y.max(1.0);
        let ndc = self.view_proj(aspect).project_point3(point);
        Vec2::new((ndc.x + 1.0) / 2.0 * size.x, (1.0 - ndc.y) / 2.0 * size.y)
    }

    /// three's `_getZoomScale`: 0.95 per 100 units of wheel, at the zoom speed.
    fn zoom_scale(&self, delta: f32) -> f32 {
        0.95f32.powf(self.settings.zoom_speed * (delta * 0.01).abs())
    }

    /// `steps` of three's `update()`, with the distance multiplied by `scale` (at once, as
    /// three's zoom is).
    fn step(&mut self, steps: f32, scale: f32) -> bool {
        let before = self.eye;
        let mut spherical = Spherical::from_offset(self.eye - self.target);
        if self.settings.smooth {
            // `steps` steps of applying `damping` of what's left: 1 − (1 − d)^steps of it.
            let left = (1.0 - self.settings.damping.clamp(0.0, 1.0)).powf(steps);
            spherical.theta += self.delta_theta * (1.0 - left);
            spherical.phi += self.delta_phi * (1.0 - left);
            self.delta_theta *= left;
            self.delta_phi *= left;
        } else {
            spherical.theta += self.delta_theta;
            spherical.phi += self.delta_phi;
            self.stop();
        }
        // No polar limits beyond three's own (0 to π), kept off the poles.
        spherical.phi = spherical.phi.clamp(POLE_EPSILON, PI - POLE_EPSILON);
        let wanted = spherical.radius * scale;
        // A zoom in starts the pull again; a zoom out the far limit holds back adds to it.
        if scale < 1.0 {
            self.pulled_out = 0.0;
        } else if scale > 1.0 && wanted > self.settings.max_distance {
            self.pulled_out += wanted - self.settings.max_distance.max(spherical.radius);
        }
        spherical.radius = wanted
            .max(self.settings.min_distance)
            .min(self.settings.max_distance);
        self.eye = self.target + spherical.offset();
        (self.eye - before).length_squared() > 1e-12
    }
}

/// What the drive is doing with the pointers it holds.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drive {
    Idle,
    /// One pointer turns the camera; the last place it was seen.
    Rotate(Vec2),
    /// A mouse's middle button zooms by dragging up and down; the last height seen.
    DollyDrag(f32),
    /// Two fingers zoom by their spread; the last distance between them.
    Pinch(f32),
}

/// Pointers on empty space, driving an [`OrbitCamera`] as three's `OrbitControls` listeners do:
/// a mouse's left button or one finger rotates, its middle button drags a zoom, two fingers
/// pinch. With panning off, the right button and Ctrl, ⌘ or Shift with the left do nothing.
#[derive(Clone, Debug)]
pub struct OrbitDrive {
    pointers: Vec<(i32, Vec2)>,
    drive: Drive,
}

impl Default for OrbitDrive {
    fn default() -> Self {
        Self {
            pointers: Vec::new(),
            drive: Drive::Idle,
        }
    }
}

impl OrbitDrive {
    /// Whether the drive holds any pointer.
    pub fn active(&self) -> bool {
        !self.pointers.is_empty()
    }

    /// How many pointers it holds: two pinch.
    pub fn held(&self) -> usize {
        self.pointers.len()
    }

    /// Whether it holds pointer `id`.
    pub fn holds(&self, id: i32) -> bool {
        self.pointers.iter().any(|(held, _)| *held == id)
    }

    /// A pointer went down on empty space. `button` is the DOM's (0 left, 1 middle, 2 right);
    /// `pan_keys` is whether Ctrl, ⌘ or Shift is held. Returns whether the drive took it.
    pub fn down(
        &mut self,
        id: i32,
        kind: PointerKind,
        button: i16,
        at: Vec2,
        pan_keys: bool,
    ) -> bool {
        if kind != PointerKind::Touch {
            if !self.pointers.is_empty() {
                return false;
            }
            self.drive = match button {
                0 if !pan_keys => Drive::Rotate(at),
                1 => Drive::DollyDrag(at.y),
                _ => return false,
            };
            self.pointers.push((id, at));
            return true;
        }
        if self.pointers.len() >= 2 {
            return false;
        }
        self.pointers.push((id, at));
        self.restart();
        true
    }

    /// A held pointer moved to `at`, on a drawing `viewport_height` CSS pixels tall.
    pub fn moved(&mut self, camera: &mut OrbitCamera, id: i32, at: Vec2, viewport_height: f32) {
        let Some(slot) = self.pointers.iter_mut().find(|(held, _)| *held == id) else {
            return;
        };
        slot.1 = at;
        match self.drive {
            Drive::Idle => {}
            Drive::Rotate(last) => {
                // `rotate` applies the rotate speed, as three scales the pixel delta by it.
                let delta = at - last;
                camera.rotate(delta.x, delta.y, viewport_height);
                self.drive = Drive::Rotate(at);
            }
            Drive::DollyDrag(last) => {
                let delta = at.y - last;
                if delta != 0.0 {
                    let scale = camera.zoom_scale(delta);
                    // Dragging down pulls back, as three's dolly drag does.
                    camera.dolly(if delta > 0.0 { 1.0 / scale } else { scale });
                }
                self.drive = Drive::DollyDrag(at.y);
            }
            Drive::Pinch(last) => {
                let spread = self.spread();
                camera.pinch(last, spread);
                self.drive = Drive::Pinch(spread);
            }
        }
    }

    /// A held pointer lifted (or was cancelled). A finger left behind after a pinch rotates
    /// again from where it is.
    pub fn up(&mut self, id: i32) {
        let before = self.pointers.len();
        self.pointers.retain(|(held, _)| *held != id);
        if self.pointers.len() == before {
            return;
        }
        self.restart();
    }

    /// Starts the drive afresh for the pointers held now.
    fn restart(&mut self) {
        self.drive = match self.pointers.as_slice() {
            [] => Drive::Idle,
            [(_, at)] => Drive::Rotate(*at),
            _ => Drive::Pinch(self.spread()),
        };
    }

    /// The distance between the first two pointers held.
    fn spread(&self) -> f32 {
        match self.pointers.as_slice() {
            [(_, a), (_, b), ..] => a.distance(*b),
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> OrbitCamera {
        OrbitCamera::new(
            Vec3::new(4.2, 3.0, 6.0),
            Vec3::ZERO,
            OrbitSettings {
                min_distance: 3.0,
                max_distance: 30.0,
                ..OrbitSettings::default()
            },
        )
    }

    /// Lets the glide run out.
    fn settle(camera: &mut OrbitCamera) {
        for _ in 0..2000 {
            camera.update(1.0 / 60.0);
        }
    }

    fn azimuth(eye: Vec3) -> f32 {
        eye.x.atan2(eye.z)
    }

    #[test]
    fn a_drag_of_one_viewport_height_turns_a_full_circle() {
        let mut orbit = camera();
        let start = azimuth(orbit.eye());
        // A quarter of the height to the right: a quarter turn, the camera swinging left.
        orbit.rotate(200.0, 0.0, 800.0);
        settle(&mut orbit);
        let turned = azimuth(orbit.eye()) - start;
        assert!((turned + TAU / 4.0).abs() < 1e-3, "{turned}");
        assert!((orbit.distance() - Vec3::new(4.2, 3.0, 6.0).length()).abs() < 1e-4);
    }

    #[test]
    fn with_damping_it_glides_and_without_it_stops_dead() {
        let mut smooth = camera();
        smooth.rotate(100.0, 0.0, 800.0);
        // One step applied 5% of the turn; the rest is still to come.
        assert!(smooth.gliding());
        let mut snap = camera();
        snap.settings.smooth = false;
        snap.rotate(100.0, 0.0, 800.0);
        assert!(!snap.gliding());
        settle(&mut smooth);
        assert!((smooth.eye() - snap.eye()).length() < 1e-3);
    }

    #[test]
    fn the_glide_is_the_same_at_60_and_120_hz() {
        let mut sixty = camera();
        let mut one_twenty = camera();
        sixty.rotate(150.0, 40.0, 800.0);
        one_twenty.rotate(150.0, 40.0, 800.0);
        for _ in 0..30 {
            sixty.update(1.0 / 60.0);
            one_twenty.update(1.0 / 120.0);
            one_twenty.update(1.0 / 120.0);
        }
        assert!((sixty.eye() - one_twenty.eye()).length() < 1e-4);
    }

    #[test]
    fn never_tips_over_the_pole() {
        let mut orbit = camera();
        orbit.settings.smooth = false;
        orbit.rotate(0.0, 5000.0, 800.0);
        let eye = orbit.eye();
        // Straight overhead, not past it: the view never flips.
        assert!(
            eye.y > 0.0 && Vec2::new(eye.x, eye.z).length() < 1e-3,
            "{eye}"
        );
        assert!(orbit.view().is_finite());
    }

    #[test]
    fn zoom_stays_inside_the_limits() {
        let mut orbit = camera();
        for _ in 0..200 {
            orbit.wheel(-100.0, WheelMode::Pixel, false);
        }
        assert!((orbit.distance() - 3.0).abs() < 1e-4);
        for _ in 0..200 {
            orbit.wheel(100.0, WheelMode::Pixel, false);
        }
        assert!((orbit.distance() - 30.0).abs() < 1e-3);
    }

    #[test]
    fn zooming_out_at_the_far_limit_pulls_and_zooming_in_lets_go() {
        let mut orbit = camera();
        orbit.settings.smooth = false;
        // Out to the limit: what the limit didn't hold back isn't a pull.
        orbit.dolly(30.0 / orbit.distance());
        assert!((orbit.distance() - 30.0).abs() < 1e-3);
        assert!(orbit.pulled_out() < 1e-3, "{}", orbit.pulled_out());
        // Two notches more: each one's 1/0.95 of 30 held back.
        orbit.wheel(100.0, WheelMode::Pixel, false);
        orbit.wheel(100.0, WheelMode::Pixel, false);
        let notch = 30.0 / 0.95 - 30.0;
        assert!(
            (orbit.pulled_out() - 2.0 * notch).abs() < 1e-3,
            "{}",
            orbit.pulled_out()
        );
        assert!((orbit.distance() - 30.0).abs() < 1e-3);
        // Pinching (two fingers closing) pulls as the wheel does.
        orbit.pinch(125.0, 100.0);
        assert!((orbit.pulled_out() - 2.0 * notch - 30.0 * 0.25).abs() < 1e-3);
        // Turning round the target keeps the pull; any zoom in lets go of it.
        orbit.rotate(50.0, 0.0, 800.0);
        assert!(orbit.pulled_out() > 2.0 * notch);
        orbit.wheel(-1.0, WheelMode::Pixel, false);
        assert_eq!(orbit.pulled_out(), 0.0);
        // And so does a reset.
        orbit.wheel(100.0, WheelMode::Pixel, false);
        assert!(orbit.pulled_out() > 0.0);
        orbit.reset_pull();
        assert_eq!(orbit.pulled_out(), 0.0);
    }

    #[test]
    fn a_zoom_out_that_crosses_the_limit_pulls_only_past_it() {
        let mut orbit = camera();
        orbit.settings.smooth = false;
        orbit.dolly(20.0 / orbit.distance());
        // From 20 to 40 asked: 10 of it reaches the limit, the other 10 is held back.
        orbit.dolly(2.0);
        assert!((orbit.distance() - 30.0).abs() < 1e-3);
        assert!(
            (orbit.pulled_out() - 10.0).abs() < 1e-3,
            "{}",
            orbit.pulled_out()
        );
    }

    #[test]
    fn a_wheel_notch_moves_by_three_s_factor() {
        let mut orbit = camera();
        let start = orbit.distance();
        orbit.wheel(100.0, WheelMode::Pixel, false);
        assert!((orbit.distance() / start - 1.0 / 0.95).abs() < 1e-5);
        // A line is 16 pixels; a trackpad pinch (Ctrl) ten times stronger.
        let mut lines = camera();
        lines.wheel(-1.0, WheelMode::Line, true);
        assert!((lines.distance() / start - 0.95f32.powf(1.6)).abs() < 1e-5);
    }

    #[test]
    fn spreading_two_fingers_comes_closer() {
        let mut orbit = camera();
        let start = orbit.distance();
        orbit.pinch(100.0, 125.0);
        assert!((orbit.distance() - start / 1.25).abs() < 1e-4);
    }

    #[test]
    fn the_drive_rotates_with_one_pointer_and_pinches_with_two() {
        let mut orbit = camera();
        orbit.settings.smooth = false;
        let mut drive = OrbitDrive::default();
        assert!(drive.down(1, PointerKind::Touch, 0, Vec2::new(100.0, 100.0), false));
        drive.moved(&mut orbit, 1, Vec2::new(300.0, 100.0), 800.0);
        let turned = azimuth(orbit.eye()) - azimuth(Vec3::new(4.2, 3.0, 6.0));
        assert!((turned + TAU / 4.0).abs() < 1e-3, "{turned}");

        let before = orbit.distance();
        assert!(drive.down(2, PointerKind::Touch, 0, Vec2::new(400.0, 100.0), false));
        // Fingers 100 px apart, spread to 200: half the distance.
        drive.moved(&mut orbit, 2, Vec2::new(500.0, 100.0), 800.0);
        assert!((orbit.distance() - before / 2.0).abs() < 1e-3);

        // Lifting one finger goes back to rotating, from where the other is.
        drive.up(2);
        let eye = orbit.eye();
        drive.moved(&mut orbit, 1, Vec2::new(300.0, 100.0), 800.0);
        assert!((orbit.eye() - eye).length() < 1e-5);
        drive.up(1);
        assert!(!drive.active());
    }

    #[test]
    fn the_mouse_drive_ignores_the_pan_buttons() {
        let mut drive = OrbitDrive::default();
        assert!(!drive.down(1, PointerKind::Mouse, 2, Vec2::ZERO, false));
        assert!(!drive.down(1, PointerKind::Mouse, 0, Vec2::ZERO, true));
        assert!(drive.down(1, PointerKind::Mouse, 1, Vec2::ZERO, false));
        let mut orbit = camera();
        let start = orbit.distance();
        drive.moved(&mut orbit, 1, Vec2::new(0.0, 100.0), 800.0);
        assert!((orbit.distance() / start - 1.0 / 0.95).abs() < 1e-5);
    }

    #[test]
    fn a_ray_through_a_projected_point_passes_through_it() {
        let orbit = camera();
        let size = Vec2::new(1280.0, 720.0);
        let point = Vec3::new(0.7, -0.4, 1.1);
        let screen = orbit.to_screen(point, size);
        let ray = orbit.ray(screen, size);
        let along = (point - ray.origin).dot(ray.direction);
        assert!((ray.at(along) - point).length() < 1e-3);
    }

    #[test]
    fn the_target_lands_mid_screen() {
        let orbit = camera();
        let size = Vec2::new(1000.0, 500.0);
        assert!((orbit.to_screen(Vec3::ZERO, size) - size / 2.0).length() < 1e-3);
    }
}
