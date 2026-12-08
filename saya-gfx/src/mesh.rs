//! One mesh type (the additions plan, checkpoint 4): triangles by an index into vertices that
//! each carry a place, a normal, a texture coordinate and a colour, which every shape saya builds
//! gives ([`crate::shapes`]) and the GPU draws from [`MeshBuffers`].
//!
//! A mesh is in its own space: where it stands in the world is an instance's transform
//! ([`crate::instances::Instance`]), or a renderer's own. Its fields are private, so its index
//! always names vertices it has and makes whole triangles; [`Mesh::position_normals`] gives the
//! plain triangle list saya's shapes gave before, vertex for vertex.

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Vec3};
use wgpu::util::DeviceExt;

use crate::shapes::PositionNormal;

/// One vertex of a mesh: where it is and which way it faces (the mesh's own space), where it
/// falls on a picture (its uv: (0, 0) at the picture's top left, v down it, as WebGPU and glTF
/// read one), and its colour (linear RGBA; what the alpha means is the shader's). 48 bytes, at
/// `@location(0)` to `@location(3)` of vertex buffer 0.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct MeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

impl MeshVertex {
    /// Its attributes: position, normal, uv and colour at locations 0 to 3. An instance's start
    /// after them ([`crate::instances::Instance::FIRST_LOCATION`]).
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
        2 => Float32x2,
        3 => Float32x4
    ];

    /// The colour every shape's vertices start with: white, opaque.
    pub const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

    /// A vertex at `position` facing `normal`, at `uv`, white.
    pub fn new(position: [f32; 3], normal: [f32; 3], uv: [f32; 2]) -> Self {
        Self {
            position,
            normal,
            uv,
            color: Self::WHITE,
        }
    }

    /// The vertex buffer layout for a buffer of these, one per vertex.
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// Why vertices and an index don't make a mesh.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MeshError {
    /// The index's length isn't a whole number of triangles.
    NotTriangles(usize),
    /// An index past the last vertex: (where in the index, the index, how many vertices).
    OutOfRange {
        at: usize,
        index: u32,
        vertices: usize,
    },
}

impl std::fmt::Display for MeshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotTriangles(length) => {
                write!(f, "an index of {length} isn't a whole number of triangles")
            }
            Self::OutOfRange {
                at,
                index,
                vertices,
            } => write!(
                f,
                "index {at} is {index}, past the mesh's {vertices} vertices"
            ),
        }
    }
}

impl std::error::Error for MeshError {}

/// A box round a mesh, in its own space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    /// Its middle.
    pub fn centre(&self) -> Vec3 {
        (self.min + self.max) / 2.0
    }

    /// The sphere through its corners, round its middle.
    pub fn sphere(&self) -> Sphere {
        Sphere {
            centre: self.centre(),
            radius: (self.max - self.min).length() / 2.0,
        }
    }
}

/// A sphere round something: what culling tests against a camera's frustum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sphere {
    pub centre: Vec3,
    pub radius: f32,
}

/// Triangles by an index into their vertices, wound counter-clockwise seen from outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    vertices: Vec<MeshVertex>,
    indices: Vec<u32>,
}

impl Mesh {
    /// The mesh of `vertices` and `indices` (three a triangle), unless the index isn't whole
    /// triangles or names a vertex it doesn't have.
    pub fn new(vertices: Vec<MeshVertex>, indices: Vec<u32>) -> Result<Self, MeshError> {
        if !indices.len().is_multiple_of(3) {
            return Err(MeshError::NotTriangles(indices.len()));
        }
        if let Some((at, &index)) = indices
            .iter()
            .enumerate()
            .find(|(_, index)| **index as usize >= vertices.len())
        {
            return Err(MeshError::OutOfRange {
                at,
                index,
                vertices: vertices.len(),
            });
        }
        Ok(Self { vertices, indices })
    }

    /// A plain triangle list as a mesh: every three vertices one triangle, the index counting
    /// them in order (a last one or two that don't make a triangle are dropped).
    pub fn from_triangles(mut vertices: Vec<MeshVertex>) -> Self {
        vertices.truncate(vertices.len() / 3 * 3);
        let indices = (0..vertices.len() as u32).collect();
        Self { vertices, indices }
    }

