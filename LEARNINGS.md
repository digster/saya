# Learnings

What working on saya has taught, so it isn't learnt twice. The lessons any project on saya meets
(wgpu, WebGPU, browsers, iOS) are the guide's [lessons](saya-guide/7-lessons.md); these are the
ones about building and testing saya itself. Most were learnt while saya was still part of
Rubirium (github.com/digster/rubirium, whose own LEARNINGS.md keeps them with their history), so
"the plan" and its checkpoints are Rubirium's graphics library plan.

## Releasing (from 19 December)

- **`main` takes nothing but a pull request.** The repository's ruleset `main` (made 8 December)
  forbids deleting it and pushes that aren't fast-forwards, and asks a pull request for every
  change, with no approval needed: `git push origin <branch>:main` is declined ("push declined due
  to repository rule violations") even as a fast-forward. Tags have no ruleset. A release goes in
  by a pull request merged with a merge commit: GitHub's button never fast-forwards, and a squash
  or a rebase puts copies of the commits on `main`, leaving the tag's commit out of its history.

## Projects' wishes (from 18 December)

- **A live page on SwiftShader loses its device because Chrome composites in software.** Chrome
  takes SwiftShader on ANGLE's GL as no GPU ("Compositing: Software only", "WebGPU interop:
  Disabled" in `chrome://gpu`), and a WebGPU canvas then has no shared image for its swap chain
  (`--enable-logging=stderr` shows "Could not find SharedImageBackingFactory … WebgpuSwapChainTexture"),
  so the device is destroyed ("destroyed: Device was destroyed.") at its first frame shown, before
  any of its work finishes. A probe page that drew to a texture instead ran at 60 fps with every
  submission done. `--use-vulkan=swiftshader --use-angle=vulkan --enable-features=Vulkan` puts the
  compositor on SwiftShader's Vulkan ("Compositing: Hardware accelerated"): the canvas then kept its
  device for a minute, and the stills came out byte for byte as before. Ten other flag sets (in
  process GPU, no watchdog, no GPU compositing, Graphite, and so on) changed nothing. Linux only:
  the Mac's Chrome wasn't tried.
- **Playwright's `updateSnapshots` defaults to "missing", not "none".** `expectStill` first treated
  anything but "none" as recording and fell back to the tolerant comparison, so its first exact run
  proved nothing; caught by nudging one pixel of a recorded still and seeing it pass.
- **Playwright's pixel comparison skips anti-aliased pixels at any tolerance.** Its pixelmatch runs
  with `includeAA: false`, so `threshold: 0, maxDiffPixels: 0` isn't exact: an exact still compares
  the decoded pixels itself.
- **naga keeps no WGSL constant declared without a type.** `const SPREAD = 3;` is abstract, and the
  front end works it into its uses: `module.constants` has no `SPREAD`. A constant a test holds to
  Rust's names its type.
- **Vitest's fake timers fake `requestAnimationFrame` too.** The runner's tests give animation
  frames by hand through a stub; `vi.useFakeTimers()` replaced it and the test found no frame.
  Fake only what's meant: `vi.useFakeTimers({ toFake: ["setTimeout"] })`.
- **A test that says a change draws nothing is run once with a change in.** The exact stills' first
  run passed on a fallback; the runner hook's test was run with the hook's call taken out; the
  read-back test against the old `read_buffer`. Each failed as it should only then.

## The additions plan (from 8 December)

- **A live page's test reads what its poll saw, not a second read after.** The example's `eye`
  helper polled until the camera read non-null, then read it again to return it; on wgpu 31 a
  restart landed between the two once (headless Chromium's software GPU loses a live page's device
  about once a second), and the test failed on `null`. Anything a live page gives only while its
  app runs is taken from the poll that waited for it.
- **A wgpu release can read WebGPU properties a browser lacks.** wgpu 31's web backend reads four
  limits wgpu 30 didn't (the per-stage storage buffers and textures) and names them in its device
  request. The fill covered them only because a test now reads `map_wgt_limits` in the wgpu cargo
  resolved and fails for a limit the fill lacks; written first, it named exactly the four.
- **wgpu crates ship no changelog.** Read the old and new source side by side in cargo's registry
  (`diff` of the public `fn` and `struct` lines in `src/api/` finds most of it), then let the
  compiler find the rest. wgpu 31's one break for saya was a new field on `TextureDescriptor`.
- **A wgpu upgrade can abort in the iOS simulator, which only the Mac shows.** wgpu 31.0.1's Metal
  backend probes an indirect command buffer opening every device; the simulator's `MTLSimDevice`
  aborts on that call instead of returning nil, so `pnpm check:ios` failed at every step from the
  upgrade on, while everything here (lavapipe, SwiftShader, naga's Metal output, compiling for
  `aarch64-apple-ios-sim`) passed. Reading a new wgpu's `wgpu-hal/src/metal/` for calls made at
  device creation, and for which of them are guarded by `is_virtual` or `target_abi = "sim"`, finds
  such a probe; then search wgpu's pull requests for a fix (here gfx-rs/wgpu#11209, merged after
  31.0.1). saya's stopgap, until a release carries the fix, makes that one simulator method answer
  nil (`saya-gfx/src/simulator.rs`).
