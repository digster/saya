//! The timelapse (wgpu renderer plan, checkpoint 12; the lab's timelapse.ts): a set number of
//! real minutes that show a scene in fast-forward. Time runs faster, and the camera circles what
//! it orbits, swinging above and below it. When something worth seeing starts, the timelapse
//! features it: time eases down to real speed and the camera turns to look from where it can be
//! seen for a few seconds, then carries on circling.
//!
//! Generic (W20): directions, real seconds and settings only. The caller feeds it real time, the
//! camera's direction and the things that start (each by a key of its own, the sim time it
//! started and where to look at it from), and applies the time scale and direction it returns:
//! the direction is where to look *from* (a unit vector from what the camera orbits), at the
//! camera's own distance. The settings are passed on every call, so an edit applies at once.

/// How the timelapse runs (the lab's `view.timelapse`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimelapseSettings {
    /// How long it runs, real seconds.
    pub length_sec: f64,
    /// How fast the simulation runs during it (a time scale).
    pub speed: f64,
    /// Real seconds per orbit round the vertical axis.
    pub orbit_sec: f64,
    /// Real seconds per swing from above to below and back, and how far it swings (degrees).
    pub swing_sec: f64,
    pub swing_deg: f64,
    /// How quickly the camera's height follows the swing (per second).
    pub swing_follow: f64,
    /// How long a feature lasts and how long the camera takes to turn to it (real seconds).
    pub feature_sec: f64,
    pub turn_sec: f64,
    /// Things that started longer ago than this (sim seconds) aren't featured: they'd be over.
    pub fresh_sec: f64,
    /// After the person moves the camera, the timelapse leaves it alone this long (real seconds).
    pub hold_sec: f64,
}

/// What the timelapse wants this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimelapseFrame {
    /// The time scale to run at.
    pub scale: f64,
    /// The direction to look from (unit), or `None` to leave the camera where it is.
    pub direction: Option<[f64; 3]>,
    /// Real seconds left.
    pub remaining_sec: f64,
    /// The key of the thing featured now, if any.
    pub featuring: Option<u64>,
    /// It has just finished: put back the speed it started from.
    pub done: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Feature {
    key: u64,
    /// Where to look from (unit), or none: nowhere in particular (keep circling, slowly).
    direction: Option<[f64; 3]>,
    /// Where the camera looked from when the turn began (set on the first frame of it).
    from: Option<[f64; 3]>,
    since_sec: f64,
}

/// The timelapse: idle until started, then stepped once a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timelapse {
    running: bool,
    start_sec: f64,
    last_sec: f64,
    hold_until: f64,
    feature: Option<Feature>,
}

fn length([x, y, z]: [f64; 3]) -> f64 {
    (x * x + y * y + z * z).sqrt()
}

/// `v` scaled to length 1 (as it is when it has none: the lab's `|| 1`).
fn normalize(v: [f64; 3]) -> [f64; 3] {
    let l = length(v);
    let l = if l == 0.0 { 1.0 } else { l };
    v.map(|c| c / l)
}

/// Spherical interpolation between unit vectors (timelapse.ts `slerp`).
pub fn slerp(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0);
    let angle = dot.acos();
    if angle < 1e-5 {
        return b;
    }
    let s = angle.sin();
    let wa = ((1.0 - t) * angle).sin() / s;
    let wb = (t * angle).sin() / s;
    normalize(std::array::from_fn(|i| a[i] * wa + b[i] * wb))
}

/// One step of the orbit from direction `from` (timelapse.ts `orbitStep`): round the vertical
/// axis by `dt_sec` of the orbit, the height eased toward the swing's at `elapsed_sec`.
pub fn orbit_step(
    from: [f64; 3],
    elapsed_sec: f64,
    dt_sec: f64,
    settings: &TimelapseSettings,
) -> [f64; 3] {
    let [x, y, z] = normalize(from);
    let tau = std::f64::consts::TAU;
    let azimuth = x.atan2(z) + tau / settings.orbit_sec * dt_sec;
    let elevation = y.clamp(-1.0, 1.0).asin();
    let target = settings.swing_deg.to_radians() * (tau * elapsed_sec / settings.swing_sec).sin();
    let eased = elevation + (target - elevation) * (1.0 - (-settings.swing_follow * dt_sec).exp());
    let flat = eased.cos();
    [azimuth.sin() * flat, eased.sin(), azimuth.cos() * flat]
}

