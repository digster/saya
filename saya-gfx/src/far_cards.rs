//! Far cards (moved from Rubirium's renderer, graphics library plan, checkpoint 5; three.js's
//! impostors, as the lab made them): a model baked once into an atlas of 8 × 8 pictures of it
//! seen from over the upper hemisphere (hemi-octahedral), its colour and its normal; far away it
//! is then one card facing the camera, showing the picture nearest the way it's seen from.
//!
//! The map and the bounds are pure and tested here, and their shader twins are saya-wgsl's
//! `far_cards` module. [`FarCards::bake`] draws every frame of each model in one instanced draw
//! into its layer of two 2D-array textures (colour, normal), with the project's own bake
//! pipeline, then makes their mips (each level a 2×2 linear blit of the one before). The
//! pipeline's bind group 0 is [`FarCards::bake_layout`]'s (the model's sphere and layer, a
//! [`CardModel`]), it writes two [`ATLAS_FORMAT`] targets with a [`crate::target::DEPTH_FORMAT`]
//! depth, and it draws a frame from `instance_index` (0 to [`FRAMES`]² − 1); the cards are drawn
//! with a group of [`FarCards::card_layout`]'s.

use bytemuck::{Pod, Zeroable};

/// Frames per side of an atlas: 8 × 8 directions over the upper hemisphere.
pub const FRAMES: u32 = 8;
/// Texels per side of a frame: each atlas is 512².
pub const FRAME_TEXELS: u32 = 64;
/// An atlas's side, in texels.
pub const ATLAS_SIDE: u32 = FRAMES * FRAME_TEXELS;
/// The atlas's mip levels, down to one texel.
pub const MIP_LEVELS: u32 = ATLAS_SIDE.ilog2() + 1;
/// The atlases' format: eight bits a channel (half floats cost 40 MB in Rubirium's lab for nothing
/// that showed).
pub const ATLAS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

type V3 = [f64; 3];

/// A direction on the upper hemisphere to a point of the unit square : the
/// hemisphere squashed onto a diamond, turned 45° to fill the square.
pub fn hemi_oct_encode([x, y, z]: V3) -> [f64; 2] {
    let s = x.abs() + y.max(0.0) + z.abs();
    let s = if s == 0.0 { 1.0 } else { s };
    let (px, pz) = (x / s, z / s);
    [(px + pz) * 0.5 + 0.5, (px - pz) * 0.5 + 0.5]
}

/// A point of the unit square back to its direction on the upper hemisphere, unit length
/// .
pub fn hemi_oct_decode(u: f64, v: f64) -> V3 {
    let (a, b) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
    let (px, pz) = ((a + b) * 0.5, (a - b) * 0.5);
    let py = 1.0 - px.abs() - pz.abs();
    let length = (px * px + py * py + pz * pz).sqrt();
    let length = if length == 0.0 { 1.0 } else { length };
    [px / length, py / length, pz / length]
}

/// The direction frame (i, j) was baked from: its cell's middle.
pub fn frame_direction(i: u32, j: u32) -> V3 {
    let n = f64::from(FRAMES);
    hemi_oct_decode((f64::from(i) + 0.5) / n, (f64::from(j) + 0.5) / n)
}

/// The frame nearest looking from `view`, clamped to the hemisphere.
pub fn frame_of([x, y, z]: V3) -> [u32; 2] {
    let [u, v] = hemi_oct_encode([x, y.max(0.0), z]);
    let n = f64::from(FRAMES);
    let cell = |t: f64| (t * n).floor().clamp(0.0, n - 1.0) as u32;
    [cell(u), cell(v)]
}

/// A frame's picture plane seen from `d`: right across it (level) and up.
pub fn frame_basis([dx, dy, dz]: V3) -> (V3, V3) {
    let (rx, rz) = (dz, -dx);
    let length = (rx * rx + rz * rz).sqrt();
    let length = if length == 0.0 { 1.0 } else { length };
    let right = [rx / length, 0.0, rz / length];
    let up = [
        dy * right[2] - dz * right[1],
        dz * right[0] - dx * right[2],
        dx * right[1] - dy * right[0],
    ];
    (right, up)
}

/// The sphere a model's frames are drawn round: its bounding box's middle, and
/// the farthest vertex from it, with a little room so a frame's mips never reach a neighbour's.
pub fn card_bounds(positions: &[[f32; 3]]) -> (V3, f64) {
    let mut lower = [f64::INFINITY; 3];
    let mut upper = [f64::NEG_INFINITY; 3];
    for p in positions {
        for c in 0..3 {
            lower[c] = lower[c].min(f64::from(p[c]));
            upper[c] = upper[c].max(f64::from(p[c]));
        }
    }
    let centre = [0, 1, 2].map(|c| (lower[c] + upper[c]) / 2.0);
    let radius = positions.iter().fold(1e-3_f64, |r, p| {
        let d = [0, 1, 2].map(|c| f64::from(p[c]) - centre[c]);
        r.max((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt())
    });
    (centre, radius * 1.04)
}

/// One baked model as its shaders read it (`CardModel` in saya-wgsl's `far_cards`): the sphere its
/// frames were drawn round, and its layer in the atlases.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct CardModel {
    /// xyz the bounds' centre (model space), w its radius.
    pub sphere: [f32; 4],
    /// x the model's layer; yzw unused.
    pub layer: [f32; 4],
}

