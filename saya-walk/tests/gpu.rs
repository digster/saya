//! The walk drawn on a real device (the additions plan, checkpoint 2): from the opening place the
//! box, the floor and the sky are where they should be, with the post-processing and without;
//! steered through saya-run's driver as every runner holds it, a key held walks the walker ahead
//! and its release stops them, the held mouse turns them, a pad's stick walks them, and a lost
//! device starts the walk again where they stood. Runs where the machine has an adapter (a Mac, or
//! Linux's lavapipe on Vulkan); elsewhere it says so and passes, so look for "no GPU here" in a run
//! that should have drawn.
#![cfg(not(target_arch = "wasm32"))]

use glam::Vec3;
use saya_run::window::WindowApp;
use saya_run::{App, Code, Driver, Key, KeyEvent, Modifiers, Pad, Start, View};
use saya_walk::{Image, Options, Walk};

const SIZE: (u32, u32) = (480, 300);

/// The walk run by saya-run's driver with no screen, if this machine has a GPU.
fn driven(options: Options) -> Option<Driver<Walk>> {
    let start = Start {
        instance: wgpu::Instance::default(),
        surface: None,
        view: View::new(SIZE.0 as f32, SIZE.1 as f32, 1.0),
    };
    match pollster::block_on(Driver::<Walk>::start(start, options)) {
        Ok(driver) => Some(driver),
        Err(error) => {
            eprintln!("no GPU here ({error}): the walk isn't drawn");
            None
        }
    }
}

fn capture(driver: &mut Driver<Walk>) -> Image {
    driver.capture_blocking(SIZE.0, SIZE.1).expect("a capture")
}

/// `seconds` of frames at 60 a second from `t`; returns the time after.
fn frames(driver: &mut Driver<Walk>, mut t: f64, seconds: f64) -> f64 {
    for _ in 0..(seconds * 60.0).round() as u32 {
        t += 1.0 / 60.0;
        driver.frame(t).expect("a frame");
    }
    t
}

fn key(code: Code, down: bool) -> KeyEvent {
    KeyEvent {
        down,
        ..KeyEvent::press(code, Some(Key::Character('w')), Modifiers::default())
    }
}

#[test]
fn from_the_opening_place_the_box_the_floor_and_the_sky_are_where_they_should_be() {
    for post in [true, false] {
        let Some(mut driver) = driven(Options {
            post,
            ..Options::default()
        }) else {
            return;
        };
        assert_eq!(driver.app().post_processing(), post);
        let image = capture(&mut driver);
        // The same judgement as `--check`.
        let seen = driver.app().check(&image);
        assert!(seen.is_ok(), "{seen:?}");
        assert!(image.rgba.chunks_exact(4).all(|p| p[3] == 255));
    }
}

#[test]
fn a_held_key_walks_the_walker_ahead_and_its_release_stops_them() {
    let Some(mut driver) = driven(Options::default()) else {
        return;
    };
    let t = frames(&mut driver, 0.0, 0.1);
    let start = driver.app().walker().position();
    let ahead = driver.app().walker().forward() * Vec3::new(1.0, 0.0, 1.0);
    assert!(driver.key(key(Code::KeyW, true)), "the walk reads W");
    let t = frames(&mut driver, t, 1.0);
    assert!(driver.key(key(Code::KeyW, false)));
    let walked = driver.app().walker().position() - start;
    // About a second at walking speed, straight ahead along the floor.
    assert!(
        (walked.length() - saya_walk::look::WALK_SPEED).abs() < 0.3,
        "{walked}"
    );
    assert!(walked.normalize().dot(ahead.normalize()) > 0.99);
    // Released, the walker stops where they are.
    let stopped = driver.app().walker().position();
    frames(&mut driver, t, 0.5);
    assert_eq!(driver.app().walker().position(), stopped);
    // And the frame moved with them: the box's face, nearer now, is still orange where it falls;
    // the floor point the opening check reads is behind them.
    let image = capture(&mut driver);
    let face = driver
        .app()
        .to_pixels(Vec3::new(0.1, 0.5, 0.5), (image.width, image.height));
    let orange = image.pixel(face.x as u32, face.y as u32);
    assert!(orange[0] > orange[2] + 40, "{orange:?}");
    assert!(
        driver
            .app()
            .check(&image)
            .unwrap_err()
            .contains("isn't in the frame")
    );
}

#[test]
fn a_key_held_as_the_walk_goes_away_doesnt_walk_on_by_itself() {
    let Some(mut driver) = driven(Options::default()) else {
        return;
    };
    driver.key(key(Code::KeyW, true));
    let t = frames(&mut driver, 0.0, 0.2);
    driver.set_active(false);
    driver.set_active(true);
    let there = driver.app().walker().position();
    frames(&mut driver, t, 0.5);
    assert_eq!(driver.app().walker().position(), there);
}

#[test]
fn the_held_mouse_turns_the_walker_and_a_pads_stick_walks_them() {
    let Some(mut driver) = driven(Options::default()) else {
        return;
    };
    let yaw = driver.app().walker().yaw();
    driver.app_mut().locked(true);
    driver.app_mut().motion(100.0, 0.0);
    let t = frames(&mut driver, 0.0, 0.05);
    let turned = driver.app().walker().yaw();
    let expected = (yaw - 100.0 * saya_walk::look::MOUSE_TURN).rem_euclid(std::f32::consts::TAU);
    assert!((turned - expected).abs() < 1e-4, "{yaw} then {turned}");

    let mut pad = Pad::at_rest(0);
    pad.axes[1] = -1.0; // the left stick pushed away: ahead
    let before = driver.app().walker().position();
    for _ in 0..30 {
        driver.pads(&[pad]);
        driver.frame(t + 0.5).expect("a frame");
    }
    driver.pads(&[]);
    let walked = driver.app().walker().position() - before;
    assert!(walked.length() > 0.1, "the stick walked them: {walked}");
}

#[test]
fn f_asks_for_the_whole_screen_and_again_stops_asking() {
    let Some(mut driver) = driven(Options::default()) else {
        return;
    };
    assert!(!driver.app().fullscreen());
    assert!(driver.key(KeyEvent::press(Code::KeyF, None, Modifiers::default())));
    driver.key(KeyEvent::release(Code::KeyF));
    assert!(driver.app().fullscreen());
    driver.key(KeyEvent::press(Code::KeyF, None, Modifiers::default()));
    assert!(!driver.app().fullscreen());
    assert!(
        driver.app().pointer_lock(),
        "the walk always wants the mouse held"
    );
}

#[test]
fn a_lost_device_starts_the_walk_again_where_the_walker_stood() {
    let Some(mut driver) = driven(Options::default()) else {
        return;
    };
    driver.key(key(Code::KeyW, true));
    driver.app_mut().motion(-80.0, 20.0);
    let t = frames(&mut driver, 0.0, 0.7);
    driver.key(key(Code::KeyW, false));
    let before = *driver.app().walker();

    driver.app().device().destroy();
    let _ = driver
        .app()
        .device()
        .poll(wgpu::PollType::wait_indefinitely());
    assert!(driver.lost());
    let mut driver = pollster::block_on(driver.restarted(|view| {
        Ok(Start {
            instance: wgpu::Instance::default(),
            surface: None,
            view,
        })
    }))
    .expect("started again");
    frames(&mut driver, t, 0.2);
    let after = driver.app().walker();
    assert!((after.eye() - before.eye()).length() < 1e-4);
    assert!((after.yaw() - before.yaw()).abs() < 1e-5);
    assert!((after.pitch() - before.pitch()).abs() < 1e-5);
    assert_eq!(driver.restarts(), 1);
}
