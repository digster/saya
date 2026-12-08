# A walked yard: keys, copies and a picture

From a new project to a scene you walk through, changing only the project's files: W, A, S and D
carry the camera over the ground, a hundred boulders stand round the box in one draw, and the
floor is gravel, a picture read by name. It's what the walk (`saya-walk`) does at its start, in
the template's own terms; the shaders below are the walk's, quoted (a test holds them to it).

You need what [getting started](1-getting-started.md) lists, and [the second example](8-a-second-example.md)
shows how the steps read: each says the file, what to find in it, and what to put in its place.

## 1. Make the project

From an empty folder:

```bash
node ~/lab/saya/saya-tools/bin/saya.js new yard
```

```bash
cd yard
```

```bash
pnpm install
```

## 2. Walk it

saya's runners pass every key by its place on the keyboard (`Code`, the same on a French or a US
layout), down and up. In `src/app.rs`, find the runner's names:

```rust
use saya_run::{App, Drawn, Phase, Pointer, Readback, Start, View, WheelMode};
```

and take its key event too:

```rust
use saya_run::{App, Drawn, KeyEvent, Phase, Pointer, Readback, Start, View, WheelMode};
```

Find the frame's call:

```rust
    /// The camera glides on by the time since the last frame, then a frame is drawn. The first
    /// frame, and the first after being away, has no interval.
```

and answer keys before it:

```rust
    /// A key by its place: W, A, S and D held walk the camera over the ground.
    fn key(&mut self, event: KeyEvent) -> bool {
        self.walk_key(&event)
    }

    /// The camera glides on by the time since the last frame, then a frame is drawn. The first
    /// frame, and the first after being away, has no interval.
```

In `src/look.rs`, find how far the camera may go:

```rust
pub const FARTHEST: f32 = 14.0;
```

and say how fast it walks:

```rust
pub const FARTHEST: f32 = 14.0;
/// How fast W, A, S and D walk the camera over the ground, metres a second.
pub const WALK_SPEED: f32 = 2.5;
```

In `src/lib.rs`, find the camera's names:

```rust
use saya_view::{OrbitCamera, OrbitDrive, OrbitSettings};
```

and take saya-run's keys beside them:

```rust
use saya_run::{Code, HeldKeys, KeyEvent};
use saya_view::{OrbitCamera, OrbitDrive, OrbitSettings};
```

Find the camera among the renderer's fields:

```rust
    camera: OrbitCamera,
    drive: OrbitDrive,
```

and keep the keys held beside it:

```rust
    camera: OrbitCamera,
    drive: OrbitDrive,
    /// The keys held now: W, A, S and D walk the camera.
    held: HeldKeys,
```

Find where the drive is made:

```rust
            drive: OrbitDrive::default(),
```

and hold no keys at the start:

```rust
            drive: OrbitDrive::default(),
            held: HeldKeys::default(),
```

Find where each frame moves the camera:

```rust
        self.camera.update(dt_sec);
```

and walk first:

```rust
        self.walk(dt_sec);
        self.camera.update(dt_sec);
```

Then find:

```rust
    /// Where world point `point` falls on the drawing, in pixels from its top left.
```

and put the key and the walk before it. A key the renderer doesn't take goes back to the runner
(`false`); `HeldKeys` passes a release only for a key it saw go down:

```rust
    /// Notes a key going down or up, and says whether the renderer takes it: W, A, S and D, by
    /// their place on any keyboard.
    pub fn walk_key(&mut self, event: &KeyEvent) -> bool {
        let walking = matches!(event.code, Code::KeyW | Code::KeyA | Code::KeyS | Code::KeyD);
        walking && self.held.pass(event)
    }

    /// Carries the camera over the ground by the keys held, `look::WALK_SPEED` metres a second:
    /// ahead and back along the way it looks, to either side across it, its turn kept.
    fn walk(&mut self, dt_sec: f32) {
        let held = |code| f32::from(u8::from(self.held.codes().contains(&code)));
        let way = Vec2::new(
            held(Code::KeyD) - held(Code::KeyA),
            held(Code::KeyW) - held(Code::KeyS),
        );
        if way == Vec2::ZERO || !dt_sec.is_finite() {
            return;
        }
        let (eye, target) = (self.camera.eye(), self.camera.target());
        let ahead = ((target - eye) * Vec3::new(1.0, 0.0, 1.0)).normalize_or_zero();
        let right = ahead.cross(Vec3::Y);
        let step = (ahead * way.y + right * way.x).normalize_or_zero()
            * look::WALK_SPEED
            * dt_sec.max(0.0);
        self.camera.place(eye + step, target + step);
    }

    /// Where world point `point` falls on the drawing, in pixels from its top left.
```

