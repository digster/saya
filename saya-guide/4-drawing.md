# Drawing

saya's parts, in the order a frame uses them, each with where a made project uses it (its
`src/lib.rs` unless another file is named). The public items' doc comments hold the details.

## The device and the screen (`saya_gfx::gpu`, `saya_gfx::screen`)

`Gpu::request(&instance, surface, &GpuRequest { label, limits, optional_features })` finds an
adapter that can draw to the surface (any, with none) and asks it for a device with exactly the
limits given; an optional feature the adapter lacks is left out rather than refused. Ask for the
limits your shaders and buffers need: a device gets WebGPU's defaults unless it asks, whatever the
adapter offers, and some can't be raised at all. `Screen` configures the surface, resizes it, and
gives a frame to draw into or skips one it can't.

## A frame's targets (`saya_gfx::target`)

`SceneTargets` holds the scene's light (HDR, `saya_post::HDR_FORMAT`, `Rgba16Float`), its depth
(`DEPTH_FORMAT`), and, where asked, copies of both for see-through surfaces to read. The light's
alpha is a **glow mask**: what glows writes it, and bloom reads it, so only lights glow (a
threshold on brightness can't tell a lava's orange from sunlit snow). A surface that doesn't glow
writes 0.

### Smooth edges: MSAA

`SceneTargets::multisampled(device, size, format, copies, &resolve)` draws the scene at four
samples a pixel (`MULTISAMPLES`), so an edge's pixels blend what each side covers, every frame
and every capture, with no frame before it as TRAA needs. Make one `DepthResolve::new(device)` at
the start and hand it to each. A pass draws through the targets' attachments, and every pipeline
in it takes their sample count:

```rust
let pipeline = PipelineBuilder::new("scene", &module)
    // …its groups, vertex, fragment and depth, as before…
    .samples(targets.samples())
    .build(&device);

let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
    color_attachments: &[Some(targets.color_attachment(wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)))],
    depth_stencil_attachment: Some(targets.depth_attachment(wgpu::LoadOp::Clear(1.0))),
    ..Default::default()
});
// …draw…
drop(pass);
targets.resolve_depth(&mut encoder); // before the occlusion or depth of field reads the depth
```

The light is resolved as each pass ends; the depth isn't (WebGPU resolves colour only), so
`resolve_depth` writes each pixel's first sample as its depth. Everything that reads the targets
afterwards (`color()`, `depth_texture()`, the copies, saya-post) reads one sample a pixel, as
before. `SceneTargets::new` and the same attachments draw at one sample: a project can choose at
the start. Turn TRAA off with MSAA (`PostSettings::traa`). An edge a shader cuts out with
`discard` (a leaf's) isn't smoothed: a discard covers every sample of its pixel.

## Shadows (`saya_gfx::shadow`)

`ShadowMaps` is an array of depth maps, one layer a light, with its pass; `directional_view_proj`
frames a light's view round the scene's bounding sphere. Shaders read them with saya-wgsl's
`shadows::shadow_lit` through a comparison sampler (`ShadowMaps::sampler`). Draw a shape's back
faces into the map too (no culling in the shadow pass), so a surface turned from the light still
casts. A sun only a little brighter than its sky leaves no shadow worth seeing: keep the sun
several times the sky.

### A larger world: cascades

One map round a whole yard spreads its texels thin: across a hundred metres, a 2048 map's texel is
five centimetres, and the shadow at the walker's feet goes soft and jagged. `shadow::cascades`
cuts the camera's view into up to four rings (`CascadeSettings`: how many, how far shadows reach,
how the cuts are spread, how much each blends into the next, how far above a ring a caster still
casts into it), each its own layer of the maps, the nearest a few metres across and sharp:

```rust
let made = shadow::cascades(
    &CascadeCamera { eye, forward, up, field_of_view_deg, aspect, near },
    toward_sun,
    &look::CASCADES,
    look::SHADOW_MAP_SIZE,
);
for (layer, cascade) in made.iter().enumerate() {
    shadows.set_view(&queue, layer, cascade.view_proj);
    // Draw into `shadows.begin_pass(encoder, layer, None)` what this cascade's box holds:
    // `Frustum::from_view_proj(cascade.view_proj)` culls it.
}
let block = CascadeBlock::new(&made, &look::CASCADES, filter_texels, look::SHADOW_MAP_SIZE);
```

