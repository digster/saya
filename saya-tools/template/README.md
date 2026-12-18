# {{kebab}}

A project on **saya**, the graphics library grown out of Rubirium's renderer, made with `saya new`.
It starts as saya's own example: a rounded box and a boulder on a floor under a low sun, lit all
round by a painted sky, far boulders as cards, glowing motes, post-processed, under an orbit camera.
One crate draws it in a page, a desktop window and an iOS app. Change it into yours from there.

## Run it

Install the tools once (pnpm, with Rust and the wasm-bindgen CLI the build names if it's missing):

```bash
pnpm install
```

The page, rebuilt and reloaded when you save, at http://localhost:5180/:

```bash
pnpm dev
```

The desktop window (Metal on a Mac, Vulkan on Linux; drag to orbit, scroll or pinch to zoom):

```bash
pnpm window
```

The iOS app in a simulator, on a Mac with Xcode:

```bash
pnpm ios
```

The tests (the shaders through naga and Metal, frames drawn on a GPU, the C interface, the crate's
boundary):

```bash
pnpm test
```

The stills, the page drawn on a software GPU and compared with the pictures in
`stills/screenshots/`. The first run records them; after a change meant to alter the look, record
them again and look at every changed picture first:

```bash
pnpm stills
```

```bash
pnpm stills:update
```

For a change meant to draw nothing, hold every pixel (the usual comparison lets a few stray ones
pass):

```bash
SAYA_STILLS_EXACT=1 pnpm stills
```

## What's where

| Folder                        | What it holds                                                                  |
| ----------------------------- | ------------------------------------------------------------------------------ |
| `src/`                        | The crate: the app (`app.rs`), the scene, the look's numbers (`look.rs`)       |
| `shaders/`                    | WESL, joined with saya's shader library at build time (`build.rs`)             |
| `assets/`                     | The boulder's model, and the script that makes it                             |
| `tests/`                      | The crate's tests                                                              |
| `web/`                        | The page: `index.html` and `main.js`, on saya's page runner                    |
| `ios/`                        | The iOS app: `{{pascal}}.xcodeproj`, its Swift, settings in `Config/`          |
| `stills/`                     | The stills and their pictures                                                  |

For a device, put your team and a bundle identifier in `ios/Config/Local.xcconfig` (ignored by git):
`DEVELOPMENT_TEAM = …` and `SAYA_BUNDLE_ID = …`.

saya's crates and tools come from {{saya}}.