    pub fn vertices(&self) -> &[MeshVertex] {
        &self.vertices
    }

    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Each triangle's three vertices, in the index's order.
    pub fn triangles(&self) -> impl Iterator<Item = [MeshVertex; 3]> + '_ {
        self.indices
            .chunks_exact(3)
            .map(|tri| [0, 1, 2].map(|corner| self.vertices[tri[corner] as usize]))
    }

    /// The triangles as a plain list, three vertices each, in the index's order.
    pub fn expanded(&self) -> Vec<MeshVertex> {
        self.triangles().flatten().collect()
    }

    /// The triangles as a plain list of places and normals: what saya's shapes gave before the
    /// mesh type, for a pipeline that reads [`PositionNormal::layout`].
    pub fn position_normals(&self) -> Vec<PositionNormal> {
        self.indices
            .iter()
            .map(|&index| {
                let vertex = self.vertices[index as usize];
                PositionNormal {
                    position: vertex.position,
                    normal: vertex.normal,
                }
            })
            .collect()
    }

    /// Every vertex coloured `color`.
    pub fn with_color(mut self, color: [f32; 4]) -> Self {
        for vertex in &mut self.vertices {
            vertex.color = color;
        }
        self
    }

    /// Every vertex's uv multiplied by `scale`: a picture repeated that many times across the
    /// mesh, as a ground tiles its gravel (with a repeating sampler).
    pub fn with_uv_scale(mut self, scale: [f32; 2]) -> Self {
        for vertex in &mut self.vertices {
            vertex.uv = [vertex.uv[0] * scale[0], vertex.uv[1] * scale[1]];
        }
        self
    }

    /// The mesh moved by `transform`: places by it, normals by its inverse transpose (so they
    /// stay square to their surface under an uneven scale), and, where it mirrors, every
    /// triangle's winding turned back so it still faces out counter-clockwise.
    pub fn transformed(&self, transform: Mat4) -> Self {
        let normals = Mat3::from_mat4(transform).inverse().transpose();
        let vertices = self
            .vertices
            .iter()
            .map(|vertex| MeshVertex {
                position: transform
                    .transform_point3(Vec3::from(vertex.position))
                    .into(),
                normal: (normals * Vec3::from(vertex.normal))
                    .normalize_or_zero()
                    .into(),
                ..*vertex
            })
            .collect();
        let mut indices = self.indices.clone();
        if Mat3::from_mat4(transform).determinant() < 0.0 {
            for tri in indices.chunks_exact_mut(3) {
                tri.swap(1, 2);
            }
        }
        Self { vertices, indices }
    }

    /// Adds `other`'s triangles to this mesh's.
    pub fn append(&mut self, other: &Mesh) {
        let start = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        self.indices
            .extend(other.indices.iter().map(|index| index + start));
    }

    /// The box round its vertices; a point at the origin for an empty mesh.
    pub fn bounds(&self) -> Bounds {
        let mut vertices = self.vertices.iter().map(|v| Vec3::from(v.position));
        let Some(first) = vertices.next() else {
            return Bounds {
                min: Vec3::ZERO,
                max: Vec3::ZERO,
            };
        };
        let (min, max) = vertices.fold((first, first), |(min, max), p| (min.min(p), max.max(p)));
        Bounds { min, max }
    }
}

/// A mesh on the GPU: its vertices ([`MeshVertex::layout`], vertex buffer 0) and its index.
pub struct MeshBuffers {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    sphere: Sphere,
}

impl MeshBuffers {
    /// `mesh`'s buffers on `device`, named `label`.
    pub fn new(device: &wgpu::Device, label: &str, mesh: &Mesh) -> Self {
        // A buffer can't be empty: an empty mesh keeps one vertex and one index it never draws.
        let vertices: &[MeshVertex] = if mesh.vertices.is_empty() {
            &[MeshVertex {
                position: [0.0; 3],
                normal: [0.0, 1.0, 0.0],
                uv: [0.0; 2],
                color: MeshVertex::WHITE,
            }]
        } else {
            &mesh.vertices
        };
        let indices: &[u32] = if mesh.indices.is_empty() {
            &[0]
        } else {
            &mesh.indices
        };
        Self {
            vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
            index_count: mesh.indices.len() as u32,
            sphere: mesh.bounds().sphere(),
        }
    }

    pub fn index_count(&self) -> u32 {
        self.index_count
    }

    pub fn triangle_count(&self) -> u32 {
        self.index_count / 3
    }

    /// The sphere round the mesh, in its own space: what an instance's culling moves.
    pub fn sphere(&self) -> Sphere {
        self.sphere
    }

    /// Sets the mesh's vertices as vertex buffer 0 and its index, for draws of it.
    pub fn bind(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
    }

