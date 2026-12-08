//! The walk's C interface (the additions plan, checkpoint 3): what its iOS app's Swift shell calls
//! (`ios/`), declared in `ios/include/saya_walk.h`, which a test holds to these functions. Made
//! as `saya new` makes a project's from the example's, with the two calls the example leaves out:
//! the safe area (`saya_walk_insets`) and the pads (`saya_walk_pads`), which the walk's shell
//! hands over each frame from the GameController framework.
//!
//! saya-run's C runner does the work: the calls every app has are its own, exported here under the
//! walk's names by `c_interface!`; the start, and where the walker stands, are the walk's. It builds
//! on every platform but a page: a NULL layer starts a walk that draws only into captures, which is
//! how the tests run on Linux and in the iOS simulator. On a phone it's linked as a static library
//! (`ios/Config/build-rust.sh`).

use std::ffi::c_void;

use saya_run::c::{self, Handle};

use crate::{Antialias, Options, Walk};

saya_run::c_interface! {
    Walk;
    last_error: saya_walk_last_error,
    frame: saya_walk_frame,
    resize: saya_walk_resize,
    touch: saya_walk_touch,
    key: saya_walk_key,
    active: saya_walk_active,
    heat: saya_walk_heat,
    free_text: saya_walk_free_text,
    stop: saya_walk_stop,
    insets: saya_walk_insets,
    pads: saya_walk_pads,
}

/// Starts the walk drawing to `layer` (the view's `CAMetalLayer`; NULL to draw only into
/// captures), whose view is `width` × `height` points at `scale` pixels a point, post-processed
/// unless `post` is false, its edges smoothed as `antialias` says ([`antialias_of`]), and
/// `figures` walking its loop (up to 1000). NULL on failure, with the reason in
/// `saya_walk_last_error`.
///
/// # Safety
/// `layer` is NULL or a `CAMetalLayer` that outlives the walk.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn saya_walk_start(
    layer: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    post: bool,
    antialias: u32,
    figures: u32,
) -> *mut Handle<Walk> {
    let view = saya_run::View::new(width, height, scale);
    // SAFETY: the caller's promise for the layer.
    unsafe {
        c::start::<Walk>(layer, view, move || {
            Ok(Options {
                post,
                antialias: antialias_of(antialias)
                    .ok_or_else(|| format!("no way of antialiasing is numbered {antialias}"))?,
                figures: (figures as usize).min(1000),
                ..Options::default()
            })
        })
    }
}

/// The way of smoothing edges the header numbers `number` (`SAYA_WALK_MSAA` 0, `SAYA_WALK_TRAA`
/// 1, `SAYA_WALK_ANTIALIAS_OFF` 2), if it numbers one.
pub fn antialias_of(number: u32) -> Option<Antialias> {
    match number {
        0 => Some(Antialias::Msaa),
        1 => Some(Antialias::Traa),
        2 => Some(Antialias::Off),
        _ => None,
    }
}

/// Where the walker is, into `out` (five floats: their eye's x, y and z, their turn and their look
/// up, radians), for the app's tests to see that a finger walked or turned them. False for a NULL
/// app or `out`.
///
/// # Safety
/// `app` is NULL or a live pointer from `saya_walk_start`; `out` NULL or room for five floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn saya_walk_walker(app: *mut Handle<Walk>, out: *mut f32) -> bool {
    // SAFETY: the caller's promise for `app`.
    unsafe {
        c::with(app, false, |driver| {
            if out.is_null() {
                return Err("saya_walk_walker needs somewhere to write".into());
            }
            let walker = driver.app().walker();
            let eye = walker.eye();
            let values = [eye.x, eye.y, eye.z, walker.yaw(), walker.pitch()];
            // SAFETY: the caller's promise: room for five floats.
            std::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
            Ok(true)
        })
    }
}
