//! A frame read back as pixels (wgpu renderer plan: testing without the stills).
//!
//! A renderer draws into an off-screen texture made by [`capture_texture`], records
//! [`Readback::record`] in the same command encoder, submits, then awaits [`Readback::read`].
//! On the web the browser maps the buffer when the GPU is done; natively the host must poll the
//! device (`device.poll(wgpu::PollType::wait_indefinitely())`) before the future can finish.
//!
//! The result is plain RGBA, 8 bits a channel, top row first, whatever order the texture kept its
//! channels in, so a test can read a pixel without knowing the platform's preferred format.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

/// The format captures draw into: what the visual stills compare, the same on every platform.
pub const CAPTURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Pixels read back from the GPU: `width` × `height`, RGBA, top row first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    /// The pixel at (`x`, `y`), from the top left, as RGBA.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * self.width + x) * 4) as usize;
        [
            self.rgba[at],
            self.rgba[at + 1],
            self.rgba[at + 2],
            self.rgba[at + 3],
        ]
    }
}

/// Why a frame couldn't be read back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureError {
    /// The texture's format isn't one this module can turn into RGBA.
    Format(wgpu::TextureFormat),
    /// The GPU refused to map the buffer (the device was lost, or the copy failed validation).
    Map(String),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Format(format) => write!(f, "can't read back a {format:?} texture"),
            Self::Map(message) => write!(f, "couldn't read the frame back: {message}"),
        }
    }
}

impl std::error::Error for CaptureError {}

/// An off-screen colour texture `width` × `height` in [`CAPTURE_FORMAT`] that a pass can draw
/// into and a [`Readback`] can copy from.
pub fn capture_texture(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("capture"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: CAPTURE_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// Whether a format's bytes come blue first, so they must be swapped to give RGBA.
fn channel_order(format: wgpu::TextureFormat) -> Result<bool, CaptureError> {
    use wgpu::TextureFormat as F;
    match format {
        F::Rgba8Unorm | F::Rgba8UnormSrgb => Ok(false),
        F::Bgra8Unorm | F::Bgra8UnormSrgb => Ok(true),
        other => Err(CaptureError::Format(other)),
    }
}

/// The bytes a copied row takes in the buffer: four a pixel, padded to wgpu's 256-byte rows.
fn padded_row(width: u32) -> u32 {
    let row = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    row.div_ceil(align) * align
}

/// A copy of a texture into a buffer, recorded but not yet read.
#[derive(Debug)]
pub struct Readback {
    buffer: wgpu::Buffer,
    width: u32,
    height: u32,
    bgra: bool,
}

impl Readback {
    /// Records a copy of the whole of `texture` (8-bit RGBA or BGRA, one mip, one layer) into a
    /// new buffer, in `encoder`. Submit the encoder, then [`Self::read`].
    pub fn record(
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        texture: &wgpu::Texture,
    ) -> Result<Self, CaptureError> {
        let bgra = channel_order(texture.format())?;
        let (width, height) = (texture.width(), texture.height());
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capture readback"),
            size: u64::from(padded_row(width)) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row(width)),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        Ok(Self {
            buffer,
            width,
            height,
            bgra,
        })
    }

    /// Maps the buffer and returns the pixels. Call after the encoder that recorded the copy was
    /// submitted. The future owns everything it needs, so it can outlive the renderer's borrow
    /// (the browser's module hands it to JavaScript as a promise).
    pub fn read(self) -> impl Future<Output = Result<Image, CaptureError>> + 'static {
        let state = Arc::new(Mutex::new(MapState::default()));
        let notify = Arc::clone(&state);
        self.buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let mut state = notify.lock().unwrap_or_else(|e| e.into_inner());
                state.result = Some(result.map_err(|e| CaptureError::Map(e.to_string())));
                if let Some(waker) = state.waker.take() {
                    waker.wake();
                }
            });
        let Readback {
            buffer,
            width,
            height,
            bgra,
        } = self;
        async move {
            MapFuture { state }.await?;
            let rgba = {
                let view = buffer
                    .slice(..)
                    .get_mapped_range()
                    .map_err(|e| CaptureError::Map(e.to_string()))?;
                unpad(&view, width, height, bgra)
            };
            buffer.unmap();
            Ok(Image {
                width,
                height,
                rgba,
            })
        }
    }
}

