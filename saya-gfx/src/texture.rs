//! Textures (the additions plan, checkpoint 5): a picture's pixels on the GPU with their mip
//! chain, as colour or as data, and the samplers they're read with.
//!
//! - [`Texture::from_pixels`] takes 8-bit RGBA (saya-assets' `images::decode` gives it) and
//!   makes the smaller levels on the CPU, the same on every host. A colour texture
//!   ([`TextureUse::Color`]) is sRGB: its levels are averaged in linear light, each pixel weighted
//!   by its alpha so a see-through edge doesn't darken, and the GPU turns it back to linear as a
//!   shader samples it. A data texture ([`TextureUse::Data`], a normal map, a mask) is plain
//!   numbers, averaged as numbers.
//! - [`Texture::from_levels`] takes levels made elsewhere, in any format the device has, laid out
//!   as that format lays them (in blocks, for a compressed one), so compressed data can be handed
//!   in one day without a changed call. Compressed formats need the device's feature for them,
//!   asked for when it was made (`gpu::GpuRequest::optional_features`).
//! - [`Sampling`] and [`sampler`]: linear or nearest, repeated, clamped or mirrored, with
//!   anisotropic filtering where asked.

/// What a texture's numbers mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureUse {
    /// Colours, in sRGB: `Rgba8UnormSrgb`, read back as linear light.
    Color,
    /// Numbers, read as they are: `Rgba8Unorm`.
    Data,
}

impl TextureUse {
    /// The format a texture of this use is made in.
    pub fn format(self) -> wgpu::TextureFormat {
        match self {
            Self::Color => wgpu::TextureFormat::Rgba8UnormSrgb,
            Self::Data => wgpu::TextureFormat::Rgba8Unorm,
        }
    }
}

/// Why a texture couldn't be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextureError {
    /// A size of nothing, or past what the device takes.
    Size { width: u32, height: u32, most: u32 },
    /// A level's bytes aren't as many as its size in the format needs.
    LevelBytes {
        level: usize,
        expected: usize,
        given: usize,
    },
    /// More levels than the size has, or none.
    Levels { given: usize, most: u32 },
    /// The device doesn't have what the format needs (a compressed format's feature).
    Features(wgpu::TextureFormat, wgpu::Features),
}

impl std::fmt::Display for TextureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Size {
                width,
                height,
                most,
            } => write!(
                f,
                "a texture {width} × {height}: each side from 1 to {most}"
            ),
            Self::LevelBytes {
                level,
                expected,
                given,
            } => write!(f, "level {level} needs {expected} bytes, not {given}"),
            Self::Levels { given, most } => {
                write!(f, "{given} levels, where this size has from 1 to {most}")
            }
            Self::Features(format, features) => {
                write!(f, "{format:?} needs the device's {features:?}")
            }
        }
    }
}

impl std::error::Error for TextureError {}

/// How many levels a full mip chain of `width` × `height` has, down to 1 × 1.
pub fn level_count(width: u32, height: u32) -> u32 {
    32 - width.max(height).max(1).leading_zeros()
}

/// The size of level `level` of a `width` × `height` texture.
pub fn level_size(width: u32, height: u32, level: u32) -> (u32, u32) {
    ((width >> level).max(1), (height >> level).max(1))
}

/// sRGB's encoding to linear light, for a byte.
fn to_linear(byte: u8) -> f32 {
    let c = f32::from(byte) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light back to an sRGB byte, rounded.
fn to_srgb(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let encoded = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round() as u8
}

/// The next level down from `rgba` (`width` × `height`): each pixel the mean of the up-to-four it
/// covers (an odd last row or column taken alone). A colour level is averaged in linear light,
/// weighted by alpha; a data level as numbers.
pub fn next_level(width: u32, height: u32, rgba: &[u8], usage: TextureUse) -> (u32, u32, Vec<u8>) {
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let linear: Vec<f32> = match usage {
        TextureUse::Color => (0..=255).map(to_linear).collect(),
        TextureUse::Data => Vec::new(),
    };
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let xs = (2 * x)..(2 * x + 2).min(width);
            let ys = (2 * y)..(2 * y + 2).min(height);
            let mut sum = [0.0f32; 4];
            let mut count = 0.0;
            for sy in ys {
                for sx in xs.clone() {
                    let at = ((sy * width + sx) * 4) as usize;
                    let p = &rgba[at..at + 4];
                    let alpha = f32::from(p[3]) / 255.0;
                    match usage {
                        TextureUse::Color => {
                            for c in 0..3 {
                                sum[c] += linear[p[c] as usize] * alpha;
                            }
                        }
                        TextureUse::Data => {
                            for c in 0..3 {
                                sum[c] += f32::from(p[c]);
                            }
                        }
                    }
                    sum[3] += alpha;
                    count += 1.0;
                }
            }
            match usage {
                TextureUse::Color => {
                    // Weighted by alpha; a wholly see-through block keeps black, which shows
                    // nowhere.
                    let weight = if sum[3] > 0.0 { sum[3] } else { 1.0 };
                    out.extend((0..3).map(|c| to_srgb(sum[c] / weight)));
                }
                TextureUse::Data => {
                    out.extend((0..3).map(|c| (sum[c] / count).round() as u8));
                }
            }
            out.push((sum[3] / count * 255.0).round() as u8);
        }
    }
    (w, h, out)
}

