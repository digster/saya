//! saya's example in a page (graphics library plan, checkpoints 1 and 3): the WebAssembly
//! module's bindings, made by saya-run's page runner for the example's app (`src/app.rs`), which
//! `web/runner.js` drives. They only validate, convert and call: everything the example draws is
//! the [`Example`] every platform runs.
//!
//! Beside the runner's own bindings, four of the example's, for the page's report and its tests:
//! the camera's eye, the adapter, the frames drawn, and the device lost on purpose.

use wasm_bindgen::prelude::*;

use crate::Example;

saya_run::web_app!(WebExample, Example);

#[wasm_bindgen]
impl WebExample {
    /// Where the camera is, x, y and z, for a test to see that it moved; empty while the example
    /// starts again after a lost device.
    pub fn eye(&self) -> Vec<f32> {
        self.page()
            .with_app(|app| app.camera().eye().to_array().to_vec())
            .unwrap_or_default()
    }

    /// The graphics API and the adapter, as `BrowserWebGpu, …`.
    pub fn adapter(&self) -> String {
        self.page().with_app(Example::adapter).unwrap_or_default()
    }

    /// Frames drawn to the canvas so far, by this device.
    pub fn frames(&self) -> f64 {
        self.page()
            .with_app(|app| app.frames() as f64)
            .unwrap_or_default()
    }

    /// Destroys the GPU's device, as a browser dropping it would, for the page's test that the
    /// runner starts the example again.
    pub fn lose(&self) {
        self.page().with_app(|app| app.device().destroy());
    }
}
