//! The C interface's runner (graphics library plan, checkpoint 3; L9): an [`App`] behind a plain
//! C interface that a phone's shell (Swift on iOS; Kotlin on Android, later) calls. Moved here
//! from Rubirium's iOS library, where the iOS preview plan's checkpoint 1 wrote it.
//!
//! The calls every app has (a frame, a resize, a touch, a key, in front or away, the device's
//! heat, the last error, stop) are written once here, and [`crate::c_interface!`] exports them
//! under a project's own names. A project writes its start (what it starts from differs) with
//! [`start`], and its own calls beside them with [`with`], and keeps its header by hand: the
//! example's `saya_example.h` is the one to copy.
//!
//! What crossing the border needs, kept here so no project gets it wrong:
//!
//! - **Pointers.** An app is handed out as `*mut Handle<A>` and freed by [`stop`]. Every call
//!   checks for NULL, so a shell that calls in the wrong order gets an error, not a crash.
//! - **Panics.** None crosses into the shell's language: each call catches them ([`guarded`]),
//!   and a failing call returns its failure value with the reason in [`last_error`].
//! - **Text.** Read as UTF-8 and copied ([`text`]); text handed out is freed by [`free_text`],
//!   as Rust allocated it.
//! - **The log.** To stderr, which Xcode's console shows.
//! - **The stack.** iOS gives an app's main thread 1 MB, less than building pipelines can need
//!   (naga's WGSL front end recurses through each expression), so a start, and a restart after a
//!   lost device, run on a larger stack switched to on the main thread itself, never on a thread
//!   of their own: they touch the app's layer, which is the main thread's ([`on_large_stack`]).
//! - **A lost device.** The app starts again on a new surface from the same layer, before the
//!   next frame ([`frame`]).
//!
//! On Apple's platforms the layer is a `CAMetalLayer`, drawn to through wgpu's Metal backend.
//! Elsewhere there's no layer to draw to, and a NULL layer starts an app that draws only into
//! captures, so a project's interface tests run on Linux too.

use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Once;

use crate::app::{App, Phase, Pointer, PointerKind, Start};
use crate::drawing::{Insets, View};
use crate::driver::Driver;
use crate::keys::{Code, Key, KeyEvent, Modifiers};
use crate::pads::Pad;
use crate::resolution::Heat;

/// An app as C sees it: opaque, behind a pointer.
pub struct Handle<A: App> {
    /// Boxed, and made on the large stack: an app can be tens of kilobytes, too much to move
    /// about a 1 MB main thread's stack. None once a restart after a lost device failed.
    driver: Option<Box<Driver<A>>>,
    /// The layer it draws to (NULL: captures only), to draw to again after a lost device.
    layer: *mut c_void,
    /// Why the app couldn't start again, said by every call after.
    failed: Option<String>,
}

impl<A: App> Handle<A> {
    /// The running app, or why there's none.
    fn driver(&mut self) -> Result<&mut Driver<A>, String> {
        match &mut self.driver {
            Some(driver) => Ok(driver),
            None => Err(self
                .failed
                .clone()
                .unwrap_or_else(|| "the app isn't running".to_owned())),
        }
    }
}

// ----- errors, text and panics at the border -----

thread_local! {
    /// Why the last failing call on this thread failed ([`last_error`]).
    static LAST_ERROR: RefCell<Option<CString>> = const { RefCell::new(None) };
}

/// Records why a call failed, and logs it.
pub fn fail(message: &str) {
    tracing::error!(target: "saya:c", "{message}");
    // A NUL inside would cut the text short in C.
    let text = CString::new(message.replace('\0', " ")).expect("no NUL left");
    LAST_ERROR.with(|last| *last.borrow_mut() = Some(text));
}

/// Why the last call that failed on this thread failed, or NULL if none has: valid until the next
/// failing call on this thread.
pub fn last_error() -> *const c_char {
    LAST_ERROR.with(|last| {
        last.borrow()
            .as_ref()
            .map_or(std::ptr::null(), |text| text.as_ptr())
    })
}

/// Runs `body`, turning its error or its panic into `fallback` and the reason into
/// [`last_error`]: nothing unwinds into the caller's language.
pub fn guarded<T>(fallback: T, body: impl FnOnce() -> Result<T, String>) -> T {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(value)) => value,
        Ok(Err(message)) => {
            fail(&message);
            fallback
        }
        Err(panic) => {
            let why = panic
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "no message".to_owned());
            fail(&format!("the library panicked: {why}"));
            fallback
        }
    }
}

