//! Post-processing passes on wgpu (wgpu renderer plan, W20), ported from three.js's so the lab's
//! looks keep their meaning. Each takes textures (and later camera matrices) and nothing else:
//! nothing here knows about Rubirium's cube, and a boundary test keeps it that way.
//!
//! The output pass (checkpoint 3) tone maps the scene's linear HDR light with AgX for the screen.
//! Before it (checkpoint 10, [`post`]): ambient occlusion, bloom round what glows, TRAA and depth
//! of field.

pub mod grade;
pub mod post;

pub mod shaders {
    //! The passes' shaders as finished WGSL, joined by `build.rs` from `shaders/`.
    include!(concat!(env!("OUT_DIR"), "/shaders.rs"));
}

/// The format the scene's light is drawn in before the output pass: half floats, so light far
/// brighter than 1 (the sun's disc, a highlight) keeps its value until AgX rolls it off.
pub const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// The output pass's numbers. Its WGSL twin is `Output` in shaders/output.wesl.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct OutputUniform {
    /// x: the exposure; y: the drawing's width over its height.
    settings: [f32; 4],
    /// The spotlight ([`Spotlight`]): xy its centre, z its radius, w its amount.
    spotlight: [f32; 4],
}

/// A spotlight on the screen (graphics library plan, checkpoint 7; it was `Dim`): everything
/// outside a circle round a point darkens, to draw the eye to it. `centre` is 0 to 1 from the top
/// left; `radius` is a share of the view's height (the darkening is whole at 1.8 times it);
/// `amount` (0 to 1) eases it in and out. Rubirium's inspect mode puts it round the inspected
/// face.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spotlight {
    pub centre: [f32; 2],
    pub radius: f32,
    pub amount: f32,
}

/// Tone maps an HDR texture onto a target: one draw of one triangle.
pub struct OutputPass {
    /// Its own handles on the GPU (wgpu's are cheap clones), to write its numbers and bind the
    /// texture it reads each frame.
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    /// A pipeline for each format it writes (the screen's, a capture's), all built at start-up.
    pipelines: Vec<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    /// The formats it writes, for the graded pipelines made the first time a grade is set.
    formats: Vec<wgpu::TextureFormat>,
    /// The grade's table and sampler (group 1), and its pipelines, one for each format
    /// (checkpoint 13): made only once a grade is set, so a frame with none builds nothing more.
    grade_layout: wgpu::BindGroupLayout,
    graded: Vec<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    /// The grade drawn now, and its table's group.
    grade: Option<(grade::Grade, wgpu::BindGroup)>,
    /// The bind groups for the textures it has tone mapped lately (the scene, the beauty, TRAA's
    /// two histories, depth of field's composite), by view: a frame takes one of a few, and a new
    /// group each frame was garbage for the browser to collect.
    groups: std::cell::RefCell<Vec<(wgpu::TextureView, wgpu::BindGroup)>>,
}

/// How many bind groups the output pass keeps: more than a frame ever cycles through. Past it
/// (targets made again at a new size), it starts afresh.
const OUTPUT_GROUPS: usize = 8;

