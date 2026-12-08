//! saya's walk in a desktop window (the additions plan, checkpoint 2): Metal on a Mac, Vulkan on
//! Linux. And headless:
//!
//! ```text
//! cargo run -p saya-walk --                                 the window
//! cargo run -p saya-walk -- --capture f.png [--size WxH]    a frame as a PNG, with no window
//! cargo run -p saya-walk -- --check                         a frame drawn and checked
//! cargo run -p saya-walk -- --compare a.png b.png           two PNGs, the same to within a level?
//! ```
//!
//! Each takes `--no-post`, `--at x,z`, `--turn degrees`, `--pitch degrees`, `--view first`,
//! `follow` or `above`, and `--facets`. In the window a click holds the mouse for looking round, W,
//! A, S and D walk (by their place on any keyboard), Shift runs, the arrows turn, a gamepad's
//! sticks walk and look, V changes the view, G draws surfaces as facets or not, F asks for the
//! whole screen, and Esc lets go of the mouse, then closes.

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    saya_run::window::run::<saya_walk::Walk>(std::env::args().skip(1))
}
