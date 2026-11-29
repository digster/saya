//! Inspect mode's flights (wgpu renderer plan, checkpoint 10; the lab's inspect.ts): the camera
//! flies to a face, hands over to orbiting its centre, and flies back to where it was.
//!
//! Generic: poses, times and distances only. The caller says which face (its own key for it, its
//! centre and outward normal) and when, and does what each [`InspectFrame`] asks: place the camera on a flight's
//! pose, or keep the orbit's target on the face's centre in between. The inspector owns the camera
//! only while flying in and out; in between the orbit camera has it.

use glam::Vec3;

/// Where the camera is and what it looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraPose {
    pub eye: Vec3,
    pub target: Vec3,
}

/// How a flight goes (the content's `view.inspect`): how long a flight in or out takes, and how
/// far the view leans off the face's normal toward where the camera came from. Read as each
/// flight starts, so a change applies to the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InspectFlight {
    pub flight_sec: f64,
    pub tilt_deg: f64,
}

/// The face to inspect: the caller's key for it (any small copyable name: Rubirium's is a
/// piece's number), its centre and outward normal, and how far from it the camera settles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InspectFace<K = usize> {
    pub key: K,
    pub centre: Vec3,
    pub normal: Vec3,
    pub distance: f32,
}

/// The pose to inspect a face from (inspect.ts `inspectPose`): looking at its centre from
/// `distance` away, leaning `tilt_deg` off its normal toward where the camera is now, so the face
/// is seen at an angle and from the side the user was already looking.
pub fn inspect_pose(
    face_centre: Vec3,
    normal: Vec3,
    from: Vec3,
    distance: f32,
    tilt_deg: f64,
) -> CameraPose {
    let n = normal.normalize_or_zero();
    let to_camera = from - face_centre;
    let mut across = to_camera - n * to_camera.dot(n);
    if across.length() < 1e-6 {
        // Straight on: lean any way along the face.
        across = if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        across -= n * across.dot(n);
    }
    let tilt = tilt_deg.to_radians() as f32;
    let direction = n * tilt.cos() + across.normalize_or_zero() * tilt.sin();
    CameraPose {
        eye: face_centre + direction * distance,
        target: face_centre,
    }
}

/// Smoothstep: a flight eases out of where it starts and into where it ends.
pub fn ease(t: f64) -> f64 {
    let c = t.clamp(0.0, 1.0);
    c * c * (3.0 - 2.0 * c)
}

/// The pose `t` (0 to 1) of the way from `from` to `to`, eased (inspect.ts `flightPose`). A
/// straight line is safe: a face you can click faces the camera, so both ends are outside that
/// face's plane, and the cube is all inside it.
pub fn flight_pose(from: CameraPose, to: CameraPose, t: f64) -> CameraPose {
    let e = ease(t) as f32;
    CameraPose {
        eye: from.eye.lerp(to.eye, e),
        target: from.target.lerp(to.target, e),
    }
}

/// What a frame of inspect mode asks of the camera and the drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InspectFrame<K = usize> {
    /// The inspected face's key, or `None` when nothing is (or is being) inspected. Set while
    /// flying home too.
    pub key: Option<K>,
    /// The camera's pose while flying in or out (the arriving frame's included); `None` when the
    /// orbit camera has it.
    pub pose: Option<CameraPose>,
    /// What the orbit camera orbits while inspecting (the face's centre), or `None`.
    pub target: Option<Vec3>,
    /// How far the inspection is eased in, 0 to 1 with the flights: for what the caller fades
    /// with it (Rubirium's spotlight and depth of field).
    pub amount: f64,
    /// Whether an inspection is under way, from the moment a face is chosen until the camera is
    /// back: what a scene holds still for (Rubirium's layer turns wait).
    pub engaged: bool,
}

impl<K> InspectFrame<K> {
    const IDLE: Self = Self {
        key: None,
        pose: None,
        target: None,
        amount: 0.0,
        engaged: false,
    };
}

/// A flight in, and the time at the face after it.
#[derive(Clone, Copy, Debug)]
struct Visit<K> {
    key: K,
    from: CameraPose,
    to: CameraPose,
    home: CameraPose,
    start_sec: f64,
}

#[derive(Clone, Copy, Debug)]
enum State<K> {
    Idle,
    Entering {
        visit: Visit<K>,
        flight_sec: f64,
    },
    Inspecting {
        visit: Visit<K>,
    },
    Leaving {
        key: K,
        from: CameraPose,
        home: CameraPose,
        start_sec: f64,
        flight_sec: f64,
        /// How dimmed it was when leaving started (leaving mid-flight starts part way).
        amount: f64,
    },
}

