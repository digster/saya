//! The GPU timer on a real device (wgpu renderer plan, checkpoint 10): two passes stamped,
//! resolved, read back and turned into a span. Runs where the machine has an adapter with
//! timestamp queries (a Mac, or Linux's llvmpipe on Vulkan); elsewhere it says so and passes.

use saya_gfx::timer::GpuTimer;

/// A device with timestamp queries, if this machine has one.
fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .ok()?;
    if !adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
        return None;
    }
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("timer test"),
        required_features: wgpu::Features::TIMESTAMP_QUERY,
        ..wgpu::DeviceDescriptor::default()
    }))
    .ok()
}

#[test]
fn times_a_frames_passes_on_the_gpu() {
    let Some((device, queue)) = device() else {
        eprintln!("no adapter with timestamp queries here: the timer isn't tested");
        return;
    };
    let timer = GpuTimer::new(&device, &queue).expect("the device has timestamps");
    assert!(timer.latest_ms().is_nan(), "nothing read yet");
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("target"),
        size: wgpu::Extent3d {
            width: 64,
            height: 64,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    for _frame in 0..2 {
        timer.begin_frame();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        for label in ["scene", "post", "post"] {
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: timer.pass(label),
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }
        timer.resolve(&mut encoder);
        queue.submit([encoder.finish()]);
        timer.read();
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the GPU finishes");
    }
    let ms = timer.latest_ms();
    assert!(ms.is_finite() && ms >= 0.0, "a span: {ms}");
    let stages: Vec<&str> = timer.stages_ms().iter().map(|(label, _)| *label).collect();
    assert_eq!(stages, ["scene", "post"], "the two post passes add up");
}
