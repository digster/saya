//! The driver on a real device (graphics library plan, checkpoint 3): an app started, drawn,
//! captured, and started again after its device is lost, with what it carries over and what the
//! runner remembered for it; and the same through the C interface's runner. Runs where the
//! machine has an adapter (a Mac, or Linux's lavapipe on Vulkan); elsewhere it says so and
//! passes.

use saya_gfx::capture::{Readback as Read, capture_texture};
use saya_gfx::gpu::{Gpu, GpuRequest};
use saya_run::{
    App, Code, Drawn, Driver, Heat, Insets, Key, KeyEvent, Modifiers, Pad, Phase, Pointer,
    Readback, Start, View,
};

/// What the probe starts from, and carries over a restart.
#[derive(Clone, Debug, Default, PartialEq)]
struct Kept {
    /// How many times it has been started again.
    restarts: u32,
    /// Frames drawn before the last restart.
    frames: u32,
}

/// The smallest app: a device, a frame that submits nothing, a capture cleared to one colour,
/// and a note of everything the runner told it.
struct Probe {
    _instance: wgpu::Instance,
    gpu: Gpu,
    kept: Kept,
    view: View,
    frames: u32,
    active: bool,
    heat: Heat,
    pointers: Vec<Phase>,
    /// Every key the runner passed.
    keys: Vec<KeyEvent>,
    /// How many pads each call to `pads` had.
    pads: Vec<usize>,
}

/// The colour a probe's capture is cleared to, as the read-back gives it.
const CLEAR: [u8; 4] = [255, 0, 0, 255];

impl App for Probe {
    type Setup = Kept;

    async fn start(start: Start, setup: Kept) -> Result<Self, String> {
        let gpu = Gpu::request(
            &start.instance,
            start.surface.as_ref(),
            &GpuRequest::default(),
        )
        .await
        .map_err(|e| e.to_string())?;
        Ok(Self {
            _instance: start.instance,
            gpu,
            kept: setup,
            view: start.view,
            frames: 0,
            active: true,
            heat: Heat::Nominal,
            pointers: Vec::new(),
            keys: Vec::new(),
            pads: Vec::new(),
        })
    }

    fn device(&self) -> &wgpu::Device {
        &self.gpu.device
    }

    fn frame(&mut self, _now_sec: f64) -> Result<Drawn, String> {
        let encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.gpu.queue.submit([encoder.finish()]);
        self.frames += 1;
        Ok(Drawn {
            first: self.frames == 1,
            close: false,
        })
    }

    fn resize(&mut self, view: View) {
        self.view = view;
    }

    fn pointer(&mut self, phase: Phase, _: Pointer) {
        self.pointers.push(phase);
    }

    fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// It uses W, as a game walking forward does.
    fn key(&mut self, event: KeyEvent) -> bool {
        self.keys.push(event);
        event.code == Code::KeyW
    }

    fn pads(&mut self, pads: &[Pad]) {
        self.pads.push(pads.len());
    }

    fn set_heat(&mut self, heat: Heat) {
        self.heat = heat;
    }

    fn capture(&mut self, width: u32, height: u32) -> Result<Readback, String> {
        let device = &self.gpu.device;
        let texture = capture_texture(device, width, height);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("probe"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::RED),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let read = Read::record(device, &mut encoder, &texture).map_err(|e| e.to_string())?;
        self.gpu.queue.submit([encoder.finish()]);
        let pending = read.read();
        Ok(Box::pin(
            async move { pending.await.map_err(|e| e.to_string()) },
        ))
    }

    fn setup_again(&self, setup: &Kept) -> Kept {
        Kept {
            restarts: setup.restarts + 1,
            frames: self.frames,
        }
    }
}

fn start_without_a_surface(view: View) -> Result<Start, String> {
    Ok(Start {
        instance: wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle()),
        surface: None,
        view,
    })
}

const VIEW: View = View::new(64.0, 48.0, 1.0);

/// A probe started with no surface, or `None` (said) where there's no GPU.
fn probe() -> Option<Driver<Probe>> {
    let start = start_without_a_surface(VIEW).expect("an instance");
    match pollster::block_on(Driver::<Probe>::start(start, Kept::default())) {
        Ok(driver) => Some(driver),
        Err(error) => {
            assert!(
                std::env::var_os("SAYA_REQUIRE_GPU").is_none(),
                "SAYA_REQUIRE_GPU is set, but there's no GPU: {error}"
            );
            eprintln!("no GPU here ({error}): the driver isn't tested on one");
            None
        }
    }
}