`pnpm window` now walks: the box and the boulder pass by, and a drag still turns the camera round
what it looks at.

## 3. A hundred boulders in one draw

Each copy is the boulder's mesh placed by its own transform, every copy written to one of
saya-gfx's `InstanceBatch`es and drawn in one call. The shaders take a copy beside its vertex
with saya-wgsl's `transforms`. In `shaders/scene.wesl`, find:

```wgsl
import package::wgsl::sky_light::{sh_irradiance, sky_diffuse, sky_specular};
```

and import them, as the walk's scene shader does:

```wgsl
import package::wgsl::sky_light::{sh_irradiance, sky_diffuse, sky_specular};
import package::wgsl::transforms::{Instance, instance_model, transform_normal};
```

Find the fragment shader:

```wgsl
@fragment
fn fs(input: VertexOut) -> @location(0) vec4f {
```

and put the walk's mesh vertex and its copies' vertex shader before it:

```wgsl
/// A vertex of saya-gfx's meshes (`MeshVertex`): the boulders are copies of one.
struct MeshIn {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    /// rgb: the surface's colour, linear; a: its roughness.
    @location(3) color: vec4f,
}

/// A copy of a mesh: placed by its transform, its normal turned to stay square to its surface
/// however it's scaled, and its colour and roughness the mesh's times its tint's.
@vertex
fn things_vs(vertex: MeshIn, instance: Instance) -> VertexOut {
    let model = instance_model(instance);
    let world = (model * vec4f(vertex.position, 1.0)).xyz;
    var out: VertexOut;
    out.clip = frame.view_proj * vec4f(world, 1.0);
    out.world = world;
    out.normal = transform_normal(model, vertex.normal);
    out.color = vertex.color * instance.tint;
    return out;
}

@fragment
fn fs(input: VertexOut) -> @location(0) vec4f {
```

The copies cast shadows too. In `shaders/shadow.wesl`, find:

```wgsl
struct ShadowView {
```

and import the copies:

```wgsl
import package::wgsl::transforms::{Instance, instance_model};

struct ShadowView {
```

then find its vertex shader:

```wgsl
fn vs(@location(0) position: vec3f) -> @builtin(position) vec4f {
    return shadow.view_proj * vec4f(position, 1.0);
}
```

and put the walk's shadow shader for copies after it:

```wgsl
fn vs(@location(0) position: vec3f) -> @builtin(position) vec4f {
    return shadow.view_proj * vec4f(position, 1.0);
}

/// A copy of a mesh: its place moved by its transform.
@vertex
fn things_vs(@location(0) position: vec3f, instance: Instance) -> @builtin(position) vec4f {
    return shadow.view_proj * instance_model(instance) * vec4f(position, 1.0);
}
```

In `src/look.rs`, find the walking speed you added:

```rust
pub const WALK_SPEED: f32 = 2.5;
```

and say how many boulders stand about:

```rust
pub const WALK_SPEED: f32 = 2.5;
/// How many copies of the boulder stand round the box.
pub const BOULDERS: usize = 100;
```

In `src/lib.rs`, find:

```rust
use saya_gfx::gpu::{Gpu, GpuError, GpuRequest};
```

and take saya-gfx's copies and meshes:

```rust
use saya_gfx::gpu::{Gpu, GpuError, GpuRequest};
use saya_gfx::instances::{Instance, InstanceBatch};
use saya_gfx::mesh::{Mesh, MeshBuffers, MeshVertex};
```

Find the motes among the renderer's fields:

```rust
    /// The motes: soft glowing sprites in one of saya-gfx's batches.
    motes: motes::Motes,
```

and keep the boulders beside them:

```rust
    /// The motes: soft glowing sprites in one of saya-gfx's batches.
    motes: motes::Motes,
    /// The boulder as one of saya-gfx's meshes, its copies in one batch, and the pipelines that
    /// draw them lit and into the shadow map.
    boulder: MeshBuffers,
    boulders: InstanceBatch<Instance>,
    boulders_pipeline: wgpu::RenderPipeline,
    boulders_shadow: wgpu::RenderPipeline,
```

Find where the motes are made:

```rust
        let motes = motes::Motes::new(&device, &queue, &frame_layout);
```

