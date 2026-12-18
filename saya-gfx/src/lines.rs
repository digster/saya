//! Lines in the world, for seeing what the code thinks (the additions plan, checkpoint 9): a copy's
//! box, a bounding sphere, a ray, a light's reach. Gathered each frame in a [`LineList`] (no GPU),
//! written once by [`Lines`], and drawn over the finished frame through the camera's view in one
//! call, a pixel wide, over everything (no depth), in the overlay's pass
//! ([`crate::overlay::Overlay::begin_pass`]). Colours are linear light with straight alpha.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

use crate::blend;
use crate::pipeline::{LayoutBuilder, PipelineBuilder, shader};

/// One end of a line: where, and its colour. 28 bytes, at `@location(0)` and `@location(1)`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct LineVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

impl LineVertex {
    const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4];

    fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// The segments a sphere's three circles are each drawn with.
const CIRCLE_SEGMENTS: usize = 32;

/// Lines gathered for a frame, on the CPU: two vertices a line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineList {
    vertices: Vec<LineVertex>,
}

impl LineList {
    /// None yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets the lines gathered, for the next frame's.
    pub fn clear(&mut self) {
        self.vertices.clear();
    }

    /// How many lines are gathered.
    pub fn len(&self) -> usize {
        self.vertices.len() / 2
    }

    /// Whether none are.
    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }

    /// Their ends, two a line.
    pub fn vertices(&self) -> &[LineVertex] {
        &self.vertices
    }

    /// A line from `a` to `b`.
    pub fn line(&mut self, a: Vec3, b: Vec3, color: [f32; 4]) {
        self.vertices.push(LineVertex {
            position: a.into(),
            color,
        });
        self.vertices.push(LineVertex {
            position: b.into(),
            color,
        });
    }

    /// A box's twelve edges: the box from `min` to `max` in its own space, placed by `place` (a
    /// copy's transform, so the box turns and scales with it).
    pub fn cuboid(&mut self, place: Mat4, min: Vec3, max: Vec3, color: [f32; 4]) {
        let corner = |i: usize| {
            place.transform_point3(Vec3::new(
                if i & 1 == 0 { min.x } else { max.x },
                if i & 2 == 0 { min.y } else { max.y },
                if i & 4 == 0 { min.z } else { max.z },
            ))
        };
        // Each edge joins two corners that differ in one axis's bit.
        for i in 0..8 {
            for bit in [1, 2, 4] {
                if i & bit == 0 {
                    self.line(corner(i), corner(i | bit), color);
                }
            }
        }
    }

    /// A sphere at `centre` of `radius`: its three great circles, square to x, y and z.
    pub fn sphere(&mut self, centre: Vec3, radius: f32, color: [f32; 4]) {
        let point = |axis: usize, angle: f32| {
            let (s, c) = angle.sin_cos();
            centre
                + radius
                    * match axis {
                        0 => Vec3::new(0.0, c, s),
                        1 => Vec3::new(c, 0.0, s),
                        _ => Vec3::new(c, s, 0.0),
                    }
        };
        let step = std::f32::consts::TAU / CIRCLE_SEGMENTS as f32;
        for axis in 0..3 {
            for i in 0..CIRCLE_SEGMENTS {
                self.line(
                    point(axis, i as f32 * step),
                    point(axis, (i + 1) as f32 * step),
                    color,
                );
            }
        }
    }
}

/// Lines on the GPU: their buffer, the view they're drawn through, and their pipelines for each
/// format they're drawn onto.
#[derive(Debug)]
pub struct Lines {
    buffer: wgpu::Buffer,
    /// How many vertices the buffer holds room for, and how many were written last.
    capacity: usize,
    written: u32,
    view: wgpu::Buffer,
    group: wgpu::BindGroup,
    pipelines: Vec<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
}