/// Loses the probe's device on purpose, and waits for the GPU to say so.
fn lose(driver: &Driver<Probe>) {
    let device = driver.app().device();
    device.destroy();
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
}

#[test]
fn draws_and_captures() {
    let Some(mut driver) = probe() else {
        return;
    };
    assert!(driver.frame(0.0).unwrap().first);
    assert!(!driver.frame(0.016).unwrap().first);
    let image = driver.capture_blocking(8, 4).unwrap();
    assert_eq!((image.width, image.height), (8, 4));
    assert_eq!(image.pixel(3, 2), CLEAR);
    assert!(!driver.lost());
    assert_eq!(driver.restarts(), 0);
}

#[test]
fn a_lost_device_starts_the_app_again_as_it_was() {
    let Some(mut driver) = probe() else {
        return;
    };
    driver.frame(0.0).unwrap();
    driver.frame(0.016).unwrap();
    let turned = View {
        insets: Insets::clean(47.0, 0.0, 34.0, 0.0),
        ..View::new(48.0, 64.0, 2.0)
    };
    driver.resize(turned);
    driver.set_heat(Heat::Serious);
    driver.set_active(false);
    lose(&driver);
    assert!(driver.lost(), "the lost callback was heard");
    // A frame on the lost device isn't an error: the runner starts the app again before the next.
    assert_eq!(driver.frame(0.032), Ok(Drawn::default()));

    let mut driver = pollster::block_on(driver.restarted(|view| {
        assert_eq!(view, turned, "the new start is at the view as it is now");
        start_without_a_surface(view)
    }))
    .expect("started again");
    assert_eq!(driver.restarts(), 1);
    assert!(!driver.lost());
    let app = driver.app();
    assert_eq!(app.view, turned);
    assert_eq!(app.heat, Heat::Serious, "the heat is given back");
    assert!(!app.active, "still away");
    assert_eq!(
        app.kept,
        Kept {
            restarts: 1,
            frames: 3
        },
        "what the old app carried over"
    );
    assert!(driver.frame(1.0).unwrap().first, "a new app's first frame");
    assert_eq!(driver.capture_blocking(4, 4).unwrap().pixel(0, 0), CLEAR);
}

/// W pressed, with what it prints.
fn w(down: bool) -> KeyEvent {
    KeyEvent {
        down,
        ..KeyEvent::press(Code::KeyW, Some(Key::Character('w')), Modifiers::default())
    }
}

#[test]
fn a_key_is_released_once_after_its_press_and_when_the_app_goes_away() {
    let Some(mut driver) = probe() else {
        return;
    };
    assert!(driver.key(w(true)), "the app uses W");
    assert!(driver.key(w(false)));
    // A release with no press before it never reaches the app.
    assert!(!driver.key(KeyEvent::release(Code::KeyA)));
    // Held as the app goes away: released then, with nothing printed.
    driver.key(w(true));
    driver.key(KeyEvent::press(Code::ShiftLeft, None, Modifiers::default()));
    assert_eq!(driver.held_keys().len(), 2);
    driver.set_active(false);
    assert!(driver.held_keys().is_empty());
    let keys = &driver.app().keys;
    assert_eq!(keys.len(), 6);
    assert_eq!(keys[..2], [w(true), w(false)]);
    let mut released: Vec<_> = keys[4..].iter().map(|k| (k.code, k.down, k.key)).collect();
    released.sort_by_key(|(code, ..)| *code);
    assert_eq!(
        released,
        [(Code::KeyW, false, None), (Code::ShiftLeft, false, None)]
    );
    // Its release after that is dropped: the app has already heard it.
    assert!(!driver.key(w(false)));
    assert_eq!(driver.app().keys.len(), 6);
}

