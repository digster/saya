# Lessons

What wgpu, WebGPU, browsers and iOS taught while saya was built (sorted from Rubirium's
`LEARNINGS.md`, kept to what any project meets).

## wgpu and WebGPU

- **wgpu's API moves every major version**: write against the version in `Cargo.lock`, from its
  docs, not from memory. saya pins one version for every crate.
- **A device gets WebGPU's default limits unless it asks**, whatever the adapter offers, and some
  limits can't be raised: check the adapter before planning on one. Breaking a limit neither throws
  nor stops the frame loop, and the first limit broken hides the next.
- **The vertex buffer limit counts buffers (8), not attributes (16)**, which have a limit of their
  own.
- **A bind-group layout's stage visibility is checked against every pipeline that uses it**, and
  naga validates a shader, not its pipeline's layout: a group the shader reads and the layout lacks
  fails only on a device.
- **Every pipeline in a render pass with a depth attachment must name that depth format.**
- **Use `textureSampleCompareLevel` for a shadow lookup inside a loop or branch**:
  `textureSampleCompare` must be called in uniform control flow, the `Level` variant needn't be,
  and level 0 is all a shadow map has.
- **Every `Queue::write_buffer` makes a staging buffer**: many small writes cost more than one big
  one.
- **A timestamp on the web goes on a pass's descriptor**, never inside it.
- **Dropping a texture frees nothing in a browser until its garbage collector runs.** Account for
  textures from the GPU's side.
- **The renderer must own its wgpu `Instance`**: in a browser, dropping it fails every GPU callback
  still pending.
- **A browser compiles render pipelines after handing them back**: a page said it was ready, then
  ran at 0 to 20 frames a second for about two seconds while the browser's GPU process compiled
  what was built at start. Build every pipeline at start all the same, and let a timing test wait
  those seconds out.
- **A flat-interpolated value comes from a triangle's first corner on WebGPU** (and its last on
  WebGL): don't rely on which.
- **Hide a vertex past the far plane, never at clip (0, 0, 0, 0)**: triangles with w = 0 divide
  into NaN, which bloom and TRAA spread until the frame turns black. Put a hidden vertex at
  `vec4f(0.0, 0.0, 2.0, 1.0)`.

## Shaders

- **WESL mangles the names it imports**, and only resolves imports something reachable uses.
- **WGSL takes textures and samplers as function arguments**: a library function that samples is
  given the caller's bindings.
- **`target` and `smooth` are reserved words** in WGSL.
- **A test colour comes out of the output pass tone-mapped**: a shader writing bright pure red
  came out near white through AgX, so a search for red found nothing. To see whether a pipeline
  drew, compare against a capture without the draw, not for the colour written.

## Browsers

- **Safari's WebGPU lacks properties wgpu reads**: every page on wgpu needs the fill
  ([hosts](5-hosts.md)).
- **A headless browser on SwiftShader loses a WebGPU canvas's device at its first frame shown,
  unless its compositor runs on Vulkan**: on ANGLE's GL SwiftShader Chrome composites in software
  and has no shared image to back the canvas's swap chain, so it destroys the device (and none of
  its work finishes first). `--use-vulkan=swiftshader --use-angle=vulkan --enable-features=Vulkan`
  keeps it, on Linux (saya's `softwareGpu()` launches so); elsewhere draw offscreen in headless
  tests, and expect a live page to restart.
- **Just after a loss a browser can have no adapter to give**: try again a moment later.
- **In WebAssembly a stack overflow is "memory access out of bounds"**: give the module a larger
  stack if its start is deep.
- **wasm-bindgen holds an exported object borrowed for an `async fn`'s whole run**: a page calling
  it again meanwhile panics with "recursive use of an object". Return a promise from a plain
  function instead.
- **Time a page's frames by the animation frame's stamp**, not when the callback runs.
- **To find WebGPU's own reason for a failure**, wrap the browser's API in an init script and log
  what it rejects.

## iOS

- **The simulator's Metal passes 15 inter-stage values**, not 16: state what your shaders use.
- **A Rust static library brings no link flags with it**: the app's settings list what it needs
  (`rustc --print native-static-libs` says).
- **Cargo run from an Xcode build phase builds the Mac's half for iOS** unless its environment is
  cleared of Xcode's variables.
- **In an xcconfig, a later plain setting overrides an earlier conditional one.**
- **Xcode rewrites a hand-kept project file in its own layout** when it saves: keep the project
  small and the settings in xcconfig files.
- **An iOS app's main thread has 1 MB of stack**, the simulator's 8 MB: a start deep enough to pass
  on the simulator can overflow on a phone.
- **XCUITest finds a hidden label**: make a view only when it has something to show.
- **XCTest answers a system alert by itself, with "Allow".**
- **A locked device's UI tests fail "Timed out while enabling automation mode."**
- **Xcode 27 has no Simulator app**: Device Hub shows simulators.

## Rust

- **Under edition 2024 an `impl Future` return captures every lifetime in scope**, `+ 'static` or
  not: add `+ use<>`.
- **No dependency may need a newer Rust than the toolchain the project pins.**
- **A crate compiled only for one target keeps its dependencies under that target's table.**

## Measuring

- **Read a device's frame time against its GPU time before optimising anything**, and check the
  cadence (how many frames are slow), not the mean.
- **A paused or still scene hides what only a live one costs**, and a hot device's heat ceiling
  reaches into a timing run.
- **A test that skips where there's no GPU can hide a broken GPU**: read for its "no GPU" line.
