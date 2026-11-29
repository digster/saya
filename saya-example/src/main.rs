//! saya's example in a desktop window (graphics library plan, checkpoints 1 and 3): Metal on a
//! Mac, Vulkan on Linux and Windows' Vulkan or DirectX 12 where wgpu finds them. And headless:
//!
//! ```text
//! cargo run --                                   the window
//! cargo run -- --capture f.png [--size WxH]      a frame as a PNG, with no window
//! cargo run -- --check                           a frame drawn and checked, with no window
//! cargo run -- --compare a.png b.png             two PNGs, the same to within a level?
//! ```
//!
//! (From saya's root, `cargo run -p saya-example --`.) Each takes `--no-post` and
//! `--view x,y,z`.
//!
//! saya-run's window runner does all of it: the example only says what it is
//! (`src/app.rs`). In the window a drag orbits the box, the wheel or a pinch zooms, and Esc
//! closes it. `--check` fails unless the box and its lit floor are where they should be, which is
//! how a machine without a display shows the example works.

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    saya_run::window::run::<saya_example::Example>(std::env::args().skip(1))
}