- **A private Metal class may not exist until the first device is made.** saya's first stopgap
  looked up `MTLSimDevice` by name: the simulator's apps passed, since UIKit had made a Metal device
  before saya ran, but the bare programs `pnpm check:ios` runs with `xcrun simctl spawn` still
  aborted, as the simulator's driver, which holds the class, loads only with the first device, and
  the lookup found nothing and gave up quietly. Take a class from an object
  (`MTLCreateSystemDefaultDevice`, then `object_getClass`), never by name, and warn when a guard
  finds nothing to guard.

- **A key held across a lost device has to be pressed again for the new app.** The driver first
  let every key go on a restart, as the plan's edge case allowed; on headless Chromium, whose
  software GPU loses a live page's device about once a second, a walker holding W stopped dead
  within a second, and the walk's test walked 0.4 m where it should have walked 1.5. The driver
  now keeps the held keys over a restart and presses each again, with no print (a shortcut doesn't
  fire twice), so the release reaches the new app.
- **Headless Chromium gives pointer lock.** `canvas.requestPointerLock()` in a `pointerdown`
  handler succeeds under Playwright, and `page.mouse.move` then arrives as `movementX`, so the
  walk's test turns the walker with the held mouse's real motion.
- **A new default method on a trait can take over an inherent method's calls.** The walk had
  `fn locked(&self) -> bool` of its own; once `App` gained `fn locked(&mut self, bool)`, a call
  `self.locked()` inside the walk's `App` impl (where `self` is `&mut Walk`) resolved to the trait's
  method, whose receiver matched first, and failed to build. Name a project's own accessors apart
  from the trait's calls (`mouse_held`).
- **An iOS app copied by a script of one's own loses its build step's executable bit.** The walk's
  app was copied from the example's with `renameText` and `writeFileSync`, which wrote
  `Config/build-rust.sh` as 0644; Xcode runs that script directly (`"$SRCROOT/Config/build-rust.sh"`),
  so the first build would have failed on the Mac. `saya new` keeps each file's mode; a hand-made
  copy must too (`chmod +x`), and `git diff --summary` shows the mode a commit records.
- **A private field with a method of its name sends an old caller to the method, compiled.**
  `Mesh`'s `vertices` became private, with a `vertices()` accessor; Rubirium's
  `cast_slice(&mesh.vertices)` then fails with rustc's hint to call `vertices()`, which compiles
  and uploads 48-byte `MeshVertex`es to a pipeline laid out for 24-byte `PositionNormal`s: a
  wrong picture with no error. A change that alters what a name holds says in the record which
  call replaces it (`position_normals()`) and that the hint's isn't it. Bytes cast for the GPU
  carry no type the layout is checked against.
- **three's uvs run up a picture; WebGPU's and glTF's run down it.** The walk's sign drew upside
  down: saya's shapes had copied three's uvs (v = 1 at the picture's top), which hold only because
  three flips every picture as it uploads it. saya uploads rows as decoded, top row first, as
  WebGPU samples v = 0 there and glTF writes its uvs, so the shapes take three's v turned over
  (1 − v), places and normals still three's. Look at a picture with words on it before trusting a
  uv: gravel or a palette hides a flip.
- **The image crate costs a page far more than its two decoders.** With only `png` and `jpeg` on,
  it added 446 KB to the walk's release module; png and zune-jpeg called directly (the decoders it
  uses) added 257 KB (104 KB gzipped), its conversions between every colour type being the
  difference. Measure a dependency in the release module (`saya build --release`, then
  `gzip -9c … | wc -c`), with the call stubbed out once to see its share.
- **A binary in the iOS simulator has no cargo round it.** `xcrun simctl spawn` runs a test binary
  from the target folder with only the `SIMCTL_CHILD_`-prefixed environment passed through, so
  `CARGO_MANIFEST_DIR` isn't set and nothing is beside the binary: `pnpm check:ios` gives each
  crate's binaries `SAYA_ASSETS`, one crate at a time so each gets its own folder.
- **`@builtin(front_facing)` counts against the inter-stage limit.** The walk's textured fragment
  shader took four locations and `front_facing`, and wgpu 31 refused all three of its pipelines
  ("found 4 user-defined fragment shader input variables, which exceeds the limit (4)" with a
  deduction for `FrontFacing`); the failed submit then read back as an all-white capture, sky
  included. saya-wgsl's suite counts the built-in and named the fix, but only once run: run
  `cargo test --test shaders` before the first capture after a shader change.
- **Measure a kit's pieces before laying them out.** Kenney's roof pieces looked alike by name: a
  `roof-gable-end` has a gable wall at +X and a hip at −X, a `roof-gable` a wall at both ends.
  Two guesses at quarter turns gave an M-shaped roof; counting each piece's normals (which way its
  vertical faces and slopes point) settled it in one step.
- **A pack's site may not be reachable from the cloud, and its mirror may be.** kenney.nl and
  poly.pizza answered 403 here, Quaternius's packs are Google Drive folders whose files said
  "Quota exceeded", and OpenGameArt carried Kenney's own CC0 zips. Check each file's licence in
  the zip itself (`License.txt`), and note where it came from beside it.
- **A file's material numbers aren't always meant.** Kenney's Nature Kit marks every material
  fully metal (`metallicFactor` 1) and lists `KHR_materials_unlit` without applying it; a
  renderer honouring the metal would draw its trees dark. Read what's there faithfully
  (saya-assets does) and decide in the renderer what to draw (the walk lights all as non-metal).