Put the `CascadeBlock` in the frame's block (its WGSL twin is `shadows::Cascades`), and light a
surface with `cascaded_lit(maps, sampler, frame.cascades, 0u, world, normal, distance, angle)`,
where `distance` is how far along the camera's look the point is (`dot(world - eye, forward)`).
The `normal` is for the lookup's bias, pushing the point out off its own surface: under smooth
shading give it the face's own normal (`facets::facet_normal`), and the blended one to the light,
or a surface turning from the sun looks up its own face's depth and shadows itself in bands
(soccer-sim's figures).
Each ring is fitted to a sphere that only the lens decides, so it doesn't change size as the camera
turns, and its centre moves in whole texels of its map, so a shadow's edge doesn't crawl as the
camera moves. Past the last ring, shadows fade out: fog hides where they end. An orthographic
camera (a plan from above) has no rings of distance; the walk gives the cascades a narrow
perspective from its eye instead (`saya-walk/src/lib.rs`, `cascade_camera`).

### Fog, spot lights and facets

saya-wgsl's `fog` thickens with distance and thins with height: `fog_amount(eye, world, density,
falloff, base)` is how much of what's at `world` the air hides, and `fogged(colour, fog_colour,
amount)` mixes toward the fog's colour (the sky's at the horizon, so the world's edge fades into
it). `lights::spot_light` is a point light whose light falls inside a cone, between the cosines
of its outer and inner angles. `facets::facet_normal(world, normal)` gives the face's own normal
from the screen's derivatives, for low-poly models drawn flat without splitting their vertices;
it's turned to the side the interpolated normal points, so it faces the same way on every GPU.
Call it before a `discard`: a derivative needs every pixel of its quad.

## The sky's light (`saya_gfx::sky_light`, `saya_gfx::mips`)

`SkyLight` takes a cube map of the sky, sums its diffuse light into nine numbers (spherical
harmonics) on the GPU and builds its mip chain for reflections; a lit shader reads both through
saya-wgsl's `sky_light`. The example paints its sky into the cube map once at start
(`src/sky.rs`), all six faces in one encoder. `Mips` makes any texture's mip chain.

## Post-processing and the output (`saya_post`)

`Post` runs occlusion (GTAO), bloom, TRAA (temporal anti-aliasing) and depth of field on the
scene's light, each set by `PostSettings` (the example's `look::POST`). TRAA needs the camera's
projection jittered a little every frame (`saya_post::post::jittered`), and works out each pixel's
motion from the depth and the camera, so the scene needs no motion vectors. `Focus` gives depth of
field a distance and an amount. `OutputPass` then tone maps the light with AgX at an exposure onto
the screen's (or a capture's) format, with an optional colour grade, and an optional `Spotlight`
that darkens everything outside a circle round a point on the screen.

## Meshes and copies (`saya_gfx::mesh`, `shapes`, `instances`)

A `Mesh` is triangles by an index into `MeshVertex`es: a place, a normal, a uv and a colour (the
alpha is the shader's to read). The shapes give one each: `rounded_box`, `cuboid`, `plane`,
`sphere`, `cylinder` and `cone` as three.js builds them, and `capsule`. `with_color` paints every
vertex, `transformed` moves a mesh (its normals kept square to its surfaces, its winding mended
where the transform mirrors), `append` joins two, and `position_normals` gives the plain list of
places and normals a simpler pipeline reads. `MeshBuffers::new` puts one on the GPU.

Many copies of a mesh draw in one call: an `Instance` is a transform and a tint, and an
`InstanceBatch` holds them, written when they change and grown when it's asked to hold more (it
takes any plain-data instance type, for a project with more to say per copy). A pipeline reads the
mesh as vertex buffer 0 and the copies as buffer 1, and its shader takes saya-wgsl's
`transforms::Instance` beside its vertex:

```rust
let mesh = MeshBuffers::new(&device, "stone", &sphere(0.5, 24, 16).with_color(GREY));
let mut stones = InstanceBatch::new(&device, "stones", 256);
let mut seen = all_stones.clone();
cull(&mut seen, mesh.sphere(), |centre, radius| frustum.sees_sphere(centre, radius));
let upright = upright_first(&mut seen) as u32;
stones.write(&device, &queue, &seen);
// In the pass: the upright copies, then the mirrored with a pipeline whose front is clockwise.
pass.set_pipeline(&upright_pipeline);
stones.draw_range(&mut pass, &mesh, 0..upright);
pass.set_pipeline(&mirrored_pipeline);
stones.draw_range(&mut pass, &mesh, upright..stones.count());
```

```wesl
import package::wgsl::transforms::{Instance, instance_model, transform_normal};

