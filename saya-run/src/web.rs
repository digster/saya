//! The page's runner (graphics library plan, checkpoint 3; L8): an [`App`] in a browser with
//! WebGPU, as a WebAssembly module a page's script drives.
//!
//! [`crate::web_app!`] makes the module's bindings for a project's app: a class with a start on a
//! canvas, a frame, a resize, pointers, the wheel, a pinch, keys, in front or away, a capture,
//! whether the device was lost and a restart. The page's script (the example's `web/runner.js`)
//! does the rest: the canvas's size, the DOM's events turned into those calls, and the animation
//! frames. A project adds bindings of its own to the same class in another `#[wasm_bindgen] impl`,
//! reaching its app through [`Page::with_app`].
//!
//! A page whose device is lost (a tab the browser dropped, a GPU reset, or a headless browser's
//! software GPU, which loses one whenever a frame reaches a canvas) asks the same object to start
//! again ([`Page::restart`]): the app carries over what it can ([`App::setup_again`]) onto a new
//! device on the same canvas. The browser may have no adapter to give for a moment after a loss,
//! so a restart that fails keeps what it would start from, and the script tries again.
//!
//! The functions here are what the macro's bindings call, kept out of it so they're checked once
//! when this crate builds.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

pub use js_sys;
pub use wasm_bindgen;
use wasm_bindgen::prelude::*;
pub use wasm_bindgen_futures;
pub use web_sys;

use crate::app::{App, Phase, Pointer, PointerKind, Start, WheelMode};
use crate::drawing::{Insets, View};
use crate::driver::{Driver, Restart};
use crate::keys::{Code, Key, KeyEvent, Modifiers};
use crate::pads::Pad;

/// What an app tells the page's runner about itself.
pub trait WebApp: App {
    /// The program's name, which its messages in the console start with.
    const NAME: &'static str;

    /// The setup from the page's address: its query string without the `?` (`post=off&view=1,2,3`).
    /// An app whose page makes its setup itself and starts it with [`Page::start_with`] (the
    /// macro's `own start` form) leaves this as it is.
    fn setup(query: &str) -> Result<Self::Setup, String> {
        let _ = query;
        Err(format!(
            "{} starts from its page's own setup, not the address",
            Self::NAME
        ))
    }
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(message: &str);
    #[wasm_bindgen(js_namespace = console, js_name = warn)]
    fn console_warn(message: &str);
    #[wasm_bindgen(js_namespace = console, js_name = info)]
    fn console_info(message: &str);
    #[wasm_bindgen(js_namespace = console, js_name = debug)]
    fn console_debug(message: &str);
}

/// Rust's panics as errors in the browser's console, rather than a bare "unreachable executed".
fn report_panics(name: &'static str) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::panic::set_hook(Box::new(move |info| {
            console_error(&format!("{name} panicked: {info}"));
        }));
    });
}

/// The program's log (`tracing`'s events, saya's and the project's) in the browser's console at
/// [`crate::log::DEFAULT_LEVEL`] and above, each by its level's call (an error as
/// `console.error`, a warning as `console.warn`), so a warning no longer goes nowhere. A project
/// that set its own subscriber before starting keeps it.
fn report_logs(name: &'static str) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let lines = crate::log::Lines::new(name, crate::log::DEFAULT_LEVEL, |level, line| {
            if level == tracing::Level::ERROR {
                console_error(line);
            } else if level == tracing::Level::WARN {
                console_warn(line);
            } else if level == tracing::Level::INFO {
                console_info(line);
            } else {
                console_debug(line);
            }
        });
        // Taken already: the page set its own first, and keeps it.
        let _ = tracing::subscriber::set_global_default(lines);
    });
}

/// An error as JavaScript throws it.
pub fn js_error(error: impl std::fmt::Display) -> JsError {
    JsError::new(&error.to_string())
}

/// Where the page's app is: running, or being started again after its device was lost.
enum Held<A: App> {
    Running(Driver<A>),
    Restarting(Restart<A>),
    /// For the moment a restart takes it out to start.
    Gone,
}

