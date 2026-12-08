//! Textures a frame draws into besides the screen: the depth format every pass uses, a plain
//! depth buffer, and a scene's targets with their copies ([`SceneTargets`]), drawn at one sample a
//! pixel or, since the additions plan's checkpoint 8, at [`MULTISAMPLES`] (MSAA), their depth
//! resolved by [`DepthResolve`].

use crate::pipeline::{LayoutBuilder, PipelineBuilder, shader};

/// The depth format every pass uses: 32-bit float, filterable nowhere but supported everywhere
/// (WebGPU, Metal, Vulkan), and precise enough that a cube a few units across needs no tricks.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The samples a pixel of a multisampled scene holds: 4, the one count above 1 that WebGPU
/// promises for every format that can be multisampled (the scene's light, `rgba16float`, and
/// [`DEPTH_FORMAT`] among them).
pub const MULTISAMPLES: u32 = 4;

/// A depth buffer `width` × `height` (each at least 1), ready to attach to a render pass.
pub fn depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

/// What a frame draws its scene into besides the screen (graphics library plan, checkpoint 1;
/// moved here from Rubirium's renderer): the scene's light and its depth, and, where a renderer
/// asks for them, a copy of each that see-through surfaces read (three's viewport textures: the
/// scene drawn so far, before what's see-through over it, and its depth).
///
/// The light is drawn in a format the caller names: a float format (`rgba16float`) keeps light
/// brighter than 1 until the output pass tone maps it. Both it and the depth can be read by a
/// later pass (post-processing reads them), and both can be copied out. With copies,
/// [`SceneTargets::copy`] takes them mid-frame, after the opaque scene, into textures
/// [`SceneTargets::copies`] binds as a group of [`SceneTargets::copies_layout`]'s shape.
///
/// Made [`SceneTargets::multisampled`] (the additions plan, checkpoint 8), the scene is drawn at
/// [`MULTISAMPLES`] samples a pixel, so an edge's pixels blend what each side covers (MSAA), with
/// no frame before it as TRAA needs. A pass draws into [`SceneTargets::color_attachment`] and
/// [`SceneTargets::depth_attachment`], and its pipelines take [`SceneTargets::samples`]; the light
/// is resolved to one sample a pixel as the pass ends, and the depth by
/// [`SceneTargets::resolve_depth`] after it. What reads them afterwards ([`SceneTargets::color`],
/// [`SceneTargets::depth_texture`], the copies) reads one sample a pixel either way.
///
/// Its textures are destroyed when it's dropped (a resize, or a capture of another size,
/// replacing it), because a browser otherwise keeps a dropped texture until its garbage collector
/// runs.
#[derive(Debug)]
pub struct SceneTargets {
    /// The light and the depth at one sample a pixel: drawn into directly, or resolved into from
    /// the multisampled ones.
    color_texture: wgpu::Texture,
    color: wgpu::TextureView,
    depth_texture: wgpu::Texture,
    depth: wgpu::TextureView,
    /// The light's and the depth's copies and their group, when asked for.
    copies: Option<Copies>,
    /// What's drawn into at several samples a pixel, when multisampled.
    multisampled: Option<Multisampled>,
    size: (u32, u32),
}

/// A multisampled scene's light and depth, and what resolves its depth.
#[derive(Debug)]
struct Multisampled {
    color_texture: wgpu::Texture,
    color: wgpu::TextureView,
    depth_texture: wgpu::Texture,
    depth: wgpu::TextureView,
    resolve: wgpu::RenderPipeline,
    resolve_group: wgpu::BindGroup,
}

/// What resolves a multisampled scene's depth to one sample a pixel (the additions plan,
/// checkpoint 8): a pass of saya-gfx's `depth_resolve` shader, writing each pixel's first sample
/// as its depth. WebGPU resolves colour in the pass that draws it, but not depth. Made once, and
/// handed to each [`SceneTargets::multisampled`].
#[derive(Debug)]
pub struct DepthResolve {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
}

impl DepthResolve {
    /// Its layout (the multisampled depth, read sample by sample) and its pipeline, on `device`.
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = LayoutBuilder::new("depth resolve")
            .entry(wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: true,
                },
                count: None,
            })
            .build(device);
        let module = shader(device, "depth resolve", crate::shaders::DEPTH_RESOLVE);
        // Every pixel is written, whatever was there: the test always passes.
        let pipeline = PipelineBuilder::new("depth resolve", &module)
            .groups(&[&layout])
            .fragment("fs", &[])
            .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Always)
            .build(device);
        Self { layout, pipeline }
    }
}

