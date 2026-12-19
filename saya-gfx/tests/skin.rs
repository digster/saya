//! Rigged meshes skinned on a GPU (the additions plan, checkpoint 10): Khronos's three rigged
//! samples (saya-assets' fixtures, read whole with saya-assets' `scenes`), posed part way through
//! their clips by saya-assets' `rigs` and drawn by saya-wgsl's `skin` with saya-gfx's joint
//! buffer: each one's drawing covers what the same pose skinned on the CPU covers, to a pixel. And
//! a hundred figures, each at its own time of its clip, drawn in one call. Runs where the machine
//! has an adapter (a Mac, or Linux's lavapipe on Vulkan); elsewhere it says so and passes.

use std::path::Path;

use glam::{Mat4, Vec3};
use saya_assets::rigs::Pose;
use saya_assets::scenes::{self, Matrix, Scene, transform_point};
use saya_gfx::capture::{Image, Readback};
use saya_gfx::gpu::{Gpu, GpuRequest};
use saya_gfx::instances::InstanceBatch;
use saya_gfx::mesh::{Mesh, MeshBuffers, MeshVertex};
use saya_gfx::pipeline::{LayoutBuilder, PipelineBuilder, shader};
use saya_gfx::skin::{JointBuffer, SkinBuffer, SkinnedInstance};
use saya_gfx::target::DEPTH_FORMAT;
use wgpu::util::DeviceExt;

const SAMPLES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../saya-assets/tests/fixtures/khronos"
);
const SIZE: u32 = 160;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

fn gpu() -> Option<Gpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    match pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default())) {
        Ok(gpu) => Some(gpu),
        Err(error) => {
            eprintln!("no GPU here ({error}): nothing is skinned");
            None
        }
    }
}

/// The sample at `name`, read whole.
fn read(name: &str) -> Scene {
    let mut future = std::pin::pin!(scenes::load(name, |file| {
        let bytes = std::fs::read(Path::new(SAMPLES).join(&file)).map_err(|e| e.to_string());
        async move { bytes }
    }));
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(scene) = future.as_mut().poll(&mut context) {
            return scene.unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
}

/// A sample's skinned primitive on the GPU: its mesh, its skin, and its skin's joint count.
struct Rigged {
    scene: Scene,
    mesh: MeshBuffers,
    skin: SkinBuffer,
    skin_index: usize,
    primitive: (usize, usize),
}

fn rigged(device: &wgpu::Device, name: &str) -> Rigged {
    let scene = read(name);
    let node = scene.nodes.iter().find(|n| n.skin.is_some()).unwrap();
    let mesh_index = node.mesh.unwrap();
    let primitive = &scene.meshes[mesh_index].primitives[0];
    let vertices = primitive
        .positions
        .iter()
        .zip(&primitive.normals)
        .map(|(&p, &n)| MeshVertex::new(p, n, [0.0; 2]))
        .collect();
    let mesh = Mesh::new(vertices, primitive.indices.clone()).expect("a whole mesh");
    Rigged {
        mesh: MeshBuffers::new(device, name, &mesh),
        skin: SkinBuffer::from_parts(device, name, &primitive.joints, &primitive.weights),
        skin_index: node.skin.unwrap(),
        primitive: (mesh_index, 0),
        scene,
    }
}

impl Rigged {
    fn joints(&self, time: f32) -> Vec<Matrix> {
        let pose = self.scene.clips[0].pose(&self.scene, time);
        self.scene.skins[self.skin_index].joint_matrices(&pose.world(&self.scene))
    }

    /// Where each vertex goes at `time`, skinned on the CPU, then placed by `place`.
    fn skinned(&self, time: f32, place: Mat4) -> Vec<Vec3> {
        let joints = self.joints(time);
        let primitive = &self.scene.meshes[self.primitive.0].primitives[self.primitive.1];
        primitive
            .positions
            .iter()
            .zip(primitive.joints.iter().zip(&primitive.weights))
            .map(|(&p, (j, w))| {
                let mut at = Vec3::ZERO;
                for k in 0..4 {
                    at += w[k] * Vec3::from(transform_point(&joints[j[k] as usize], p));
                }
                place.transform_point3(at)
            })
            .collect()
    }
}

/// `copies` of `rigged`, each with its joints' matrices (`joints`, end to end), drawn through
/// `view_proj` onto black, read back; and the draws it took.
fn drawn(
    gpu: &Gpu,
    rigged: &Rigged,
    copies: &[SkinnedInstance],
    joints: &[Matrix],
    view_proj: Mat4,
) -> (Image, u32) {
    let (device, queue) = (&gpu.device, &gpu.queue);
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/shaders"));
    let source = saya_wgsl::join::join(root, "skinned", &[]).expect("the test's shader joins");
    let module = shader(device, "skinned", &source);
    let layout = LayoutBuilder::new("skinned")
        .uniform::<[[f32; 4]; 4]>(0, wgpu::ShaderStages::VERTEX)
        .entry(JointBuffer::layout_entry(1))
        .build(device);
    let pipeline = PipelineBuilder::new("skinned", &module)
        .groups(&[&layout])
        .vertex(
            "vs",
            &[
                MeshVertex::layout(),
                SkinnedInstance::layout(),
                saya_gfx::skin::SkinVertex::layout(),
            ],
        )
        .fragment("fs", &[FORMAT.into()])
        .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
        .build(device);
    let mut buffer = JointBuffer::new(device, "joints", 1);
    buffer.write(device, queue, joints);
    let mut batch = InstanceBatch::new(device, "figures", copies.len());
    batch.write(device, queue, copies);
    let view = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("view"),
        contents: bytemuck::bytes_of(&view_proj.to_cols_array_2d()),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("skinned"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: view.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: buffer.buffer().as_entire_binding(),
            },
        ],
    });
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("skinned"),
        size: wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let depth = saya_gfx::target::depth_view(device, SIZE, SIZE);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let draws;
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("skinned"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        rigged.skin.bind(&mut pass);
        draws = batch.draw(&mut pass, &rigged.mesh).0;
    }
    let readback = Readback::record(device, &mut encoder, &texture).expect("RGBA");
    queue.submit([encoder.finish()]);
    let read = readback.read();
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    (
        pollster::block_on(read).expect("the frame reads back"),
        draws,
    )
}

