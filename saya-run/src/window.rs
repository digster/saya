//! The window's runner (graphics library plan, checkpoint 3): an [`App`] in a desktop window
//! through winit, and headless, from one command line.
//!
//! ```text
//! app                                   a window: Metal on a Mac, Vulkan on Linux
//! app --check                           no window: a frame drawn and checked, exit 0 or 1
//! app --capture f.png [--size WxH]      no window: a frame as a PNG
//! app --compare a.png b.png [--tolerance N]   two PNGs: the same to within N levels?
//! ```
//!
//! The runner takes its own flags out and hands the rest, in their order, to the app's
//! [`WindowApp::setup`]. A `--` (which `pnpm <script> -- …` passes on) is skipped.
//!
//! In the window it turns winit's events into the app's calls: the mouse and touches as
//! [`Pointer`]s in points, the wheel and a trackpad's pinch, keys as [`KeyEvent`]s by their place
//! with their releases, the window hidden (minimised, or behind others) as the app going away,
//! and another window taking the keyboard as every held key's release. While the app asks
//! ([`App::pointer_lock`]) it holds the mouse from the next press, passing its raw motion; with
//! the `pads` feature it reads gamepads through gilrs before each frame. It asks for a frame each
//! time the last was drawn while the app is in front, lets go of a held mouse or closes on an
//! Escape the app leaves alone, closes when a frame says so, and starts the app again on a new
//! surface if its device is lost.
//!
//! The headless modes make no window and need no display, so a machine without one (a container
//! on lavapipe, `xcrun simctl spawn` in the iOS simulator) can check and capture. They're all a
//! build with only the `headless` feature has: the window itself, and winit, come with `window`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use saya_gfx::capture::Image;

use crate::app::{App, Start};
use crate::drawing::View;
use crate::driver::Driver;
#[cfg(feature = "window")]
pub use desktop::key_of;

/// What an app tells the window's runner about itself.
pub trait WindowApp: App {
    /// The program's name, which its messages and its usage start with.
    const NAME: &'static str;
    /// The app's own arguments, for the usage line: `"[--no-post] [--view x,y,z]"`.
    const USAGE: &'static str;
    /// The window's title.
    const TITLE: &'static str;
    /// What the window says once it's open: `"Drag to orbit, scroll to zoom, Esc closes."`.
    const HINT: &'static str;
    /// `--check`'s frame, in pixels: small, as only whether it drew right matters.
    const CHECK_SIZE: (u32, u32) = (320, 200);

    /// Reads the arguments the runner leaves (its own taken out, the rest in their order) into
    /// the app's setup. An argument it doesn't know is an error, which the runner shows with the
    /// usage.
    fn setup(args: &[String]) -> Result<Self::Setup, String>;

    /// The setup `--check` starts from, given the one the arguments made: that one unless the app
    /// would rather be checked somewhere neutral. A game whose opening screen differs from its
    /// play, or that keeps Escape for its own pause, can open on a plain scene here (soccer-sim's
    /// wish: the check drew whichever screen the game opened on, as the app can't see `--check`,
    /// which the runner takes).
    fn checking(setup: Self::Setup) -> Self::Setup {
        setup
    }

    /// The window's size in points, and a capture's in pixels, unless `--size` says.
    fn size(setup: &Self::Setup) -> (u32, u32) {
        let _ = setup;
        (960, 600)
    }

    /// The GPU it draws with, for the window's first line and a capture's: `"Metal on Apple M2"`.
    fn gpu(&self) -> String;

    /// What `--check` makes of a frame drawn with no window ([`Self::CHECK_SIZE`]): a line
    /// saying what it saw if it's right, or why it's wrong.
    fn check(&self, frame: &Image) -> Result<String, String>;
}

/// What the command line asked the runner for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    Window,
    Check,
    Capture(PathBuf),
    /// Two PNGs of the same size, the same to within the tolerance in every channel.
    Compare(PathBuf, PathBuf),
}

/// The command line, read: the runner's flags, and the app's arguments left in their order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    pub mode: Mode,
    /// `--size`: the window's size in points, a capture's in pixels.
    pub size: Option<(u32, u32)>,
    /// `--compare`'s worst allowed difference, 0 to 255 levels.
    pub tolerance: u8,
    /// Everything else, for [`WindowApp::setup`].
    pub rest: Vec<String>,
}

