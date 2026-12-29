//! The example drawn on a real device (graphics library plan, checkpoints 1 and 2): a frame read
//! back shows the orange box, its floor lit, its shadow where the sun puts it, and the sky behind,
//! with the post-processing and without. Runs where the machine has an adapter (a Mac, or Linux's
//! lavapipe on Vulkan); elsewhere it says so and passes, so look for "no GPU here" in a run that
//! should have drawn.
//!
//! Native only: it blocks on the GPU's futures, which a browser can't.
#![cfg(not(target_arch = "wasm32"))]

use glam::Vec3;
use saya_example::{Example, Image, Options};

const SIZE: (u32, u32) = (480, 300);

/// The example with no screen, if this machine has a GPU.
fn example(size: (u32, u32), options: Options) -> Option<Example> {
    match pollster::block_on(Example::new(
        wgpu::Instance::default(),
        None,
        size,
        1.0,
        options,
    )) {
        Ok(example) => Some(example),
        Err(error) => {
            eprintln!("no GPU here ({error}): the example isn't drawn");
            None
        }
    }
}

fn capture(example: &mut Example, size: (u32, u32)) -> Image {
    let read = example
        .capture(size.0, size.1)
        .expect("a capture is recorded");
    example.wait_for_gpu();
    pollster::block_on(read).expect("the frame reads back")
}

/// The pixel world point `p` lands on.
fn at(example: &Example, image: &Image, p: Vec3) -> [u8; 4] {
    let px = example.to_pixels(p, (image.width, image.height));
    image.pixel(px.x as u32, px.y as u32)
}

fn brightness(rgba: [u8; 4]) -> u32 {
    u32::from(rgba[0]) + u32::from(rgba[1]) + u32::from(rgba[2])
}

/// A point on the floor inside the box's shadow: the sun's ray through a point of the box's top,
/// past its side, where the camera sees it.
fn in_the_shadow() -> Vec3 {
    let sun = Example::sun();
    let top = Vec3::new(0.25, 1.0, -0.25);
    top - sun * (top.y / sun.y)
}

/// The box orange, the floor lit, its shadow dark, the sky blue and nothing left transparent.
fn expect_the_scene(example: &Example, image: &Image) {
    let top = at(example, image, Vec3::new(0.0, 1.0, 0.0));
    assert!(top[0] > top[2] + 40, "the box's top is orange, not {top:?}");
    let lit = at(example, image, Vec3::new(-1.5, 0.0, 1.5));
    let shadowed = at(example, image, in_the_shadow());
    assert!(brightness(lit) > 120, "the floor is lit: {lit:?}");
    // At least a fifth darker on screen, after AgX has compressed the difference.
    assert!(
        brightness(shadowed) * 10 < brightness(lit) * 8,
        "the box's shadow darkens the floor: {shadowed:?} in shadow, {lit:?} in the light"
    );
    let sky = image.pixel(image.width / 2, 2);
    assert!(sky[2] > sky[0] && sky[2] > 60, "the sky is blue: {sky:?}");
    assert!(image.rgba.chunks_exact(4).all(|p| p[3] == 255));
}

#[test]
fn the_box_its_shadow_and_the_sky_with_the_post_processing() {
    let Some(mut example) = example(SIZE, Options::default()) else {
        return;
    };
    assert!(example.post_processing());
    let image = capture(&mut example, SIZE);
    expect_the_scene(&example, &image);
}

#[test]
fn the_same_scene_without_the_post_processing() {
    let Some(mut example) = example(
        SIZE,
        Options {
            post: false,
            ..Options::default()
        },
    ) else {
        return;
    };
    assert!(!example.post_processing());
    let image = capture(&mut example, SIZE);
    expect_the_scene(&example, &image);
}

#[test]
fn the_same_frame_twice_is_the_same_pixels() {
    let Some(mut example) = example(SIZE, Options::default()) else {
        return;
    };
    let first = capture(&mut example, SIZE);
    let again = capture(&mut example, SIZE);
    assert_eq!(first, again);
}

/// The frame's own first and last pixels are shaded as the ones beside them: the occlusion once
/// found no normal there (its one neighbour was the pixel itself) and drew a black line round
/// every frame.
#[test]
fn the_occlusion_leaves_no_line_round_the_frame() {
    let Some(mut example) = example(SIZE, Options::default()) else {
        return;
    };
    let image = capture(&mut example, SIZE);
    let (w, h) = SIZE;
    // Along the floor, which fills the lower part of the frame's sides and all of its last row.
    let sides = (h * 3 / 4..h - 8)
        .step_by(7)
        .flat_map(|y| [([0, y], [6, y]), ([w - 1, y], [w - 7, y])]);
    let below = (8..w - 8).step_by(11).map(|x| ([x, h - 1], [x, h - 7]));
    for (edge, inside) in sides.chain(below) {
        let [e, i] = [edge, inside].map(|[x, y]| brightness(image.pixel(x, y)));
        assert!(
            e.abs_diff(i) < 60,
            "the edge at {edge:?} is {e}, and {i} a little way in"
        );
    }
}

