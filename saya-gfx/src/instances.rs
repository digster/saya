//! Many of one mesh, each with a place, in one draw (the additions plan, checkpoint 4).
//!
//! An instance is one copy's numbers, in a vertex buffer stepped once an instance: [`Instance`],
//! ready made, is a transform and a tint, which saya-wgsl's `transforms` reads; a project with
//! more to say per copy makes its own type and batches it all the same, since an
//! [`InstanceBatch`] takes any plain-data type. A batch is rewritten when its instances change
//! (each frame, for those culled to the camera) and grows when it's asked to hold more.
//!
//! Three orderings a renderer needs are here, all on the CPU:
//!
//! - [`upright_first`]: a mirroring transform turns a mesh's winding over, so a pipeline that culls
//!   back faces would cull its front. The upright copies go first, drawn by the usual pipeline,
//!   and the mirrored after them by one whose front face is clockwise
//!   ([`crate::pipeline::PipelineBuilder::front_face`]).
//! - [`back_to_front`]: what's see-through is drawn furthest first, so each blends over what's
//!   behind it.
//! - [`cull`]: only the copies a camera may see are kept, by the sphere round each; the test is the
//!   caller's (saya-view's `Frustum::sees_sphere`), so this crate needs no camera.

use std::marker::PhantomData;

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Quat, Vec3};

use crate::mesh::{MeshBuffers, Sphere};

/// One copy of a mesh: where it stands (its transform, from the mesh's space to the world's) and a
/// tint (four numbers the shader reads; usually a colour to multiply the mesh's by). 80 bytes, at
/// `@location(4)` to `@location(8)` of vertex buffer 1: the transform's four columns, then the
/// tint, as saya-wgsl's `transforms::Instance` reads them.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Instance {
    pub model: [[f32; 4]; 4],
    pub tint: [f32; 4],
}

impl Default for Instance {
    fn default() -> Self {
        Self::new(Mat4::IDENTITY, [1.0; 4])
    }
}

impl Instance {
    /// The first location its attributes take: after a mesh vertex's four.
    pub const FIRST_LOCATION: u32 = 4;

    const ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
        4 => Float32x4,
        5 => Float32x4,
        6 => Float32x4,
        7 => Float32x4,
        8 => Float32x4
    ];

    /// A copy placed by `model`, tinted `tint`.
    pub fn new(model: Mat4, tint: [f32; 4]) -> Self {
        Self {
            model: model.to_cols_array_2d(),
            tint,
        }
    }

    /// A copy scaled, then turned, then moved; untinted (white).
    pub fn placed(scale: Vec3, rotation: Quat, translation: Vec3) -> Self {
        Self::new(
            Mat4::from_scale_rotation_translation(scale, rotation, translation),
            [1.0; 4],
        )
    }

    /// This copy, tinted `tint`.
    pub fn tinted(self, tint: [f32; 4]) -> Self {
        Self { tint, ..self }
    }

    /// The vertex buffer layout a pipeline takes for these, one an instance, as buffer 1 after a
    /// mesh's ([`crate::mesh::MeshVertex::layout`]).
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }

    /// Its transform.
    pub fn model(&self) -> Mat4 {
        Mat4::from_cols_array_2d(&self.model)
    }

    /// Where its mesh's origin lands.
    pub fn translation(&self) -> Vec3 {
        Vec3::from_slice(&self.model[3][..3])
    }

    /// Whether its transform mirrors (its determinant is negative), turning its mesh's winding
    /// over.
    pub fn mirrored(&self) -> bool {
        Mat3::from_mat4(self.model()).determinant() < 0.0
    }

    /// The sphere round this copy of a mesh whose own is `local`: its centre moved, its radius
    /// grown by the transform's largest stretch, so it holds the copy however unevenly scaled.
    pub fn sphere(&self, local: Sphere) -> Sphere {
        let model = self.model();
        let stretch = [model.x_axis, model.y_axis, model.z_axis]
            .iter()
            .map(|axis| axis.truncate().length())
            .fold(0.0, f32::max);
        Sphere {
            centre: model.transform_point3(local.centre),
            radius: local.radius * stretch,
        }
    }
}

/// Puts the copies whose transform doesn't mirror first, keeping each group's order, and returns
/// how many they are: draw `0..upright` with the usual pipeline and the rest with one whose front
/// face is clockwise.
pub fn upright_first(instances: &mut [Instance]) -> usize {
    instances.sort_by_key(Instance::mirrored);
    instances.partition_point(|instance| !instance.mirrored())
}

/// Orders the copies furthest from `eye` first (by where each mesh's origin lands), for drawing
/// what's see-through so that each blends over what's behind it.
pub fn back_to_front(instances: &mut [Instance], eye: Vec3) {
    instances.sort_by(|a, b| {
        let far = |instance: &Instance| instance.translation().distance_squared(eye);
        far(b).total_cmp(&far(a))
    });
}

/// Keeps only the copies of a mesh (whose own sphere is `local`) that `sees` may see, given each
/// copy's sphere's centre and radius: `|centre, radius| frustum.sees_sphere(centre, radius)`.
pub fn cull(instances: &mut Vec<Instance>, local: Sphere, sees: impl Fn(Vec3, f32) -> bool) {
    instances.retain(|instance| {
        let sphere = instance.sphere(local);
        sees(sphere.centre, sphere.radius)
    });
}

/// Up to `capacity` instances of any plain-data type `T` in one vertex buffer, rewritten when
/// they change and drawn in one call. Writing more than it holds grows it.
pub struct InstanceBatch<T> {
    label: String,
    buffer: wgpu::Buffer,
    capacity: usize,
    count: u32,
    kind: PhantomData<T>,
}

