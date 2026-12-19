# What projects on saya wished for

Two projects built on saya `v0.4.0` wrote down what they had to make for themselves that saya
could own, and what building on saya taught them: soccer-sim's
[`docs/for-saya.md`](https://github.com/digster/soccer-sim/blob/main/docs/for-saya.md) (read at
`c95329f`, 21 entries) and sandcastle-sim's
[`docs/saya-wishes.md`](https://github.com/digster/sandcastle-sim/blob/main/docs/saya-wishes.md)
(read at `5911202`, 12 wishes). This is what came of them: each entry checked against saya's code
(at `95bfc3a`, 18 December 2026), weighed, and either taken, left for a plan of its own, left out
with the reason, or given a line in the guide. The user chose (18 December) to take the faults,
the small additions, the look at the live page on SwiftShader and the guide's lines; the widget
layer waits for a plan of its own. What was taken is in saya `0.5.0` (what a project does to take
it: [upgrading.md](upgrading.md), "From 0.4 to 0.5").

Neither project's repository is edited from here. Each entry names where its code is in the
project, so a change can start from working code, and where it lands in saya once done.

## Where the wishlists had saya wrong

Read before building on an entry, so it starts from what saya has:

- **saya has no IK.** soccer-sim asked for "saya's two-bone IK" to take a point on the end; there
  is none to extend.
- **saya-assets' `Pose` has no blend at all**, not a whole-pose one (soccer-sim's "saya's clips
  blend whole poses").
- **saya-gfx already has a timer**, `timer::GpuTimer` (sandcastle-sim's wish 3), but it stamps
  render passes only: wgpu 31's `ComputePassTimestampWrites` is a type of its own.
- **`LayoutBuilder::uniform` and `storage` already take any stages**, compute among them; what's
  missing is a dynamic offset and a compute pipeline builder (sandcastle-sim's wish 1).
- **Neither the example nor the walk keeps a fixed step**, so soccer-sim's `f32` step (119 ticks
  in a 30 fps second) isn't a trap in saya; it's a lesson for the guide.

## Faults in saya as it stands

Taken. Each is small, and each is checked by a test that fails without the fix.

| What                                                                                                                                                                                                                                                                                        | From              | Status |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------- | ------ |
| **`saya serve` watches the project's own crate only** (`saya-tools/serve.js`, `watchRust(project.root)`), so a save in a sibling crate rebuilds nothing; saya's own `pnpm example:web` misses a save in `saya-gfx`. Watch every local crate the project's build reads (`cargo metadata`).   | soccer-sim        | Done   |
| **A full glyph atlas stops drawing text** (`saya-gfx/src/text.rs`: a warning, the glyph dropped, no way to clear). Glyphs are kept by size in pixels, and a drawing within a pixel budget has a new pixels-per-point every frame of a resize. Start the atlas over rather than fill it.     | soccer-sim        | Done   |
| **A page has no `tracing` subscriber** (`saya-run/src/web.rs` sends panics and the GPU's refusals to the console, nothing else), so every warning saya or a project logs is silent on a page.                                                                                               | sandcastle-sim 10 | Done   |
| **`read_buffer` asks for its mapping only when first awaited** (`saya-gfx/src/capture.rs`): a native caller that waits on the device first hangs for ever. It has caught saya twice (LEARNINGS) and sandcastle-sim once. Map as soon as it's read, as `Readback` does. A changed signature. | sandcastle-sim 2  | Done   |
| **A buffer that grows leaves its old one to a browser's garbage collector** (`InstanceBatch`, `JointBuffer`, `Lines`); `SceneTargets` already destroys its textures. Destroy the one replaced.                                                                                              | sandcastle-sim 7  | Done   |

## Small additions

Taken. General by my reading, each with a project that wanted it.

| What                                                                                                                                                                           | From             | Status |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------- | ------ |
| `GpuTimer` stamps compute passes too.                                                                                                                                          | sandcastle-sim 3 | Done   |
| `LayoutBuilder` takes a uniform with a dynamic offset; a `ComputePipelineBuilder` beside `PipelineBuilder` (saya's sky light uses it).                                         | sandcastle-sim 1 | Done   |
| A read-back taken every frame that never waits, the newest landing winning (`GpuTimer` had the pattern privately).                                                             | sandcastle-sim 2 | Done   |
| `Pose` blends, whole and over some nodes (a kick over a run's legs, arms over a walk).                                                                                         | soccer-sim       | Done   |
| `SkinnedInstance`'s two spare numbers named as the project's own, and read in saya-wgsl's `skin` (soccer-sim borrowed one for a figure's colours). `MeshVertex` is left as is. | soccer-sim       | Done   |
| The window's runner tells the app it's being checked, so `--check` can open somewhere neutral.                                                                                 | soccer-sim       | Done   |
| An exact mode for the stills: no tolerance, so a change meant to draw nothing is shown to by one command.                                                                      | soccer-sim       | Done   |
| `saya new`'s warning, when the checkout is past its tag, names the paths that differ (or says none do).                                                                        | soccer-sim       | Done   |
| The page runner keeps its own count of restarts (the handle read 0 while one ran), and a project can watch every call it delivers or keeps while a restart runs.               | soccer-sim       | Done   |
| `assert_same_constants!` in saya-wgsl: a shader's fixed numbers held to their Rust twins.                                                                                      | sandcastle-sim 9 | Done   |

## The live page on SwiftShader

Taken as a time-boxed look. On SwiftShader in Chromium, a live page's device is lost about once a
second and none of its submitted work finishes first (sandcastle-sim 11; soccer-sim measured 524
losses in ten minutes, every one started again); saya's own page tests and both projects' work
round it. The look: whether some way of launching Chromium keeps a live page's device, or lets its
work finish. Failing that, the helpers each project wrote for its page tests (read only while an
app runs, count frames rather than time) offered from `@saya/tools`.

Status: done, on Linux. The device was lost because Chromium composites SwiftShader in software and
then has no shared image to show a WebGPU canvas with, so it destroys the device at the first frame
shown. `softwareGpu()` now puts the compositor on SwiftShader's Vulkan on Linux, and a live page
keeps its device: the example's live page restarted 23 times in 20 s before, none after; a probe
page drew 60 frames a second for a minute with every frame's work done; every still of the
example's and the walk's came out byte for byte as before. The Mac's flags are as they were
(untried there). The guide's testing page says how to write live tests either way.

## Larger, for a plan of its own

- **A widget layer over the overlay.** Both projects built one (sandcastle-sim's `src/panels.rs`,
  719 lines; soccer-sim's `game/src/screens.rs` and `hud.rs`, about 2,300), and the walk's
  `readout.rs` repeats the same atlas, two batches and pass. Two halves: a drawing helper (panels
  and text in one call), and a layout with no GPU (rectangles in points, text measured, hit tests,
  a press held, dragged and released by pointer, buttons, sliders, a highlight stepped by keys or a
  pad). Whether it's in saya-gfx or a crate of its own is a decision; it's the first piece of the
  engine-lite layer the additions plan left for future consideration. Not started.

## Left out

- **A jointed figure from capsules, posed from text, with a gait** (soccer-sim's `figure/`, about
  2,100 lines round one fixed 22-joint body): a game's, not the library's, as it stands. Its
  two-bone IK as plain maths (`figure/src/ik.rs`), and its tapered rings and split icosahedron for
  `shapes` (`figure/src/body.rs`, `game/src/ball.rs`), could be lifted alone later.
- **A grid drawn from storage buffers** (sandcastle-sim 5): one project's, tied to its shader. A
  ray against a heightfield (sandcastle-sim 6, `sandcastle-sim-core/src/ray.rs`) is small and could
  sit in saya-view beside the triangle's later.
- **A frame loop with no window, `--bench`** (sandcastle-sim 12): a software GPU's time says how
  the CPU fares, not a GPU, and a real GPU has a window to time.
- **"Make these, or tell me why not"** (sandcastle-sim 4): wgpu 31's error scope is already three
  lines (`push_error_scope`, make, `pop().await`).
- **A shading normal for the occlusion to read** (soccer-sim): no project needs it yet.
- **`saya new` from a workspace** (soccer-sim): it already works; a line in the guide says so.

## For the guide

A line or two each, where a project would look:

- The C `frame` call takes the time now, not a frame's length (soccer-sim).
- Act on a key's press as it comes, as on a click, or queue both together (soccer-sim).
- A colour written to an sRGB target reads back encoded (soccer-sim).
- Which normal `cascaded_lit` wants under smooth shading: the face's for the shadow, the blended
  one for the light (soccer-sim).
- A made project moved into a workspace keeps working with saya's tools (soccer-sim).
- Count a fixed step in `f64` (soccer-sim).
- Carry a game over a lost device, and read a live page only while an app runs (soccer-sim).

Status: done: `2-a-frame.md` (keys and clicks, a fixed step, `--check`'s setup, carrying a game
over a loss), `5-hosts.md` (the frame call's time), `6-testing.md` (sRGB read-backs, a live page),
`4-drawing.md` (the shadow's normal), `1-getting-started.md` (a workspace).
