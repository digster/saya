//! The walk drawn on a real device (the additions plan, checkpoint 2): from the opening place the
//! box, the floor and the sky are where they should be, with the post-processing and without;
//! steered through saya-run's driver as every runner holds it, a key held walks the walker ahead
//! and its release stops them, the held mouse turns them, a pad's stick walks them, and a lost
//! device starts the walk again where they stood. And checkpoint 7's light: the sun's cascades
//! ring the camera, each drawing only what its box holds; facets face the way their surfaces do;
//! three thousand leaves are drawn in one call. And checkpoint 8's: drawn with MSAA, with the
//! post-processing on, the frame's edges blend. And checkpoint 9's: the readout says the frame's
//! time and its draws inside the safe area, and B draws the kept copies' boxes. Runs where the
//! machine has an adapter (a Mac, or
//! Linux's lavapipe on Vulkan); elsewhere it says so and passes, so look for "no GPU here" in a run
//! that should have drawn.
#![cfg(not(target_arch = "wasm32"))]

use glam::Vec3;
use saya_run::window::WindowApp;
use saya_run::{App, Code, Driver, Insets, Key, KeyEvent, Modifiers, Pad, Start, View};
use saya_walk::{Antialias, Image, Options, View as WalkView, Walk, look};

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

/// How many of a frame's pixels are the box's orange.
fn orange(image: &Image) -> usize {
    image
        .rgba
        .chunks_exact(4)
        .filter(|p| {
            let [r, g, b] = [p[0], p[1], p[2]].map(i32::from);
            r > g + 25 && g > b + 15
        })
        .count()
}

#[test]
fn every_view_draws_the_box_and_v_changes_between_them() {
    let Some(mut driver) = driven(Options::default()) else {
        return;
    };
    let mut seen = Vec::new();
    for _ in 0..3 {
        let view = driver.app().view();
        let image = capture(&mut driver);
        let box_middle = driver
            .app()
            .to_pixels(Vec3::new(0.0, 0.5, 0.0), (image.width, image.height));
        assert!(orange(&image) > 100, "{view:?}: the box is drawn");
        assert!(
            (0.0..SIZE.0 as f32).contains(&box_middle.x)
                && (0.0..SIZE.1 as f32).contains(&box_middle.y),
            "{view:?}: the box's middle lands on the frame at {box_middle}"
        );
        seen.push(view);
        assert!(driver.key(KeyEvent::press(Code::KeyV, None, Modifiers::default())));
        driver.key(KeyEvent::release(Code::KeyV));
    }
    assert_eq!(
        seen,
        [WalkView::FirstPerson, WalkView::Follow, WalkView::Above]
    );
    assert_eq!(driver.app().view(), WalkView::FirstPerson, "round again");
}

/// The things and the models' parts a driven walk drew last, and how many there are in all.
fn seen(driver: &Driver<Walk>) -> (usize, usize) {
    let (things, all_things) = driver.app().things_seen();
    let (parts, all_parts) = driver.app().models_seen();
    (things as usize + parts as usize, all_things + all_parts)
}

#[test]
fn the_camera_draws_only_the_things_it_may_see() {
    // From the opening place, looking along the floor: some of the boulders and of Kenney's
    // models' parts, not all.
    let Some(mut driver) = driven(Options::default()) else {
        return;
    };
    capture(&mut driver);
    let (_, things) = driver.app().things_seen();
    assert_eq!(
        things,
        look::SCATTERED_BOULDERS + saya_walk::things::sign_parts().len(),
        "every boulder scattered, and the sign's wood, is kept"
    );
    let (_, parts) = driver.app().models_seen();
    assert!(parts > 200, "{parts} copies of the models' parts");
    let (ahead, total) = seen(&driver);
    assert!(
        ahead > 30 && ahead < total * 2 / 3,
        "{ahead} of {total} seen ahead"
    );
    // Looking down at their feet, far fewer; from above, a part of the floor's.
    let Some(mut down) = driven(Options {
        pitch: Some(-1.4),
        ..Options::default()
    }) else {
        return;
    };
    capture(&mut down);
    let (at_feet, _) = seen(&down);
    assert!(
        at_feet < ahead / 4,
        "{at_feet} at their feet, {ahead} ahead"
    );
    let Some(mut above) = driven(Options {
        view: WalkView::Above,
        ..Options::default()
    }) else {
        return;
    };
    capture(&mut above);
    let (below, _) = seen(&above);
    assert!(below > 0 && below < total, "{below} of {total} below");
    eprintln!("drawn of {total}: {ahead} ahead, {at_feet} at the feet, {below} from above");
}

