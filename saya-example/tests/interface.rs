//! The example's C interface (graphics library plan, checkpoint 3): its header declares exactly
//! what the library exports, compiles as C and C++, and its calls work from C's side: a NULL app
//! is an error, not a crash, and an example started with no layer draws, says where its camera is
//! and stops. `pnpm check:ios` runs this in the iOS simulator too; elsewhere it runs where the
//! machine has an adapter, and says so and passes where it hasn't.

#![cfg(not(target_arch = "wasm32"))]

use std::ffi::CStr;

use saya_example::ios::*;

const HEADER: &str = include_str!("../ios/include/saya_example.h");
const SOURCE: &str = include_str!("../src/ios.rs");

/// The names of the example's functions in `text`, each ending where `after` says: `(` for a C
/// declaration or a Rust function, `,` for an entry in the C runner's macro.
fn names(text: &str, after: char) -> Vec<String> {
    let mut found: Vec<String> = text
        .match_indices("saya_example_")
        .filter_map(|(at, _)| {
            let name: String = text[at..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            let before_ok = at == 0
                || !text[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            (before_ok && text[at + name.len()..].starts_with(after)).then_some(name)
        })
        .collect();
    found.sort();
    found.dedup();
    found
}

#[test]
fn the_header_declares_exactly_what_the_library_exports() {
    let declared = names(HEADER, '(');
    // The example's own functions, and the runner's under the names the macro gives them.
    let mut exported: Vec<String> = names(SOURCE, '(')
        .into_iter()
        .chain(names(SOURCE, ','))
        .collect();
    exported.sort();
    exported.dedup();
    assert_eq!(declared, exported);
    assert_eq!(exported.len(), 11, "{exported:?}");
}

#[test]
fn the_header_compiles_as_c_and_as_cpp() {
    let include = concat!(env!("CARGO_MANIFEST_DIR"), "/ios/include/saya_example.h");
    for language in ["c", "c++"] {
        let Ok(status) = std::process::Command::new("cc")
            .args(["-fsyntax-only", "-Wall", "-Werror", "-x", language, include])
            .status()
        else {
            eprintln!("no C compiler here: the header isn't compiled");
            return;
        };
        assert!(
            status.success(),
            "saya_example.h doesn't compile as {language}"
        );
    }
}

fn last_error() -> String {
    // SAFETY: the library's own text, valid until the next failing call on this thread.
    unsafe { CStr::from_ptr(saya_example_last_error()) }
        .to_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_null_app_is_an_error_not_a_crash() {
    // SAFETY: NULL is what's being tested; every call takes it.
    unsafe {
        let none = std::ptr::null_mut();
        assert_eq!(saya_example_frame(none, 0.0), -1);
        assert!(last_error().contains("no app"));
        assert!(!saya_example_key(none, 0x15, 'r' as u32, true, 0));
        assert!(!saya_example_heat(none, 0));
        let mut eye = [0.0f32; 3];
        assert!(!saya_example_eye(none, eye.as_mut_ptr()));
        saya_example_touch(none, 0, 1, 0.0, 0.0, 0.0);
        saya_example_resize(none, 1.0, 1.0, 1.0);
        saya_example_active(none, false);
        saya_example_free_text(std::ptr::null_mut());
        saya_example_stop(none);
    }
}

#[test]
fn an_example_with_no_layer_draws_moves_and_stops() {
    // SAFETY: a NULL layer starts an example that draws only into captures; the app is used on
    // this thread and stopped at the end.
    unsafe {
        let app = saya_example_start(std::ptr::null_mut(), 320.0, 200.0, 2.0, true);
        if app.is_null() {
            let why = last_error();
            assert!(
                std::env::var_os("SAYA_REQUIRE_GPU").is_none(),
                "SAYA_REQUIRE_GPU is set, but there's no example: {why}"
            );
            eprintln!("no GPU here ({why}): the C interface isn't tested on one");
            return;
        }
        // With no layer nothing is shown, so no frame is the first on screen.
        assert_eq!(saya_example_frame(app, 0.0), 0);
        let mut before = [0.0f32; 3];
        assert!(saya_example_eye(app, before.as_mut_ptr()));
        // One finger drags across the view: the camera orbits.
        saya_example_touch(app, 0, 5, 100.0, 100.0, 0.01);
        saya_example_touch(app, 1, 5, 220.0, 110.0, 0.02);
        saya_example_touch(app, 2, 5, 220.0, 110.0, 0.03);
        assert_eq!(saya_example_frame(app, 0.5), 0);
        let mut after = [0.0f32; 3];
        assert!(saya_example_eye(app, after.as_mut_ptr()));
        assert_ne!(before, after, "the drag orbited the camera");
        assert!(!saya_example_eye(app, std::ptr::null_mut()));
        assert!(last_error().contains("somewhere to write"));
        // A bad phase or heat says why and leaves the example running.
        saya_example_touch(app, 7, 5, 0.0, 0.0, 0.6);
        assert!(last_error().contains("touch phase 7"));
        assert!(saya_example_heat(app, 3));
        assert!(!saya_example_heat(app, 9));
        assert!(
            !saya_example_key(app, 0x1B, 'x' as u32, true, 0),
            "the example has no keys"
        );
        assert!(!saya_example_key(app, 0x1B, 0, false, 0));
        saya_example_resize(app, 200.0, 320.0, 3.0);
        saya_example_active(app, false);
        saya_example_active(app, true);
        assert_eq!(saya_example_frame(app, 1.0), 0);
        saya_example_stop(app);
    }
}
