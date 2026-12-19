//! Short builders for bind-group layouts, render pipelines and compute pipelines (graphics library
//! plan, checkpoint 7; the compute builder and a dynamic uniform from sandcastle-sim's wish 1). wgpu's descriptors spell out every field, and a renderer's passes mostly differ in a few: the
//! groups they read, the vertex buffers, the targets, culling and depth. These say only those, and
//! fill the rest as nearly every pass has it (no multisampling, no stencil, no depth bias, the
//! default compilation options, a triangle list).
//!
//! ```ignore
//! let frame = LayoutBuilder::new("frame")
//!     .uniform::<FrameBlock>(0, wgpu::ShaderStages::VERTEX_FRAGMENT)
//!     .depth_array(1, wgpu::ShaderStages::FRAGMENT)
//!     .comparison_sampler(2, wgpu::ShaderStages::FRAGMENT)
//!     .build(&device);
//! let module = shader(&device, "scene", shaders::SCENE);
//! let scene = PipelineBuilder::new("scene", &module)
//!     .groups(&[&frame])
//!     .vertex("vs", &[Vertex::layout()])
//!     .fragment("fs", &[HDR_FORMAT.into()])
//!     .cull(wgpu::Face::Back)
//!     .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
//!     .build(&device);
//! ```
//!
//! Rubirium's own passes take these up as they're next touched, not all at once.

/// A shader module from finished WGSL (a crate's `shaders::` constant).
pub fn shader(device: &wgpu::Device, label: &str, wgsl: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    })
}

/// A bind-group layout, entry by entry.
#[derive(Clone, Debug)]
pub struct LayoutBuilder<'a> {
    label: &'a str,
    entries: Vec<wgpu::BindGroupLayoutEntry>,
}

impl<'a> LayoutBuilder<'a> {
    /// A layout named `label`, with no entries yet.
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            entries: Vec::new(),
        }
    }

    /// Any entry, as wgpu spells it (one the shorthands below don't cover).
    pub fn entry(mut self, entry: wgpu::BindGroupLayoutEntry) -> Self {
        self.entries.push(entry);
        self
    }

    /// Entries made elsewhere (saya-gfx's sky light's, for one), in order.
    pub fn entries(
        mut self,
        entries: impl IntoIterator<Item = wgpu::BindGroupLayoutEntry>,
    ) -> Self {
        self.entries.extend(entries);
        self
    }

    /// A uniform buffer at `binding` holding a `T`, seen by `stages`.
    pub fn uniform<T>(self, binding: u32, stages: wgpu::ShaderStages) -> Self {
        self.buffer(
            binding,
            stages,
            wgpu::BufferBindingType::Uniform,
            false,
            wgpu::BufferSize::new(std::mem::size_of::<T>() as u64),
        )
    }

    /// A uniform buffer at `binding` holding a `T` at an offset given when the group is set (a
    /// dynamic offset: `set_bind_group(i, &group, &[offset])`), so one buffer holds a `T` for each
    /// of several passes or draws, each at a multiple of the device's
    /// `min_uniform_buffer_offset_alignment` (256 on WebGPU). Seen by `stages`.
    pub fn dynamic_uniform<T>(self, binding: u32, stages: wgpu::ShaderStages) -> Self {
        self.buffer(
            binding,
            stages,
            wgpu::BufferBindingType::Uniform,
            true,
            wgpu::BufferSize::new(std::mem::size_of::<T>() as u64),
        )
    }

    /// A storage buffer at `binding`, read only or not, seen by `stages`.
    pub fn storage(self, binding: u32, stages: wgpu::ShaderStages, read_only: bool) -> Self {
        self.buffer(
            binding,
            stages,
            wgpu::BufferBindingType::Storage { read_only },
            false,
            None,
        )
    }

    fn buffer(
        self,
        binding: u32,
        stages: wgpu::ShaderStages,
        ty: wgpu::BufferBindingType,
        has_dynamic_offset: bool,
        min_binding_size: Option<wgpu::BufferSize>,
    ) -> Self {
        self.entry(wgpu::BindGroupLayoutEntry {
            binding,
            visibility: stages,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset,
                min_binding_size,
            },
            count: None,
        })
    }

    /// A texture at `binding` of `sample_type` and `dimension`, seen by `stages`.
    pub fn texture(
        self,
        binding: u32,
        stages: wgpu::ShaderStages,
        sample_type: wgpu::TextureSampleType,
        dimension: wgpu::TextureViewDimension,
    ) -> Self {
        self.entry(wgpu::BindGroupLayoutEntry {
            binding,
            visibility: stages,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: dimension,
                multisampled: false,
            },
            count: None,
        })
    }

    /// A filterable float texture at `binding` of `dimension` (a colour map, an atlas).
    pub fn float_texture(
        self,
        binding: u32,
        stages: wgpu::ShaderStages,
        dimension: wgpu::TextureViewDimension,
    ) -> Self {
        let sample_type = wgpu::TextureSampleType::Float { filterable: true };
        self.texture(binding, stages, sample_type, dimension)
    }

    /// An array of depth textures at `binding` (directional lights' shadow maps, saya-gfx's
    /// `shadow::ShadowMaps`).
    pub fn depth_array(self, binding: u32, stages: wgpu::ShaderStages) -> Self {
        self.texture(
            binding,
            stages,
            wgpu::TextureSampleType::Depth,
            wgpu::TextureViewDimension::D2Array,
        )
    }

    /// A sampler at `binding` of `kind`.
    pub fn sampler(
        self,
        binding: u32,
        stages: wgpu::ShaderStages,
        kind: wgpu::SamplerBindingType,
    ) -> Self {
        self.entry(wgpu::BindGroupLayoutEntry {
            binding,
            visibility: stages,
            ty: wgpu::BindingType::Sampler(kind),
            count: None,
        })
    }

    /// A comparison sampler at `binding`, as a shadow map is read with.
    pub fn comparison_sampler(self, binding: u32, stages: wgpu::ShaderStages) -> Self {
        self.sampler(binding, stages, wgpu::SamplerBindingType::Comparison)
    }

    /// Its entries so far, in order.
    pub fn as_entries(&self) -> &[wgpu::BindGroupLayoutEntry] {
        &self.entries
    }

    /// The layout on `device`.
    pub fn build(&self, device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(self.label),
            entries: &self.entries,
        })
    }
}

