//! A frame's GPU time (wgpu renderer plan, checkpoint 10), read from timestamps the GPU writes at
//! the start and end of each pass, where the device has `TIMESTAMP_QUERY` (Chrome's WebGPU and
//! Metal have it; Safari's may not, and then there is no timer).
//!
//! The time is the frame's **span**: the earliest start to the latest end over its passes, as the
//! lab's `gpu-time.ts` takes it. A tile GPU runs passes side by side, so their own durations add
//! up to far more than the frame took (three.js's own sum read about 180 ms at a steady 60 fps).
//! Render passes take their stamps from [`GpuTimer::pass`]; a compute pass (a simulation's step,
//! sandcastle-sim's wish 3) from [`GpuTimer::compute_pass`], and joins the span and the stages
//! like any other.
//!
//! A frame's stamps are resolved and copied out only when no read is on its way, and read when
//! the GPU is done, so the timer never waits on the GPU: [`GpuTimer::latest_ms`] is the newest
//! frame read, a frame or two late. Natively, the host must poll the device for the read to land.

use std::cell::RefCell;
use std::sync::{Arc, Mutex};

/// The most passes a frame can stamp; passes past it go unstamped.
pub const MAX_PASSES: u32 = 64;
/// Each query is a u64 of nanoseconds (times the queue's period).
const QUERY_BYTES: u64 = 8;

/// What the GPU's read hands back: the newest span, and each label's time in that frame.
#[derive(Debug, Default)]
struct Latest {
    in_flight: bool,
    span_ms: Option<f64>,
    stages: Vec<(&'static str, f64)>,
}

/// Stamps a frame's passes and reads their span.
pub struct GpuTimer {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
    /// Nanoseconds per tick (1 on the web).
    period_ns: f64,
    /// The passes stamped this frame, in order; and those of the frame being read.
    labels: RefCell<Vec<&'static str>>,
    pending: RefCell<Option<Vec<&'static str>>>,
    latest: Arc<Mutex<Latest>>,
}

impl GpuTimer {
    /// A timer, if `device` can write timestamps.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let count = MAX_PASSES * 2;
        let size = u64::from(count) * QUERY_BYTES;
        let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("gpu timer"),
            ty: wgpu::QueryType::Timestamp,
            count,
        });
        let buffer = |label: &str, usage: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        Some(Self {
            queries,
            resolve: buffer(
                "gpu timer, resolved",
                wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            ),
            read: buffer(
                "gpu timer, read",
                wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            ),
            period_ns: f64::from(queue.get_timestamp_period()),
            labels: RefCell::new(Vec::new()),
            pending: RefCell::new(None),
            latest: Arc::new(Mutex::new(Latest::default())),
        })
    }

    /// Starts a frame's stamps.
    pub fn begin_frame(&self) {
        self.labels.borrow_mut().clear();
    }

    /// The stamps for the frame's next render pass, `label`led (passes with one label add up), or
    /// `None` once the frame has stamped [`MAX_PASSES`].
    pub fn pass(&self, label: &'static str) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let index = self.next(label)?;
        Some(wgpu::RenderPassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: Some(index * 2),
            end_of_pass_write_index: Some(index * 2 + 1),
        })
    }

    /// The stamps for the frame's next compute pass, as [`Self::pass`] gives a render pass's.
    pub fn compute_pass(
        &self,
        label: &'static str,
    ) -> Option<wgpu::ComputePassTimestampWrites<'_>> {
        let index = self.next(label)?;
        Some(wgpu::ComputePassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: Some(index * 2),
            end_of_pass_write_index: Some(index * 2 + 1),
        })
    }

    /// The next pass's place among the frame's stamps, `label` kept for it; `None` once the frame
    /// has stamped [`MAX_PASSES`].
    fn next(&self, label: &'static str) -> Option<u32> {
        let mut labels = self.labels.borrow_mut();
        let index = labels.len() as u32;
        if index >= MAX_PASSES {
            return None;
        }
        labels.push(label);
        Some(index)
    }

    /// After the frame's last pass: resolves its stamps and copies them out, unless the last
    /// frame's are still on their way (this frame's then go unread). Call [`GpuTimer::read`] once
    /// the encoder is submitted.
    pub fn resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        let labels = self.labels.borrow();
        let in_flight = self.latest.lock().map_or(true, |l| l.in_flight);
        if labels.is_empty() || in_flight || self.pending.borrow().is_some() {
            return;
        }
        let count = labels.len() as u32 * 2;
        encoder.resolve_query_set(&self.queries, 0..count, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(
            &self.resolve,
            0,
            &self.read,
            0,
            u64::from(count) * QUERY_BYTES,
        );
        *self.pending.borrow_mut() = Some(labels.clone());
    }

    /// Once the frame that resolved is submitted: maps its stamps, and when the GPU is done turns
    /// them into the span and each label's time.
    pub fn read(&self) {
        let Some(labels) = self.pending.borrow_mut().take() else {
            return;
        };
        if let Ok(mut latest) = self.latest.lock() {
            latest.in_flight = true;
        }
        let bytes = labels.len() as u64 * 2 * QUERY_BYTES;
        let buffer = self.read.clone();
        let latest = Arc::clone(&self.latest);
        let period_ns = self.period_ns;
        self.read
            .slice(..bytes)
            .map_async(wgpu::MapMode::Read, move |result| {
                let mut stamps = Vec::new();
                if result.is_ok()
                    && let Ok(range) = buffer.slice(..bytes).get_mapped_range()
                {
                    stamps = range
                        .as_chunks::<8>()
                        .0
                        .iter()
                        .map(|b| u64::from_le_bytes(*b))
                        .collect();
                }
                buffer.unmap();
                let pairs: Vec<(u64, u64)> = stamps.chunks_exact(2).map(|p| (p[0], p[1])).collect();
                if let Ok(mut latest) = latest.lock() {
                    latest.in_flight = false;
                    // A failed read keeps the last span.
                    if let Some(span) = span_ms(&pairs, period_ns) {
                        latest.span_ms = Some(span);
                        latest.stages = stage_ms(&labels, &pairs, period_ns);
                    }
                }
            });
    }

    /// The newest frame's span in milliseconds, `NaN` until one is read.
    pub fn latest_ms(&self) -> f64 {
        self.latest
            .lock()
            .ok()
            .and_then(|l| l.span_ms)
            .unwrap_or(f64::NAN)
    }

    /// Each label's time in the newest frame read, in milliseconds, in the order first stamped.
    pub fn stages_ms(&self) -> Vec<(&'static str, f64)> {
        self.latest
            .lock()
            .map(|l| l.stages.clone())
            .unwrap_or_default()
    }
}

