# Architecture

saya is a graphics library on wgpu: shared plumbing for projects that write their own passes and
shaders, drawn in a desktop window, a page and an iOS app from one crate. It grew out of
Rubirium's renderer ([github.com/digster/rubirium](https://github.com/digster/rubirium)), whose
graphics library plan built it in eight checkpoints and moved it here at the last; the code's
comments name that plan's checkpoints and decisions ("graphics library plan, checkpoint 5",
"L8"), which are Rubirium's `docs/plan/graphics-library-plan.html`.

It's a library, not an engine (the plan's L1): no scene graph, no materials system. A project
owns its passes, its shaders and its frame; saya gives it the device and the screen, targets,
shadows, a sky's light, post-processing, sprites, far cards, a model reader, a camera, the loop
and its runners, and the tools to build, serve, test and start a project.

## The big picture

```
 a project (the example, Rubirium, one made by saya new)
   its App: start, frame, resize, input, capture         its shaders (WESL) and passes
        │                                                       │
        ▼                                                       ▼
 saya-run: the loop and its runners             saya-wgsl: the shared WGSL library, joined
   window (winit) · page (wasm-bindgen) · C (iOS)   into the project's shaders at build time
        │                                                       │
        ▼                                                       ▼
 saya-gfx · saya-post · saya-view · saya-assets: the device, targets, shadows, sky light,
   post-processing, sprites, far cards, builders, captures; the camera; models from files
        │
        ▼
 wgpu (pinned exactly): WebGPU in a page, Metal on Apple's platforms, Vulkan elsewhere
```

And beside the crates, the script halves as pnpm packages: `@saya/run` (the page runner's
script and the WebGPU fill) and `@saya/tools` (the page's build, `saya serve`, the stills,
`saya new`, `saya ios`).

## The crates

