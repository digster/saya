# Getting started

## What you need

- **Rust**, through [rustup](https://rustup.rs). A project pins the toolchain saya is built with in
  its `rust-toolchain.toml`, and rustup installs it, with its targets (wasm32 for the page, the
  iPhone's and the simulator's), the first time you build.
- **The wasm-bindgen CLI**, at exactly the version of the `wasm-bindgen` crate in the project's
  `Cargo.lock`. The first page build checks it and names the command that installs the right one:
  `cargo install wasm-bindgen-cli --version <version> --locked`.
- **Node.js and pnpm**, for the page's server and the stills.
- **Xcode**, on a Mac, for the iOS app. Xcode 27 shows simulators in its Device Hub; earlier ones
  in the Simulator app.
- **saya**: a checkout of its repository at a release's tag, with `pnpm install` run once in it.
  `saya new` copies the example from it; the project it makes depends on saya by that tag, not on
  the checkout. Below, `~/lab/saya` stands for yours:

  ```bash
  git clone --branch v0.4.0 https://github.com/digster/saya ~/lab/saya
  ```

  ```bash
  cd ~/lab/saya && pnpm install
  ```

## Make a project

From any folder (an empty one is fine), with the project's folder as the argument:

```bash
node ~/lab/saya/saya-tools/bin/saya.js new orbit
```

The name comes from the folder (`--name` gives another): lowercase words joined by hyphens. It
makes `orbit/`, a copy of saya's own example renamed for it: a box and a boulder on a floor under a
low sun, a painted sky, far boulders, glowing motes and post-processing, under an orbit camera.
It depends on saya by the checkout's release tag (`saya-gfx = { git =
"https://github.com/digster/saya", tag = "v0.4.0" }` for each crate in `Cargo.toml`, and
`@saya/tools` in `package.json` from the same tag), so the checkout can go once it's made. Its
first build fetches the tag. `saya new` warns if the checkout has moved past its tag, since the
project would copy a newer example than the crates it builds on, and names the files that differ
(or says nothing the project takes does).

To work on saya and a project together, make the project with `--local`: it then reaches the
checkout's crates and tools by path, so keep the checkout where it is.

```bash
cd orbit
```

```bash
pnpm install
```

## Its four commands

```bash
pnpm dev
```

Builds the page's module and serves the page at http://localhost:5180/. A save to the crate, or
to a local crate it builds on, rebuilds it and reloads every open page; a failed build shows
cargo's errors over the page.

```bash
pnpm window
```

The desktop window: drag to orbit, scroll or pinch to zoom, Esc closes. Metal on a Mac, Vulkan on
Linux. It's `cargo run --`, so its own flags go after it: `pnpm window --capture frame.png` writes
one frame with no window, `pnpm window --check` draws one and checks it.

```bash
pnpm ios
```

On a Mac: builds the iOS app, opens it in an iPhone simulator, and shows the simulator (in Device
Hub from Xcode 27, the Simulator app before). The first build compiles the crate for the simulator:
minutes.

```bash
pnpm stills
```

Draws the page on a software GPU and compares it with the pictures in `stills/screenshots/`. The
first run records them. It uses Playwright's own Chromium: on a machine that hasn't run Playwright
at this version, install it first with `pnpm exec playwright install chromium`. And `pnpm test` runs
the crate's tests.

## Its folders

| Folder      | What it holds                                                                                   |
| ----------- | ----------------------------------------------------------------------------------------------- |
| `src/`      | The crate. `lib.rs` is the renderer (its device, passes and frame), `app.rs` the app every platform runs, `look.rs` every number that's a matter of taste, `scene.rs` the shapes |
| `shaders/`  | Its WESL shaders, joined at build time (`build.rs`)                                             |
| `assets/`   | The project's own files, read by name on every platform: the boulder's model and its script     |
| `tests/`    | Its tests: the shaders, frames on a GPU, the C interface, the crate's boundary                 |
| `web/`      | The page: `index.html` and `main.js`                                                            |
| `ios/`      | The iOS app: its Xcode project, Swift, the C header, settings in `Config/`                      |
| `stills/`   | The stills and their pictures                                                                   |

A game with a simulation of its own (no GPU, tested apart) wants it in a crate beside the app's:
make the project, then move it into a folder of a cargo workspace (`game/` beside `sim/`, a
`[workspace]` at the top listing both, the lockfile moved up). saya's tools keep working there,
since they ask cargo where the workspace, its lockfile and its target folder are, and the iOS build
names the project's own manifest, which cargo finds the workspace above; `pnpm dev` rebuilds for a
save in `sim/` too, as it watches every local crate the page builds on (soccer-sim is laid out so).

Next: [a second example](8-a-second-example.md) turns this into a scene of your own.
