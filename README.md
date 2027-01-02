# saya

A graphics library on [wgpu](https://wgpu.rs), for a scene drawn the same in a web page, a desktop
window and an iOS app from one Rust crate. It grew out of
[Rubirium](https://github.com/digster/rubirium)'s renderer, and draws with what that renderer
needed: shadows from a sun, a sky that lights the scene, post-processing (occlusion, bloom,
temporal anti-aliasing, depth of field, AgX), sprites, far cards, models read from files, and an
orbit camera. It's a library, not an engine: a project writes its own passes and shaders on shared
plumbing.

**Start with [the guide](saya-guide/README.md)**: it makes a project and walks it to a scene of
your own without asking you to read saya's source.

## What's here

| Folder         | What it holds                                                                                                                                                                   |
| -------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `saya-gfx`     | The device and the screen, a frame's targets (MSAA too), shadows, a sky's light, meshes, instances, sprites, far cards, text and lines over the frame                           |
| `saya-wgsl`    | The shared WGSL library, joining WESL shaders at build time, checking shaders in tests                                                                                          |
| `saya-post`    | The output pass (exposure, AgX, a grade, a spotlight) and the post-processing passes before it                                                                                  |
| `saya-view`    | Cameras (orbit, first person, follow; perspective or orthographic), the frustum, rays, flights and the inspector; no GPU                                                        |
| `saya-assets`  | Reading models (one-primitive GLB, or whole glTF files with their rigs behind `scenes`), smooth normals, PNG and JPEG; no GPU                                                   |
| `saya-run`     | The loop: what an app answers, a runner for a window, a page and a phone's C interface (script half `@saya/run`), and files read by name                                        |
| `saya-example` | [The example](saya-example/README.md): a lit box and boulders on a floor, in a window, a page and an iOS app; the template every project starts from                            |
| `saya-walk`    | The walk: saya's second example, a yard walked with the keys, the held mouse, a pad or a finger, in three views; shows each part the plan adds                                  |
| `saya-tools`   | [`@saya/tools`](saya-tools/README.md): the `saya` command (`new`, `serve`, `build`, `ios`) and the stills' plumbing                                                             |
| `saya-guide`   | [The guide](saya-guide/README.md)                                                                                                                                               |
| `tests`        | The example's page, its stills and a made project in Chromium; the Mac's and the iOS simulator's checks                                                                         |
| `docs`         | [Upgrading](docs/upgrading.md) and [upgrading wgpu](docs/upgrading-wgpu.md); [the additions plan](docs/plan/library-additions-plan.html); [projects' wishes](docs/wishlists.md) |

How the parts fit, and why: [ARCHITECTURE.md](ARCHITECTURE.md).

## A project on saya

From a checkout at a release's tag:

```bash
git clone --branch v0.6.0 https://github.com/digster/saya ~/lab/saya
```

```bash
cd ~/lab/saya && pnpm install
```

```bash
node ~/lab/saya/saya-tools/bin/saya.js new ~/lab/orbit
```

The project depends on saya by that tag (`saya-gfx = { git = "https://github.com/digster/saya",
tag = "v0.6.0" }`, `"@saya/tools": "github:digster/saya#v0.6.0&path:/saya-tools"`), so it needs
the checkout only to be made. [Getting started](saya-guide/1-getting-started.md) has the rest.

## Working on saya

Requirements: Rust through rustup (`rust-toolchain.toml` pins the version and its targets), the
wasm-bindgen CLI at the lockfile's version (`cargo install wasm-bindgen-cli --version 0.2.129
--locked`), Node.js 24 and pnpm 10, and Xcode on a Mac for the iOS app. On Linux the walk's
gamepads need libudev's headers (`apt-get install libudev-dev`).

```bash
pnpm install
```

| Command                                         | What it does                                                                                       |
| ----------------------------------------------- | -------------------------------------------------------------------------------------------------- |
| `pnpm example`                                  | The example in a desktop window (`--check`, `--capture f.png`, `--compare a.png b.png` after `--`) |
| `pnpm example:web`                              | The example's page at http://localhost:5180/, rebuilt and reloaded on a save                       |
| `pnpm walk`, `pnpm walk:web`                    | The walk in a window and its page (at http://localhost:5180/): W A S D, the mouse, V, G for facets |
| `pnpm test`                                     | The crates' tests and the packages' tests                                                          |
| `pnpm test:example`                             | The example's page, its five stills and a made project, in Chromium on SwiftShader                 |
| `pnpm test:walk`                                | The walk's page steered by keys, the mouse and a pad, and its stills, on SwiftShader               |
| `pnpm lint`, `pnpm fmt:check`, `pnpm typecheck` | oxlint and clippy (native and wasm32), oxfmt and cargo fmt, the packages' declarations             |
| `pnpm check`                                    | All of the above                                                                                   |
| `pnpm check:mac`                                | On a Mac: the example's `--check` through Metal, the GPU tests on the Mac's GPU                    |
| `pnpm check:ios`                                | On a Mac with Xcode: the example, the walk and a made project in the iOS simulator                 |

GPU tests draw where there's an adapter: a Mac, Linux with a GPU, or Linux with lavapipe
(`VK_ICD_FILENAMES` pointing at its ICD). Elsewhere they print "no GPU here" and pass;
`SAYA_REQUIRE_GPU=1` makes them fail instead. The stills draw on SwiftShader, Chromium's software
GPU, so a still comes out the same on any machine of an OS; `PLAYWRIGHT_CHROMIUM_PATH` names a
Chromium other than Playwright's own. See [.env.example](.env.example).

A change to the example reaches every new project: `pnpm test:example` makes one and checks it
builds, passes its tests and draws the example's opening still, and `pnpm test:unit` checks the
guide's walk-through still finds the code it changes. Re-record the stills only for a change meant
to alter the look (`pnpm --filter @saya/e2e test --update-snapshots`), and look at each; a change
meant to draw nothing holds every pixel with `SAYA_STILLS_EXACT=1 pnpm test:example`.

## Releases

A release is a tag, `v<version>`, of the one version the crates and packages share. To make one:
move the version in `Cargo.toml`, `saya-run/web/package.json` and `saya-tools/package.json`, and
`@saya/tools`'s spec for `@saya/run`, together (a test holds them); run `pnpm check`, and on a Mac
`pnpm check:mac` and `pnpm check:ios`; commit; tag; push the tag. Projects move by changing their
tags. A wgpu upgrade is a release of its own: [docs/upgrading-wgpu.md](docs/upgrading-wgpu.md).

| Release  | What it holds                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `v0.1.0` | The crates, packages, example, template and guide as Rubirium's graphics library plan built them, moved here at its checkpoint 8, on wgpu 30.0.2                                                                                                                                                                                                                                                                                                                       |
| `v0.2.0` | An app says what the pointer shows (`saya_run::Cursor`, `App::cursor`), and the window's runner shows it as the window's cursor                                                                                                                                                                                                                                                                                                                                        |
| `v0.3.0` | wgpu and naga at 31.0.1, saya's calls as they were ([docs/upgrading-wgpu.md](docs/upgrading-wgpu.md)); the iOS simulator kept from aborting on wgpu 31's probe                                                                                                                                                                                                                                                                                                         |
| `v0.4.0` | The additions plan ([docs/upgrading.md](docs/upgrading.md)): keys by their place, the held mouse, pads and touch; cameras; instanced meshes and shapes; pictures and whole glTF files; cascaded shadows, fog and a spot light; MSAA; text; skinned figures; and the walk, a second example                                                                                                                                                                             |
| `v0.5.0` | What two projects on 0.4 wished for ([docs/wishlists.md](docs/wishlists.md), [docs/upgrading.md](docs/upgrading.md)): `saya serve` watching every local crate, a glyph atlas that starts over, a page's log in the console, `read_buffer` read after the submit, grown buffers freed; compute pipelines and their timing, a read-back every frame, pose blends, exact stills; a live page that keeps its device on SwiftShader; and the projects' lessons in the guide |
| `v0.6.0` | What sandcastle-sim and soccer-sim asked for next ([docs/upgrading.md](docs/upgrading.md)): a pointer that shows nothing, no black line round a frame with occlusion, an overlay quad that turns, and a font that measures its words with no GPU                                                                                                                                                                                                                       |

## Licence

MIT, see [LICENSE](LICENSE).
