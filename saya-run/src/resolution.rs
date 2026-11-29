//! Adaptive resolution (graphics library plan, checkpoint 3; moved here from Rubirium's session,
//! where the iOS preview plan's checkpoint 3 ported it from the lab's `resolution.ts`): an app
//! draws fewer pixels while frames run long and more again when they don't, and fewer still while
//! the device is hot.
//!
//! The governor reads frame intervals. When the display is in sync, a frame that fits takes one
//! refresh (16.7 ms at 60 Hz) and one that doesn't takes two, so a window of intervals over the
//! frame's budget means the GPU (or the CPU) can't keep up: it steps the scale down. Frames that
//! fit can't say how much room is left, so after a while of fitting it steps back up to try, and
//! steps down again if that was too much. Intervals far beyond any frame's cost (a stall, the app
//! away) say nothing about the load and are ignored.
//!
//! TRAA keeps a frame drawn at fewer pixels sharp, so an app turns the governor on only with it:
//! a floor of 1 ([`Governor::new`]'s `min_scale`) is no adaptive resolution at all. What the
//! budget, the floor and the falls are is the app's to say (Rubirium reads them from its render
//! tier); the steps and the windows are the governor's.
//!
//! **Heat** (iOS's thermal state) lowers the ceiling the scale may climb back to, at once, by a
//! share of the way from the full size down to the floor: by default halfway at serious heat and
//! all the way at critical ([`Governor::with_heat_falls`]).

/// Frames a window averages over before deciding. These six are the lab's constants from its
/// `resolution.ts`, which went when the lab's page moved onto the session (graphics library
/// plan, checkpoint 4): the page now governs with this one.
const WINDOW: usize = 30;
/// A window this far over the budget steps down.
const SLOW: f64 = 1.2;
/// A window within this much of the budget counts as fitting.
const FITS: f64 = 1.08;
/// Fitting windows in a row before trying a step up: about four seconds at 60 fps.
const PATIENCE: u32 = 8;
/// Each step scales each axis by this much.
const STEP: f64 = 0.9;
/// Intervals longer than this aren't load: see the module's header.
const IGNORE_MS: f64 = 250.0;

/// How hot the device is, as iOS reports it (`ProcessInfo.thermalState`), in its order: a C
/// interface's heat codes are the same numbers ([`Heat::from_code`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Heat {
    #[default]
    Nominal,
    /// Warmer than usual: nothing changes yet.
    Fair,
    /// The system has begun to slow things: the ceiling falls by the first of the heat falls.
    Serious,
    /// The system slows everything hard: the ceiling falls by the second.
    Critical,
}

impl Heat {
    /// The heat for one of iOS's codes (0 nominal to 3 critical), or `None`.
    pub fn from_code(code: i32) -> Option<Self> {
        Some(match code {
            0 => Self::Nominal,
            1 => Self::Fair,
            2 => Self::Serious,
            3 => Self::Critical,
            _ => return None,
        })
    }
}

/// The governor: the share of the tier's resolution to draw at, on each axis.
#[derive(Clone, Debug)]
pub struct Governor {
    target_ms: f64,
    min_scale: f64,
    /// How far down from full the ceiling falls at serious and at critical heat, as a share of
    /// the way to the floor.
    heat_falls: [f64; 2],
    scale: f64,
    window: Vec<f64>,
    fitting: u32,
    heat: Heat,
}

impl Governor {
    /// A governor holding frames to `target_ms`, drawing no fewer than `min_scale` of the pixels
    /// on each axis (clamped to 0.1 to 1; 1 turns it off).
    pub fn new(target_ms: f64, min_scale: f64) -> Self {
        Self {
            target_ms,
            min_scale: min_scale.clamp(0.1, 1.0),
            heat_falls: [0.5, 1.0],
            scale: 1.0,
            window: Vec::with_capacity(WINDOW),
            fitting: 0,
            heat: Heat::Nominal,
        }
    }

    /// The governor with how far heat lowers the ceiling: `serious` and `critical`, each a share
    /// of the way from the full size to the floor (clamped to 0 to 1).
    #[must_use]
    pub fn with_heat_falls(mut self, serious: f64, critical: f64) -> Self {
        self.heat_falls = [serious, critical].map(|f| f.clamp(0.0, 1.0));
        self.scale = self.scale.min(self.ceiling());
        self
    }

