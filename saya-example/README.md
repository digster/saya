# saya example

The smallest whole renderer built on **saya**, the graphics library that grew out of Rubirium's
renderer: a rounded box on a floor under a
low sun, with its long soft shadow, lit all round by a sky the example paints into a cube map at
start. The sky is drawn behind with the sun's disc glowing, then occlusion, bloom, TRAA and depth
of field run before AgX tone maps the frame, under an orbit camera. Beside the box stands a boulder
read from a file, four more stand far off as far cards, and a few glowing motes drift round it
(checkpoint 5). One crate draws it in a desktop window, in a page through the browser's WebGPU, and
in an iOS app. It's written once as saya-run's app (`src/app.rs`), and saya-run's runners drive it
on each. It depends on saya's crates and nothing of Rubirium's, and `tests/boundaries.rs` holds it
to that.

It's also the template a new project starts from: `saya new` copies it as it stands, renamed
([`@saya/tools`](../saya-tools/README.md)).

## Run it

From the repository's root:

```bash
pnpm example
```

The window: drag to orbit, scroll or pinch to zoom, Esc closes. Metal on a Mac, Vulkan on Linux.
It's `cargo run -p saya-example`.

```bash
pnpm example:web
```

Builds the WebAssembly module into `web/pkg/` and serves the page at http://localhost:5180/ (any
browser with WebGPU, Safari included: saya's fill, `@saya/run/fill`, fills in the WebGPU properties
Safari lacks before wgpu reads them, and those a real adapter declares but leaves `undefined`; if
wgpu still meets one, the page names it). `?offscreen` draws one frame into a capture and shows it
on a 2D canvas, for a headless browser whose software WebGPU can't present to a canvas.

```bash
pnpm test:example
```

The page in Chromium's software WebGPU: offscreen, as a browser lacking what Safari lacks, as one
declaring properties it leaves `undefined`, in a wide window, and live, where a drag orbits and
the wheel and a pinch (Safari's gesture events too) zoom. And five stills (`tests/example/`,
pictures under `screenshots/`): the opening view, the same without post-processing, from above,
toward the sun, and from the shadow's side. Re-record with `pnpm test:example --update-snapshots`
after a change meant to alter the look, and look at every changed picture first.

```bash
pnpm example --capture frame.png --size 960x600
```

```bash
pnpm example --check
```

`--capture` writes one frame as a PNG with no window; `--check` draws one and fails unless the box
is orange, the floor lit and the sky blue; `--compare a.png b.png [--tolerance N]` says whether
two frames are the same to within N levels. They're saya-run's window runner's, as the window is.
Both, and the window, take `--no-post` (no post-processing) and `--view x,y,z` (a direction to
look from, toward the box); the page takes `?post=off` and `?view=x,y,z`. In a container with no
GPU, point Vulkan at lavapipe first (`VK_ICD_FILENAMES=/opt/lavapipe/lvp_icd.json` here).

## On an iPhone or in the simulator

Open `saya-example/ios/SayaExample.xcodeproj` in Xcode 26 or newer, pick the **SayaExample**
scheme and an iPhone simulator, and run (⌘R). The first build compiles the example's Rust for the
simulator (`Config/build-rust.sh`, a few minutes). Drag to orbit, pinch to zoom. For a device,
put your team and a bundle identifier in `Config/Local.xcconfig` (git-ignored):
`DEVELOPMENT_TEAM = …` and `SAYA_BUNDLE_ID = …`. Xcode makes the provisioning profile itself, but
only with your Apple account signed in (Xcode → Settings → Accounts); without one a build stops at
"No Accounts". The first time a team's app goes onto a device, trust its developer there
(Settings → General → VPN & Device Management) before it opens.

The app is a SwiftUI shell round the example's C interface (`ios/include/saya_example.h`, which
`tests/interface.rs` holds to `src/ios.rs`): a view whose layer is a `CAMetalLayer`, a display
link, touches and the device's heat. On a Mac, `pnpm check:ios` runs the interface's tests in the
simulator, `saya-example --check` there, its frame against the Mac's, and the app's UI test (it
draws, and a drag orbits the camera).

