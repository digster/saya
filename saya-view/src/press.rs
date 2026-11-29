//! The general gestures: what tells a tap from a drag, a hold from a tap, two taps from a
//! double-tap, and how fast something was moving when it was let go. Ported from the lab's
//! `input.ts` and `inspect.ts`, with their thresholds coming from the content's `view.touch`.
//!
//! These say what a hand did, never what it means: the host decides that a tap on a piece
//! touches the world, or that a drag on space orbits.

/// What is pressing: a mouse, a pen or a finger. Each may move a different distance and still
/// count as keeping still.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerKind {
    Mouse,
    Pen,
    Touch,
}

impl PointerKind {
    /// The kind a browser's `PointerEvent.pointerType` names; anything unknown is a mouse.
    pub fn from_name(name: &str) -> Self {
        match name {
            "pen" => Self::Pen,
            "touch" => Self::Touch,
            _ => Self::Mouse,
        }
    }
}

/// How far, in CSS pixels, a press may move and still be a tap or a hold, by what's pressing.
/// Further, it's a drag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovePx {
    pub mouse: f32,
    pub pen: f32,
    pub touch: f32,
}

impl MovePx {
    /// The threshold for `kind`.
    pub fn of(&self, kind: PointerKind) -> f32 {
        match kind {
            PointerKind::Mouse => self.mouse,
            PointerKind::Pen => self.pen,
            PointerKind::Touch => self.touch,
        }
    }
}

impl Default for MovePx {
    /// The content's defaults (`view.touch.movePx`).
    fn default() -> Self {
        Self {
            mouse: 5.0,
            pen: 6.0,
            touch: 10.0,
        }
    }
}

/// How far a still press held `held_sec` seconds has charged: 0 until the hold's wait is over (a
/// tap), then rising evenly to 1 over `charge_sec`.
pub fn hold_charge(held_sec: f64, hold_after_sec: f64, charge_sec: f64) -> f64 {
    // Written so a NaN or infinite wait (holds off) gives a tap, as `!(a > b)` does in the lab.
    if held_sec.partial_cmp(&hold_after_sec) != Some(std::cmp::Ordering::Greater) {
        return 0.0;
    }
    ((held_sec - hold_after_sec) / charge_sec.max(1e-3)).min(1.0)
}

/// Tells a double-tap from two taps: the second must come within `ms` and `px` of the first.
/// A double-tap is used up, so a third quick tap starts a new pair.
#[derive(Clone, Copy, Debug, Default)]
pub struct DoubleTap {
    last: Option<(f64, f32, f32)>,
}

impl DoubleTap {
    /// Records a tap at `time_ms` and (`x`, `y`) CSS pixels; true when it completes a double-tap.
    pub fn tap(&mut self, time_ms: f64, x: f32, y: f32, ms: f64, px: f32) -> bool {
        let double = self
            .last
            .is_some_and(|(t, lx, ly)| time_ms - t <= ms && (x - lx).hypot(y - ly) <= px);
        self.last = if double { None } else { Some((time_ms, x, y)) };
        double
    }
}

/// Recent values of something a pointer drives (a layer's angle), to tell how fast it was moving
/// when let go: a flick. Only the last [`VelocitySampler::WINDOW_MS`] count, so a pointer that
/// stopped before lifting gives no speed.
#[derive(Clone, Debug, Default)]
pub struct VelocitySampler {
    samples: Vec<(f64, f64)>,
}

impl VelocitySampler {
    /// Samples older than this don't count toward the release velocity.
    pub const WINDOW_MS: f64 = 90.0;
    /// Samples kept: more than the window ever needs.
    const KEEP: usize = 32;
    /// Samples closer together in time than this give no speed (too little to measure).
    const SHORTEST_MS: f64 = 8.0;

    pub fn push(&mut self, time_ms: f64, value: f64) {
        self.samples.push((time_ms, value));
        if self.samples.len() > Self::KEEP {
            let extra = self.samples.len() - Self::KEEP;
            self.samples.drain(..extra);
        }
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    /// The value's rate of change over the window ending at `now_ms`, per second; 0 if the
    /// pointer paused.
    pub fn velocity(&self, now_ms: f64) -> f64 {
        let mut recent = self
            .samples
            .iter()
            .filter(|(time, _)| now_ms - time <= Self::WINDOW_MS);
        let Some(&(first_time, first)) = recent.next() else {
            return 0.0;
        };
        let (last_time, last) = recent.next_back().copied().unwrap_or((first_time, first));
        if last_time - first_time < Self::SHORTEST_MS {
            return 0.0;
        }
        (last - first) / (last_time - first_time) * 1000.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hold_charges_only_after_its_wait() {
        assert_eq!(hold_charge(0.2, 0.35, 1.0), 0.0);
        assert_eq!(hold_charge(0.35, 0.35, 1.0), 0.0);
        assert!((hold_charge(0.85, 0.35, 1.0) - 0.5).abs() < 1e-12);
        assert_eq!(hold_charge(5.0, 0.35, 1.0), 1.0);
        // Holds off: an infinite wait never charges.
        assert_eq!(hold_charge(60.0, f64::INFINITY, 1.0), 0.0);
        assert_eq!(hold_charge(f64::NAN, 0.35, 1.0), 0.0);
    }

    #[test]
    fn two_quick_close_taps_are_a_double_tap_once() {
        let mut taps = DoubleTap::default();
        assert!(!taps.tap(0.0, 10.0, 10.0, 320.0, 30.0));
        assert!(taps.tap(200.0, 20.0, 15.0, 320.0, 30.0));
        // Used up: the next tap starts a new pair.
        assert!(!taps.tap(300.0, 20.0, 15.0, 320.0, 30.0));
    }

    #[test]
    fn slow_or_distant_taps_are_not() {
        let mut taps = DoubleTap::default();
        taps.tap(0.0, 10.0, 10.0, 320.0, 30.0);
        assert!(!taps.tap(400.0, 10.0, 10.0, 320.0, 30.0));
        assert!(!taps.tap(500.0, 100.0, 10.0, 320.0, 30.0));
    }

    #[test]
    fn velocity_reads_only_the_recent_window() {
        let mut sampler = VelocitySampler::default();
        sampler.push(0.0, 0.0);
        sampler.push(50.0, 1.0);
        sampler.push(100.0, 2.0);
        // 50 ms to 100 ms counts at 100 ms (0 ms is outside the 90 ms window): 1 per 50 ms.
        assert!((sampler.velocity(100.0) - 20.0).abs() < 1e-9);
        // Long after, nothing counts.
        assert_eq!(sampler.velocity(1000.0), 0.0);
        // Too short a span to measure.
        let mut quick = VelocitySampler::default();
        quick.push(0.0, 0.0);
        quick.push(4.0, 1.0);
        assert_eq!(quick.velocity(4.0), 0.0);
    }

    #[test]
    fn keeps_a_bounded_history() {
        let mut sampler = VelocitySampler::default();
        for i in 0..100 {
            sampler.push(f64::from(i), f64::from(i));
        }
        assert_eq!(sampler.samples.len(), VelocitySampler::KEEP);
        assert!((sampler.velocity(99.0) - 1000.0).abs() < 1e-9);
    }

    #[test]
    fn thresholds_by_what_presses() {
        let px = MovePx::default();
        assert_eq!(px.of(PointerKind::from_name("touch")), 10.0);
        assert_eq!(px.of(PointerKind::from_name("pen")), 6.0);
        assert_eq!(px.of(PointerKind::from_name("mouse")), 5.0);
        assert_eq!(px.of(PointerKind::from_name("")), 5.0);
    }
}
