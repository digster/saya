//! The walk as an app (the additions plan, checkpoint 2): what it answers saya-run's runners, once,
//! for the desktop window (`src/main.rs`) and the page (`src/web.rs`). It's where the plan's input
//! is used: keys by their place and their releases, the mouse held for looking, gamepads and the
//! whole screen.

use glam::Vec2;
use saya_run::{
    App, Code, Drawn, KeyEvent, Pad, Phase, Pointer, PointerKind, Readback, Start, View,
};

use crate::{Antialias, Options, View as WalkView, Walk, look};

impl App for Walk {
    type Setup = Options;

    async fn start(start: Start, options: Options) -> Result<Self, String> {
        let drawing = start.view.drawing(look::MAX_PIXEL_RATIO);
        let mut walk = Walk::new(
            start.instance,
            start.surface,
            (drawing.width, drawing.height),
            drawing.pixel_ratio,
            options,
        )
        .await
        .map_err(|e| e.to_string())?;
        walk.set_insets(start.view.insets);
        Ok(walk)
    }

    fn device(&self) -> &wgpu::Device {
        Walk::device(self)
    }

    /// The walker steps by the time since the last frame, then a frame is drawn. The first frame,
    /// and the first after being away, has no interval.
    fn frame(&mut self, now_sec: f64) -> Result<Drawn, String> {
        let dt = self
            .last_sec
            .map_or(0.0, |last| (now_sec - last).clamp(0.0, 0.25));
        self.last_sec = now_sec.is_finite().then_some(now_sec);
        let before = self.frames();
        Walk::frame(self, dt as f32).map_err(|e| e.to_string())?;
        Ok(Drawn {
            first: before == 0 && self.frames() == 1,
            close: false,
        })
    }

    fn resize(&mut self, view: View) {
        let drawing = view.drawing(look::MAX_PIXEL_RATIO);
        Walk::resize(self, drawing.width, drawing.height, drawing.pixel_ratio);
        self.set_insets(view.insets);
    }

    /// Where the mouse isn't held, its main button dragged looks round; while it's held its presses
    /// do nothing more (the motion turns the walker). A finger on the left half of the view walks,
    /// one on the right half looks round.
    fn pointer(&mut self, phase: Phase, pointer: Pointer) {
        let at = Vec2::new(pointer.x, pointer.y);
        if pointer.kind != PointerKind::Mouse {
            let width = self.view_width();
            let input = self.input();
            match phase {
                Phase::Down => input.touch_down(pointer.id, at, width),
                Phase::Move => input.touch_move(pointer.id, at),
                Phase::Up | Phase::Cancel => input.touch_up(pointer.id),
            }
            return;
        }
        if self.mouse_held() {
            return;
        }
        let input = self.input();
        match phase {
            Phase::Down if pointer.button == 0 => input.drag_from(pointer.id, at),
            Phase::Move => input.drag_to(pointer.id, at),
            Phase::Up | Phase::Cancel => input.drag_end(pointer.id),
            Phase::Down => {}
        }
    }

    /// W, A, S and D (by their place), the arrows, Q and E, and Shift steer; F asks for the whole
    /// screen or stops asking; V changes the view; G draws surfaces as facets or not; B draws the
    /// kept copies' boxes or not.
    fn key(&mut self, event: KeyEvent) -> bool {
        let pressed = event.down && !event.modifiers.repeat;
        match event.code {
            Code::KeyF => {
                if pressed {
                    let fullscreen = !self.wants_fullscreen();
                    self.set_wants_fullscreen(fullscreen);
                }
                true
            }
            Code::KeyV => {
                if pressed {
                    let next = self.view().next();
                    self.set_view(next);
                }
                true
            }
            Code::KeyG => {
                if pressed {
                    let facets = !self.facets();
                    self.set_facets(facets);
                }
                true
            }
            Code::KeyB => {
                if pressed {
                    let boxes = !self.boxes();
                    self.set_boxes(boxes);
                }
                true
            }
            _ => self.input().key(event),
        }
    }

