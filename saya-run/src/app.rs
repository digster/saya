//! What a project's app answers, once, for every platform (graphics library plan, checkpoint 3).
//!
//! A runner owns the platform: the window or the view, its events, its clock and its display's
//! frames. It turns each into one of these calls on the app, and the app owns everything else: its
//! state, its device and its passes. The same app runs in a desktop window
//! ([`crate::window`]), behind a C interface a Swift or Kotlin shell calls ([`crate::c`]) and in a
//! page ([`crate::web`]), so a project writes its loop once.
//!
//! The runners keep what every app needs alike: the view's size and scale, whether the app is in
//! front, the device's heat, and a device lost and the app started again ([`crate::Driver`]).

use std::future::Future;
use std::pin::Pin;

use saya_gfx::capture::Image;
pub use saya_view::{PointerKind, WheelMode};

use crate::drawing::View;
use crate::keys::{KeyEvent, Modifiers};
use crate::pads::Pad;
use crate::resolution::Heat;

/// What an app starts on.
#[derive(Debug)]
pub struct Start {
    /// The GPU instance the surface was made from. The app keeps it as long as its device lives:
    /// in a browser, dropping it fails every GPU callback still pending.
    pub instance: wgpu::Instance,
    /// Where to draw, or none to draw only into captures (a headless check, a test, a page whose
    /// software GPU can't present).
    pub surface: Option<wgpu::Surface<'static>>,
    /// The view on screen. With no surface, the size a capture is drawn at, at a scale of 1.
    pub view: View,
}

/// Where a pointer is in its press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Down,
    Move,
    Up,
    /// The platform took it back (a system gesture, the app sent away): nothing it started
    /// should finish.
    Cancel,
}

impl Phase {
    /// From a C interface's touch phase: 0 began, 1 moved, 2 ended, 3 cancelled.
    pub fn from_code(code: i32) -> Option<Self> {
        Some(match code {
            0 => Self::Down,
            1 => Self::Move,
            2 => Self::Up,
            3 => Self::Cancel,
            _ => return None,
        })
    }
}

/// A pointer: a mouse, a finger or a pen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pointer {
    /// The same number from down to up or cancel, and different for two pointers down at once.
    pub id: i32,
    pub kind: PointerKind,
    /// Which button, as the DOM numbers them: 0 the main one, 1 the middle, 2 the secondary. A
    /// touch is 0.
    pub button: i16,
    /// Where, in points from the view's top left.
    pub x: f32,
    pub y: f32,
    /// When, in seconds on the runner's clock (the one [`App::frame`] is given).
    pub time_sec: f64,
    /// What's held with it (an Alt-click, a Command-click).
    pub modifiers: Modifiers,
}

/// What a frame did, as the runner needs to know it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    /// This was the first frame on screen: a shell lifts its launch cover now.
    pub first: bool,
    /// The app has finished (a window closes, as after a run that ends by itself).
    pub close: bool,
}

/// A frame drawn off screen, being read back: its RGBA pixels, top row first. Natively it
/// finishes only once the device is polled, which the runners do.
pub type Readback = Pin<Box<dyn Future<Output = Result<Image, String>>>>;

/// What the pointer shows over the app's view, by the names a page's CSS gives them (`cursor`):
/// [`App::cursor`]. The window's runner shows it as the window's cursor; a page's script and a
/// phone's shell, which draw their own, ask the app for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cursor {
    /// The platform's own arrow.
    #[default]
    Default,
    /// A pointing hand: over something a press acts on (a link, a button).
    Pointer,
    /// An open hand: over something a press would take hold of.
    Grab,
    /// A closed hand: while something is held.
    Grabbing,
    /// Nothing: the app draws what the pointer holds itself (a tool in the scene). CSS's `none`.
    Hidden,
}