/// Drops each row's padding and swaps blue and red where the texture kept them that way.
fn unpad(bytes: &[u8], width: u32, height: u32, bgra: bool) -> Vec<u8> {
    let row = (width * 4) as usize;
    let stride = padded_row(width) as usize;
    let mut rgba = Vec::with_capacity(row * height as usize);
    for y in 0..height as usize {
        rgba.extend_from_slice(&bytes[y * stride..y * stride + row]);
    }
    if bgra {
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
    }
    rgba
}

/// Copies `size` bytes of `source` (which must allow `COPY_SRC`) into a buffer the CPU can map,
/// recorded in `encoder`; the returned future gives the bytes once the encoder is submitted and
/// the GPU has run it. Like [`Readback::read`], it owns what it needs, so it can outlive the
/// caller's borrow (a browser hands it to JavaScript as a promise).
pub fn read_buffer(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    source: &wgpu::Buffer,
    size: u64,
) -> impl Future<Output = Result<Vec<u8>, CaptureError>> + 'static + use<> {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("read back"),
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    encoder.copy_buffer_to_buffer(source, 0, &buffer, 0, size);
    let state = Arc::new(Mutex::new(MapState::default()));
    let mapped = Arc::clone(&state);
    let pending = buffer.clone();
    // Mapping is asked for when the future is first polled, after the caller has submitted.
    async move {
        pending
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let mut state = mapped.lock().unwrap_or_else(|e| e.into_inner());
                state.result = Some(result.map_err(|e| CaptureError::Map(e.to_string())));
                if let Some(waker) = state.waker.take() {
                    waker.wake();
                }
            });
        MapFuture { state }.await?;
        let bytes = buffer
            .slice(..)
            .get_mapped_range()
            .map_err(|e| CaptureError::Map(e.to_string()))?
            .to_vec();
        buffer.unmap();
        Ok(bytes)
    }
}

/// Where a buffer's mapping stands, shared between wgpu's callback and the future awaiting it.
#[derive(Default)]
struct MapState {
    result: Option<Result<(), CaptureError>>,
    waker: Option<Waker>,
}

/// Finishes when wgpu calls back with the mapping's result.
struct MapFuture {
    state: Arc<Mutex<MapState>>,
}

impl Future for MapFuture {
    type Output = Result<(), CaptureError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        match state.result.take() {
            Some(result) => Poll::Ready(result),
            None => {
                state.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_padded_to_256_bytes() {
        assert_eq!(padded_row(1), 256);
        assert_eq!(padded_row(64), 256);
        assert_eq!(padded_row(65), 512);
    }

    #[test]
    fn unpadding_keeps_rows_in_order_and_swaps_bgra() {
        // Two rows of one pixel each, padded to 256 bytes.
        let mut bytes = vec![0u8; 512];
        bytes[..4].copy_from_slice(&[1, 2, 3, 4]);
        bytes[256..260].copy_from_slice(&[5, 6, 7, 8]);
        assert_eq!(unpad(&bytes, 1, 2, false), [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(unpad(&bytes, 1, 2, true), [3, 2, 1, 4, 7, 6, 5, 8]);
    }

    #[test]
    fn only_8_bit_colour_can_be_read_back() {
        assert_eq!(channel_order(wgpu::TextureFormat::Bgra8Unorm), Ok(true));
        assert_eq!(channel_order(CAPTURE_FORMAT), Ok(false));
        assert!(channel_order(wgpu::TextureFormat::Rgba16Float).is_err());
    }

    #[test]
    fn reads_a_pixel_from_the_top_left() {
        let image = Image {
            width: 2,
            height: 1,
            rgba: vec![1, 2, 3, 4, 5, 6, 7, 8],
        };
        assert_eq!(image.pixel(1, 0), [5, 6, 7, 8]);
    }
}