/// A texture on the GPU, with a view of all its levels.
pub struct Texture {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl Texture {
    /// `rgba` (`width` × `height`, 8 bits a channel, top row first) as a texture used as `usage`,
    /// with its whole mip chain where `mips`, or its one level.
    pub fn from_pixels(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        (width, height): (u32, u32),
        rgba: &[u8],
        usage: TextureUse,
        mips: bool,
    ) -> Result<Self, TextureError> {
        let expected = (width as usize) * (height as usize) * 4;
        if rgba.len() != expected {
            return Err(TextureError::LevelBytes {
                level: 0,
                expected,
                given: rgba.len(),
            });
        }
        let mut levels = vec![rgba.to_vec()];
        if mips {
            let (mut w, mut h) = (width, height);
            for _ in 1..level_count(width, height) {
                let (nw, nh, next) = next_level(w, h, &levels[levels.len() - 1], usage);
                levels.push(next);
                (w, h) = (nw, nh);
            }
        }
        let borrowed: Vec<&[u8]> = levels.iter().map(Vec::as_slice).collect();
        Self::from_levels(
            device,
            queue,
            label,
            usage.format(),
            (width, height),
            &borrowed,
        )
    }

    /// A texture in `format`, `width` × `height`, from `levels` made elsewhere: level 0 first,
    /// each laid out as the format lays it (rows of blocks, for a compressed one), as many as
    /// wanted from 1 to the full chain.
    pub fn from_levels(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        format: wgpu::TextureFormat,
        (width, height): (u32, u32),
        levels: &[&[u8]],
    ) -> Result<Self, TextureError> {
        let most = device.limits().max_texture_dimension_2d;
        if width == 0 || height == 0 || width > most || height > most {
            return Err(TextureError::Size {
                width,
                height,
                most,
            });
        }
        let missing = format.required_features() - device.features();
        if !missing.is_empty() {
            return Err(TextureError::Features(format, missing));
        }
        let full = level_count(width, height);
        if levels.is_empty() || levels.len() > full as usize {
            return Err(TextureError::Levels {
                given: levels.len(),
                most: full,
            });
        }
        let (block_w, block_h) = format.block_dimensions();
        let block_bytes = format
            .block_copy_size(None)
            .expect("a colour format has one block size");
        let layouts: Vec<(u32, u32, u32, u32)> = (0..levels.len() as u32)
            .map(|level| {
                let (w, h) = level_size(width, height, level);
                let row = w.div_ceil(block_w) * block_bytes;
                (w, h, row, h.div_ceil(block_h))
            })
            .collect();
        for (level, (&bytes, &(_, _, row, rows))) in levels.iter().zip(&layouts).enumerate() {
            let expected = (row * rows) as usize;
            if bytes.len() != expected {
                return Err(TextureError::LevelBytes {
                    level,
                    expected,
                    given: bytes.len(),
                });
            }
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            // Copied out too, so a test (or a tool) can read a level back.
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        for (level, (&bytes, &(w, h, row, rows))) in levels.iter().zip(&layouts).enumerate() {
            // A compressed level smaller than a block still copies a whole block.
            let physical = wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            }
            .physical_size(format);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(rows),
                },
                physical,
            );
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Ok(Self { texture, view })
    }

    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    /// A view of all its levels, to bind.
    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    pub fn size(&self) -> (u32, u32) {
        (self.texture.width(), self.texture.height())
    }

    pub fn levels(&self) -> u32 {
        self.texture.mip_level_count()
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.texture.format()
    }
}

/// How a texture is filtered between its pixels and its levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Blended between pixels and between levels: photos, painted ground.
    Linear,
    /// The nearest pixel of the nearest level: pixel art, lookup tables.
    Nearest,
}

/// What a texture does past its edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrap {
    /// Tiles: ground, walls.
    Repeat,
    /// Holds its edge: a sign, a picture drawn once.
    Clamp,
    /// Tiles, every other copy mirrored, so a texture that doesn't tile shows no seam.
    Mirror,
}

/// How a texture is sampled: its filter, its wrap on both axes, and how many samples anisotropic
/// filtering may take along a surface seen edge on (1 for none; from 1 to 16, linear only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sampling {
    pub filter: Filter,
    pub wrap: Wrap,
    pub anisotropy: u16,
}