/// An orthographic camera looking along −Z at `points`, fitted round them with a margin.
fn framing(points: &[Vec3]) -> Mat4 {
    let (min, max) = points.iter().fold(
        (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    let centre = (min + max) / 2.0;
    let half = ((max - min).truncate().max_element() / 2.0) * 1.15;
    let depth = (max.z - min.z).max(1.0);
    glam::camera::rh::proj::directx::orthographic(-half, half, -half, half, 0.1, depth * 3.0)
        * glam::camera::rh::view::look_to_mat4(
            centre + Vec3::Z * (depth * 1.5),
            Vec3::NEG_Z,
            Vec3::Y,
        )
}

/// The pixels' box (left, top, right, bottom) of what isn't black.
fn drawn_box(image: &Image) -> Option<[u32; 4]> {
    let mut found: Option<[u32; 4]> = None;
    for y in 0..image.height {
        for x in 0..image.width {
            if image.pixel(x, y)[..3].iter().any(|&c| c > 0) {
                let b = found.get_or_insert([x, y, x, y]);
                *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            }
        }
    }
    found
}

#[test]
fn khronos_s_rigged_samples_skin_on_the_gpu_as_on_the_cpu() {
    let Some(gpu) = gpu() else {
        return;
    };
    for name in [
        "SimpleSkin/glTF-Embedded/SimpleSkin.gltf",
        "RiggedSimple/glTF-Binary/RiggedSimple.glb",
        "RiggedFigure/glTF-Binary/RiggedFigure.glb",
    ] {
        let rigged = rigged(&gpu.device, name);
        // Part way through its clip, where the joints have moved.
        let time = rigged.scene.clips[0].duration * 0.4;
        let joints = rigged.joints(time);
        let count = joints.len() as u32;
        let cpu = rigged.skinned(time, Mat4::IDENTITY);
        let view_proj = framing(&cpu);
        let copy = SkinnedInstance::new(Mat4::IDENTITY, [1.0, 0.8, 0.4, 1.0], 0, count);
        let (image, draws) = drawn(&gpu, &rigged, &[copy], &joints, view_proj);
        assert_eq!(draws, 1);
        // The CPU's skinned vertices, on the drawing: their box is the drawing's, to a pixel.
        let pixel = |p: Vec3| {
            let clip = view_proj.project_point3(p);
            (
                (clip.x * 0.5 + 0.5) * SIZE as f32,
                (0.5 - clip.y * 0.5) * SIZE as f32,
            )
        };
        let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for p in &cpu {
            let (x, y) = pixel(*p);
            lo = (lo.0.min(x), lo.1.min(y));
            hi = (hi.0.max(x), hi.1.max(y));
        }
        let [left, top, right, bottom] = drawn_box(&image).unwrap_or_else(|| panic!("{name}"));
        for (drawn, cpu) in [
            (left as f32, lo.0),
            (top as f32, lo.1),
            (right as f32 + 1.0, hi.0),
            (bottom as f32 + 1.0, hi.1),
        ] {
            assert!(
                (drawn - cpu).abs() <= 1.5,
                "{name}: drawn edge {drawn}, skinned on the CPU {cpu}"
            );
        }
        // And it moved: at rest the joints put it elsewhere.
        let rest = rigged.scene.skins[rigged.skin_index]
            .joint_matrices(&Pose::rest(&rigged.scene).world(&rigged.scene));
        let (still, _) = drawn(&gpu, &rigged, &[copy], &rest, view_proj);
        assert_ne!(image.rgba, still.rgba, "{name}: the pose moves it");
    }
}

#[test]
fn a_hundred_figures_draw_in_one_call_each_at_its_own_time() {
    let Some(gpu) = gpu() else {
        return;
    };
    let rigged = rigged(&gpu.device, "RiggedFigure/glTF-Binary/RiggedFigure.glb");
    let duration = rigged.scene.clips[0].duration;
    // A ten by ten grid, a cell each, a unit apart in x and y.
    let probe = rigged.skinned(0.0, Mat4::IDENTITY);
    let (min, max) = probe.iter().fold(
        (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    let cell = (max - min).truncate().max_element() * 1.3;
    let centre = (min + max) / 2.0;
    let mut copies = Vec::new();
    let mut joints = Vec::new();
    for i in 0..100 {
        let (column, row) = ((i % 10) as f32, (i / 10) as f32);
        let place = Mat4::from_translation(Vec3::new(column * cell, -row * cell, 0.0) - centre);
        let first = joints.len() as u32;
        let own = rigged.joints(duration * i as f32 / 100.0);
        // Every other figure carries an own number of 1, which the test's shader halves it by.
        copies.push(
            SkinnedInstance::new(place, [0.9, 0.9, 0.9, 1.0], first, own.len() as u32)
                .with_own([(i % 2) as u32, 0]),
        );
        joints.extend(own);
    }
    assert_eq!(joints.len(), 100 * 19);
    let half = cell * 5.0;
    let view_proj = glam::camera::rh::proj::directx::orthographic(
        -cell / 2.0,
        2.0 * half - cell / 2.0,
        -2.0 * half + cell / 2.0,
        cell / 2.0,
        0.1,
        1000.0,
    ) * glam::camera::rh::view::look_to_mat4(Vec3::Z * 100.0, Vec3::NEG_Z, Vec3::Y);
    let (image, draws) = drawn(&gpu, &rigged, &copies, &joints, view_proj);
    assert_eq!(draws, 1, "a hundred figures, one call");
    // Every cell of the grid holds its figure; those whose own number is 1 drawn half as bright
    // (the number reached the shader, at location 9's third place).
    let side = SIZE / 10;
    for row in 0..10 {
        for column in 0..10 {
            let reds: Vec<u8> = (0..side)
                .flat_map(|y| (0..side).map(move |x| (column * side + x, row * side + y)))
                .map(|(x, y)| image.pixel(x, y)[0])
                .filter(|&red| red > 0)
                .collect();
            assert!(!reds.is_empty(), "the figure in cell ({column}, {row})");
            let brightest = *reds.iter().max().expect("lit");
            if column % 2 == 1 {
                assert!(
                    (100..=130).contains(&brightest),
                    "cell ({column}, {row}), its own number 1: {brightest}, half a full figure's"
                );
            } else {
                assert!(brightest > 200, "cell ({column}, {row}): {brightest}");
            }
        }
    }
}
