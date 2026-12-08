//! How a person steers the walk (the additions plan, checkpoints 2 and 3), whatever they hold: the
//! keys by their place, so W, A, S and D are the same four keys on any layout; the mouse held for
//! looking (pointer lock), or dragged where it isn't held; a gamepad's sticks; and on a phone, a
//! finger on the left half of the view as a stick that walks, one on the right half looking round.
//! Each frame, what's held becomes one [`Step`]: which way to walk, how fast, and how far to turn.
//!
//! No GPU and no platform: the app hands it what its runner passes, and the tests drive it
//! directly.

use glam::Vec2;
use saya_run::{Code, KeyEvent, Pad, PadButton};

use crate::look;

/// What one frame of steering comes to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    /// Which way to walk: x to the right, y ahead, at most unit length.
    pub way: Vec2,
    /// Whether to run.
    pub run: bool,
    /// How far to turn: yaw (radians, positive to the left) and pitch (positive up).
    pub turn: Vec2,
}

/// What's held, and the looking not yet taken.
#[derive(Clone, Debug, Default)]
pub struct Input {
    /// The keys held, by their place.
    held: Vec<Code>,
    /// The first pad, as it was before this frame.
    pad: Option<Pad>,
    /// Mouse motion (or a drag) since the last step, in points: x right, y down.
    look: Vec2,
    /// A mouse dragging to look while it isn't held: its pointer and where it was.
    drag: Option<(i32, Vec2)>,
    /// The finger walking: its pointer, where it touched down and where it is.
    stick: Option<(i32, Vec2, Vec2)>,
    /// The finger looking round: its pointer and where it was.
    looking: Option<(i32, Vec2)>,
}

/// The keys the walk reads, by their place.
const WALK_KEYS: [Code; 12] = [
    Code::KeyW,
    Code::KeyA,
    Code::KeyS,
    Code::KeyD,
    Code::ArrowUp,
    Code::ArrowDown,
    Code::ArrowLeft,
    Code::ArrowRight,
    Code::ShiftLeft,
    Code::ShiftRight,
    Code::KeyQ,
    Code::KeyE,
];

impl Input {
    /// A key went down or up: whether the walk reads it. Its other keys (F for the whole screen)
    /// are the app's.
    pub fn key(&mut self, event: KeyEvent) -> bool {
        if !WALK_KEYS.contains(&event.code) {
            return false;
        }
        let at = self.held.iter().position(|&c| c == event.code);
        match (event.down, at) {
            (true, None) => self.held.push(event.code),
            (false, Some(at)) => {
                self.held.swap_remove(at);
            }
            _ => {}
        }
        true
    }

    /// Whether `code` is held.
    pub fn holds(&self, code: Code) -> bool {
        self.held.contains(&code)
    }

    /// The held mouse moved: `dx` right and `dy` down, in points.
    pub fn motion(&mut self, dx: f32, dy: f32) {
        let motion = Vec2::new(dx, dy);
        if motion.is_finite() {
            self.look += motion;
        }
    }

    /// A mouse went down to drag the view round where it isn't held.
    pub fn drag_from(&mut self, id: i32, at: Vec2) {
        self.drag = Some((id, at));
    }

    /// A dragging pointer moved to `at`: the view turns as far as it moved.
    pub fn drag_to(&mut self, id: i32, at: Vec2) {
        if let Some((dragging, from)) = &mut self.drag
            && *dragging == id
        {
            let moved = at - *from;
            *from = at;
            self.motion(moved.x, moved.y);
        }
    }

    /// A dragging pointer lifted.
    pub fn drag_end(&mut self, id: i32) {
        if self.drag.is_some_and(|(dragging, _)| dragging == id) {
            self.drag = None;
        }
    }

    /// A finger touched down at `at` on a view `width` points wide: on the left half it's a stick
    /// that walks, on the right half it looks round. A third finger, while both are taken, does
    /// nothing.
    pub fn touch_down(&mut self, id: i32, at: Vec2, width: f32) {
        if at.x < width / 2.0 {
            if self.stick.is_none() {
                self.stick = Some((id, at, at));
            }
        } else if self.looking.is_none() {
            self.looking = Some((id, at));
        }
    }

    /// A finger moved to `at`.
    pub fn touch_move(&mut self, id: i32, at: Vec2) {
        if let Some((walking, _, now)) = &mut self.stick
            && *walking == id
        {
            *now = at;
        }
        if let Some((turning, from)) = &mut self.looking
            && *turning == id
        {
            let moved = at - *from;
            *from = at;
            self.look += moved * look::TOUCH_LOOK;
        }
    }