/// A render pipeline from one shader module: its groups, its vertex entry point and buffers, its
/// fragment entry point and targets (none for a depth-only pass), culling, topology, depth, and
/// the samples a pixel of its targets holds.
#[derive(Clone, Debug)]
pub struct PipelineBuilder<'a> {
    label: &'a str,
    module: &'a wgpu::ShaderModule,
    groups: Vec<&'a wgpu::BindGroupLayout>,
    vertex: &'a str,
    buffers: Vec<wgpu::VertexBufferLayout<'a>>,
    fragment: Option<(&'a str, Vec<Option<wgpu::ColorTargetState>>)>,
    primitive: wgpu::PrimitiveState,
    depth: Option<wgpu::DepthStencilState>,
    samples: u32,
}

impl<'a> PipelineBuilder<'a> {
    /// A pipeline named `label` from `module`: its vertex entry point `vs`, no vertex buffers, no
    /// fragment stage, no groups, a triangle list with nothing culled, and no depth.
    pub fn new(label: &'a str, module: &'a wgpu::ShaderModule) -> Self {
        Self {
            label,
            module,
            groups: Vec::new(),
            vertex: "vs",
            buffers: Vec::new(),
            fragment: None,
            primitive: wgpu::PrimitiveState::default(),
            depth: None,
            samples: 1,
        }
    }

    /// The bind-group layouts it reads, group 0 first.
    pub fn groups(mut self, groups: &[&'a wgpu::BindGroupLayout]) -> Self {
        self.groups = groups.to_vec();
        self
    }

    /// Its vertex entry point and the vertex buffers it reads, slot 0 first.
    pub fn vertex(mut self, entry: &'a str, buffers: &[wgpu::VertexBufferLayout<'a>]) -> Self {
        self.vertex = entry;
        self.buffers = buffers.to_vec();
        self
    }

    /// Its fragment entry point and the targets it writes, location 0 first.
    pub fn fragment(mut self, entry: &'a str, targets: &[wgpu::ColorTargetState]) -> Self {
        self.fragment = Some((entry, targets.iter().cloned().map(Some).collect()));
        self
    }

    /// Culls the triangles that face `face` (a closed shape's back faces).
    pub fn cull(mut self, face: wgpu::Face) -> Self {
        self.primitive.cull_mode = Some(face);
        self
    }

    /// Takes triangles wound `front` as facing the camera (counter-clockwise unless told). A
    /// mirroring transform winds its mesh the other way, so its copies are drawn by a pipeline
    /// with a clockwise front (the additions plan, checkpoint 4; [`crate::instances`]).
    pub fn front_face(mut self, front: wgpu::FrontFace) -> Self {
        self.primitive.front_face = front;
        self
    }