/// Inspect mode's state (inspect.ts `createInspector`): idle, flying in, at the face, or flying
/// home. Times are seconds on any clock that only moves forward.
#[derive(Clone, Debug)]
pub struct Inspector<K = usize> {
    state: State<K>,
    last_amount: f64,
}

impl<K> Default for Inspector<K> {
    fn default() -> Self {
        Self {
            state: State::Idle,
            last_amount: 0.0,
        }
    }
}

impl<K: Copy> Inspector<K> {
    /// Inspects `face` from the camera's `pose` now. Inspecting another face keeps the first
    /// one's way home.
    pub fn enter(
        &mut self,
        face: InspectFace<K>,
        pose: CameraPose,
        now_sec: f64,
        flight: InspectFlight,
    ) {
        let home = match self.state {
            State::Idle => pose,
            State::Entering { visit, .. } | State::Inspecting { visit } => visit.home,
            State::Leaving { home, .. } => home,
        };
        let to = inspect_pose(
            face.centre,
            face.normal,
            pose.eye,
            face.distance,
            flight.tilt_deg,
        );
        self.state = State::Entering {
            visit: Visit {
                key: face.key,
                from: pose,
                to,
                home,
                start_sec: now_sec,
            },
            flight_sec: flight.flight_sec,
        };
    }

    /// Whether the camera has arrived at the face and the orbit camera has it: not idle, and not
    /// flying in or home.
    pub fn at_face(&self) -> bool {
        matches!(self.state, State::Inspecting { .. })
    }

    /// Flies back to where the camera was before inspecting, from its `pose` now; nothing if not
    /// inspecting (or already leaving). Returns whether it set off.
    pub fn leave(&mut self, pose: CameraPose, now_sec: f64, flight: InspectFlight) -> bool {
        let visit = match self.state {
            State::Entering { visit, .. } | State::Inspecting { visit } => visit,
            State::Idle | State::Leaving { .. } => return false,
        };
        self.state = State::Leaving {
            key: visit.key,
            from: pose,
            home: visit.home,
            start_sec: now_sec,
            flight_sec: flight.flight_sec,
            amount: self.last_amount,
        };
        true
    }

    /// The frame at `now_sec`, with the inspected face's centre now (it may have moved).
    pub fn frame(&mut self, now_sec: f64, face_centre: Option<Vec3>) -> InspectFrame<K> {
        // A flight that takes no time arrives at once; one within a nanosecond of its end has
        // arrived (seconds don't add up exactly in binary, and `amount` must reach exactly 1).
        let progress = |start: f64, flight: f64| {
            let t = (now_sec - start) / flight.max(1e-3);
            if t >= 1.0 - 1e-9 { 1.0 } else { t }
        };
        match self.state {
            State::Idle => {
                self.last_amount = 0.0;
                InspectFrame::IDLE
            }
            State::Entering { visit, flight_sec } => {
                let t = progress(visit.start_sec, flight_sec);
                // The face may move while the camera flies (a turn already under way): aim at it.
                let to = face_centre.map_or(visit.to, |centre| CameraPose {
                    eye: visit.to.eye + (centre - visit.to.target),
                    target: centre,
                });
                if t >= 1.0 {
                    self.state = State::Inspecting { visit };
                }
                self.last_amount = ease(t);
                // The frame that arrives places the camera at the end, however long it took.
                InspectFrame {
                    key: Some(visit.key),
                    pose: Some(flight_pose(visit.from, to, t.min(1.0))),
                    target: (t >= 1.0).then_some(to.target),
                    amount: self.last_amount,
                    engaged: true,
                }
            }
            State::Inspecting { visit } => {
                self.last_amount = 1.0;
                InspectFrame {
                    key: Some(visit.key),
                    pose: None,
                    target: Some(face_centre.unwrap_or(visit.to.target)),
                    amount: 1.0,
                    engaged: true,
                }
            }
            State::Leaving {
                key,
                from,
                home,
                start_sec,
                flight_sec,
                amount,
            } => {
                let t = progress(start_sec, flight_sec);
                if t >= 1.0 {
                    self.state = State::Idle;
                    self.last_amount = 0.0;
                    return InspectFrame {
                        pose: Some(home),
                        target: Some(home.target),
                        ..InspectFrame::IDLE
                    };
                }
                self.last_amount = amount * (1.0 - ease(t));
                InspectFrame {
                    key: Some(key),
                    pose: Some(flight_pose(from, home, t)),
                    target: None,
                    amount: self.last_amount,
                    engaged: true,
                }
            }
        }
    }