/// The UTF-8 text at `ptr`, named `what` in the error.
///
/// # Safety
/// `ptr` is NULL or a NUL-terminated string that lives for the call.
pub unsafe fn text<'a>(ptr: *const c_char, what: &str) -> Result<&'a str, String> {
    if ptr.is_null() {
        return Err(format!("no {what} was given"));
    }
    // SAFETY: the caller's promise, above.
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|_| format!("the {what} isn't UTF-8"))
}

/// Text for C to hold, freed with [`free_text`]; NULL (and the reason in [`last_error`]) if it
/// holds a NUL.
pub fn text_out(text: String) -> Result<*mut c_char, String> {
    CString::new(text)
        .map(CString::into_raw)
        .map_err(|e| e.to_string())
}

/// Frees text [`text_out`] gave. NULL does nothing.
///
/// # Safety
/// `text` is NULL or text [`text_out`] gave that hasn't been freed.
pub unsafe fn free_text(text: *mut c_char) {
    if !text.is_null() {
        // SAFETY: the caller's promise: `CString::into_raw` made it.
        drop(unsafe { CString::from_raw(text) });
    }
}

/// The library's log, to stderr, once. Another subscriber may already be set (a test's, a
/// host's); then that one has it.
pub fn start_log() {
    static LOG: Once = Once::new();
    LOG.call_once(|| {
        let _ = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .with_writer(std::io::stderr)
            .with_ansi(false)
            .try_init();
    });
}

// ----- the stack -----

/// The stack heavy calls run on: 8 MB, what a Mac's main thread has. A start built Rubirium's
/// pipelines in about 1.1 MB in a Debug build and about 450 KB in a release one (measured on a Mac
/// with threads of each size, 19 November 2026), before UIKit's own frames below it.
pub const WORK_STACK: usize = 8 << 20;

/// Runs `work` to its end on a fresh stack of [`WORK_STACK`], switched to on the calling thread
/// (stacker: the stack is mapped, with a guard page, and unmapped after). A panic inside comes
/// back out here, where [`guarded`] turns it into the call's failure.
///
/// On the calling thread, not one of its own, because the work touches the app's `CAMetalLayer`
/// (a start configures its surface) and that belongs to the shell's main thread. Setting a
/// layer's properties opens Core Animation's transaction on whichever thread does it. The main
/// thread's run loop commits its own; a thread without one commits it as it ends, which lays out
/// UIKit's windows from that thread, and iOS 26 stops the app with an exception for it (the walk
/// on an iPad, whose view takes the keyboard: the additions plan, checkpoint 12). So nothing here
/// leaves the main thread, and anything a start touches is touched where UIKit expects.
pub fn on_large_stack<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    stacker::grow(WORK_STACK, work)
}

// ----- the surface -----

/// A new instance, and a surface on `layer` (none for NULL), at `view`. Made on the thread that
/// owns the layer, the shell's main thread.
///
/// # Safety
/// `layer` is NULL or a `CAMetalLayer` that outlives what draws to it.
unsafe fn start_on(layer: *mut c_void, view: View) -> Result<Start, String> {
    let instance = wgpu::Instance::default();
    let surface = if layer.is_null() {
        None
    } else {
        // SAFETY: the caller's promise for the layer.
        Some(unsafe { surface_from_layer(&instance, layer) }?)
    };
    Ok(Start {
        instance,
        surface,
        view,
    })
}

/// The surface on a shell's `CAMetalLayer`.
///
/// # Safety
/// `layer` is a `CAMetalLayer` that outlives the surface.
#[cfg(target_vendor = "apple")]
unsafe fn surface_from_layer(
    instance: &wgpu::Instance,
    layer: *mut c_void,
) -> Result<wgpu::Surface<'static>, String> {
    // SAFETY: the caller's promise, above; wgpu checks the layer is a CAMetalLayer.
    unsafe { instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer)) }
        .map_err(|e| format!("no surface from the Metal layer: {e}"))
}

/// Off Apple's platforms there's no Metal layer to draw to.
#[cfg(not(target_vendor = "apple"))]
unsafe fn surface_from_layer(
    _: &wgpu::Instance,
    _: *mut c_void,
) -> Result<wgpu::Surface<'static>, String> {
    Err("a Metal layer is drawn to only on Apple's platforms".into())
}