/// The app on one canvas, as the macro's class holds it: shared, so a restart can run while the
/// page's script keeps the same object, and every binding takes `&self`.
pub struct Page<A: App> {
    held: Rc<RefCell<Held<A>>>,
    /// The canvas, to draw to again after a lost device; none offscreen.
    canvas: Option<web_sys::HtmlCanvasElement>,
}

impl<A: WebApp> Page<A> {
    /// Starts `A` on `canvas` (with `offscreen`, drawing only into captures: a headless
    /// browser's software WebGPU loses its device once a frame is shown on a canvas), at a view
    /// `width` × `height` CSS pixels at `scale` device pixels each, from the page's query string.
    pub async fn start(
        canvas: web_sys::HtmlCanvasElement,
        view: View,
        offscreen: bool,
        query: &str,
    ) -> Result<Self, JsError> {
        report_panics(A::NAME);
        let setup = A::setup(query.trim_start_matches('?')).map_err(js_error)?;
        Self::start_with(canvas, view, offscreen, setup).await
    }

    /// Starts `A` from a setup its page made, for an app that starts from more than the address
    /// (Rubirium's lab, over the world its page made first): the macro's `own start` form leaves
    /// the class's `start` to the project, which calls this.
    pub async fn start_with(
        canvas: web_sys::HtmlCanvasElement,
        view: View,
        offscreen: bool,
        setup: A::Setup,
    ) -> Result<Self, JsError> {
        report_panics(A::NAME);
        report_logs(A::NAME);
        let canvas = (!offscreen).then_some(canvas);
        let driver = Driver::<A>::start(start_on(canvas.as_ref(), view)?, setup)
            .await
            .map_err(js_error)?;
        report_gpu_errors(&driver);
        Ok(Self {
            held: Rc::new(RefCell::new(Held::Running(driver))),
            canvas,
        })
    }
}

impl<A: App> Page<A> {
    /// `body` on the running driver; `None` while it starts again.
    pub fn with_driver<T>(&self, body: impl FnOnce(&mut Driver<A>) -> T) -> Option<T> {
        match &mut *self.held.borrow_mut() {
            Held::Running(driver) => Some(body(driver)),
            _ => None,
        }
    }

    /// `body` on the running app, for a project's own bindings; `None` while it starts again.
    pub fn with_app<T>(&self, body: impl FnOnce(&A) -> T) -> Option<T> {
        self.with_driver(|driver| body(driver.app()))
    }

    /// `body` on the running app, to change it; `None` while it starts again.
    pub fn with_app_mut<T>(&self, body: impl FnOnce(&mut A) -> T) -> Option<T> {
        self.with_driver(|driver| body(driver.app_mut()))
    }

    /// A frame at `now_sec`: whether it was the first on screen. None while it starts again.
    pub fn frame(&self, now_sec: f64) -> Result<bool, JsError> {
        self.with_driver(|driver| driver.frame(now_sec))
            .transpose()
            .map(|drawn| drawn.is_some_and(|drawn| drawn.first))
            .map_err(js_error)
    }

    /// The view as the page last gave it, running or starting again; none for the moment a
    /// restart takes the app out.
    pub fn view(&self) -> Option<View> {
        match &*self.held.borrow() {
            Held::Running(driver) => Some(driver.view()),
            Held::Restarting(restart) => Some(restart.view()),
            Held::Gone => None,
        }
    }

    /// The view changed; one that changes while the app starts again is the one it starts at.
    pub fn resize(&self, view: View) {
        match &mut *self.held.borrow_mut() {
            Held::Running(driver) => driver.resize(view),
            Held::Restarting(restart) => restart.resize(view),
            Held::Gone => {}
        }
    }

    /// Whether the app's device was lost (or a restart is still to be tried): call
    /// [`Page::restart`].
    pub fn lost(&self) -> bool {
        match &*self.held.borrow() {
            Held::Running(driver) => driver.lost(),
            Held::Restarting(_) => true,
            Held::Gone => false,
        }
    }

