# Upgrading a project to the next saya

What a project on one release of saya changes to take the next: each change to a call, a type or a
shader module that a project can see, why it changed, what a project does to follow, and where
Rubirium (github.com/digster/rubirium) would feel it. It's what the effort that adapts Rubirium
starts from, and it serves any project made by `saya new`.

Entries are written in the commit that makes the change, in the order they were made, under the
release they'll ship in. Rubirium's places are its files and lines at `b6d131e` (8 December 2026),
paths under its `core/` unless they say otherwise; a line may have moved since.

Each entry says:

- **What changed**, and why the new shape is the better one.
- **What a project does**: its lines before and after.
- **Rubirium**: where it would feel it, and what it would do there.
- **To look at**, where nothing fails to build but something could behave differently.

Additions that change nothing a project has are listed once at a release's end, under **New, to
take or leave**, with the ones Rubirium might want.

wgpu's own changes are in [upgrading-wgpu.md](upgrading-wgpu.md), with the steps saya took; a
project moves its own wgpu pin with saya's tags.

## From 0.2 to 0.3

0.3.0 is the move to wgpu 31 alone (the additions plan's checkpoint 1): nothing in saya's own
calls changed. What wgpu changed is in [upgrading-wgpu.md](upgrading-wgpu.md), "Notes from the
upgrade to 31.0.1".

- **To look at, in the iOS simulator**: wgpu 31.0.1 aborts there opening a device. saya-gfx's
  `Gpu::request` keeps it from doing so (upgrading-wgpu.md says how), so a project that opens its
  device through it, as the template and Rubirium (`rubi-render/src/lib.rs:765`) do, needs
  nothing; one that opens its own device with wgpu directly aborts in the simulator until wgpu
  ships the fix (gfx-rs/wgpu#11209). Real iPhones and iPads aren't touched.

### wgpu 31.0.1

- **What changed**: saya pins wgpu and naga at `=31.0.1`. A project hands saya wgpu's own types,
  so it moves its own pin with saya's tags.
- **What a project does**: `wgpu = { version = "=31.0.1", … }` (and `naga`, if it names it) in the
  same commit as the tags; then every `wgpu::TextureDescriptor` it builds gains
  `texture_binding_view_dimension`: `None`, or the dimension its views are bound as where that
  isn't what the texture's dimension and layer count make (a cube map of six layers is
  `Some(wgpu::TextureViewDimension::Cube)`; an array of one layer bound as an array is
  `Some(wgpu::TextureViewDimension::D2Array)`). A project made by `saya new` from 0.3.0 has both.
- **Rubirium**: its pin, `core/Cargo.toml:111`. Then nine textures in `rubi-render`, found by
  `cargo check --workspace --all-targets` on a scratch copy pointed at this saya:
  - `rubi-render/src/sky.rs:303` (the milky way) and `:626` (the day sky): six layers bound as cube
    maps, so `Some(wgpu::TextureViewDimension::Cube)`.
  - `rubi-render/src/air.rs:436` (the air's noise) and `:499` (its grids): 3D textures, `None`.
  - `rubi-render/src/ground/pass.rs:447`, `sea/caustics.rs:72`, `sea/ripples.rs:82`,
    `sky.rs:785` (the moon) and `sprites/mod.rs:361` (the puffs): one layer, `None`.

  With those nine filled in, the scratch copy's whole workspace and tests checked clean, and
  `rubi-wasm-lab` for wasm32 too: nothing else in Rubirium meets wgpu 31.

- **To look at**: Rubirium's lab page takes `@saya/run`'s fill with the tag, and the fill now
  covers the four limits wgpu 31 reads that a browser may lack. Its 19 native frames and its 54
  stills should come out the same: saya's own did, pixel for pixel, on lavapipe and SwiftShader.

## From 0.3 to 0.4

0.4.0 is the rest of the additions plan (`docs/plan/library-additions-plan.html`, checkpoints 2
to 11), and the fix checkpoint 12 found on an iPad. Its entries are in the order they were made.

### A key's place, its press and its release (checkpoint 2)

- **What changed**: `App::key` takes one `saya_run::KeyEvent`: which key by its place
  (`Code`, named as the DOM's `KeyboardEvent.code`, so W, A, S and D are the same four keys on any
  layout), what it prints (`Option<Key>`: `Key` itself is unchanged), whether it went `down`, and
  its `Modifiers`. It's called on a release too. A game holding W to walk needs the release, and a
  key's place, which `Key` alone couldn't give; one call with both is clearer than two calls that
  each say half of what one key did.
- **What a project does**: `fn key(&mut self, key: Key, modifiers: Modifiers) -> bool` becomes
  `fn key(&mut self, event: KeyEvent) -> bool`. To act as before (on a press, by what it
  prints), start with `let Some(key) = event.pressed() else { return false };` and use
  `event.modifiers`. A project that builds a `KeyEvent` in a test has `KeyEvent::press(code, key,
modifiers)` and `KeyEvent::release(code)`.
- **Rubirium**: its four apps, each `fn key(&mut self, key: Key, modifiers: Modifiers)`:
  `rubi-app/src/app.rs:83` (the session: `action_for_key(key, modifiers)`, which needn't change),
  `rubi-native/src/main.rs:391` (the Mac window's bench keys, then the session's),
  `rubi-ios/src/lib.rs:170` and `rubi-wasm-lab/src/app.rs:96` (both pass on to the session). Each
  reads `event.pressed()` and `event.modifiers` where it read `key` and `modifiers`, and ignores a
  release, or every shortcut fires on the key's way up too.
- **To look at**: the runners now release every held key when the app loses the keyboard (another
  window in front, the page blurred or hidden, the app sent away), and press a held key again,
  with no print, for the app a lost device starts again. Rubirium's keys are shortcuts, which read
  only presses with a print, so neither should do anything; its tests that count a key's calls
  would see the releases.

### The C interface's key call (checkpoint 2)

- **What changed**: the key call `c_interface!` exports takes the key's USB HID usage (UIKit's
  `UIKey.keyCode`, read through the same table as the DOM's names) and whether it went down:
  `key(app, code, key, down, modifiers)`, `key` 0 for a key that prints nothing. The macro also
  takes two optional names after `stop`: `insets` (a phone's safe area) and `pads` (gamepads,
  flat).
- **What a project does**: its header's key declaration becomes
  `bool x_key(X *app, uint32_t code, uint32_t key, bool down, uint32_t modifiers);`, and its shell
  passes the press's `keyCode` beside its character, and calls it again on the release
  (`pressesEnded`). Naming `insets` and `pads` is the project's choice.
- **Rubirium**: `rubi-ios/include/rubi.h:171` (`rubi_key`) and the test in
  `rubi-ios/src/lib.rs` that holds it to the exports; its Swift,
  `apps/ios/Rubirium/Rubi.swift:528` (`rubi_key(app, character, modifiers)`) and
  `CubeView.swift:602` (`pressesBegan`, which gains `pressesEnded` for the release).
- **To look at**: nothing else in its `c_interface!` block (`rubi-ios/src/lib.rs:232`) changes.

### The page's key call, and @saya/run (checkpoint 2)

- **What changed**: the class `web_app!` makes has `key(code, key, down, modifiers)` in place of
  `key(key, modifiers)`, and new bindings: `blur`, `pointerLock`, `locked`, `motion`,
  `fullscreen`, `pads` and `insets`. `@saya/run` moves with it: keys pressed and released, the
  window's blur, the mouse held on a press while the app asks, the whole screen, the gamepads before
  each frame, and the safe area over the canvas.
- **What a project does**: nothing, if its page drives its app through `@saya/run`'s `run`. A
  page that calls `key` itself passes the event's `code` and `down` too.
- **Rubirium**: nothing to write. The lab's page calls `run` (`lab/viewer/src/main.ts:380`), and
  its TypeScript calls no binding the runner owns. Its `onKey` hook still sees a key's press first,
  and now never its release, which reaches the session and is dropped there unless the session
  heard the press.
- **To look at**: the lab's panels' keys still win; Rubirium's session asks for no pointer lock and
  no fullscreen (both default to no), so the page never asks the browser for either.

### The view's insets (checkpoint 2)

- **What changed**: `saya_run::View` has `insets: Insets`, how far in from each edge the view is
  clear of a phone's notch, corners and home bar. `View::new(width, height, scale)` makes one with
  none.
- **What a project does**: a `View { width, height, scale }` literal becomes
  `View::new(width, height, scale)`, or names `insets: Insets::NONE`.
- **Rubirium**: five literals, `rubi-app/tests/gpu.rs:19`, `rubi-app/tests/game.rs:21`,
  `rubi-native/src/main.rs:601`, `rubi-ios/src/lib.rs:290` and `rubi-wasm-lab/src/app.rs:210`.
  (`rubi-app/tests/gpu.rs:909`, `View { scale: 2.0, ..VIEW }`, needs nothing.)
- **To look at**: nothing; a desktop's insets are none.

### The mesh type (checkpoint 4)

- **What changed**: saya-gfx has one mesh type, `saya_gfx::mesh::Mesh`: triangles by an index
  into `MeshVertex`es, each a place, a normal, a uv and a colour (48 bytes, locations 0 to 3).
  Every shape gives one: `rounded_box`, and the new `cuboid`, `plane`, `sphere`, `cylinder`, `cone`
  and `capsule`. `shapes::Mesh`, whose public `vertices` was a plain list of `PositionNormal`s, is
  gone; the new mesh's fields are private, so an index always names vertices it has. The rounded
  box's triangles are what they were, vertex for vertex (a test holds their bits to the old code's).
  Beside it: `MeshBuffers` (a mesh on the GPU), `instances::{Instance, InstanceBatch}` (many copies
  in one call), `PipelineBuilder::front_face`, and saya-wgsl's `transforms`. All of those are new.
- **What a project does**: where it read `mesh.vertices` as `PositionNormal`s, it reads
  `mesh.position_normals()`, the same list. Don't follow the compiler's hint to call
  `mesh.vertices()`: those are `MeshVertex`es, twice as long, and a pipeline built with
  `PositionNormal::layout()` would misread them without an error. Moving to `MeshBuffers` and
  `MeshVertex::layout()` is the other way, with the shader taking the uv and colour too.
- **Rubirium**: `rubi-render/src/cube.rs:112` and `rubi-render/src/insides/mod.rs:126` each make
  a rounded box, upload `bytemuck::cast_slice(&mesh.vertices)` (`cube.rs:115`,
  `insides/mod.rs:129`) and draw `mesh.vertices.len()` of them (`cube.rs:227`,
  `insides/mod.rs:233`). Each becomes `let vertices = mesh.position_normals();`, then
  `cast_slice(&vertices)` and `vertices.len()`. Its own `sphere` (`insides/mod.rs:311`) makes
  `PositionNormal`s itself and needn't change.
- **To look at**: nothing draws differently. Rubirium could later draw its bodies as instances of
  one `MeshBuffers` rather than its own per-body buffers, which is its choice.

### A project's own files (checkpoint 5)

- **What changed**: a project reads its own files by name, `saya_run::files::read(name)`, from
  its `assets/` folder: beside a window's binary or the crate's folder under cargo, fetched beside
  a page, from an iOS app's bundle. For that, `saya serve` mounts `assets/` at `/assets/` and
  reloads the page when it changes; `saya build` copies it to `web/assets/`; and the template's
  iOS app copies it into the bundle (`ios/Config/copy-assets.sh`, a Run Script phase after its
  sources). The template's `.gitignore` leaves out `web/assets/`.
- **What a project does**: nothing, until it wants a file by name. A project made from 0.3's
  template that does, on iOS, copies the example's `ios/Config/copy-assets.sh` beside its own and
  adds the Run Script phase that runs it (the example's `project.pbxproj`, "Copy the assets"), and
  adds `web/assets/` to its `.gitignore`.
- **Rubirium**: doesn't build with `saya serve` or `saya build` (its lab's dev server takes only
  `@saya/tools/build` and `@saya/tools/watch`), so nothing changes; its own `assets/` folders are
  untouched.
- **To look at**: a project whose page served files of its own from `web/assets/` finds
  `saya serve` serving its `assets/` folder there instead, and `saya build` writing over them.

### The shadows module's text (checkpoint 7)

- **What changed**: saya-wgsl's `shadows` gained the cascaded lookup (`Cascades`, `cascade_lit`,
  `cascaded_lit`), and its soft filter moved out of `shadow_lit` into `soft_shadow`, which both
  lookups share. `shadow_lit` takes what it took and returns what it returned: the same taps,
  the same disc, the same bias, so it draws the same. The example's captures before and after the
  move are byte for byte the same, and its stills are unchanged. But every shader that imports
  `shadows` now has different text, and so a different fingerprint.
- **What a project does**: nothing to build. A project that holds its shaders' fingerprints (as
  Rubirium does) records them again, in a commit of its own that shows its frames unchanged.
- **Rubirium**: `rubi-render/shaders/frame.wesl:14` imports `shadows::{shadow_lit, pixel_angle}`,
  so every shader lit through the frame (about thirty) moves in `rubi-render/tests/fingerprints.txt`
  and `shaders_match_their_fingerprints` (`rubi-render/tests/shaders.rs:117`) fails until they're
  recorded again. Compare its native captures before and after first, as its LEARNINGS says.
- **To look at**: nothing draws differently. The cascades are there for Rubirium's larger scenes
  when it wants them: `saya_gfx::shadow::cascades` and a `CascadeBlock` in its frame's block.

### The C runner's large stack (checkpoint 12)

- **What changed**: `saya_run::c::on_large_stack` runs its work on an 8 MB stack switched to on
  the calling thread (the stacker crate: mapped with a guard page, unmapped after), no longer on a
  thread of its own (`saya-work`) while the caller waits. A start and a restart after a lost
  device go through it, as before. `c::start` and `c::frame` no longer ask the app and its setup
  to be `Send`, since nothing crosses to another thread. Why: a start configures the surface,
  which sets the `CAMetalLayer`'s properties, and that opens Core Animation's transaction on
  whichever thread does it. The worker thread, which had no run loop, committed it as it ended,
  and the commit laid out UIKit's windows from that thread. The walk on an iPad (iPadOS 26.5),
  whose view is first responder so a keyboard's keys reach it, then stopped at once: "Modifications
  to the layout engine must not be performed from a background thread after it has been accessed
  from the main thread", thrown on `saya-work` as it exited. The simulator's UI tests passed all
  along. On the main thread its run loop commits the transaction, as UIKit expects.
- **What a project does**: nothing to build. A project's own calls to `on_large_stack` keep
  working, and now run on the main thread; their closures needn't be `Send`.
- **Rubirium**: `core/rubi-ios/src/lib.rs:297` starts through `c::start::<Phone>`, and
  `core/rubi-ios/src/lib.rs:146` runs a frame that reloads content through `c::on_large_stack`.
  Nothing to change. Its view becomes first responder in `didMoveToWindow`, before its start
  (`apps/ios/Rubirium/CubeView.swift:130`), as the walk's does, so on 0.3 it's open to the same
  crash; taking 0.4 closes it. Not tried: its app on the iPad that showed the walk's crash wouldn't
  open, its free provisioning profile having run out. The lockfile gains `stacker` and `psm`.
- **To look at**: a reload frame maps and unmaps an 8 MB stack on the main thread, where the
  thread it replaced mapped one of its own: about the same cost.

### New, to take or leave

What 0.4 adds that changes nothing a project has, by crate, with where each is described; those
Rubirium might want are marked ◆.

- **saya-run**: files by name (`files::read`, above); pads (`App::pads`, gilrs in the window behind
  `pads`, the browser's on a page, the C interface's `pads` call for an iOS shell's
  GameController), with the held mouse (`App::pointer_lock`, `locked`, `motion`) and the whole screen
  (`App::fullscreen`). ◆ Rubirium's lab could take the held mouse for its inspector.
- **saya-view**: `Camera` (perspective or orthographic, whoever steers it) with its `Frustum`,
  `FirstPersonCamera` and `FollowCamera` (checkpoint 3).
- **saya-gfx**: `mesh` and `shapes` (box, plane, sphere, cylinder, cone, capsule), `instances`
  (copies in one call, culled by the caller's test) (checkpoint 4); `texture` (checkpoint 5);
  `shadow::cascades` and `CascadeBlock` (checkpoint 7); `SceneTargets::multisampled`,
  `DepthResolve`, `PipelineBuilder::samples` (checkpoint 8); `overlay`, `text` behind its feature,
  `lines` (checkpoint 9); `skin` (checkpoint 10). ◆ Instances for Rubirium's bodies drawn per
  body today; ◆ MSAA, cheaper than TRAA on a phone's GPU; ◆ cascades, should its scenes grow.
- **saya-wgsl**: `transforms` (checkpoint 4); `shadows::cascaded_lit`, `lights::spot_light`,
  `fog`, `facets` (checkpoint 7); `skin` (checkpoint 10).
- **saya-assets**: `images` (PNG and JPEG, checkpoint 5); `scenes` (whole glTF files, checkpoint 6) and `rigs` with it (checkpoint 10).
- **@saya/tools**: `saya serve` and `saya build` take a project's `assets/` (above).
- **The guide**: its walked yard (`saya-guide/9-a-walked-yard.md`), from a new project to keys,
  copies and a picture; and the walk (`saya-walk`), saya's second example, where every part above
  is shown working in a window, a page and an iOS app.

## From 0.4 to 0.5

0.5.0 takes up what two projects built on 0.4 (soccer-sim and sandcastle-sim) wished saya had
([wishlists.md](wishlists.md)): five faults fixed, small additions, a live page that keeps its
device on SwiftShader, and the guide's lessons from them. Its entries are in the order they were
made. One asks a project to change what it builds: `read_buffer` is read after the submit. The
others ask nothing, or have something to look at. Rubirium takes 0.4 already: its places in this
section are at its `4b0be10` (9 December 2026), paths under its `core/` unless they say otherwise.

### The glyph atlas starts over (soccer-sim's wish)

- **What changed**: a `saya_gfx::text::TextAtlas` holds one scale's glyphs. Laid out at another
  pixels-per-point, it lets the old ones go and starts over; and when a frame's glyphs don't all
  fit, those that don't aren't drawn in that frame and the atlas starts over after its `upload`.
  `clear()` does it by hand. Why: glyphs are kept by size in pixels, and a drawing within a budget
  of pixels (the walk's, soccer-sim's) has a new scale every frame of a window resized by hand, so
  the glyphs piled up until the atlas was full, and then no new text was drawn at all.
- **What a project does**: nothing to build. A project that made a fresh atlas whenever its scale
  changed (soccer-sim's `game/src/hud.rs`) can keep one.
- **Rubirium**: draws no text through saya; nothing.
- **To look at**: one atlas laid out at two scales in one frame now starts over between them, and
  the first scale's quads read the second's glyphs: keep an atlas for each scale. `upload` once a
  frame, after its last layout.

### `saya serve` watches the local crates a project builds on (soccer-sim's wish)

- **What changed**: watching, `saya serve` rebuilds for a save to any local crate the project's
  page build reads (`cargo metadata` with its dependencies, for the page's target: the project,
  then each path dependency it reaches through a normal or a build dependency), and to its
  workspace's manifest and lockfile. Before, it watched the project's own folder only, so a game
  whose page builds on a simulation crate beside it (soccer-sim's `game/` on `sim/`) rebuilt
  nothing for a save there, and saya's own `pnpm example:web` nothing for a save in `saya-gfx`.
- **What a project does**: nothing.
- **Rubirium**: its lab's dev server calls `rustWatchPaths` with its workspace's root
  (`lab/dev-server/src/plugin.ts:138`); the list of crates it now also takes is optional, so
  nothing changes.
- **To look at**: when cargo can't answer (no network for a dependency it hasn't fetched),
  `saya serve` says so and watches the project's own folder as before.

### A page's log in the console (sandcastle-sim's wish 10)

- **What changed**: the page's runner sets a `tracing` subscriber when an app first starts, unless
  the page set one already: each event at INFO and above goes to the browser's console by its level
  (`console.error`, `warn`, `info`, `debug`), one line each, `name target: message key=value`. It's
  `saya_run::log::Lines` (no new dependency: a page's module doesn't take `tracing-subscriber`).
  Before, nothing listened on a page, so every warning saya or a project logged there (a full glyph
  atlas, a GPU mirror that never landed) went nowhere.
- **What a project does**: nothing. One that bound `console.warn` by hand to see a warning
  (sandcastle-sim) can log through `tracing`. One that wants another level or format sets its own
  global subscriber before its first start.
- **Rubirium**: its lab sets its own subscriber as its module is made (`forwardCoreLogs`,
  `lab/core-js/src/core.ts:2228`, through `rubi-wasm/src/logging.rs:91`), before it starts the
  app through saya (`lab/render/src/index.ts:852`), so it keeps its own and nothing changes. Were
  that order turned round, its `initLogging` would fail ("could not install the core logger").
- **To look at**: a live page on a headless browser's software GPU loses its device about once a
  second, and each loss is now a warning and an info line in the console. Page tests that collect
  console errors are untouched.

### `read_buffer` gives a read-back to read after the submit (sandcastle-sim's wish 2)

- **What changed**: `saya_gfx::capture::read_buffer(device, encoder, source, size)` returns a
  `BufferReadback`, no longer a future. Its `read()`, called once the encoder is submitted, asks
  for the mapping as it's called and returns the future of the bytes. `BufferReadback::record`
  reads from an offset. Why: the future asked for its mapping only when first awaited, so a native
  caller that waited on the device first (`device.poll(wait_indefinitely())`) and then awaited it
  hung for ever, nothing polling the device again. It caught saya's own texture and MSAA tests and
  sandcastle-sim's GPU step. A buffer can't be mapped before the submit that copies into it, so
  the read is a step of its own, as `Readback`'s always was.
- **What a project does**: before, `let bytes = read_buffer(&device, &mut encoder, &source,
size); queue.submit([encoder.finish()]); bytes.await`; after, `let read = read_buffer(&device,
&mut encoder, &source, size); queue.submit([encoder.finish()]); let bytes = read.read();` then,
  natively, `device.poll(wgpu::PollType::wait_indefinitely())`, then `bytes.await` (or
  `pollster::block_on(bytes)`). A caller that drove the future by hand, polling the device
  between its polls, can drop the loop.
- **Rubirium**: `rubi-render/src/weather/mod.rs:897`, `Weather::read_back`, records three reads
  and returns a future that awaits them, and `rubi-render/src/lib.rs:2618`,
  `Renderer::weather_particles`, submits and returns it. It becomes: `read_back` returns the three
  `BufferReadback`s, and `weather_particles` calls `read()` on each after its submit and returns
  `async move { … sky.await? … }` over them. Its doc already asks a native caller to
  `wait_for_gpu` first, which hung on 0.4 and works on 0.5.
- **To look at**: a read-back's buffer, and a capture's, is destroyed once its bytes are read,
  rather than left to a browser's garbage collector.

### A buffer that grows destroys the one it let go of (sandcastle-sim's wish 7)

- **What changed**: `InstanceBatch::write`, `JointBuffer::write` and `Lines::write` destroy the
  buffer they grow out of (`Buffer::destroy`) rather than drop it. Why: a browser keeps a dropped
  buffer until its garbage collector comes by, so a batch that grew frame after frame held every
  size it had been. `Lines::buffer` is new, as the others have.
- **What a project does**: nothing, if it writes a batch before it records a draw with it in a
  frame, and remakes a bind group made with a `JointBuffer` when `write` says it grew (as the walk
  does). A draw recorded with the old buffer and submitted after the write that grew it is now
  refused by the GPU, where it read the old, stale buffer before.
- **Rubirium**: uses none of the three; nothing.

### A project's stills through `expectStill` (soccer-sim's wish)

- **What changed**: `@saya/tools/stills` gains `expectStill(picture, name)`, which the example's,
  the walk's and the template's stills now call in place of `expect(picture).toMatchSnapshot(name)`.
  It compares as before, unless `SAYA_STILLS_EXACT=1`: then every pixel must be the same to the
  byte (Playwright's own comparison skips pixels it judges anti-aliased even with no tolerance),
  for a change meant to draw nothing. `exactStills` and `differingPixels` are its parts.
- **What a project does**: nothing to keep working. To have the exact mode, a still's test calls
  `await expectStill(png(...), "opening.png")` (imported from `@saya/tools/stills`) for its
  `expect(...).toMatchSnapshot(...)`, as a new project's does.
- **Rubirium**: its stills compare through `toMatchSnapshot` and keep working; it would take the
  exact mode the same way, to show a shader's move draws nothing (CLAUDE.md asks the frames be shown
  identical).

### The page runner's restarts, and its trace (soccer-sim's wish)

- **What changed**: `@saya/run`'s `run` handle counts restarts itself (`restarts()`), so the count
  is right while one runs, where it asked the app, which reads 0 then (no driver to ask); and says
  whether one runs (`restarting()`). A `trace` option hears every call the runner makes on the app
  (`{ call, args, result, state, restarts }`, the state "delivered", "kept", "dropped" or
  "replayed") and each restart's course ("begun", "done", "failed" with its error). Inside, every
  call goes through `deliver(name, args)`.
- **What a project does**: nothing. A page test that wrapped the app's class to see what reached it
  (soccer-sim's `game/web/trace.js`) can pass `trace` to `run` instead.
- **Rubirium**: its lab reads `running.restarts()` (`lab/viewer/src/main.ts:1473`): the same count,
  now right during a restart too.

### A live page keeps its device on SwiftShader, on Linux (sandcastle-sim's wish 11)

- **What changed**: `@saya/tools/stills`' `softwareGpu()` (and `SOFTWARE_GPU_ARGS`, now
  `softwareGpuArgs(process.platform)`) launches Chromium on Linux with its compositor on
  SwiftShader's Vulkan (`--use-vulkan=swiftshader --use-angle=vulkan --enable-features=Vulkan`) in
  place of ANGLE's GL SwiftShader. Why: on GL Chromium composites SwiftShader in software and has no
  shared image to show a WebGPU canvas with, so it destroyed a live page's device at every frame
  shown (about once a second, as the runner started it again), and none of the page's GPU work
  finished first. Now the example's live page draws 20 s with no restart (23 before). The stills
  are byte for byte the same.
- **What a project does**: nothing. A project whose live page tests worked round the losses
  (reading only while an app runs, counting frames) keeps working, and on Linux sees none. A page
  test that waited on GPU work (sandcastle-sim's GPU mirror, run `step=cpu` for this) can now.
- **Rubirium**: its visual stills are made with `stillsProject` (`tests/playwright.config.ts:120`),
  so on Linux they launch with the new flags once it takes 0.5. saya's own fifteen stills came out
  byte for byte the same, so its 54 should; its run with `RUBI_VISUAL` shows it (its
  `captures.spec.ts:54` compares through `toMatchSnapshot`, tolerant; `expectStill` would hold every
  pixel). Its models preview names flags of its own (`tests/models-preview.config.ts:22`) and keeps
  them.
- **To look at**: the Mac's flags are as they were; whether its Chrome can composite so wasn't
  tried.

### New, to take or leave

What 0.5 adds that changes nothing a project has (the changes above aside):

- **saya-gfx**: `ComputePipelineBuilder`, `LayoutBuilder::dynamic_uniform`, `GpuTimer::compute_pass`;
  `capture::FrameReadback` (a buffer read back every frame, never waited for) and
  `BufferReadback::record` from an offset; `TextAtlas::clear`; `Lines::buffer`;
  `SkinnedInstance::with_own` and `own`.
- **saya-wgsl**: `skin::skinned_own`; `check::find_constant` and `assert_same_constants!`.
- **saya-assets**: `Trs::blend`, `Pose::blend`, `Pose::blend_some`, `rigs::below`.
- **saya-run**: `WindowApp::checking`; `log::Lines`; the page runner's `trace` option and
  `restarting()`.
- **@saya/tools**: `expectStill` and `SAYA_STILLS_EXACT`; `softwareGpuArgs`; `saya new` names the
  files that differ from its tag; `localCrates`/`readLocalCrates`.
- **The guide**: lessons from the two projects (keys and clicks, a fixed step in `f64`, the C frame
  call's time, sRGB read-backs, the shadow's normal, a workspace, a live page).

## From 0.5 to 0.6

### The pointer can show nothing (sandcastle-sim's wish)

- **What changed**: `saya_run::Cursor` has a `Hidden`, CSS's `none`: an app that draws what the
  pointer holds itself (sandcastle-sim's scoop and buckets, in its scene) has the window's runner
  show no cursor over them. A held mouse (`pointer_lock`) stays hidden as before, and comes back
  showing what the app asks for then.
- **What a project does**: nothing, unless it matches on every `Cursor` (a page's or a shell's
  binding that names each for its platform): that match needs an arm, `"none"` in CSS.
- **Rubirium**: its bindings that turn a `Cursor` into the page's and the iPad's need the arm if
  they match without a catch-all; it never asks for `Hidden`.

### No black line round a frame with occlusion

- **What changed**: saya-post's occlusion (`gtao.wesl`) takes the one neighbour a frame's first and
  last pixels have. It compared both sides, one of them the pixel itself clamped, whose difference
  of nothing always won, so the normal was no number and the pixel black: a line a pixel wide round
  every frame drawn with occlusion, spread wider by depth of field.
- **What a project does**: nothing. A frame's outermost pixels change; a still held to the byte is
  recorded again.
- **Rubirium**: the same, for its exact frames with occlusion on.

### An overlay's quad can turn (soccer-sim's wish)

- **What changed**: `saya_gfx::overlay::Quad` has a `turn` (radians, clockwise as it's seen) and
  the point it turns `about` (points), set by `Quad::turned`; `Quad::centre` is its own middle. Its
  instance is 60 bytes, the two new fields at `@location(3)`. Why: a cartoon screen's pieces lean,
  rock and spin (soccer-sim's rays behind a goal, its tilted stickers), and a quad could only stand
  straight. One left at nothing isn't turned at all, so what a project draws already comes out the
  same to the byte: the walk's stills did, and the example's are drawn the same with it and without.
- **What a project does**: nothing, if it makes its quads with `Quad::new` or `Quad::solid`. One that
  writes a `Quad` out whole adds `..Quad::default()` after the fields it gives. Text laid out by
  `TextAtlas` needs nothing.
- **Rubirium**: draws nothing through the overlay; nothing.

### New, to take or leave

What changes nothing a project has (the changes above aside):

- **saya-gfx**: `Font::width`, how wide words come out, kerned, with no GPU and no atlas (a screen
  laid out round its words before any is drawn), and `Font::ascent`, how far down a line's box its
  letters stand.
