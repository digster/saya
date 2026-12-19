//! Rigged meshes on the GPU (the additions plan, checkpoint 10): the joints' matrices of many
//! figures in one storage buffer ([`JointBuffer`]), each figure's copy saying where its own start
//! ([`SkinnedInstance`]), and each vertex's joints and weights beside the mesh ([`SkinBuffer`],
//! vertex buffer 2), as saya-wgsl's `skin` reads them. A hundred figures of one mesh are one
//! instanced draw.
//!
//! The matrices come from saya-assets' `rigs`: a clip's pose at a time, its world matrices, and a
//! skin's `joint_matrices`. Each frame a renderer writes every figure's matrices end to end and
//! points each copy at its first:
//!
//! ```text
//! for (i, figure) in figures.iter().enumerate() {
//!     copies.push(SkinnedInstance::new(figure.place, tint, (i * joint_count) as u32, joint_count));
//!     matrices.extend(skin.joint_matrices(&clip.pose(&scene, figure.time).world(&scene)));
//! }
//! joints.write(&device, &queue, &matrices);
//! batch.write(&device, &queue, &copies);
//! skin.bind(&mut pass);                 // vertex buffer 2
//! batch.draw(&mut pass, &mesh);         // the mesh at 0, the copies at 1, one call
//! ```

use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use wgpu::util::DeviceExt;

/// A joint's matrix, as saya-assets' `rigs` gives it: four columns of four.
pub type JointMatrix = [[f32; 4]; 4];

/// One skinned copy: its transform (from the file's space to the world's), a tint, where its
/// joints' matrices start in the [`JointBuffer`] and how many it has, and two numbers of the
/// project's own. 96 bytes, at `@location(4)` to `@location(9)` of vertex buffer 1, as saya-wgsl's
/// `skin::SkinnedInstance` reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct SkinnedInstance {
    pub model: [[f32; 4]; 4],
    pub tint: [f32; 4],
    /// The first of its joints' matrices, how many, and two numbers of the project's own
    /// ([`Self::with_own`]; saya-wgsl's `skinned_own` reads them).
    pub joints: [u32; 4],
}

impl SkinnedInstance {
    const ATTRIBUTES: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
        4 => Float32x4,
        5 => Float32x4,
        6 => Float32x4,
        7 => Float32x4,
        8 => Float32x4,
        9 => Uint32x4
    ];

    /// A copy placed by `model`, tinted `tint`, its `count` joints' matrices starting at `first`.
    pub fn new(model: Mat4, tint: [f32; 4], first: u32, count: u32) -> Self {
        Self {
            model: model.to_cols_array_2d(),
            tint,
            joints: [first, count, 0, 0],
        }
    }

    /// This copy carrying two numbers of the project's own to its shader (0 and 0 unless set):
    /// a row of colours for this figure's kit, skin and hair, a material's slot, a variant
    /// (soccer-sim gives each player his own colours in one mesh and one draw so). The shader
    /// reads them as `skinned_own(instance)`.
    pub fn with_own(self, own: [u32; 2]) -> Self {
        let [first, count, _, _] = self.joints;
        Self {
            joints: [first, count, own[0], own[1]],
            ..self
        }
    }

    /// Its two numbers of the project's own.
    pub fn own(&self) -> [u32; 2] {
        [self.joints[2], self.joints[3]]
    }

    /// Its transform.
    pub fn model(&self) -> Mat4 {
        Mat4::from_cols_array_2d(&self.model)
    }

    /// The instance buffer layout: vertex buffer 1, one copy an instance.
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// One vertex's four joints (into its skin's list) and their weights. 24 bytes, at
/// `@location(10)` and `@location(11)` of vertex buffer 2, as saya-wgsl's `skin::SkinVertex`
/// reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SkinVertex {
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

impl SkinVertex {
    const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![10 => Uint16x4, 11 => Float32x4];

