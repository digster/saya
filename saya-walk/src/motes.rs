//! Motes (graphics library plan, checkpoint 5): a few soft glowing sprites drifting over the floor
//! round the box, in one of saya-gfx's sprite batches rewritten each frame. Where each floats is a
//! function of the time alone, so a capture at the same time draws them the same.

use saya_gfx::blend;
use saya_gfx::pipeline::{PipelineBuilder, shader};
use saya_gfx::sprites::{Sprite, SpriteBatch};
use saya_gfx::target::DEPTH_FORMAT;
use saya_post::HDR_FORMAT;

use crate::{look, shaders};

/// The golden angle, which spreads the motes round without lining them up.
const GOLDEN_ANGLE: f32 = 2.399_963;

/// Where the motes float at `time_sec`: each circles the box at its own distance and speed (every
/// other one the other way), bobbing.
pub fn motes(time_sec: f64) -> Vec<Sprite> {
    let t = time_sec as f32;
    (0..look::MOTES)
        .map(|i| {
            let i = i as f32;
            let share = (i * 0.618_034).fract();
            let radius = look::MOTE_ORBIT[0] + (look::MOTE_ORBIT[1] - look::MOTE_ORBIT[0]) * share;
            let way = if (i as u32).is_multiple_of(2) {
                1.0
            } else {
                -1.0
            };
            let angle = i * GOLDEN_ANGLE + way * look::MOTE_SPEED * t / radius;
            let height =
                look::MOTE_HEIGHT[0] + look::MOTE_HEIGHT[1] * (0.5 + 0.5 * (1.3 * t + i).sin());
            let [r, g, b] = look::MOTE_LIGHT;
            Sprite {
                place: [
                    radius * angle.cos(),
                    height,
                    radius * angle.sin(),
                    look::MOTE_SIZE,
                ],
                light: [r, g, b, look::MOTE_OPACITY],
                color: [0.0; 4],
            }
        })
        .collect()
}

/// The motes' batch and pipeline.
pub struct Motes {
    batch: SpriteBatch,
    pipeline: wgpu::RenderPipeline,
}

impl Motes {
    /// The batch, written for time 0, and the pipeline, which shares the scene's group 0 and
    /// draws at `samples` a pixel.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let mut batch = SpriteBatch::new(device, "motes", look::MOTES);
        batch.write(queue, &motes(0.0));
        Self {
            batch,
            pipeline: pipeline(device, frame_layout, samples),
        }
    }

    /// Where they float at `time_sec`, for the frames from now on.
    pub fn update(&mut self, queue: &wgpu::Queue, time_sec: f64) {
        self.batch.write(queue, &motes(time_sec));
    }

    /// Draws them, in a pass with the scene's group 0 set.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> u32 {
        pass.set_pipeline(&self.pipeline);
        self.batch.draw(pass).0
    }
}

/// Soft quads added to the scene's light and its glow mask, tested against its depth but not
/// writing it.
fn pipeline(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    samples: u32,
) -> wgpu::RenderPipeline {
    let module = shader(device, "motes", shaders::MOTES);
    let glowing = wgpu::ColorTargetState {
        format: HDR_FORMAT,
        blend: Some(blend::ADD_GLOWING),
        write_mask: wgpu::ColorWrites::ALL,
    };
    PipelineBuilder::new("motes", &module)
        .groups(&[frame_layout])
        .vertex("vs", &[Sprite::layout()])
        .fragment("fs", &[glowing])
        .topology(wgpu::PrimitiveTopology::TriangleStrip)
        .depth(DEPTH_FORMAT, false, wgpu::CompareFunction::Less)
        .samples(samples)
        .build(device)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_motes_float_over_the_floor_round_the_box_and_drift() {
        let now = motes(0.0);
        assert_eq!(now.len(), look::MOTES);
        for mote in &now {
            let [x, y, z, size] = mote.place;
            let out = x.hypot(z);
            assert!((look::MOTE_ORBIT[0] - 1e-4..=look::MOTE_ORBIT[1] + 1e-4).contains(&out));
            assert!(
                (look::MOTE_HEIGHT[0]..=look::MOTE_HEIGHT[0] + look::MOTE_HEIGHT[1]).contains(&y)
            );
            assert!(size > 0.0);
        }
        assert_ne!(motes(1.0), now, "they drift");
        assert_eq!(motes(1.0), motes(1.0), "the same time, the same places");
    }
}