    /// Draws `instances` of the mesh with the pipeline `pass` has set, whatever else that
    /// pipeline reads (an instance buffer at slot 1) already set. Returns the draws and the
    /// triangles, for a frame's counts (none for no instances or an empty mesh).
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        instances: std::ops::Range<u32>,
    ) -> (u32, u64) {
        if instances.is_empty() || self.index_count == 0 {
            return (0, 0);
        }
        self.bind(pass);
        let count = u64::from(instances.end - instances.start);
        pass.draw_indexed(0..self.index_count, 0, instances);
        (1, count * u64::from(self.triangle_count()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(x: f32, y: f32, z: f32) -> MeshVertex {
        MeshVertex::new([x, y, z], [0.0, 0.0, 1.0], [0.0, 0.0])
    }

    /// A unit square in XY facing +Z, two triangles sharing a diagonal.
    fn square() -> Mesh {
        Mesh::new(
            vec![
                vertex(0.0, 0.0, 0.0),
                vertex(1.0, 0.0, 0.0),
                vertex(1.0, 1.0, 0.0),
                vertex(0.0, 1.0, 0.0),
            ],
            vec![0, 1, 2, 0, 2, 3],
        )
        .unwrap()
    }

    fn facing(tri: [MeshVertex; 3]) -> Vec3 {
        let [a, b, c] = tri.map(|v| Vec3::from(v.position));
        (b - a).cross(c - a)
    }

    #[test]
    fn a_vertex_is_48_bytes_at_locations_0_to_3() {
        assert_eq!(std::mem::size_of::<MeshVertex>(), 48);
        let layout = MeshVertex::layout();
        let at: Vec<_> = layout
            .attributes
            .iter()
            .map(|a| (a.shader_location, a.offset))
            .collect();
        assert_eq!(at, [(0, 0), (1, 12), (2, 24), (3, 32)]);
    }

    #[test]
    fn an_index_must_be_whole_triangles_of_vertices_it_has() {
        let vertices = square().vertices().to_vec();
        assert_eq!(
            Mesh::new(vertices.clone(), vec![0, 1]),
            Err(MeshError::NotTriangles(2))
        );
        let error = Mesh::new(vertices, vec![0, 1, 4]).unwrap_err();
        assert_eq!(
            error,
            MeshError::OutOfRange {
                at: 2,
                index: 4,
                vertices: 4
            }
        );
        assert!(error.to_string().contains("past the mesh's 4 vertices"));
    }

    #[test]
    fn expands_to_its_triangles_in_the_index_order() {
        let mesh = square();
        assert_eq!(mesh.triangle_count(), 2);
        let plain = mesh.position_normals();
        assert_eq!(plain.len(), 6);
        assert_eq!(plain[4].position, [1.0, 1.0, 0.0]);
        let again = Mesh::from_triangles(mesh.expanded());
        assert_eq!(again.expanded(), mesh.expanded());
        assert_eq!(
            Mesh::from_triangles(vec![vertex(0.0, 0.0, 0.0); 4]).triangle_count(),
            1
        );
    }

    #[test]
    fn a_transform_moves_places_turns_normals_and_mends_a_mirrors_winding() {
        let mesh = square();
        // Stretched along X: the normal still faces +Z.
        let stretched = mesh.transformed(Mat4::from_scale(Vec3::new(3.0, 1.0, 1.0)));
        assert_eq!(stretched.vertices()[2].position, [3.0, 1.0, 0.0]);
        assert_eq!(stretched.vertices()[2].normal, [0.0, 0.0, 1.0]);
        // A slanted square, stretched across its slant: the normal stays square to the surface.
        let slanted = Mesh::new(
            vec![
                MeshVertex::new([0.0, 0.0, 0.0], [-0.70710677, 0.0, 0.70710677], [0.0; 2]),
                MeshVertex::new([1.0, 0.0, 1.0], [-0.70710677, 0.0, 0.70710677], [0.0; 2]),
                MeshVertex::new([0.0, 1.0, 0.0], [-0.70710677, 0.0, 0.70710677], [0.0; 2]),
            ],
            vec![0, 1, 2],
        )
        .unwrap()
        .transformed(Mat4::from_scale(Vec3::new(2.0, 1.0, 1.0)));
        let [tri] = slanted.triangles().collect::<Vec<_>>()[..] else {
            unreachable!()
        };
        let face = facing(tri).normalize();
        assert!(face.dot(Vec3::from(tri[0].normal)) > 0.9999, "{face}");
        // Mirrored in X: still wound counter-clockwise toward its (mirrored) normal.
        let mirrored = mesh.transformed(Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)));
        for tri in mirrored.triangles() {
            assert!(facing(tri).dot(Vec3::from(tri[0].normal)) > 0.0);
        }
    }

    #[test]
    fn appends_with_the_index_moved_and_bounds_its_vertices() {
        let mut mesh = square();
        mesh.append(&square().transformed(Mat4::from_translation(Vec3::new(2.0, 0.0, -1.0))));
        assert_eq!(mesh.vertices().len(), 8);
        assert_eq!(&mesh.indices()[6..], &[4, 5, 6, 4, 6, 7]);
        let bounds = mesh.bounds();
        assert_eq!(bounds.min, Vec3::new(0.0, 0.0, -1.0));
        assert_eq!(bounds.max, Vec3::new(3.0, 1.0, 0.0));
        let sphere = bounds.sphere();
        assert_eq!(sphere.centre, Vec3::new(1.5, 0.5, -0.5));
        for v in mesh.vertices() {
            assert!((Vec3::from(v.position) - sphere.centre).length() <= sphere.radius + 1e-6);
        }
        assert_eq!(Mesh::default().bounds().sphere().radius, 0.0);
        let tiled = square().with_uv_scale([4.0, 2.0]);
        assert!(tiled.vertices().iter().all(|v| v.uv == [0.0, 0.0]));
        let with_uv = Mesh::from_triangles(
            [MeshVertex::new([0.0; 3], [0.0, 1.0, 0.0], [0.5, 1.0])].repeat(3),
        )
        .with_uv_scale([4.0, 2.0]);
        assert_eq!(with_uv.vertices()[0].uv, [2.0, 2.0]);
        assert!(
            mesh.with_color([0.5; 4])
                .vertices()
                .iter()
                .all(|v| v.color == [0.5; 4])
        );
    }
}