    /// The mouse is held for looking whenever the walk runs: a press over it takes the hold.
    fn pointer_lock(&self) -> bool {
        true
    }

    /// The press that took the hold began a drag, which the held mouse's motion replaces: it ends
    /// there, so it can't carry on once the mouse is let go.
    fn locked(&mut self, locked: bool) {
        self.set_mouse_held(locked);
        self.input().stop_drag();
    }

    fn motion(&mut self, dx: f32, dy: f32) {
        self.input().motion(dx, dy);
    }

    fn fullscreen(&self) -> bool {
        self.wants_fullscreen()
    }

    fn pads(&mut self, pads: &[Pad]) {
        self.input().pads(pads);
    }

    fn set_active(&mut self, active: bool) {
        // Back from away, the first frame steps by nothing rather than by the time away; and
        // nothing held while away goes on by itself.
        if !active {
            self.last_sec = None;
            self.input().release();
        }
    }

    fn capture(&mut self, width: u32, height: u32) -> Result<Readback, String> {
        let read = Walk::capture(self, width, height).map_err(|e| e.to_string())?;
        Ok(Box::pin(
            async move { read.await.map_err(|e| e.to_string()) },
        ))
    }

    /// After a lost device the walker stands where they were, looking the same way.
    fn setup_again(&self, options: &Options) -> Options {
        let walker = self.walker();
        let at = walker.position();
        Options {
            at: Some([at.x, at.z]),
            yaw: Some(walker.yaw()),
            pitch: Some(walker.pitch()),
            view: self.view(),
            facets: self.facets(),
            boxes: self.boxes(),
            time: Some(self.elapsed()),
            ..*options
        }
    }
}

