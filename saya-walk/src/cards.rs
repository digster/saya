//! Far cards (graphics library plan, checkpoint 5): the boulder baked once into saya-gfx's atlas
//! of views, and drawn as a card for each far boulder the look places. A card faces the camera,
//! showing the view nearest the way it's seen from (saya-wgsl's `far_cards` picks it), lit as the
//! scene is from the colour and normal the bake kept. A full model far off costs its every
//! triangle for a few pixels; a card costs two.
//!
//! The bake's pipeline is the walk's own (`shaders/card_bake.wesl`): the boulder's vertices
//! drawn into each frame's cell with their colour and their normal, as `FarCards::bake` asks.

use bytemuck::{Pod, Zeroable};
use saya_gfx::far_cards::{ATLAS_FORMAT, BakeModel, CardLabels, FarCards};
use saya_gfx::pipeline::{PipelineBuilder, shader};
use saya_gfx::target::DEPTH_FORMAT;
use saya_post::HDR_FORMAT;
use wgpu::util::DeviceExt;

use crate::{look, model, scene, shaders};

/// The model's key in the bake.
const BOULDER: &str = "boulder";

/// One card's instance (`CardIn` in shaders/card.wesl): where it stands on the floor and its size
/// (xyz, w), and its turn about its upright (x, radians).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct CardInstance {
    pub place: [f32; 4],
    pub turn: [f32; 4],
}

impl CardInstance {
    const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];

    fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// The far boulders the look places, as cards' instances.
pub fn instances() -> Vec<CardInstance> {
    look::FAR_BOULDERS
        .iter()
        .map(|&[x, z, size, turn]| CardInstance {
            place: [x, 0.0, z, size],
            turn: [turn, 0.0, 0.0, 0.0],
        })
        .collect()
}

/// The baked boulder and what draws its cards.
pub struct Cards {
    cards: FarCards,
    pipeline: wgpu::RenderPipeline,
    instances: wgpu::Buffer,
    count: u32,
}

impl Cards {
    /// Bakes the boulder (submitted on `queue` at once) and builds the cards' pipeline, which
    /// shares the scene's group 0 (`frame_layout`) and draws at `samples` a pixel.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let boulder = model::boulder().expect("the embedded boulder reads (model.rs's test)");
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("boulder, for its cards"),
            contents: bytemuck::cast_slice(&boulder),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let positions = model::positions(&boulder);
        let bake_layout = FarCards::bake_layout(device);
        let bake = bake_pipeline(device, &bake_layout);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("boulder cards' bake"),
        });
        let cards = FarCards::bake(
            device,
            &mut encoder,
            &bake,
            &bake_layout,
            FarCards::card_layout(device),
            &[BakeModel {
                key: BOULDER,
                vertices: &vertices,
                count: boulder.len() as u32,
                positions: &positions,
            }],
            CardLabels {
                name: "boulder cards",
                colour: "boulder card colour",
                normal: "boulder card normal",
            },
        );
        queue.submit([encoder.finish()]);
        cards.free_bake();
        let pipeline = card_pipeline(device, frame_layout, cards.group_layout(), samples);
        let placed = instances();
        let instances = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("far boulders"),
            contents: bytemuck::cast_slice(&placed),
            usage: wgpu::BufferUsages::VERTEX,
        });
        Self {
            cards,
            pipeline,
            instances,
            count: placed.len() as u32,
        }
    }

    /// Draws the far boulders' cards, in a pass with the scene's group 0 set.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> u32 {
        let Some(group) = self.cards.group_of(BOULDER) else {
            return 0;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, group, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        pass.draw(0..6, 0..self.count);
        1
    }
}

/// The bake's pipeline: the boulder's vertices (the scene's layout) into each frame's cell, both
/// sides, its colour and its normal into the two atlases.
fn bake_pipeline(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> wgpu::RenderPipeline {
    let module = shader(device, "boulder cards' bake", shaders::CARD_BAKE);
    PipelineBuilder::new("boulder cards' bake", &module)
        .groups(&[layout])
        .vertex("vs", &[scene::Vertex::layout()])
        .fragment("fs", &[ATLAS_FORMAT.into(), ATLAS_FORMAT.into()])
        .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::LessEqual)
        .build(device)
}

/// The cards' pipeline: two triangles an instance, facing the camera, into the scene's light
/// with its depth (what the atlas leaves clear is discarded), at `samples` a pixel.
fn card_pipeline(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    card_layout: &wgpu::BindGroupLayout,
    samples: u32,
) -> wgpu::RenderPipeline {
    let module = shader(device, "boulder cards", shaders::CARD);
    PipelineBuilder::new("boulder cards", &module)
        .groups(&[frame_layout, card_layout])
        .vertex("vs", &[CardInstance::layout()])
        .fragment("fs", &[HDR_FORMAT.into()])
        .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
        .samples(samples)
        .build(device)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_far_boulders_stand_on_the_floor_out_toward_its_edges() {
        for card in instances() {
            let [x, y, z, size] = card.place;
            assert_eq!(y, 0.0);
            assert!(size > 0.0);
            assert!(x.abs() <= scene::FLOOR_HALF && z.abs() <= scene::FLOOR_HALF);
            assert!(x.hypot(z) > 3.0, "far from the box: ({x}, {z})");
        }
    }
}
