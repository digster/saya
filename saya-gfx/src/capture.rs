//! A frame read back as pixels (wgpu renderer plan: testing without the stills), and buffers read
//! back once or every frame.
//!
//! A renderer draws into an off-screen texture made by [`capture_texture`], records
//! [`Readback::record`] in the same command encoder, submits, then awaits [`Readback::read`].
//! On the web the browser maps the buffer when the GPU is done; natively the host must poll the
//! device (`device.poll(wgpu::PollType::wait_indefinitely())`) before the future can finish.
//!
//! The result is plain RGBA, 8 bits a channel, top row first, whatever order the texture kept its
//! channels in, so a test can read a pixel without knowing the platform's preferred format.
//!
//! A buffer's bytes come back the same way: [`read_buffer`] records the copy and gives a
//! [`BufferReadback`], read after the submit. Each `read` asks for its mapping as it's called, so a
//! native caller may wait on the device and then await it (sandcastle-sim's wish 2; the read once
//! asked only when first awaited, and a caller that waited first hung for ever). A value the GPU
//! works out every frame and the CPU wants back without ever waiting (a simulation's mirror, a
//! count) is a [`FrameReadback`]: copies taken in turn, the newest that lands winning.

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
        let mapped = map_now(&self.buffer);
        let Readback {
            buffer,
            width,
            height,
            bgra,
        } = self;
        async move {
            mapped.await?;
            let rgba = {
                let view = buffer
                    .slice(..)
                    .get_mapped_range()
                    .map_err(|e| CaptureError::Map(e.to_string()))?;
                unpad(&view, width, height, bgra)
            };
            buffer.unmap();
            // Freed at once: in a browser it would otherwise wait for the garbage collector.
            buffer.destroy();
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

/// Copies `size` bytes of `source` (which must allow `COPY_SRC`) from its start into a buffer the
/// CPU can map, recorded in `encoder`; read it once the encoder is submitted
/// ([`BufferReadback::read`]).
pub fn read_buffer(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    source: &wgpu::Buffer,
    size: u64,
) -> BufferReadback {
    BufferReadback::record(device, encoder, source, 0, size)
}

/// A copy of part of a buffer into one the CPU can map, recorded but not yet read.
#[derive(Debug)]
pub struct BufferReadback {
    buffer: wgpu::Buffer,
}

impl BufferReadback {
    /// Records a copy of `size` bytes of `source` (which must allow `COPY_SRC`) from `offset` into
    /// a new buffer, in `encoder`. Both must be multiples of 4. Submit the encoder, then
    /// [`Self::read`].
    pub fn record(
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::Buffer,
        offset: u64,
        size: u64,
    ) -> Self {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("read back"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        encoder.copy_buffer_to_buffer(source, offset, &buffer, 0, size);
        Self { buffer }
    }

    /// Asks for the mapping now, and gives the bytes once the GPU has run the copy. Call it after
    /// the encoder that recorded the copy was submitted (a buffer can't be used by a submission
    /// while it waits to be mapped). Natively, poll the device after this call; the future owns
    /// what it needs, so it can outlive the caller's borrow (a browser hands it to JavaScript as
    /// a promise).
    pub fn read(self) -> impl Future<Output = Result<Vec<u8>, CaptureError>> + 'static {
        let mapped = map_now(&self.buffer);
        let buffer = self.buffer;
        async move {
            mapped.await?;
            let bytes = buffer
                .slice(..)
                .get_mapped_range()
                .map_err(|e| CaptureError::Map(e.to_string()))?
                .to_vec();
            buffer.unmap();
            buffer.destroy();
            Ok(bytes)
        }
    }
}

/// Asks for `buffer`'s whole mapping for reading now; the future finishes when wgpu calls back.
fn map_now(buffer: &wgpu::Buffer) -> MapFuture {
    let state = Arc::new(Mutex::new(MapState::default()));
    let notify = Arc::clone(&state);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let mut state = notify.lock().unwrap_or_else(|e| e.into_inner());
            state.result = Some(result.map_err(|e| CaptureError::Map(e.to_string())));
            if let Some(waker) = state.waker.take() {
                waker.wake();
            }
        });
    MapFuture { state }
}

