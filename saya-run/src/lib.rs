//! The loop, written once (graphics library plan, checkpoint 3).
//!
//! A project writes its app once, as an [`App`]: what it starts from, a frame, a resize, a
//! pointer, a key, a capture. A runner for each platform drives it, the same app in each:
//!
//! - [`window`] (feature `window`): a desktop window through winit, and the same app headless
//!   from the command line (`--check`, `--capture`, `--compare`); feature `headless` alone gives
//!   the command line without the window or winit, as a phone's simulator runs it.
//! - [`c`] (feature `c`): a plain C interface that a phone's shell calls, its common calls
//!   exported under a project's names by [`c_interface!`].
//! - [`web`] (feature `web`): a page's WebAssembly bindings, made by [`web_app!`] for a page's
//!   script to drive.
//!
//! Under them, what every runner shares:
//!
//! - [`app`]: the [`App`] trait and what passes through it.
//! - [`driver`]: the [`Driver`], which keeps what a runner must remember for its app and starts
//!   it again when its device is lost.
//! - [`drawing`]: the drawing's size for a view on screen, under the pixels per point an app
//!   allows.
//! - [`resolution`]: adaptive resolution, the [`Governor`], and the device's [`Heat`].
//! - [`keys`]: a [`KeyEvent`]: which key by its place ([`Code`]), what it prints ([`Key`]),
//!   whether it went down or up, and its [`Modifiers`], as every platform's keys are read.
//! - [`pads`]: a [`Pad`] in the standard layout, as every platform's gamepads are read.
//! - [`files`]: a project's own files by name from its `assets/` folder, wherever each platform
//!   keeps it (the additions plan, checkpoint 5).
//! - [`log`]: a program's `tracing` events as lines, which the page's runner sends to the
//!   browser's console.

pub mod app;
pub mod drawing;
pub mod driver;
pub mod files;
pub mod keys;
pub mod log;
pub mod pads;
pub mod resolution;

#[cfg(feature = "c")]
pub mod c;
#[cfg(feature = "headless")]
pub mod png;
#[cfg(feature = "web")]
pub mod web;
#[cfg(feature = "headless")]
pub mod window;

pub use app::{App, Cursor, Drawn, Phase, Pointer, PointerKind, Readback, Start, WheelMode};
pub use drawing::{Drawing, Insets, View};
pub use driver::{Driver, Restart};
pub use keys::{Code, HeldKeys, Key, KeyEvent, Modifiers};
pub use pads::{Pad, PadButton};
pub use resolution::{Governor, Heat};