and make the boulders after them, their copies written once:

```rust
        let motes = motes::Motes::new(&device, &queue, &frame_layout);
        let boulder = boulder_mesh(&device);
        let mut boulders = InstanceBatch::new(&device, "boulders", look::BOULDERS);
        boulders.write(&device, &queue, &boulder_copies());
        let (boulders_pipeline, boulders_shadow) =
            boulders_pipelines(&device, &frame_layout, &shadow_layout);
```

Find where the renderer is put together:

```rust
            cards,
            motes,
```

and hand it the boulders:

```rust
            cards,
            motes,
            boulder,
            boulders,
            boulders_pipeline,
            boulders_shadow,
```

Find the shadow pass's draw:

```rust
            pass.set_pipeline(&self.shadow_pipeline);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.draw(0..self.vertex_count, 0..1);
```

and draw the copies into the shadow map after it:

```rust
            pass.set_pipeline(&self.shadow_pipeline);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.draw(0..self.vertex_count, 0..1);
            pass.set_pipeline(&self.boulders_shadow);
            self.boulders.draw(&mut pass, &self.boulder);
```

and the scene pass's:

```rust
            pass.set_pipeline(&self.scene_pipeline);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.draw(0..self.vertex_count, 0..1);
```

and draw them, lit, after it:

```rust
            pass.set_pipeline(&self.scene_pipeline);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.draw(0..self.vertex_count, 0..1);
            // The hundred boulders, in one call.
            pass.set_pipeline(&self.boulders_pipeline);
            self.boulders.draw(&mut pass, &self.boulder);
```

Last, find:

```rust
/// The vector with a fourth component of 0.
```

and put the boulder's mesh, its copies' places and its pipelines before it. The copies keep clear
of the way between the camera's first place and the box, and of the box's shadow, so the first
view, and the project's checks, still see both:

```rust
/// The boulder from its file as one of saya-gfx's meshes, its colour kept in its vertices.
fn boulder_mesh(device: &wgpu::Device) -> MeshBuffers {
    let model = model::boulder().expect("the embedded boulder reads (model.rs's test)");
    let vertices = model
        .iter()
        .map(|v| MeshVertex {
            position: v.position,
            normal: v.normal,
            uv: [0.0; 2],
            color: v.color,
        })
        .collect();
    let indices = (0..model.len() as u32).collect();
    let mesh = Mesh::new(vertices, indices).expect("the boulder is whole triangles");
    MeshBuffers::new(device, "boulder", &mesh)
}

/// Where each copy stands, turned and sized its own way: in a ring round the box past its
/// shadow, along the golden angle, the same every run, none on the way from the camera's first
/// place to the box.
fn boulder_copies() -> Vec<Instance> {
    let opening = Vec2::new(look::OPENING_EYE[0], look::OPENING_EYE[2]).normalize();
    let tries = 4 * look::BOULDERS;
    (0..tries)
        .map(|i| {
            let angle = i as f32 * 2.399_963;
            let out = 3.4 + 2.2 * (i as f32 / tries as f32).sqrt();
            (i, angle, Vec2::new(angle.cos(), angle.sin()) * out)
        })
        .filter(|(_, _, at)| at.normalize().dot(opening) < 0.3)
        .take(look::BOULDERS)
        .map(|(i, angle, at)| {
            let size = 0.25 + 0.35 * ((i * 7 % 11) as f32 / 10.0);
            Instance::placed(
                Vec3::splat(size),
                glam::Quat::from_rotation_y(angle * 3.0),
                Vec3::new(at.x, 0.0, at.y),
            )
        })
        .collect()
}

/// The boulders' pipelines: lit into the scene with its frame (`things_vs`, then `fs`), and into
/// the sun's shadow map, each copy placed by its transform.
fn boulders_pipelines(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    shadow_layout: &wgpu::BindGroupLayout,
) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
    let buffers = [MeshVertex::layout(), Instance::layout()];
    let module = shader(device, "boulders", shaders::SCENE);
    let lit = PipelineBuilder::new("boulders", &module)
        .groups(&[frame_layout])
        .vertex("things_vs", &buffers)
        .fragment("fs", &[HDR_FORMAT.into()])
        .cull(wgpu::Face::Back)
        .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
        .build(device);
    let module = shader(device, "boulders' shadow", shaders::SHADOW);
    let shadow = PipelineBuilder::new("boulders' shadow", &module)
        .groups(&[shadow_layout])
        .vertex("things_vs", &buffers)
        .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
        .build(device);
    (lit, shadow)
}

/// The vector with a fourth component of 0.
```