/// Reads `--no-post`, `--at x,z`, `--turn degrees`, `--pitch degrees`, `--view name`,
/// `--facets`, `--boxes`, `--antialias name`, `--figures n` and `--time seconds` (the window's),
/// or `post=off`, `at=x,z`, `turn=degrees`, `pitch=degrees`, `view=name`, `facets=on`,
/// `boxes=on`, `antialias=name`, `figures=n` and `time=seconds` (the page's query, already
/// split), into the options. A turn is to the left of facing −Z; a pitch up; a view `first`,
/// `follow` or `above`; antialiasing `msaa`, `traa` or `off`; figures on the loop up to 1000.
fn options_from<'a>(
    words: impl Iterator<Item = (&'a str, Option<&'a str>)>,
) -> Result<Options, String> {
    let mut options = Options::default();
    for (name, value) in words {
        let name = name.trim_start_matches("--");
        match (name, value) {
            ("post", Some("off")) | ("no-post", None) => options.post = false,
            ("post", Some(_)) => {}
            ("facets", None | Some("on")) => options.facets = true,
            ("boxes", None | Some("on")) => options.boxes = true,
            ("boxes", Some("off")) => options.boxes = false,
            ("boxes", Some(text)) => return Err(format!("boxes are on or off, not {text}")),
            ("facets", Some("off")) => options.facets = false,
            ("facets", Some(text)) => return Err(format!("facets are on or off, not {text}")),
            ("at", Some(text)) => options.at = Some(place_of(text)?),
            ("turn", Some(text)) => options.yaw = Some(degrees_of(text)?.to_radians()),
            ("pitch", Some(text)) => options.pitch = Some(degrees_of(text)?.to_radians()),
            ("view", Some(text)) => {
                options.view = WalkView::named(text)
                    .ok_or_else(|| format!("a view is first, follow or above, not {text}"))?;
            }
            ("figures", Some(text)) => {
                options.figures = text
                    .trim()
                    .parse()
                    .ok()
                    .filter(|&n: &usize| n <= 1000)
                    .ok_or_else(|| format!("figures are a count up to 1000, not {text}"))?;
            }
            ("time", Some(text)) => {
                options.time = Some(
                    text.trim()
                        .parse::<f64>()
                        .ok()
                        .filter(|t| t.is_finite() && *t >= 0.0)
                        .ok_or_else(|| format!("a time is seconds, not {text}"))?,
                );
            }
            ("antialias", Some(text)) => {
                options.antialias = Antialias::named(text)
                    .ok_or_else(|| format!("antialiasing is msaa, traa or off, not {text}"))?;
            }
            ("at" | "turn" | "pitch" | "view" | "antialias" | "figures" | "time", None) => {
                return Err(format!("--{name} needs a value"));
            }
            ("offscreen", _) => {}
            (other, _) => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(options)
}

/// `x,z`: a place on the floor.
fn place_of(text: &str) -> Result<[f32; 2], String> {
    let parts: Vec<f32> = text
        .split(',')
        .map(|p| p.trim().parse().map_err(|_| format!("not a number: {p}")))
        .collect::<Result<_, _>>()?;
    match parts[..] {
        [x, z] if x.is_finite() && z.is_finite() => Ok([x, z]),
        _ => Err(format!("a place is x,z on the floor, not {text}")),
    }
}

/// Degrees, finite.
fn degrees_of(text: &str) -> Result<f32, String> {
    text.trim()
        .parse::<f32>()
        .ok()
        .filter(|d| d.is_finite())
        .ok_or_else(|| format!("not a number of degrees: {text}"))
}

#[cfg(not(target_arch = "wasm32"))]
mod window {
    use glam::Vec3;
    use saya_run::window::WindowApp;

    use crate::{Image, Options, Walk};

    impl WindowApp for Walk {
        const NAME: &'static str = "saya-walk";
        const USAGE: &'static str = "[--no-post] [--at x,z] [--turn degrees] [--pitch degrees] \
             [--view first|follow|above] [--facets] [--boxes] [--antialias msaa|traa|off] \
             [--figures n] [--time seconds]";
        const TITLE: &'static str = env!("CARGO_PKG_NAME");
        const HINT: &'static str = "Click to look round with the mouse, W A S D to walk, Shift to \
                                    run, a gamepad's sticks, V for another view, G for facets, B \
                                    for boxes, F for the whole screen; Esc lets go of the mouse, \
                                    then closes.";
        const CHECK_SIZE: (u32, u32) = (320, 200);

        /// `--no-post`, `--facets` and `--boxes`, and `--at`, `--turn`, `--pitch`, `--view` and
        /// `--antialias` with their values.
        fn setup(args: &[String]) -> Result<Options, String> {
            let mut words = Vec::new();
            let mut args = args.iter();
            while let Some(arg) = args.next() {
                let takes = matches!(
                    arg.as_str(),
                    "--at"
                        | "--turn"
                        | "--pitch"
                        | "--view"
                        | "--antialias"
                        | "--figures"
                        | "--time"
                );
                let value = takes.then(|| args.next()).flatten();
                words.push((arg.as_str(), value.map(String::as_str)));
            }
            super::options_from(words.into_iter())
        }

        fn size(_: &Options) -> (u32, u32) {
            (960, 600)
        }

        fn gpu(&self) -> String {
            self.adapter()
        }

        /// From the opening place: the box's face toward the walker orange, the floor before it
        /// lit and the sky above blue: the pipelines built, the sky painted, the light reached
        /// the scene and the passes after it ran.
        fn check(&self, frame: &Image) -> Result<String, String> {
            let size = (frame.width, frame.height);
            // A point the walker can't see from here (behind them, off the frame) is an error,
            // not a pixel read past the frame's end.
            let at = |p: Vec3, what: &str| {
                let px = self.to_pixels(p, size);
                let inside =
                    px.x >= 0.0 && px.y >= 0.0 && px.x < size.0 as f32 && px.y < size.1 as f32;
                let ahead = self.camera().ahead(p);
                (inside && ahead)
                    .then(|| frame.pixel(px.x as u32, px.y as u32))
                    .ok_or_else(|| format!("{what} isn't in the frame from here"))
            };
            let face = at(Vec3::new(0.1, 0.5, 0.5), "the box's face")?;
            let floor = at(Vec3::new(-1.0, 0.0, 3.0), "the floor before the box")?;
            let sky = frame.pixel(size.0 / 2, 2);
            if !(face[0] > face[2] + 40 && face[0] > 60) {
                return Err(format!("the box's face isn't orange: {face:?}"));
            }
            if floor[1] < 40 {
                return Err(format!("the floor isn't lit: {floor:?}"));
            }
            if !(sky[2] > sky[0] && sky[2] > 60) {
                return Err(format!("the sky isn't blue: {sky:?}"));
            }
            Ok(format!(
                "ok on {} (post-processing {}): box {face:?}, floor {floor:?}, sky {sky:?}",
                self.adapter(),
                if self.post_processing() { "on" } else { "off" },
            ))
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl saya_run::web::WebApp for Walk {
    const NAME: &'static str = "saya-walk";

    /// `post=off`, `at=x,z`, `turn=degrees`, `pitch=degrees`, `view=name`, `facets=on`,
    /// `boxes=on` and `antialias=name` from the page's address (commas may come encoded).
    fn setup(query: &str) -> Result<Options, String> {
        let decoded = query.replace("%2C", ",").replace("%2c", ",");
        options_from(
            decoded
                .split('&')
                .filter(|pair| !pair.is_empty())
                .map(|pair| match pair.split_once('=') {
                    Some((name, value)) => (name, Some(value)),
                    None => (pair, None),
                }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words<'a>(list: &[(&'a str, Option<&'a str>)]) -> Result<Options, String> {
        options_from(list.iter().copied())
    }

    #[test]
    fn reads_how_the_walk_opens() {
        assert_eq!(words(&[]).unwrap(), Options::default());
        let options = words(&[
            ("--no-post", None),
            ("--at", Some("2,-3.5")),
            ("--turn", Some("90")),
        ])
        .unwrap();
        assert!(!options.post);
        assert!(!options.facets);
        assert_eq!(options.at, Some([2.0, -3.5]));
        assert!((options.yaw.unwrap() - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        let page = words(&[
            ("post", Some("off")),
            ("pitch", Some("-10")),
            ("view", Some("above")),
            ("facets", Some("on")),
            ("offscreen", None),
        ])
        .unwrap();
        assert!(!page.post);
        assert!(page.facets);
        assert!(words(&[("--facets", None)]).unwrap().facets);
        assert_eq!(page.antialias, Antialias::Msaa, "MSAA unless asked");
        assert!(!page.boxes);
        assert_eq!(page.figures, look::FIGURES);
        assert_eq!(page.time, None);
        let many = words(&[("figures", Some("100")), ("time", Some("1.25"))]).unwrap();
        assert_eq!((many.figures, many.time), (100, Some(1.25)));
        assert!(words(&[("boxes", Some("on"))]).unwrap().boxes);
        assert!(words(&[("--boxes", None)]).unwrap().boxes);
        assert_eq!(
            words(&[("--antialias", Some("traa"))]).unwrap().antialias,
            Antialias::Traa
        );
        assert_eq!(
            words(&[("antialias", Some("off"))]).unwrap().antialias,
            Antialias::Off
        );
        assert!(page.pitch.unwrap() < 0.0);
        assert_eq!(page.view, WalkView::Above);
    }

    #[test]
    fn says_what_was_wrong() {
        assert!(words(&[("--at", Some("1"))]).is_err());
        assert!(words(&[("at", Some("1,x"))]).is_err());
        assert!(words(&[("turn", Some("north"))]).is_err());
        assert!(
            words(&[("view", Some("sideways"))])
                .unwrap_err()
                .contains("above")
        );
        assert!(words(&[("--pitch", None)]).unwrap_err().contains("--pitch"));
        assert!(
            words(&[("facets", Some("maybe"))])
                .unwrap_err()
                .contains("maybe")
        );
        assert!(
            words(&[("antialias", Some("fxaa"))])
                .unwrap_err()
                .contains("fxaa")
        );
        assert!(words(&[("figures", Some("lots"))]).is_err());
        assert!(words(&[("time", Some("-1"))]).is_err());
        assert!(
            words(&[("--antialias", None)])
                .unwrap_err()
                .contains("--antialias")
        );
        assert!(words(&[("--seed", None)]).unwrap_err().contains("seed"));
    }
}
