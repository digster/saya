# Upgrading wgpu

saya pins wgpu exactly (`wgpu = { version = "=30.0.2", … }` in `Cargo.toml`). Its major versions
break the API every three months or so (every 11 to 15 weeks since early 2025), and a project
hands saya wgpu's own types (a device, a texture view, a format), so a project and saya must be
on one wgpu. An upgrade is therefore a release of saya's own, made on purpose, in a commit of its
own, and a project moves when it chooses (the graphics library plan's L14).

## What moves together

| What               | Where                                                                                                                         | Why                                                                                                                                                                                                                                     |
| ------------------ | ----------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `wgpu` and `naga`  | `Cargo.toml`'s `[workspace.dependencies]`, both `=` the same version                                                          | naga is wgpu's shader compiler; `saya-wgsl`'s checks validate and translate with it, and the device compiles with wgpu's own copy                                                                                                       |
| The Rust toolchain | `rust-toolchain.toml`'s `channel` and the workspace's `rust-version`, together (`saya-tools/test/version.test.ts` holds them) | a new wgpu may need a newer Rust (30.0.2 needs 1.87); every dependency must build with the pinned toolchain                                                                                                                             |
| wasm-bindgen       | the `=` pin in `Cargo.toml`, and the CLI on every machine (`cargo install wasm-bindgen-cli --version <version> --locked`)     | wgpu's WebGPU backend depends on web-sys, js-sys and wasm-bindgen; if the lockfile's wasm-bindgen moves, the pin and the CLI move with it, since the glue and the module are a matched pair (`saya build` checks and names the command) |
| WESL               | `wesl` in `Cargo.toml`                                                                                                        | it doesn't depend on naga, so it needn't move; move it only if it must, and record the fingerprints again in a commit that shows the frames identical                                                                                   |
| The WebGPU fill    | `saya-run/web/fill.js`                                                                                                        | wgpu reads every `GPUSupportedLimits` and `GPUAdapterInfo` property it knows into Rust numbers; a new version that reads a property Safari lacks needs it in the fill                                                                   |

## The steps

1. **Read wgpu's changelog** (`CHANGELOG.md` in the wgpu repository) for every major version
   between the two, and note each breaking change saya's code meets. Don't write the new API from
   memory: read the source cargo downloads (`~/.cargo/registry/src/*/wgpu-<version>/src`).
2. **Move the pins**: `wgpu` and `naga` to `=<version>` in `Cargo.toml`, then
   `cargo update --workspace`. Check what else moved in `Cargo.lock` (web-sys, wasm-bindgen,
   raw-window-handle, objc2).
3. **Check the toolchain**: `cargo check --workspace` with the pinned Rust. If a dependency needs a
   newer one, move `rust-toolchain.toml` and `rust-version` together, and say so in the release.
4. **Fix the crates in the order they depend on each other**: `saya-wgsl` (naga's validator and
   Metal writer), `saya-gfx`, `saya-post`, `saya-view` and `saya-assets` (glam only: usually
   nothing), `saya-run` (the surface from a window, a canvas and a Metal layer), then the example.
   `pnpm lint:rust` builds for wasm32 too, where the WebGPU backend's API differs.
5. **Test here**, on lavapipe and SwiftShader:
   - `pnpm test:rust`, with `VK_ICD_FILENAMES` pointing at lavapipe's ICD on a machine with no GPU
     (the GPU tests read frames back; a lost device starts the app again);
   - the shaders' fingerprints are of the joined WGSL, which a wgpu upgrade alone doesn't change:
     if one moves, find out why before recording it;
   - `pnpm test:example`: the page, the fill, a lost device, the five stills and a made project.
     A still that changes is looked at before it's recorded again (`--update-snapshots`): a wgpu
     upgrade shouldn't move the look.
6. **Test on a Mac**: `pnpm check:mac` (Metal: the example's `--check` and the GPU tests on a real
   GPU), `pnpm check:ios` (the simulator), and the example's page in Safari
   (`pnpm example:web`), where the fill matters.
7. **Release**: a new minor version (a wgpu upgrade breaks projects' code), every part's version
   moved together, a note of the new wgpu and what changed in saya's API, then the tag.

## For a project

A project (Rubirium, or one made by `saya new`) moves by changing its tags and its own wgpu pin
in the same commit: the `tag` of each saya crate in `Cargo.toml`, `@saya/tools` (and `@saya/run`)
in `package.json`, and `wgpu = "=<version>"`. Then it fixes its own code against the new API and
runs its own checks. Rubirium's are its 19 native frames, its 54 stills and its suites; it moves
wgpu only between its own checkpoints.

## Notes from the last upgrade (to 30.0.2)

- `ShaderSource::Wgsl` needs the `wgsl` feature.
- `get_current_texture()` returns a `CurrentSurfaceTexture` enum, and `Queue::present(frame)`
  replaced `SurfaceTexture::present()`.
- `multiview` became `multiview_mask` (render pipelines and passes).
- Bind group layouts and vertex buffers are `Option`s.
- `RequestAdapterOptions` has `apply_limit_buckets`.
- wgpu 30 reads `GPUAdapterInfo.subgroupMinSize` and `subgroupMaxSize`, which Safari 26 lacks:
  the reason for the fill.
