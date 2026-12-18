//! Buffers that grow free the one they let go of (sandcastle-sim's wish 7, docs/wishlists.md): a
//! browser keeps a dropped buffer until its garbage collector comes by, so a batch that grows
//! frame after frame would hold every size it had been. The buffer let go of is destroyed, which a
//! write to it then shows: the GPU refuses it. Runs where the machine has an adapter (a Mac, or
//! Linux's lavapipe on Vulkan); elsewhere it says so and passes.

use glam::{Mat4, Vec3};
use saya_gfx::gpu::{Gpu, GpuRequest};
use saya_gfx::instances::{Instance, InstanceBatch};
use saya_gfx::lines::{LineList, Lines};
use saya_gfx::skin::JointBuffer;

fn gpu() -> Option<Gpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    match pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default())) {
        Ok(gpu) => Some(gpu),
        Err(error) => {
            eprintln!("no GPU here ({error}): growing buffers aren't tested on one");
            None
        }
    }
}

/// Whether the GPU refuses a write of four bytes to `buffer`: a destroyed buffer's.
fn refused(gpu: &Gpu, buffer: &wgpu::Buffer) -> bool {
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    gpu.queue.write_buffer(buffer, 0, &[0; 4]);
    pollster::block_on(scope.pop()).is_some()
}

#[test]
fn a_batch_that_grows_destroys_the_buffer_it_let_go_of() {
    let Some(gpu) = gpu() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let mut batch = InstanceBatch::<Instance>::new(device, "copies", 2);
    let small = batch.buffer().clone();
    batch.write(device, queue, &[Instance::new(Mat4::IDENTITY, [1.0; 4]); 2]);
    assert!(!refused(&gpu, &small), "a write that fits keeps its buffer");
    batch.write(device, queue, &[Instance::new(Mat4::IDENTITY, [1.0; 4]); 3]);
    assert_eq!(batch.capacity(), 4);
    assert!(
        refused(&gpu, &small),
        "the buffer it grew out of is destroyed"
    );
    assert!(!refused(&gpu, batch.buffer()), "and its new one is whole");
}

#[test]
fn joints_that_grow_destroy_the_buffer_they_let_go_of() {
    let Some(gpu) = gpu() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let mut joints = JointBuffer::new(device, "joints", 1);
    let small = joints.buffer().clone();
    let identity = Mat4::IDENTITY.to_cols_array_2d();
    assert!(joints.write(device, queue, &[identity; 5]), "it grew");
    assert!(
        refused(&gpu, &small),
        "the buffer it grew out of is destroyed"
    );
    assert!(!refused(&gpu, joints.buffer()));
}

#[test]
fn lines_that_grow_destroy_the_buffer_they_let_go_of() {
    let Some(gpu) = gpu() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let mut lines = Lines::new(device, &[wgpu::TextureFormat::Rgba8Unorm]);
    let mut list = LineList::new();
    list.line(Vec3::ZERO, Vec3::ONE, [1.0; 4]);
    lines.write(device, queue, &list, Mat4::IDENTITY);
    let small = lines.buffer().clone();
    for i in 0..200 {
        let x = i as f32;
        list.line(Vec3::new(x, 0.0, 0.0), Vec3::new(x, 1.0, 0.0), [1.0; 4]);
    }
    lines.write(device, queue, &list, Mat4::IDENTITY);
    assert!(
        refused(&gpu, &small),
        "the buffer it grew out of is destroyed"
    );
    assert!(!refused(&gpu, lines.buffer()));
}