    /// The vertex buffer layout: vertex buffer 2, a vertex each.
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// The vertex buffer slot a mesh's skin is bound at: after the mesh (0) and its copies (1).
pub const SKIN_SLOT: u32 = 2;

/// A mesh's skin on the GPU: each vertex's joints and weights, in the mesh's vertex order.
#[derive(Debug)]
pub struct SkinBuffer {
    buffer: wgpu::Buffer,
    count: u32,
}

impl SkinBuffer {
    /// `vertices` (one for each of the mesh's) on the GPU.
    pub fn new(device: &wgpu::Device, label: &str, vertices: &[SkinVertex]) -> Self {
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::cast_slice(vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        Self {
            buffer,
            count: vertices.len() as u32,
        }
    }

    /// From a primitive's joints and weights, as saya-assets reads them.
    pub fn from_parts(
        device: &wgpu::Device,
        label: &str,
        joints: &[[u16; 4]],
        weights: &[[f32; 4]],
    ) -> Self {
        let vertices: Vec<SkinVertex> = joints
            .iter()
            .zip(weights)
            .map(|(&joints, &weights)| SkinVertex { joints, weights })
            .collect();
        Self::new(device, label, &vertices)
    }

    /// How many vertices it holds.
    pub fn len(&self) -> u32 {
        self.count
    }

    /// Whether it holds none.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Binds it as vertex buffer 2 ([`SKIN_SLOT`]), for the next draw of its mesh.
    pub fn bind(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(SKIN_SLOT, self.buffer.slice(..));
    }
}

/// Every figure's joints' matrices, end to end, in one storage buffer the vertex shader reads
/// (`var<storage, read> joints: array<mat4x4f>`), grown as more are written.
#[derive(Debug)]
pub struct JointBuffer {
    label: String,
    buffer: wgpu::Buffer,
    capacity: usize,
    count: usize,
}

impl JointBuffer {
    /// Room for `capacity` matrices (at least one).
    pub fn new(device: &wgpu::Device, label: &str, capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            label: label.to_owned(),
            buffer: Self::buffer_for(device, label, capacity),
            capacity,
            count: 0,
        }
    }

    fn buffer_for(device: &wgpu::Device, label: &str, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: (capacity * std::mem::size_of::<JointMatrix>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// The layout entry it binds at: read-only storage, for the vertex stage.
    pub fn layout_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
        wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<JointMatrix>() as u64),
            },
            count: None,
        }
    }

    /// Writes `matrices`, growing the buffer (to the next power of two) when it holds fewer.
    /// Returns whether it grew: the old buffer is then destroyed, and a bind group made with it
    /// must be made again.
    pub fn write(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        matrices: &[JointMatrix],
    ) -> bool {
        let grew = matrices.len() > self.capacity;
        if grew {
            self.capacity = matrices.len().next_power_of_two();
            let grown = Self::buffer_for(device, &self.label, self.capacity);
            // The old one freed at once, as a browser wouldn't until its garbage collector came
            // by: a bind group made with it can't be drawn with after this.
            std::mem::replace(&mut self.buffer, grown).destroy();
        }
        self.count = matrices.len();
        if !matrices.is_empty() {
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(matrices));
        }
        grew
    }

    /// The buffer, to bind.
    pub fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }

    /// How many matrices it holds room for, and how many were written last.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.count
    }

    /// Whether none were written last.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_s_own_numbers_ride_after_its_joints() {
        let copy = SkinnedInstance::new(Mat4::IDENTITY, [1.0; 4], 40, 19).with_own([3, 7]);
        assert_eq!(copy.joints, [40, 19, 3, 7]);
        assert_eq!(copy.own(), [3, 7]);
        // At location 9's third and fourth numbers: bytes 88 to 96 of the copy's 96.
        let bytes = bytemuck::bytes_of(&copy);
        assert_eq!(bytes.len(), 96);
        assert_eq!(&bytes[88..92], &3u32.to_le_bytes());
        assert_eq!(&bytes[92..96], &7u32.to_le_bytes());
        assert_eq!(
            SkinnedInstance::new(Mat4::IDENTITY, [1.0; 4], 0, 1).own(),
            [0, 0]
        );
    }

    #[test]
    fn a_skinned_copy_is_96_bytes_at_4_to_9_and_a_skin_vertex_24_at_10_and_11() {
        assert_eq!(std::mem::size_of::<SkinnedInstance>(), 96);
        let at: Vec<_> = SkinnedInstance::layout()
            .attributes
            .iter()
            .map(|a| a.shader_location)
            .collect();
        assert_eq!(at, vec![4, 5, 6, 7, 8, 9]);
        assert_eq!(std::mem::size_of::<SkinVertex>(), 24);
        let at: Vec<_> = SkinVertex::layout()
            .attributes
            .iter()
            .map(|a| a.shader_location)
            .collect();
        assert_eq!(at, vec![10, 11]);
        let copy = SkinnedInstance::new(Mat4::from_translation(glam::Vec3::X), [1.0; 4], 14, 7);
        assert_eq!(copy.joints, [14, 7, 0, 0]);
        assert_eq!(copy.model().w_axis.x, 1.0);
    }
}