    /// The frame's budget it holds to, in milliseconds.
    pub fn target_ms(&self) -> f64 {
        self.target_ms
    }

    /// The scale now, 1 being the tier's full resolution.
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// The highest the scale may be now: lower while the device is hot.
    fn ceiling(&self) -> f64 {
        let fall = match self.heat {
            Heat::Nominal | Heat::Fair => 0.0,
            Heat::Serious => self.heat_falls[0],
            Heat::Critical => self.heat_falls[1],
        };
        1.0 - (1.0 - self.min_scale) * fall
    }

    /// Takes one frame's interval in milliseconds; returns the scale to draw the next frames at.
    pub fn sample(&mut self, interval_ms: f64) -> f64 {
        // A real interval, and not one far beyond any frame's cost (NaN and zero are neither).
        let load = interval_ms.is_finite() && interval_ms > 0.0 && interval_ms <= IGNORE_MS;
        if !load || self.min_scale >= 1.0 {
            return self.scale;
        }
        self.window.push(interval_ms);
        if self.window.len() < WINDOW {
            return self.scale;
        }
        let mean = self.window.iter().sum::<f64>() / self.window.len() as f64;
        self.window.clear();
        if mean > self.target_ms * SLOW {
            self.scale = (self.scale * STEP).max(self.min_scale);
            self.fitting = 0;
        } else if mean <= self.target_ms * FITS {
            self.fitting += 1;
            let ceiling = self.ceiling();
            if self.fitting >= PATIENCE && self.scale < ceiling {
                self.scale = (self.scale / STEP).min(ceiling);
                self.fitting = 0;
            }
        } else {
            self.fitting = 0;
        }
        self.scale
    }

    /// The device's heat changed: a lower ceiling takes the scale down at once; a higher one lets
    /// it climb again as frames fit. Returns the scale now.
    pub fn set_heat(&mut self, heat: Heat) -> f64 {
        self.heat = heat;
        self.scale = self.scale.min(self.ceiling());
        self.scale
    }

    /// The heat it last heard.
    pub fn heat(&self) -> Heat {
        self.heat
    }