/// A scene's copies: its light and its depth as they were mid-frame, and their group.
#[derive(Debug)]
struct Copies {
    color: wgpu::Texture,
    depth: wgpu::Texture,
    group: wgpu::BindGroup,
}

impl SceneTargets {
    /// The copies' bind group layout: the light (read texel by texel, as three loads its viewport
    /// texture: unfiltered) at binding 0 and the depth at binding 1, both in the fragment stage.
    pub fn copies_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        let texture =
            |binding: u32, sample_type: wgpu::TextureSampleType| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            };
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene copies"),
            entries: &[
                texture(0, wgpu::TextureSampleType::Float { filterable: false }),
                texture(1, wgpu::TextureSampleType::Depth),
            ],
        })
    }

    /// The targets for a drawing of `size` pixels (each at least 1), the light in
    /// `color_format`, at one sample a pixel; with copies, bound through `copies_layout` (from
    /// [`Self::copies_layout`]), where it's given.
    pub fn new(
        device: &wgpu::Device,
        size: (u32, u32),
        color_format: wgpu::TextureFormat,
        copies_layout: Option<&wgpu::BindGroupLayout>,
    ) -> Self {
        Self::made(device, size, color_format, copies_layout, None)
    }

    /// The targets as [`Self::new`] makes them, drawn at [`MULTISAMPLES`] samples a pixel (MSAA;
    /// the additions plan, checkpoint 8), their depth resolved by `resolve`.
    pub fn multisampled(
        device: &wgpu::Device,
        size: (u32, u32),
        color_format: wgpu::TextureFormat,
        copies_layout: Option<&wgpu::BindGroupLayout>,
        resolve: &DepthResolve,
    ) -> Self {
        Self::made(device, size, color_format, copies_layout, Some(resolve))
    }

    fn made(
        device: &wgpu::Device,
        size: (u32, u32),
        color_format: wgpu::TextureFormat,
        copies_layout: Option<&wgpu::BindGroupLayout>,
        resolve: Option<&DepthResolve>,
    ) -> Self {
        let size = (size.0.max(1), size.1.max(1));
        let sampled =
            |label: &str, format: wgpu::TextureFormat, usage: wgpu::TextureUsages, samples: u32| {
                device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size.0,
                        height: size.1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
            };
        let texture = |label: &str, format: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
            sampled(label, format, usage, 1)
        };
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
        let copy = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        let color_texture = texture(
            "scene light",
            color_format,
            attachment | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        // A later pass (post-processing) reads the depth too.
        let depth_texture = texture(
            "depth",
            DEPTH_FORMAT,
            attachment | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let copies = copies_layout.map(|layout| {
            let color = texture("scene light, copied", color_format, copy);
            let depth = texture("depth, copied", DEPTH_FORMAT, copy);
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("scene copies"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view(&color)),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view(&depth)),
                    },
                ],
            });
            Copies {
                color,
                depth,
                group,
            }
        });
        // Multisampled: the scene is drawn into these, its light resolved into the light above
        // as each pass ends, its depth by `resolve_depth`, which reads the samples one by one.
        let multisampled = resolve.map(|resolve| {
            let color_texture = sampled(
                "scene light, multisampled",
                color_format,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
                MULTISAMPLES,
            );
            let depth_texture = sampled(
                "depth, multisampled",
                DEPTH_FORMAT,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                MULTISAMPLES,
            );
            let depth = view(&depth_texture);
            let resolve_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("depth resolve"),
                layout: &resolve.layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&depth),
                }],
            });
            Multisampled {
                color: view(&color_texture),
                color_texture,
                depth,
                depth_texture,
                resolve: resolve.pipeline.clone(),
                resolve_group,
            }
        });
        Self {
            color: view(&color_texture),
            color_texture,
            depth: view(&depth_texture),
            depth_texture,
            copies,
            multisampled,
            size,
        }
    }

    /// The samples a pixel the scene is drawn at: 1, or [`MULTISAMPLES`] where it's
    /// multisampled. The pipelines that draw it take this count
    /// ([`PipelineBuilder::samples`]).
    pub fn samples(&self) -> u32 {
        if self.multisampled.is_some() {
            MULTISAMPLES
        } else {
            1
        }
    }

    /// The scene's light as a pass draws into it, loaded as `load` and kept: the light itself,
    /// or where it's multisampled, its samples, resolved into the light as the pass ends.
    pub fn color_attachment(
        &self,
        load: wgpu::LoadOp<wgpu::Color>,
    ) -> wgpu::RenderPassColorAttachment<'_> {
        let (view, resolve_target) = match &self.multisampled {
            Some(multisampled) => (&multisampled.color, Some(&self.color)),
            None => (&self.color, None),
        };
        wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        }
    }

    /// The scene's depth as a pass draws into it, loaded as `load` and kept: the depth itself,
    /// or its samples where it's multisampled ([`Self::resolve_depth`] resolves them).
    pub fn depth_attachment(
        &self,
        load: wgpu::LoadOp<f32>,
    ) -> wgpu::RenderPassDepthStencilAttachment<'_> {
        wgpu::RenderPassDepthStencilAttachment {
            view: self
                .multisampled
                .as_ref()
                .map_or(&self.depth, |multisampled| &multisampled.depth),
            depth_ops: Some(wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }
    }

    /// Where the scene is multisampled, resolves its depth to one sample a pixel (each pixel's
    /// first), for what reads [`Self::depth_texture`] after it; nothing otherwise. Call it after
    /// the passes that draw the scene and before those that read its depth.
    pub fn resolve_depth(&self, encoder: &mut wgpu::CommandEncoder) {
        let Some(multisampled) = &self.multisampled else {
            return;
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("depth resolve"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&multisampled.resolve);
        pass.set_bind_group(0, &multisampled.resolve_group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// The scene's light at one sample a pixel, to read from, and to draw into where it isn't
    /// multisampled ([`Self::color_attachment`] draws into either).
    pub fn color(&self) -> &wgpu::TextureView {
        &self.color
    }

    pub fn color_texture(&self) -> &wgpu::Texture {
        &self.color_texture
    }

    /// The scene's depth at one sample a pixel, to read from, and to draw into where it isn't
    /// multisampled ([`Self::depth_attachment`] draws into either).
    pub fn depth(&self) -> &wgpu::TextureView {
        &self.depth
    }

    pub fn depth_texture(&self) -> &wgpu::Texture {
        &self.depth_texture
    }

    /// The copies' textures, the light's then the depth's, if the targets have copies.
    pub fn copy_textures(&self) -> Option<[&wgpu::Texture; 2]> {
        self.copies.as_ref().map(|c| [&c.color, &c.depth])
    }

    /// The copies, bound as a group of [`Self::copies_layout`]'s shape, if the targets have them.
    pub fn copies(&self) -> Option<&wgpu::BindGroup> {
        self.copies.as_ref().map(|c| &c.group)
    }

    /// The drawing's size in pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Copies the scene drawn so far, its light and its depth, for what reads them (nothing,
    /// without copies). Where it's multisampled, its depth is resolved first.
    pub fn copy(&self, encoder: &mut wgpu::CommandEncoder) {
        let Some(copies) = &self.copies else {
            return;
        };
        self.resolve_depth(encoder);
        let extent = wgpu::Extent3d {
            width: self.size.0,
            height: self.size.1,
            depth_or_array_layers: 1,
        };
        encoder.copy_texture_to_texture(
            self.color_texture.as_image_copy(),
            copies.color.as_image_copy(),
            extent,
        );
        encoder.copy_texture_to_texture(
            self.depth_texture.as_image_copy(),
            copies.depth.as_image_copy(),
            extent,
        );
    }
}

impl Drop for SceneTargets {
    /// Frees the textures at once: in a browser a dropped texture otherwise lives until the
    /// page's garbage collector takes it.
    fn drop(&mut self) {
        self.color_texture.destroy();
        self.depth_texture.destroy();
        if let Some(multisampled) = &self.multisampled {
            multisampled.color_texture.destroy();
            multisampled.depth_texture.destroy();
        }
        if let Some(copies) = &self.copies {
            copies.color.destroy();
            copies.depth.destroy();
        }
    }
}