    /// Draws `topology` (a triangle strip for a sprite's four corners).
    pub fn topology(mut self, topology: wgpu::PrimitiveTopology) -> Self {
        self.primitive.topology = topology;
        self
    }

    /// Tests depth against a `format` target with `compare`, writing it or not.
    pub fn depth(
        mut self,
        format: wgpu::TextureFormat,
        write: bool,
        compare: wgpu::CompareFunction,
    ) -> Self {
        self.depth = Some(wgpu::DepthStencilState {
            format,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        });
        self
    }

    /// Draws into targets of `count` samples a pixel (1 unless told): a multisampled scene's
    /// ([`crate::target::SceneTargets::samples`]; the additions plan, checkpoint 8). Every
    /// pipeline in a pass takes its targets' count.
    pub fn samples(mut self, count: u32) -> Self {
        self.samples = count.max(1);
        self
    }

    /// The pipeline on `device`, with a layout of its groups.
    pub fn build(&self, device: &wgpu::Device) -> wgpu::RenderPipeline {
        let groups: Vec<Option<&wgpu::BindGroupLayout>> =
            self.groups.iter().map(|group| Some(*group)).collect();
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(self.label),
            bind_group_layouts: &groups,
            immediate_size: 0,
        });
        let buffers: Vec<Option<wgpu::VertexBufferLayout<'_>>> =
            self.buffers.iter().cloned().map(Some).collect();
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(self.label),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: self.module,
                entry_point: Some(self.vertex),
                buffers: &buffers,
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: self
                .fragment
                .as_ref()
                .map(|(entry, targets)| wgpu::FragmentState {
                    module: self.module,
                    entry_point: Some(entry),
                    targets,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
            primitive: self.primitive,
            depth_stencil: self.depth.clone(),
            multisample: wgpu::MultisampleState {
                count: self.samples,
                ..wgpu::MultisampleState::default()
            },
            multiview_mask: None,
            cache: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_lists_its_entries_as_wgpu_spells_them() {
        let layout = LayoutBuilder::new("frame")
            .uniform::<[f32; 16]>(0, wgpu::ShaderStages::VERTEX_FRAGMENT)
            .depth_array(1, wgpu::ShaderStages::FRAGMENT)
            .comparison_sampler(2, wgpu::ShaderStages::FRAGMENT)
            .float_texture(
                3,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::TextureViewDimension::Cube,
            )
            .storage(4, wgpu::ShaderStages::VERTEX, true);
        let entries = layout.as_entries();
        assert_eq!(entries.len(), 5);
        assert_eq!(
            entries[0].ty,
            wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(64),
            }
        );
        assert_eq!(
            entries[1].ty,
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Depth,
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            }
        );
        assert_eq!(
            entries[2].ty,
            wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)
        );
        assert_eq!(
            entries.iter().map(|e| e.binding).collect::<Vec<_>>(),
            vec![0, 1, 2, 3, 4]
        );
        assert_eq!(entries[4].visibility, wgpu::ShaderStages::VERTEX);
    }
}

/// A compute pipeline from one shader module: its groups and its entry point (sandcastle-sim's
/// wish 1: its eight pipelines were written by hand, as saya's sky light's one was).
#[derive(Clone, Debug)]
pub struct ComputePipelineBuilder<'a> {
    label: &'a str,
    module: &'a wgpu::ShaderModule,
    groups: Vec<&'a wgpu::BindGroupLayout>,
    entry: &'a str,
}

impl<'a> ComputePipelineBuilder<'a> {
    /// A pipeline named `label` from `module`: its entry point `main`, no groups.
    pub fn new(label: &'a str, module: &'a wgpu::ShaderModule) -> Self {
        Self {
            label,
            module,
            groups: Vec::new(),
            entry: "main",
        }
    }

    /// The bind-group layouts it reads, group 0 first.
    pub fn groups(mut self, groups: &[&'a wgpu::BindGroupLayout]) -> Self {
        self.groups = groups.to_vec();
        self
    }

    /// Its entry point (`@compute` function), `main` unless told.
    pub fn entry(mut self, entry: &'a str) -> Self {
        self.entry = entry;
        self
    }

    /// The pipeline on `device`, with a layout of its groups.
    pub fn build(&self, device: &wgpu::Device) -> wgpu::ComputePipeline {
        let groups: Vec<Option<&wgpu::BindGroupLayout>> =
            self.groups.iter().map(|group| Some(*group)).collect();
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(self.label),
            bind_group_layouts: &groups,
            immediate_size: 0,
        });
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(self.label),
            layout: Some(&layout),
            module: self.module,
            entry_point: Some(self.entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    }
}
