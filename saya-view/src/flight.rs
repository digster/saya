//! A flight round what the camera orbits (wgpu renderer plan, checkpoint 11; the lab's
//! `flyToward` and `flyCamera` in main.ts): the camera swings from where it looks from to a new
//! direction, keeping its distance, eased in and out. The event feed's "show me" starts one.
//!
//! Generic: directions, distances and times only. The caller places the camera on each frame's
//! eye, and drops the flight when the hand takes the camera.

use glam::{Quat, Vec3};

/// The camera swinging from one direction to another round what it orbits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitFlight {
    /// Where it started looking from (a unit vector from what it orbits), and the turn to make.
    from: Vec3,
    turn: Quat,
    distance: f32,
    start_sec: f64,
}

impl OrbitFlight {
    /// A flight from the camera's eye `eye` (its offset from what it orbits) to look from unit
    /// direction `to`, starting at `now_sec` (real seconds).
    pub fn toward(eye: Vec3, to: Vec3, now_sec: f64) -> Self {
        let from = eye.normalize_or(Vec3::Z);
        Self {
            from,
            // The shortest turn; for opposite directions, about some axis across them (three's
            // `setFromUnitVectors`).
            turn: Quat::from_rotation_arc(from, to.normalize_or(from)),
            distance: eye.length(),
            start_sec: now_sec,
        }
    }

    /// Where it ends: the eye's offset once it has arrived.
    pub fn end(&self) -> Vec3 {
        self.turn * self.from * self.distance
    }

    /// The eye's offset at `now_sec` on a flight lasting `flight_sec`, and whether it has
    /// arrived. Smoothstep-eased, the turn slerped, the distance kept.
    pub fn at(&self, now_sec: f64, flight_sec: f64) -> (Vec3, bool) {
        let t = ((now_sec - self.start_sec) / flight_sec.max(1e-3)).clamp(0.0, 1.0);
        let eased = (t * t * (3.0 - 2.0 * t)) as f32;
        let step = Quat::IDENTITY.slerp(self.turn, eased);
        (step * self.from * self.distance, t >= 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swings_round_keeping_its_distance_and_arrives() {
        let flight = OrbitFlight::toward(Vec3::new(0.0, 0.0, 9.0), Vec3::X, 10.0);
        let (start, arrived) = flight.at(10.0, 0.7);
        assert!(!arrived);
        assert!(start.abs_diff_eq(Vec3::new(0.0, 0.0, 9.0), 1e-5));
        let (middle, _) = flight.at(10.35, 0.7);
        assert!((middle.length() - 9.0).abs() < 1e-4);
        // Halfway in time is halfway round (the ease is symmetric): 45° off each end.
        assert!((middle.normalize().dot(Vec3::X) - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4);
        let (end, arrived) = flight.at(10.75, 0.7);
        assert!(arrived);
        assert!(end.abs_diff_eq(Vec3::new(9.0, 0.0, 0.0), 1e-4));
        assert!(flight.end().abs_diff_eq(end, 1e-4));
        // Past its end it stays there.
        assert!(flight.at(99.0, 0.7).0.abs_diff_eq(end, 1e-4));
    }

    #[test]
    fn turns_round_to_the_opposite_side_too() {
        let flight = OrbitFlight::toward(Vec3::new(0.0, 0.0, 5.0), -Vec3::Z, 0.0);
        let (end, _) = flight.at(1.0, 0.5);
        assert!(end.abs_diff_eq(Vec3::new(0.0, 0.0, -5.0), 1e-4));
        // Halfway, it's off to the side, not through the middle.
        assert!((flight.at(0.25, 0.5).0.length() - 5.0).abs() < 1e-4);
    }
}