    /// The inspected face's key, or `None`. Leaving counts as not inspecting.
    pub fn key(&self) -> Option<K> {
        match self.state {
            State::Entering { visit, .. } | State::Inspecting { visit } => Some(visit.key),
            State::Idle | State::Leaving { .. } => None,
        }
    }

    /// Whether anything is under way: flying in, at a face, or flying home.
    pub fn active(&self) -> bool {
        !matches!(self.state, State::Idle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(key: usize, centre: Vec3, normal: Vec3, distance: f32) -> InspectFace {
        InspectFace {
            key,
            centre,
            normal,
            distance,
        }
    }

    fn near(a: Vec3, b: Vec3) {
        assert!((a - b).length() < 1e-5, "{a} against {b}");
    }

    /// The default view: up and to the side of a 3³ cube.
    const HOME: CameraPose = CameraPose {
        eye: Vec3::new(4.2, 3.0, 6.0),
        target: Vec3::ZERO,
    };
    /// The top face of the piece at the cube's top front right.
    const TOP: Vec3 = Vec3::new(1.0, 1.5, 1.0);
    /// view.jsonc's inspect defaults: a 0.9 s flight, leaning 35°.
    const FLIGHT: InspectFlight = InspectFlight {
        flight_sec: 0.9,
        tilt_deg: 35.0,
    };

    #[test]
    fn looks_at_a_face_from_its_distance_leaning_toward_the_camera() {
        let pose = inspect_pose(TOP, Vec3::Y, HOME.eye, 1.5, 35.0);
        near(pose.target, TOP);
        let offset = pose.eye - TOP;
        assert!((offset.length() - 1.5).abs() < 1e-5);
        // 35° off the normal: up by cos 35°, along the face by sin 35°.
        assert!((offset.y / 1.5 - 35f32.to_radians().cos()).abs() < 1e-5);
        // Toward the camera's side of the face, not away from it.
        let toward = HOME.eye - TOP;
        assert!(offset.x * toward.x + offset.z * toward.z > 0.0);
        // Straight on, it still leans (along the face, some way).
        let straight = inspect_pose(TOP, Vec3::Y, Vec3::new(1.0, 9.0, 1.0), 1.5, 35.0);
        assert!((straight.eye.y - TOP.y - 1.5 * 35f32.to_radians().cos()).abs() < 1e-5);
    }

    #[test]
    fn eases_a_flight_from_one_pose_to_another() {
        let to = CameraPose {
            eye: Vec3::new(1.0, 3.0, 2.0),
            target: TOP,
        };
        near(flight_pose(HOME, to, 0.0).eye, HOME.eye);
        near(flight_pose(HOME, to, 1.0).eye, to.eye);
        near(flight_pose(HOME, to, 0.5).target, Vec3::new(0.5, 0.75, 0.5));
        // Eased: a tenth of the time is less than a tenth of the way.
        let early = flight_pose(HOME, to, 0.1).eye;
        assert!((early.x - HOME.eye.x).abs() < 0.1 * (to.eye.x - HOME.eye.x).abs());
    }

    #[test]
    fn flies_in_hands_the_camera_to_orbiting_and_flies_home() {
        let mut inspector = Inspector::default();
        assert_eq!(inspector.frame(0.0, None), InspectFrame::IDLE);
        assert!(!inspector.at_face());
        inspector.enter(face(7, TOP, Vec3::Y, 1.5), HOME, 1.0, FLIGHT);
        assert_eq!(inspector.key(), Some(7));
        // Flying in isn't at the face yet.
        assert!(!inspector.at_face());
        let start = inspector.frame(1.0, Some(TOP));
        assert_eq!(
            (start.key, start.amount, start.engaged),
            (Some(7), 0.0, true)
        );
        near(start.pose.unwrap().eye, HOME.eye);
        let middle = inspector.frame(1.45, Some(TOP));
        assert!((middle.amount - 0.5).abs() < 1e-9);
        // Arrived: the camera ends where the flight does; then the orbit camera has it.
        let arriving = inspector.frame(1.9, Some(TOP));
        assert_eq!((arriving.key, arriving.amount), (Some(7), 1.0));
        near(
            arriving.pose.unwrap().eye,
            inspect_pose(TOP, Vec3::Y, HOME.eye, 1.5, 35.0).eye,
        );
        near(arriving.target.unwrap(), TOP);
        let there = inspector.frame(1.916, Some(TOP));
        assert_eq!((there.key, there.pose, there.amount), (Some(7), None, 1.0));
        near(there.target.unwrap(), TOP);
        assert!(inspector.at_face());
        // The user orbits; leaving starts from wherever the camera is.
        let looked = CameraPose {
            eye: Vec3::new(2.0, 2.5, 1.0),
            target: TOP,
        };
        assert!(inspector.leave(looked, 5.0, FLIGHT));
        assert_eq!(inspector.key(), None);
        assert!(!inspector.at_face(), "flying home");
        let leaving = inspector.frame(5.45, Some(TOP));
        assert_eq!(
            (leaving.key, leaving.target, leaving.engaged),
            (Some(7), None, true)
        );
        assert!((leaving.amount - 0.5).abs() < 1e-9);
        let home = inspector.frame(5.9, Some(TOP));
        assert_eq!((home.key, home.amount, home.engaged), (None, 0.0, false));
        near(home.pose.unwrap().eye, HOME.eye);
        near(home.target.unwrap(), HOME.target);
        // Back to idle.
        assert_eq!(inspector.frame(9.0, None), InspectFrame::IDLE);
        assert!(!inspector.active());
    }

    #[test]
    fn lands_on_the_end_of_the_flight_even_when_the_next_frame_comes_long_after() {
        let mut inspector = Inspector::default();
        inspector.enter(face(7, TOP, Vec3::Y, 1.5), HOME, 0.0, FLIGHT);
        // A software GPU's frame: nine seconds.
        let late = inspector.frame(9.0, Some(TOP));
        let pose = late.pose.unwrap();
        near(
            pose.eye,
            inspect_pose(TOP, Vec3::Y, HOME.eye, 1.5, 35.0).eye,
        );
        near(pose.target, TOP);
        assert_eq!(late.amount, 1.0);
    }

    #[test]
    fn keeps_the_first_way_home_and_ignores_a_stray_leave() {
        let mut inspector = Inspector::default();
        assert!(!inspector.leave(HOME, 0.0, FLIGHT));
        assert!(!inspector.frame(0.0, None).engaged);
        inspector.enter(face(1, TOP, Vec3::Y, 1.5), HOME, 0.0, FLIGHT);
        inspector.frame(0.9, Some(TOP));
        let elsewhere = Vec3::new(-1.5, 0.0, 0.0);
        let looked = CameraPose {
            eye: Vec3::new(2.0, 3.0, 2.0),
            target: TOP,
        };
        inspector.enter(face(3, elsewhere, Vec3::NEG_X, 1.5), looked, 2.0, FLIGHT);
        assert_eq!(inspector.key(), Some(3));
        inspector.frame(2.9, Some(elsewhere));
        let there = CameraPose {
            eye: Vec3::new(-3.0, 0.0, 0.0),
            target: elsewhere,
        };
        inspector.leave(there, 4.0, FLIGHT);
        // A second leave while flying home is ignored.
        assert!(!inspector.leave(there, 4.1, FLIGHT));
        let home = inspector.frame(4.9, None);
        near(home.pose.unwrap().eye, HOME.eye);
    }

    #[test]
    fn follows_the_face_if_it_moves_while_flying_in() {
        let mut inspector = Inspector::default();
        inspector.enter(face(7, TOP, Vec3::Y, 1.5), HOME, 0.0, FLIGHT);
        let moved = TOP + Vec3::X;
        let arrived = inspector.frame(0.9, Some(moved));
        assert_eq!(arrived.amount, 1.0);
        near(arrived.pose.unwrap().target, moved);
        near(arrived.target.unwrap(), moved);
    }

    #[test]
    fn reads_the_flight_as_each_one_starts() {
        let mut inspector = Inspector::default();
        let straight = InspectFlight {
            flight_sec: 0.4,
            tilt_deg: 0.0,
        };
        inspector.enter(face(0, TOP, Vec3::Y, 1.5), HOME, 0.0, straight);
        // Straight down onto the face, with no tilt.
        let there = inspector.frame(0.4, Some(TOP)).pose.unwrap();
        near(there.eye, TOP + Vec3::Y * 1.5);
        let slow = InspectFlight {
            flight_sec: 2.0,
            tilt_deg: 35.0,
        };
        inspector.leave(there, 1.0, slow);
        // The way back takes the new time.
        assert_eq!(inspector.frame(2.0, Some(TOP)).key, Some(0));
        assert_eq!(inspector.frame(3.0, Some(TOP)).key, None);
    }

    #[test]
    fn leaving_mid_flight_starts_part_way_dimmed() {
        let mut inspector = Inspector::default();
        inspector.enter(face(2, TOP, Vec3::Y, 1.5), HOME, 0.0, FLIGHT);
        let half = inspector.frame(0.45, Some(TOP));
        assert!((half.amount - 0.5).abs() < 1e-9);
        inspector.leave(half.pose.unwrap(), 0.45, FLIGHT);
        let first = inspector.frame(0.45, Some(TOP));
        assert!((first.amount - 0.5).abs() < 1e-9);
        assert!(first.engaged);
    }
}