impl OutputPass {
    /// Builds the pass's pipelines for every format in `formats`.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        formats: &[wgpu::TextureFormat],
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("output"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("output"),
            size: std::mem::size_of::<OutputUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("output"),
            source: wgpu::ShaderSource::Wgsl(shaders::OUTPUT.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("output"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipelines = formats
            .iter()
            .map(|&format| {
                let pipeline = output_pipeline(device, &pipeline_layout, &module, "fs", format);
                (format, pipeline)
            })
            .collect();
        let grade_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("grade"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        Self {
            device: device.clone(),
            queue: queue.clone(),
            layout,
            uniform,
            pipelines,
            formats: formats.to_vec(),
            grade_layout,
            graded: Vec::new(),
            grade: None,
            groups: std::cell::RefCell::new(Vec::new()),
        }
    }

    /// Grades every frame after tone mapping with `grade` (the tier's `post.grading`, where the
    /// style keeps it), or stops grading (`None`). The graded pipelines are made the first time.
    pub fn set_grade(&mut self, grade: Option<grade::Grade>) {
        if self.grade.as_ref().map(|(g, _)| *g) == grade {
            return;
        }
        let Some(grade) = grade else {
            self.grade = None;
            return;
        };
        if self.graded.is_empty() {
            let module = self
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("output, graded"),
                    source: wgpu::ShaderSource::Wgsl(shaders::OUTPUT_GRADED.into()),
                });
            let layout = self
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("output, graded"),
                    bind_group_layouts: &[Some(&self.layout), Some(&self.grade_layout)],
                    immediate_size: 0,
                });
            self.graded = self
                .formats
                .iter()
                .map(|&format| {
                    let pipeline =
                        output_pipeline(&self.device, &layout, &module, "fs_graded", format);
                    (format, pipeline)
                })
                .collect();
        }
        let size = grade::GRADE_SIZE;
        let extent = wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: size,
        };
        let table = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("grade"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            // Display values, read as plain numbers (three's table is `NoColorSpace`-free RGBA8).
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &table,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &grade::grade_table(&grade, size),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size * 4),
                rows_per_image: Some(size),
            },
            extent,
        );
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("grade"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let view = table.create_view(&wgpu::TextureViewDescriptor::default());
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("grade"),
            layout: &self.grade_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        self.grade = Some((grade, group));
    }

    /// How many pipelines it built.
    pub fn pipeline_count(&self) -> usize {
        self.pipelines.len() + self.graded.len()
    }

    /// Tone maps `scene` (an [`HDR_FORMAT`] view the size of `target`, `size` pixels) onto
    /// `target`, which is `format`, at `exposure` (1 leaves the light as it is), darkened round
    /// a `spotlight` if one is on, its pass stamped with `timestamp_writes` for the frame's GPU
    /// time.
    /// Returns the draws it recorded.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        scene: &wgpu::TextureView,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        exposure: f32,
        spotlight: Option<Spotlight>,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> u32 {
        // Graded where a grade is set, plain otherwise.
        let graded = self.grade.as_ref().and_then(|(_, group)| {
            self.graded
                .iter()
                .find(|(f, _)| *f == format)
                .map(|(_, pipeline)| (pipeline, group))
        });
        let Some((pipeline, grade_group)) = graded.map(|(p, g)| (p, Some(g))).or_else(|| {
            self.pipelines
                .iter()
                .find(|(f, _)| *f == format)
                .map(|(_, p)| (p, None))
        }) else {
            return 0;
        };
        self.queue.write_buffer(
            &self.uniform,
            0,
            bytemuck::bytes_of(&OutputUniform {
                settings: [exposure, size.0 as f32 / size.1.max(1) as f32, 0.0, 0.0],
                spotlight: spotlight
                    .map_or([0.0; 4], |s| [s.centre[0], s.centre[1], s.radius, s.amount]),
            }),
        );
        let mut groups = self.groups.borrow_mut();
        let index = match groups.iter().position(|(view, _)| view == scene) {
            Some(index) => index,
            None => {
                if groups.len() >= OUTPUT_GROUPS {
                    groups.clear();
                }
                let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("output"),
                    layout: &self.layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(scene),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: self.uniform.as_entire_binding(),
                        },
                    ],
                });
                groups.push((scene.clone(), group));
                groups.len() - 1
            }
        };
        let group = &groups[index].1;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("output"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        if let Some(grade_group) = grade_group {
            pass.set_bind_group(1, grade_group, &[]);
        }
        pass.draw(0..3, 0..1);
        1
    }
}

/// One of the output pass's pipelines: one triangle, writing `format`, its fragment stage
/// `entry` (`fs`, or `fs_graded` with the grade).
fn output_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    entry: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("output"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(entry),
            targets: &[Some(format.into())],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}
