# Hosts

The same app on three platforms, and what each does differently.

## Files by name (`saya_run::files`)

A project keeps its own files (pictures, models, levels) in `assets/` and reads one by the name it
has there, the same call on every platform:

```rust
let bytes = saya_run::files::read("textures/ground.jpg").await?;
let pixels = saya_assets::images::decode(&bytes)?;
```

- **A window** reads `assets/` beside its binary; run by cargo (`cargo run`, `cargo test`), the
  crate's own `assets/`, which cargo names in `CARGO_MANIFEST_DIR`. `SAYA_ASSETS` names another
  folder, ahead of both (`pnpm check:ios` gives a test run in the simulator its crate's this way).
- **A page** fetches `assets/<name>` beside itself: `saya serve` serves the project's folder there,
  and `saya build` copies it to `web/assets/` (which git ignores), so `web/` is the whole page.
- **The iOS app**'s last build phase (`ios/Config/copy-assets.sh`) copies `assets/` into its
  bundle, beside its binary.

A name is a path inside the folder, its parts joined by `/`; one that would leave it (`..`, a
leading `/`) is refused. A file that isn't there is an error naming it and where it was looked
for (on a page, the fetch's status). Read files in the app's start, which is async on every
platform, so the first frame has them. Dotfiles aren't copied.

## The desktop window

`pnpm window` (`cargo run --` in the project). Metal on a Mac, Vulkan elsewhere: on Linux with no
GPU, lavapipe's software Vulkan draws it if `VK_ICD_FILENAMES` points at its ICD file. The runner's
flags:

| Flag                          | What it does                                                         |
| ----------------------------- | -------------------------------------------------------------------- |
| `--capture f.png`             | One frame, no window, written as a PNG                               |
| `--size WxH`                  | The window's size in points, a capture's in pixels                   |
| `--check`                     | One small frame, checked by the app's `check` (`WindowApp`)          |
| `--compare a.png b.png`       | Whether two frames are the same, to within `--tolerance N` levels    |

The example adds `--no-post` and `--view x,y,z` (a direction to look from).

Keys reach the app by their place and with their releases; another window taking the keyboard
releases every held key. While the app wants the mouse held (`pointer_lock`), a press over the
window takes it (locked where the platform can, kept inside the window on X11) and hides the
pointer, and the mouse's raw motion comes as `motion`; an Escape the app leaves alone lets go
first, and closes the window only when nothing is held. `fullscreen` makes the window borderless
over the whole screen. With saya-run's `pads` feature the window reads gamepads through gilrs,
which on Linux needs libudev's headers to build (`apt-get install libudev-dev`); saya's walk
(`saya-walk`) turns it on.

## The page

`pnpm dev` (`saya serve`): builds the module (`cargo build --target wasm32-unknown-unknown`, then
wasm-bindgen into `web/pkg/`), serves `web/` with `@saya/run` at `/saya-run/`, and rebuilds and
reloads on a save. `pnpm exec saya build --release` builds the release module, for a page served
elsewhere: `web/` with `web/pkg/` and `@saya/run`'s folder beside it.

- **The WebGPU fill.** Safari's WebGPU lacks properties wgpu reads (the subgroup sizes at least),
  and some browsers declare properties but leave them `undefined`; wgpu reads them into Rust numbers,
  so a debug build throws deep in its start and a release one asks for a device with a limit of 0.
  `web/main.js` runs `@saya/run/fill`'s `fillMissingWebGpu()` and `fillUndefinedWebGpu(adapter)`
  before the module first reads WebGPU. Keep them first.
- **The wasm-bindgen CLI** must be exactly the `wasm-bindgen` crate's version in `Cargo.lock`: the
  glue and the module are a matched pair. `saya build` checks and names the install command.
- **A lost device** is common in a browser (a tab backgrounded long, a headless browser's software
  GPU composited in software, at every frame shown): the runner starts the app again, as on every
  platform. Its handle counts the
  restarts (`restarts()`) and says whether one runs (`restarting()`), and its `trace` option hears
  every call it makes on the app (delivered, kept while the app starts again, replayed after) and
  each restart's course: what a page test that fails on a live page reads to see what reached the
  app, in what order.
- **Errors** thrown inside Rust's async code reach no promise: the runner reports them itself.
- **The log**: `tracing`'s events at INFO and above go to the console by level (a warning as
  `console.warn`), each line the program's name, the event's target and its message
  (`saya_run::log`). A page that sets its own subscriber before the app starts keeps it.
- **Frames** are timed by the animation frame's own timestamp, not when the callback runs, as a
  phone's display link is.
- `?offscreen` draws one frame into a capture and shows it on a 2D canvas, for a still (the same
  pixels on every machine) or a headless browser that can't present; the stills use it.
- **Keys** come pressed and released, with the DOM's `code` (the key's place) and `key` (what it
  prints); the window's blur releases every held one. A key for a text field or a focused button
  reaches neither the page's `onKey` nor the app.