    /// Starts the app again after its device was lost, on a new device on the same canvas, from
    /// what it carried over: a promise that settles once it's running, or fails with why (then
    /// call it again: what it starts from is kept). Calls meanwhile find no app.
    pub fn restart(&self) -> js_sys::Promise {
        let held = Rc::clone(&self.held);
        let canvas = self.canvas.clone();
        wasm_bindgen_futures::future_to_promise(async move {
            let restart = match std::mem::replace(&mut *held.borrow_mut(), Held::Gone) {
                Held::Running(driver) => driver.into_restart(),
                Held::Restarting(restart) => restart,
                Held::Gone => return Err(js_error("a restart is already under way").into()),
            };
            let started = match start_on(canvas.as_ref(), restart.view()) {
                Ok(start) => restart.start(start).await.map_err(js_error),
                Err(error) => Err(error),
            };
            match started {
                Ok(driver) => {
                    report_gpu_errors(&driver);
                    *held.borrow_mut() = Held::Running(driver);
                    Ok(JsValue::UNDEFINED)
                }
                Err(error) => {
                    *held.borrow_mut() = Held::Restarting(restart);
                    Err(error.into())
                }
            }
        })
    }

    /// How many times the app has been started again.
    pub fn restarts(&self) -> u32 {
        self.with_driver(|driver| driver.restarts()).unwrap_or(0)
    }
}

/// What the GPU refuses, in the console rather than only in the browser's GPU log.
fn report_gpu_errors<A: App>(driver: &Driver<A>) {
    driver
        .app()
        .device()
        .on_uncaptured_error(Arc::new(|error: wgpu::Error| {
            console_error(&format!("the GPU refused: {error}"));
        }));
}

/// A new instance, and a surface on `canvas` (none offscreen), at `view`.
fn start_on(canvas: Option<&web_sys::HtmlCanvasElement>, view: View) -> Result<Start, JsError> {
    let instance = wgpu::Instance::default();
    let surface = match canvas {
        Some(canvas) => Some(surface_on(&instance, canvas.clone())?),
        None => None,
    };
    Ok(Start {
        instance,
        surface,
        view,
    })
}

/// The surface on a page's canvas.
#[cfg(target_arch = "wasm32")]
fn surface_on(
    instance: &wgpu::Instance,
    canvas: web_sys::HtmlCanvasElement,
) -> Result<wgpu::Surface<'static>, JsError> {
    instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
        .map_err(js_error)
}

/// Outside a browser there's no canvas to draw to (the module builds natively for its tests).
#[cfg(not(target_arch = "wasm32"))]
fn surface_on(
    _: &wgpu::Instance,
    _: web_sys::HtmlCanvasElement,
) -> Result<wgpu::Surface<'static>, JsError> {
    Err(JsError::new("a canvas is drawn to only in a browser"))
}

/// A pointer event as the page passes it: `phase` 0 down, 1 move, 2 up, 3 cancel; `kind` the
/// DOM's `pointerType`; `modifiers` [`Modifiers::from_bits`]'s bits.
#[allow(clippy::too_many_arguments)]
pub fn pointer<A: App>(
    page: &Page<A>,
    phase: u8,
    id: i32,
    kind: &str,
    button: i16,
    x: f32,
    y: f32,
    time_sec: f64,
    modifiers: u32,
) -> Result<(), JsError> {
    let phase = Phase::from_code(i32::from(phase))
        .ok_or_else(|| JsError::new(&format!("pointer phase {phase} is none of 0 to 3")))?;
    let pointer = Pointer {
        id,
        kind: PointerKind::from_name(kind),
        button,
        x,
        y,
        time_sec,
        modifiers: Modifiers::from_bits(modifiers),
    };
    page.with_app_mut(|app| app.pointer(phase, pointer));
    Ok(())
}

