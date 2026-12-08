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

Nothing yet. 0.4.0 is the rest of the additions plan (`docs/plan/library-additions-plan.html`,
checkpoints 2 to 11).
