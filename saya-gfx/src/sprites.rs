//! Sprites drawn in instanced batches (moved from Rubirium's renderer, graphics library plan,
//! checkpoint 5): soft, camera-facing quads placed on the CPU each frame, a few hundred at most.
//! Each sprite is one instance of three `vec4`s, [`Sprite`]; what they mean (a place and size, a
//! light, a colour) is the project's shader's, which expands each instance into a quad from
//! `vertex_index` 0 to 3 (a triangle strip). A [`SpriteBatch`] holds up to its capacity,
//! rewritten each frame, and draws them in one instanced draw. The pipelines, and any atlas or
//! light the sprites read, are the project's: a batch only needs [`Sprite::layout`] as its
//! pipeline's vertex buffer 0.

use bytemuck::{Pod, Zeroable};

/// One sprite: three `vec4`s at locations 0, 1 and 2 of the instance's vertex buffer. By the
/// names Rubirium gives them: its place in the world and size, its light, and its colour.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Sprite {
    pub place: [f32; 4],
    pub light: [f32; 4],
    pub color: [f32; 4],
}

impl Sprite {
    const ATTRIBUTES: [wgpu::VertexAttribute; 3] =
        wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4];

    /// The vertex buffer layout a sprite pipeline takes, one sprite an instance.
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// A batch of up to `capacity` sprites, rewritten each frame and drawn in one instanced draw.
pub struct SpriteBatch {
    buffer: wgpu::Buffer,
    capacity: usize,
    count: u32,
}

impl SpriteBatch {
    pub fn new(device: &wgpu::Device, label: &str, capacity: usize) -> Self {
        Self {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: (capacity.max(1) * std::mem::size_of::<Sprite>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            capacity,
            count: 0,
        }
    }

    /// How many it holds at most.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Writes this frame's sprites (as many as it holds; the rest are left out) and draws them
    /// from now on.
    pub fn write(&mut self, queue: &wgpu::Queue, sprites: &[Sprite]) {
        let drawn = &sprites[..sprites.len().min(self.capacity)];
        self.count = drawn.len() as u32;
        if !drawn.is_empty() {
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(drawn));
        }
    }

    /// The sprites it draws now.
    pub fn count(&self) -> u32 {
        self.count
    }

    /// Draws them with the pipeline `pass` has set: one instanced draw of a four-vertex strip.
    /// Returns the draws and the triangles, for a frame's counts (none for an empty batch).
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> (u32, u64) {
        if self.count == 0 {
            return (0, 0);
        }
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        pass.draw(0..4, 0..self.count);
        (1, u64::from(self.count) * 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sprite_is_three_vec4s_an_instance() {
        assert_eq!(std::mem::size_of::<Sprite>(), 48);
        let layout = Sprite::layout();
        assert_eq!(layout.array_stride, 48);
        assert_eq!(layout.step_mode, wgpu::VertexStepMode::Instance);
        let offsets: Vec<_> = layout.attributes.iter().map(|a| a.offset).collect();
        assert_eq!(offsets, [0, 16, 32]);
    }
}
