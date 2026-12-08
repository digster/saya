//! Textures a frame draws into besides the screen: the depth format every pass uses, a plain
//! depth buffer, and a scene's targets with their copies ([`SceneTargets`]).

/// The depth format every pass uses: 32-bit float, filterable nowhere but supported everywhere
/// (WebGPU, Metal, Vulkan), and precise enough that a cube a few units across needs no tricks.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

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
/// Its textures are destroyed when it's dropped (a resize, or a capture of another size,
/// replacing it), because a browser otherwise keeps a dropped texture until its garbage collector
/// runs.
#[derive(Debug)]
pub struct SceneTargets {
    color_texture: wgpu::Texture,
    color: wgpu::TextureView,
    depth_texture: wgpu::Texture,
    depth: wgpu::TextureView,
    /// The light's and the depth's copies and their group, when asked for.
    copies: Option<Copies>,
    size: (u32, u32),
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
    /// `color_format`; with copies, bound through `copies_layout` (from [`Self::copies_layout`]),
    /// where it's given.
    pub fn new(
        device: &wgpu::Device,
        size: (u32, u32),
        color_format: wgpu::TextureFormat,
        copies_layout: Option<&wgpu::BindGroupLayout>,
    ) -> Self {
        let size = (size.0.max(1), size.1.max(1));
        let texture = |label: &str, format: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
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
        Self {
            color: view(&color_texture),
            color_texture,
            depth: view(&depth_texture),
            depth_texture,
            copies,
            size,
        }
    }

    /// The scene's light, to draw into and read from.
    pub fn color(&self) -> &wgpu::TextureView {
        &self.color
    }

    pub fn color_texture(&self) -> &wgpu::Texture {
        &self.color_texture
    }

    /// The scene's depth, to draw into and read from.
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
    /// without copies).
    pub fn copy(&self, encoder: &mut wgpu::CommandEncoder) {
        let Some(copies) = &self.copies else {
            return;
        };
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
        if let Some(copies) = &self.copies {
            copies.color.destroy();
            copies.depth.destroy();
        }
    }
}
