# Hosts

The same app on three platforms, and what each does differently.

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
  GPU every second): the runner starts the app again, as on every platform.
- **Errors** thrown inside Rust's async code reach no promise: the runner reports them itself.
- **Frames** are timed by the animation frame's own timestamp, not when the callback runs, as a
  phone's display link is.
- `?offscreen` draws one frame into a capture and shows it on a 2D canvas, for a headless browser
  that can't present; the stills use it.

## The iOS app

`pnpm ios` on a Mac with Xcode. `ios/` holds a small SwiftUI app round the crate's C interface:

- `src/ios.rs` makes the C functions with `saya_run::c_interface!`, named for the project
  (`orbit_start`, `orbit_frame`, `orbit_resize`, `orbit_touch`, …), and `ios/include/<name>.h`
  declares them; `tests/interface.rs` fails if the two differ. Swift imports them as a module
  named `<Name>C` (a Swift app target and its C module can't share a name).
- Xcode's first build phase (`ios/Config/build-rust.sh`) builds the crate as a static library for
  the simulator or the phone, asked of `cargo rustc --crate-type staticlib` so other builds don't
  make one. It runs cargo with a clean environment, as Xcode's own variables would send cargo's
  Mac-side builds (every build script) to the iOS SDK.
- Settings are `ios/Config/<Name>.xcconfig`; your signing (team, bundle identifier) goes in
  `ios/Config/Local.xcconfig`, which git ignores. The Xcode project is kept by hand and small: add
  Swift files to its folders (synchronized groups).
- The simulator's Metal passes 15 inter-stage values, not WebGPU's 16, and gives no device asked for
  more: ask for what your shaders use ([shaders](3-shaders.md)).
- An iOS app's main thread has 1 MB of stack (the simulator's 8 MB): start the app off it if its
  start is deep. The C runner starts it on a larger stack.
- Xcode 27 has no Simulator app: Device Hub shows simulators. `pnpm ios` opens whichever this
  Xcode has.
- The device's heat (`set_heat`) reaches only a phone's app: a governor lowers the drawing's size
  as it heats.
- The pointer's look (`cursor`) is shown only by the window's runner, as the window's cursor. A
  page sets its canvas's CSS `cursor` from the app, and a phone's shell draws its own: iPadOS has
  no hand cursor to ask for, so an app that wants one hides the system pointer over its view
  (`UIPointerStyle.hidden()`) and draws a hand where a `UIHoverGestureRecognizer` says the pointer
  is.
