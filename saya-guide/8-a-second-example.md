# A second example: a garden of stones

From a new project to a scene of your own, changing only the project's files: a teal plinth with
three stones round it, lit by a warm low sun, with slow blue fireflies drifting between them. Along
the way it changes the project's checks, which are its own to keep in step with what it draws.

You need what [getting started](1-getting-started.md) lists. Each step says the file, what to find
in it, and what to put in its place.

## 1. Make the project

From an empty folder:

```bash
node ~/lab/saya/saya-tools/bin/saya.js new garden
```

```bash
cd garden
```

```bash
pnpm install
```

`pnpm window` (or `pnpm dev`, then http://localhost:5180/) shows saya's own example under the new
name: an orange box, a boulder beside it, far boulders, motes. Everything below changes that.

## 2. A warmer sun

The look's numbers are all in `src/look.rs`. Find the sun's light and its disc:

```rust
pub const SUN_COLOR: [f32; 3] = [6.0, 5.6, 5.0];
```

```rust
pub const SUN_RADIANCE: [f32; 3] = [40.0, 36.0, 30.0];
```

and make them an evening's, less blue in both:

```rust
pub const SUN_COLOR: [f32; 3] = [6.0, 4.4, 3.0];
```

```rust
pub const SUN_RADIANCE: [f32; 3] = [40.0, 26.0, 14.0];
```

The sky's light and its painted cube map are worked out from these at start, so nothing else needs
to know.

## 3. Three stones instead of one

Still in `src/look.rs`, find where the boulder stands:

```rust
pub const BOULDER_AT: [f32; 3] = [1.15, 0.0, 0.85];
pub const BOULDER_TURN: f32 = 0.6;
pub const BOULDER_SCALE: f32 = 1.0;
```

and put a ring of stones in its place, each where it stands on the floor (x, z), its turn about its
upright (radians) and its size:

```rust
pub const STONES: [[f32; 4]; 3] = [
    [1.15, 0.85, 0.6, 1.0],
    [-1.25, -0.75, 2.1, 0.8],
    [0.45, -1.45, 4.0, 0.7],
];
```

The comment above it still speaks of one boulder: say what the stones are instead.

In `src/scene.rs`, `boulder_vertices` places the one boulder from the model the project reads from
`assets/boulder.glb`. Replace the whole function:

```rust
pub fn boulder_vertices() -> Vec<Vertex> {
    let model = crate::model::boulder().expect("the embedded boulder reads (model.rs's test)");
    let turn = glam::Mat3::from_rotation_y(look::BOULDER_TURN);
    let at = glam::Vec3::from(look::BOULDER_AT);
    model
        .iter()
        .map(|v| Vertex {
            position: (turn * glam::Vec3::from(v.position) * look::BOULDER_SCALE + at).into(),
            normal: (turn * glam::Vec3::from(v.normal)).into(),
            color: v.color,
        })
        .collect()
}
```

with one that places the model once for each stone:

```rust
pub fn boulder_vertices() -> Vec<Vertex> {
    let model = crate::model::boulder().expect("the embedded boulder reads (model.rs's test)");
    look::STONES
        .iter()
        .flat_map(|&[x, z, turn, size]| {
            let turn = glam::Mat3::from_rotation_y(turn);
            let at = glam::Vec3::new(x, 0.0, z);
            model.iter().map(move |v| Vertex {
                position: (turn * glam::Vec3::from(v.position) * size + at).into(),
                normal: (turn * glam::Vec3::from(v.normal)).into(),
                color: v.color,
            })
        })
        .collect()
}
```

The shadow pass draws the same vertices, so the stones cast shadows with no more change. The far
boulders (`FAR_BOULDERS`) are cards baked from the same model at start; they stay as they are.

## 4. A teal plinth

In `src/scene.rs`, the box's colour (linear) and roughness:

```rust
const BOX_COLOR: [f32; 4] = [0.80, 0.30, 0.08, 0.45];
```

becomes a teal stone, a little rougher:

```rust
const BOX_COLOR: [f32; 4] = [0.04, 0.42, 0.45, 0.6];
```

## 5. Fireflies

The motes are a sprite batch whose places come from the time alone (`src/motes.rs`). Their count,
speed and light are in `src/look.rs`:

```rust
pub const MOTES: usize = 14;
```

```rust
pub const MOTE_SPEED: f32 = 0.25;
```

```rust
pub const MOTE_LIGHT: [f32; 3] = [3.2, 2.4, 0.9];
```

More of them, slower, and blue:

```rust
pub const MOTES: usize = 30;
```

```rust
pub const MOTE_SPEED: f32 = 0.12;
```

```rust
pub const MOTE_LIGHT: [f32; 3] = [0.6, 1.8, 3.2];
```

They add to the light and to bloom's glow mask (`blend::ADD_GLOWING`), so they glow.

## 6. The checks follow the scene

The project checks what it draws, and two checks expect an orange box. `pnpm window --check` runs
`check` in `src/app.rs`; find:

```rust
            if !(top[0] > top[2] + 40 && top[0] > 60) {
                return Err(format!("the box's top isn't orange: {top:?}"));
            }
```

and make it expect teal, more blue than red:

```rust
            if !(top[2] > top[0] + 20 && top[2] > 60) {
                return Err(format!("the plinth's top isn't teal: {top:?}"));
            }
```

`tests/gpu.rs` draws frames on a GPU and asserts the same in three places. Change each

```rust
top[0] > top[2] + 40
```

to

```rust
top[2] > top[0] + 20
```

and the word `orange` in their messages to `teal`.

## 7. Run it

```bash
pnpm test
```

The crate's tests: its shaders through naga and Metal, frames drawn on a GPU (on a machine with
none, the GPU tests say "no GPU here" and pass), its C interface, its boundary.

```bash
pnpm window --check
```

It prints `ok on …` with the plinth's top, the floor and the sky it read, or which of them is
wrong.

```bash
pnpm window
```

Or the page, rebuilt as you save:

```bash
pnpm dev
```

## 8. Its stills

A new project has no pictures until it records them. Record its first still, then look at
`stills/screenshots/<your platform>/opening.png`: the plinth, the stones with their shadows (the
third stands behind the plinth from this first view), the far boulders and the fireflies.

```bash
pnpm stills:update
```

From now on `pnpm stills` holds the garden to it, and fails on a change to the look until you
look at the new picture and record it again:

```bash
pnpm stills
```

To add a still, copy `stills/opening.spec.ts` with another name and a view: the page takes
`?view=x,y,z` (the direction to look from) and `?post=off`, as `web/main.js` reads them.

## Where to go from here

- Every number that's a matter of taste is in `src/look.rs`: the camera's first view and limits,
  the shadow map's size, the post-processing's settings (`POST`).
- A new model: write a GLB of one mesh and one primitive (as `assets/boulder.py` does), read it in
  `src/model.rs`, and add its vertices in `src/scene.rs`.
- A new pass or shader: [shaders](3-shaders.md) and [drawing](4-drawing.md).
- On an iPhone: `pnpm ios` on a Mac, [hosts](5-hosts.md).
