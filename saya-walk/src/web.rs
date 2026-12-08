//! saya's walk in a page (the additions plan, checkpoint 2): the WebAssembly module's bindings,
//! made by saya-run's page runner for the walk's app (`src/app.rs`), which `@saya/run` drives.
//! Beside the runner's own bindings, a few of the walk's, for the page's report and its tests:
//! where the walker is and which way they look, the adapter, the frames drawn, and the device
//! lost on purpose.

use wasm_bindgen::prelude::*;

use crate::Walk;

saya_run::web_app!(WebWalk, Walk);

#[wasm_bindgen]
impl WebWalk {
    /// Where the walker's eye is, x, y and z, then their turn and their pitch (radians), for a
    /// test to see that they moved; empty while the walk starts again after a lost device.
    pub fn walker(&self) -> Vec<f32> {
        self.page()
            .with_app(|app| {
                let walker = app.walker();
                let eye = walker.eye();
                vec![eye.x, eye.y, eye.z, walker.yaw(), walker.pitch()]
            })
            .unwrap_or_default()
    }

    /// Whether the mouse is held for looking now.
    #[wasm_bindgen(js_name = mouseHeld)]
    pub fn mouse_held(&self) -> bool {
        self.page().with_app(Walk::mouse_held).unwrap_or(false)
    }

    /// The graphics API and the adapter, as `BrowserWebGpu, …`.
    pub fn adapter(&self) -> String {
        self.page().with_app(Walk::adapter).unwrap_or_default()
    }

    /// Frames drawn to the canvas so far, by this device.
    pub fn frames(&self) -> f64 {
        self.page()
            .with_app(|app| app.frames() as f64)
            .unwrap_or_default()
    }

    /// Destroys the GPU's device, as a browser dropping it would, for the page's test that the
    /// runner starts the walk again.
    pub fn lose(&self) {
        self.page().with_app(|app| app.device().destroy());
    }
}