@vertex fn vs(vertex: VertexIn, instance: Instance) -> VertexOut {
    let model = instance_model(instance);
    out.world = (model * vec4f(vertex.position, 1.0)).xyz;
    out.normal = transform_normal(model, vertex.normal);
```

A mirroring transform (a negative scale) turns its mesh's winding over, so a pipeline culling back
faces would cull its front: `upright_first` puts those copies last, for a second pipeline built
with `.front_face(wgpu::FrontFace::Cw)`. A shadow pass that culls nothing needs one pipeline.
What's see-through draws furthest first (`back_to_front`). The walk's floor is 440 copies of six
meshes, culled each frame (`saya-walk/src/things.rs`).

## Pictures (`saya_assets::images`, `saya_gfx::texture`)

saya-assets' `images` feature decodes a PNG or a JPEG to RGBA pixels in Rust, the same pixels on
every host, so a still means the same everywhere (no browser's or UIKit's decoder, each with its
own colours). `Texture::from_pixels` puts them on the GPU with their mip chain, made on the CPU:
as `TextureUse::Color` (sRGB, its levels averaged in linear light and weighted by alpha, read back
as linear light) or `TextureUse::Data` (a normal map, a mask: numbers averaged as numbers).
`Texture::from_levels` takes levels made elsewhere in any format the device has, laid out in that
format's blocks, so compressed data can be handed in without a changed call. `sampler` makes one
from a `Sampling`: `LINEAR_REPEAT` for ground, `LINEAR_CLAMP` for a sign, `NEAREST_*` for pixel
art, `.anisotropic(8)` for a floor seen edge on.

A mesh's uv is as WebGPU and glTF read a picture: (0, 0) at its top left, v down it. saya's
shapes give theirs that way (three's turned over, since three flips pictures as it uploads them);
`with_uv_scale` repeats a picture across a mesh. The walk's ground and sign
(`saya-walk/src/pictures.rs`) are read by name at its start, drawn on planes lit as the rest.

## Whole glTF files (`saya_assets::scenes`)

saya-assets' `scenes` feature reads a whole GLB or `.gltf` with the gltf crate: its nodes (names,
places, parents, custom `extras` as JSON text), meshes of several primitives (positions, normals,
the first uv and colour sets, the index; normals made flat where a file has none, strips and fans
made triangles), materials (colour and texture, metal and roughness, glow, cut-out or blended,
two-sided, unlit, a texture's uv transform) and textures (pictures decoded as `images` does,
their filters and wraps). `scenes::load` reads the file and what it names beside itself through
a `read` of your own, so the same call works on every host:

```rust
let scene = saya_assets::scenes::load("kenney/town/cart.glb", |name| async move {
    saya_run::files::read(&name).await.map_err(|e| e.reason)
})
.await?;
for (mesh, world) in scene.placed_meshes() { /* each primitive, placed by `world` */ }
```

A file that needs what saya doesn't read is refused saying why: a required extension (Draco or
meshopt compression, Basis textures), points or lines. One that names a file it can't find
names it. The walk's `src/models.rs` turns each primitive into a `Mesh` and its material into a
bound group (`src/materials.rs`), and draws hundreds of copies of each, culled, the blended ones
after everything opaque, furthest first.

## Over the frame: quads, text and lines (`saya_gfx::overlay`, `text`, `lines`)

What's drawn after the output pass is neither tone mapped nor bloomed: a readout, a button, a
health bar, and lines for seeing what the code thinks. `Overlay::new(device, &formats)` builds
its pipelines for every format it draws onto (the screen's and a capture's, as the output pass
takes them). A `Quad` is a rect in **points** from the drawing's top left (as a page lays out CSS
pixels), a piece of an atlas and a colour (linear, straight alpha); the screen's pixels per point
put it on the drawing:

```rust
overlay.set_screen(&queue, size, pixel_ratio);
panel.write(&device, &queue, &[Quad::solid([8.0, 8.0, 120.0, 22.0], [0.0, 0.0, 0.0, 0.6])]);
let mut pass = Overlay::begin_pass(&mut encoder, &target); // the target as it stands
overlay.draw(&mut pass, format, &white, &panel); // `overlay.white(..)`: a one-texel atlas
overlay.draw(&mut pass, format, &glyphs, &letters);
```

A quad can turn: `quad.turned(radians, about)` turns it clockwise about any point, its own
middle (`quad.centre()`) or one off it, for a needle, a sticker at a slant, rays going round. Its
edges aren't smoothed, so turn an image with a clear texel or two round it, and leave glyphs
straight: they're read texel for texel. A quad written out whole takes `..Quad::default()`, which
leaves it standing where its rect puts it.

An atlas is an image (`AtlasKind::Image`, filtered) or glyphs (`AtlasKind::Coverage`, an
`R8Unorm` texture read texel for texel). With saya-gfx's `text` feature, `TextAtlas` makes a
font's glyphs with fontdue as they're first laid out: `text.layout(said, at, size_pt, scale,
color)` gives the quads and the box they fill, each glyph made at `size_pt × scale` pixels and
placed on whole pixels, so text is sharp at 1, 2 or 3 and never stretched; `text.upload(&queue)`
writes new glyphs, once a frame after its last layout. An atlas holds one scale's glyphs: laid out
at another (a window resized within a budget of pixels has a new one every frame of the drag), it
starts over, and a frame whose glyphs don't all fit draws those that do and starts it over after
its upload, so text never goes for good (`clear()` starts it over by hand). The project brings the
font, read by name like any file of its own (`Font::from_bytes`), and can measure words with it
before there's an atlas (`font.width(words, size_pt)`, `font.ascent(size_pt)`). Lines break at `\n`; nothing is
shaped, so scripts that join or reorder their letters don't read right.

Keep what you draw inside the view's safe area: `View::insets` (in points) is how far in from
each edge a phone's notch, rounded corners and home bar leave it clear.

`LineList` gathers lines in the world on the CPU (`line`, `cuboid` for a box placed by a copy's
transform, `sphere` for three great circles); `Lines` writes them with the camera's view (its own,
not TRAA's jittered one) and draws them in the same pass, a pixel wide, over everything. The walk
draws every kept copy's box with them (B).

## Rigged models (`saya_assets::rigs`, `saya_gfx::skin`)

A glTF file read whole brings its skins and clips. A clip's pose at a time gives every node's
place; a skin's joints' matrices in that pose move each vertex bound to them:

```rust
let clip = scene.clip("walk").unwrap();
let world = clip.pose(&scene, time % clip.duration).world(&scene);
matrices.extend(scene.skins[0].joint_matrices(&world)); // this figure's, after the others'
copies.push(SkinnedInstance::new(place, [1.0; 4], first_joint, joint_count));
```

Write every figure's matrices end to end into one `JointBuffer` (a storage buffer, bound with
`JointBuffer::layout_entry`) and their copies into an `InstanceBatch<SkinnedInstance>`; bind the
mesh's `SkinBuffer` (its vertices' joints and weights, vertex buffer 2) and draw the batch: a
hundred figures are one call. In the shader, saya-wgsl's `skin` reads the copy and the vertex, and
`skin_matrix` blends the four joints' matrices the shader reads from its own binding; a shadow
pass does the same with positions alone. A skinned mesh's own node's transform is ignored, as
glTF has it: the copy's transform places the whole figure.

Two poses of one scene blend, every node (`pose.blend(&other, s)`) or some (`blend_some(&other, s,
&nodes)`, with `rigs::below(&scene, node)` naming a limb from its first joint): a kick's leg over a
run's stride, arms carrying something over walking legs. When and how much is the project's. A
copy also carries two numbers of the project's own (`SkinnedInstance::with_own([row, 0])`, read in
the shader as `skinned_own(instance)`): a row of colours for each figure's kit, a material's slot.

## Sprites (`saya_gfx::sprites`, `saya_gfx::blend`)

A `SpriteBatch` is an instance buffer of `Sprite`s (place and size, light, colour: three `vec4`s),
rewritten each frame and drawn as one instanced strip of four corners facing the camera. The shader
and pipeline are the project's (`src/motes.rs`, `shaders/motes.wesl`). The blend presets: `OVER`,
`OVER_CLEARING`, `ADD`, and `ADD_GLOWING`, which adds a light's coverage to the glow mask too.

## Far cards (`saya_gfx::far_cards`)

A model far off costs every triangle for a few pixels. `FarCards::bake` draws each model once, at
start, into 64 views on a hemisphere (an atlas of colour and normal), through the project's own bake
pipeline; a card then shows the view nearest the way it's seen, lit from the normal the bake kept.
The example bakes its boulder (`src/cards.rs`, `shaders/card_bake.wesl`, `shaders/card.wesl`) and
places four far off.

## Models (`saya_assets`)

`glb::read_primitive` reads a binary glTF of one mesh and one primitive (no textures), its
attributes looked up by exact name (`POSITION`, `NORMAL`, `COLOR_0`). `normals::smooth_normals`
rounds a faceted model's normals at load: each corner takes the area-weighted mean of the normals
of the triangles meeting at its point, within a group and across bends under a crease angle. The
example's boulder is written by code (`assets/boulder.py`, a uv script) and embedded with
`include_bytes!`, so every platform has it without loading files (`src/model.rs`).

## The camera (`saya_view`)

A pass takes a `Camera`: where it stands, which way it looks, a perspective or an orthographic
projection (`Projection`), and its clip planes. Its `view_proj(aspect)` is what a frame's block
carries, `ray` and `to_screen` go between the screen and the world, and `frustum` gives what it
sees, to cull by (`Frustum::sees_sphere`, `sees_box`). Whoever steers it gives one, so a renderer
draws through `Camera` alone and a project changes how it's steered without touching its passes:

- `OrbitCamera` orbits a target: drag to turn, wheel and pinch to zoom, with limits
  (`OrbitSettings`); `camera()` gives its `Camera`.
- `FirstPersonCamera` is a person standing somewhere: `turn` by yaw and pitch, `walk` along the
  ground whatever they look at; where they may stand is the project's (`set_position`).
- `FollowCamera` stands behind and above something that moves, easing after it alike at any frame
  rate (`update(target, dt)`), turned round it by the person.
- `Camera::orthographic` looks without perspective: a plan from above, a map.

```rust
let camera = walker.camera(); // or orbit.camera(), follow.camera()
let view_proj = camera.view_proj(width as f32 / height as f32);
if camera.frustum(aspect).sees_sphere(centre, radius) { /* draw it */ }
```

`saya_view` also has rays against a plane, a box, a triangle and a sphere for picking, flights
between poses, and the inspector, which flies to a face, orbits its centre, and flies back.

## Builders (`saya_gfx::pipeline`)

`LayoutBuilder` makes a bind-group layout entry by entry, and `PipelineBuilder` a render pipeline,
saying only what differs from the usual (groups, vertex buffers, targets, culling, topology,
depth):

```rust
let module = shader(&device, "scene", shaders::SCENE);
let pipeline = PipelineBuilder::new("scene", &module)
    .groups(&[&frame_layout])
    .vertex("vs", &[Vertex::layout()])
    .fragment("fs", &[HDR_FORMAT.into()])
    .cull(wgpu::Face::Back)
    .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
    .build(&device);
```

Every pipeline in a pass with a depth attachment must name that depth format, even one that
doesn't test depth (the backdrop: `.depth(DEPTH_FORMAT, false, CompareFunction::Always)`).

`ComputePipelineBuilder` makes a compute pipeline the same way (its groups, and its entry point,
`main` unless told), and `LayoutBuilder::dynamic_uniform::<T>` a uniform read at an offset given
when the group is set, so one buffer holds a `T` for each of several passes, each a multiple of
`min_uniform_buffer_offset_alignment` (256) apart:

```rust
let layout = LayoutBuilder::new("step")
    .dynamic_uniform::<StepBlock>(0, wgpu::ShaderStages::COMPUTE)
    .storage(1, wgpu::ShaderStages::COMPUTE, false)
    .build(&device);
let step = ComputePipelineBuilder::new("step", &module).groups(&[&layout]).build(&device);
// in a compute pass: pass.set_bind_group(0, &group, &[256 * stage]);
```

## Captures, timing and the census (`saya_gfx::capture`, `timer`, `census`, `kept`)

A capture draws a frame into its own texture and reads it back as RGBA (`Readback`), the same on
the web and natively: the stills and `--capture` are made this way. A buffer reads back the same
way: `read_buffer` records the copy, and its `read()`, called after the submit, asks for the
mapping at once, so natively the device can be waited on before the future is. A value the GPU
works out every frame and the CPU wants back without waiting is a `FrameReadback`: `record` a copy
in the frame's encoder, `after_submit`, and read `latest()`, the newest frame's to land (two
copies take turns; a frame finds none free while both still wait). The GPU timer reads each pass's
time where the device has timestamp queries (`timer.pass(label)` for a render pass's descriptor,
`timer.compute_pass(label)` for a compute pass's); the census counts what textures hold, from the
GPU's side. `kept` holds pipelines a part builds once and reuses.

## A frame, in order

As the example draws one: write the frame's block (camera, sun, sky) → the shadow pass → the
backdrop (the sky) → the scene → far cards → sprites → post-processing → the output pass onto the
screen's frame → present. A capture runs the same passes into its own targets, with no jitter and
no history.
