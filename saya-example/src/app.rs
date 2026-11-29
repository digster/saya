//! The example as an app (graphics library plan, checkpoint 3): what it answers saya-run's
//! runners, once, for the desktop window (`src/main.rs`), the page (`src/web.rs`) and the phone's
//! C interface (`src/ios.rs`). Everything it does is the [`Example`]'s own; this file only says
//! which of its calls each of the runner's is.

use glam::Vec3;
use saya_run::{App, Drawn, Phase, Pointer, Readback, Start, View, WheelMode};

use crate::{Example, Options, look};

impl App for Example {
    type Setup = Options;

    async fn start(start: Start, options: Options) -> Result<Self, String> {
        let drawing = start.view.drawing(look::MAX_PIXEL_RATIO);
        Example::new(
            start.instance,
            start.surface,
            (drawing.width, drawing.height),
            drawing.pixel_ratio,
            options,
        )
        .await
        .map_err(|e| e.to_string())
    }

    fn device(&self) -> &wgpu::Device {
        Example::device(self)
    }

    /// The camera glides on by the time since the last frame, then a frame is drawn. The first
    /// frame, and the first after being away, has no interval.
    fn frame(&mut self, now_sec: f64) -> Result<Drawn, String> {
        let dt = self
            .last_sec
            .map_or(0.0, |last| (now_sec - last).clamp(0.0, 0.25));
        self.last_sec = now_sec.is_finite().then_some(now_sec);
        let before = self.frames();
        Example::frame(self, dt as f32).map_err(|e| e.to_string())?;
        Ok(Drawn {
            first: before == 0 && self.frames() == 1,
            close: false,
        })
    }

    fn resize(&mut self, view: View) {
        let drawing = view.drawing(look::MAX_PIXEL_RATIO);
        Example::resize(self, drawing.width, drawing.height, drawing.pixel_ratio);
    }

    fn pointer(&mut self, phase: Phase, pointer: Pointer) {
        let Pointer {
            id,
            kind,
            button,
            x,
            y,
            ..
        } = pointer;
        match phase {
            Phase::Down => self.pointer_down(id, kind, button, x, y),
            Phase::Move => self.pointer_move(id, x, y),
            Phase::Up | Phase::Cancel => self.pointer_up(id),
        }
    }

    fn wheel(&mut self, delta_y: f32, mode: WheelMode, pinch: bool) {
        Example::wheel(self, delta_y, mode, pinch);
    }

    fn magnify(&mut self, delta: f32) {
        Example::magnify(self, delta);
    }

    fn set_active(&mut self, active: bool) {
        // Back from away, the first frame glides by nothing rather than by the time away.
        if !active {
            self.last_sec = None;
        }
    }

    fn capture(&mut self, width: u32, height: u32) -> Result<Readback, String> {
        let read = Example::capture(self, width, height).map_err(|e| e.to_string())?;
        Ok(Box::pin(
            async move { read.await.map_err(|e| e.to_string()) },
        ))
    }

    /// After a lost device the camera stands where it was: its direction and its distance.
    fn setup_again(&self, options: &Options) -> Options {
        let toward = self.camera().eye() - Vec3::from(look::TARGET);
        Options {
            look_from: Some(toward.to_array()),
            distance: Some(toward.length()),
            ..*options
        }
    }
}

