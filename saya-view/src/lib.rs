//! How a person looks at a 3D scene and points into it: an orbit camera with its easing and
//! limits ([`orbit`]), its flights round what it orbits ([`flight`]) and to a face to inspect
//! ([`inspect`]), the timelapse's circling ([`timelapse`]), rays from the screen into the scene ([`ray`]), and the general gestures a
//! pointer or finger makes (tap, hold, double-tap, pinch, drag: [`press`]).
//!
//! Generic (wgpu renderer plan, W20): no GPU, and nothing about Rubirium's cube, its pieces or
//! the simulation. What a gesture *means* on the cube (turn a layer, orbit, stroke the wind) is
//! decided in `rubi-render`; this crate only says what the hand did. A boundary test holds it to
//! glam alone.
//!
//! Coordinates: world space is right-handed with Y up, as three.js's. Screen positions are CSS
//! pixels (logical points on a phone), from the drawing's top-left corner, y down. Clip space is
//! WebGPU's and Metal's: depth 0 at the near plane, 1 at the far.

pub mod flight;
pub mod inspect;
pub mod orbit;
pub mod press;
pub mod ray;
pub mod timelapse;

pub use flight::OrbitFlight;
pub use inspect::{CameraPose, InspectFace, InspectFlight, InspectFrame, Inspector};
pub use orbit::{OrbitCamera, OrbitDrive, OrbitSettings, WheelMode};
pub use press::{DoubleTap, MovePx, PointerKind, VelocitySampler, hold_charge};
pub use ray::Ray;
pub use timelapse::{Timelapse, TimelapseFrame, TimelapseSettings};
