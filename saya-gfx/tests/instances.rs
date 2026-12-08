//! Copies of a mesh drawn where their transforms put them (the additions plan, checkpoint 4): a
//! box seen from straight above, each copy coloured by the world normal saya-wgsl's `transforms`
//! gives it, so the pixels say where it landed and which way its surfaces face. A mirrored copy
//! (drawn after the upright by a pipeline with a clockwise front) still shows its top, and an
//! unevenly scaled, turned one has normals square to its surfaces, which turning them by the
//! transform itself would not give. A thousand copies draw in one call, the batch growing to hold
//! them. Runs where the machine has an adapter (a Mac, or Linux's lavapipe on Vulkan); elsewhere
//! it says so and passes.

use std::path::Path;

use glam::{Mat3, Mat4, Vec3};
use saya_gfx::capture::{Image, Readback};
use saya_gfx::gpu::{Gpu, GpuRequest};
use saya_gfx::instances::{Instance, InstanceBatch, upright_first};
use saya_gfx::mesh::{MeshBuffers, MeshVertex};
use saya_gfx::pipeline::{LayoutBuilder, PipelineBuilder, shader};
use saya_gfx::shapes::cuboid;
use wgpu::util::DeviceExt;

/// The drawing's side, in pixels.
const SIZE: u32 = 128;
/// The world it spans from above: x and z from −8 to 8, eight pixels a unit.
const HALF: f32 = 8.0;
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

fn gpu() -> Option<Gpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let request = GpuRequest {
        label: "instances test",
        ..GpuRequest::default()
    };
    match pollster::block_on(Gpu::request(&instance, None, &request)) {
        Ok(gpu) => Some(gpu),
        Err(error) => {
            eprintln!("no GPU here ({error}): instances aren't drawn");
            None
        }
    }
}

/// From straight above, x to the right and −z up the drawing.
fn view_proj() -> Mat4 {
    let view =
        glam::camera::rh::view::look_to_mat4(Vec3::new(0.0, 20.0, 0.0), Vec3::NEG_Y, Vec3::NEG_Z);
    glam::camera::rh::proj::directx::orthographic(-HALF, HALF, -HALF, HALF, 0.1, 40.0) * view
}

/// The pixel world point (x, z) on the floor lands in.
fn pixel_at(x: f32, z: f32) -> (u32, u32) {
    let to_pixel = |t: f32| ((t + HALF) / (2.0 * HALF) * SIZE as f32).floor() as u32;
    (to_pixel(x), to_pixel(z))
}

/// What a drawing of copies gave: its draw calls and triangles, the batch's capacity after, and
/// the pixels.
struct Drawn {
    draws: u32,
    triangles: u64,
    capacity: usize,
    image: Image,
}

/// Draws a unit box at each of `instances` (the upright first, then the mirrored), from a batch
/// that starts with room for `capacity`.
fn draw(gpu: &Gpu, instances: &[Instance], capacity: usize) -> Drawn {
    let (device, queue) = (&gpu.device, &gpu.queue);
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/shaders"));
    let source = saya_wgsl::join::join(root, "instances", &[]).expect("the test's shader joins");
    let module = shader(device, "instances", &source);
    let layout = LayoutBuilder::new("view")
        .uniform::<[[f32; 4]; 4]>(0, wgpu::ShaderStages::VERTEX)
        .build(device);
    let target = wgpu::ColorTargetState {
        format: COLOR,
        blend: None,
        write_mask: wgpu::ColorWrites::ALL,
    };
    let builder = PipelineBuilder::new("upright", &module)
        .groups(&[&layout])
        .vertex("vs", &[MeshVertex::layout(), Instance::layout()])
        .fragment("fs", std::slice::from_ref(&target))
        .cull(wgpu::Face::Back)
        .depth(DEPTH, true, wgpu::CompareFunction::Less);
    let upright_pipeline = builder.build(device);
    let mirrored_pipeline = builder.front_face(wgpu::FrontFace::Cw).build(device);

    let mesh = MeshBuffers::new(device, "box", &cuboid(1.0, 1.0, 1.0));
    let mut copies = instances.to_vec();
    let upright = upright_first(&mut copies) as u32;
    let mut batch = InstanceBatch::new(device, "copies", capacity);
    batch.write(device, queue, &copies);

    let view = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("view"),
        contents: bytemuck::cast_slice(&view_proj().to_cols_array()),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("view"),
        layout: &layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: view.as_entire_binding(),
        }],
    });
    let texture = |format, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("instances test"),
            size: wgpu::Extent3d {
                width: SIZE,
                height: SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    let color = texture(
        COLOR,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth = texture(DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT);
    let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
    let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let (mut draws, mut triangles) = (0, 0);
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("instances"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, &group, &[]);
        for (pipeline, range) in [
            (&upright_pipeline, 0..upright),
            (&mirrored_pipeline, upright..batch.count()),
        ] {
            pass.set_pipeline(pipeline);
            let (d, t) = batch.draw_range(&mut pass, &mesh, range);
            draws += d;
            triangles += t;
        }
    }
    let readback = Readback::record(device, &mut encoder, &color).expect("an RGBA texture");
    queue.submit([encoder.finish()]);
    let read = readback.read();
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    Drawn {
        draws,
        triangles,
        capacity: batch.capacity(),
        image: pollster::block_on(read).expect("the frame reads back"),
    }
}