/// A wheel as the page passes it: the DOM's `deltaY` and `deltaMode`, and whether Ctrl was held
/// (a trackpad's pinch in most browsers).
pub fn wheel<A: App>(page: &Page<A>, delta_y: f32, mode: u32, pinch: bool) {
    page.with_app_mut(|app| app.wheel(delta_y, WheelMode::from_dom(mode), pinch));
}

/// The view is `width` × `height` CSS pixels at `scale` from now on, its insets as
/// [`insets`] last gave them.
pub fn resize<A: App>(page: &Page<A>, width: f32, height: f32, scale: f32) {
    let insets = page.view().map_or(Insets::NONE, |view| view.insets);
    page.resize(View {
        insets,
        ..View::new(width, height, scale)
    });
}

/// How far in from each of the canvas's edges, in CSS pixels, the screen is clear (a page's
/// `env(safe-area-inset-*)` over the canvas): the app is resized with them when they change.
pub fn insets<A: App>(page: &Page<A>, top: f32, right: f32, bottom: f32, left: f32) {
    let insets = Insets::clean(top, right, bottom, left);
    if let Some(view) = page.view().filter(|view| view.insets != insets) {
        page.resize(View { insets, ..view });
    }
}

/// What a key prints as the DOM's `KeyboardEvent.key` names it, or `None` for one no app is told
/// of (an arrow, Shift, a function key: their place is the event's code).
pub fn key_of(name: &str) -> Option<Key> {
    match name {
        "Escape" => Some(Key::Escape),
        "Enter" => Some(Key::Enter),
        "Backspace" => Some(Key::Backspace),
        other => {
            let mut chars = other.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Some(Key::Character(c)),
                _ => None,
            }
        }
    }
}

/// A key went down or up: its place as the DOM's `KeyboardEvent.code` names it, what it prints as
/// its `key` does, and what's held. Whether the app did anything with it.
pub fn key<A: App>(page: &Page<A>, code: &str, key: &str, down: bool, modifiers: u32) -> bool {
    let event = KeyEvent {
        code: Code::from_name(code),
        key: key_of(key),
        down,
        modifiers: Modifiers::from_bits(modifiers),
    };
    page.with_driver(|driver| driver.key(event))
        .unwrap_or(false)
}

/// The page lost the keyboard (the window blurred): every key the app holds is released.
pub fn blur<A: App>(page: &Page<A>) {
    page.with_driver(|driver| driver.release_keys());
}

/// The connected pads, flat ([`Pad::from_flat`]), as the page's script reads them before a frame.
pub fn pads<A: App>(page: &Page<A>, values: &[f32]) {
    let pads = Pad::from_flat(values);
    page.with_driver(|driver| driver.pads(&pads));
}

/// A frame drawn off screen and read back: a promise of its RGBA bytes, top row first.
pub fn capture<A: App>(
    page: &Page<A>,
    width: u32,
    height: u32,
) -> Result<js_sys::Promise, JsError> {
    let read = page
        .with_app_mut(|app| app.capture(width, height))
        .ok_or_else(|| js_error("the app is starting again"))?
        .map_err(js_error)?;
    Ok(wasm_bindgen_futures::future_to_promise(async move {
        let image = read.await.map_err(|e| JsValue::from(js_error(e)))?;
        Ok(js_sys::Uint8Array::from(image.rgba.as_slice()).into())
    }))
}