/// `--compare`'s default: one level covers a GPU's rounding (the iOS simulator's frame against
/// the Mac's differs by at most one).
pub const DEFAULT_TOLERANCE: u8 = 1;

/// The mouse's pointer id: a window has one mouse, and touches get ids above it.
#[cfg(feature = "window")]
const MOUSE_ID: i32 = 1;

/// The runner's own flags, for the usage line.
const RUNNER_USAGE: &str =
    "[--check | --capture FILE.png | --compare A.png B.png [--tolerance N]] [--size WxH]";

/// The usage line for `A`.
pub fn usage<A: WindowApp>() -> String {
    format!("usage: {} {RUNNER_USAGE} {}", A::NAME, A::USAGE)
}

/// Reads the runner's flags out of `args`; `-h` or `--help` is an error that says nothing more.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args {
        mode: Mode::Window,
        size: None,
        tolerance: DEFAULT_TOLERANCE,
        rest: Vec::new(),
    };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            // The separator `pnpm <script> -- …` passes on.
            "--" => {}
            "--check" => parsed.mode = Mode::Check,
            "--capture" => parsed.mode = Mode::Capture(PathBuf::from(value("--capture")?)),
            "--compare" => {
                let first = PathBuf::from(value("--compare")?);
                let second = PathBuf::from(value("--compare")?);
                parsed.mode = Mode::Compare(first, second);
            }
            "--tolerance" => {
                let text = value("--tolerance")?;
                parsed.tolerance = text
                    .parse()
                    .map_err(|_| format!("--tolerance {text}: a level from 0 to 255"))?;
            }
            "--size" => {
                let text = value("--size")?;
                let size = text
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .filter(|&(w, h): &(u32, u32)| w > 0 && h > 0)
                    .ok_or(format!("--size {text}: write it as 960x540"))?;
                parsed.size = Some(size);
            }
            "-h" | "--help" => return Err(String::new()),
            _ => parsed.rest.push(arg),
        }
    }
    Ok(parsed)
}

/// Runs `A` as the command line `args` (the program's name left out) asks: a window, or a check,
/// a capture or a comparison with none. Logs go to stderr at INFO unless a log was set up first.
pub fn run<A: WindowApp>(args: impl IntoIterator<Item = String>) -> ExitCode {
    // The app's own logs and wgpu's warnings, to stderr; a host that set up its own keeps it.
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_writer(std::io::stderr)
        .try_init();
    let fail_usage = |message: String| {
        if !message.is_empty() {
            eprintln!("{}: {message}", A::NAME);
        }
        eprintln!("{}", usage::<A>());
        ExitCode::from(2)
    };
    let args = match parse(args) {
        Ok(args) => args,
        Err(message) => return fail_usage(message),
    };
    let result = match &args.mode {
        Mode::Compare(first, second) => compare(A::NAME, first, second, args.tolerance),
        mode => match A::setup(&args.rest) {
            Err(message) => return fail_usage(message),
            Ok(setup) => {
                let size = args.size.unwrap_or_else(|| A::size(&setup));
                match mode {
                    Mode::Check => check::<A>(setup),
                    Mode::Capture(path) => capture::<A>(setup, path, size),
                    _ => desktop::window::<A>(setup, size),
                }
            }
        },
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}: {error}", A::NAME);
            ExitCode::FAILURE
        }
    }
}

/// `A` started with no window, drawing captures of `size` pixels (a view of `size` points at 1×).
pub fn headless<A: App>(setup: A::Setup, size: (u32, u32)) -> Result<Driver<A>, String> {
    let view = View::new(size.0 as f32, size.1 as f32, 1.0);
    let start = Start {
        instance: wgpu::Instance::default(),
        surface: None,
        view,
    };
    pollster::block_on(Driver::start(start, setup))
}