#[test]
fn a_key_held_across_a_lost_device_is_still_held_and_its_release_reaches_the_new_app() {
    let Some(mut driver) = probe() else {
        return;
    };
    driver.key(w(true));
    lose(&driver);
    let mut driver =
        pollster::block_on(driver.restarted(start_without_a_surface)).expect("started again");
    // The new app hears W pressed (with no print: a shortcut doesn't fire twice), so a walker
    // holding it walks on; then its release.
    assert_eq!(driver.held_keys(), [Code::KeyW]);
    assert_eq!(
        driver.app().keys,
        [KeyEvent::press(Code::KeyW, None, Modifiers::default())]
    );
    assert!(driver.key(w(false)));
    assert_eq!(driver.app().keys.len(), 2);
    assert!(driver.held_keys().is_empty());
}

#[test]
fn pads_are_passed_while_there_are_any_and_once_after() {
    let Some(mut driver) = probe() else {
        return;
    };
    driver.pads(&[]);
    driver.pads(&[Pad::at_rest(0)]);
    driver.pads(&[Pad::at_rest(0), Pad::at_rest(1)]);
    driver.pads(&[]);
    driver.pads(&[]);
    assert_eq!(driver.app().pads, [1, 2, 0]);
}

#[test]
fn a_restart_that_cant_start_says_why() {
    let Some(driver) = probe() else {
        return;
    };
    lose(&driver);
    let failed = pollster::block_on(driver.restarted(|_| Err("no surface: gone".to_owned())));
    assert_eq!(failed.err().as_deref(), Some("no surface: gone"));
}

// The window runner's command line, with no window (soccer-sim's wish): `--check` starts the app
// from the setup `WindowApp::checking` gives, so a game can be checked somewhere neutral.
#[cfg(feature = "headless")]
mod command_line {
    use saya_gfx::capture::Image;
    use saya_run::window::{self, WindowApp};

    use super::*;

    /// What the probe's `checking` marks its setup with.
    const CHECKING: u32 = 77;

    impl WindowApp for Probe {
        const NAME: &'static str = "probe";
        const USAGE: &'static str = "";
        const TITLE: &'static str = "probe";
        const HINT: &'static str = "";
        const CHECK_SIZE: (u32, u32) = (32, 16);

        fn setup(args: &[String]) -> Result<Kept, String> {
            match args {
                [] => Ok(Kept::default()),
                _ => Err(format!("no arguments, not {args:?}")),
            }
        }

        fn checking(setup: Kept) -> Kept {
            Kept {
                restarts: CHECKING,
                ..setup
            }
        }

        fn gpu(&self) -> String {
            self.gpu.adapter.get_info().name
        }

        fn check(&self, frame: &Image) -> Result<String, String> {
            if self.kept.restarts != CHECKING {
                return Err(format!(
                    "started from {:?}, not the check's setup",
                    self.kept
                ));
            }
            if (frame.width, frame.height) != Self::CHECK_SIZE || frame.pixel(0, 0) != CLEAR {
                return Err(format!("a frame of {}×{}", frame.width, frame.height));
            }
            Ok("checked".into())
        }
    }

    #[test]
    fn a_check_starts_from_the_setup_the_app_gives_for_it() {
        if probe().is_none() {
            return;
        }
        let code = window::run::<Probe>(["--check".to_owned()]);
        assert_eq!(
            format!("{code:?}"),
            format!("{:?}", std::process::ExitCode::SUCCESS),
            "the check passed, from the checking setup"
        );
    }
}

#[cfg(feature = "c")]
mod c {
    use std::ffi::CStr;

    use saya_run::c;

    use super::*;

