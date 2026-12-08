//! A directional light's cascades on a GPU (the additions plan, checkpoint 7): a long wall's shadow
//! on the ground, through three cascades of saya-gfx's `shadow::cascades`, read by saya-wgsl's
//! `shadows::cascaded_lit` at probe points (one pixel each, the filter's turn held still). Along
//! the shadow's middle every probe is dark, beside it every one is lit, through every cut between
//! cascades: no seam. And at the shadow's edge, probes read the same after the camera turns: the
//! cascades move only in whole texels, so the edge doesn't swim. Runs where the machine has an
//! adapter (a Mac, or Linux's lavapipe on Vulkan); elsewhere it says so and passes.

use std::path::Path;

use glam::{Mat4, Vec3};
use saya_gfx::capture::Readback;
use saya_gfx::gpu::{Gpu, GpuRequest};
use saya_gfx::mesh::{MeshBuffers, MeshVertex};
use saya_gfx::pipeline::{LayoutBuilder, PipelineBuilder, shader};
use saya_gfx::shadow::{
    CascadeBlock, CascadeCamera, CascadeSettings, ShadowMaps, cascade_splits, cascades,
};
use saya_gfx::shapes::cuboid;
use saya_gfx::target::DEPTH_FORMAT;
use wgpu::util::DeviceExt;

const MAP: u32 = 1024;
const TOWARD_SUN: Vec3 = Vec3::new(-0.7, 0.4, 0.5);
const SETTINGS: CascadeSettings = CascadeSettings {
    count: 3,
    reach: 60.0,
    split: 0.7,
    blend: 0.15,
    caster_reach: 20.0,
};

fn gpu() -> Option<Gpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    match pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default())) {
        Ok(gpu) => Some(gpu),
        Err(error) => {
            eprintln!("no GPU here ({error}): cascades aren't drawn");
            None
        }
    }
}

/// A camera at the origin's side, 1.6 up, turned `yaw` from looking along −Z.
fn camera(yaw: f32) -> CascadeCamera {
    CascadeCamera {
        eye: Vec3::new(0.0, 1.6, 0.0),
        forward: Vec3::new(-yaw.sin(), -0.05, -yaw.cos()).normalize(),
        up: Vec3::Y,
        field_of_view_deg: 60.0,
        aspect: 1.6,
        near: 0.1,
    }
}

/// The wall: 3 high, along −Z from z = 5 to z = −95, at x = −2.
fn wall() -> saya_gfx::mesh::Mesh {
    cuboid(0.4, 3.0, 100.0).transformed(Mat4::from_translation(Vec3::new(-2.0, 1.5, -45.0)))
}