/// Reads `--no-post` and `--view x,y,z` (the window's), or `post=off` and `view=x,y,z` (the
/// page's query, already split), into the options.
fn options_from<'a>(
    words: impl Iterator<Item = (&'a str, Option<&'a str>)>,
) -> Result<Options, String> {
    let mut options = Options::default();
    for (name, value) in words {
        match (name, value) {
            ("post", Some("off")) | ("--no-post", None) => options.post = false,
            ("post", Some(_)) => {}
            ("view" | "--view", Some(text)) => options.look_from = Some(view_of(text)?),
            ("--view", None) => return Err("--view needs x,y,z".into()),
            ("offscreen", _) => {}
            (other, _) => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(options)
}

/// `x,y,z`: a direction to look from, toward the box.
fn view_of(text: &str) -> Result<[f32; 3], String> {
    let parts: Vec<f32> = text
        .split(',')
        .map(|p| p.trim().parse().map_err(|_| format!("not a number: {p}")))
        .collect::<Result<_, _>>()?;
    let [x, y, z] = parts[..] else {
        return Err(format!("a view is x,y,z, not {text}"));
    };
    if [x, y, z].iter().any(|n| !n.is_finite()) || Vec3::new(x, y, z).length() < 1e-6 {
        return Err(format!("a view is a direction, not {text}"));
    }
    Ok([x, y, z])
}

#[cfg(not(target_arch = "wasm32"))]
mod window {
    use glam::Vec3;
    use saya_run::window::WindowApp;

    use crate::{Example, Image, Options};

    impl WindowApp for Example {
        const NAME: &'static str = "saya-example";
        const USAGE: &'static str = "[--no-post] [--view x,y,z]";
        // The crate's own name, so a project made from the example is titled for itself.
        const TITLE: &'static str = env!("CARGO_PKG_NAME");
        const HINT: &'static str = "Drag to orbit, scroll or pinch to zoom, Esc closes.";
        const CHECK_SIZE: (u32, u32) = (320, 200);

        /// `--no-post`, and `--view x,y,z` with its value.
        fn setup(args: &[String]) -> Result<Options, String> {
            let mut words = Vec::new();
            let mut args = args.iter();
            while let Some(arg) = args.next() {
                let value = (arg == "--view").then(|| args.next()).flatten();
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

        /// The box's top is orange, the floor beside it lit and the sky above it blue: the
        /// pipelines built, the sky was painted, the light reached the scene and the passes after
        /// it ran.
        fn check(&self, frame: &Image) -> Result<String, String> {
            let size = (frame.width, frame.height);
            let at = |p: Vec3| {
                let px = self.to_pixels(p, size);
                frame.pixel(px.x as u32, px.y as u32)
            };
            let top = at(Vec3::new(0.0, 1.0, 0.0));
            let floor = at(Vec3::new(-1.5, 0.0, 1.5));
            let sky = frame.pixel(size.0 / 2, 2);
            if !(top[0] > top[2] + 40 && top[0] > 60) {
                return Err(format!("the box's top isn't orange: {top:?}"));
            }
            if floor[1] < 40 {
                return Err(format!("the floor isn't lit: {floor:?}"));
            }
            if !(sky[2] > sky[0] && sky[2] > 60) {
                return Err(format!("the sky isn't blue: {sky:?}"));
            }
            Ok(format!(
                "ok on {} (post-processing {}): box top {top:?}, floor {floor:?}, sky {sky:?}",
                self.adapter(),
                if self.post_processing() { "on" } else { "off" },
            ))
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl saya_run::web::WebApp for Example {
    const NAME: &'static str = "saya-example";

    /// `post=off` and `view=x,y,z` from the page's address (commas may come encoded).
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
    fn reads_how_the_example_opens() {
        assert_eq!(words(&[]).unwrap(), Options::default());
        let options = words(&[("--no-post", None), ("--view", Some("1,0.5,-2"))]).unwrap();
        assert_eq!(
            options,
            Options {
                post: false,
                look_from: Some([1.0, 0.5, -2.0]),
                distance: None,
            }
        );
        let page = words(&[
            ("post", Some("off")),
            ("view", Some("0,1,0")),
            ("offscreen", None),
        ]);
        assert_eq!(page.unwrap().look_from, Some([0.0, 1.0, 0.0]));
        assert!(words(&[("post", Some("on"))]).unwrap().post);
    }

    #[test]
    fn says_what_was_wrong() {
        assert!(words(&[("--view", Some("1,2"))]).is_err());
        assert!(words(&[("--view", Some("1,x,2"))]).is_err());
        assert!(
            words(&[("--view", Some("0,0,0"))])
                .unwrap_err()
                .contains("direction")
        );
        assert!(words(&[("--view", None)]).is_err());
        assert!(words(&[("--seed", None)]).unwrap_err().contains("--seed"));
    }
}