/// The span of a frame's passes in milliseconds: the earliest start to the latest end, skipping
/// a pair the GPU didn't write (a zero start, or an end not after its start). `None` if none.
pub fn span_ms(pairs: &[(u64, u64)], period_ns: f64) -> Option<f64> {
    let valid = pairs
        .iter()
        .filter(|(begin, end)| *begin != 0 && end > begin);
    let start = valid.clone().map(|p| p.0).min()?;
    let end = valid.map(|p| p.1).max()?;
    Some((end - start) as f64 * period_ns / 1e6)
}

/// Each label's own time (its passes' durations added), in the order first seen.
fn stage_ms(
    labels: &[&'static str],
    pairs: &[(u64, u64)],
    period_ns: f64,
) -> Vec<(&'static str, f64)> {
    let mut stages: Vec<(&'static str, f64)> = Vec::new();
    for (label, (begin, end)) in labels.iter().zip(pairs) {
        if *begin == 0 || end <= begin {
            continue;
        }
        let ms = (end - begin) as f64 * period_ns / 1e6;
        match stages.iter_mut().find(|(l, _)| l == label) {
            Some(stage) => stage.1 += ms,
            None => stages.push((label, ms)),
        }
    }
    stages
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_its_span_not_its_passes_added() {
        // Two passes overlapping on a tile GPU: 0–6 ms and 2–9 ms is 9 ms, not 13.
        let pairs = [(1_000_000, 7_000_000), (3_000_000, 10_000_000)];
        assert_eq!(span_ms(&pairs, 1.0), Some(9.0));
        // An unwritten pair (zero) and a backwards one are skipped; none left is none.
        let pairs = [
            (0, 5_000_000),
            (2_000_000, 4_000_000),
            (9_000_000, 8_000_000),
        ];
        assert_eq!(span_ms(&pairs, 1.0), Some(2.0));
        assert_eq!(span_ms(&[(0, 1)], 1.0), None);
        // A period other than 1 ns scales it.
        assert_eq!(span_ms(&[(1, 1_000_001)], 2.0), Some(2.0));
    }

    #[test]
    fn a_labels_passes_add_up() {
        let labels = ["shadow", "scene", "post", "post"];
        let pairs = [
            (1_000_000, 2_000_000),
            (2_000_000, 5_000_000),
            (5_000_000, 5_500_000),
            (5_500_000, 6_000_000),
        ];
        assert_eq!(
            stage_ms(&labels, &pairs, 1.0),
            vec![("shadow", 1.0), ("scene", 3.0), ("post", 1.0)]
        );
    }
}
