//! How a person looks at a 3D scene and points into it: a camera as a pass takes it, perspective
//! or orthographic ([`camera`]), whoever steers it: an orbit camera with its easing and limits
//! ([`orbit`]), a first-person one ([`first_person`]) and one following something that moves
//! ([`follow`]); what a camera sees, to cull by ([`frustum`]); the orbit's flights round what it
//! orbits ([`flight`]) and to a face to inspect ([`inspect`]), the timelapse's circling
//! ([`timelapse`]), rays from the screen into the scene ([`ray`]), and the general gestures a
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

pub mod camera;
pub mod first_person;
pub mod flight;
pub mod follow;
pub mod frustum;
pub mod inspect;
pub mod orbit;
pub mod press;
pub mod ray;
pub mod timelapse;

pub use camera::{Camera, Projection};
pub use first_person::{FirstPersonCamera, FirstPersonSettings};
pub use flight::OrbitFlight;
pub use follow::{FollowCamera, FollowSettings};
pub use frustum::Frustum;
pub use inspect::{CameraPose, InspectFace, InspectFlight, InspectFrame, Inspector};
pub use orbit::{OrbitCamera, OrbitDrive, OrbitSettings, WheelMode};
pub use press::{DoubleTap, MovePx, PointerKind, VelocitySampler, hold_charge};
pub use ray::Ray;
pub use timelapse::{Timelapse, TimelapseFrame, TimelapseSettings};
