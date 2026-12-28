# A frame

A project writes its app once, as saya-run's `App`, and a runner drives it on each platform: the
desktop window's, the page's and the phone's C interface's. The runners do what each platform does
alone (a window's events, a page's animation frames, a phone's display link) and turn it into the
same calls. A made project's app is `src/app.rs` round the renderer in `src/lib.rs`.

## What an app answers

`saya_run::App` (every call on one thread, the runner's; times in seconds on the runner's own
monotonic clock; positions and sizes in points: a page's CSS pixels, UIKit's points, a window's
logical pixels):

| Call                                   | When                                                                                   |
| -------------------------------------- | -------------------------------------------------------------------------------------- |
| `type Setup`                           | What the app starts from besides the GPU: its content, its options. Cloned and kept    |
| `start(start, setup)`                  | Once: make the device from `start` (its instance, surface or none, and `View`), build every pipeline, read what it reads. A first frame shouldn't stall, so build everything here |
| `device()`                             | The device it draws with: the runner waits on it for a capture and hears from it when it's lost |
| `frame(now_sec)`                       | Once a display refresh: advance to `now_sec` and draw. Returns `Drawn` (`first`: the first frame shown; `close`: the app has finished). A frame the surface can't give (hidden, resizing) is skipped, not an error |
| `resize(view)`                         | The view changed size or scale (`View`: width and height in points, pixels per point, and `insets`: how far in from each edge a phone's notch, corners and home bar leave it clear) |
| `pointer(phase, pointer)`              | A pointer went down, moved, up or was cancelled (`Pointer`: id, kind, button, x and y in points, time, modifiers) |
| `wheel(delta_y, mode, pinch)`          | A wheel turned; `pinch` for a trackpad's pinch (a page's Ctrl-wheel)                   |
| `magnify(delta)`                       | A trackpad's pinch as a share of the distance (macOS, Safari's gesture events)         |
| `key(event) -> bool`                   | A key went down or up (`KeyEvent`: `code`, the key by its place, as the DOM names it; `key`, what it prints, if anything; `down`; `modifiers`). Return whether the app used it: a window closes on an Escape press no app wanted, a page lets the browser have it. A game reads `code` (W, A, S and D are the same four keys on any layout); a shortcut reads `event.pressed()`, what a press prints. A release comes once, after its press; every held key is released when the app loses the keyboard, and pressed again (with no print) for the app a lost device starts again |
| `set_active(active)`                   | Going away (hidden, backgrounded) or back. Back, the first frame's interval is none, not the time away |
| `set_heat(heat)`                       | The device's heat changed (iOS's thermal state): draw smaller, or less often           |
| `pointer_lock() -> bool`               | Whether the app wants the mouse held for looking round. The runner takes the hold on the next press over the view while it says so (a browser gives it only then), hides the pointer, and passes the mouse's motion instead of its moves; Escape, or the app saying no, lets go |
| `locked(locked)`                       | The runner took the hold, or lost it                                                   |
| `motion(dx, dy)`                       | The held mouse moved, in about a point each (unaccelerated where the platform gives raw motion) |
| `fullscreen() -> bool`                 | Whether the app wants the whole screen. The runner acts when the answer changes; a page asks the browser on the next press or key. Left by the platform's own key, it stays left until the answer changes again |
| `pads(pads)`                           | The connected gamepads (`Pad`: an id, 17 buttons and 4 axes in the standard layout, as browsers give them), before each frame while there are any, and once with none after the last goes. The window's runner reads them with the `pads` feature (gilrs: libudev's headers on Linux) |
| `cursor() -> Cursor`                   | What the pointer shows over the view now (`Cursor`: `Default`, `Pointer`, `Grab`, `Grabbing`, as CSS names them, and `Hidden`, its `none`, for an app that draws what the pointer holds itself). The window's runner asks after each batch of events and frames and shows it; a page or a phone asks the app itself. A mouse's hover is a `Move` with no button down |
| `capture(width, height)`               | Draw a frame into a texture and read it back as RGBA (`Readback`, a future), without touching the screen |
| `setup_again(&setup) -> Setup`         | After a lost device, the setup to start again from: by default the first. Carry over what you can (the example keeps where its camera is) |

Only `start`, `device`, `frame`, `resize`, `pointer` and `capture` are required; the rest have
defaults that do nothing.

Act on a key's press as it comes, as on a click (or keep both for the next frame, together):
keeping presses for the frame while acting on clicks at once acts them out of order whenever a
frame falls between a press and a later click, which a slow frame makes likely (soccer-sim's menu
undid a click so on the software GPU). A game that steps at a fixed rate counts its time in `f64`:
1/120 of a second in `f32` is a hair long, and summed it ran 119 steps in a second.

The desktop window also asks `saya_run::window::WindowApp` of it: its `NAME`, `USAGE`, `TITLE` and
`HINT`, `setup(args)` from its own command-line arguments, `size(setup)`, `gpu()` (a line naming
the adapter) and `check(frame)` (what `--check` makes of a frame: `Ok` with what it saw, or `Err`
with what's wrong). `--check` starts from the setup `checking(setup)` gives (the arguments' own
unless the app says otherwise): a game that opens on a menu, or keeps Escape for its pause, can be
checked on a plain scene. A window closes on an Escape press the app leaves alone (`key` returns
false), so such a game returns false on the screen it opens on.

## A lost device

A GPU can lose its device: a phone back from the background, a browser dropping a tab's, a driver
resetting. Every runner hears it (`device()`'s lost callback) and starts the app again on a new
device from `setup_again`, through saya-run's `Driver`, which keeps the setup. An app needn't do
anything but make what it carries over part of its setup: a game carries its match and what's
held, so a loss mid-match goes unnoticed. Headless Chromium on SwiftShader, composited in software
(as on a Mac's page tests), loses a live page's device at every frame shown, so the page's tests
there see this constantly ([testing](6-testing.md#a-live-page)).

## The runners

| Platform | The project's file | What it is                                                                        |
| -------- | ------------------ | --------------------------------------------------------------------------------- |
| Desktop  | `src/main.rs`      | One line: `saya_run::window::run::<App>(std::env::args().skip(1))`. The window, and `--capture`, `--check`, `--compare`, `--size` |
| Page     | `src/web.rs`, `web/main.js` | `saya_run::web_app!(WebApp, App)` makes a wasm-bindgen class; `main.js` hands it to `@saya/run`'s `run`, which sizes the canvas, sends the DOM's events and asks for frames |
| iOS      | `src/ios.rs`, `ios/` | `saya_run::c_interface!` makes C functions named for the project (`orbit_start`, `orbit_frame`, …), declared in `ios/include/<name>.h`; the Swift app calls them from a display link |

The page's runner draws only into captures with `?offscreen` (one frame into a texture, read back
and shown on a 2D canvas, the same on every machine), which is how the stills are drawn.

## The drawing's size

`saya_run::Drawing` turns a view and a pixel ratio into the drawing's size in pixels (capped, as
the example caps it at 2 pixels a point: `look::MAX_PIXEL_RATIO`), and `saya_run::Governor` lowers
it when frames run slow or the device runs hot (`Heat`), and raises it again when there's room.