- **The held mouse**: while the app's `pointer_lock` says so, the runner asks for pointer lock on a
  mouse's press over the canvas (the only time a browser grants it), and passes `movementX` and
  `movementY` as `motion`. The browser lets go on Escape by itself; the app hears `locked`.
- **The whole screen**: when `fullscreen`'s answer changes to yes, the next press or key asks for
  it (on the document, so the page's own panels stay).
- **Gamepads**: `navigator.getGamepads()` before each frame, those in the standard layout only.
  Some browsers show a pad only after one of its buttons is pressed.
- **The safe area**: the runner reads `env(safe-area-inset-*)` and passes how much of it falls on
  the canvas as the view's insets. A phone's browser fills them in only where the page's viewport
  says `viewport-fit=cover`, as the walk's page does.

## The iOS app

`pnpm ios` on a Mac with Xcode. `ios/` holds a small SwiftUI app round the crate's C interface:

- `src/ios.rs` makes the C functions with `saya_run::c_interface!`, named for the project
  (`orbit_start`, `orbit_frame`, `orbit_resize`, `orbit_touch`, …), and `ios/include/<name>.h`
  declares them; `tests/interface.rs` fails if the two differ. The key call takes the key's USB
  usage (`UIKey.keyCode`), the character it types (0 for none), whether it went down, and what's
  held; a shell calls it from `pressesBegan` and `pressesEnded`. Two names are a project's to add:
  `insets` (`safeAreaInsets`, from `safeAreaInsetsDidChange`) and `pads` (GameController's
  extended gamepads, flat, before each frame). Swift imports them as a module
  named `<Name>C` (a Swift app target and its C module can't share a name).
- The frame call takes the time now, in seconds (`<name>_frame(app, link.timestamp)`, the display
  link's), not a frame's length: the app works out each interval itself, as `App::frame(now_sec)`
  does on every host. A test of the interface that passed lengths (1/60 each time) ran one frame
  half a second long and then none.
- Xcode's first build phase (`ios/Config/build-rust.sh`) builds the crate as a static library for
  the simulator or the phone, asked of `cargo rustc --crate-type staticlib` so other builds don't
  make one. It runs cargo with a clean environment, as Xcode's own variables would send cargo's
  Mac-side builds (every build script) to the iOS SDK.
- Settings are `ios/Config/<Name>.xcconfig`; your signing (team, bundle identifier) goes in
  `ios/Config/Local.xcconfig`, which git ignores. The Xcode project is kept by hand and small: add
  Swift files to its folders (synchronized groups).
- The simulator's Metal passes 15 inter-stage values, not WebGPU's 16, and gives no device asked for
  more: ask for what your shaders use ([shaders](3-shaders.md)).
- An iOS app's main thread has 1 MB of stack (the simulator's 8 MB). A deep start goes on a larger
  stack switched to on that thread, never on a thread of its own: a start configures the surface,
  which sets the `CAMetalLayer`'s properties, and Core Animation commits that from whichever thread
  did it, laying out UIKit's windows there (an iPad stops the app for it). The C runner's start
  does this for you (`saya_run::c::on_large_stack`).
- Xcode 27 has no Simulator app: Device Hub shows simulators. `pnpm ios` opens whichever this
  Xcode has.
- The device's heat (`set_heat`) reaches only a phone's app: a governor lowers the drawing's size
  as it heats.
- The pointer's look (`cursor`) is shown only by the window's runner, as the window's cursor. A
  page sets its canvas's CSS `cursor` from the app, and a phone's shell draws its own: iPadOS has
  no hand cursor to ask for, so an app that wants one hides the system pointer over its view
  (`UIPointerStyle.hidden()`) and draws a hand where a `UIHoverGestureRecognizer` says the pointer
  is.