fn check<A: WindowApp>(setup: A::Setup) -> Result<(), String> {
    let (width, height) = A::CHECK_SIZE;
    let mut driver = headless::<A>(A::checking(setup), A::CHECK_SIZE)?;
    let frame = driver.capture_blocking(width, height)?;
    let line = driver.app().check(&frame)?;
    println!("{} --check: {line}", A::NAME);
    Ok(())
}

fn capture<A: WindowApp>(setup: A::Setup, path: &Path, size: (u32, u32)) -> Result<(), String> {
    let mut driver = headless::<A>(setup, size)?;
    let frame = driver.capture_blocking(size.0, size.1)?;
    crate::png::write(path, &frame)?;
    println!(
        "{}: {}×{} frame from {} → {}",
        A::NAME,
        frame.width,
        frame.height,
        driver.app().gpu(),
        path.display()
    );
    Ok(())
}

fn compare(name: &str, first: &Path, second: &Path, tolerance: u8) -> Result<(), String> {
    let a = crate::png::read(first)?;
    let b = crate::png::read(second)?;
    let difference = crate::png::difference(&a, &b)?;
    println!(
        "{name} --compare: {}×{}, mean difference {:.3}, worst {} (tolerance {tolerance})",
        a.width, a.height, difference.mean, difference.worst
    );
    if difference.worst > tolerance {
        return Err(format!(
            "{} and {} differ by up to {} levels, over the tolerance of {tolerance}",
            first.display(),
            second.display(),
            difference.worst
        ));
    }
    Ok(())
}

/// The window itself, through winit (feature `window`).
#[cfg(feature = "window")]
mod desktop {
    use std::sync::Arc;
    use std::time::Instant;

    use winit::application::ApplicationHandler;
    use winit::event::{
        DeviceEvent, DeviceId, ElementState, KeyEvent as WinitKeyEvent, MouseButton,
        MouseScrollDelta, TouchPhase, WindowEvent,
    };
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::keyboard::{Key as WinitKey, KeyCode, ModifiersState, NamedKey, PhysicalKey};
    use winit::window::{CursorGrabMode, CursorIcon, Fullscreen, Window, WindowId};

    use super::{MOUSE_ID, WindowApp};
    use crate::app::{Cursor, Phase, Pointer, PointerKind, Start, WheelMode};
    use crate::drawing::View;
    use crate::driver::Driver;
    use crate::keys::{Code, Key, KeyEvent, Modifiers};

    /// winit's cursor for what the app asks the pointer to show; none, for nothing shown.
    pub(super) fn icon_of(cursor: Cursor) -> Option<CursorIcon> {
        match cursor {
            Cursor::Default => Some(CursorIcon::Default),
            Cursor::Pointer => Some(CursorIcon::Pointer),
            Cursor::Grab => Some(CursorIcon::Grab),
            Cursor::Grabbing => Some(CursorIcon::Grabbing),
            Cursor::Hidden => None,
        }
    }

    /// The window's view: its size in logical pixels at its scale. A desktop window has no insets.
    fn view_of(window: &Window) -> View {
        let scale = window.scale_factor() as f32;
        let inner = window.inner_size();
        View::new(
            inner.width as f32 / scale,
            inner.height as f32 / scale,
            scale,
        )
    }

    /// A new instance and a surface on `window`, for a start or a restart at `view`.
    fn start_on(window: &Arc<Window>, view: View) -> Result<Start, String> {
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(Arc::clone(window))
            .map_err(|e| format!("no surface: {e}"))?;
        Ok(Start {
            instance,
            surface: Some(surface),
            view,
        })
    }

    /// What's held, as an app reads it: Command or Control is the shortcut key either way.
    pub(super) fn modifiers_of(state: ModifiersState, repeat: bool) -> Modifiers {
        Modifiers {
            shift: state.shift_key(),
            command: state.control_key() || state.super_key(),
            alt: state.alt_key(),
            repeat,
        }
    }

