# Testing

## The crate's tests

`pnpm test` (`cargo test`) runs what a made project carries:

| Test                 | What it holds                                                                                   |
| -------------------- | ----------------------------------------------------------------------------------------------- |
| `tests/shaders.rs`   | Every shader validates and translates to Metal; the device is asked for the inter-stage variables they use; the frame's block matches its WGSL twin ([shaders](3-shaders.md)) |
| `tests/gpu.rs`       | Frames drawn on a real GPU and read back: what's where on screen, a capture's size, a lost device started again |
| `tests/interface.rs` | The C interface from C's side, and the header in step with `src/ios.rs`                         |
| `tests/boundaries.rs`| The crate depends on saya and its allowlist alone                                              |
| unit tests in `src/` | The scene, the model, the motes' places                                                          |

**GPU tests run where there's an adapter**: a Mac, Linux with a GPU, or Linux with lavapipe
(`VK_ICD_FILENAMES` pointing at its ICD). Elsewhere they print "no GPU here" and pass, so a run on a
machine with none tests less than it seems: read the output for that line (with `SAYA_REQUIRE_GPU=1`
set, the C interface's test fails instead, as it should on a Mac). They check colours at
points the camera projects (the plinth's top, the floor, the sky), loosely, since GPUs round
differently. A capture's texture is sRGB (`CAPTURE_FORMAT`): a colour the shader writes in linear
light reads back encoded, so a test sampling for one compares with its sRGB encoding (linear 0.5
reads back as 188, not 128).

## The stills

`pnpm stills` draws the page on WebGPU on **SwiftShader**, Chromium's software GPU, and compares
each picture with the one recorded. Software, so a still comes out the same on any machine of an
OS (the pictures are kept by platform); a real GPU's rounding differs. The parts are
`@saya/tools/stills`:

- `stillsProject(...)` is a Playwright project of stills: the browser on SwiftShader by flag, each
  still at its viewport one device pixel to a CSS pixel, compared within a small tolerance (a few
  stray pixels may differ; a changed look moves thousands).
- `pageServer({ dir, port })` serves the page for them with `saya serve`, without watching.
- In a still's test: `assertSoftwareGpu(page)` fails if the browser ignored the flags (it would
  draw on the real GPU and differ only on another machine), `canvasRgba(page)` reads the offscreen
  page's capture, `png(rgba, width, height)` makes the picture, and `await expectStill(picture,
  "opening.png")` compares it with the one recorded.

Record after a change meant to alter the look with `pnpm stills:update`, and look at every changed
picture before keeping it. A change meant to draw nothing (a shader moved, a refactor) is shown so
by `SAYA_STILLS_EXACT=1 pnpm stills`: every pixel must then be the same to the byte, where the
usual comparison lets a few stray ones pass (and skips those it judges anti-aliased), and a still
that differs says how many pixels and where, with what was drawn beside the test's results.

A still sees only what one offscreen capture draws: a path only a frame on screen takes (the
surface, the presentation) needs a test on a live page.

## A live page

A page test that steers the live page (keys, the mouse, frames on screen) runs on the same software
GPU. On Linux, `softwareGpu()` puts Chromium's compositor on SwiftShader's Vulkan as well, and a
live page keeps its device as on a real GPU: a minute's probe drew 60 frames a second, every
frame's work finished and every read-back mapped. Composited in software (Chromium's choice for
SwiftShader on ANGLE's GL, and a Mac's page tests), Chromium has no shared image to show a WebGPU
canvas with: it destroys the device at the first frame shown, about once a second as the runner
starts the app again, and none of its work finishes first. Write live tests to hold either way:

- **Read the app only while one runs, in one read.** The page's readers (`__SAYA__`) answer null
  while it starts again; a second `evaluate` after a poll can land in a restart.
- **Count frames, not time.** A software GPU can hold a live page's frames up for seconds; hold a
  key until the walker has walked, and watch a stop over frames (the walk's `frames()`).
- **Carry the game over a loss** (`setup_again`): its match, its screen, what's held.
- **When one flakes, read the runner's trace.** `run`'s `trace` option hears every call it makes on
  the app (delivered, kept while it starts again, replayed after) and each restart's course, and
  its handle's `restarts()` counts them, right during one.

The app's log reaches the console (`tracing`'s INFO and above), so a test can read a warning there
too.

## On a real GPU

Labs or pages sharing one real GPU slow each other past a test's timeouts: run GPU-heavy browser
tests one at a time. A slow GPU hides a test's races as well as its speed. Read a device's frame
time beside its GPU time before saying what costs what.