A hundred boulders now stand round the box, every one in a single draw, each casting its shadow.

## 4. Gravel underfoot

The floor becomes a picture: the walk's gravel, read by name like any file of the project's own,
decoded in Rust (saya-assets' `images`), given its mips on the GPU (saya-gfx's `texture`) and
repeated over a plane. Copy it into the project's `assets/`:

```bash
cp ~/lab/saya/saya-walk/assets/ground.jpg assets/
```

In `Cargo.toml`, give the line that begins `saya-assets =` the `images` feature: inside its
braces, after what's there, `, features = ["images"]`. In `src/look.rs`, find the boulders' count:

```rust
pub const BOULDERS: usize = 100;
```

and name the picture, and how many metres each repeat of it covers:

```rust
pub const BOULDERS: usize = 100;
/// The ground's picture, read by name from `assets/`, and the metres each repeat of it covers.
pub const GROUND_PICTURE: &str = "ground.jpg";
pub const GROUND_TILE: f32 = 1.5;
```

The scene's own floor goes: in `src/scene.rs`, find:

```rust
    out.extend(boulder_vertices());
    out.extend(floor_vertices());
    out
```

and leave it out:

```rust
    out.extend(boulder_vertices());
    out
```

In `shaders/scene.wesl`, find the backdrop's output:

```wgsl
struct BackdropOut {
```

and put the ground's shaders before it: the picture is group 1, beside the frame's group 0, and
the ground is lit as everything else, facing up:

```wgsl
/// The ground's picture (`src/lib.rs`): group 1 beside the frame's.
@group(1) @binding(0) var ground_picture: texture_2d<f32>;
@group(1) @binding(1) var ground_sampler: sampler;

struct GroundOut {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) uv: vec2f,
}

/// The ground: a plane facing up, its picture repeated along it as the mesh's uvs say.
@vertex
fn ground_vs(vertex: MeshIn) -> GroundOut {
    var out: GroundOut;
    out.clip = frame.view_proj * vec4f(vertex.position, 1.0);
    out.world = vertex.position;
    out.uv = vertex.uv;
    return out;
}

@fragment
fn ground_fs(input: GroundOut) -> @location(0) vec4f {
    let gravel = textureSample(ground_picture, ground_sampler, input.uv).rgb;
    let lit = lit_surface(input.world, vec3f(0.0, 1.0, 0.0), gravel, 0.9, input.clip.xy);
    return vec4f(lit, 0.0);
}

struct BackdropOut {
```

In `src/lib.rs`, find:

```rust
use saya_gfx::sky_light::SkyLight;
use saya_gfx::target::{DEPTH_FORMAT, SceneTargets};
```

and take saya-gfx's plane and textures:

```rust
use saya_gfx::shapes::plane;
use saya_gfx::sky_light::SkyLight;
use saya_gfx::target::{DEPTH_FORMAT, SceneTargets};
use saya_gfx::texture::{Sampling, Texture, TextureUse, sampler};
```

A picture that can't be read stops the start, saying which. The renderer's error is named after
your project (`ExampleError` in the template, `YardError` in a project named `yard`). Find:

```rust
    /// A frame couldn't be read back.
    Capture(CaptureError),
}
```

and add it:

```rust
    /// A frame couldn't be read back.
    Capture(CaptureError),
    /// The ground's picture couldn't be read or decoded: its name, and why.
    Picture(String),
}
```

and find how errors are written:

```rust
            Self::Capture(error) => error.fmt(f),
```

and write it:

```rust
            Self::Capture(error) => error.fmt(f),
            Self::Picture(why) => write!(f, "a picture: {why}"),
```

Find the boulders' last field:

```rust
    boulders_shadow: wgpu::RenderPipeline,
```

and keep the ground after it:

```rust
    boulders_shadow: wgpu::RenderPipeline,
    /// The ground: a plane over the floor, its picture's group, and its pipeline.
    ground: MeshBuffers,
    ground_group: wgpu::BindGroup,
    ground_pipeline: wgpu::RenderPipeline,
```

Find where the boulders' pipelines are made:

```rust
        let (boulders_pipeline, boulders_shadow) =
            boulders_pipelines(&device, &frame_layout, &shadow_layout);
```