impl Sampling {
    pub const LINEAR_REPEAT: Self = Self {
        filter: Filter::Linear,
        wrap: Wrap::Repeat,
        anisotropy: 1,
    };
    pub const LINEAR_CLAMP: Self = Self {
        filter: Filter::Linear,
        wrap: Wrap::Clamp,
        anisotropy: 1,
    };
    pub const NEAREST_REPEAT: Self = Self {
        filter: Filter::Nearest,
        wrap: Wrap::Repeat,
        anisotropy: 1,
    };
    pub const NEAREST_CLAMP: Self = Self {
        filter: Filter::Nearest,
        wrap: Wrap::Clamp,
        anisotropy: 1,
    };

    /// This sampling with up to `samples` anisotropic samples (a linear one only; nearest stays
    /// at 1).
    pub fn anisotropic(self, samples: u16) -> Self {
        Self {
            anisotropy: if self.filter == Filter::Linear {
                samples.clamp(1, 16)
            } else {
                1
            },
            ..self
        }
    }

    /// The sampler's descriptor, named `label`.
    pub fn descriptor(self, label: &str) -> wgpu::SamplerDescriptor<'_> {
        let address = match self.wrap {
            Wrap::Repeat => wgpu::AddressMode::Repeat,
            Wrap::Clamp => wgpu::AddressMode::ClampToEdge,
            Wrap::Mirror => wgpu::AddressMode::MirrorRepeat,
        };
        let (filter, mipmap) = match self.filter {
            Filter::Linear => (wgpu::FilterMode::Linear, wgpu::MipmapFilterMode::Linear),
            Filter::Nearest => (wgpu::FilterMode::Nearest, wgpu::MipmapFilterMode::Nearest),
        };
        wgpu::SamplerDescriptor {
            label: Some(label),
            address_mode_u: address,
            address_mode_v: address,
            address_mode_w: address,
            mag_filter: filter,
            min_filter: filter,
            mipmap_filter: mipmap,
            anisotropy_clamp: self.anisotropy.clamp(1, 16),
            ..Default::default()
        }
    }
}

/// A sampler for `sampling`, named `label`.
pub fn sampler(device: &wgpu::Device, label: &str, sampling: Sampling) -> wgpu::Sampler {
    device.create_sampler(&sampling.descriptor(label))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chain_runs_down_to_one_pixel() {
        assert_eq!(level_count(1, 1), 1);
        assert_eq!(level_count(512, 512), 10);
        assert_eq!(level_count(300, 20), 9);
        assert_eq!(level_size(300, 20, 5), (9, 1));
        assert_eq!(level_size(300, 20, 8), (1, 1));
    }

    #[test]
    fn srgb_survives_the_trip_through_linear_light() {
        for byte in 0..=255u8 {
            assert_eq!(to_srgb(to_linear(byte)), byte);
        }
    }

    #[test]
    fn a_colour_level_averages_light_not_numbers() {
        // Black and white side by side: half the light is sRGB 188, not the numbers' 128.
        let rgba = [0, 0, 0, 255, 255, 255, 255, 255];
        let (w, h, next) = next_level(2, 1, &rgba, TextureUse::Color);
        assert_eq!((w, h), (1, 1));
        assert_eq!(next, [188, 188, 188, 255]);
        let (_, _, data) = next_level(2, 1, &rgba, TextureUse::Data);
        assert_eq!(data, [128, 128, 128, 255]);
    }

    #[test]
    fn a_see_through_pixel_doesnt_darken_its_neighbour() {
        // Red beside a wholly see-through black: the level is red, half covered.
        let rgba = [255, 0, 0, 255, 0, 0, 0, 0];
        let (_, _, next) = next_level(2, 1, &rgba, TextureUse::Color);
        assert_eq!(next, [255, 0, 0, 128]);
    }

    #[test]
    fn an_odd_side_takes_its_last_row_alone() {
        // 3 × 1: the first pixel of the next level is the first two's mean, the second the last.
        let rgba = [10, 10, 10, 255, 30, 30, 30, 255, 200, 200, 200, 255];
        let (w, h, next) = next_level(3, 1, &rgba, TextureUse::Data);
        assert_eq!((w, h), (1, 1));
        assert_eq!(next, [20, 20, 20, 255]);
    }

    #[test]
    fn samplings_say_what_wgpu_takes() {
        let ground = Sampling::LINEAR_REPEAT.anisotropic(8).descriptor("ground");
        assert_eq!(ground.address_mode_u, wgpu::AddressMode::Repeat);
        assert_eq!(ground.anisotropy_clamp, 8);
        assert_eq!(ground.mipmap_filter, wgpu::MipmapFilterMode::Linear);
        // Anisotropy needs linear filtering throughout: a nearest sampling keeps 1.
        let pixels = Sampling::NEAREST_CLAMP.anisotropic(8);
        assert_eq!(pixels.anisotropy, 1);
        assert_eq!(pixels.descriptor("p").mag_filter, wgpu::FilterMode::Nearest);
    }
}