    /// A finger lifted, or the platform took it back.
    pub fn touch_up(&mut self, id: i32) {
        if self.stick.is_some_and(|(walking, ..)| walking == id) {
            self.stick = None;
        }
        if self.looking.is_some_and(|(turning, _)| turning == id) {
            self.looking = None;
        }
    }

    /// Any drag ends: the mouse was taken for looking, or let go.
    pub fn stop_drag(&mut self) {
        self.drag = None;
    }

    /// The pads connected now: the first steers.
    pub fn pads(&mut self, pads: &[Pad]) {
        self.pad = pads.first().copied();
    }

    /// Everything let go: the app went away, or lost the keyboard and the mouse.
    pub fn release(&mut self) {
        self.held.clear();
        self.drag = None;
        self.stick = None;
        self.looking = None;
        self.look = Vec2::ZERO;
    }

    /// One frame's steering, `dt` seconds after the last: the keys and the pad's left stick walk,
    /// the arrows (or Q and E), the pad's right stick and the mouse's motion turn. The mouse's
    /// motion is taken.
    pub fn step(&mut self, dt: f32) -> Step {
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        let axis = |plus: &[Code], minus: &[Code]| {
            let held = |codes: &[Code]| codes.iter().any(|&c| self.holds(c));
            f32::from(u8::from(held(plus))) - f32::from(u8::from(held(minus)))
        };
        let keys = Vec2::new(
            axis(&[Code::KeyD], &[Code::KeyA]),
            axis(&[Code::KeyW, Code::ArrowUp], &[Code::KeyS, Code::ArrowDown]),
        );
        let key_turn = axis(
            &[Code::ArrowLeft, Code::KeyQ],
            &[Code::ArrowRight, Code::KeyE],
        );
        let mut way = keys;
        // The walking finger, as far from where it touched down as a stick leans: up is ahead.
        if let Some((_, from, now)) = self.stick {
            let lean = (now - from) / look::TOUCH_STICK;
            let [x, y] = dead_zone([lean.x, lean.y]);
            way += Vec2::new(x, -y);
        }
        let mut turn = Vec2::new(key_turn * look::KEY_TURN * dt, 0.0);
        let mut run = self.holds(Code::ShiftLeft) || self.holds(Code::ShiftRight);
        if let Some(pad) = self.pad {
            let [x, y] = dead_zone(pad.left_stick());
            way += Vec2::new(x, -y);
            let [tx, ty] = dead_zone(pad.right_stick());
            turn += Vec2::new(-tx, -ty) * look::PAD_TURN * dt;
            run |= pad.pressed(PadButton::LeftStick) || pad.pressed(PadButton::RightTrigger);
        }
        turn += -std::mem::take(&mut self.look) * look::MOUSE_TURN;
        Step {
            way: way.clamp_length_max(1.0),
            run,
            turn,
        }
    }
}

/// A stick's reading with its rest taken out: nothing inside the dead zone, and the rest of the
/// way scaled from 0 at its edge to 1, so a light push still moves slowly.
fn dead_zone([x, y]: [f32; 2]) -> [f32; 2] {
    let v = Vec2::new(x, y);
    let length = v.length();
    if !length.is_finite() || length <= look::PAD_DEAD_ZONE {
        return [0.0, 0.0];
    }
    let scaled = (length - look::PAD_DEAD_ZONE) / (1.0 - look::PAD_DEAD_ZONE);
    let out = v / length * scaled.min(1.0);
    [out.x, out.y]
}

#[cfg(test)]
mod tests {
    use saya_run::{Key, Modifiers};

    use super::*;

    fn press(code: Code) -> KeyEvent {
        KeyEvent::press(code, None, Modifiers::default())
    }

    #[test]
    fn walks_by_the_keys_place_not_what_it_prints() {
        let mut input = Input::default();
        // On a French keyboard the key where W sits prints z.
        assert!(input.key(KeyEvent::press(
            Code::KeyW,
            Some(Key::Character('z')),
            Modifiers::default()
        )));
        assert_eq!(input.step(0.1).way, Vec2::new(0.0, 1.0));
        input.key(press(Code::KeyD));
        let step = input.step(0.1);
        assert!(
            (step.way.length() - 1.0).abs() < 1e-6,
            "a diagonal isn't faster"
        );
        assert!(step.way.x > 0.0 && step.way.y > 0.0);
        input.key(KeyEvent::release(Code::KeyW));
        input.key(KeyEvent::release(Code::KeyD));
        assert_eq!(input.step(0.1).way, Vec2::ZERO);
        // A key the walk doesn't read is the app's.
        assert!(!input.key(press(Code::KeyF)));
    }

