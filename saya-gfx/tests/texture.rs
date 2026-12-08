//! A picture's pixels on the GPU (the additions plan, checkpoint 5): every level of a texture
//! made from pixels holds what the CPU made for it, an odd width's rows included, and levels that
//! don't fit their size, or a format the device lacks, are refused with a reason. Runs where the
//! machine has an adapter (a Mac, or Linux's lavapipe on Vulkan); elsewhere it says so and passes.

use saya_gfx::capture::read_buffer;
use saya_gfx::gpu::{Gpu, GpuRequest};
use saya_gfx::texture::{Texture, TextureError, TextureUse, level_size, next_level};

fn gpu() -> Option<Gpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    match pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default())) {
        Ok(gpu) => Some(gpu),
        Err(error) => {
            eprintln!("no GPU here ({error}): textures aren't tested on one");
            None
        }
    }
}

/// Level `level` of an RGBA8 `texture`, read back, top row first.
fn read_level(gpu: &Gpu, texture: &Texture, level: u32) -> Vec<u8> {
    let (w, h) = level_size(texture.size().0, texture.size().1, level);
    let row =
        (w * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let staging = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("level"),
        size: u64::from(row * h),
        usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: texture.texture(),
            mip_level: level,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    let read = read_buffer(&gpu.device, &mut encoder, &staging, u64::from(row * h));
    gpu.queue.submit([encoder.finish()]);
    let bytes = {
        let pending = std::pin::pin!(read);
        // The map is asked for on the first poll; wait for the GPU after it.
        let waker = std::task::Waker::noop();
        let mut context = std::task::Context::from_waker(waker);
        let mut pending = pending;
        loop {
            if let std::task::Poll::Ready(result) = pending.as_mut().poll(&mut context) {
                break result.expect("the level reads back");
            }
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        }
    };
    bytes
        .chunks(row as usize)
        .flat_map(|r| r[..(w * 4) as usize].to_vec())
        .collect()
}

#[test]
fn every_level_holds_what_the_cpu_made_for_it() {
    let Some(gpu) = gpu() else {
        return;
    };
    // 5 × 3: rows of 20 bytes, which a copy can't take unpadded, and odd sides all the way down.
    let pixels: Vec<u8> = (0..15u8)
        .flat_map(|i| [i * 17, 255 - i * 13, i.wrapping_mul(37), 255 - i])
        .collect();
    for usage in [TextureUse::Color, TextureUse::Data] {
        let texture = Texture::from_pixels(
            &gpu.device,
            &gpu.queue,
            "pixels",
            (5, 3),
            &pixels,
            usage,
            true,
        )
        .expect("a texture");
        assert_eq!(texture.levels(), 3, "5 × 3, 2 × 1, 1 × 1");
        assert_eq!(texture.format(), usage.format());
        let mut expected = (5, 3, pixels.clone());
        for level in 0..3 {
            assert_eq!(
                read_level(&gpu, &texture, level),
                expected.2,
                "{usage:?} level {level}"
            );
            expected = next_level(expected.0, expected.1, &expected.2, usage);
        }
    }
}

#[test]
fn levels_that_dont_fit_and_formats_the_device_lacks_are_refused() {
    let Some(gpu) = gpu() else {
        return;
    };
    let make = |format, size, levels: &[&[u8]]| {
        Texture::from_levels(&gpu.device, &gpu.queue, "levels", format, size, levels)
            .err()
            .expect("refused")
    };
    let rgba = wgpu::TextureFormat::Rgba8Unorm;
    assert_eq!(
        make(rgba, (2, 2), &[&[0; 16], &[0; 3]]),
        TextureError::LevelBytes {
            level: 1,
            expected: 4,
            given: 3
        }
    );
    assert_eq!(
        make(rgba, (1, 1), &[&[0; 4], &[0; 4]]),
        TextureError::Levels { given: 2, most: 1 }
    );
    assert!(matches!(
        make(rgba, (0, 4), &[&[]]),
        TextureError::Size { .. }
    ));
    // A compressed format: refused for want of its feature where the device wasn't asked for it,
    // and taken in blocks where it was.
    let bc = wgpu::TextureFormat::Bc1RgbaUnormSrgb;
    if gpu
        .device
        .features()
        .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
    {
        let made = Texture::from_levels(&gpu.device, &gpu.queue, "bc", bc, (8, 4), &[&[0; 16]]);
        assert!(made.is_ok(), "two 8-byte blocks");
    } else {
        let error = make(bc, (8, 4), &[&[0; 16]]);
        assert!(matches!(error, TextureError::Features(..)), "{error}");
        assert!(
            error.to_string().contains("TEXTURE_COMPRESSION_BC"),
            "{error}"
        );
    }
}