// ----- the calls -----

/// The handle behind `handle`, or the reason in [`last_error`] for a NULL one.
///
/// # Safety
/// `handle` is NULL or a pointer [`start`] gave that [`stop`] hasn't freed.
unsafe fn handle_mut<'a, A: App>(handle: *mut Handle<A>) -> Option<&'a mut Handle<A>> {
    // SAFETY: the caller's promise, above.
    let handle = unsafe { handle.as_mut() };
    if handle.is_none() {
        fail("no app: its start failed or wasn't called, or its stop already freed it");
    }
    handle
}

/// Runs `body` on the running app behind `handle`: a project's own calls (its actions, its
/// numbers for a readout) go through this. NULL, a failed restart, an error or a panic give
/// `fallback`, with the reason in [`last_error`].
///
/// # Safety
/// `handle` is NULL or a live pointer from [`start`], used by one thread.
pub unsafe fn with<A: App, T>(
    handle: *mut Handle<A>,
    fallback: T,
    body: impl FnOnce(&mut Driver<A>) -> Result<T, String>,
) -> T {
    // SAFETY: the caller's promise.
    let Some(handle) = (unsafe { handle_mut(handle) }) else {
        return fallback;
    };
    guarded(fallback, || body(handle.driver()?))
}

/// Starts `A` drawing to `layer` (a `CAMetalLayer`; NULL to draw only into captures), whose view
/// is `view`, from the setup `setup` makes. The setup is made and the app started on the large
/// stack, and every pipeline is built before it returns. NULL on failure, with the reason in
/// [`last_error`].
///
/// # Safety
/// `layer` is NULL or a `CAMetalLayer` that outlives the app.
pub unsafe fn start<A>(
    layer: *mut c_void,
    view: View,
    setup: impl FnOnce() -> Result<A::Setup, String>,
) -> *mut Handle<A>
where
    A: App,
{
    start_log();
    guarded(std::ptr::null_mut(), || {
        // The surface is made here, the rest on a large stack: all on the thread that owns the
        // layer.
        // SAFETY: the caller's promise for the layer.
        let start = unsafe { start_on(layer, view) }?;
        let driver = on_large_stack(move || {
            let setup = setup()?;
            pollster::block_on(Driver::<A>::start(start, setup)).map(Box::new)
        })?;
        Ok(Box::into_raw(Box::new(Handle {
            driver: Some(driver),
            layer,
            failed: None,
        })))
    })
}

/// Advances to `seconds` and draws a frame: 1 when it was the first on screen (lift the launch
/// cover), 0 otherwise, and -1 if it failed. A lost device starts the app again first.
///
/// # Safety
/// `handle` is NULL or a live pointer from [`start`], whose layer still lives.
pub unsafe fn frame<A: App>(handle: *mut Handle<A>, seconds: f64) -> i32 {
    // SAFETY: the caller's promise.
    let Some(handle) = (unsafe { handle_mut(handle) }) else {
        return -1;
    };
    guarded(-1, || {
        if handle.driver.as_ref().is_some_and(|driver| driver.lost()) {
            // SAFETY: the caller's promise for the layer.
            unsafe { restart(handle) }?;
        }
        let drawn = handle.driver()?.frame(seconds)?;
        Ok(i32::from(drawn.first))
    })
}

/// The app behind `handle` started again on a new surface after its device was lost. On
/// failure, every later call says why.
///
/// # Safety
/// `handle.layer` is NULL or a `CAMetalLayer` that still lives.
unsafe fn restart<A: App>(handle: &mut Handle<A>) -> Result<(), String> {
    let driver = handle.driver.take().expect("checked by the caller");
    // SAFETY: the caller's promise for the layer.
    let start = unsafe { start_on(handle.layer, driver.view()) };
    // Unboxed on the large stack, as the app is made there.
    let restarted = start.and_then(|start| {
        on_large_stack(move || {
            let driver = *driver;
            pollster::block_on(driver.restarted(|_| Ok(start))).map(Box::new)
        })
    });
    match restarted {
        Ok(driver) => {
            handle.driver = Some(driver);
            Ok(())
        }
        Err(error) => {
            let why =
                format!("the GPU's device was lost, and the app couldn't start again: {error}");
            handle.failed = Some(why.clone());
            Err(why)
        }
    }
}