and read the picture after them (your project's error in place of `ExampleError`).
`saya_run::files::read` reads it beside the window's binary, or the crate's folder under cargo,
fetches it beside the page, or from the iOS app's bundle:

```rust
        let (boulders_pipeline, boulders_shadow) =
            boulders_pipelines(&device, &frame_layout, &shadow_layout);
        let name = look::GROUND_PICTURE;
        let bytes = saya_run::files::read(name)
            .await
            .map_err(|e| ExampleError::Picture(e.to_string()))?;
        let pixels = saya_assets::images::decode(&bytes)
            .map_err(|e| ExampleError::Picture(format!("{name}: {e}")))?;
        let picture = Texture::from_pixels(
            &device,
            &queue,
            name,
            (pixels.width, pixels.height),
            &pixels.rgba,
            TextureUse::Color,
            true,
        )
        .map_err(|e| ExampleError::Picture(format!("{name}: {e}")))?;
        let (ground_layout, ground_group) = ground_group(&device, &picture);
        let side = 2.0 * scene::FLOOR_HALF;
        let tiles = side / look::GROUND_TILE;
        let ground_mesh =
            plane(f64::from(side), f64::from(side), 1, 1).with_uv_scale([tiles, tiles]);
        let ground = MeshBuffers::new(&device, "ground", &ground_mesh);
        let ground_pipeline = ground_pipeline(&device, &frame_layout, &ground_layout);
```

Hand it to the renderer; find:

```rust
            boulders_shadow,
```

and add:

```rust
            boulders_shadow,
            ground,
            ground_group,
            ground_pipeline,
```

Draw it in the scene pass, after the boulders; find:

```rust
            // The hundred boulders, in one call.
            pass.set_pipeline(&self.boulders_pipeline);
            self.boulders.draw(&mut pass, &self.boulder);
```

and add:

```rust
            // The hundred boulders, in one call.
            pass.set_pipeline(&self.boulders_pipeline);
            self.boulders.draw(&mut pass, &self.boulder);
            // The ground under them all, its picture as group 1.
            pass.set_pipeline(&self.ground_pipeline);
            pass.set_bind_group(1, &self.ground_group, &[]);
            self.ground.draw(&mut pass, 0..1);
```

Last, find once more:

```rust
/// The vector with a fourth component of 0.
```

and put the ground's group and pipeline before it:

```rust
/// The ground's picture bound as group 1: the texture, sampled linearly and repeated, its mips
/// filtered at a slant.
fn ground_group(
    device: &wgpu::Device,
    picture: &Texture,
) -> (wgpu::BindGroupLayout, wgpu::BindGroup) {
    let layout = LayoutBuilder::new("ground")
        .float_texture(0, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2)
        .sampler(1, wgpu::ShaderStages::FRAGMENT, wgpu::SamplerBindingType::Filtering)
        .build(device);
    let sampler = sampler(device, "ground", Sampling::LINEAR_REPEAT.anisotropic(8));
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ground"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(picture.view()),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });
    (layout, group)
}

/// The ground's pipeline: the plane's vertices, the frame's group and the picture's.
fn ground_pipeline(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    ground_layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let module = shader(device, "ground", shaders::SCENE);
    PipelineBuilder::new("ground", &module)
        .groups(&[frame_layout, ground_layout])
        .vertex("ground_vs", &[MeshVertex::layout()])
        .fragment("ground_fs", &[HDR_FORMAT.into()])
        .cull(wgpu::Face::Back)
        .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
        .build(device)
}

/// The vector with a fourth component of 0.
```

## 5. See it, and keep its checks

```bash
pnpm window
```

Walk with W, A, S and D among a hundred boulders on gravel. The project's checks still hold: the
box's face toward the camera's first place is orange, the floor before it lit, the sky blue.

```bash
cargo test
```

draws it on your GPU (or lavapipe) and checks those, its shaders (each through naga and Metal,
and the inter-stage values they pass, which the ground's two keep within the project's three),
and its C interface.

```bash
pnpm dev
```

serves the page at http://localhost:5180/, the picture fetched from `assets/` beside it. The
project's still is its page drawn offscreen on a software GPU; record it now the look is yours,
and look at it:

```bash
pnpm stills:update
```

From then on

```bash
pnpm stills
```

holds the page to it. The walk takes each part further (`saya-walk`): the walker's own camera
and a pad, models read whole from a pack, cascaded shadows and fog over a hundred metres, MSAA,
a readout over the frame, and rigged figures.