/// How lit each of `points` is, seen by `camera`: drawn through its cascades on the GPU.
fn lit_at(gpu: &Gpu, camera: &CascadeCamera, points: &[Vec3]) -> Vec<f32> {
    let (device, queue) = (&gpu.device, &gpu.queue);
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/shaders"));
    let join = |module| saya_wgsl::join::join(root, module, &[]).expect("the test's shader joins");
    let made = cascades(camera, TOWARD_SUN, &SETTINGS, MAP);

    // The wall into each cascade's layer.
    let shadow_layout = ShadowMaps::layout(device);
    let maps = ShadowMaps::new(device, &shadow_layout, MAP, SETTINGS.count);
    let shadow_module = shader(device, "cascade shadow", &join("cascade_shadow"));
    let shadow_pipeline = PipelineBuilder::new("cascade shadow", &shadow_module)
        .groups(&[&shadow_layout])
        .vertex("vs", &[MeshVertex::layout()])
        .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
        .build(device);
    let mesh = MeshBuffers::new(device, "wall", &wall());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    for (layer, cascade) in made.iter().enumerate() {
        maps.set_view(queue, layer, cascade.view_proj);
        let mut pass = maps.begin_pass(&mut encoder, layer, None);
        pass.set_pipeline(&shadow_pipeline);
        mesh.draw(&mut pass, 0..1);
    }

    // One pixel a probe: its light through the cascades.
    let mut probes = [[0.0f32; 4]; 128];
    for (probe, point) in probes.iter_mut().zip(points) {
        *probe = [
            point.x,
            point.y,
            point.z,
            (*point - camera.eye).dot(camera.forward),
        ];
    }
    let block = CascadeBlock::new(&made, &SETTINGS, 1.0, MAP);
    let buffer = |label, contents: &[u8]| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents,
            usage: wgpu::BufferUsages::UNIFORM,
        })
    };
    let (block, probes) = (
        buffer("cascades", bytemuck::bytes_of(&block)),
        buffer("probes", bytemuck::cast_slice(&probes)),
    );
    let layout = LayoutBuilder::new("probes")
        .uniform::<CascadeBlock>(0, wgpu::ShaderStages::FRAGMENT)
        .uniform::<[[f32; 4]; 128]>(1, wgpu::ShaderStages::FRAGMENT)
        .depth_array(2, wgpu::ShaderStages::FRAGMENT)
        .comparison_sampler(3, wgpu::ShaderStages::FRAGMENT)
        .build(device);
    let sampler = ShadowMaps::sampler(device);
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("probes"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: block.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: probes.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(maps.array()),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });
    let module = shader(device, "cascade probes", &join("cascades"));
    let pipeline = PipelineBuilder::new("cascade probes", &module)
        .groups(&[&layout])
        .vertex("vs", &[])
        .fragment("fs", &[wgpu::TextureFormat::Rgba8Unorm.into()])
        .build(device);
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("probes"),
        size: wgpu::Extent3d {
            width: points.len() as u32,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("probes"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
    let readback = Readback::record(device, &mut encoder, &target).expect("RGBA");
    queue.submit([encoder.finish()]);
    let read = readback.read();
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let image = pollster::block_on(read).expect("the probes read back");
    (0..points.len() as u32)
        .map(|x| f32::from(image.pixel(x, 0)[0]) / 255.0)
        .collect()
}

/// A point `across` metres from the wall's foot along the shadow's way (away from the light), at
/// `z` along the wall.
fn from_wall(across: f32, z: f32) -> Vec3 {
    let away = Vec3::new(-TOWARD_SUN.x, 0.0, -TOWARD_SUN.z).normalize();
    Vec3::new(-1.8, 0.0, z) + away * across
}

#[test]
fn a_shadow_runs_through_every_cut_between_cascades_with_no_seam() {
    let Some(gpu) = gpu() else {
        return;
    };
    let camera = camera(0.0);
    let splits = cascade_splits(camera.near, &SETTINGS);
    // Along the wall from 2 metres away to where the last cascade starts fading the shadow out
    // (its last share `blend` of its reach): across every cut.
    let fade_from = splits[2] - (splits[2] - splits[1]) * SETTINGS.blend;
    let zs: Vec<f32> = (0..)
        .map(|i| -2.0 - i as f32)
        .take_while(|z| -z < fade_from - 1.0)
        .collect();
    assert!(zs.len() > 40);
    // Half way across the shadow (which reaches about 6 m from the wall's foot), and well beside
    // it on the light's side.
    let middle: Vec<Vec3> = zs.iter().map(|&z| from_wall(3.0, z)).collect();
    let beside: Vec<Vec3> = zs.iter().map(|&z| Vec3::new(-5.0, 0.0, z)).collect();
    let dark = lit_at(&gpu, &camera, &middle);
    let light = lit_at(&gpu, &camera, &beside);
    for (i, (d, l)) in dark.iter().zip(&light).enumerate() {
        let distance = (middle[i] - camera.eye).dot(camera.forward);
        assert!(
            *d < 0.1,
            "in the shadow at {distance:.1} m: lit {d} (cuts at {splits:?})"
        );
        assert!(*l > 0.9, "beside it at {distance:.1} m: lit {l}");
    }
}

#[test]
fn the_shadow_s_edge_stays_put_as_the_camera_turns() {
    let Some(gpu) = gpu() else {
        return;
    };
    // Points across the shadow's far edge, near the camera: in the first cascade, short of its
    // blend into the next, at both turns.
    let edge: Vec<Vec3> = (0..64)
        .map(|i| from_wall(5.6 + i as f32 * 0.02, -0.5 - (i % 8) as f32 * 0.15))
        .collect();
    let (turned_a, turned_b) = (camera(0.1), camera(0.35));
    let blend_from = |c: &CascadeCamera| {
        let first = cascade_splits(c.near, &SETTINGS)[0];
        first - (first - c.near) * SETTINGS.blend
    };
    for (c, name) in [(&turned_a, "one"), (&turned_b, "the other")] {
        for point in &edge {
            let distance = (*point - c.eye).dot(c.forward);
            assert!(
                distance < blend_from(c),
                "{point} at {distance} m at {name} turn"
            );
        }
    }
    let a = lit_at(&gpu, &turned_a, &edge);
    let b = lit_at(&gpu, &turned_b, &edge);
    let shaded = a.iter().filter(|l| **l < 0.95).count();
    assert!(
        shaded > 5 && shaded < 60,
        "the probes cross the edge: {a:?}"
    );
    for (i, (x, y)) in a.iter().zip(&b).enumerate() {
        assert!(
            (x - y).abs() <= 2.0 / 255.0,
            "probe {i}: {x} at one turn, {y} at the other"
        );
    }
}

/// saya-gfx's block and saya-wgsl's `Cascades` are one layout: a shader reads what Rust writes.
#[test]
fn the_cascades_block_has_the_same_layout_in_rust_and_wgsl() {
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/shaders"));
    let source = saya_wgsl::join::join(root, "cascades", &[]).expect("the test's shader joins");
    let checked = saya_wgsl::check::validate("cascades", &source).unwrap_or_else(|e| panic!("{e}"));
    saya_wgsl::assert_same_layout!(
        &checked,
        "Cascades",
        CascadeBlock {
            view_proj,
            far,
            texel,
            params,
        }
    );
}