impl<T: Pod> InstanceBatch<T> {
    /// A batch named `label` with room for `capacity` instances (at least one).
    pub fn new(device: &wgpu::Device, label: &str, capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            label: label.to_owned(),
            buffer: Self::buffer_for(device, label, capacity),
            capacity,
            count: 0,
            kind: PhantomData,
        }
    }

    fn buffer_for(device: &wgpu::Device, label: &str, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: (capacity * std::mem::size_of::<T>().max(1)) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Writes `instances` and draws them from now on, growing the batch (to the next power of
    /// two) when it holds fewer; the buffer it grows out of is destroyed.
    pub fn write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, instances: &[T]) {
        if instances.len() > self.capacity {
            self.capacity = instances.len().next_power_of_two();
            let grown = Self::buffer_for(device, &self.label, self.capacity);
            // The old one freed at once: a browser would keep it until its garbage collector
            // came by. A draw recorded with it must be submitted before a write grows the batch.
            std::mem::replace(&mut self.buffer, grown).destroy();
        }
        self.count = instances.len() as u32;
        if !instances.is_empty() {
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(instances));
        }
    }

    /// How many it holds before it grows.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// How many it draws now.
    pub fn count(&self) -> u32 {
        self.count
    }

    /// The instances' buffer, for a draw of one's own.
    pub fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }

    /// Draws every instance of `mesh` with the pipeline `pass` has set: the mesh as vertex buffer
    /// 0, the instances as buffer 1, one indexed draw. Returns the draws and the triangles.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, mesh: &MeshBuffers) -> (u32, u64) {
        self.draw_range(pass, mesh, 0..self.count)
    }

    /// Draws the instances in `range` (clamped to those written), as [`InstanceBatch::draw`]
    /// does: the upright or the mirrored of an [`upright_first`] order, say.
    pub fn draw_range(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        mesh: &MeshBuffers,
        range: std::ops::Range<u32>,
    ) -> (u32, u64) {
        let range = range.start.min(self.count)..range.end.min(self.count);
        if range.is_empty() {
            return (0, 0);
        }
        pass.set_vertex_buffer(1, self.buffer.slice(..));
        mesh.draw(pass, range)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, z: f32) -> Instance {
        Instance::placed(Vec3::ONE, Quat::IDENTITY, Vec3::new(x, 0.0, z))
    }

    #[test]
    fn an_instance_is_80_bytes_at_locations_4_to_8() {
        assert_eq!(std::mem::size_of::<Instance>(), 80);
        let layout = Instance::layout();
        assert_eq!(layout.step_mode, wgpu::VertexStepMode::Instance);
        let at: Vec<_> = layout
            .attributes
            .iter()
            .map(|a| (a.shader_location, a.offset))
            .collect();
        assert_eq!(at, [(4, 0), (5, 16), (6, 32), (7, 48), (8, 64)]);
        assert_eq!(
            layout.attributes[0].shader_location,
            Instance::FIRST_LOCATION
        );
    }

    #[test]
    fn knows_where_it_stands_and_whether_it_mirrors() {
        let moved = Instance::placed(Vec3::splat(2.0), Quat::from_rotation_y(1.0), Vec3::X);
        assert_eq!(moved.translation(), Vec3::X);
        assert!(!moved.mirrored());
        let mirrored = Instance::placed(Vec3::new(-1.0, 1.0, 1.0), Quat::IDENTITY, Vec3::ZERO);
        assert!(mirrored.mirrored());
        assert_eq!(mirrored.tinted([0.5; 4]).tint, [0.5; 4]);
    }

    #[test]
    fn its_sphere_holds_the_copy_however_scaled() {
        let local = Sphere {
            centre: Vec3::new(0.0, 1.0, 0.0),
            radius: 1.0,
        };
        let copy = Instance::placed(
            Vec3::new(3.0, 0.5, 1.0),
            Quat::from_rotation_y(0.7),
            Vec3::new(5.0, 0.0, 0.0),
        );
        let sphere = copy.sphere(local);
        assert!((sphere.centre - Vec3::new(5.0, 0.5, 0.0)).length() < 1e-5);
        assert!((sphere.radius - 3.0).abs() < 1e-5);
    }

    #[test]
    fn upright_copies_go_first_each_group_in_its_order() {
        let flip = |i: Instance| {
            Instance::new(
                i.model() * Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0)),
                i.tint,
            )
        };
        let mut instances = vec![
            flip(at(0.0, 0.0)),
            at(1.0, 0.0),
            flip(at(2.0, 0.0)),
            at(3.0, 0.0),
        ];
        let upright = upright_first(&mut instances);
        assert_eq!(upright, 2);
        let xs: Vec<f32> = instances.iter().map(|i| i.translation().x).collect();
        assert_eq!(xs, [1.0, 3.0, 0.0, 2.0]);
    }

    #[test]
    fn orders_back_to_front_and_culls_by_the_callers_test() {
        let mut instances = vec![at(1.0, 0.0), at(9.0, 0.0), at(4.0, 0.0)];
        back_to_front(&mut instances, Vec3::ZERO);
        let xs: Vec<f32> = instances.iter().map(|i| i.translation().x).collect();
        assert_eq!(xs, [9.0, 4.0, 1.0]);
        // Seen only where a sphere reaches past x = 3.5.
        let local = Sphere {
            centre: Vec3::ZERO,
            radius: 0.6,
        };
        cull(&mut instances, local, |centre, radius| {
            centre.x + radius > 3.5
        });
        let xs: Vec<f32> = instances.iter().map(|i| i.translation().x).collect();
        assert_eq!(xs, [9.0, 4.0]);
    }
}