    /// Back to the full resolution with no history (a new budget, say), keeping the heat it heard.
    pub fn reset(&mut self) {
        self.scale = 1.0;
        self.window.clear();
        self.fitting = 0;
        self.set_heat(self.heat);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds `count` frames of `ms` each; returns the last scale. (The lab's `feed`.)
    fn feed(governor: &mut Governor, ms: f64, count: usize) -> f64 {
        let mut scale = governor.scale();
        for _ in 0..count {
            scale = governor.sample(ms);
        }
        scale
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    // The lab's four tests (lab/viewer/test/resolution.test.ts), ported as they are.

    #[test]
    fn steps_down_while_frames_run_long_no_further_than_its_floor() {
        let mut governor = Governor::new(1000.0 / 60.0, 0.6);
        assert_eq!(feed(&mut governor, 16.7, 300), 1.0);
        // Every frame takes two refreshes: one step a window.
        assert!(close(feed(&mut governor, 33.3, 30), 0.9));
        assert!(close(feed(&mut governor, 33.3, 30), 0.81));
        assert_eq!(feed(&mut governor, 33.3, 600), 0.6);
    }

    #[test]
    fn tries_a_step_back_up_after_a_while_of_fitting_and_steps_down_again_if_it_doesnt_fit() {
        let mut governor = Governor::new(1000.0 / 60.0, 0.5);
        feed(&mut governor, 33.3, 60);
        assert!(close(governor.scale(), 0.81));
        // Under eight windows of fitting frames: no change yet.
        assert!(close(feed(&mut governor, 16.7, 30 * 7), 0.81));
        assert!(close(feed(&mut governor, 16.7, 30), 0.9));
        assert!(close(feed(&mut governor, 33.3, 30), 0.81));
        // A long run of fitting frames climbs all the way back.
        assert_eq!(feed(&mut governor, 16.7, 30 * 8 * 3), 1.0);
    }

    #[test]
    fn ignores_what_isnt_load() {
        let mut governor = Governor::new(1000.0 / 60.0, 0.5);
        assert_eq!(feed(&mut governor, 9000.0, 100), 1.0);
        assert_eq!(feed(&mut governor, 0.0, 100), 1.0);
        assert_eq!(feed(&mut governor, f64::NAN, 100), 1.0);
    }

    #[test]
    fn does_nothing_with_a_floor_of_1_and_starts_over_on_reset() {
        let mut fixed = Governor::new(1000.0 / 60.0, 1.0);
        assert_eq!(feed(&mut fixed, 50.0, 300), 1.0);
        let mut governor = Governor::new(1000.0 / 30.0, 0.5);
        // 30 fps is the target: 33 ms frames fit.
        assert_eq!(feed(&mut governor, 33.3, 300), 1.0);
        feed(&mut governor, 50.0, 30);
        assert!(close(governor.scale(), 0.9));
        governor.reset();
        assert_eq!(governor.scale(), 1.0);
    }

    // Heat, which only an app hears.

    #[test]
    fn serious_heat_lowers_the_ceiling_and_critical_heat_drops_to_the_floor() {
        let mut governor = Governor::new(1000.0 / 60.0, 0.5);
        assert_eq!(governor.set_heat(Heat::Fair), 1.0, "fair changes nothing");
        assert_eq!(
            governor.set_heat(Heat::Serious),
            0.75,
            "halfway to the floor, at once"
        );
        // Fitting frames climb no higher than the ceiling.
        assert_eq!(feed(&mut governor, 16.7, 30 * 8 * 5), 0.75);
        assert_eq!(governor.set_heat(Heat::Critical), 0.5);
        assert_eq!(feed(&mut governor, 16.7, 30 * 8 * 5), 0.5);
        // Cool again: fitting frames climb back, a step at a time.
        governor.set_heat(Heat::Nominal);
        assert!(close(feed(&mut governor, 16.7, 30 * 8), 0.5 / 0.9));
        assert_eq!(feed(&mut governor, 16.7, 30 * 8 * 10), 1.0);
    }

    #[test]
    fn heat_below_the_ceiling_changes_nothing_and_a_reset_keeps_it() {
        let mut governor = Governor::new(1000.0 / 60.0, 0.5);
        feed(&mut governor, 33.3, 30 * 6);
        let low = governor.scale();
        assert!(low < 0.75, "{low}");
        assert_eq!(governor.set_heat(Heat::Serious), low);
        governor.reset();
        assert_eq!(
            governor.scale(),
            0.75,
            "a new tier starts at the hot ceiling"
        );
        assert_eq!(governor.heat(), Heat::Serious);
    }

    #[test]
    fn the_heat_falls_are_the_apps_to_say_and_clamped() {
        // A governor that keeps its size when hot, and one that falls all the way at serious heat.
        let mut steady = Governor::new(1000.0 / 60.0, 0.5).with_heat_falls(0.0, 0.0);
        assert_eq!(steady.set_heat(Heat::Critical), 1.0);
        let mut early = Governor::new(1000.0 / 60.0, 0.5).with_heat_falls(1.0, 1.0);
        assert_eq!(early.set_heat(Heat::Serious), 0.5);
        assert_eq!(
            early.set_heat(Heat::Fair),
            0.5,
            "what it fell to stays until it fits"
        );
        // Out of range is clamped.
        let far = || Governor::new(1000.0 / 60.0, 0.5).with_heat_falls(9.0, -1.0);
        assert_eq!(far().set_heat(Heat::Serious), 0.5, "9 is all the way");
        assert_eq!(far().set_heat(Heat::Critical), 1.0, "-1 is no fall");
        assert!(close(far().target_ms(), 1000.0 / 60.0));
    }

    #[test]
    fn the_header_codes_are_ios_thermal_states() {
        assert_eq!(Heat::from_code(0), Some(Heat::Nominal));
        assert_eq!(Heat::from_code(3), Some(Heat::Critical));
        assert_eq!(Heat::from_code(4), None);
        assert_eq!(Heat::from_code(-1), None);
    }
}