/// One model to bake: its key, its vertices (in the layout the project's bake pipeline reads) and
/// their count, and its positions, which bound it.
pub struct BakeModel<'a> {
    pub key: &'static str,
    pub vertices: &'a wgpu::Buffer,
    pub count: u32,
    pub positions: &'a [[f32; 3]],
}

/// What a bake's textures and groups are called: a census lists the atlases by `colour` and
/// `normal`, and `name` heads the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardLabels {
    pub name: &'static str,
    pub colour: &'static str,
    pub normal: &'static str,
}

/// The baked cards: both atlases, and each model's group (its sphere and layer, the atlases and
/// their sampler) for the card pipeline. Cloned handles share the one bake.
#[derive(Clone)]
pub struct FarCards {
    /// Each baked model's key and group.
    models: Vec<(&'static str, wgpu::BindGroup)>,
    layout: wgpu::BindGroupLayout,
    /// What the bake's textures and groups are called.
    labels: CardLabels,
    /// The atlases (kept with the groups that read them).
    color: wgpu::Texture,
    normal: wgpu::Texture,
    /// The bake's depth, freed once the bake is submitted ([`FarCards::free_bake`]).
    bake_depth: wgpu::Texture,
}

impl FarCards {
    /// The bake pipeline's group 0: the model being baked (a [`CardModel`], vertex stage).
    pub fn bake_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("far card bake"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        })
    }

    /// The cards' group layout: the model's sphere and layer (both stages), the atlases and their
    /// sampler (fragment).
    pub fn card_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        let texture = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            count: None,
        };
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("far cards"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                texture(1),
                texture(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        })
    }

    /// Bakes every model given into its layer of the atlases with `bake` (the project's pipeline,
    /// made with `bake_layout`'s group 0: see the module's comment), and makes their mips,
    /// recorded into `encoder`. `layout` is the cards' ([`FarCards::card_layout`]); `labels` name
    /// the textures and groups.
    #[allow(clippy::too_many_arguments)]
    pub fn bake(
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        bake: &wgpu::RenderPipeline,
        bake_layout: &wgpu::BindGroupLayout,
        layout: wgpu::BindGroupLayout,
        models: &[BakeModel<'_>],
        labels: CardLabels,
    ) -> Self {
        let layers = (models.len() as u32).max(1);
        let atlas = |label: &str| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: ATLAS_SIDE,
                    height: ATLAS_SIDE,
                    depth_or_array_layers: layers,
                },
                mip_level_count: MIP_LEVELS,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: ATLAS_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2Array),
            })
        };
        let color = atlas(labels.colour);
        let normal = atlas(labels.normal);
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("{} bake depth", labels.name)),
            size: wgpu::Extent3d {
                width: ATLAS_SIDE,
                height: ATLAS_SIDE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: crate::target::DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some(labels.name),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let layer_view = |texture: &wgpu::Texture, layer: u32, level: u32| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_mip_level: level,
                mip_level_count: Some(1),
                base_array_layer: layer,
                array_layer_count: Some(1),
                ..wgpu::TextureViewDescriptor::default()
            })
        };
        let array_view = |texture: &wgpu::Texture| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..wgpu::TextureViewDescriptor::default()
            })
        };
        let color_array = array_view(&color);
        let normal_array = array_view(&normal);
        let mut groups = Vec::new();
        for (layer, model) in models.iter().enumerate() {
            let layer = layer as u32;
            let (centre, radius) = card_bounds(model.positions);
            let gpu = CardModel {
                sphere: [
                    centre[0] as f32,
                    centre[1] as f32,
                    centre[2] as f32,
                    radius as f32,
                ],
                layer: [layer as f32, 0.0, 0.0, 0.0],
            };
            let uniform = wgpu::util::DeviceExt::create_buffer_init(
                device,
                &wgpu::util::BufferInitDescriptor {
                    label: Some(&format!("{} model", labels.name)),
                    contents: bytemuck::bytes_of(&gpu),
                    usage: wgpu::BufferUsages::UNIFORM,
                },
            );
            // The bake: every frame of the model in one draw, cleared to nothing first.
            let bake_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("{} bake", labels.name)),
                layout: bake_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                }],
            });
            {
                let color_view = layer_view(&color, layer, 0);
                let normal_view = layer_view(&normal, layer, 0);
                let target = |view| {
                    Some(wgpu::RenderPassColorAttachment {
                        view,
                        resolve_target: None,
                        depth_slice: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })
                };
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(&format!("{} bake", labels.name)),
                    color_attachments: &[target(&color_view), target(&normal_view)],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(bake);
                pass.set_bind_group(0, &bake_group, &[]);
                pass.set_vertex_buffer(0, model.vertices.slice(..));
                pass.draw(0..model.count, 0..FRAMES * FRAMES);
            }
            groups.push((
                model.key,
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(labels.name),
                    layout: &layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: uniform.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&color_array),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(&normal_array),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: wgpu::BindingResource::Sampler(&sampler),
                        },
                    ],
                }),
            ));
        }
        // The mips, as three's blit makes them: each level from the one before, linearly.
        let mips = crate::mips::Mips::new(device, ATLAS_FORMAT);
        for texture in [&color, &normal] {
            for layer in 0..models.len() as u32 {
                for level in 1..MIP_LEVELS {
                    let from = layer_view(texture, layer, level - 1);
                    let to = layer_view(texture, layer, level);
                    mips.blit(device, encoder, &from, &to);
                }
            }
        }
        Self {
            models: groups,
            layout,
            labels,
            color,
            normal,
            bake_depth: depth,
        }
    }

    /// Frees the bake's depth, once the encoder that baked is submitted (a browser otherwise
    /// keeps it until its garbage collector runs).
    pub fn free_bake(&self) {
        self.bake_depth.destroy();
    }

    /// The atlases, labelled, for a census.
    pub fn textures(&self) -> [(&'static str, &wgpu::Texture); 2] {
        [
            (self.labels.colour, &self.color),
            (self.labels.normal, &self.normal),
        ]
    }

    /// The group a model's cards are drawn with, if it was baked.
    pub fn group_of(&self, key: &str) -> Option<&wgpu::BindGroup> {
        self.models
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, group)| group)
    }

    /// The cards' group layout.
    pub fn group_layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    /// How many models were baked.
    pub fn count(&self) -> usize {
        self.models.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dot(a: V3, b: V3) -> f64 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    #[test]
    fn the_map_round_trips_over_the_hemisphere() {
        for k in 0..200 {
            let t = f64::from(k) * 0.618_033_988_75;
            let (azimuth, height) = (t * std::f64::consts::TAU, (f64::from(k) + 0.5) / 200.0);
            let r = (1.0 - height * height).sqrt();
            let d = [r * azimuth.cos(), height, r * azimuth.sin()];
            let [u, v] = hemi_oct_encode(d);
            assert!((dot(hemi_oct_decode(u, v), d) - 1.0).abs() < 1e-6, "{d:?}");
        }
        // Straight up is the square's middle; the horizon its edge.
        assert_eq!(hemi_oct_encode([0.0, 1.0, 0.0]), [0.5, 0.5]);
        let [u, v] = hemi_oct_encode([1.0, 0.0, 0.0]);
        assert!((u - 1.0).abs() < 1e-12 && (v - 1.0).abs() < 1e-12);
    }

    #[test]
    fn every_frame_is_found_from_its_own_direction() {
        for j in 0..FRAMES {
            for i in 0..FRAMES {
                assert_eq!(frame_of(frame_direction(i, j)), [i, j]);
            }
        }
        // Below the horizon is the horizon.
        assert_eq!(frame_of([1.0, -0.5, 0.0]), frame_of([1.0, 0.0, 0.0]));
    }

    #[test]
    fn a_frame_basis_is_square_and_upright() {
        for j in 0..FRAMES {
            for i in 0..FRAMES {
                let d = frame_direction(i, j);
                assert!(d[1] < 0.99, "a frame misses the pole");
                let (right, up) = frame_basis(d);
                assert!(right[1] == 0.0 && up[1] > 0.0);
                assert!(dot(right, up).abs() < 1e-9 && dot(right, d).abs() < 1e-9);
                assert!((dot(up, up) - 1.0).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn a_box_is_bounded_round_its_middle() {
        let corners: Vec<[f32; 3]> = (0..8)
            .map(|k| {
                [
                    if k & 1 == 0 { -0.5 } else { 0.5 },
                    if k & 2 == 0 { 0.0 } else { 2.0 },
                    if k & 4 == 0 { -0.5 } else { 0.5 },
                ]
            })
            .collect();
        let (centre, radius) = card_bounds(&corners);
        assert_eq!(centre, [0.0, 1.0, 0.0]);
        assert!((radius - 1.5_f64.sqrt() * 1.04).abs() < 1e-12);
    }
}
