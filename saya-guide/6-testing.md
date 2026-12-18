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
differently.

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

## On a real GPU

Labs or pages sharing one real GPU slow each other past a test's timeouts: run GPU-heavy browser
tests one at a time. A slow GPU hides a test's races as well as its speed. Read a device's frame
time beside its GPU time before saying what costs what.
