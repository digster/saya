//! The driver on a real device (graphics library plan, checkpoint 3): an app started, drawn,
//! captured, and started again after its device is lost, with what it carries over and what the
//! runner remembered for it; and the same through the C interface's runner. Runs where the
//! machine has an adapter (a Mac, or Linux's lavapipe on Vulkan); elsewhere it says so and
//! passes.

use saya_gfx::capture::{Readback as Read, capture_texture};
use saya_gfx::gpu::{Gpu, GpuRequest};
use saya_run::{App, Drawn, Driver, Heat, Phase, Pointer, Readback, Start, View};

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

const VIEW: View = View {
    width: 64.0,
    height: 48.0,
    scale: 1.0,
};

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
        width: 48.0,
        height: 64.0,
        scale: 2.0,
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

#[test]
fn a_restart_that_cant_start_says_why() {
    let Some(driver) = probe() else {
        return;
    };
    lose(&driver);
    let failed = pollster::block_on(driver.restarted(|_| Err("no surface: gone".to_owned())));
    assert_eq!(failed.err().as_deref(), Some("no surface: gone"));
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
            assert!(!c::key(none, 'r' as u32, 0));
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
            c::resize(app, 32.0, 32.0, 3.0);
            let pointers = c::with(app, Vec::new(), |driver| Ok(driver.app().pointers.clone()));
            assert_eq!(pointers, [Phase::Down, Phase::Up]);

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