/// What a project's app answers. One app, every platform.
///
/// Every call is made on one thread, the runner's. Times are seconds on the runner's own
/// monotonic clock, which an app measures its frames' intervals by. Positions and sizes are in
/// points: a browser's CSS pixels, UIKit's points, a window's logical pixels.
pub trait App: Sized + 'static {
    /// What the app starts from besides the GPU: its content, its options. Kept by the runner, to
    /// start the app again from after a lost device ([`App::setup_again`]).
    type Setup: Clone + 'static;

    /// Starts the app: its device made from `start` (with the limits its shaders need), its
    /// pipelines built and what it reads read. Every pipeline should be built before it returns,
    /// so a first frame doesn't stall.
    fn start(start: Start, setup: Self::Setup) -> impl Future<Output = Result<Self, String>>;

    /// The device the app draws with. The runner waits on it for a capture, and hears from it
    /// when it's lost.
    fn device(&self) -> &wgpu::Device;

    /// Advances to `now_sec` and draws a frame: once a display refresh. A frame the surface
    /// can't give (hidden, being resized) is skipped, not an error.
    fn frame(&mut self, now_sec: f64) -> Result<Drawn, String>;

    /// The view changed size or scale (a window resized, a phone turned, a new screen).
    fn resize(&mut self, view: View);

    /// A pointer went down, moved, went up or was taken back.
    fn pointer(&mut self, phase: Phase, pointer: Pointer);

    /// A wheel turned `delta_y` (positive toward the person, as a page's `deltaY`), counted in
    /// `mode`; `pinch` when it's a trackpad's pinch (a page's Ctrl-wheel).
    fn wheel(&mut self, delta_y: f32, mode: WheelMode, pinch: bool) {
        let _ = (delta_y, mode, pinch);
    }

    /// A trackpad's pinch, as a share of the distance (macOS's magnification, Safari's gesture
    /// scale less 1): positive to come nearer.
    fn magnify(&mut self, delta: f32) {
        let _ = delta;
    }

    /// A key went down or came up (additions plan, checkpoint 2: until then, a press alone).
    /// Returns whether the app did anything with it: a window closes on an Escape press no app
    /// wanted, and a page lets the browser have a key no app wanted. A game reads which keys are
    /// held by [`KeyEvent::code`], their place; a shortcut reads what a press prints,
    /// [`KeyEvent::pressed`]. A release comes once, after its press, and every held key is
    /// released when the app loses the keyboard.
    fn key(&mut self, event: KeyEvent) -> bool {
        let _ = event;
        false
    }

    /// The app is going away (false: hidden, sent to the background) or has come back. Away, a
    /// runner asks for no frames; back, the first frame's interval is none, not the time away.
    fn set_active(&mut self, active: bool) {
        let _ = active;
    }

    /// The device's heat changed (iOS's thermal state; only a phone's runner hears it).
    fn set_heat(&mut self, heat: Heat) {
        let _ = heat;
    }

    /// What the pointer shows over the view now. The window's runner asks after each batch of
    /// events and frames, and shows it as the window's cursor; the page's and the C interface's
    /// runners leave the pointer to the page's script and the phone's shell, which ask the app
    /// themselves. A mouse's hover comes as [`Phase::Move`] with no button down. By default, the
    /// platform's own.
    fn cursor(&self) -> Cursor {
        Cursor::Default
    }

    /// Whether the app wants the mouse held for looking round (pointer lock), asked as
    /// [`App::cursor`] is. The runner takes the hold on the next press over the view while this
    /// says so: a browser gives it only then, and every runner does the same. While held the
    /// pointer is hidden, and the mouse comes as [`App::motion`] rather than moves; Escape (or
    /// the app saying no) lets go. By default, never.
    fn pointer_lock(&self) -> bool {
        false
    }

    /// The runner took the mouse's hold (true) or lost it (false): Escape, the app going away,
    /// the platform taking it back.
    fn locked(&mut self, locked: bool) {
        let _ = locked;
    }

    /// The held mouse moved `dx` right and `dy` down, in about a point each (unaccelerated where
    /// the platform gives raw motion). Comes only while the hold is taken.
    fn motion(&mut self, dx: f32, dy: f32) {
        let _ = (dx, dy);
    }

    /// Whether the app wants the whole screen, asked as [`App::cursor`] is. The runner acts when
    /// the answer changes; a page asks the browser on the next press or key, the only times it
    /// may. Leaving it by the platform's own means (its key, a gesture) is the person's choice,
    /// and is kept until the app's answer changes again. The view's resize follows either way.
    /// By default, never.
    fn fullscreen(&self) -> bool {
        false
    }

    /// The connected pads, before a frame (additions plan, checkpoint 2): every pad each time,
    /// and once with none after the last is pulled out. A pad in a layout other than the
    /// standard one isn't passed.
    fn pads(&mut self, pads: &[Pad]) {
        let _ = pads;
    }

    /// Draws a frame into a texture of `width` × `height` pixels and reads it back, without
    /// changing what's on screen. A capture-only app draws this way alone.
    fn capture(&mut self, width: u32, height: u32) -> Result<Readback, String>;

    /// The setup to start from again after the device was lost: by default the one it started
    /// from. An app carries over what it can (where the camera is, what's been done).
    fn setup_again(&self, setup: &Self::Setup) -> Self::Setup {
        setup.clone()
    }
}