- **A start that reads files is paid again at every lost device.** Headless Chromium's software GPU
  loses a live page's device about once a second, and the walk's start began fetching, parsing and
  decoding 44 files in an unoptimised module (the town's palette 15 times): it spent most of each
  second starting, and a held W walked 0.25 m where 2.5 was due. The walk keeps what it has read
  for its restarts (files don't change while a page is open), and saya-assets' `scenes::Loader`
  decodes a picture several files name once; the suite went from 3.2 to 1.3 minutes.
- **On iOS, nothing that touches a layer runs on a thread of its own** (checkpoint 12). The C
  runner ran a start on a short-lived 8 MB thread (`saya-work`); configuring the surface sets the
  `CAMetalLayer`'s properties, which opens Core Animation's implicit transaction on that thread,
  and a thread without a run loop commits it as it ends (`CA::Transaction::release_thread` in
  `_pthread_exit`). The commit laid out UIKit's text-effects window, there because the view was
  first responder for a keyboard, from that thread, and iPadOS 26.5 threw "Modifications to the
  layout engine must not be performed from a background thread" 3 ms after "saya walk ready". The
  simulator's UI tests had passed every time: only a device showed it. The console's stack has
  no symbols; the device's crash report does, and names the thread:
  `xcrun devicectl device info files --domain-type systemCrashLogs`, then `device copy from`, and
  read `threads[].frames[].symbol` in the `.ips` JSON. A large stack goes on the calling thread
  instead (`stacker::grow`), which keeps everything where UIKit expects it.
- **A frame's time on a device says little when the display caps it.** The walk's readout eases
  the time between display-link frames, held at 60 Hz, so a reading of 16.7 ms says only that it
  keeps up. Metal's HUD shows the GPU's own time each frame beside it: launch with
  `MTL_HUD_ENABLED=1` in the environment (`devicectl device process launch -e` takes it as JSON),
  and `devicectl device capture screenshot` brings the screen back to read. On the iPad, 50.4 ms
  of GPU against 50.4 ms between frames said the GPU alone held it back.
- **Compare two hosts' frame times at the same pixels.** Round 1 set Safari's 75 ms against the
  walk's window's 16.7 and read Safari as slow; Safari's window was nearly five times the size, at
  2× about 11 million pixels against 2.3. At the same window the native walk took 26 ms and Safari
  60, and at one pixel a point both held 60. Read the canvas's size with the time.
- **On a Mac, GPU time per process is in the I/O registry.** `ioreg -r -c AGXDeviceUserClient -a`
  gives each Metal client's creating process and its `accumulatedGPUTime` in ns; sampled a second
  apart, near 1000 ms a second means that process holds the GPU busy. Safari draws in its GPU
  process (`com.apple.WebKit.GPU`), so the page's GPU time shows there, beside its 2% CPU. No
  Instruments, no permission. Safari's own timeline only covers the page: its script took 0.85 ms
  a frame, and its screenshots instrument slowed frames from 60 ms to 138.
- **A walk test holds a key over frames, never the clock.** Two of `tests/walk/page.spec.ts`'s
  tests held W for 1 s or 600 ms and asked for a distance walked: they passed in the Linux
  container and failed on the Mac (0 to 0.6 m against more than 1). The walk steps at most
  0.25 s a frame (`frame` in `saya-walk/src/app.rs`), and SwiftShader on the Mac holds the live
  page's fourth frame or so up for 7 to 8 s just after it's ready, key or no key (no frames at
  all meanwhile, though the page answers), then draws 7 or 8 a second. A hold that falls in the
  stall walks one clamped step, or none. They now hold a key until the walker has gone far
  enough (`walkedPast`) and watch a stop over frames (`framesAfter` on `__SAYA__.frames()`, which
  the page counts), never fewer than `STILL_FRAMES`, enough that a key still held would walk past
  the 5 cm a stop allows even at 120 fps. Each was run once with its mistake in (W never let go;
  W's place held for Z's) and failed at its stop by more than 4 m. The blur's and the pad's tests
  waited on the clock until 19 December, when the pad's failed here under a loaded `pnpm check`
  (800 ms, no frame, 0 m walked): both now hold over frames too, and the blur's, run with the
  runner's blur taken out, failed by 3.75 m.
- **A test that's meant to catch a mistake is run once with the mistake in.** The instances GPU
  test passed first time; drawing the mirrored copies with the upright pipeline, then dropping the
  cofactor matrix's sign, each failed it at the mirrored copy, so it holds what it says.

## Its own repository (graphics library plan, checkpoint 8, 29 November)

- **A `workspace:` dependency can't be installed from git.** pnpm installs one package of a git
  monorepo (`github:digster/saya#v0.1.0&path:/saya-tools`), but a `workspace:*` dependency inside
  it fails (`ERR_PNPM_WORKSPACE_PKG_NOT_FOUND`): outside saya's workspace there's no workspace to
  find it in. `@saya/tools` names `@saya/run` by the release's tag instead, and saya's own
  `pnpm-workspace.yaml` overrides that to `workspace:*`, so the checkout's runner is linked here and
  a project gets the tag's. Both specs must move with the version (`version.test.ts`).
- **oxfmt formats TOML and Markdown too.** Run over the whole repository it wrapped a long
  dependency in `Cargo.toml` across three lines, which `saya new`'s line-at-a-time manifest reader
  would have cut short in every project. TOML is in its ignore list, a test reads every shared
  dependency as one line, and the guide is left alone too (its code blocks are quoted exactly).
- **Names a made project inherits are saya's to keep clean.** The GPU tests read
  `RUBI_REQUIRE_GPU`, which every project made from the example would have carried; it's
  `SAYA_REQUIRE_GPU` now. Search the example for Rubirium's names before a release.
- **The example's name in lower case reaches a person.** A project made from the tag opened a
  window titled "saya · example", logged under the target `example`, and said "The example can't
  run here" on its page and in its app: `saya new` renames every spelling of `saya-example`, but
  none of these. The window's title is the crate's name (`env!("CARGO_PKG_NAME")`), the log lines
  take their module's target, the messages say "This page" and "This app", and `LEFTOVER` refuses
  each again. Look at a made project's window, page and log, not only its files' names.
- **A frames comparison must rebuild the binary it runs.** A script that draws frames with an
  existing binary (`target/debug/…`) compares whatever was last built: after a change to where a
  dependency comes from, build first, and check the binary's time.
- **A scratch folder named for the process is shared by every test in the binary.** Rust runs a
  test binary's tests on threads of one process, so `temp_dir().join(format!("…-{}",
process::id()))` is one folder for all of them. saya-wgsl's suite test wrote its shader there
  from four tests at once, and now and then one joined another's half-written file and found "no
  struct Frame in the shader" (three failures in about one run of three, since checkpoint 7). A
  test that joins on eight threads at once failed five of eight; a counter in the name fixed it.
  Name a test's folder for the call, not only the process.
- **Never move a pushed tag.** cargo and pnpm both record the commit a tag pointed at in their
  lockfiles; a moved tag leaves every project's lockfile naming a commit the tag no longer is. A
  fix is the next version.

## Built inside Rubirium (graphics library plan, checkpoints 1 to 7)

- **Moving shader code into saya-wgsl moves fingerprints without moving pixels.** WESL writes an imported function's module into its name (`package_wgsl_shadows__1shadow_lit`), so moving `shadow_light`'s body into the library changed the text of the 30 shaders lit by the fixed or point lights, while 19 native captures stayed identical. A fingerprint guards a shader's text, not what it draws: when code moves on purpose, compare frames, then record the fingerprints again in that commit alone.
- **A library module imports another as `super::`** (`import super::lighting::vogel_disk;` in `shadows.wesl`). The router hands the library's resolver its modules by their path under `package::wgsl`, so a relative import resolves among them without naming the mount.
- **WGSL takes textures and samplers as function arguments.** saya-wgsl's `shadow_lit` takes the maps (`texture_depth_2d_array`) and the comparison sampler as arguments, so the library declares no bindings and each renderer keeps its own group layout. naga validates it and translates it to Metal.
- **Compare a move against frames taken before any change, from a copy of the binary.** `rubi-native --capture` on lavapipe is deterministic, so a fixed list of views drawn before the first commit and again after each one shows a change that should draw nothing drew nothing, pixel for pixel. Copy the baseline binary out of `target/` first: the next build overwrites it.
- **Every page on wgpu needs the WebGPU fill, not only the lab's.** saya's example page shipped without `compat.ts`'s fill and failed in Safari with the lab's old error ("expected a number argument, found undefined", inside the async start, so the page stayed blank). Chromium reproduces it: an init script deletes `GPUAdapterInfo.prototype.subgroupMinSize` and the rest before the page loads (`tests/example/page.spec.ts`). A page's error and `unhandledrejection` listeners show such a failure, since `start()` never settles. A browser may also declare a property and leave it `undefined`, which a fill that checks `name in prototype` passes over: check a real adapter's values too (`fillUndefinedWebGpu`). The bindings' glue names each read after its property (`__wbg_subgroupMinSize_<hash>`), so the error's stack says which one wgpu tripped on.
- **A `display` rule beats `[hidden]`.** The example page's error panel was styled `#fatal { position: fixed; inset: 0; display: grid }`; the author's `display` outranks the browser's own `[hidden] { display: none }`, so the "hidden" panel was laid out, empty and transparent, over the whole canvas, and no drag, wheel or pinch reached it. The picture looked right, so nothing showed it but trying to move the camera. Style such an element as `#fatal:not([hidden])`, and test the page's input with real pointer events (`page.mouse`), which hit-test as a person's do.
- **Paint a cube map's six faces in one encoder by instance, not by uniform.** `queue.write_buffer` lands before the encoder runs, so a face number written into a uniform before each face's pass leaves all six reading the last. The example's sky draws each face as `draw(0..3, face..face + 1)` and reads `@builtin(instance_index)`.
- **A sun no brighter than its sky leaves no shadow.** The example's first sky light (strength 1, a pale sky) gave the floor about as much light from the sky as from a low sun, so the shadow read barely darker after AgX. Outdoors the sun is several times the sky: the example's sun is 6 and its sky light 0.7. Check a shadow against the lit ground in the tone-mapped frame, not in linear light.
- **The committed faceted stills can be older than `main`'s look.** On 27 November they predated the model remake, so a stills run against them fails whatever the change. To show a change draws nothing, record the stills at the commit before it (a worktree, `--update-snapshots=all`, which rewrites every still rather than only those past the tolerance) and after it, and compare the two folders' files.
- **Headless Chromium's software WebGPU loses a live page's device about once a second** (when it composites in software: since 18 December, saya's flags on Linux put the compositor on Vulkan and it keeps it; see "Projects' wishes" above). With saya-run's page runner listening for it (graphics library plan, checkpoint 3), the example's live page was started again over and over, which the earlier pages never noticed (frames on a lost device fail quietly). A live test there must expect restarts: read the camera only while there's an app (`__SAYA__.eye()` is null meanwhile) and don't count on one restart. Two things it showed that hold on a real GPU too: a restart from the script, freeing the app and starting a new one from the address, carries nothing over, so the page's class restarts in place through Rust (`restart()`, the app's `setup_again`); and events that came while it restarted were dropped, so the runner keeps them and replays them in order.
- **Just after a loss a browser can have no adapter to give.** Chrome's software GPU answered `requestAdapter` with nothing for a moment ("webgpu found no adapters"), so a restart is tried again with growing waits (`RESTART_TRIES`, `RESTART_WAIT_MS` in `runner.js`), keeping what it would start from (`saya_run::Restart`) between tries.
- **wasm-bindgen works inside another crate's `macro_rules`** if its attribute is told where it lives: `#[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen, wasm_bindgen_futures = …, js_sys = …)]`, as `web_app!` does, so the project needs no wasm-bindgen of its own for the class (it does for a second `#[wasm_bindgen] impl` of its own). Give the class's methods `&self` and keep the app in an `Rc<RefCell<…>>`: an async method with `&mut self` holds the JS object borrowed across its await, and a frame meanwhile throws "recursive use of an object".
- **`macro_rules` can't join identifiers** (no `paste` in the tree), so `c_interface!` takes each exported name (`frame: rubi_frame,`). A test that finds a header's functions in the source must read those lines too, not only `extern "C" fn`.
- **Through the driver, a Debug build's session start overflows a test thread's 2 MB.** Starting `Session` directly fits; through `Driver::start`, and twice for a restart, it didn't ("has overflowed its stack"). The runners give it 8 MB (a Mac's main thread; the C runner's `on_large_stack`), so the test runs on an 8 MB thread too, and the driver boxes the app's start future so it doesn't sit on the caller's stack.
- **A static library only for iOS: `cargo rustc --crate-type staticlib`.** The example's crate types stay `cdylib` and `rlib`; its Xcode step asks for the static library alone (`ios/Config/build-rust.sh`), so other builds don't spend disk on one. It even builds on Linux for `aarch64-apple-ios-sim` (no linker runs for a static library), and `-- --print native-static-libs` lists the frameworks the app must link. A crate that compiles C for its target (rubi-native's `meshopt`) can't be checked that way here.
- **A Swift app target and its C module can't share a name.** The example's app target is `SayaExample`, so its C interface's module is `SayaExampleC` (`ios/include/module.modulemap`), as Rubirium's app imports `Rubi`.
- **A full `cargo test --workspace` can fill the session's disk.** `target/debug/deps` had grown to 33 GB of stale builds, and the run died linking. A file written while the disk was full came out cut short (ARCHITECTURE.md lost its end, silently), so after "No space left on device" check every file written meanwhile against git, and clear `target/debug` (it all rebuilds) before a long run. In checkpoint 5 it had reached 47 GB, most of it test executables left by earlier builds under old hashes: deleting only those (`find target/debug/deps -maxdepth 1 -type f -executable ! -name '*.*' -mmin +120 -delete`) freed 19 GB and kept the libraries, so the next run only relinked its tests. Clearing `incremental` alone wasn't enough: the test build filled the 11 GB it freed.
- **Every saya project states its inter-stage variables, or it won't start in the iOS simulator.** The example asked for WebGPU's defaults (16 values between shader stages); the simulator's Metal offers 15, and wgpu refuses a device asked for more than the adapter has ("Limit 'max_inter_stage_shader_variables' value 16 is better than allowed 15"), so its interface tests, `--check`, frame and app all failed there on the user's first `pnpm check:ios`. Lavapipe and SwiftShader offer more, so nothing here showed it. Rubirium's renderer had learned this (`INTER_STAGE_VARIABLES`, 13); the example now does the same (`saya_example::INTER_STAGE_VARIABLES`, 3, its scene pass's), under a test that counts every shader it builds, saya-gfx's and saya-post's included, and fails above 15.
- **rustfmt doesn't settle on an attribute inside `macro_rules`.** `web_app!`'s `#[$crate::web::wasm_bindgen::prelude::wasm_bindgen(…)]` came out indented further on every `cargo fmt`, so `fmt:check` failed after a format. The macro is `#[rustfmt::skip]` and laid out by hand; run `cargo fmt` twice to see a file is stable.
- **XCUITest finds a hidden label.** The example's view kept its failure label from the start, `isHidden`, inside a view that is itself the accessibility element, and `app.staticTexts["failure"].exists` was true all the same, so its UI test's "no failure shown" failed on an app that was drawing. Add such a view only when there's something to show (`ExampleView.fail`), or check `isHittable` or the text, not `exists`.
- **A public trait's `async fn` draws a warning** (`async_fn_in_trait`, an error under `-D warnings`): saya-run's `App::start` is declared `-> impl Future<Output = …>`, and impls still write `async fn start`.
- **A shared cell's guards outlive a plain reference's borrow, so native code that builds can panic in a browser.** On the lab's page the session's world sits in an `Rc<RefCell<Sim>>` (graphics library plan, checkpoint 4); natively it's a plain `Sim`. A `RefMut` has a `Drop`, so it's held to the end of its scope, where the borrow checker lets a plain `&mut` go after its last use: `match world.write().reload(..) { Ok(r) => draw(&world.read(), r) }` builds natively and panics in a browser. `rubi-app/src/world.rs` gives both targets guards with a `Drop` (natively an empty one), so such code fails to build on the Mac too; a `compile_fail` doctest holds it. Bind a guard in a block of its own when a few lines use it and the session is used after.
- **Under edition 2024 an `impl Future` return captures every lifetime in scope, `+ 'static` or not.** `Renderer::capture(&mut self, sim: &Sim, ..) -> Result<impl Future + 'static, _>` still borrowed `sim` as far as callers knew, so a guard passed as a temporary (`&world.read()`) was "dropped while borrowed". `+ use<>` (precise capturing) says it holds none; `capture_frames` already had it.
- **Don't hold a shared cell across an `await`.** The renderer's start read the world after waiting for the device; with the world in the page's cell, a page call during that wait (a lost device's restart while the toolbar is live) would meet it borrowed. The start is split: `Renderer::request_gpu` waits and reads nothing, `Renderer::with_gpu` builds from the world with nothing to wait for (`Renderer::new` is the two).
- **In WebAssembly a stack overflow is "memory access out of bounds".** Rust's wasm32 lays the stack out first, so overflowing it traps on an address below zero, and afterwards every call into the module fails (here the core's `advance`). wasm-ld gives 1 MB unless told; the session's start in a debug build (saya-run's page and driver, `Session::start_over`, the renderer's build) needs more, as it needs an 8 MB thread natively. `rubi-wasm-lab/build.rs` asks for 8 MB (`-zstack-size`).
- **wasm-bindgen holds an exported object borrowed for an `async fn`'s whole run.** `LabApp.start(…, core: &Core, …)` as an `async fn` kept the page's `Core` borrowed while the device was requested, and the page's loop calling `core.advance()` meanwhile threw "recursive use of an object detected which would lead to unsafe aliasing in rust". A binding that only needs something of the object at the start is a plain `fn` that takes it at once and returns a `Promise` (`future_to_promise`) of the rest.
- **core-js keeps views of the world, which only its own calls refresh.** `LabCore` reads the pieces, the galaxy, the layout, the fauna, the terrain and the faces once and re-reads them in `reloadPack`. When the session reloaded the shared core instead, the page went on seeing the old layout (the content suite's live edit). Anything that changes the core past `LabCore` tells it with `LabCore.reloaded(report)`.
- **An offscreen page has no surface to size its canvas.** wgpu sizes the canvas when it configures a surface; offscreen there's none, so the canvas stayed at the browser's 300 × 150 and the census, which matches textures to the canvas's size, found none. The page keeps an offscreen canvas at the session's drawing size.
- **Time a page's frames by the animation frame's stamp, not by when the callback runs.** saya's runner first read `performance.now()` in its callback; on the Mac, the lab's GPU-bound close-up and inspect segments then read 54 and 57 fps with almost no slow frames, where the page's own loop (timing by the stamp) had read 60 fps with 6 to 13 % slow. The stamp snaps to the display's refresh, as a phone's display link timestamp does, so the bench and the governor read intervals as the display paced them. Pointers keep `performance.now()`, the same timebase.
- **A test that finds a struct by its joined name follows a module's move** (checkpoint 5). WESL puts a struct's module path into its name, as it does a function's, so moving `plants/hemi_oct.wesl` into saya-wgsl as `far_cards.wesl` turned `package_plants__1hemi_oct_CardModel` into `package_wgsl__1far_cards_CardModel`, and `struct_layout` in `rubi-render/tests/shaders.rs` stopped finding it. Since checkpoint 7 a test names a block by its own name (`assert_same_layout!`, `saya_wgsl::check::find_struct`), which finds it however the join wrote it, so a move no longer breaks it; re-bless the fingerprints all the same.
- **A generic part a project names takes its labels as `&'static str` when it makes them** (`far_cards::CardLabels`). The texture census wants `'static` labels, and a method handing back labels it built from a borrowed name can't give them; Rubirium's tree cards and the example's boulder cards each pass their own three strings at the bake.
- **A model made by code ships as both the script and its file** (the example's boulder). `assets/boulder.py` is a uv script with no dependencies that writes the same bytes every run (no randomness, fixed waves), so the GLB is committed beside it and embedded with `include_bytes!`: the window, the page and the iOS app all read it without loading files, and a change to the script shows as a changed binary in review. Write a soup with each triangle's own normal and let saya-assets' smooth normals round it, as Rubirium's plants are, so the reader's real path is the one exercised.
- **saya's packages are JavaScript with hand-kept declarations, not TypeScript** (checkpoint 6). Node's type stripping refuses a `.ts` file under `node_modules` (`ERR_UNSUPPORTED_NODE_MODULES_TYPE_STRIPPING`), so a TypeScript package works in this workspace (pnpm links resolve to their real path outside it) and breaks the day a project installs it. `@saya/run` and `@saya/tools` are `.js` with `.d.ts` beside them, and each package's `tsc -p .` checks its tests against the declarations, which is what keeps the two in step.
- **Vite runs plugins' `buildStart` hooks in parallel.** A generic "build the module" plugin beside a "compile the content with it" plugin can't promise the second waits for the first, so the lab's dev server kept its one plugin and takes saya's build and watch as functions (checkpoint 6).
- **pngjs writes RGB by laying each pixel over white by its alpha**, not by dropping it: `PNG.sync.write(picture, { colorType: 2 })` turned a half-transparent black pixel into 127 grey. Rubirium's stills (whose alpha is the glow mask) have always been recorded that way, so `@saya/tools/stills`' `png(…, { alpha: false })` keeps it; a test now says so.
- **A project outside a workspace shares less of its target folder than it seems.** cargo unifies features per workspace, so a project made by `saya new` compiles wgpu and the rest again with its own features even with `CARGO_TARGET_DIR` pointed at `target`; only what matches exactly is reused.
- **`cargo update --workspace --offline` trims a copied lockfile to a project's own graph, every version kept** (353 entries to 313, the only new one the project's). `cargo metadata` (with dependencies) trims it too, but then fails offline downloading packages for targets never built here (android-activity).
- **`pnpm install --offline` fails for a new importer whose packages' metadata isn't cached** (`ERR_PNPM_NO_OFFLINE_META`), even with every tarball in the store. `pnpm install --prefer-offline` resolves from the registry and downloads nothing.
- **A save to any `Cargo.toml` rebuilds the running lab dev servers' core** (the watch counts manifests as sources), so it reloads the pages of a browser suite that's running. Edit a manifest, even a comment, only between suite runs.
- **A project outside the checkout doesn't see its rust-toolchain.toml.** rustup reads the file from the working folder upward, so a project `saya new` made in `/tmp` built with the machine's default stable, which had no wasm32 standard library ("can't find crate for `std`" building the page; its native tests passed, on the wrong compiler). A made project carries its own pin, the checkout's `[toolchain]` table. rustup goes by the working folder, not `--manifest-path`, so run a project's cargo from its folder.
- **Xcode 27 has no Simulator app; Device Hub shows a simulator instead.** `saya ios` booted a simulator with `simctl`, built, installed and launched the app, and the user saw nothing: a simulator booted that way has no window until an app shows it, and `open -a Simulator` failed ("Unable to find application named 'Simulator'"). On that Mac's Xcode 27.2 there's no `$(xcode-select -p)/Applications` at all, Spotlight and `open -b com.apple.iphonesimulator` find nothing, and Open Developer Tool offers **Device Hub**, which lists the simulators and devices and showed the booted simulator running Orbit. `saya ios` looks for the Simulator app (its usual path, Spotlight by bundle identifier), then for it or Device Hub in the Xcode bundle, the Simulator app first, falls back to `open -a "Device Hub"`, and says which it opened.
- **A Vitest test that runs cargo needs more than the 5 s default.** `cargo metadata` and `cargo update` took 6 and 15 s on the first run after the container sat idle, and well under one after; such tests take a timeout of their own (`CARGO_TIMEOUT` in `saya-tools/test/`).
- **A guide's lessons go from the lesson's own entry, not its first line.** Writing saya's guide (checkpoint 7) from LEARNINGS' bold leads, four glosses came out wrong (a hidden vertex at clip zero breaks by NaN, not by being drawn; `textureSampleCompare`'s limit is uniform control flow, not derivatives): read each entry whole before restating it.
- **Test a walk-through by applying its own code blocks.** The guide's second example quotes a made project's code; following it in an empty folder with each step's "find" block replaced from the page itself (not retyped) found the page right, and a unit test now does the same without building, so a change to the example that would strand the page fails a test.
- **Check the diff of a scripted cut between two markers.** A Python cut of `tests/ios.test.ts` from its helpers to the `check:ios` block also took the `ios:lib` tests between them; lint found it through the imports it left unused.
- **A test's bound read off the look goes stale when the look moves.** The leaves' test (additions plan, checkpoint 7) counted 480 of 500 leaves lower half a second on, which held while they fell from 12 m; lowered to 8 m, 25 reached the ground and started again at the top in that time and it failed. A bound that depends on the look's numbers is worked out from them (`look::LEAF_FALL`, `look::LEAF_TOP`), not written as a count.
- **Fog for a walker's eyes washes out a map.** The walk's fog, right along the ground, hid 28% of the floor from the plan 40 m above, and its stand-in's colour check failed. A view straight down through that much air isn't what fog is for: the plan from above draws with none.
- **`cargo test --workspace` stops at the first test binary that fails.** The rest of the crates aren't run, so the count looks short with no other failure named; `--no-fail-fast` runs them all and reports every failure together.
- **A read-back waits forever if the device is polled before its map is asked for.** saya-gfx's MSAA test (additions plan, checkpoint 8) submitted, polled with `wait_indefinitely`, then called `Readback::read` (which asks for the map as it starts) and awaited `read_buffer` (which asks on its first poll): nothing polled the device again, and the test hung for ten minutes. Ask first, then poll: start `read()` before the poll. Since 0.5 `read_buffer` gives a `BufferReadback` whose `read()` asks as it starts too, after sandcastle-sim hung the same way (`tests/readback.rs` holds it: a read is ready at its first poll once the device was waited on).
- **Count what an effect changes against a frame without it, not across the whole frame.** Counting "pixels between their neighbours" over the walk's frame barely told MSAA from none (873 against 738): the gravel's texture and the leaves make such pixels either way. The share of the aliased frame's hard steps that the other frame softens told them apart at once (0.28 against 0), since a texture's steps and a cut-out's are the same in both.
- **`--update-snapshots` rewrites only the stills that no longer match.** Playwright's default is `changed`: a still within `STILL_MATCH`'s tolerance (0.1 colour distance a pixel, 0.2% of pixels) is left as it was. Turning MSAA on in the walk (checkpoint 8) moved only edges, faintly, so five of its seven stills stayed the aliased frames of before while every test passed. For a change meant to alter the look, record with `--update-snapshots=all` (with `--grep still` for the stills alone), then look at each.
- **A skinned mesh's own node's transform is ignored, so its rest pose isn't where its node puts it.** saya-assets' first test of Khronos's rigged samples (additions plan, checkpoint 10) expected each vertex at rest where the mesh's node placed it, and RiggedSimple failed for all 160: its mesh node sits under a turned armature whose turn the inverse bind matrices already undo. What holds for every well-made file is that at rest every joint's matrix is the same one, so the mesh moves whole, undeformed.
- **gltf's readers borrow for the lifetime their closure's buffer type names.** A reader function taking `&'a gltf::Gltf` and `F: Fn(gltf::Buffer<'a>) -> …` couldn't call `skin.reader(get)` on a skin collected inside it ("`skin` does not live long enough"); a closure bound `F: for<'b> Fn(gltf::Buffer<'b>) -> …` lets each reader borrow for as long as it lives (`saya-assets/src/rigs.rs`), as `read_primitive` does by taking `&'a gltf::Primitive<'a>`.
- **Look at a model's own preview before calling its drawing wrong.** Kenney's Mini Characters drew with long arms reaching to the ground from a bind pose that holds them straight out; the CPU's skinning agreed with the GPU's, and the pack's `Previews/` showed the same arms. The rig was right; the style is the maker's.
- **A walk-through's additions must keep clear of the project's own checks.** The guide's walked yard (additions plan, checkpoint 11) scattered a hundred boulders that its find-and-replace test accepted, but followed in an empty folder the made project failed its own GPU check: a boulder stood on the point where `tests/gpu.rs` looks for the box's shadow. Follow a page once with a build, not only its text test: the template's checks are part of what it hands on.

## On wgpu (Rubirium's wgpu renderer plan)

- **WESL 0.4.0's linker doesn't keep its declarations' order** (wgpu renderer plan, CP5). It gathers imports through hash maps seeded afresh each run, so the same files joined to differently ordered WGSL from one build to the next (26 joins of 30 differed for the cave's shader), and shader fingerprints moved with no shader changed. `saya_wgsl::join` sorts the module-scope declarations (their order means nothing in WGSL); `tests/shaders.rs` joins every shader a dozen times against the built text. A synthetic three-module test didn't reproduce it: test such a fix on the real shaders.
- **This checkout fills the container's disk in a day of checkpoints.** Native, release, wasm32 and iOS builds of every test binary, rebuilt as the crates change, reached 54 GB of `target/` and stopped a test run with "No space left on device" twice in the additions plan (checkpoints 7 and 9), the second time while a formatter was writing. Deleting `target/*/incremental` and test binaries older than half an hour (`find target/debug/deps -maxdepth 1 -type f -executable ! -name '*.so' -mmin +30 -delete`) freed 15 to 20 GB at once; check what a formatter wrote after such a failure.
- **The disk fills with duplicate builds of the same crates.** Building with two toolchains (1.93.1 and the latest), for the host and for wasm32, and with several feature sets left 20 to 30 copies of `naga`, `wesl` and `wgsl-parse` in `target/debug`: 19 GB, until a write failed with "No space left on device". Deleting `target/debug` costs a few minutes' rebuild and is safe; deleting only `target/debug/incremental` and the wasm32 one frees 5 to 8 GB and costs less (CP7). In CP9 `cargo clean -p wesl -p naga -p wgsl-parse -p rubi-render -p rubi-native -p saya-wgsl -p lalrpop` (run from `core/`) freed 17 GB at once: it removes every copy of those packages' builds, the stale ones included. Removing `target/debug` with `rm -rf` is refused while the shell's working directory is inside it.
- **A GPU test in a generic crate needs a backend from its dev-dependencies** (CP10). The workspace's `wgpu` has no backend features (each host picks its own), so `Instance::new` panics in `saya-gfx`'s tests; `[target.…dev-dependencies] wgpu = { features = ["vulkan"] }` (Metal on a Mac) turns one on for the tests alone. Linux's llvmpipe has timestamp queries, so `tests/timer.rs` runs here.