- `saya-gfx`: the GPU (`gpu`: the adapter and a device with the limits and optional features a renderer states) and the screen (`screen`: the surface configured, resized, a frame taken or skipped); the scene's targets (`target::SceneTargets`: HDR light, depth, and the copies see-through surfaces read, where asked); directional lights' shadow maps (`shadow`: a layer each, their pass, a light's view round the scene); a sky's light (`sky_light`: the irradiance summed into nine numbers by a compute pass, the cube map's mip chain for reflections) and mip chains (`mips`), with saya-gfx's own shader build (`build.rs`, `shaders/`); textures (`texture`, the additions plan's checkpoint 5: `Texture::from_pixels` with a mip chain made on the CPU, colour averaged in linear light and weighted by alpha, data as numbers; `Texture::from_levels` for levels made elsewhere in a named format, compressed ones included where the device has the feature; `Sampling` and `sampler`); one mesh type (`mesh::Mesh`, the additions plan's checkpoint 4, its uvs as WebGPU and glTF read a picture, v down it: triangles by an index into `MeshVertex`es, a place, a normal, a uv and a colour, its fields private so the index always names vertices it has; `MeshBuffers` puts one on the GPU) and the shapes that give it (`shapes`: the rounded box, ported vertex for vertex from three's `RoundedBoxGeometry`, and three's box, plane, sphere, cylinder and cone, with a capsule of saya's own); many copies of a mesh in one call (`instances`: `Instance`, a transform and a tint at locations 4 to 8, and `InstanceBatch<T>` for any instance type, grown as it's asked to hold more; `upright_first`, since a mirroring transform turns a mesh's winding over and is drawn by a pipeline with a clockwise front, `PipelineBuilder::front_face`; `back_to_front`; and `cull`, by a test the caller gives, saya-view's frustum, so saya-gfx needs no camera); `Readback`, a frame read back as RGBA on web and native alike; the GPU timer, the texture census and the kept store; and (checkpoint 7) short builders for bind-group layouts and render pipelines (`pipeline`: `LayoutBuilder`, `PipelineBuilder`, `shader`), which the example draws with. Since the graphics library plan's checkpoint 5 it also holds the blend presets the passes share (`blend`: `OVER`, `OVER_CLEARING`, `ADD`, and `ADD_GLOWING`, which adds a light's coverage to the glow mask), sprite batches (`sprites`: `Sprite`, three `vec4`s an instance, and `SpriteBatch`, an instance buffer rewritten each frame and drawn as one instanced strip of four corners; the shader and the pipeline are the app's) and far cards (`far_cards`: `FarCards::bake` draws each model through the app's own bake pipeline into 64 hemi-octahedral frames of a layer of two `Rgba8Unorm` 2D-array atlases, colour and normal, mips blitted, and hands back a bind group a model for the app's card shader; `CardLabels` names its textures for the census). Rubirium's renderer is built on these, keeping only what's its own.
- `saya-wgsl`: the shared WGSL library (lighting with GGX and a clearcoat, point lights, the soft PCF shadow lookup, a sky's light from nine numbers and a mip chain, cube map faces, MaterialX's Perlin noise, AgX, the far cards' hemi-octahedral frames and their block, `far_cards`, and since the additions plan's checkpoint 4 `transforms`, an `Instance` as saya-gfx lays it out and a normal turned by the cofactor matrix, WGSL having no inverse), WESL joining (since checkpoint 7 a crate's build script is one call, `join::build(SHADERS, &[])`, and a project can mount libraries of its own beside saya's, `join::Library`), and naga's checks (since checkpoint 7 `check::ShaderSuite` and `assert_same_layout!`, which the example's shader tests (and Rubirium's) are written with: every shader through naga and Metal, the inter-stage count, fingerprints, and a Rust block against its WGSL twin found by its own name). A project's own frame block says which map, light and numbers the library's `shadows::shadow_lit` and `lights::point_light` take (the example's `shaders/scene.wesl`); library modules import each other as `super::`.
- `saya-view`: `Camera` (where it stands, which way it looks, perspective or orthographic: what a pass takes, whoever steers it; additions plan, checkpoint 3) with its `Frustum`, and those that steer one: the orbit camera, a first-person one and a follow one; rays (a plane, a box, a triangle, a sphere), and the press helpers, flights and the inspector (its face keyed by the caller, `InspectFace<K = usize>`, since checkpoint 7, and its `engaged` whether a caller's own input should wait); glam only, no GPU.
- `saya-post`: the output pass (exposure, AgX, the grade, and a `Spotlight` that darkens outside a circle on the screen; it was `Dim` until checkpoint 7), occlusion, bloom, TRAA and depth of field.
- `saya-assets` (checkpoint 5): reading models, no GPU. A GLB reader for one mesh, one primitive and no textures (`glb`: `read_primitive`, attributes looked up by exact name), and smooth normals for a model written as a faceted triangle soup (`normals`: each corner takes the area-weighted mean of the normals of the triangles meeting at its point, within its own group and bending from its triangle by no more than a crease angle; a file with smooth normals keeps them). The example's boulder is read with it. Since the additions plan's checkpoint 5, behind `images`: a PNG or a JPEG decoded to 8-bit RGBA (`images::decode`), through png and zune-jpeg called directly (the decoders the image crate uses; its conversions between every colour type added 450 KB to a page's module), so every host gets the same pixels (A6); the two decoders cost the walk's page module 257 KB (104 KB gzipped).

Each one's boundary test (`tests/boundaries.rs`) holds it to a short allowlist, and to the rule
that it never depends on Rubirium's crates (`rubi-`). One crate may use another: `saya-post` joins
its shaders with `saya-wgsl`'s library at build time.

**The example** (`saya-example`, graphics library plan, checkpoints 1 to 5) is the crates' own user, and the template every project starts from: a rounded box on a floor under a low sun with its shadow, lit all round by a sky it paints into a cube map at start (`src/sky.rs`, through `SkyLight`), the sky drawn behind with the sun's disc glowing, then saya-post's occlusion, bloom, TRAA (jitter from `saya_post::post::jittered`) and depth of field, and AgX, under the orbit camera; its look's numbers are `src/look.rs`. Since checkpoint 5 a boulder stands beside the box, read from its own file (`assets/boulder.glb`, written by `assets/boulder.py`, a uv script, as a faceted soup; embedded, so every runner has it) by saya-assets and its normals smoothed at load (`src/model.rs`); four more stand far off as far cards baked from it at start (`src/cards.rs`, `shaders/card_bake.wesl`, `shaders/card.wesl`, lit by the scene's own `lit_surface` from the colour and normal the bake kept); and fourteen motes drift round it in a sprite batch rewritten each frame from the time alone (`src/motes.rs`, `ADD_GLOWING`, so bloom picks them up). It's written once as saya-run's app (`src/app.rs`; [the loop](#the-loop-saya-run)) and drawn by each runner: in a desktop window (`src/main.rs`, one line: `pnpm example`, `--capture`, `--check`, `--compare`), a page (`src/web.rs`, `web_app!` and four bindings of its own; the runner's script is `@saya/run`, `saya-run/web/runner.js`; `pnpm example:web`, which is `saya serve saya-example`: the module built and `saya-example/web/` served, with the runner's folder at `/saya-run/`) and an iOS app (`src/ios.rs`, `c_interface!` and its own start and eye; `ios/`: the header and module map, a SwiftUI shell, a UI test, the build settings and a hand-kept Xcode project whose Rust step asks `cargo rustc --crate-type staticlib` for the static library, so other builds don't make one). After a lost device it carries the camera's direction and distance over (`Options::distance`). It depends on saya's crates alone (its own boundary test); its tests draw it on lavapipe, and `pnpm test:example` opens its page in Chromium and checks its five stills (`tests/example/stills.spec.ts`, post-processing on but for one). Before wgpu first reads WebGPU the page runs saya's fill (`@saya/run/fill`, served beside the runner at `/saya-run/fill.js`), and then fills on their prototypes whatever a real adapter declares but leaves `undefined` (which the first fill, finding the property there, passes over); a failure that still escapes names the property wgpu read, from the bindings' stack.

**The walk** (`saya-walk`, the additions plan, `docs/plan/library-additions-plan.html`) is saya's second example and never a template: where each part the plan adds is shown working, on every platform, under tests and stills of its own (`tests/walk.config.ts`, `pnpm test:walk`), so `saya-example` stays small and its five stills don't move. It began (checkpoint 2) as the example's scene on a floor 30 metres across, with a first-person walker steered through `src/input.rs`, which turns what a person holds into one step a frame: keys by their place (W, A, S and D, the arrows, Q and E, Shift to run), the mouse held for looking (pointer lock) or dragged where it isn't held, a gamepad's sticks, and (checkpoint 3) touch, a finger on the left half of the view a stick that walks and one on the right half looking round; F asks for the whole screen. It touches no GPU and is unit-tested. Since checkpoint 3 its cameras are saya-view's: the walker is a `FirstPersonCamera`, V changes the view to a `FollowCamera` behind them or an orthographic plan from above (`View`, `--view`, `view=`), and every pass draws through the `Camera` the view gives (`Walk::camera`). Since checkpoint 4 its floor holds 440 things (`src/things.rs`): copies of the boulder, half of them mirrored, and of saya-gfx's shapes, some unevenly scaled, placed once from a seed (`things::scatter`, clear of the box, the opening place, the way between and the far boulders), each kind one `InstanceBatch` call; every frame and capture keeps those the camera's frustum may see (`Walk::things_seen`), the upright drawn before the mirrored, and the shadow pass draws them all from batches written once; a capsule stands in for the walker in the follow and above views. Since checkpoint 5 its ground and a sign are pictures read by name at the start (`src/pictures.rs`, `assets/ground.jpg` and `assets/sign.png`, drawn by `assets/pictures.py`, a uv script), decoded, given mips and drawn on planes by the scene shader's `textured_vs` and `textured_fs`; a missing one stops the start with its name. It runs in a window and a page, and as an iOS app made from the example's as `saya new` makes one (`src/ios.rs`, `ios/`): its C interface names the runner's two optional calls, `saya_walk_insets` and `saya_walk_pads`, beside its own start and `saya_walk_walker`, and its Swift shell passes an attached keyboard's presses by their USB usage (`pressesBegan`, `pressesEnded`), the GameController framework's pads in the standard layout before each frame, and the safe area. It turns saya-run's `pads` feature on (not on iOS, where the shell reads the pads), so on Linux it needs libudev's headers to build.

## Shaders

A crate's shaders are WESL files (`shaders/`) that import saya's library as `package::wgsl::…`
and switch code with `@if(name)`. Its `build.rs` is one call, `saya_wgsl::join::build(SHADERS,
&[])`: each entry in its `SHADERS` list (once per set of switches) joined into plain WGSL in
`OUT_DIR` (WESL 0.4.0, the newest that builds with the workspace's Rust: imports resolved, unused
code stripped, names mangled), with a generated module of constants and `ALL`. A project can
mount libraries of its own beside saya's (`join::Library`); two at one root are refused.

Its tests check every shader with `saya_wgsl::check::ShaderSuite`: through naga's validation and
its Metal writer, the inter-stage variables counted (a project asks the device for what its
shaders use, never WebGPU's default 16: the iOS simulator offers 15 and won't give a device asked
for more; the example's `INTER_STAGE_VARIABLES`, under a test that counts), a fingerprint of
each shader's text kept in a file (`tests/fingerprints.txt`, re-recorded with a bless variable
only for a change meant to alter it), and a Rust block against its WGSL twin, found by its own
name through WESL's mangling (`assert_same_layout!`).

## The tools: `@saya/run` and `@saya/tools`

Graphics library plan, checkpoint 6 (with a plan of its own, Rubirium's `docs/plan/template-plan.html`). Two packages beside saya's crates, plain JavaScript with hand-kept declarations, so Node runs them from anywhere (TypeScript's type stripping refuses files under `node_modules`) and a page loads them with no build:

- **`@saya/run`** (`saya-run/web/`): the page runner's script (checkpoint 4), and since checkpoint 6 the WebGPU fill (`@saya/run/fill`), which every saya page runs before wgpu reads WebGPU. It has its own tests and a type check against its declarations.
- **`@saya/tools`** (`saya-tools/`), and its command, `saya`:
  - `build`: one cargo run for wasm32 of every crate asked for, then wasm-bindgen's module and glue, after checking the CLI is the crate's version. A project with several modules names them all (Rubirium's lab builds three, against the version its manifest pins); a project's build checks against its lockfile.
  - `project`: a project as `cargo metadata` describes it (its crate, its module's name, the workspace's lockfile and target folder), so the example inside saya's workspace and a project on its own build the same way.
  - `watch` and `serve`: `saya serve` builds a project's module, serves `web/` with `@saya/run` mounted at `/saya-run/`, and, watching, rebuilds on a save to the crate and reloads every open page over server-sent events (`/__saya/events`, through a script it adds to each HTML page), a failed build's errors shown over the page until the next good one; a save to the page's own files reloads it as it is. The project's `assets/` is mounted at `/assets/` (a save to one reloads the page), and `saya build` copies it to `web/assets/` (`project.copyAssets`), so a built `web/` is the whole page. `--no-watch` serves the page exactly as on disk. `pnpm example:web` is `saya serve saya-example`; the example's suite serves it that way.
  - `stills`: what a still needs from Playwright, which a project installs itself (an optional peer): the browser on SwiftShader (`softwareGpu`), a project of stills (`stillsProject`, which Rubirium's `visual-wgpu` is), `saya serve` as a test's web server (`pageServer`), and a still's steps (`assertSoftwareGpu`, `canvasRgba`, `png`). `png` writes RGB as pngjs does, laying each pixel over white by its alpha: Rubirium's stills have always been recorded that way.
  - `new`: `saya new ../orbit` copies `saya-example` as it stands and renames every spelling of its name, in its files and paths, so there's no template copy to fall behind it; the files the example doesn't have (the project's `package.json`, stills config and first still, README, `.gitignore`) are `template/`. The crate becomes a workspace of its own: the workspace's package fields and dependency specs written in (each on one line, as `saya new` reads them; a test holds it), saya's crates from saya's repository at this checkout's release tag (`{ git = "https://github.com/digster/saya", tag = "v0.2.0" }`, since checkpoint 8) and `@saya/tools` from the same tag, or with `--local` by path into this checkout (relative from beside it, absolute from elsewhere: saya's own tests make projects this way, so they test saya as it stands); the release profile; saya's lockfile, trimmed by `cargo update --workspace` to the project's graph at the versions saya is tested with (offline by path; on a tag it needs the tag fetched, and the first build trims it if it can't); and saya's toolchain pin (`rust-toolchain.toml`'s `[toolchain]`), without which a project outside the checkout builds with the machine's default Rust and may have no wasm32. A checkout past its tag warns: the project would copy a newer example than the crates it builds on. The edits that aren't renames (where the iOS app finds the workspace, its bundle identifier) are exact replacements that fail if the example's text moves. A made project's first build compiles the crates it shares with saya's workspace again where their features differ (cargo unifies features per workspace).
  - `ios`: `saya ios` picks a simulator (an iPhone booted, else an iPhone 17 Pro on the newest iOS, else the newest's first iPhone), builds the project's app into `ios/build/`, installs and launches it, and shows the simulator: in the Simulator app, or in Device Hub, which takes its place from Xcode 27 (found by path, Spotlight, or a search of the Xcode bundle); `--test` runs its tests. `pnpm check:ios` takes its simulator and its app-test command from here, and makes a project (`--local`) to run its app's UI test.

**The guide** (`saya-guide/`, checkpoint 7): getting started, a frame, shaders, drawing, hosts, testing, the lessons sorted from LEARNINGS that any project meets, and a walk-through from `saya new` to a second scene (a teal plinth, three stones, a warm sun, fireflies), followed once in an empty folder to a project that passed its tests, its `--check` and its stills. `saya-tools/test/guide.test.ts` keeps the walk-through's quoted code in step with the example.

`tests/example/template.spec.ts` (in `pnpm test:example`) holds the template to the example: a project made into a scratch folder carries none of the example's names, passes its own crate's tests (into `target`), and its page's first still is the example's own opening still.

## The loop: saya-run

The graphics library plan's checkpoint 3 writes the frame loop once, for any project, in `saya-run`: what an app answers, and a runner for each platform that drives it.

```
  a desktop window        a page                          a phone's shell (Swift; Kotlin later)
  window::run::<A>(args)  web_app!(Class, A) + @saya/run  c_interface!(A; frame: x_frame, …) + x_start
          └──────────────────────────┬──────────────────────────────────┘
                                     ▼
                     Driver<A>: the view, in front or away, the heat; a lost device heard
                                     ▼
                     App: start(Start, Setup), device, frame(now), resize(View), pointer(Phase,
                     Pointer), wheel, magnify, key, set_active, set_heat, capture, setup_again
```

- **What an app answers** (`app.rs`). Its start takes a `Start` (an instance, a surface or none for captures only, and the `View`: points, the screen's scale and, since the additions plan's checkpoint 2, a phone's safe area as `Insets`) and its own `Setup`; then a frame on the runner's monotonic clock, a resize, pointers (`Phase` and a `Pointer`: id, kind, button, points, time, modifiers), the wheel with its mode, a pinch, keys pressed and released (`KeyEvent`, from `keys.rs`: the key's place as a `Code`, named as the DOM's `KeyboardEvent.code` and numbered as USB's keyboard page, from one table every runner reads; what it prints, a `Key`; its `Modifiers`), away or back, the device's heat, and a capture as a `Readback` future. Asked as the cursor is, whether it wants the mouse held for looking (`pointer_lock`: taken on a press, then `motion`, and `locked` on each change) and the whole screen (`fullscreen`, acted on when the answer changes); and before each frame, the gamepads (`Pad`, from `pads.rs`, in the standard layout). Impls write `async fn start`, but the trait says `-> impl Future` (rustc warns of `async fn` in a public trait). Saya's apps so far are Rubirium's `Session` (`rubi-app/src/app.rs`) and the example (`saya-example/src/app.rs`).
- **The driver** (`driver.rs`) is the app as every runner holds it. It remembers the view, whether the app is in front, the heat and the keys it holds (`HeldKeys`: a release reaches the app once, after its press; every held key is released when the app loses the keyboard; and pressed again, with no print, for an app a lost device starts again), passes pads while there are any and once with none after, sets the device's lost callback (an `AtomicBool`; wgpu calls it from any thread), and when the device is lost turns into a `Restart` (`into_restart`: what the app carries over, `App::setup_again`, the old app and its device dropped first) that can be started more than once, since a browser can have no adapter for a moment after a loss. The new app gets the view as it is now, and the heat and its place away given back. A frame that fails on a lost device isn't an error. The app's start future is boxed: Rubirium's session builds every pipeline in it.
- **The window's runner** (`window.rs`, feature `window`; `headless` without winit). One command line: `--check` (a frame at `WindowApp::CHECK_SIZE`, judged by the app's `check`), `--capture f.png [--size WxH]`, `--compare a.png b.png [--tolerance N]` (`png.rs`, moved from rubi-native), and the window; the rest of the arguments, in their order, go to `WindowApp::setup`, and a `--` is skipped. In the window, winit's mouse, touches, wheel (lines or points), pinch and keys become the app's calls; `Occluded` is away; an Escape the app leaves alone closes it, as does a frame's `Drawn::close`. iOS builds (the simulator's `--check`) use `headless`, so no winit.
- **The C runner** (`c.rs`, feature `c`), Rubirium's iOS border made generic: a `Handle<A>` behind a pointer, NULL checks, `guarded` (an error or a panic is the call's failure value and `last_error`'s text), `text` and `text_out`, the log to stderr, `on_large_stack` (8 MB) for the start and a restart, the surface from a `CAMetalLayer`, and a restart before the next frame after a lost device (the surface made again from the same layer on the main thread). `c_interface!` exports the calls every app has under a project's names (macro_rules can't join identifiers, so it's given each name); a project writes its start with `c::start` and its own calls with `c::with`, and keeps its header by hand. A test of the project's holds the header to its exports, macro names included.
- **The page's runner** (`web.rs`, feature `web`; L8). `web_app!` makes a wasm-bindgen class through saya-run's own wasm-bindgen (`#[wasm_bindgen(wasm_bindgen = …, wasm_bindgen_futures = …, js_sys = …)]`), its app in a `Page`: `Rc<RefCell<Held>>`, so every binding takes `&self` and `restart()` runs as a promise while the script keeps the same object, calls meanwhile finding no app. `web_app!(Class, A, own start)` leaves the class's `start` to the project, which makes the setup from what its page passes and starts it with `Page::start_with` (the lab's `LabApp`, over the world its page made; `WebApp::setup` then needn't read the address). The script half is the `@saya/run` workspace package (`saya-run/web/runner.js` with its types, graphics library plan, checkpoint 4; published at checkpoint 6), which takes a class or a start function: the view in CSS pixels and the screen's scale (wgpu sizes the canvas when it configures the surface), the DOM's events as numbers, the animation frames, `visibilitychange`, and a lost device met by `restart()` with retries and growing waits, events that come meanwhile kept and replayed in order; keys for a text field or a focused button left alone, and hooks for a page with its own loop round the app's (its keys first, `onKey`; its panels before and after each frame, `beforeFrame`, `onFrame`; its own `clock`). Offscreen with `onCapture` it draws one capture and stops (the example's stills); without, frames run with no surface (the lab's suites). Headless Chromium's software WebGPU loses a live page's device about once a second; the example's page starts again each time, its camera where it stood.
- **Adaptive resolution and the drawing** (`resolution.rs`, `drawing.rs`), moved here from Rubirium's session: the drawing's size for a view, a governor that lowers it as frames run slow or the device heats (`Governor::with_heat_falls`). Reading a project's own quality settings into them is the project's.
- **Files by name** (`files.rs`, the additions plan's checkpoint 5): `files::read(name)`, async everywhere, a file's bytes from the project's `assets/`: natively from `SAYA_ASSETS`, else `assets/` beside the binary (on iOS, the app's bundle, which `ios/Config/copy-assets.sh` fills), else the crate's own while cargo runs it (`CARGO_MANIFEST_DIR`); on a page, fetched from `assets/` beside it (`saya serve` mounts the project's folder at `/assets/`, `saya build` copies it to `web/assets/`). A name that would leave the folder is refused, and a missing file's error names it and where it was looked for.
- **Features, one for each host,** so a page never builds winit and a phone's library never builds wasm-bindgen; `tests/boundaries.rs` holds each runner's dependencies optional.

## Releases, and how a project depends on saya

A release is a tag, `v<version>`, of the version every part shares: the workspace's
(`Cargo.toml`'s `[workspace.package]`), `@saya/run`'s and `@saya/tools`'s
(`saya-tools/test/version.test.ts` holds them together). There's no crates.io or npm (the plan's
L13): a project names the repository and the tag.

- **The crates**: `saya-gfx = { git = "https://github.com/digster/saya", tag = "v0.2.0" }`, one
  line for each crate, at one tag. cargo checks the tag out, and the crates inherit their
  workspace's fields from this repository's `Cargo.toml` there.
- **The packages**: `"@saya/tools": "github:digster/saya#v0.2.0&path:/saya-tools"` (and
  `saya-run/web` for `@saya/run`): pnpm fetches the tag's tarball and takes the package from its
  folder. A `workspace:` dependency can't be installed from git, so `@saya/tools` names
  `@saya/run` by the same tag, and this workspace overrides that back to the checkout's own
  (`pnpm-workspace.yaml`'s `overrides`).
- **wgpu**: a project uses saya's wgpu, exactly (`=30.0.2` today), or its types and saya's don't
  meet. An upgrade is a release of its own: [docs/upgrading-wgpu.md](docs/upgrading-wgpu.md).
- **The toolchain**: `rust-toolchain.toml` pins the Rust the workspace's `rust-version` names,
  and `saya new` copies its table into every project.

To release: move the version in `Cargo.toml`, `saya-run/web/package.json`,
`saya-tools/package.json` and `@saya/tools`'s spec for `@saya/run` together, run `pnpm check`
(and on a Mac `pnpm check:mac` and `pnpm check:ios`), commit, tag `v<version>` and push the tag.
A project moves when it chooses, by changing its tags.

## Tests and checks

| Command                                         | What it runs                                                                                                                                                                 | Where                                                                                             |
| ----------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| `pnpm test:rust`                                | every crate's tests: boundaries, shaders, GPU frames read back (on lavapipe here, a real GPU on a Mac), the C interface, the lost device                                     | any machine; GPU tests print "no GPU here" and pass without one, unless `SAYA_REQUIRE_GPU` is set |
| `pnpm test:unit`                                | the packages' tests (Vitest), the guide's walk-through against a made project, the version check                                                                             | any machine                                                                                       |
| `pnpm test:example`                             | the example's page in Chromium on SwiftShader: drawing, input, the fill, a lost device; its five stills; a project made by `saya new --local`, its tests and its first still | any machine with the wasm32 target and the wasm-bindgen CLI                                       |
| `pnpm test:walk`                                | the walk's page in Chromium on SwiftShader: real keys held and released, a key by its place, the window's blur, the held mouse, a made-up pad, a lost device; its stills     | as `pnpm test:example`; its own port, 5182                                                        |
| `pnpm lint`, `pnpm fmt:check`, `pnpm typecheck` | oxlint, clippy (native and wasm32), oxfmt (not TOML, not the guide), cargo fmt, the packages' declarations                                                                   | any machine                                                                                       |
| `pnpm check:mac`                                | the example's `--check` through Metal, the GPU tests on the Mac's GPU                                                                                                        | a Mac                                                                                             |
| `pnpm check:ios`                                | in the simulator: the example's and the walk's C interfaces' tests and `--check`, the example's frame against the Mac's, the UI tests of both apps and a made project's      | a Mac with Xcode                                                                                  |

## Conventions

- **Nothing of Rubirium's.** No crate depends on a `rubi-` crate, and no name in saya is
  Rubirium's: a made project inherits whatever the example carries.
- **The example is the template.** `saya new` copies it as it stands, so a change to the example
  reaches every new project: `tests/example/template.spec.ts` holds that a made project builds,
  passes its tests and draws the example's opening still; `projectEdits` in `saya-tools/new.js`
  fail when the example's text they edit moves; a file a project shouldn't take goes in
  `new.js`'s `SKIPPED`; the guide's walk-through quotes code a made project has, which
  `saya-tools/test/guide.test.ts` holds.
- **The packages are plain JavaScript** with hand-kept declarations (`*.d.ts`), kept in step with
  their modules by each package's type check; outside `cli.js` they log through a `log` option,
  never the console.
- **Manifests are written one dependency to a line**, as `saya new` reads them; oxfmt, which would
  wrap a long one, leaves TOML alone.
- **The iOS app is kept by hand**: Swift files in its two folders (synchronized groups), settings
  in `Config/SayaExample.xcconfig`, never `Config/Local.xcconfig` (a person's signing).
  `ios/include/saya_example.h` and `src/ios.rs` are kept in step by `tests/interface.rs`.
- **Stills are re-recorded only for a change meant to alter the look**
  (`pnpm --filter @saya/e2e test --update-snapshots`), each looked at.