/// The view changed size or scale (a rotation, a new screen). Its insets stay as [`insets`] last
/// gave them.
///
/// # Safety
/// `handle` is NULL or a live pointer from [`start`].
pub unsafe fn resize<A: App>(handle: *mut Handle<A>, width: f32, height: f32, scale: f32) {
    // SAFETY: the caller's promise.
    unsafe {
        with(handle, (), |driver| {
            let insets = driver.view().insets;
            driver.resize(View {
                insets,
                ..View::new(width, height, scale)
            });
            Ok(())
        });
    }
}

/// How far in from each edge, in points, the view is clear of the phone's notch, corners and home
/// bar (UIKit's `safeAreaInsets`): the app is resized with them.
///
/// # Safety
/// `handle` is NULL or a live pointer from [`start`].
pub unsafe fn insets<A: App>(handle: *mut Handle<A>, top: f32, right: f32, bottom: f32, left: f32) {
    // SAFETY: the caller's promise.
    unsafe {
        with(handle, (), |driver| {
            let insets = Insets::clean(top, right, bottom, left);
            if insets != driver.view().insets {
                driver.resize(View {
                    insets,
                    ..driver.view()
                });
            }
            Ok(())
        });
    }
}

/// The connected pads, before a frame: `count` numbers at `values`, [`Pad::FLAT`] for each pad
/// ([`Pad::from_flat`]); none (NULL or 0) once the last is pulled out.
///
/// # Safety
/// `handle` is NULL or a live pointer from [`start`]; `values` is NULL or `count` numbers that live
/// for the call.
pub unsafe fn pads<A: App>(handle: *mut Handle<A>, values: *const f32, count: u32) {
    // SAFETY: the caller's promise.
    unsafe {
        with(handle, (), |driver| {
            let pads = if values.is_null() || count == 0 {
                Vec::new()
            } else {
                // SAFETY: the caller's promise for `values`.
                Pad::from_flat(std::slice::from_raw_parts(values, count as usize))
            };
            driver.pads(&pads);
            Ok(())
        });
    }
}

/// A touch, by an id the shell keeps for it from its start to its end or cancel, in `phase` (0
/// began, 1 moved, 2 ended, 3 cancelled) at (`x`, `y`) points.
///
/// # Safety
/// `handle` is NULL or a live pointer from [`start`].
pub unsafe fn touch<A: App>(
    handle: *mut Handle<A>,
    phase: i32,
    id: i32,
    x: f32,
    y: f32,
    seconds: f64,
) {
    // SAFETY: the caller's promise.
    unsafe {
        with(handle, (), |driver| {
            let phase = Phase::from_code(phase).ok_or_else(|| {
                format!("touch phase {phase} is none of began, moved, ended, cancelled")
            })?;
            let pointer = Pointer {
                id,
                kind: PointerKind::Touch,
                button: 0,
                x,
                y,
                time_sec: seconds,
                modifiers: Modifiers::default(),
            };
            driver.app_mut().pointer(phase, pointer);
            Ok(())
        });
    }
}

/// A key on an attached keyboard went down (`down`) or up: `code` its USB HID usage (UIKit's
/// `UIKey.keyCode`), `key` the character it types (13 Return, 8 or 127 Backspace, 27 Escape; 0
/// for none, as for an arrow or Shift), `modifiers` [`Modifiers::from_bits`]'s bits. Whether the
/// app did anything with it.
///
/// # Safety
/// `handle` is NULL or a live pointer from [`start`].
pub unsafe fn key<A: App>(
    handle: *mut Handle<A>,
    code: u32,
    key: u32,
    down: bool,
    modifiers: u32,
) -> bool {
    // SAFETY: the caller's promise.
    unsafe {
        with(handle, false, |driver| {
            let key = char::from_u32(key)
                .filter(|&c| c != '\0')
                .map(Key::from_char);
            Ok(driver.key(KeyEvent {
                code: Code::from_usage(code),
                key,
                down,
                modifiers: Modifiers::from_bits(modifiers),
            }))
        })
    }
}

/// The app is stepping back (false: to the background, a call coming in) or has returned.
///
/// # Safety
/// `handle` is NULL or a live pointer from [`start`].
pub unsafe fn active<A: App>(handle: *mut Handle<A>, active: bool) {
    // SAFETY: the caller's promise.
    unsafe {
        with(handle, (), |driver| {
            driver.set_active(active);
            Ok(())
        });
    }
}

