//! A scene drawn multisampled (the additions plan, checkpoint 8): a white triangle with slanted
//! edges on black, drawn into saya-gfx's `SceneTargets` at one sample a pixel and at four. At one,
//! every pixel is the triangle's or the ground's; at four, the pixels its edges cross blend the
//! two, as the pass's resolve averages their samples. The depth, resolved by `DepthResolve`, is
//! each pixel's first sample: the triangle's depth or the cleared far plane, never a mixture, so a
//! pass that reads it afterwards (occlusion, depth of field) reads a depth something was drawn at.
//! Runs where the machine has an adapter (a Mac, or Linux's lavapipe on Vulkan); elsewhere it says
//! so and passes.

use saya_gfx::capture::{Image, Readback, read_buffer};
use saya_gfx::gpu::{Gpu, GpuRequest};
use saya_gfx::pipeline::{PipelineBuilder, shader};
use saya_gfx::target::{DEPTH_FORMAT, DepthResolve, MULTISAMPLES, SceneTargets};

/// The drawing's side, in pixels: a row of depth is 256 bytes, as a copy to a buffer asks.
const SIZE: u32 = 64;
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// The triangle's depth, and the cleared far plane's.
const NEAR: f32 = 0.25;
const FAR: f32 = 1.0;

/// A slanted white triangle at depth `NEAR`, its corners from the vertex index.
const TRIANGLE: &str = "
@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    var corners = array<vec2f, 3>(vec2f(-0.8, -0.7), vec2f(0.7, -0.4), vec2f(-0.3, 0.8));
    return vec4f(corners[index], 0.25, 1.0);
}

@fragment
fn fs() -> @location(0) vec4f {
    return vec4f(1.0);
}
";

fn gpu() -> Option<Gpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    match pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default())) {
        Ok(gpu) => Some(gpu),
        Err(error) => {
            eprintln!("no GPU here ({error}): nothing is multisampled");
            None
        }
    }
}

/// The triangle drawn into `targets`: their light, and their depth, one float a pixel.
fn drawn(gpu: &Gpu, targets: &SceneTargets) -> (Image, Vec<f32>) {
    let (device, queue) = (&gpu.device, &gpu.queue);
    let module = shader(device, "triangle", TRIANGLE);
    let pipeline = PipelineBuilder::new("triangle", &module)
        .fragment("fs", &[COLOR.into()])
        .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
        .samples(targets.samples())
        .build(device);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("triangle"),
            color_attachments: &[Some(
                targets.color_attachment(wgpu::LoadOp::Clear(wgpu::Color::BLACK)),
            )],
            depth_stencil_attachment: Some(targets.depth_attachment(wgpu::LoadOp::Clear(FAR))),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipeline);
        pass.draw(0..3, 0..1);
    }
    targets.resolve_depth(&mut encoder);
    let light = Readback::record(device, &mut encoder, targets.color_texture()).expect("RGBA");
    // The depth, copied into a buffer a row of 256 bytes at a time, then read back.
    let size = u64::from(SIZE * SIZE * 4);
    let copied = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("depth"),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: targets.depth_texture(),
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::DepthOnly,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &copied,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SIZE * 4),
                rows_per_image: Some(SIZE),
            },
        },
        wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
    );
    let depth = read_buffer(device, &mut encoder, &copied, size);
    queue.submit([encoder.finish()]);
    // The light's map is asked for as its read starts, the depth's on the future's first poll:
    // each is waited for with the GPU polled after it's asked.
    let light = light.read();
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let image = pollster::block_on(light).expect("the light reads back");
    let bytes = {
        let mut pending = std::pin::pin!(depth);
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        loop {
            if let std::task::Poll::Ready(result) = pending.as_mut().poll(&mut context) {
                break result.expect("the depth reads back");
            }
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
        }
    };
    (image, bytemuck::cast_slice(&bytes).to_vec())
}

/// The pixels neither the triangle's nor the ground's: an edge's, blended.
fn blended(image: &Image) -> usize {
    image
        .rgba
        .chunks_exact(4)
        .filter(|p| p[0] > 8 && p[0] < 247)
        .count()
}

#[test]
fn a_multisampled_scene_blends_its_edges_and_resolves_its_depth_to_a_drawn_one() {
    let Some(gpu) = gpu() else {
        return;
    };
    let device = &gpu.device;
    let resolve = DepthResolve::new(device);
    let single = SceneTargets::new(device, (SIZE, SIZE), COLOR, None);
    let multi = SceneTargets::multisampled(device, (SIZE, SIZE), COLOR, None, &resolve);
    assert_eq!(single.samples(), 1);
    assert_eq!(multi.samples(), MULTISAMPLES);

    let (aliased, aliased_depth) = drawn(&gpu, &single);
    let (smooth, smooth_depth) = drawn(&gpu, &multi);
    // At one sample a pixel, none blend; at four, the edges' pixels do: about one a row for each
    // of the triangle's three edges where it crosses the drawing.
    assert_eq!(blended(&aliased), 0, "nothing blends at one sample a pixel");
    let edges = blended(&smooth);
    assert!(
        edges > SIZE as usize,
        "{edges} pixels blended at four samples"
    );
    // Inside and outside, the same pixels either way.
    let lit = |image: &Image| image.rgba.chunks_exact(4).filter(|p| p[0] >= 247).count();
    let (a, b) = (lit(&aliased) as f32, lit(&smooth) as f32);
    assert!(
        (a - b).abs() / a < 0.1,
        "{a} lit at one sample, {b} at four"
    );

    // The depth: the triangle's or the far plane's, never between, and where it's drawn.
    for depth in [&aliased_depth, &smooth_depth] {
        assert!(
            depth.iter().all(|&d| d == NEAR || d == FAR),
            "every resolved depth is one drawn"
        );
    }
    let middle = (SIZE / 2 * SIZE + SIZE / 3) as usize;
    assert_eq!(smooth_depth[middle], NEAR, "the triangle's middle");
    assert_eq!(smooth_depth[0], FAR, "a corner the triangle misses");
    let near = |depth: &[f32]| depth.iter().filter(|&&d| d == NEAR).count() as f32;
    let (a, b) = (near(&aliased_depth), near(&smooth_depth));
    assert!(
        (a - b).abs() / a < 0.1,
        "{a} near at one sample, {b} at four"
    );
}