#[test]
fn the_figures_walk_the_loop_and_the_walker_is_one_where_the_camera_isnt_their_eyes() {
    for (view, walker) in [
        (WalkView::FirstPerson, 0),
        (WalkView::Follow, 1),
        (WalkView::Above, 1),
    ] {
        let Some(mut driver) = driven(Options {
            view,
            ..Options::default()
        }) else {
            return;
        };
        capture(&mut driver);
        let (drawn, joints) = driver.app().figures_drawn();
        assert_eq!(drawn, look::FIGURES + walker, "{view:?}");
        assert_eq!(joints, 14, "the figure's two skins, seven joints each");
    }
    // A hundred on the loop: each of the figure's meshes in one call for them all, and the
    // frame differs from one with a single figure.
    let Some(mut one) = driven(Options::default()) else {
        return;
    };
    let Some(mut hundred) = driven(Options {
        figures: 100,
        ..Options::default()
    }) else {
        return;
    };
    let (single, many) = (capture(&mut one), capture(&mut hundred));
    assert_eq!(hundred.app().figures_drawn().0, 100);
    assert_ne!(single.rgba, many.rgba);
    let said = |driver: &Driver<Walk>| {
        let readout = driver.app().readout();
        readout
            .split(" · ")
            .nth(1)
            .and_then(|draws| draws.strip_suffix(" draws"))
            .and_then(|n| n.parse::<u32>().ok())
            .unwrap_or_else(|| panic!("{readout}"))
    };
    assert_eq!(
        said(&hundred),
        said(&one),
        "a hundred figures take the draws one does"
    );
}

#[test]
fn the_walkers_figure_stands_walks_and_runs_as_they_do() {
    let Some(mut driver) = driven(Options {
        view: WalkView::Follow,
        ..Options::default()
    }) else {
        return;
    };
    let t = frames(&mut driver, 0.0, 0.2);
    let still = capture(&mut driver);
    assert!(driver.key(key(Code::KeyW, true)));
    let t = frames(&mut driver, t, 0.5);
    let walking = capture(&mut driver);
    assert_ne!(still.rgba, walking.rgba, "their figure walks");
    driver.key(key(Code::KeyW, false));
    frames(&mut driver, t, 0.2);
}