    /// What a window's key prints, as an app reads it, or `None` for one that prints nothing it's
    /// told of (an arrow, Shift, a function key).
    pub fn key_of(key: &WinitKey) -> Option<Key> {
        match key {
            WinitKey::Named(NamedKey::Escape) => Some(Key::Escape),
            WinitKey::Named(NamedKey::Enter) => Some(Key::Enter),
            WinitKey::Named(NamedKey::Backspace) => Some(Key::Backspace),
            WinitKey::Named(NamedKey::Space) => Some(Key::Character(' ')),
            WinitKey::Character(text) => {
                let mut chars = text.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) => Some(Key::Character(c)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// winit's key codes and saya's [`Code`]s, one for one: winit names them as the DOM does, but
    /// for the Meta keys, which it calls Super. The match from saya's side is exhaustive, so a code
    /// added to the table fails to build until it's here.
    macro_rules! winit_codes {
        ($($code:ident),* ; $($winit:ident => $ours:ident),*) => {
            /// A key's place in a window, as saya's [`Code`] (Unidentified for one it doesn't
            /// know).
            pub fn code_of(key: &PhysicalKey) -> Code {
                match key {
                    $(PhysicalKey::Code(KeyCode::$code) => Code::$code,)*
                    $(PhysicalKey::Code(KeyCode::$winit) => Code::$ours,)*
                    _ => Code::Unidentified,
                }
            }

            /// winit's key code for a [`Code`]: what [`code_of`] reads back as it.
            #[cfg(test)]
            pub(super) fn winit_of(code: Code) -> Option<KeyCode> {
                match code {
                    Code::Unidentified => None,
                    $(Code::$code => Some(KeyCode::$code),)*
                    $(Code::$ours => Some(KeyCode::$winit),)*
                }
            }
        };
    }

    winit_codes! {
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
        KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
        Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Digit0,
        Enter, Escape, Backspace, Tab, Space, Minus, Equal, BracketLeft, BracketRight, Backslash,
        Semicolon, Quote, Backquote, Comma, Period, Slash, CapsLock,
        F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
        PrintScreen, ScrollLock, Pause, Insert, Home, PageUp, Delete, End, PageDown,
        ArrowRight, ArrowLeft, ArrowDown, ArrowUp,
        NumLock, NumpadDivide, NumpadMultiply, NumpadSubtract, NumpadAdd, NumpadEnter,
        Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9, Numpad0,
        NumpadDecimal, IntlBackslash, ContextMenu,
        ControlLeft, ShiftLeft, AltLeft, ControlRight, ShiftRight, AltRight;
        SuperLeft => MetaLeft, SuperRight => MetaRight
    }

    /// The connected pads, read from gilrs in the standard layout (feature `pads`).
    #[cfg(feature = "pads")]
    mod pads {
        use gilrs::{Axis, Button, Gilrs};

        use crate::pads::{Pad, PadButton};

        /// gilrs's buttons in the standard layout's order.
        const BUTTONS: [(PadButton, Button); 17] = [
            (PadButton::South, Button::South),
            (PadButton::East, Button::East),
            (PadButton::West, Button::West),
            (PadButton::North, Button::North),
            (PadButton::LeftShoulder, Button::LeftTrigger),
            (PadButton::RightShoulder, Button::RightTrigger),
            (PadButton::LeftTrigger, Button::LeftTrigger2),
            (PadButton::RightTrigger, Button::RightTrigger2),
            (PadButton::Select, Button::Select),
            (PadButton::Start, Button::Start),
            (PadButton::LeftStick, Button::LeftThumb),
            (PadButton::RightStick, Button::RightThumb),
            (PadButton::Up, Button::DPadUp),
            (PadButton::Down, Button::DPadDown),
            (PadButton::Left, Button::DPadLeft),
            (PadButton::Right, Button::DPadRight),
            (PadButton::Home, Button::Mode),
        ];

        /// The pads, or none where gilrs couldn't start (no backend on this platform).
        pub(super) struct Pads(Option<Gilrs>);

        impl Pads {
            pub(super) fn new() -> Self {
                match Gilrs::new() {
                    Ok(gilrs) => Self(Some(gilrs)),
                    Err(error) => {
                        tracing::warn!(target: "saya:run", "no gamepads: {error}");
                        Self(None)
                    }
                }
            }

            /// Every connected pad as it is now, gilrs's events taken in first.
            pub(super) fn read(&mut self) -> Vec<Pad> {
                let Some(gilrs) = &mut self.0 else {
                    return Vec::new();
                };
                while gilrs.next_event().is_some() {}
                gilrs
                    .gamepads()
                    .filter(|(_, pad)| pad.is_connected())
                    .map(|(id, pad)| {
                        let mut out = Pad::at_rest(usize::from(id) as u32);
                        for (ours, theirs) in BUTTONS {
                            out.buttons[ours as usize] =
                                pad.button_data(theirs).map_or(0.0, |data| data.value());
                        }
                        // gilrs's sticks are positive up; the standard layout's, down.
                        out.axes = [
                            pad.value(Axis::LeftStickX),
                            -pad.value(Axis::LeftStickY),
                            pad.value(Axis::RightStickX),
                            -pad.value(Axis::RightStickY),
                        ];
                        out
                    })
                    .collect()
            }
        }
    }

    /// The window, and the app drawing in it.
    struct Host<A: WindowApp> {
        /// The setup, until the app has started with it.
        setup: Option<A::Setup>,
        /// The window's size in points.
        size: (u32, u32),
        window: Option<Arc<Window>>,
        driver: Option<Driver<A>>,
        /// When the window opened: the app's times are seconds since.
        opened: Instant,
        /// Where the mouse is, in points.
        cursor: (f32, f32),
        /// What the window's cursor shows now: the app's, as last asked ([`App::cursor`]).
        shown: Cursor,
        modifiers: ModifiersState,
        /// Whether the mouse is held for the app's looking ([`App::pointer_lock`]).
        locked: bool,
        /// What the app last asked of the whole screen: the window acts when it changes.
        fullscreen: bool,
        #[cfg(feature = "pads")]
        pads: pads::Pads,
        error: Option<String>,
    }

    impl<A: WindowApp> Host<A> {
        fn fail(&mut self, event_loop: &ActiveEventLoop, error: String) {
            self.error = Some(error);
            event_loop.exit();
        }

        /// The app started again on a new surface after its device was lost.
        fn restart(&mut self, event_loop: &ActiveEventLoop) {
            let (Some(window), Some(driver)) = (self.window.clone(), self.driver.take()) else {
                return;
            };
            match pollster::block_on(driver.restarted(|view| start_on(&window, view))) {
                Ok(driver) => self.driver = Some(driver),
                Err(error) => self.fail(
                    event_loop,
                    format!("the GPU's device was lost, and the app couldn't start again: {error}"),
                ),
            }
        }

        /// Holds the mouse for the app: locked where the platform can (macOS, Wayland, Windows),
        /// else kept inside the window (X11), and hidden either way.
        fn lock(&mut self) {
            let (Some(window), Some(driver)) = (&self.window, &mut self.driver) else {
                return;
            };
            let held = window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
            match held {
                Ok(()) => {
                    window.set_cursor_visible(false);
                    self.locked = true;
                    driver.app_mut().locked(true);
                }
                Err(error) => {
                    tracing::warn!(target: "saya:run", "the mouse can't be held here: {error}");
                }
            }
        }

        /// Lets the mouse go, and tells the app.
        fn unlock(&mut self) {
            if !self.locked {
                return;
            }
            self.locked = false;
            if let Some(window) = &self.window {
                let _ = window.set_cursor_grab(CursorGrabMode::None);
                window.set_cursor_visible(self.shown != Cursor::Hidden);
            }
            if let Some(driver) = &mut self.driver {
                driver.app_mut().locked(false);
            }
        }
    }

    impl<A: WindowApp> ApplicationHandler for Host<A> {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            let Some(setup) = self.setup.take() else {
                return;
            };
            let attributes = Window::default_attributes()
                .with_title(A::TITLE)
                .with_inner_size(winit::dpi::LogicalSize::new(self.size.0, self.size.1));
            let window = match event_loop.create_window(attributes) {
                Ok(window) => Arc::new(window),
                Err(error) => return self.fail(event_loop, format!("no window: {error}")),
            };
            let started = start_on(&window, view_of(&window))
                .and_then(|start| pollster::block_on(Driver::<A>::start(start, setup)));
            match started {
                Ok(driver) => {
                    println!("{}: {}. {}", A::NAME, driver.app().gpu(), A::HINT);
                    self.driver = Some(driver);
                    self.opened = Instant::now();
                    window.request_redraw();
                    self.window = Some(window);
                }
                Err(error) => self.fail(event_loop, error),
            }
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
            let now = self.opened.elapsed().as_secs_f64();
            let scale = self.window.as_ref().map_or(1.0, |w| w.scale_factor()) as f32;
            let locked = self.locked;
            let Some(driver) = self.driver.as_mut() else {
                if matches!(event, WindowEvent::CloseRequested) {
                    event_loop.exit();
                }
                return;
            };
            let pointer =
                |id: i32, kind: PointerKind, button: i16, (x, y): (f32, f32), held| Pointer {
                    id,
                    kind,
                    button,
                    x,
                    y,
                    time_sec: now,
                    modifiers: modifiers_of(held, false),
                };
            match event {
                WindowEvent::CloseRequested => event_loop.exit(),
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    if let Some(window) = &self.window {
                        driver.resize(view_of(window));
                    }
                }
                // A window hidden behind others, or minimised, steps away as an app sent to the
                // background does, and asks for no frames until it's back.
                WindowEvent::Occluded(hidden) => {
                    driver.set_active(!hidden);
                    if !hidden && let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }
                // Another window took the keyboard: every key the app holds is released, and the
                // mouse let go, as a browser lets it go when its tab loses focus.
                WindowEvent::Focused(false) => {
                    driver.release_keys();
                    self.unlock();
                }
                WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
                WindowEvent::CursorMoved { position, .. } => {
                    self.cursor = (position.x as f32 / scale, position.y as f32 / scale);
                    // A held mouse moves the app by motion alone (`device_event`).
                    if !locked {
                        let at =
                            pointer(MOUSE_ID, PointerKind::Mouse, 0, self.cursor, self.modifiers);
                        driver.app_mut().pointer(Phase::Move, at);
                    }
                }
                WindowEvent::MouseInput { state, button, .. } => {
                    let button = match button {
                        MouseButton::Left => 0,
                        MouseButton::Middle => 1,
                        MouseButton::Right => 2,
                        _ => return,
                    };
                    let phase = match state {
                        ElementState::Pressed => Phase::Down,
                        ElementState::Released => Phase::Up,
                    };
                    let at = pointer(
                        MOUSE_ID,
                        PointerKind::Mouse,
                        button,
                        self.cursor,
                        self.modifiers,
                    );
                    let wants_lock = phase == Phase::Down && !locked && driver.app().pointer_lock();
                    driver.app_mut().pointer(phase, at);
                    // The hold is taken on a press, as a browser gives it.
                    if wants_lock {
                        self.lock();
                    }
                }
                // winit's wheel is positive away from the person; a page's deltaY the other way.
                WindowEvent::MouseWheel { delta, .. } => match delta {
                    MouseScrollDelta::LineDelta(_, y) => {
                        driver.app_mut().wheel(-y, WheelMode::Line, false);
                    }
                    MouseScrollDelta::PixelDelta(p) => {
                        driver
                            .app_mut()
                            .wheel(-(p.y as f32) / scale, WheelMode::Pixel, false);
                    }
                },
                // A trackpad's pinch: macOS's magnification, a share of the distance.
                WindowEvent::PinchGesture { delta, .. } => driver.app_mut().magnify(delta as f32),
                WindowEvent::Touch(touch) => {
                    let at = (
                        touch.location.x as f32 / scale,
                        touch.location.y as f32 / scale,
                    );
                    // Touches get ids above the mouse's.
                    let id = MOUSE_ID + 1 + (touch.id % 1_000_000) as i32;
                    let phase = match touch.phase {
                        TouchPhase::Started => Phase::Down,
                        TouchPhase::Moved => Phase::Move,
                        TouchPhase::Ended => Phase::Up,
                        TouchPhase::Cancelled => Phase::Cancel,
                    };
                    let at = pointer(id, PointerKind::Touch, 0, at, ModifiersState::empty());
                    driver.app_mut().pointer(phase, at);
                }
                WindowEvent::KeyboardInput {
                    event:
                        WinitKeyEvent {
                            physical_key,
                            logical_key,
                            state,
                            repeat,
                            ..
                        },
                    ..
                } => {
                    let key = KeyEvent {
                        code: code_of(&physical_key),
                        key: key_of(&logical_key),
                        down: state == ElementState::Pressed,
                        modifiers: modifiers_of(self.modifiers, repeat),
                    };
                    let used = driver.key(key);
                    // An Escape press the app leaves alone lets go of the mouse if it's held, as a
                    // browser's does, and otherwise closes the window.
                    if !used && key.down && key.key == Some(Key::Escape) {
                        if locked {
                            self.unlock();
                        } else {
                            event_loop.exit();
                        }
                    }
                }
                WindowEvent::RedrawRequested => {
                    if driver.lost() {
                        self.restart(event_loop);
                    }
                    let Some(driver) = self.driver.as_mut() else {
                        return;
                    };
                    #[cfg(feature = "pads")]
                    driver.pads(&self.pads.read());
                    match driver.frame(now) {
                        Err(error) => return self.fail(event_loop, error),
                        Ok(drawn) if drawn.close => return event_loop.exit(),
                        Ok(_) => {}
                    }
                    if driver.active()
                        && let Some(window) = &self.window
                    {
                        window.request_redraw();
                    }
                }
                _ => {}
            }
        }

        /// The mouse's own motion, unaccelerated where the platform gives it raw: the app's
        /// looking round while the mouse is held.
        fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
            if let (true, DeviceEvent::MouseMotion { delta }, Some(driver)) =
                (self.locked, event, self.driver.as_mut())
            {
                driver.app_mut().motion(delta.0 as f32, delta.1 as f32);
            }
        }

        /// After each batch of events and frames: the window's cursor follows what the app asks
        /// for, set only when that changes; the mouse is let go when the app no longer wants it
        /// held; and the window goes to the whole screen and back as the app's answer changes.
        fn about_to_wait(&mut self, _: &ActiveEventLoop) {
            let (Some(window), Some(driver)) = (&self.window, &self.driver) else {
                return;
            };
            let app = driver.app();
            let wanted = app.cursor();
            if wanted != self.shown {
                let icon = icon_of(wanted);
                if let Some(icon) = icon {
                    window.set_cursor(icon);
                }
                // A held mouse stays hidden whatever the app asks for.
                window.set_cursor_visible(icon.is_some() && !self.locked);
                self.shown = wanted;
            }
            let fullscreen = app.fullscreen();
            if fullscreen != self.fullscreen {
                self.fullscreen = fullscreen;
                window.set_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
            }
            if self.locked && !app.pointer_lock() {
                self.unlock();
            }
        }
    }

