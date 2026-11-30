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
//! [`Pointer`]s in points, the wheel and a trackpad's pinch, keys as [`Key`]s, the window hidden
//! (minimised, or behind others) as the app going away. It asks for a frame each time the last
//! was drawn while the app is in front, closes on an Escape the app leaves alone or when a frame
//! says so, and starts the app again on a new surface if its device is lost.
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
    let view = View {
        width: size.0 as f32,
        height: size.1 as f32,
        scale: 1.0,
    };
    let start = Start {
        instance: wgpu::Instance::default(),
        surface: None,
        view,
    };
    pollster::block_on(Driver::start(start, setup))
}

fn check<A: WindowApp>(setup: A::Setup) -> Result<(), String> {
    let (width, height) = A::CHECK_SIZE;
    let mut driver = headless::<A>(setup, A::CHECK_SIZE)?;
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
        ElementState, KeyEvent, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent,
    };
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey};
    use winit::window::{CursorIcon, Window, WindowId};

    use super::{MOUSE_ID, WindowApp};
    use crate::app::{Cursor, Phase, Pointer, PointerKind, Start, WheelMode};
    use crate::drawing::View;
    use crate::driver::Driver;
    use crate::keys::{Key, Modifiers};

    /// winit's cursor for what the app asks the pointer to show.
    pub(super) fn icon_of(cursor: Cursor) -> CursorIcon {
        match cursor {
            Cursor::Default => CursorIcon::Default,
            Cursor::Pointer => CursorIcon::Pointer,
            Cursor::Grab => CursorIcon::Grab,
            Cursor::Grabbing => CursorIcon::Grabbing,
        }
    }

    /// The window's view: its size in logical pixels at its scale.
    fn view_of(window: &Window) -> View {
        let scale = window.scale_factor() as f32;
        let inner = window.inner_size();
        View {
            width: inner.width as f32 / scale,
            height: inner.height as f32 / scale,
            scale,
        }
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

    /// A window's key as an app reads it, or `None` for a key no app is told of.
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
                WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
                WindowEvent::CursorMoved { position, .. } => {
                    self.cursor = (position.x as f32 / scale, position.y as f32 / scale);
                    let at = pointer(MOUSE_ID, PointerKind::Mouse, 0, self.cursor, self.modifiers);
                    driver.app_mut().pointer(Phase::Move, at);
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
                    driver.app_mut().pointer(phase, at);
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
                        KeyEvent {
                            logical_key,
                            state: ElementState::Pressed,
                            repeat,
                            ..
                        },
                    ..
                } => {
                    let Some(key) = key_of(&logical_key) else {
                        return;
                    };
                    let held = modifiers_of(self.modifiers, repeat);
                    // An Escape the app has no use for closes the window.
                    if !driver.app_mut().key(key, held) && key == Key::Escape {
                        event_loop.exit();
                    }
                }
                WindowEvent::RedrawRequested => {
                    if driver.lost() {
                        self.restart(event_loop);
                    }
                    let Some(driver) = self.driver.as_mut() else {
                        return;
                    };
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

        /// After each batch of events and frames: the window's cursor follows what the app asks
        /// for, set only when that changes.
        fn about_to_wait(&mut self, _: &ActiveEventLoop) {
            let (Some(window), Some(driver)) = (&self.window, &self.driver) else {
                return;
            };
            let wanted = driver.app().cursor();
            if wanted != self.shown {
                window.set_cursor(icon_of(wanted));
                self.shown = wanted;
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
    fn shows_each_cursor_as_winits_own() {
        use winit::window::CursorIcon;

        use super::desktop::icon_of;
        use crate::app::Cursor;

        assert_eq!(icon_of(Cursor::Default), CursorIcon::Default);
        assert_eq!(icon_of(Cursor::Pointer), CursorIcon::Pointer);
        assert_eq!(icon_of(Cursor::Grab), CursorIcon::Grab);
        assert_eq!(icon_of(Cursor::Grabbing), CursorIcon::Grabbing);
        assert_eq!(
            Cursor::default(),
            Cursor::Default,
            "the platform's own, unless asked"
        );
    }
}