## The boulder

The boulder is made by code, so the example has a file of its own to read: an icosphere pushed
in and out by a few waves, its base flattened, written as a faceted triangle soup with a colour
and a roughness a corner. Every run writes the same bytes. To make it again after changing it:

```bash
uv run saya-example/assets/boulder.py
```

Then re-record the stills (`pnpm --filter @saya/e2e test --update-snapshots`) and look at each.

## A lost device

A GPU can lose its device (a phone back from the background, a browser dropping a tab's, a
driver resetting). Every runner hears it and starts the example again on a new device, its camera
where it stood (`App::setup_again`). Headless Chromium's software WebGPU loses the live page's
device about once a second, so `pnpm test:example`'s live page is started again all the time;
its lost-device test destroys the device on purpose and checks the camera came back.

## How it's built

| File                                                          | What it does                                                                                                                                                                                                                       |
| ------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `src/lib.rs`                                                  | `Example`: the GPU and screen (saya-gfx), the shadow map and its pass, the backdrop and scene pass, the post-processing and AgX (saya-post), the camera (saya-view), captures                                                      |
| `src/look.rs`                                                 | Every number that's a matter of taste: the sun, the sky's colours, the camera, the post-processing, where the boulders stand, the motes                                                                                            |
| `src/sky.rs`, `shaders/sky.wesl`                              | The sky painted into a cube map, one face a draw, and saya-gfx's `SkyLight` prepared from it                                                                                                                                       |
| `src/scene.rs`                                                | The box, the boulder and the floor as one vertex buffer, with each surface's colour and roughness                                                                                                                                  |
| `src/model.rs`, `assets/`                                     | The boulder read from `assets/boulder.glb` with saya-assets' model reader, its normals smoothed at load; the file is embedded, and `assets/boulder.py` writes it                                                                   |
| `src/cards.rs`, `shaders/card_bake.wesl`, `shaders/card.wesl` | The far boulders: the boulder baked once into saya-gfx's far cards (`FarCards::bake`, through the example's bake pipeline), and a card an instance facing the camera, lit as the scene is from the colour and normal the bake kept |
| `src/motes.rs`, `shaders/motes.wesl`                          | The motes: a saya-gfx sprite batch rewritten each frame from the time alone, added to the light and the glow mask (`blend::ADD_GLOWING`)                                                                                           |
| `shaders/scene.wesl`, `shaders/shadow.wesl`                   | The backdrop, the lit pass and the shadow pass (`lit_surface` lights the scene and the far cards alike); the lighting, the soft shadow lookup and the sky's light are saya-wgsl's                                                  |
| `build.rs`                                                    | Joins the shaders with saya-wgsl's library into plain WGSL at build time                                                                                                                                                           |
| `src/app.rs`                                                  | The example as saya-run's `App`: which of its calls each of the runners' is, its options, and what it carries over a lost device                                                                                                   |
| `src/main.rs`                                                 | The desktop window, `--capture`, `--check` and `--compare`: saya-run's window runner, one line                                                                                                                                     |
| `src/web.rs`, `web/`                                          | The page's bindings (saya-run's `web_app!` and four of the example's), and the page, `main.js`, on saya's page runner's script half (`@saya/run`, `saya-run/web/`, which `saya serve` serves at `/saya-run/`)                      |
| `src/ios.rs`, `ios/`                                          | The C interface (saya-run's `c_interface!` and the example's start), its header, and the iOS app: a SwiftUI shell, a UI test and a hand-kept Xcode project                                                                         |
| `tests/`                                                      | The boundary, the shaders through naga and Metal with the frame block's layout, frames drawn on a real GPU and a lost device, and the C interface from C's side                                                                    |

The look's numbers are constants in `src/look.rs`, where a real project would load them from its
own settings.