/// Makes a page's bindings for `$app`, a [`WebApp`], as the class `$name`: what the page's script
/// calls. Its `page()` is the [`Page`] behind it, which a project's own bindings reach the app
/// through.
///
/// ```ignore
/// saya_run::web_app!(WebExample, Example);
/// ```
///
/// With `own start` the class has no `start` of its own: the project writes one, in another
/// `#[wasm_bindgen] impl`, that makes the app's setup from what its page passes, starts it with
/// [`Page::start_with`] and wraps the page with `from_page` (Rubirium's lab, started over the
/// world its page made).
///
/// ```ignore
/// saya_run::web_app!(LabApp, Lab, own start);
/// ```
// rustfmt doesn't settle on this macro: each run indents the attributes inside it further.
#[rustfmt::skip]
#[macro_export]
macro_rules! web_app {
    ($name:ident, $app:ty) => {
        $crate::web_app!(@class $name, $app);

        #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(
            wasm_bindgen = $crate::web::wasm_bindgen,
            wasm_bindgen_futures = $crate::web::wasm_bindgen_futures,
            js_sys = $crate::web::js_sys
        )]
        impl $name {
            /// Starts the app on `canvas`, its view `width` × `height` CSS pixels at `scale`
            /// device pixels each; with `offscreen`, drawing only into captures; set up from the
            /// page's query string.
            pub async fn start(
                canvas: $crate::web::web_sys::HtmlCanvasElement,
                width: f32,
                height: f32,
                scale: f32,
                offscreen: bool,
                query: ::std::string::String,
            ) -> ::std::result::Result<$name, $crate::web::wasm_bindgen::JsError> {
                let view = $crate::View::new(width, height, scale);
                $crate::web::Page::<$app>::start(canvas, view, offscreen, &query)
                    .await
                    .map(|page| $name { page })
            }
        }
    };
    ($name:ident, $app:ty, own start) => {
        $crate::web_app!(@class $name, $app);
    };
    (@class $name:ident, $app:ty) => {
        /// The app on one canvas. Free it from JavaScript with `free()` when the page is done
        /// with it.
        #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(
            wasm_bindgen = $crate::web::wasm_bindgen,
            wasm_bindgen_futures = $crate::web::wasm_bindgen_futures,
            js_sys = $crate::web::js_sys
        )]
        pub struct $name {
            page: $crate::web::Page<$app>,
        }

        #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(
            wasm_bindgen = $crate::web::wasm_bindgen,
            wasm_bindgen_futures = $crate::web::wasm_bindgen_futures,
            js_sys = $crate::web::js_sys
        )]
        impl $name {
            /// Advances to `nowSec` (seconds on the page's clock) and draws a frame: whether it
            /// was the first on screen. Nothing while the app starts again.
            pub fn frame(
                &self,
                #[wasm_bindgen(js_name = nowSec)] now_sec: f64,
            ) -> ::std::result::Result<bool, $crate::web::wasm_bindgen::JsError> {
                self.page.frame(now_sec)
            }

            /// The view is `width` × `height` CSS pixels at `scale` from now on.
            pub fn resize(&self, width: f32, height: f32, scale: f32) {
                $crate::web::resize(&self.page, width, height, scale);
            }

            /// How far in from each of the canvas's edges, in CSS pixels, the screen is clear.
            pub fn insets(&self, top: f32, right: f32, bottom: f32, left: f32) {
                $crate::web::insets(&self.page, top, right, bottom, left);
            }

            /// A pointer: `phase` 0 down, 1 move, 2 up, 3 cancel; `kind` the DOM's
            /// `pointerType`; `button` its `button`; `modifiers` 1 Shift, 2 Ctrl or Meta, 4 Alt.
            #[allow(clippy::too_many_arguments)]
            pub fn pointer(
                &self,
                phase: u8,
                id: i32,
                kind: &str,
                button: i16,
                x: f32,
                y: f32,
                #[wasm_bindgen(js_name = timeSec)] time_sec: f64,
                modifiers: u32,
            ) -> ::std::result::Result<(), $crate::web::wasm_bindgen::JsError> {
                $crate::web::pointer(
                    &self.page, phase, id, kind, button, x, y, time_sec, modifiers,
                )
            }

            /// A wheel: the DOM's `deltaY` and `deltaMode`; `pinch` when Ctrl was held.
            pub fn wheel(
                &self,
                #[wasm_bindgen(js_name = deltaY)] delta_y: f32,
                #[wasm_bindgen(js_name = deltaMode)] delta_mode: u32,
                pinch: bool,
            ) {
                $crate::web::wheel(&self.page, delta_y, delta_mode, pinch);
            }

            /// A trackpad's pinch as a share of the distance (Safari's gesture scale, less 1).
            pub fn magnify(&self, delta: f32) {
                self.page
                    .with_app_mut(|app| $crate::App::magnify(app, delta));
            }

            /// A key went down (`down`) or up: the DOM's `KeyboardEvent.code` and `key`, and
            /// what's held (the pointer's bits, and 8 when it repeats). Whether the app did
            /// anything with it.
            pub fn key(&self, code: &str, key: &str, down: bool, modifiers: u32) -> bool {
                $crate::web::key(&self.page, code, key, down, modifiers)
            }

            /// The page lost the keyboard: every key the app holds is released.
            pub fn blur(&self) {
                $crate::web::blur(&self.page);
            }

            /// Whether the app wants the mouse held for looking round (pointer lock).
            #[wasm_bindgen(js_name = pointerLock)]
            pub fn pointer_lock(&self) -> bool {
                self.page
                    .with_app(|app| $crate::App::pointer_lock(app))
                    .unwrap_or(false)
            }

            /// The page took the mouse's hold (true) or lost it.
            pub fn locked(&self, locked: bool) {
                self.page
                    .with_app_mut(|app| $crate::App::locked(app, locked));
            }

            /// The held mouse moved: the DOM's `movementX` and `movementY`.
            pub fn motion(&self, dx: f32, dy: f32) {
                self.page
                    .with_app_mut(|app| $crate::App::motion(app, dx, dy));
            }

            /// Whether the app wants the whole screen.
            pub fn fullscreen(&self) -> bool {
                self.page
                    .with_app(|app| $crate::App::fullscreen(app))
                    .unwrap_or(false)
            }

            /// The connected pads, flat: 22 numbers each (its index, 17 buttons, 4 axes), in
            /// the standard layout; none once the last is gone.
            pub fn pads(&self, values: &[f32]) {
                $crate::web::pads(&self.page, values);
            }

            /// The page was hidden (false) or shown again.
            #[wasm_bindgen(js_name = setActive)]
            pub fn set_active(&self, active: bool) {
                self.page.with_driver(|driver| driver.set_active(active));
            }

            /// A frame drawn into a texture and read back: a promise of its RGBA bytes, top row
            /// first.
            pub fn capture(
                &self,
                width: u32,
                height: u32,
            ) -> ::std::result::Result<
                $crate::web::js_sys::Promise,
                $crate::web::wasm_bindgen::JsError,
            > {
                $crate::web::capture(&self.page, width, height)
            }

            /// Whether the app's device was lost: call `restart()`.
            pub fn lost(&self) -> bool {
                self.page.lost()
            }

            /// Starts the app again on a new device, carrying over what it can: a promise that
            /// settles once it runs, or fails with why (call it again).
            pub fn restart(&self) -> $crate::web::js_sys::Promise {
                self.page.restart()
            }

            /// How many times the app has been started again.
            pub fn restarts(&self) -> u32 {
                self.page.restarts()
            }
        }

        impl $name {
            /// The page behind the class, for a project's own bindings.
            #[allow(dead_code)]
            pub fn page(&self) -> &$crate::web::Page<$app> {
                &self.page
            }

            /// The class round a page a project's own `start` made ([`Page::start_with`]).
            #[allow(dead_code)]
            pub fn from_page(page: $crate::web::Page<$app>) -> Self {
                Self { page }
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_doms_keys() {
        assert_eq!(key_of("Escape"), Some(Key::Escape));
        assert_eq!(key_of("Enter"), Some(Key::Enter));
        assert_eq!(key_of(" "), Some(Key::Character(' ')));
        assert_eq!(key_of("u"), Some(Key::Character('u')));
        assert_eq!(key_of("ArrowUp"), None);
        assert_eq!(key_of("Shift"), None);
        assert_eq!(key_of(""), None);
    }
}
