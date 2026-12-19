//! Compute on saya's builders (sandcastle-sim's wishes 1 and 3, docs/wishlists.md): a compute
//! pipeline made by `ComputePipelineBuilder`, a uniform read at a dynamic offset (one buffer, a
//! factor for each pass), each pass stamped by the GPU timer where the device can, and the result
//! read back. Runs where the machine has an adapter (a Mac, or Linux's lavapipe on Vulkan);
//! elsewhere it says so and passes.

use saya_gfx::capture::read_buffer;
use saya_gfx::gpu::{Gpu, GpuRequest};
use saya_gfx::pipeline::{ComputePipelineBuilder, LayoutBuilder, shader};
use saya_gfx::timer::GpuTimer;
use wgpu::util::DeviceExt;

/// Multiplies every number by the factor at the group's dynamic offset.
const SCALE: &str = r"
struct Factor { value: u32 }
@group(0) @binding(0) var<uniform> factor: Factor;
@group(0) @binding(1) var<storage, read_write> numbers: array<u32>;

@compute @workgroup_size(4)
fn scale(@builtin(global_invocation_id) id: vec3u) {
    if (id.x < arrayLength(&numbers)) {
        numbers[id.x] = numbers[id.x] * factor.value;
    }
}
";

/// The uniform's size: one `u32`, padded as WGSL lays it out.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Factor {
    value: u32,
}

fn gpu() -> Option<Gpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let request = GpuRequest {
        optional_features: wgpu::Features::TIMESTAMP_QUERY,
        ..GpuRequest::default()
    };
    match pollster::block_on(Gpu::request(&instance, None, &request)) {
        Ok(gpu) => Some(gpu),
        Err(error) => {
            eprintln!("no GPU here ({error}): compute isn't tested on one");
            None
        }
    }
}

#[test]
fn a_compute_pipeline_reads_a_uniform_at_each_passes_offset_and_is_timed() {
    let Some(gpu) = gpu() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let layout = LayoutBuilder::new("scale")
        .dynamic_uniform::<Factor>(0, wgpu::ShaderStages::COMPUTE)
        .storage(1, wgpu::ShaderStages::COMPUTE, false)
        .build(device);
    let module = shader(device, "scale", SCALE);
    let pipeline = ComputePipelineBuilder::new("scale", &module)
        .groups(&[&layout])
        .entry("scale")
        .build(device);

    // Two factors in one buffer, a stride of the device's offset alignment apart.
    let stride = u64::from(device.limits().min_uniform_buffer_offset_alignment);
    let mut factors = vec![0u8; (stride * 2) as usize];
    factors[..4].copy_from_slice(&2u32.to_le_bytes());
    factors[stride as usize..stride as usize + 4].copy_from_slice(&3u32.to_le_bytes());
    let factors = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("factors"),
        contents: &factors,
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let numbers = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("numbers"),
        contents: bytemuck::cast_slice(&[1u32, 2, 3, 4, 5]),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scale"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &factors,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<Factor>() as u64),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: numbers.as_entire_binding(),
            },
        ],
    });

    let timer = GpuTimer::new(device, queue);
    let timed = timer.is_some();
    for _frame in 0..2 {
        if let Some(timer) = &timer {
            timer.begin_frame();
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        for (label, offset) in [("double", 0), ("triple", stride as u32)] {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(label),
                timestamp_writes: timer.as_ref().and_then(|t| t.compute_pass(label)),
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[offset]);
            pass.dispatch_workgroups(2, 1, 1);
        }
        if let Some(timer) = &timer {
            timer.resolve(&mut encoder);
        }
        let read = read_buffer(device, &mut encoder, &numbers, 20);
        queue.submit([encoder.finish()]);
        if let Some(timer) = &timer {
            timer.read();
        }
        let read = read.read();
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let bytes = pollster::block_on(read).expect("the numbers read back");
        let now: &[u32] = bytemuck::cast_slice(&bytes);
        // Each frame doubles, then triples: six times over.
        let frames = if now[0] == 6 { 1 } else { 2 };
        let want: Vec<u32> = [1u32, 2, 3, 4, 5]
            .iter()
            .map(|n| n * 6u32.pow(frames))
            .collect();
        assert_eq!(now, want, "after frame {frames}");
    }
    if timed {
        let timer = timer.expect("timed");
        let stages: Vec<&str> = timer.stages_ms().iter().map(|(label, _)| *label).collect();
        assert_eq!(stages, ["double", "triple"], "each compute pass stamped");
        assert!(timer.latest_ms() >= 0.0, "a span: {}", timer.latest_ms());
    } else {
        eprintln!("no timestamp queries here: the compute passes weren't timed");
    }
}
