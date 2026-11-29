//! The driver: an [`App`] as every runner holds it, with what the runner must remember for it
//! (graphics library plan, checkpoint 3).
//!
//! It keeps the view's size and scale, whether the app is in front and the device's heat as the
//! platform last said, and listens for the app's device being lost. A GPU can lose its device: a
//! phone back from the background, a browser dropping a tab's, a driver resetting. Nothing the
//! app holds on the GPU is any good after that, so the runner starts the app again on a new
//! device ([`Driver::restarted`]), from what the app carries over ([`App::setup_again`]), and
//! gives it the view, the heat and its place in front or away as they were.
//!
//! Platform-neutral, so the window's, the C interface's and the page's runners share it, and its
//! tests run without a window.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::app::{App, Drawn, Start};
use crate::drawing::View;
use crate::resolution::Heat;

/// An app, and what its runner remembers for it.
pub struct Driver<A: App> {
    app: A,
    /// What it started from, which [`App::setup_again`] reads after a lost device.
    setup: A::Setup,
    view: View,
    active: bool,
    heat: Heat,
    /// Set from the device's lost callback, on whichever thread wgpu calls it from.
    lost: Arc<AtomicBool>,
    /// How many times the app has been started again.
    restarts: u32,
}

/// Listens for `device` being lost: the flag is set when it is, for any reason. A device
/// destroyed on purpose is lost too (a test does it to see the app start again), and one dropped
/// with its app can't matter, since the flag goes with it.
fn listen(device: &wgpu::Device) -> Arc<AtomicBool> {
    let lost = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&lost);
    device.set_device_lost_callback(move |reason, message| {
        tracing::warn!(target: "saya:run", "the GPU's device was lost ({reason:?}): {message}");
        flag.store(true, Ordering::Release);
    });
    lost
}

impl<A: App> Driver<A> {
    /// Starts `A` on `start` from `setup`.
    pub async fn start(start: Start, setup: A::Setup) -> Result<Self, String> {
        let view = start.view;
        // Boxed: an app's start can be a large future (Rubirium's session, building every
        // pipeline), and on the stack it would sit on top of whatever the runner's thread holds.
        let app = Box::pin(A::start(start, setup.clone())).await?;
        let lost = listen(app.device());
        Ok(Self {
            app,
            setup,
            view,
            active: true,
            heat: Heat::Nominal,
            lost,
            restarts: 0,
        })
    }

    /// Whether the app's device was lost: the runner starts it again ([`Driver::restarted`])
    /// before its next frame.
    pub fn lost(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }

    /// The app started again after its device was lost: the old app (and its device) dropped
    /// first, so two are never held at once, then `start` (a new instance and surface, at the
    /// view as it is now) with what the old one carried over. The view, the heat and whether it's
    /// in front are given back as they were. On failure there's no app; the runner reports why.
    pub async fn restarted(
        self,
        start: impl FnOnce(View) -> Result<Start, String>,
    ) -> Result<Self, String> {
        let restart = self.into_restart();
        let start = start(restart.view())?;
        restart.start(start).await
    }

    /// The app dropped (and its device with it) and what it carried over kept, to start again
    /// from: [`Restart::start`] can be tried more than once, as a page does while the browser
    /// has no adapter to give just after a loss.
    pub fn into_restart(self) -> Restart<A> {
        let Self {
            app,
            setup,
            view,
            active,
            heat,
            restarts,
            ..
        } = self;
        let setup = app.setup_again(&setup);
        drop(app);
        tracing::info!(target: "saya:run", "the app's device was lost: starting it again");
        Restart {
            setup,
            view,
            active,
            heat,
            restarts,
        }
    }

    /// How many times the app has been started again after a lost device.
    pub fn restarts(&self) -> u32 {
        self.restarts
    }

    /// Advances and draws a frame. A frame that fails because the device was lost isn't an
    /// error: the runner starts the app again before the next one.
    pub fn frame(&mut self, now_sec: f64) -> Result<Drawn, String> {
        match self.app.frame(now_sec) {
            Err(error) if self.lost() => {
                tracing::info!(target: "saya:run", "a frame on a lost device: {error}");
                Ok(Drawn::default())
            }
            other => other,
        }
    }

    /// The view changed size or scale.
    pub fn resize(&mut self, view: View) {
        self.view = view;
        self.app.resize(view);
    }

    /// The view as the platform last gave it.
    pub fn view(&self) -> View {
        self.view
    }

    /// The app went away or came back.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        self.app.set_active(active);
    }

    /// Whether the app is in front: a runner asks for frames only then.
    pub fn active(&self) -> bool {
        self.active
    }

    /// The device's heat changed.
    pub fn set_heat(&mut self, heat: Heat) {
        self.heat = heat;
        self.app.set_heat(heat);
    }

    /// The heat the platform last said.
    pub fn heat(&self) -> Heat {
        self.heat
    }

    /// A frame drawn off screen and read back, waited for: natively the device is polled until
    /// the read-back lands. (A page awaits [`App::capture`]'s future itself.)
    #[cfg(not(target_arch = "wasm32"))]
    pub fn capture_blocking(
        &mut self,
        width: u32,
        height: u32,
    ) -> Result<saya_gfx::capture::Image, String> {
        let read: crate::app::Readback = self.app.capture(width, height)?;
        self.app
            .device()
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("waiting for the GPU: {e}"))?;
        pollster::block_on(read)
    }

    /// The app, to read.
    pub fn app(&self) -> &A {
        &self.app
    }

    /// The app, for the calls its runner passes straight on (pointers, keys) and a project's own.
    pub fn app_mut(&mut self) -> &mut A {
        &mut self.app
    }
}

/// What an app whose device was lost starts again from: what it carried over, and what the
/// runner remembered for it. Kept until a start succeeds.
pub struct Restart<A: App> {
    setup: A::Setup,
    view: View,
    active: bool,
    heat: Heat,
    restarts: u32,
}

impl<A: App> Restart<A> {
    /// The view to start at: as the platform last gave it.
    pub fn view(&self) -> View {
        self.view
    }

    /// The view changed while the app was away (a page resized while it started again).
    pub fn resize(&mut self, view: View) {
        self.view = view;
    }

    /// Starts the app again on `start`, and gives it back the heat and its place in front or
    /// away. On failure this is kept, to try again.
    pub async fn start(&self, start: Start) -> Result<Driver<A>, String> {
        let mut driver = Driver::start(start, self.setup.clone()).await?;
        driver.restarts = self.restarts + 1;
        if self.heat != Heat::Nominal {
            driver.set_heat(self.heat);
        }
        if !self.active {
            driver.set_active(false);
        }
        Ok(driver)
    }
}
