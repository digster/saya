//! What's drawn over the finished frame (the additions plan, checkpoint 9): quads in points from
//! the drawing's top left, each a piece of an atlas (an image, or with the `text` feature a font's
//! glyphs) in a colour, drawn after the output pass with pipelines of their own, so nothing in
//! them is tone mapped, bloomed or blurred. A readout, a button, a health bar.
//!
//! A quad is placed in points, as a page lays out CSS pixels and UIKit its views, and the
//! screen's pixels per point ([`Overlay::set_screen`]) put it on the drawing: text made at that
//! scale ([`crate::text`]) lands texel for pixel, sharp at 1, 2 or 3. Colours are linear light
//! with straight alpha, blended over the frame (its alpha kept).
//!
//! A quad stands straight unless it's turned ([`Quad::turned`]): a needle, a sticker at a slant, a
//! burst of rays going round. Its edges aren't smoothed: a turned piece looks best as an image with
//! a clear texel or two round it, which the atlas's filtering smooths.
//!
//! ```text
//! overlay.set_screen(&queue, size, pixel_ratio);
//! quads.write(&device, &queue, &[Quad::solid([8.0, 8.0, 120.0, 20.0], [0.0, 0.0, 0.0, 0.5])]);
//! let mut pass = Overlay::begin_pass(&mut encoder, &target);
//! overlay.draw(&mut pass, format, &white, &quads);
//! ```

use bytemuck::{Pod, Zeroable};

use crate::blend;
use crate::instances::InstanceBatch;
use crate::pipeline::{LayoutBuilder, PipelineBuilder, shader};
use crate::texture::{Sampling, sampler};

/// One quad: where it is (points), which part of the atlas it shows, its colour, and how far it's
/// turned. 60 bytes, at `@location(0)` to `@location(3)` of an instance buffer, as saya-gfx's
/// `overlay` shader reads it. Made by [`Quad::new`] or [`Quad::solid`], or written out with
/// `..Quad::default()` for what it leaves as it is.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Quad {
    /// Its top left (x, y), then its width and height, in points from the drawing's top left.
    pub rect: [f32; 4],
    /// Its corners in the atlas: the top left's u and v, then the bottom right's (0 to 1).
    pub uv: [f32; 4],
    /// Linear rgb, straight alpha; multiplied by the atlas's texel (an image) or its coverage (a
    /// glyph).
    pub color: [f32; 4],
    /// How far it's turned about `about`, in radians, clockwise as it's seen. Nothing leaves it
    /// standing where `rect` puts it, to the pixel.
    pub turn: f32,
    /// The point it turns about, in points from the drawing's top left: its own centre
    /// ([`Quad::centre`]), or any other, on it or off it.
    pub about: [f32; 2],
}

impl Quad {
    const ATTRIBUTES: [wgpu::VertexAttribute; 4] =
        wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x3];

    /// A quad at `rect` showing the whole atlas, in `color`.
    pub fn new(rect: [f32; 4], color: [f32; 4]) -> Self {
        Self {
            rect,
            uv: [0.0, 0.0, 1.0, 1.0],
            color,
            ..Self::default()
        }
    }

    /// A quad at `rect` of plain `color`: over an atlas that's white (a one-texel white image,
    /// [`Overlay::white`]).
    pub fn solid(rect: [f32; 4], color: [f32; 4]) -> Self {
        Self::new(rect, color)
    }

    /// Turned by `turn` radians, clockwise as it's seen, about the point `about` (points from the
    /// drawing's top left), in place of any turn it had.
    pub fn turned(self, turn: f32, about: [f32; 2]) -> Self {
        Self {
            turn,
            about,
            ..self
        }
    }

    /// The middle of its rect, in points: what it turns about to turn on the spot.
    pub fn centre(&self) -> [f32; 2] {
        let [x, y, width, height] = self.rect;
        [x + width / 2.0, y + height / 2.0]
    }

    /// The instance buffer layout: one quad an instance, four corners each.
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// What an atlas holds, which picks how it's read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtlasKind {
    /// An image: its texels' colour and alpha (an sRGB texture reads as linear light), filtered.
    Image,
    /// Glyphs: how much of each texel they cover, in its red channel (an `R8Unorm` texture), read
    /// texel for texel.
    Coverage,
}

/// An atlas bound for the overlay: its texture, a sampler for its kind, and the kind.
#[derive(Debug)]
pub struct Atlas {
    group: wgpu::BindGroup,
    kind: AtlasKind,
}

impl Atlas {
    /// What it holds.
    pub fn kind(&self) -> AtlasKind {
        self.kind
    }
}

/// The overlay's numbers: the drawing's size in pixels and its pixels per point. The WGSL twin is
/// `Screen` in saya-gfx's `overlay` shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct ScreenBlock {
    size: [f32; 4],
}

/// The overlay's pipelines for each format it draws onto (the screen's, a capture's), the
/// drawing's numbers, and the layout atlases are bound by.
#[derive(Debug)]
pub struct Overlay {
    atlas_layout: wgpu::BindGroupLayout,
    screen: wgpu::Buffer,
    screen_group: wgpu::BindGroup,
    /// For each format: an image's pipeline and a glyph's.
    pipelines: Vec<(
        wgpu::TextureFormat,
        wgpu::RenderPipeline,
        wgpu::RenderPipeline,
    )>,
}

