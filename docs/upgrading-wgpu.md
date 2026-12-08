# Upgrading wgpu

saya pins wgpu exactly (`wgpu = { version = "=31.0.1", … }` in `Cargo.toml`). Its major versions
break the API every three months or so (every 11 to 15 weeks since early 2025), and a project
hands saya wgpu's own types (a device, a texture view, a format), so a project and saya must be
on one wgpu. An upgrade is therefore a release of saya's own, made on purpose, in a commit of its
own, and a project moves when it chooses (the graphics library plan's L14).

## What moves together

| What               | Where                                                                                                                         | Why                                                                                                                                                                                                                                     |
| ------------------ | ----------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `wgpu` and `naga`  | `Cargo.toml`'s `[workspace.dependencies]`, both `=` the same version                                                          | naga is wgpu's shader compiler; `saya-wgsl`'s checks validate and translate with it, and the device compiles with wgpu's own copy                                                                                                       |
| The Rust toolchain | `rust-toolchain.toml`'s `channel` and the workspace's `rust-version`, together (`saya-tools/test/version.test.ts` holds them) | a new wgpu may need a newer Rust (30.0.2 and 31.0.1 need 1.87); every dependency must build with the pinned toolchain                                                                                                                   |
| wasm-bindgen       | the `=` pin in `Cargo.toml`, and the CLI on every machine (`cargo install wasm-bindgen-cli --version <version> --locked`)     | wgpu's WebGPU backend depends on web-sys, js-sys and wasm-bindgen; if the lockfile's wasm-bindgen moves, the pin and the CLI move with it, since the glue and the module are a matched pair (`saya build` checks and names the command) |
| WESL               | `wesl` in `Cargo.toml`                                                                                                        | it doesn't depend on naga, so it needn't move; move it only if it must, and record the fingerprints again in a commit that shows the frames identical                                                                                   |
| The WebGPU fill    | `saya-run/web/fill.js`                                                                                                        | wgpu reads every `GPUSupportedLimits` and `GPUAdapterInfo` property it knows into Rust numbers; a new version that reads a property Safari lacks needs it in the fill (a test fails for a limit it reads that the fill lacks)           |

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

## Notes from the upgrade to 31.0.1

8 December 2026, the additions plan's checkpoint 1 (`docs/plan/library-additions-plan.html`),
released alone as `v0.3.0`. 31.0.0 came out on 4 December and 31.0.1 on the 5th; the crates carry
no changelog, so these come from the compiler and from wgpu's source, 30.0.2's beside 31.0.1's.

- **`TextureDescriptor` has `texture_binding_view_dimension`**, the one change saya's code met.
  On a device without `DownlevelFlags::ARBITRARY_BINDING_VIEW_DIMENSIONS` (WebGPU's compatibility
  mode, GL) a texture's views used as bindings must have that dimension; `None` infers it from the
  texture's dimension and layer count, which makes a texture of six layers a 2D array, not a cube.
  saya names it where it binds a texture other than by that inference: the shadow maps and the far
  cards' atlases as `D2Array` (a map of one light is still read as an array), the sky's cube maps
  (saya-gfx's placeholder, the example's sky) as `Cube`. Everything else is `None`. Every other
  device ignores it, so nothing draws differently: the example's native frames on lavapipe and its
  five stills came out the same as on 30.0.2, pixel for pixel.
- **Four more limits are read and asked for**: `maxStorageBuffersInVertexStage`,
  `maxStorageBuffersInFragmentStage`, `maxStorageTexturesInVertexStage` and
  `maxStorageTexturesInFragmentStage` (`Limits::max_storage_buffers_in_vertex_stage` and so on,
  defaults 8, 8, 4 and 4). wgpu's web backend reads them on the adapter and names them in its device
  request, so a browser that lacks them would trip it as Safari's missing subgroup sizes did. The
  fill has them at the spec's defaults, and `saya-run/web/test/fill.test.ts` now reads the limits
  the resolved wgpu's `map_wgt_limits` reads and fails for one the fill lacks.
- **Moved, and re-exported where they were**: `Error`, `ErrorFilter`, `ErrorSource`, `MapMode` and
  `CompilationInfo` now live in wgpu-types; `wgpu::Error` and the rest still name them.
- **Gone**: `Instance::generate_report`, with nothing in its place; neither saya nor Rubirium
  called it.
- **New, unused by saya**: `Device::queue()`, `Device::is_surface_supported`,
  `Queue::present_with_damage`, ray tracing pipelines and passes, `from_core` and `as_core` on
  every object, WebGL texture interop.
- **Unchanged in the lockfile**: wasm-bindgen (0.2.129), web-sys and js-sys, so the CLI and its pin
  stay; wgpu 31 accepts web-sys from 0.3.104. `wgpu-core-deps-windows-linux-android` split into a
  crate for Windows and one for Linux, Android and the BSDs.
- **The iOS simulator aborted opening any device** (found on the user's Mac, the additions plan's
  checkpoint 12: every step of `pnpm check:ios` failed). 31's Metal backend probes, opening a
  device, whether it executes an indirect command buffer, to lower multi-draws to one; it skips
  virtual GPUs but not the simulator, whose `MTLSimDevice` aborts on
  `newIndirectCommandBufferWithDescriptor:maxCommandCount:options:` ("not supported in the
  simulator") instead of returning nil. wgpu fixed it after 31.0.1 (gfx-rs/wgpu#11209: no probe
  under `target_abi = "sim"`), unreleased. `InstanceFlags::STRICT_WEBGPU_COMPLIANCE`, the one flag
  that turns the probe off, would also refuse the simulator's adapter, which lacks WebGPU's core
  limits (15 inter-stage values, not 16). So, built for the simulator, saya-gfx's `Gpu::request`
  first gives that one method of the simulator's device an implementation that returns nil
  (`saya-gfx/src/simulator.rs`): the probe then says no, and wgpu keeps the per-draw loop the fix
  keeps. **On the next upgrade**: once wgpu carries #11209 (31.0.2, or 32), delete
  `simulator.rs` and its call in `gpu.rs`, and run `pnpm check:ios` without them.

## Notes from the upgrade to 30.0.2

- `ShaderSource::Wgsl` needs the `wgsl` feature.
- `get_current_texture()` returns a `CurrentSurfaceTexture` enum, and `Queue::present(frame)`
  replaced `SurfaceTexture::present()`.
- `multiview` became `multiview_mask` (render pipelines and passes).
- Bind group layouts and vertex buffers are `Option`s.
- `RequestAdapterOptions` has `apply_limit_buckets`.
- wgpu 30 reads `GPUAdapterInfo.subgroupMinSize` and `subgroupMaxSize`, which Safari 26 lacks:
  the reason for the fill.