impl Lines {
    /// No lines yet, and the pipelines for every format in `formats`.
    pub fn new(device: &wgpu::Device, formats: &[wgpu::TextureFormat]) -> Self {
        let layout = LayoutBuilder::new("lines view")
            .uniform::<[[f32; 4]; 4]>(0, wgpu::ShaderStages::VERTEX)
            .build(device);
        let view = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lines view"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lines view"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: view.as_entire_binding(),
            }],
        });
        let module = shader(device, "lines", crate::shaders::LINES);
        let pipelines = formats
            .iter()
            .map(|&format| {
                let pipeline = PipelineBuilder::new("lines", &module)
                    .groups(&[&layout])
                    .vertex("vs", &[LineVertex::layout()])
                    .fragment(
                        "fs",
                        &[wgpu::ColorTargetState {
                            format,
                            blend: Some(blend::OVER),
                            write_mask: wgpu::ColorWrites::ALL,
                        }],
                    )
                    .topology(wgpu::PrimitiveTopology::LineList)
                    .build(device);
                (format, pipeline)
            })
            .collect();
        let capacity = 256;
        Self {
            buffer: Self::buffer_for(device, capacity),
            capacity,
            written: 0,
            view,
            group,
            pipelines,
        }
    }

    fn buffer_for(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lines"),
            size: (capacity * std::mem::size_of::<LineVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Writes `list`, to be drawn through `view_proj` (the camera's, world to clip), growing the
    /// buffer (to the next power of two) when it holds fewer; the old one is destroyed.
    pub fn write(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        list: &LineList,
        view_proj: Mat4,
    ) {
        let vertices = list.vertices();
        if vertices.len() > self.capacity {
            self.capacity = vertices.len().next_power_of_two();
            let grown = Self::buffer_for(device, self.capacity);
            // The old one freed at once, as a browser wouldn't until its garbage collector came by.
            std::mem::replace(&mut self.buffer, grown).destroy();
        }
        if !vertices.is_empty() {
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(vertices));
        }
        queue.write_buffer(
            &self.view,
            0,
            bytemuck::bytes_of(&view_proj.to_cols_array_2d()),
        );
        self.written = vertices.len() as u32;
    }

    /// The lines' vertex buffer, for a draw of one's own.
    pub fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }

    /// How many lines were written last.
    pub fn written(&self) -> u32 {
        self.written / 2
    }

    /// Draws the lines last written onto a `format` target, in one call; returns the draws (0 for
    /// none). Panics for a format it wasn't made for.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, format: wgpu::TextureFormat) -> u32 {
        if self.written == 0 {
            return 0;
        }
        let (_, pipeline) = self
            .pipelines
            .iter()
            .find(|(f, _)| *f == format)
            .unwrap_or_else(|| panic!("the lines weren't made for {format:?}"));
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        pass.draw(0..self.written, 0..1);
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_has_twelve_edges_each_along_one_axis_and_a_sphere_three_circles() {
        let mut list = LineList::new();
        list.cuboid(Mat4::IDENTITY, Vec3::ZERO, Vec3::ONE, [1.0; 4]);
        assert_eq!(list.len(), 12);
        for pair in list.vertices().chunks(2) {
            let d = Vec3::from(pair[1].position) - Vec3::from(pair[0].position);
            assert_eq!(d.abs().max_element(), 1.0);
            assert_eq!(d.abs().element_sum(), 1.0, "along one axis: {d}");
        }
        // Placed by a copy's transform, the box moves and turns with it.
        let mut placed = LineList::new();
        placed.cuboid(
            Mat4::from_translation(Vec3::new(5.0, 0.0, 0.0)) * Mat4::from_rotation_y(0.5),
            Vec3::splat(-1.0),
            Vec3::splat(1.0),
            [1.0; 4],
        );
        let centre = placed
            .vertices()
            .iter()
            .map(|v| Vec3::from(v.position))
            .sum::<Vec3>()
            / placed.vertices().len() as f32;
        assert!((centre - Vec3::new(5.0, 0.0, 0.0)).length() < 1e-5);

        list.clear();
        assert!(list.is_empty());
        list.sphere(Vec3::new(1.0, 2.0, 3.0), 2.0, [1.0; 4]);
        assert_eq!(list.len(), 3 * CIRCLE_SEGMENTS);
        for vertex in list.vertices() {
            let r = (Vec3::from(vertex.position) - Vec3::new(1.0, 2.0, 3.0)).length();
            assert!((r - 2.0).abs() < 1e-5);
        }
    }
}
