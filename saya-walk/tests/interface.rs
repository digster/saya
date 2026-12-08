//! The walk's C interface (the additions plan, checkpoint 3): its header declares exactly what the
//! library exports, its pad numbers are saya-run's, it compiles as C and C++, and its calls work
//! from C's side: a NULL app is an error, not a crash, and a walk started with no layer is walked
//! by a finger on the left half, turned by one on the right, walked by a held key until it's let
//! go (or the app steps back), and walked by a pad's stick. `pnpm check:ios` runs this in the iOS
//! simulator too; elsewhere it runs where the machine has an adapter, and says so and passes where
//! it hasn't.

#![cfg(not(target_arch = "wasm32"))]

use std::ffi::CStr;

use saya_run::{Pad, PadButton};
use saya_walk::ios::*;

const HEADER: &str = include_str!("../ios/include/saya_walk.h");
const SOURCE: &str = include_str!("../src/ios.rs");

/// The names of the walk's functions in `text`, each ending where `after` says: `(` for a C
/// declaration or a Rust function, `,` for an entry in the C runner's macro.
fn names(text: &str, after: char) -> Vec<String> {
    let mut found: Vec<String> = text
        .match_indices("saya_walk_")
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
    // The walk's own functions, and the runner's under the names the macro gives them.
    let mut exported: Vec<String> = names(SOURCE, '(')
        .into_iter()
        .chain(names(SOURCE, ','))
        .collect();
    exported.sort();
    exported.dedup();
    assert_eq!(declared, exported);
    assert_eq!(exported.len(), 13, "{exported:?}");
}

#[test]
fn the_header_numbers_the_ways_of_antialiasing_as_the_library_does() {
    for (name, antialias) in [
        ("MSAA", saya_walk::Antialias::Msaa),
        ("TRAA", saya_walk::Antialias::Traa),
        ("ANTIALIAS_OFF", saya_walk::Antialias::Off),
    ] {
        let number = header_value(&format!("SAYA_WALK_{name}"));
        assert_eq!(antialias_of(number), Some(antialias), "{name}");
    }
    assert_eq!(antialias_of(3), None);
}

/// The value the header gives `name` in its enums (`NAME = 12,`).
fn header_value(name: &str) -> u32 {
    let at = HEADER
        .find(&format!("{name} = "))
        .unwrap_or_else(|| panic!("{name} isn't in the header"));
    HEADER[at + name.len() + 3..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .unwrap()
}

#[test]
fn the_headers_pad_numbers_are_saya_runs() {
    assert_eq!(header_value("SAYA_PAD_BUTTONS") as usize, Pad::BUTTONS);
    assert_eq!(header_value("SAYA_PAD_AXES") as usize, Pad::AXES);
    assert_eq!(header_value("SAYA_PAD_FLAT") as usize, Pad::FLAT);
    for (name, button) in [
        ("SOUTH", PadButton::South),
        ("EAST", PadButton::East),
        ("WEST", PadButton::West),
        ("NORTH", PadButton::North),
        ("LEFT_SHOULDER", PadButton::LeftShoulder),
        ("RIGHT_SHOULDER", PadButton::RightShoulder),
        ("LEFT_TRIGGER", PadButton::LeftTrigger),
        ("RIGHT_TRIGGER", PadButton::RightTrigger),
        ("SELECT", PadButton::Select),
        ("START", PadButton::Start),
        ("LEFT_STICK", PadButton::LeftStick),
        ("RIGHT_STICK", PadButton::RightStick),
        ("UP", PadButton::Up),
        ("DOWN", PadButton::Down),
        ("LEFT", PadButton::Left),
        ("RIGHT", PadButton::Right),
        ("HOME", PadButton::Home),
    ] {
        assert_eq!(
            header_value(&format!("SAYA_PAD_{name}")),
            button as u32,
            "{name}"
        );
    }
}

#[test]
fn the_header_compiles_as_c_and_as_cpp() {
    let include = concat!(env!("CARGO_MANIFEST_DIR"), "/ios/include/saya_walk.h");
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
            "saya_walk.h doesn't compile as {language}"
        );
    }
}