    pub(super) fn window<A: WindowApp>(setup: A::Setup, size: (u32, u32)) -> Result<(), String> {
        let event_loop = EventLoop::new().map_err(|e| format!("no event loop: {e}"))?;
        let mut host = Host::<A> {
            setup: Some(setup),
            size,
            window: None,
            driver: None,
            opened: Instant::now(),
            cursor: (0.0, 0.0),
            shown: Cursor::Default,
            modifiers: ModifiersState::empty(),
            locked: false,
            fullscreen: false,
            #[cfg(feature = "pads")]
            pads: pads::Pads::new(),
            error: None,
        };
        event_loop.run_app(&mut host).map_err(|e| e.to_string())?;
        host.error.map_or(Ok(()), Err)
    }
}

/// Without the `window` feature there's no window to open.
#[cfg(not(feature = "window"))]
mod desktop {
    use super::WindowApp;

    pub(super) fn window<A: WindowApp>(_: A::Setup, _: (u32, u32)) -> Result<(), String> {
        Err(
            "this build has no window (saya-run's `window` feature): use --check or --capture"
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_text(text: &str) -> Result<Args, String> {
        parse(text.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn reads_its_own_flags_and_leaves_the_rest_in_order() {
        let args = parse_text("--seed 7 --capture f.png --size 640x360 --view 1,2,3").unwrap();
        assert_eq!(args.mode, Mode::Capture(PathBuf::from("f.png")));
        assert_eq!(args.size, Some((640, 360)));
        assert_eq!(args.rest, ["--seed", "7", "--view", "1,2,3"]);
        let compare = parse_text("--compare a.png b.png --tolerance 3").unwrap();
        assert_eq!(
            compare.mode,
            Mode::Compare(PathBuf::from("a.png"), PathBuf::from("b.png"))
        );
        assert_eq!(compare.tolerance, 3);
        let plain = parse_text("").unwrap();
        assert_eq!(plain.mode, Mode::Window);
        assert_eq!((plain.size, plain.tolerance), (None, DEFAULT_TOLERANCE));
    }

    #[test]
    fn skips_the_separator_pnpm_passes_on() {
        let args = parse_text("-- --check --no-post").unwrap();
        assert_eq!(args.mode, Mode::Check);
        assert_eq!(args.rest, ["--no-post"]);
    }

    #[test]
    fn says_what_was_wrong() {
        assert!(parse_text("--capture").unwrap_err().contains("--capture"));
        assert!(parse_text("--size 640").unwrap_err().contains("960x540"));
        assert!(parse_text("--size 0x10").unwrap_err().contains("960x540"));
        assert!(
            parse_text("--compare a.png")
                .unwrap_err()
                .contains("--compare")
        );
        assert!(
            parse_text("--tolerance 300")
                .unwrap_err()
                .contains("0 to 255")
        );
        assert_eq!(parse_text("--help"), Err(String::new()));
    }

    #[cfg(feature = "window")]
    #[test]
    fn reads_a_windows_keys() {
        use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey};

        use super::desktop::modifiers_of;
        use crate::keys::Key;

        assert_eq!(
            key_of(&WinitKey::Named(NamedKey::Escape)),
            Some(Key::Escape)
        );
        assert_eq!(
            key_of(&WinitKey::Named(NamedKey::Space)),
            Some(Key::Character(' '))
        );
        assert_eq!(
            key_of(&WinitKey::Character("u".into())),
            Some(Key::Character('u'))
        );
        assert_eq!(key_of(&WinitKey::Character("ab".into())), None);
        assert_eq!(key_of(&WinitKey::Named(NamedKey::Tab)), None);
        let held = modifiers_of(ModifiersState::SUPER | ModifiersState::SHIFT, true);
        assert!(held.command && held.shift && held.repeat && !held.alt);
    }

    #[cfg(feature = "window")]
    #[test]
    fn reads_every_keys_place_as_the_table_names_it() {
        use winit::keyboard::{KeyCode, NativeKeyCode, PhysicalKey};

        use super::desktop::{code_of, winit_of};
        use crate::keys::Code;

        for &code in Code::ALL {
            let Some(key) = winit_of(code) else {
                assert_eq!(code, Code::Unidentified);
                continue;
            };
            assert_eq!(code_of(&PhysicalKey::Code(key)), code);
            // winit names its codes as the DOM does, the table's names, but for Super.
            let name = format!("{key:?}").replace("Super", "Meta");
            assert_eq!(name, code.name());
        }
        assert_eq!(
            code_of(&PhysicalKey::Code(KeyCode::SuperLeft)),
            Code::MetaLeft
        );
        assert_eq!(
            code_of(&PhysicalKey::Unidentified(NativeKeyCode::Unidentified)),
            Code::Unidentified
        );
        assert_eq!(code_of(&PhysicalKey::Code(KeyCode::Fn)), Code::Unidentified);
    }

    #[cfg(feature = "window")]
    #[test]
    fn shows_each_cursor_as_winits_own() {
        use winit::window::CursorIcon;

        use super::desktop::icon_of;
        use crate::app::Cursor;

        assert_eq!(icon_of(Cursor::Default), Some(CursorIcon::Default));
        assert_eq!(icon_of(Cursor::Pointer), Some(CursorIcon::Pointer));
        assert_eq!(icon_of(Cursor::Grab), Some(CursorIcon::Grab));
        assert_eq!(icon_of(Cursor::Grabbing), Some(CursorIcon::Grabbing));
        assert_eq!(icon_of(Cursor::Hidden), None, "nothing shown");
        assert_eq!(
            Cursor::default(),
            Cursor::Default,
            "the platform's own, unless asked"
        );
    }
}