/// The world normal the pixel at world (x, z) was drawn with; none where nothing was.
fn normal_at(image: &Image, x: f32, z: f32) -> Option<Vec3> {
    let (px, py) = pixel_at(x, z);
    let [r, g, b, _] = image.pixel(px, py);
    ([r, g, b] != [0, 0, 0])
        .then(|| Vec3::new(f32::from(r), f32::from(g), f32::from(b)) / 255.0 * 2.0 - Vec3::ONE)
}

/// The normal `normal` (in the box's space) should have in the world's under `model`.
fn expected_normal(model: Mat4, normal: Vec3) -> Vec3 {
    (Mat3::from_mat4(model).inverse().transpose() * normal).normalize()
}

#[test]
fn each_copy_lands_where_its_transform_puts_it_facing_the_right_way() {
    let Some(gpu) = gpu() else {
        return;
    };
    let plain = Mat4::from_translation(Vec3::new(-5.0, 0.0, -5.0));
    let mirrored = Mat4::from_translation(Vec3::new(5.0, 0.0, -5.0))
        * Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let stretched = Mat4::from_translation(Vec3::new(-4.0, 0.0, 4.0))
        * Mat4::from_scale(Vec3::new(3.0, 1.0, 0.5));
    // Turned an eighth about Z, then stretched along X: its faces lean, and its normals lean
    // less than its surfaces' own turn by the transform would make them.
    let turned = Mat4::from_translation(Vec3::new(4.0, 0.0, 4.0))
        * Mat4::from_scale(Vec3::new(2.0, 1.0, 1.0))
        * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_4);
    let instances = [plain, mirrored, stretched, turned].map(|m| Instance::new(m, [1.0; 4]));
    let drawn = draw(&gpu, &instances, 4);
    assert_eq!(
        drawn.draws, 2,
        "the upright in one call, the mirrored in another"
    );
    assert_eq!(drawn.triangles, 4 * 12);
    let image = &drawn.image;
    let close = |seen: Option<Vec3>, expected: Vec3, what: &str| {
        let seen = seen.unwrap_or_else(|| panic!("{what}: nothing drawn"));
        assert!(
            (seen - expected).length() < 0.03,
            "{what}: normal {seen}, expected {expected}"
        );
    };

    // The plain box: its top, facing up, and nothing beyond its half-unit edge.
    close(normal_at(image, -5.0, -5.0), Vec3::Y, "plain");
    assert!(normal_at(image, -4.3, -5.0).is_none());
    // Mirrored, its top still faces up: drawn, and with its normal taken back from the mirror.
    close(normal_at(image, 5.0, -5.0), Vec3::Y, "mirrored");
    // Stretched three wide and half deep, its top facing up.
    close(normal_at(image, -4.0, 4.0), Vec3::Y, "stretched");
    for (x, z, inside) in [
        (-5.3, 4.0, true),
        (-2.7, 4.0, true),
        (-5.7, 4.0, false),
        (-2.3, 4.0, false),
        (-4.0, 4.15, true),
        (-4.0, 4.4, false),
    ] {
        assert_eq!(
            normal_at(image, x, z).is_some(),
            inside,
            "the stretched box at ({x}, {z})"
        );
    }
    // Turned and stretched: its top leans to −x, its +X side to +x, each square to its surface.
    let top = expected_normal(turned, Vec3::Y);
    let side = expected_normal(turned, Vec3::X);
    close(normal_at(image, 3.3, 4.0), top, "the turned box's top");
    close(normal_at(image, 4.7, 4.0), side, "the turned box's side");
    // The transform's own turn would lean them further: the test tells the two apart.
    let naive = (Mat3::from_mat4(turned) * Vec3::Y).normalize();
    assert!((naive - top).length() > 0.3);
}

#[test]
fn a_thousand_copies_draw_in_one_call_the_batch_growing_to_hold_them() {
    let Some(gpu) = gpu() else {
        return;
    };
    // A grid of 40 by 25 small boxes, a quarter unit across, 0.4 apart.
    let centres: Vec<(f32, f32)> = (0..25)
        .flat_map(|row| {
            (0..40).map(move |column| (-7.8 + 0.4 * column as f32, -4.8 + 0.4 * row as f32))
        })
        .collect();
    let instances: Vec<Instance> = centres
        .iter()
        .map(|&(x, z)| {
            Instance::new(
                Mat4::from_translation(Vec3::new(x, 0.0, z)) * Mat4::from_scale(Vec3::splat(0.25)),
                [1.0; 4],
            )
        })
        .collect();
    let drawn = draw(&gpu, &instances, 16);
    assert_eq!(instances.len(), 1000);
    assert_eq!(drawn.draws, 1);
    assert_eq!(drawn.triangles, 1000 * 12);
    assert_eq!(
        drawn.capacity, 1024,
        "grown from 16 to the next power of two"
    );
    for &(x, z) in &centres {
        assert_eq!(
            normal_at(&drawn.image, x, z).map(|n| n.y > 0.95),
            Some(true),
            "({x}, {z})"
        );
    }
    // Between them, the floor stays empty.
    assert!(normal_at(&drawn.image, -7.6, -4.6).is_none());
}
