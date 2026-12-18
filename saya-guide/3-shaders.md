# Shaders

A project writes its shaders in [WESL](https://wesl-lang.dev) (WGSL with imports and switches),
under `shaders/`, and its build script joins them into finished WGSL at build time. The GPU, and the
browser, only ever see plain WGSL; WESL and naga never ship in the module.

## The build

`build.rs` lists the shaders and makes one call:

```rust
use saya_wgsl::join::ShaderBuild;

const SHADERS: &[ShaderBuild] = &[
    ShaderBuild { name: "scene", module: "scene", switches: &[] },
    ShaderBuild { name: "glass_frosted", module: "glass", switches: &[("frosted", true)] },
];

fn main() {
    saya_wgsl::join::build(SHADERS, &[]);
}
```

- `module` is a file under `shaders/`: `scene` is `shaders/scene.wesl`, `passes::blur` is
  `shaders/passes/blur.wesl`.
- `switches` sets every `@if(name)` the shader and its imports use. A switch a build doesn't name is
  an error, so a shader can't be built with one silently left off. Build a shader twice with a
  switch on and off for two variants.
- The call writes each shader to `OUT_DIR`, and a `shaders.rs` there with a constant for each (its
  name in upper case) and `ALL`, every one by name. The crate includes it:

```rust
pub mod shaders {
    include!(concat!(env!("OUT_DIR"), "/shaders.rs"));
}
```

- A shader that doesn't join stops the build with WESL's message: file, line, what was wrong.

## Imports

A file imports from its neighbours by module path, `import package::scene::{frame, lit_surface};`,
and from saya's shader library at `package::wgsl`:

| Module                  | What it holds                                                                              |
| ----------------------- | ------------------------------------------------------------------------------------------ |
| `wgsl::lighting`        | Lambert and GGX lighting, a clearcoat, the soft shadow's sample pattern                     |
| `wgsl::shadows`         | `shadow_lit`: a light's shadow map, sampled soft (PCF); `cascaded_lit`: a sun's cascades    |
| `wgsl::lights`          | `point_light` and `spot_light`: a light's falloff, its cone, its colour                    |
| `wgsl::fog`             | `fog_amount` and `fogged`: fog by distance and by height, toward a colour                  |
| `wgsl::facets`          | `facet_normal`: a face's own normal, for surfaces drawn flat                               |
| `wgsl::transforms`      | A copy's `Instance` as saya-gfx lays it out, and its normal turned with it                 |
| `wgsl::skin`            | A rigged copy's `SkinnedInstance`, `SkinVertex`, `skin_matrix` and `skinned_own`            |
| `wgsl::sky_light`       | A sky's light: diffuse from nine numbers (spherical harmonics), reflections from a mip chain |
| `wgsl::cube`            | A cube map's faces and directions                                                          |
| `wgsl::far_cards`       | The far cards' hemi-octahedral frames and their block (`CardModel`)                        |
| `wgsl::noise`           | MaterialX's Perlin noise                                                                   |
| `wgsl::tonemap`         | AgX tone mapping (`agx(colour, exposure)`)                                                 |

WGSL takes textures and samplers as function arguments, so a library function that samples one
(`shadow_lit`) is given the project's own bindings.

A project with modules several crates or shader folders share mounts them as a `Library` beside
saya's, at `package::<root>`:

```rust
const PALETTE: saya_wgsl::join::Library = saya_wgsl::join::Library {
    root: "palette",
    modules: &[("stone", include_str!("shared/stone.wesl"))],
};

fn main() {
    saya_wgsl::join::build(SHADERS, &[PALETTE]);
}
```

Two libraries can't share a root, and `wgsl` is saya's. A library module imports another as
`super::`.

## Names in the joined text

Joining writes an imported module's names with its path (`package_wgsl__1far_cards_CardModel` for
`CardModel`); entry points and a file's own declarations keep theirs. Tests find a struct by its
own name (`saya_wgsl::check::find_struct`), so this rarely matters. WESL only resolves imports that
something reachable uses, so an unused import of a missing module isn't an error until it's used.
`target` and `smooth` are reserved words in WGSL: don't name a variable either.

## Inter-stage variables

A project asks the device for the inter-stage variables its shaders use (values passed from vertex
to fragment stage), never WebGPU's default of 16: the iOS simulator's Metal offers 15 and won't
give a device asked for more. The example states its own as `INTER_STAGE_VARIABLES` in its
`gpu_request()`, and a test holds it to what the shaders use (below).

## Checking shaders in tests

`saya_wgsl::check::ShaderSuite` checks a crate's shaders with no GPU:

```rust
static SUITE: LazyLock<ShaderSuite> = LazyLock::new(|| ShaderSuite::check(shaders::ALL));

#[test]
fn the_device_is_asked_for_the_inter_stage_variables_the_shaders_use() {
    SUITE.assert_inter_stage(INTER_STAGE_VARIABLES, "INTER_STAGE_VARIABLES");
}

#[test]
fn the_frame_block_has_the_same_layout_in_rust_and_wgsl() {
    assert_same_layout!(SUITE.get("scene"), "Frame", FrameBlock { view_proj, eye, sun });
}
```

- `check` validates each with naga and translates it to Metal's language, as a Mac or an iPhone
  would, and names every failure.
- `assert_inter_stage` fails if the device is asked for other than the most a shader passes, or
  for more than the iOS simulator's 15.
- `assert_same_layout!` compares a Rust block (`#[repr(C)]`, written with bytemuck) with its WGSL
  twin, every field's offset in order and the whole size; with no fields listed, the size alone.
  A block written from Rust must match its twin byte for byte, and WGSL's alignment rules (a
  `vec3f` takes 16 bytes) make that easy to get wrong.
- `assert_same_constants!(SUITE.get("step"), CELLS, GRAVITY, crate::step::SPREAD)` holds each Rust
  constant to the shader's of the same name (an imported one found by its joined name), kind and
  value alike, so a number a shader repeats can't drift from the crate's. Give a twinned WGSL
  constant its type (`const SPREAD: i32 = 3;`): naga works one without a type into its uses and
  keeps none.
- `assert_fingerprints(path, "BLESS", "cargo test …")` holds every shader's final text to a file of
  hashes, so a change to any shader, meant or not, is seen; set the variable to record them again.