impl Timelapse {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn running(&self) -> bool {
        self.running
    }

    /// Starts it at real time `now_sec`.
    pub fn start(&mut self, now_sec: f64) {
        *self = Self {
            running: true,
            start_sec: now_sec,
            last_sec: now_sec,
            hold_until: 0.0,
            feature: None,
        };
    }

    pub fn stop(&mut self) {
        self.running = false;
        self.feature = None;
    }

    /// The person moved the camera at `now_sec`: leave it to them a while.
    pub fn hold(&mut self, now_sec: f64, settings: &TimelapseSettings) {
        self.hold_until = now_sec + settings.hold_sec;
    }

    /// Offers something that started at sim time `started_sec` (key `key`) to feature, looked at
    /// from `direction` (none: nowhere in particular, such as a meteor shower). Taken only while
    /// running, with nothing featured, and if it started within the settings' `fresh_sec` of sim
    /// time `sim_sec`.
    pub fn offer(
        &mut self,
        key: u64,
        started_sec: f64,
        direction: Option<[f64; 3]>,
        now_sec: f64,
        sim_sec: f64,
        settings: &TimelapseSettings,
    ) -> bool {
        if !self.running || self.feature.is_some() || sim_sec - started_sec > settings.fresh_sec {
            return false;
        }
        self.feature = Some(Feature {
            key,
            direction: direction.map(normalize),
            from: None,
            since_sec: now_sec,
        });
        true
    }

    /// Steps to real time `now_sec`, from the camera's direction `camera` now.
    pub fn update(
        &mut self,
        now_sec: f64,
        camera: [f64; 3],
        settings: &TimelapseSettings,
    ) -> TimelapseFrame {
        if !self.running {
            return TimelapseFrame {
                scale: settings.speed,
                direction: None,
                remaining_sec: 0.0,
                featuring: None,
                done: false,
            };
        }
        let dt = (now_sec - self.last_sec).clamp(0.0, 0.25);
        self.last_sec = now_sec;
        let elapsed = now_sec - self.start_sec;
        let remaining_sec = (settings.length_sec - elapsed).max(0.0);
        if remaining_sec <= 0.0 {
            self.running = false;
            self.feature = None;
            return TimelapseFrame {
                scale: 1.0,
                direction: None,
                remaining_sec: 0.0,
                featuring: None,
                done: true,
            };
        }
        let held = now_sec < self.hold_until;
        if let Some(feature) = self.feature.as_mut() {
            let since = now_sec - feature.since_sec;
            if since >= settings.feature_sec {
                self.feature = None;
            } else {
                let direction = match (held, feature.direction) {
                    (true, _) => None,
                    (false, Some(to)) => {
                        let from = *feature.from.get_or_insert_with(|| normalize(camera));
                        let t = (since / settings.turn_sec).min(1.0);
                        Some(slerp(from, to, t * t * (3.0 - 2.0 * t)))
                    }
                    // Nowhere in particular to look: keep circling, slowly.
                    (false, None) => Some(orbit_step(camera, elapsed, dt * 0.3, settings)),
                };
                return TimelapseFrame {
                    scale: 1.0,
                    direction,
                    remaining_sec,
                    featuring: Some(feature.key),
                    done: false,
                };
            }
        }
        TimelapseFrame {
            scale: settings.speed,
            direction: (!held).then(|| orbit_step(camera, elapsed, dt, settings)),
            remaining_sec,
            featuring: None,
            done: false,
        }
    }
}
