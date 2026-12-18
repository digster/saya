//! Reading buffers back (sandcastle-sim's wishes 2, docs/wishlists.md): a one-shot read asks for
//! its mapping as soon as it's read, so a native caller may wait on the device first and find it
//! ready; and a read taken every frame never waits, the newest landing winning. Runs where the
//! machine has an adapter (a Mac, or Linux's lavapipe on Vulkan); elsewhere it says so and passes.

use std::pin::pin;
use std::task::{Context, Poll, Waker};

use saya_gfx::capture::{BufferReadback, FrameReadback, read_buffer};
use saya_gfx::gpu::{Gpu, GpuRequest};
use wgpu::util::DeviceExt;

fn gpu() -> Option<Gpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    match pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default())) {
        Ok(gpu) => Some(gpu),
        Err(error) => {
            eprintln!("no GPU here ({error}): read-backs aren't tested on one");
            None
        }
    }
}

/// A buffer the GPU can copy from, holding `words`.
fn source(gpu: &Gpu, words: &[u32]) -> wgpu::Buffer {
    gpu.device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("source"),
            contents: bytemuck::cast_slice(words),
            usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::STORAGE,
        })
}

// sandcastle-sim's and saya's own MSAA test hung here: the read asked for its mapping only when
// first polled, after the device had been waited on, and nothing polled the device again.
#[test]
fn a_buffer_read_is_ready_once_the_gpu_is_waited_on() {
    let Some(gpu) = gpu() else {
        return;
    };
    let words = [7u32, 11, 13, 17];
    let source = source(&gpu, &words);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let read = read_buffer(&gpu.device, &mut encoder, &source, 16);
    gpu.queue.submit([encoder.finish()]);
    let pending = read.read();
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let mut pending = pin!(pending);
    let mut context = Context::from_waker(Waker::noop());
    match pending.as_mut().poll(&mut context) {
        Poll::Ready(bytes) => {
            let bytes = bytes.expect("the buffer reads back");
            assert_eq!(bytemuck::cast_slice::<u8, u32>(&bytes), words);
        }
        Poll::Pending => panic!("waited on the GPU, yet the read isn't ready: it would hang"),
    }
}

#[test]
fn a_buffer_reads_back_from_an_offset() {
    let Some(gpu) = gpu() else {
        return;
    };
    let source = source(&gpu, &[1, 2, 3, 4, 5, 6]);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let read = BufferReadback::record(&gpu.device, &mut encoder, &source, 8, 12);
    gpu.queue.submit([encoder.finish()]);
    let read = read.read();
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let bytes = pollster::block_on(read).expect("the buffer reads back");
    assert_eq!(bytemuck::cast_slice::<u8, u32>(&bytes), [3, 4, 5]);
}

/// A frame of the every-frame read-back: `value` written to `source` on the GPU's queue, a copy
/// taken if one's free, submitted, and its mapping asked for. Whether a copy was taken.
fn frame(gpu: &Gpu, source: &wgpu::Buffer, readback: &mut FrameReadback, value: u32) -> bool {
    gpu.queue
        .write_buffer(source, 0, bytemuck::cast_slice(&[value, value * 2]));
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let taken = readback.record(&mut encoder, source, 0);
    gpu.queue.submit([encoder.finish()]);
    readback.after_submit();
    taken
}

#[test]
fn a_frame_read_back_never_waits_and_the_newest_wins() {
    let Some(gpu) = gpu() else {
        return;
    };
    let source = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("counts"),
        size: 8,
        usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut readback = FrameReadback::new(&gpu.device, "counts", 8, 2);
    assert_eq!(readback.latest(), None);

    // Two frames take the two copies; with neither landed (the device not polled), a third
    // frame's copy isn't taken, and nothing waits.
    assert!(frame(&gpu, &source, &mut readback, 10));
    assert!(frame(&gpu, &source, &mut readback, 20));
    let third = frame(&gpu, &source, &mut readback, 30);
    if !third {
        assert_eq!(readback.waiting(), 2);
    }

    // Once the GPU is done, the newest frame taken is what's read; the copies are free again.
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let landed = readback.latest().expect("the frames' copies landed");
    let newest = if third { 2 } else { 1 };
    assert_eq!(landed.frame, newest);
    let value = if third { 30 } else { 20 };
    assert_eq!(
        bytemuck::cast_slice::<u8, u32>(&landed.bytes),
        [value, value * 2]
    );
    assert_eq!(readback.waiting(), 0);

    // Frames on, polled as a host would each frame: what's read only moves forward, and always
    // holds one frame's pair.
    let mut last = landed.frame;
    for value in 40..60 {
        frame(&gpu, &source, &mut readback, value);
        let _ = gpu.device.poll(wgpu::PollType::Poll);
        if let Some(landed) = readback.latest() {
            assert!(landed.frame >= last, "{} after {last}", landed.frame);
            last = landed.frame;
            let [a, b] = bytemuck::cast_slice::<u8, u32>(&landed.bytes) else {
                panic!("8 bytes");
            };
            assert_eq!(*b, a * 2, "one frame's pair");
        }
    }
    // With the GPU caught up, every copy is free: the next frame's is taken, and it's what's read.
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    assert!(frame(&gpu, &source, &mut readback, 77));
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let landed = readback.latest().expect("landed");
    assert_eq!(
        bytemuck::cast_slice::<u8, u32>(&landed.bytes),
        [77, 154],
        "the last frame's"
    );
}

#[test]
fn a_frame_takes_one_copy() {
    let Some(gpu) = gpu() else {
        return;
    };
    let source = source(&gpu, &[1, 2]);
    let mut readback = FrameReadback::new(&gpu.device, "one", 8, 2);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    assert!(readback.record(&mut encoder, &source, 0));
    assert!(
        !readback.record(&mut encoder, &source, 0),
        "a second copy before the submit is refused"
    );
    gpu.queue.submit([encoder.finish()]);
    readback.after_submit();
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    assert_eq!(readback.latest().map(|landed| landed.frame), Some(0));
}
