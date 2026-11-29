//! The example's C interface (graphics library plan, checkpoint 3): what its iOS app's Swift
//! shell calls (`ios/`), declared in `ios/include/saya_example.h`, which a test holds to these
//! functions.
//!
//! saya-run's C runner does the work: the calls every app has are its own, exported here under
//! the example's names by `c_interface!`, and the start is the example's, since what an app starts
//! from is its own (here, only whether to post-process). It builds on every platform but a page:
//! a NULL layer starts an example that draws only into captures, which is how the tests run on
//! Linux and in the iOS simulator. On a phone it's linked as a static library
//! (`ios/build-rust.sh`).

use std::ffi::c_void;

use saya_run::c::{self, Handle};

use crate::{Example, Options};

saya_run::c_interface! {
    Example;
    last_error: saya_example_last_error,
    frame: saya_example_frame,
    resize: saya_example_resize,
    touch: saya_example_touch,
    key: saya_example_key,
    active: saya_example_active,
    heat: saya_example_heat,
    free_text: saya_example_free_text,
    stop: saya_example_stop,
}

/// Starts the example drawing to `layer` (the view's `CAMetalLayer`; NULL to draw only into
/// captures), whose view is `width` × `height` points at `scale` pixels a point, post-processed
/// unless `post` is false. NULL on failure, with the reason in `saya_example_last_error`.
///
/// # Safety
/// `layer` is NULL or a `CAMetalLayer` that outlives the example.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn saya_example_start(
    layer: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    post: bool,
) -> *mut Handle<Example> {
    let view = saya_run::View {
        width,
        height,
        scale,
    };
    // SAFETY: the caller's promise for the layer.
    unsafe {
        c::start::<Example>(layer, view, move || {
            Ok(Options {
                post,
                ..Options::default()
            })
        })
    }
}

/// Where the camera is, into `out` (three floats: x, y and z), for the app's tests to see a drag
/// moved it. False for a NULL app or `out`.
///
/// # Safety
/// `app` is NULL or a live pointer from `saya_example_start`; `out` NULL or room for three floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn saya_example_eye(app: *mut Handle<Example>, out: *mut f32) -> bool {
    // SAFETY: the caller's promise for `app`.
    unsafe {
        c::with(app, false, |driver| {
            if out.is_null() {
                return Err("saya_example_eye needs somewhere to write".into());
            }
            let eye = driver.app().camera().eye().to_array();
            // SAFETY: the caller's promise: room for three floats.
            std::ptr::copy_nonoverlapping(eye.as_ptr(), out, 3);
            Ok(true)
        })
    }
}