impl Overlay {
    /// The overlay's pipelines for every format in `formats`, built now.
    pub fn new(device: &wgpu::Device, formats: &[wgpu::TextureFormat]) -> Self {
        let screen_layout = LayoutBuilder::new("overlay screen")
            .uniform::<ScreenBlock>(0, wgpu::ShaderStages::VERTEX)
            .build(device);
        let atlas_layout = LayoutBuilder::new("overlay atlas")
            .float_texture(
                0,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::TextureViewDimension::D2,
            )
            .sampler(
                1,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::SamplerBindingType::Filtering,
            )
            .build(device);
        let screen = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("overlay screen"),
            size: std::mem::size_of::<ScreenBlock>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let screen_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("overlay screen"),
            layout: &screen_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: screen.as_entire_binding(),
            }],
        });
        let module = shader(device, "overlay", crate::shaders::OVERLAY);
        let pipeline = |format: wgpu::TextureFormat, fragment: &'static str| {
            PipelineBuilder::new("overlay", &module)
                .groups(&[&screen_layout, &atlas_layout])
                .vertex("vs", &[Quad::layout()])
                .fragment(
                    fragment,
                    &[wgpu::ColorTargetState {
                        format,
                        blend: Some(blend::OVER),
                        write_mask: wgpu::ColorWrites::ALL,
                    }],
                )
                .topology(wgpu::PrimitiveTopology::TriangleStrip)
                .build(device)
        };
        let pipelines = formats
            .iter()
            .map(|&format| {
                (
                    format,
                    pipeline(format, "fs_image"),
                    pipeline(format, "fs_coverage"),
                )
            })
            .collect();
        Self {
            atlas_layout,
            screen,
            screen_group,
            pipelines,
        }
    }

    /// `view` bound as an atlas of `kind`: an image filtered linearly (clamped at its edges), or
    /// glyphs read texel for texel.
    pub fn atlas(
        &self,
        device: &wgpu::Device,
        label: &str,
        view: &wgpu::TextureView,
        kind: AtlasKind,
    ) -> Atlas {
        let sampling = match kind {
            AtlasKind::Image => Sampling::LINEAR_CLAMP,
            AtlasKind::Coverage => Sampling::NEAREST_CLAMP,
        };
        let sampler = sampler(device, label, sampling);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.atlas_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Atlas { group, kind }
    }

    /// A one-texel white image as an atlas: under it, a quad is its colour alone
    /// ([`Quad::solid`]).
    pub fn white(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Atlas {
        let texture = crate::texture::Texture::from_pixels(
            device,
            queue,
            "overlay white",
            (1, 1),
            &[255; 4],
            crate::texture::TextureUse::Color,
            false,
        )
        .expect("a texture of one texel");
        self.atlas(device, "overlay white", texture.view(), AtlasKind::Image)
    }

    /// Draws onto a drawing `size` pixels big, `scale` pixels a point, from now on.
    pub fn set_screen(&self, queue: &wgpu::Queue, size: (u32, u32), scale: f32) {
        let block = ScreenBlock {
            size: [
                size.0.max(1) as f32,
                size.1.max(1) as f32,
                scale.max(1e-3),
                0.0,
            ],
        };
        queue.write_buffer(&self.screen, 0, bytemuck::bytes_of(&block));
    }

    /// A pass over `target` as it stands (loaded, kept), with no depth: what the overlay and
    /// [`crate::lines::Lines`] draw in.
    pub fn begin_pass<'encoder>(
        encoder: &'encoder mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
    ) -> wgpu::RenderPass<'encoder> {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("overlay"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }

    /// Draws every quad of `quads` over `atlas` onto a `format` target, in one call; returns the
    /// draws (0 for none). Panics for a format it wasn't made for.
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        format: wgpu::TextureFormat,
        atlas: &Atlas,
        quads: &InstanceBatch<Quad>,
    ) -> u32 {
        if quads.count() == 0 {
            return 0;
        }
        let (_, image, coverage) = self
            .pipelines
            .iter()
            .find(|(f, _, _)| *f == format)
            .unwrap_or_else(|| panic!("the overlay wasn't made for {format:?}"));
        pass.set_pipeline(match atlas.kind {
            AtlasKind::Image => image,
            AtlasKind::Coverage => coverage,
        });
        pass.set_bind_group(0, &self.screen_group, &[]);
        pass.set_bind_group(1, &atlas.group, &[]);
        pass.set_vertex_buffer(0, quads.buffer().slice(..));
        pass.draw(0..4, 0..quads.count());
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quad_is_60_bytes_at_locations_0_to_3_a_quad_an_instance() {
        assert_eq!(std::mem::size_of::<Quad>(), 60);
        let layout = Quad::layout();
        assert_eq!(layout.step_mode, wgpu::VertexStepMode::Instance);
        let at: Vec<_> = layout
            .attributes
            .iter()
            .map(|a| a.shader_location)
            .collect();
        assert_eq!(at, vec![0, 1, 2, 3]);
        assert_eq!(Quad::solid([1.0; 4], [0.5; 4]).uv, [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn a_quad_stands_straight_until_its_turned() {
        let quad = Quad::solid([10.0, 20.0, 8.0, 4.0], [1.0; 4]);
        assert_eq!((quad.turn, quad.about), (0.0, [0.0, 0.0]));
        assert_eq!(quad.centre(), [14.0, 22.0]);
        let turned = quad.turned(0.5, quad.centre());
        assert_eq!((turned.turn, turned.about), (0.5, [14.0, 22.0]));
        // Where it is, what it shows and its colour stay, and a second turn takes the first's place.
        assert_eq!(turned.turned(0.0, [0.0; 2]), quad);
    }
}
