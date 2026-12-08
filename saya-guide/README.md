# The saya guide

**saya** is a graphics library on [wgpu](https://wgpu.rs) for a scene drawn the same in a web page,
a desktop window and an iOS app, from one Rust crate. It grew out of Rubirium's renderer, and draws
with what that renderer needed: shadows from a sun, a sky that lights the scene, post-processing
(occlusion, bloom, temporal anti-aliasing, depth of field, AgX), sprites, far cards, models read from
files, and an orbit camera.

This guide is for writing a project on it. It doesn't ask you to read saya's source: what a project
needs is here, and the rest is in the doc comments of the crates' public items.

| Page                                         | What it covers                                                                 |
| -------------------------------------------- | ------------------------------------------------------------------------------ |
| [Getting started](1-getting-started.md)      | Installing what's needed, making a project, its four commands, its folders     |
| [A frame](2-a-frame.md)                      | The app a project writes once, and the runners that drive it on each platform |
| [Shaders](3-shaders.md)                      | WESL files, the one-call build, saya's shader library, checking shaders        |
| [Drawing](4-drawing.md)                      | The device, targets and MSAA, shadows and cascades, the sky's light, fog, post-processing, meshes and copies, pictures, glTF files and rigs, what's drawn over the frame, sprites, far cards, the camera, the builders |
| [Hosts](5-hosts.md)                          | The desktop window, the page, the iOS app, and what each does differently     |
| [Testing](6-testing.md)                      | The crate's tests, GPU tests, the stills on a software GPU                     |
| [Lessons](7-lessons.md)                      | What wgpu, WebGPU, browsers and iOS taught along the way                       |
| [A second example](8-a-second-example.md)    | From a new project to a scene of your own, step by step                        |
| [A walked yard](9-a-walked-yard.md)          | From a new project to a scene you walk through: keys, a hundred copies, a picture underfoot |

Read 1, then 8, to have a scene of your own running; read 2 to 6 as you change more of it.

## The crates

| Crate         | What it holds                                                                                                 |
| ------------- | ------------------------------------------------------------------------------------------------------------- |
| `saya-gfx`    | The device and the screen, a frame's targets, shadow maps, a sky's light, meshes and shapes, instances, sprites, far cards, the builders, captures |
| `saya-wgsl`   | The shared WGSL library, joining WESL shaders at build time, checking shaders in tests                        |
| `saya-post`   | The output pass (exposure, AgX, a grade, a spotlight) and the post-processing passes before it              |
| `saya-view`   | Cameras (orbit, first person, follow; perspective or orthographic), the frustum, rays, flights; no GPU        |
| `saya-assets` | Reading models (GLB) and smooth normals; no GPU                                                               |
| `saya-run`    | The loop: what an app answers, and a runner for a window, a page and a phone's C interface                   |

And two packages: `@saya/run` (the page runner's script and the WebGPU fill) and `@saya/tools` (the
`saya` command: `new`, `serve`, `build`, `ios`, and the stills' plumbing).

saya lives at [github.com/digster/saya](https://github.com/digster/saya), and a project depends
on it by a release's tag. Moving wgpu is a release of its own: saya's
[docs/upgrading-wgpu.md](../docs/upgrading-wgpu.md) says what a project changes with it.