/// The device's heat changed: one of iOS's thermal states, 0 nominal to 3 critical. False for a
/// code that isn't one.
///
/// # Safety
/// `handle` is NULL or a live pointer from [`start`].
pub unsafe fn heat<A: App>(handle: *mut Handle<A>, code: i32) -> bool {
    // SAFETY: the caller's promise.
    unsafe {
        with(handle, false, |driver| {
            let heat = Heat::from_code(code).ok_or_else(|| {
                format!("heat {code} isn't one: 0 nominal, 1 fair, 2 serious, 3 critical")
            })?;
            driver.set_heat(heat);
            Ok(true)
        })
    }
}

/// Ends the app and frees it. NULL does nothing.
///
/// # Safety
/// `handle` is NULL or a live pointer from [`start`], not used again after.
pub unsafe fn stop<A: App>(handle: *mut Handle<A>) {
    if !handle.is_null() {
        guarded((), || {
            // SAFETY: the caller's promise: `start` boxed it.
            drop(unsafe { Box::from_raw(handle) });
            Ok(())
        });
    }
}

/// Exports the calls every app has, for `$app`, under a project's own names: what its header
/// declares. A project writes its start and its own calls beside them. The last two, a phone's
/// safe area and its pads (the additions plan, checkpoint 2), are a project's to leave out.
///
/// ```ignore
/// saya_run::c_interface! {
///     Example;
///     last_error: saya_example_last_error,
///     frame: saya_example_frame,
///     resize: saya_example_resize,
///     touch: saya_example_touch,
///     key: saya_example_key,
///     active: saya_example_active,
///     heat: saya_example_heat,
///     free_text: saya_example_free_text,
///     stop: saya_example_stop,
///     insets: saya_example_insets,
///     pads: saya_example_pads,
/// }
/// ```
#[macro_export]
macro_rules! c_interface {
    (
        $app:ty;
        last_error: $last_error:ident,
        frame: $frame:ident,
        resize: $resize:ident,
        touch: $touch:ident,
        key: $key:ident,
        active: $active:ident,
        heat: $heat:ident,
        free_text: $free_text:ident,
        stop: $stop:ident
        $(, insets: $insets:ident)?
        $(, pads: $pads:ident)? $(,)?
    ) => {
        /// Why the last call that failed on this thread failed, or NULL if none has.
        #[unsafe(no_mangle)]
        pub extern "C" fn $last_error() -> *const ::std::ffi::c_char {
            $crate::c::last_error()
        }

        /// Advances and draws a frame: 1 the first on screen, 0 otherwise, -1 on failure.
        ///
        /// # Safety
        /// `app` is NULL or a live pointer from the start, whose layer still lives.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $frame(app: *mut $crate::c::Handle<$app>, seconds: f64) -> i32 {
            // SAFETY: the caller's promise.
            unsafe { $crate::c::frame(app, seconds) }
        }

        /// The view changed size or scale.
        ///
        /// # Safety
        /// `app` is NULL or a live pointer from the start.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $resize(
            app: *mut $crate::c::Handle<$app>,
            width: f32,
            height: f32,
            scale: f32,
        ) {
            // SAFETY: the caller's promise.
            unsafe { $crate::c::resize(app, width, height, scale) }
        }

        /// A touch in a phase (0 began, 1 moved, 2 ended, 3 cancelled).
        ///
        /// # Safety
        /// `app` is NULL or a live pointer from the start.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $touch(
            app: *mut $crate::c::Handle<$app>,
            phase: i32,
            id: i32,
            x: f32,
            y: f32,
            seconds: f64,
        ) {
            // SAFETY: the caller's promise.
            unsafe { $crate::c::touch(app, phase, id, x, y, seconds) }
        }

        /// A key went down or up: its USB usage, the character it types (0 for none), and
        /// what's held. Whether it did anything.
        ///
        /// # Safety
        /// `app` is NULL or a live pointer from the start.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $key(
            app: *mut $crate::c::Handle<$app>,
            code: u32,
            key: u32,
            down: bool,
            modifiers: u32,
        ) -> bool {
            // SAFETY: the caller's promise.
            unsafe { $crate::c::key(app, code, key, down, modifiers) }
        }

        /// The app stepping back (false) or returned.
        ///
        /// # Safety
        /// `app` is NULL or a live pointer from the start.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $active(app: *mut $crate::c::Handle<$app>, active: bool) {
            // SAFETY: the caller's promise.
            unsafe { $crate::c::active(app, active) }
        }

        /// The device's heat: false for a code that isn't one.
        ///
        /// # Safety
        /// `app` is NULL or a live pointer from the start.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $heat(app: *mut $crate::c::Handle<$app>, heat: i32) -> bool {
            // SAFETY: the caller's promise.
            unsafe { $crate::c::heat(app, heat) }
        }

        /// Frees text the library gave. NULL does nothing.
        ///
        /// # Safety
        /// `text` is NULL or text the library gave that hasn't been freed.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $free_text(text: *mut ::std::ffi::c_char) {
            // SAFETY: the caller's promise.
            unsafe { $crate::c::free_text(text) }
        }

        /// Ends the app and frees it. NULL does nothing.
        ///
        /// # Safety
        /// `app` is NULL or a live pointer from the start, not used again after.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $stop(app: *mut $crate::c::Handle<$app>) {
            // SAFETY: the caller's promise.
            unsafe { $crate::c::stop(app) }
        }

        $(
            /// The safe area: how far in from each edge, in points, the view is clear.
            ///
            /// # Safety
            /// `app` is NULL or a live pointer from the start.
            #[unsafe(no_mangle)]
            pub unsafe extern "C" fn $insets(
                app: *mut $crate::c::Handle<$app>,
                top: f32,
                right: f32,
                bottom: f32,
                left: f32,
            ) {
                // SAFETY: the caller's promise.
                unsafe { $crate::c::insets(app, top, right, bottom, left) }
            }
        )?

        $(
            /// The connected pads, before a frame: `count` numbers, 22 for each pad (its id, 17
            /// buttons, 4 axes); none once the last is pulled out.
            ///
            /// # Safety
            /// `app` is NULL or a live pointer from the start; `values` NULL or `count` numbers.
            #[unsafe(no_mangle)]
            pub unsafe extern "C" fn $pads(
                app: *mut $crate::c::Handle<$app>,
                values: *const f32,
                count: u32,
            ) {
                // SAFETY: the caller's promise.
                unsafe { $crate::c::pads(app, values, count) }
            }
        )?
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The work runs on the thread that called it: on iOS the shell's main thread, which owns the
    /// app's `CAMetalLayer`. A start configures the surface, which sets the layer's properties,
    /// and that opens Core Animation's transaction on the thread doing it. On the main thread its
    /// run loop commits it. On a thread of its own (as the work once ran) the transaction was
    /// committed as that thread ended, laying out UIKit's windows off the main thread, which iOS
    /// 26 stops with an exception: the walk on an iPad, the additions plan's checkpoint 12.
    #[test]
    fn the_work_runs_on_the_calling_thread() {
        let caller = std::thread::current().id();
        let worker = on_large_stack(|| Ok(std::thread::current().id())).expect("no error");
        assert_eq!(worker, caller, "the work ran on another thread");
    }

    /// Recursion far deeper than the calling thread's stack fits inside the work: at least 1 MB of
    /// frames (more in a debug build, which copies each frame's array) called from a thread of
    /// 256 KB, as a start's pipelines need more than iOS's 1 MB main thread.
    #[test]
    fn the_work_has_a_large_stack() {
        /// Uses at least 4 KB of stack in each of `depth` frames, and adds after the call, so it
        /// can't become a loop.
        fn deep(depth: u32) -> u64 {
            let frame = std::hint::black_box([u8::try_from(depth % 251).expect("small"); 4096]);
            if depth == 0 {
                0
            } else {
                deep(depth - 1) + u64::from(frame[depth as usize % 4096])
            }
        }
        let expected: u64 = (1..=256_u32).map(|depth| u64::from(depth % 251)).sum();
        let total = std::thread::Builder::new()
            .stack_size(256 << 10)
            .spawn(|| on_large_stack(|| Ok(deep(256))))
            .expect("a thread")
            .join()
            .expect("no panic")
            .expect("no error");
        assert_eq!(total, expected);
    }

    /// A panic inside the work comes back out of the call, where [`guarded`] turns it into the
    /// call's failure.
    #[test]
    fn a_panic_in_the_work_comes_back_out() {
        let failed = guarded(-1, || on_large_stack(|| panic!("inside the work")));
        assert_eq!(failed, -1);
        let why = LAST_ERROR
            .with(|last| last.borrow().clone())
            .expect("a reason");
        assert_eq!(
            why.to_str().expect("UTF-8"),
            "the library panicked: inside the work"
        );
    }
}