/// A buffer read back every frame, never waited for (sandcastle-sim's wish 2: its GPU step's
/// mirror). It holds a few copies, each the size it was made for, taken in turn: a frame records
/// a copy into one that's free, and after the submit asks for its mapping; when the GPU is done
/// its bytes land, and the newest frame's to land is [`Self::latest`]. While every copy still
/// waits on the GPU, a frame's copy isn't taken (two copies leave one filling while the other is
/// read). Natively, the host polls the device for them to land (`PollType::Poll` once a frame is
/// enough); on the web the browser does.
pub struct FrameReadback {
    copies: Vec<Slot>,
    size: u64,
    /// Frames recorded so far; each copy's bytes are known by the frame that took them.
    frames: u64,
    /// The copy taken this frame, until [`Self::after_submit`] asks for its mapping.
    taken: Option<usize>,
    latest: Arc<Mutex<Option<Landed>>>,
}

/// A copy's buffer, and whether it's waiting on the GPU (taken, or mapping).
struct Slot {
    buffer: wgpu::Buffer,
    busy: Arc<Mutex<bool>>,
}

/// Bytes that came back: the frame that took them (counted from 0 by the copies taken), and the
/// bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landed {
    pub frame: u64,
    pub bytes: Vec<u8>,
}

impl std::fmt::Debug for FrameReadback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FrameReadback")
            .field("copies", &self.copies.len())
            .field("size", &self.size)
            .field("frames", &self.frames)
            .finish()
    }
}

impl FrameReadback {
    /// `copies` copies (at least one; two is usual) of `size` bytes each, a multiple of 4.
    pub fn new(device: &wgpu::Device, label: &str, size: u64, copies: usize) -> Self {
        let copies = (0..copies.max(1))
            .map(|_| Slot {
                buffer: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                busy: Arc::new(Mutex::new(false)),
            })
            .collect();
        Self {
            copies,
            size,
            frames: 0,
            taken: None,
            latest: Arc::new(Mutex::new(None)),
        }
    }

    /// Records a copy of the read-back's size from `source` (which must allow `COPY_SRC`) at
    /// `offset`, in `encoder`, into a copy that's free. Whether one was: none is while every copy
    /// waits on the GPU, and this frame's isn't read. One a frame: a second before
    /// [`Self::after_submit`] is refused.
    pub fn record(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::Buffer,
        offset: u64,
    ) -> bool {
        if self.taken.is_some() {
            return false;
        }
        let Some(index) = self
            .copies
            .iter()
            .position(|copy| !*copy.busy.lock().unwrap_or_else(|e| e.into_inner()))
        else {
            return false;
        };
        let copy = &self.copies[index];
        *copy.busy.lock().unwrap_or_else(|e| e.into_inner()) = true;
        encoder.copy_buffer_to_buffer(source, offset, &copy.buffer, 0, self.size);
        self.taken = Some(index);
        true
    }

    /// Once the encoder that recorded this frame's copy is submitted: asks for its mapping. Its
    /// bytes land when the GPU is done; a newer frame's that landed first is kept.
    pub fn after_submit(&mut self) {
        let Some(index) = self.taken.take() else {
            return;
        };
        let frame = self.frames;
        self.frames += 1;
        let copy = &self.copies[index];
        let buffer = copy.buffer.clone();
        let busy = Arc::clone(&copy.busy);
        let latest = Arc::clone(&self.latest);
        copy.buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                if result.is_ok()
                    && let Ok(range) = buffer.slice(..).get_mapped_range()
                {
                    let bytes = range.to_vec();
                    drop(range);
                    let mut latest = latest.lock().unwrap_or_else(|e| e.into_inner());
                    if latest.as_ref().is_none_or(|landed| landed.frame < frame) {
                        *latest = Some(Landed { frame, bytes });
                    }
                }
                // A mapping that failed must still be unmapped, or the next copy into it fails.
                buffer.unmap();
                *busy.lock().unwrap_or_else(|e| e.into_inner()) = false;
            });
    }

    /// The newest bytes that have landed, and the frame that took them; `None` until any have.
    pub fn latest(&self) -> Option<Landed> {
        self.latest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// How many copies wait on the GPU now.
    pub fn waiting(&self) -> usize {
        self.copies
            .iter()
            .filter(|copy| *copy.busy.lock().unwrap_or_else(|e| e.into_inner()))
            .count()
    }
}

impl Drop for FrameReadback {
    /// Frees the copies at once: in a browser a dropped buffer otherwise lives until the page's
    /// garbage collector takes it.
    fn drop(&mut self) {
        for copy in &self.copies {
            copy.buffer.destroy();
        }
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