    fn last_error() -> String {
        // SAFETY: the library's own text, valid until the next failing call on this thread.
        unsafe { CStr::from_ptr(c::last_error()) }
            .to_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn a_null_app_is_an_error_not_a_crash() {
        let none: *mut c::Handle<Probe> = std::ptr::null_mut();
        // SAFETY: NULL is what's being tested; every call takes it.
        unsafe {
            assert_eq!(c::frame(none, 0.0), -1);
            assert!(last_error().contains("no app"));
            assert!(!c::key(none, 0x15, 'r' as u32, true, 0));
            c::insets(none, 1.0, 0.0, 0.0, 0.0);
            c::pads(none, std::ptr::null(), 0);
            assert!(!c::heat(none, 0));
            c::touch(none, 0, 1, 0.0, 0.0, 0.0);
            c::resize(none, 1.0, 1.0, 1.0);
            c::active(none, false);
            c::free_text(std::ptr::null_mut());
            c::stop(none);
        }
    }

    #[test]
    fn runs_an_app_and_starts_it_again_after_a_lost_device() {
        // SAFETY: a NULL layer starts an app that draws only into captures; the handle is used on
        // this thread and stopped at the end.
        unsafe {
            let app = c::start::<Probe>(std::ptr::null_mut(), VIEW, || Ok(Kept::default()));
            if app.is_null() {
                let why = last_error();
                assert!(
                    std::env::var_os("SAYA_REQUIRE_GPU").is_none(),
                    "SAYA_REQUIRE_GPU is set, but there's no GPU: {why}"
                );
                eprintln!("no GPU here ({why}): the C runner isn't tested on one");
                return;
            }
            assert_eq!(c::frame(app, 0.0), 1, "the first frame");
            assert_eq!(c::frame(app, 0.016), 0);
            c::touch(app, 0, 7, 10.0, 20.0, 0.02);
            c::touch(app, 2, 7, 10.0, 20.0, 0.03);
            c::touch(app, 9, 7, 10.0, 20.0, 0.03);
            assert!(last_error().contains("touch phase 9"));
            assert!(c::heat(app, 2));
            assert!(!c::heat(app, 4));
            assert!(last_error().contains("heat 4"));
            c::insets(app, 47.0, 0.0, 34.0, f32::NAN);
            c::resize(app, 32.0, 32.0, 3.0);
            let pointers = c::with(app, Vec::new(), |driver| Ok(driver.app().pointers.clone()));
            assert_eq!(pointers, [Phase::Down, Phase::Up]);
            // A resize keeps the insets the shell last gave.
            let view = c::with(app, VIEW, |driver| Ok(driver.app().view));
            assert_eq!(view.width, 32.0);
            assert_eq!(view.insets, Insets::clean(47.0, 0.0, 34.0, 0.0));

            // W by its USB usage, pressed and released; Escape, which the app leaves alone.
            assert!(c::key(app, 0x1A, 'w' as u32, true, 0));
            assert!(c::key(app, 0x1A, 0, false, 0));
            assert!(!c::key(app, 0x29, 27, true, 8));
            // A key the table doesn't know that prints nothing isn't passed.
            assert!(!c::key(app, 0x32, 0, true, 0));
            let keys = c::with(app, Vec::new(), |driver| Ok(driver.app().keys.clone()));
            assert_eq!(keys.len(), 3);
            assert_eq!(keys[0], w(true));
            assert_eq!(
                (keys[1].code, keys[1].key, keys[1].down),
                (Code::KeyW, None, false)
            );
            assert_eq!(keys[2].key, Some(Key::Escape));
            assert!(keys[2].modifiers.repeat);

            // Two pads, flat, then none.
            let mut second = Pad::at_rest(4);
            second.axes[0] = 0.5;
            let flat: Vec<f32> = [Pad::at_rest(0), second]
                .iter()
                .flat_map(Pad::to_flat)
                .collect();
            c::pads(app, flat.as_ptr(), flat.len() as u32);
            c::pads(app, std::ptr::null(), 0);
            let pads = c::with(app, Vec::new(), |driver| Ok(driver.app().pads.clone()));
            assert_eq!(pads, [2, 0]);

            // Lost: the next frame starts it again first, and it carries on as it was.
            c::with(app, (), |driver| {
                lose(driver);
                Ok(())
            });
            assert_eq!(c::frame(app, 0.05), 1, "a new app's first frame");
            let (restarts, heat, view, kept) = c::with(app, Default::default(), |driver| {
                let probe = driver.app();
                Ok((
                    driver.restarts(),
                    probe.heat,
                    probe.view.scale,
                    probe.kept.clone(),
                ))
            });
            assert_eq!(restarts, 1);
            assert_eq!(heat, Heat::Serious);
            assert_eq!(view, 3.0);
            assert_eq!(kept.frames, 2);
            c::stop(app);
        }
    }

    #[test]
    fn a_start_that_cant_set_up_says_why() {
        // SAFETY: a NULL layer; the start fails before anything is made.
        let app = unsafe {
            c::start::<Probe>(std::ptr::null_mut(), VIEW, || {
                Err("the content didn't read".to_owned())
            })
        };
        assert!(app.is_null());
        assert_eq!(last_error(), "the content didn't read");
    }
}