fn last_error() -> String {
    // SAFETY: the library's own text, valid until the next failing call on this thread.
    unsafe { CStr::from_ptr(saya_walk_last_error()) }
        .to_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_null_app_is_an_error_not_a_crash() {
    // SAFETY: NULL is what's being tested; every call takes it.
    unsafe {
        let none = std::ptr::null_mut();
        assert_eq!(saya_walk_frame(none, 0.0), -1);
        assert!(last_error().contains("no app"));
        assert!(!saya_walk_key(none, 0x1A, 'w' as u32, true, 0));
        assert!(!saya_walk_heat(none, 0));
        let mut walker = [0.0f32; 5];
        assert!(!saya_walk_walker(none, walker.as_mut_ptr()));
        saya_walk_touch(none, 0, 1, 0.0, 0.0, 0.0);
        saya_walk_resize(none, 1.0, 1.0, 1.0);
        saya_walk_insets(none, 1.0, 0.0, 1.0, 0.0);
        saya_walk_pads(none, std::ptr::null(), 0);
        saya_walk_active(none, false);
        saya_walk_free_text(std::ptr::null_mut());
        saya_walk_stop(none);
    }
}

/// Where the walker is: their eye's x, y and z, their turn and their pitch.
///
/// # Safety
/// `app` is a live pointer from `saya_walk_start`.
unsafe fn walker(app: *mut saya_run::c::Handle<saya_walk::Walk>) -> [f32; 5] {
    let mut out = [0.0f32; 5];
    // SAFETY: the caller's promise; room for five floats.
    assert!(unsafe { saya_walk_walker(app, out.as_mut_ptr()) });
    out
}

/// How far the walker's eye moved along the floor between two readings.
fn walked(before: [f32; 5], after: [f32; 5]) -> f32 {
    (after[0] - before[0]).hypot(after[2] - before[2])
}

/// `frames` frames at 60 a second from `t`; returns the time after.
///
/// # Safety
/// `app` is a live pointer from `saya_walk_start`.
unsafe fn frames(app: *mut saya_run::c::Handle<saya_walk::Walk>, mut t: f64, frames: u32) -> f64 {
    for _ in 0..frames {
        t += 1.0 / 60.0;
        // SAFETY: the caller's promise.
        assert_eq!(unsafe { saya_walk_frame(app, t) }, 0, "{}", last_error());
    }
    t
}

#[test]
fn a_walk_with_no_layer_is_walked_by_fingers_keys_and_pads() {
    // SAFETY: a NULL layer starts a walk that draws only into captures; the app is used on this
    // thread and stopped at the end.
    unsafe {
        let app = saya_walk_start(std::ptr::null_mut(), 400.0, 300.0, 2.0, false, 0, 1);
        if app.is_null() {
            let why = last_error();
            assert!(
                std::env::var_os("SAYA_REQUIRE_GPU").is_none(),
                "SAYA_REQUIRE_GPU is set, but there's no walk: {why}"
            );
            eprintln!("no GPU here ({why}): the C interface isn't tested on one");
            return;
        }
        let mut t = frames(app, 0.0, 2);
        // The safe area of a phone held upright: accepted, and the walk draws on.
        saya_walk_insets(app, 59.0, 0.0, 34.0, 0.0);

        // A finger on the left half, pushed up the view, walks the walker ahead.
        let start = walker(app);
        saya_walk_touch(app, 0, 1, 100.0, 200.0, t);
        saya_walk_touch(app, 1, 1, 100.0, 140.0, t + 0.01);
        t = frames(app, t, 30);
        saya_walk_touch(app, 2, 1, 100.0, 140.0, t);
        let walked_on = walker(app);
        assert!(walked(start, walked_on) > 0.5, "{start:?} → {walked_on:?}");
        t = frames(app, t, 10);
        assert!(walked(walked_on, walker(app)) < 1e-4, "the finger lifted");

        // One on the right half, dragged right, turns them right: a smaller yaw.
        let before = walker(app);
        saya_walk_touch(app, 0, 2, 300.0, 150.0, t);
        saya_walk_touch(app, 1, 2, 360.0, 150.0, t + 0.01);
        saya_walk_touch(app, 2, 2, 360.0, 150.0, t + 0.02);
        t = frames(app, t, 2);
        let turned = walker(app);
        let change = (turned[3] - before[3])
            .sin()
            .atan2((turned[3] - before[3]).cos());
        assert!(change < -0.05, "{before:?} → {turned:?}");

        // W held (by its place, USB usage 0x1A) walks them; its release stops them.
        assert!(
            saya_walk_key(app, 0x1A, 'w' as u32, true, 0),
            "the walk reads W"
        );
        let held = walker(app);
        t = frames(app, t, 30);
        assert!(walked(held, walker(app)) > 0.5);
        assert!(saya_walk_key(app, 0x1A, 'w' as u32, false, 0));
        let let_go = walker(app);
        t = frames(app, t, 10);
        assert!(walked(let_go, walker(app)) < 1e-4);

        // Held as the app steps back, it's let go there.
        saya_walk_key(app, 0x1A, 'w' as u32, true, 0);
        saya_walk_active(app, false);
        saya_walk_active(app, true);
        let back = walker(app);
        t = frames(app, t, 20);
        assert!(walked(back, walker(app)) < 1e-4, "nothing held came back");

        // A pad's left stick pushed away walks them; pulled out, they stop.
        let mut pad = Pad::at_rest(1);
        pad.axes[1] = -1.0;
        let flat = pad.to_flat();
        let before = walker(app);
        for _ in 0..30 {
            saya_walk_pads(app, flat.as_ptr(), flat.len() as u32);
            t = frames(app, t, 1);
        }
        assert!(walked(before, walker(app)) > 0.5);
        saya_walk_pads(app, std::ptr::null(), 0);
        let pulled = walker(app);
        t = frames(app, t, 10);
        assert!(walked(pulled, walker(app)) < 1e-4);

        // V by its place changes the view, and the walk draws on.
        assert!(saya_walk_key(app, 0x19, 'v' as u32, true, 0));
        frames(app, t, 2);
        assert!(!saya_walk_walker(app, std::ptr::null_mut()));
        assert!(last_error().contains("somewhere to write"));
        saya_walk_stop(app);
    }
}