#[test]
fn a_capture_of_another_size_draws_the_same_scene() {
    let Some(mut example) = example(SIZE, Options::default()) else {
        return;
    };
    let small = (240, 150);
    let image = capture(&mut example, small);
    assert_eq!((image.width, image.height), small);
    let top = at(&example, &image, Vec3::new(0.0, 1.0, 0.0));
    assert!(top[0] > top[2] + 40, "the box's top is orange, not {top:?}");
}

#[test]
fn looking_toward_the_sun_shows_its_disc_glowing() {
    // From low on the far side of the box, the sun stands in the frame.
    let away = -Example::sun();
    let Some(mut example) = example(
        SIZE,
        Options {
            look_from: Some([away.x, -0.04, away.z]),
            ..Options::default()
        },
    ) else {
        return;
    };
    let image = capture(&mut example, SIZE);
    let sun = example.to_pixels(Example::sun() * 1000.0, (image.width, image.height));
    assert!(
        (0.0..image.width as f32).contains(&sun.x) && (0.0..image.height as f32).contains(&sun.y),
        "the sun is in the frame at {sun}"
    );
    let disc = image.pixel(sun.x as u32, sun.y as u32);
    assert!(
        brightness(disc) > 700,
        "the sun's disc is near white: {disc:?}"
    );
}

/// The example run by saya-run's driver, as every runner holds it, with no screen.
fn driven(view: saya_run::View) -> Option<saya_run::Driver<Example>> {
    let start = saya_run::Start {
        instance: wgpu::Instance::default(),
        surface: None,
        view,
    };
    match pollster::block_on(saya_run::Driver::<Example>::start(
        start,
        Options::default(),
    )) {
        Ok(driver) => Some(driver),
        Err(error) => {
            eprintln!("no GPU here ({error}): the example isn't driven");
            None
        }
    }
}

/// Frames until the camera has come to rest, from `t` seconds on; returns the time after.
fn settle(driver: &mut saya_run::Driver<Example>, mut t: f64) -> f64 {
    for _ in 0..600 {
        t += 1.0 / 60.0;
        driver.frame(t).expect("a frame");
    }
    t
}

#[test]
fn a_lost_device_starts_the_example_again_where_its_camera_stood() {
    use saya_run::{App, Modifiers, Phase, Pointer, PointerKind, View, WheelMode};

    let view = View::new(480.0, 300.0, 1.0);
    let Some(mut driver) = driven(view) else {
        return;
    };
    let opening = driver.app().camera().eye();
    // A drag across the view, then the wheel pulling back: a camera nowhere near its opening.
    let pointer = |x: f32, time_sec: f64| Pointer {
        id: 1,
        kind: PointerKind::Mouse,
        button: 0,
        x,
        y: 150.0,
        time_sec,
        modifiers: Modifiers::default(),
    };
    let app = driver.app_mut();
    app.pointer(Phase::Down, pointer(200.0, 0.0));
    app.pointer(Phase::Move, pointer(260.0, 0.05));
    app.pointer(Phase::Move, pointer(330.0, 0.1));
    app.pointer(Phase::Up, pointer(330.0, 0.15));
    app.wheel(600.0, WheelMode::Pixel, false);
    let t = settle(&mut driver, 0.0);
    let before = driver.app().camera().eye();
    assert!((before - opening).length() > 0.5, "the camera moved");

    // The device lost, and the example started again from what it carried over.
    driver.app().device().destroy();
    let _ = driver
        .app()
        .device()
        .poll(wgpu::PollType::wait_indefinitely());
    assert!(driver.lost());
    let mut driver = pollster::block_on(driver.restarted(|view| {
        Ok(saya_run::Start {
            instance: wgpu::Instance::default(),
            surface: None,
            view,
        })
    }))
    .expect("started again");
    settle(&mut driver, t);
    let after = driver.app().camera().eye();
    assert!(
        (after - before).length() < 1e-3,
        "the camera stands where it stood: {before} then {after}"
    );
    assert_eq!(driver.restarts(), 1);
    // And it draws: the box is still orange in a capture.
    let image = driver.capture_blocking(480, 300).expect("a capture");
    let top = at(driver.app(), &image, Vec3::new(0.0, 1.0, 0.0));
    assert!(top[0] > top[2] + 40, "the box's top is orange: {top:?}");
}
