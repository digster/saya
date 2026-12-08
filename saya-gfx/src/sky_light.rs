//! A sky's light on a scene (graphics library plan, checkpoint 2; moved here from Rubirium's
//! renderer, where the day sky lights the cube): three.js's `scene.environment`, which lights
//! every standard surface from all round, as diffuse light and as blurred reflections.
//!
//! Nine numbers sum up the diffuse light (the sky's irradiance as spherical harmonics, in place of
//! three's roughest PMREM level), and the sky's own cube map with a box-filtered mip chain gives
//! the reflections (in place of three's GGX-filtered PMREM). Both are made once, when a sky is
//! painted ([`SkyLight::prepare`]); until then a black placeholder is bound and a renderer passes
//! a strength of 0. The shaders' side is saya-wgsl's `sky_light` (`sh_irradiance`,
//! `sky_diffuse`, `sky_specular`); the sum is `shaders/irradiance.wesl`.

use wgpu::util::DeviceExt;

use crate::mips::Mips;
use crate::shaders;

/// The bytes of the nine coefficients (each an RGB in a vec4).
const COEFFICIENTS_SIZE: u64 = 9 * 16;
/// The irradiance is summed over this level's faces: 32 × 32 of a 1024 map, plenty for light
/// that varies as slowly as the second band can show.
const SUM_SIZE: u32 = 32;

/// A sky's light, ready to bind: its cube map with a mip chain, a sampler, and the nine numbers.
#[derive(Debug)]
pub struct SkyLight {
    /// A black 1 × 1 cube map bound until a sky is prepared.
    placeholder: wgpu::Texture,
    sampler: wgpu::Sampler,
    coefficients: wgpu::Buffer,
    sum: wgpu::ComputePipeline,
    sum_layout: wgpu::BindGroupLayout,
    mips: Mips,
    /// The sky's map, once prepared (all its levels, seen as a cube).
    map: Option<wgpu::TextureView>,
}

impl SkyLight {
    /// Its own texture, the black placeholder, for a census (the sky's map is the caller's).
    pub fn placeholder(&self) -> &wgpu::Texture {
        &self.placeholder
    }

    /// Forgets the sky's map (a new sky was painted): the placeholder is bound until the new one
    /// is prepared.
    pub fn reset(&mut self) {
        self.map = None;
    }

    /// The sky light for maps of `format` (a float format, filterable and renderable: the mip
    /// chain is drawn into it).
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let placeholder = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("no environment"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 6,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::Cube),
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("environment"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let coefficients = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("environment irradiance"),
            contents: &[0; COEFFICIENTS_SIZE as usize],
            usage: wgpu::BufferUsages::STORAGE,
        });
        let sum_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("environment sum"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(COEFFICIENTS_SIZE),
                    },
                    count: None,
                },
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("environment sum"),
            source: wgpu::ShaderSource::Wgsl(shaders::IRRADIANCE.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("environment sum"),
            bind_group_layouts: &[Some(&sum_layout)],
            immediate_size: 0,
        });
        let sum = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("environment sum"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self {
            placeholder,
            sampler,
            coefficients,
            sum,
            sum_layout,
            mips: Mips::new(device, format),
            map: None,
        }
    }

    /// A group layout's entries for the sky light, at bindings `first` to `first + 2` (the map,
    /// its sampler, the nine numbers), for the fragment stage.
    pub fn layout_entries(first: u32) -> [wgpu::BindGroupLayoutEntry; 3] {
        let fragment = wgpu::ShaderStages::FRAGMENT;
        [
            wgpu::BindGroupLayoutEntry {
                binding: first,
                visibility: fragment,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::Cube,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: first + 1,
                visibility: fragment,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: first + 2,
                visibility: fragment,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(COEFFICIENTS_SIZE),
                },
                count: None,
            },
        ]
    }

    /// The map bound now: the sky's once prepared, else the black placeholder.
    pub fn map_view(&self) -> wgpu::TextureView {
        self.map.clone().unwrap_or_else(|| {
            self.placeholder.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::Cube),
                ..wgpu::TextureViewDescriptor::default()
            })
        })
    }

    /// A group's entries for the sky light at bindings `first` to `first + 2`, as
    /// [`Self::layout_entries`] laid them out; `map` the view [`Self::map_view`] gave.
    pub fn group_entries<'a>(
        &'a self,
        map: &'a wgpu::TextureView,
        first: u32,
    ) -> [wgpu::BindGroupEntry<'a>; 3] {
        [
            wgpu::BindGroupEntry {
                binding: first,
                resource: wgpu::BindingResource::TextureView(map),
            },
            wgpu::BindGroupEntry {
                binding: first + 1,
                resource: wgpu::BindingResource::Sampler(&self.sampler),
            },
            wgpu::BindGroupEntry {
                binding: first + 2,
                resource: self.coefficients.as_entire_binding(),
            },
        ]
    }

    /// Whether a sky has been prepared to light the scene.
    pub fn ready(&self) -> bool {
        self.map.is_some()
    }

    /// Prepares a sky's `texture` (6 layers of `levels` mips, its first level painted, in this
    /// sky light's format, usable as a render attachment and a texture): makes its mip chain and
    /// sums its irradiance into the nine numbers. Groups made with [`Self::group_entries`] must
    /// then be made again to bind it.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        texture: &wgpu::Texture,
        levels: u32,
    ) {
        let level_view = |layer: u32, level: u32| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: layer,
                array_layer_count: Some(1),
                base_mip_level: level,
                mip_level_count: Some(1),
                ..wgpu::TextureViewDescriptor::default()
            })
        };
        for layer in 0..6 {
            for level in 1..levels {
                self.mips.blit(
                    device,
                    encoder,
                    &level_view(layer, level - 1),
                    &level_view(layer, level),
                );
            }
        }
        // The sum reads the level 32 texels across (or the last, for a small map).
        let size = texture.width();
        let sum_level = (size / SUM_SIZE).max(1).ilog2().min(levels - 1);
        let faces = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            base_mip_level: sum_level,
            mip_level_count: Some(1),
            ..wgpu::TextureViewDescriptor::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("environment sum"),
            layout: &self.sum_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&faces),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.coefficients.as_entire_binding(),
                },
            ],
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("environment sum"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.sum);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
        drop(pass);
        self.map = Some(texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..wgpu::TextureViewDescriptor::default()
        }));
    }
}