#[test]
fn the_follow_camera_stays_behind_the_walker_as_they_walk_and_turn() {
    let Some(mut driver) = driven(Options {
        view: WalkView::Follow,
        ..Options::default()
    }) else {
        return;
    };
    driver.key(key(Code::KeyW, true));
    driver.app_mut().motion(-200.0, 0.0);
    let t = frames(&mut driver, 0.0, 1.0);
    driver.key(key(Code::KeyW, false));
    frames(&mut driver, t, 1.5);
    let app = driver.app();
    let (walker, follow) = (app.walker(), app.follow());
    // At rest again, the camera looks the walker's way from behind them.
    let behind = walker.position() - follow.eye();
    let (ahead, _) = walker.ground_axes();
    assert!(
        behind.normalize().dot(ahead) > 0.5,
        "{behind} against {ahead}"
    );
    assert!((follow.yaw() - walker.yaw()).abs() < 1e-4);
    assert!(follow.eye().y > walker.eye().y, "and above them");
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

#[test]
fn the_sun_s_cascades_ring_the_camera_and_each_map_draws_only_what_its_box_holds() {
    let Some(mut driver) = driven(Options::default()) else {
        return;
    };
    capture(&mut driver);
    let cascades = driver.app().cascades();
    assert_eq!(cascades.len(), look::CASCADES.count as usize);
    // Each reaches further along the look than the one before, the last as far as shadows go,
    // each larger and its texels coarser.
    for pair in cascades.windows(2) {
        assert!(pair[0].far < pair[1].far);
        assert!(pair[0].radius < pair[1].radius);
        assert!(pair[0].texel < pair[1].texel);
    }
    let last = cascades.last().unwrap();
    assert!((last.far - look::CASCADES.reach).abs() < 1e-3);
    // The nearest ring's texels are a few millimetres: sharp shadows at the walker's feet.
    assert!(cascades[0].texel < 0.01, "{}", cascades[0].texel);
    // Every map draws some copies, never every copy: each is culled to its own box.
    let cast = driver.app().shadows_cast() as usize;
    let (_, total) = seen(&driver);
    let count = cascades.len();
    assert!(
        cast > 0 && cast < total * count / 2,
        "{cast} copies cast into {count} maps of {total}"
    );
    eprintln!("{cast} copies cast into {count} maps; {total} about the yard");
}

/// The mean of each channel over the square of `half` pixels round `at`.
fn mean_round(image: &Image, at: glam::Vec2, half: u32) -> [f32; 3] {
    let (x0, y0) = (at.x as u32 - half, at.y as u32 - half);
    let mut sum = [0.0; 3];
    let mut n = 0.0;
    for y in y0..=y0 + 2 * half {
        for x in x0..=x0 + 2 * half {
            let p = image.pixel(x, y);
            for c in 0..3 {
                sum[c] += f32::from(p[c]);
            }
            n += 1.0;
        }
    }
    sum.map(|s| s / n)
}

#[test]
fn facets_face_the_way_their_surfaces_do_and_g_turns_them_on_and_off() {
    // The box's face toward the walker is flat: drawn as facets, its face's own normal is its
    // vertices', so it's lit the same. Turned the wrong way, it would be lit from behind: dark.
    let Some(mut smooth) = driven(Options::default()) else {
        return;
    };
    let Some(mut faceted) = driven(Options {
        facets: true,
        ..Options::default()
    }) else {
        return;
    };
    assert!(faceted.app().facets());
    let face = smooth.app().to_pixels(Vec3::new(0.0, 0.5, 0.5), SIZE);
    let (a, b) = (capture(&mut smooth), capture(&mut faceted));
    let (lit, as_facets) = (mean_round(&a, face, 6), mean_round(&b, face, 6));
    for c in 0..3 {
        assert!(
            (lit[c] - as_facets[c]).abs() < 4.0,
            "the box's face: {lit:?} smooth, {as_facets:?} as facets"
        );
    }
    // The boulder's surface is curved: as facets, it isn't drawn as it was.
    assert_ne!(a.rgba, b.rgba, "facets change how the boulder is drawn");
    // G turns them off, and on again.
    for on in [false, true] {
        assert!(faceted.key(KeyEvent::press(Code::KeyG, None, Modifiers::default())));
        faceted.key(KeyEvent::release(Code::KeyG));
        assert_eq!(faceted.app().facets(), on);
    }
}

#[test]
fn three_thousand_leaves_are_drawn_in_one_call() {
    let Some(mut driver) = driven(Options::default()) else {
        return;
    };
    let before = capture(&mut driver);
    let (draws, triangles) = driver.app().leaves_drawn();
    assert_eq!(draws, 1, "the leaves take one draw");
    assert_eq!(triangles, 2 * look::LEAVES as u64, "two triangles a leaf");
    // A moment on, they've fallen: the frame isn't what it was, though the walker stood still.
    frames(&mut driver, 0.0, 0.5);
    let after = capture(&mut driver);
    assert_ne!(before.rgba, after.rgba, "the leaves move");
}

/// Of the hard steps in `aliased` (neighbours, across or down, whose light differs by more than
/// 40 of 255), the share `smoothed` softens: one of the two pixels lies between the step's sides
/// there, more than 15% in from each. Drawn at one sample a pixel an edge is a step; MSAA mixes
/// its pixels. A step inside a texture (the gravel), or at a cut-out's edge (a leaf, discarded
/// for every sample of a pixel at once), stays a step either way.
fn softened(smoothed: &Image, aliased: &Image) -> f32 {
    let light = |image: &Image, x: u32, y: u32| {
        let [r, g, b, _] = image.pixel(x, y).map(f32::from);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (mut soft, mut steps) = (0usize, 0usize);
    for y in 0..aliased.height {
        for x in 0..aliased.width {
            let next = [(x + 1, y), (x, y + 1)];
            for (nx, ny) in next {
                if nx >= aliased.width || ny >= aliased.height {
                    continue;
                }
                let (a, b) = (light(aliased, x, y), light(aliased, nx, ny));
                let (low, high) = (a.min(b), a.max(b));
                if high - low <= 40.0 {
                    continue;
                }
                steps += 1;
                let inside =
                    |v: f32| v > low + (high - low) * 0.15 && v < high - (high - low) * 0.15;
                if inside(light(smoothed, x, y)) || inside(light(smoothed, nx, ny)) {
                    soft += 1;
                }
            }
        }
    }
    soft as f32 / steps.max(1) as f32
}

#[test]
fn with_msaa_and_the_post_processing_on_the_frame_s_edges_blend() {
    // The same frame three ways: with MSAA (the walk's own), with TRAA (which a capture, drawn
    // alone with no frame before it, can't use) and with neither, the post-processing on in each.
    let mut frames = Vec::new();
    for antialias in [Antialias::Msaa, Antialias::Traa, Antialias::Off] {
        let Some(mut driver) = driven(Options {
            antialias,
            ..Options::default()
        }) else {
            return;
        };
        assert_eq!(driver.app().antialias(), antialias);
        assert!(driver.app().post_processing());
        let image = capture(&mut driver);
        assert!(
            driver.app().check(&image).is_ok(),
            "{antialias:?} draws the scene"
        );
        frames.push(image);
    }
    let [msaa, traa, off] = &frames[..] else {
        unreachable!()
    };
    let (by_msaa, by_traa) = (softened(msaa, off), softened(traa, off));
    eprintln!("steps softened: {by_msaa} by MSAA, {by_traa} by TRAA in a capture");
    assert!(by_msaa > 0.15, "MSAA softens {by_msaa} of the steps");
    assert!(by_traa < 0.03, "TRAA in a capture softens {by_traa}");
}

#[test]
fn the_readout_says_the_frame_s_time_and_draws_inside_the_safe_area() {
    // A phone's view: its notch's side and its status bar's top kept clear.
    let insets = Insets::clean(30.0, 0.0, 0.0, 44.0);
    let start = Start {
        instance: wgpu::Instance::default(),
        surface: None,
        view: View {
            insets,
            ..View::new(SIZE.0 as f32, SIZE.1 as f32, 1.0)
        },
    };
    let Ok(mut driver) = pollster::block_on(Driver::<Walk>::start(start, Options::default()))
    else {
        eprintln!("no GPU here: the readout isn't drawn");
        return;
    };
    let first = capture(&mut driver);
    // Drawn alone, before any frame: no frame's time yet, and the draws it took.
    let said = driver.app().readout();
    let draws: u32 = said
        .strip_prefix("– ms · ")
        .and_then(|rest| rest.strip_suffix(" draws"))
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("the readout says {said:?}"));
    assert!(draws > 20, "{draws} draws");
    // Its panel inside the safe area, darker than the frame beside it.
    let [left, top, width, height] = driver.app().readout_panel();
    assert!(left >= insets.left + look::READOUT_MARGIN - 1e-3, "{left}");
    assert!(top >= insets.top + look::READOUT_MARGIN - 1e-3, "{top}");
    assert!(width > 60.0 && height > 10.0, "{width} × {height}");
    let light = |x: f32, y: f32| {
        let [r, g, b, _] = first.pixel(x as u32, y as u32).map(f32::from);
        r + g + b
    };
    let (inside, beside) = (
        light(left + 2.0, top + 2.0),
        light(left + 2.0, top + height + 4.0),
    );
    assert!(
        inside < 0.8 * beside,
        "the panel {inside}, beside it {beside}"
    );
    // After a second of frames at 60 a second, it says the frame's time.
    frames(&mut driver, 0.0, 1.0);
    capture(&mut driver);
    let said = driver.app().readout();
    assert!(said.starts_with("16.7 ms · "), "{said}");
}

#[test]
fn b_draws_the_box_of_every_copy_the_camera_keeps() {
    let Some(mut driver) = driven(Options::default()) else {
        return;
    };
    capture(&mut driver);
    assert_eq!(driver.app().box_lines(), 0, "none until asked");
    assert!(driver.key(KeyEvent::press(Code::KeyB, None, Modifiers::default())));
    driver.key(KeyEvent::release(Code::KeyB));
    assert!(driver.app().boxes());
    let plain = capture(&mut driver);
    let (kept, _) = seen(&driver);
    assert_eq!(
        driver.app().box_lines() as usize,
        12 * kept,
        "twelve edges for each of the {kept} copies kept"
    );
    // B again turns them off, and the frame is as it was before them.
    assert!(driver.key(KeyEvent::press(Code::KeyB, None, Modifiers::default())));
    driver.key(KeyEvent::release(Code::KeyB));
    let without = capture(&mut driver);
    assert_eq!(driver.app().box_lines(), 0);
    assert_ne!(plain.rgba, without.rgba, "the boxes were drawn");
}