    #[test]
    fn runs_with_shift_and_turns_with_the_arrows() {
        let mut input = Input::default();
        input.key(press(Code::ShiftLeft));
        input.key(press(Code::ArrowLeft));
        let step = input.step(0.5);
        assert!(step.run);
        assert!((step.turn.x - look::KEY_TURN * 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_held_mouse_turns_it_once_by_its_motion() {
        let mut input = Input::default();
        input.motion(10.0, -4.0);
        input.motion(10.0, 0.0);
        let step = input.step(0.016);
        // Right turns right (a negative yaw); up looks up.
        assert!((step.turn.x + 20.0 * look::MOUSE_TURN).abs() < 1e-6);
        assert!((step.turn.y - 4.0 * look::MOUSE_TURN).abs() < 1e-6);
        assert_eq!(input.step(0.016).turn, Vec2::ZERO, "the motion is taken");
        input.motion(f32::NAN, 1.0);
        assert_eq!(input.step(0.016).turn, Vec2::ZERO);
    }

    #[test]
    fn a_drag_looks_round_where_the_mouse_isnt_held() {
        let mut input = Input::default();
        input.drag_from(1, Vec2::new(100.0, 100.0));
        input.drag_to(1, Vec2::new(130.0, 100.0));
        input.drag_to(2, Vec2::new(500.0, 100.0)); // another pointer: not the drag
        input.drag_end(1);
        input.drag_to(1, Vec2::new(900.0, 100.0)); // after it ended
        let step = input.step(0.016);
        assert!((step.turn.x + 30.0 * look::MOUSE_TURN).abs() < 1e-6);
    }

    #[test]
    fn a_pads_sticks_walk_and_turn_past_their_dead_zone() {
        let mut input = Input::default();
        let mut pad = Pad::at_rest(0);
        pad.axes = [0.05, -1.0, 1.0, 0.0]; // left stick pushed up, a little drift right
        input.pads(&[pad]);
        let step = input.step(0.5);
        // Ahead, at full speed; the drift leans it only as far as the stick leans.
        assert!(
            (step.way.length() - 1.0).abs() < 1e-5 && step.way.y > 0.99,
            "{step:?}"
        );
        assert!(
            (step.turn.x + look::PAD_TURN * 0.5).abs() < 1e-5,
            "{step:?}"
        );
        // The drift on its own, inside the dead zone, moves nothing.
        let mut resting = Pad::at_rest(0);
        resting.axes = [0.05, 0.08, -0.1, 0.0];
        input.pads(&[resting]);
        assert_eq!(input.step(0.5), Step::default());
        input.pads(&[pad]);
        assert!(
            (step.turn.x + look::PAD_TURN * 0.5).abs() < 1e-5,
            "{step:?}"
        );
        pad.buttons[PadButton::RightTrigger as usize] = 1.0;
        input.pads(&[pad]);
        assert!(input.step(0.0).run);
        input.pads(&[]);
        assert_eq!(input.step(0.5), Step::default());
    }

    #[test]
    fn a_finger_on_the_left_walks_and_one_on_the_right_looks() {
        let mut input = Input::default();
        let width = 400.0;
        input.touch_down(1, Vec2::new(80.0, 500.0), width);
        input.touch_down(2, Vec2::new(300.0, 300.0), width);
        // A third finger, both halves taken, does nothing.
        input.touch_down(3, Vec2::new(60.0, 400.0), width);
        // The walking finger pushed up a whole stick's lean: ahead at full speed.
        input.touch_move(1, Vec2::new(80.0, 500.0 - look::TOUCH_STICK));
        input.touch_move(3, Vec2::new(500.0, 0.0));
        input.touch_move(2, Vec2::new(320.0, 300.0));
        let step = input.step(0.1);
        assert!((step.way - Vec2::new(0.0, 1.0)).length() < 1e-5, "{step:?}");
        assert!((step.turn.x + 20.0 * look::TOUCH_LOOK * look::MOUSE_TURN).abs() < 1e-6);
        // Lifted, the walk stops; the looking finger turns no more.
        input.touch_up(1);
        input.touch_up(2);
        assert_eq!(input.step(0.1), Step::default());
    }

    #[test]
    fn letting_go_stops_everything() {
        let mut input = Input::default();
        input.key(press(Code::KeyW));
        input.motion(50.0, 0.0);
        input.release();
        assert_eq!(input.step(0.1), Step::default());
    }

    #[test]
    fn the_dead_zone_starts_from_nothing_at_its_edge() {
        assert_eq!(dead_zone([0.1, 0.0]), [0.0, 0.0]);
        let [x, _] = dead_zone([look::PAD_DEAD_ZONE + 0.01, 0.0]);
        assert!(x > 0.0 && x < 0.05);
        assert_eq!(dead_zone([2.0, 0.0]), [1.0, 0.0]);
        assert_eq!(dead_zone([f32::NAN, 0.0]), [0.0, 0.0]);
    }
}
