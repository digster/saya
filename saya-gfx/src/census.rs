//! The texture census (wgpu renderer plan, checkpoint 10): what each live texture costs on the GPU,
//! counted the way the lab's census counts it (`lab/render-three/src/gpu-textures.ts`), so the
//! budget meter's texture line means the same on both renderers.
//!
//! The lab wraps `device.createTexture` to see every texture three.js makes. A renderer on this
//! crate owns its textures, so it lists them itself: each part hands back its live textures with a
//! label, and [`TextureRow::of`] reads each one's shape off the texture. Nothing is patched, and
//! a texture a part has let go of is gone from the count (a part replacing one destroys it, which
//! frees it at once in a browser too).

/// A texture's shape, as WebGPU reports it (the lab's `GpuTextureShape`).
#[derive(Clone, Debug, PartialEq)]
pub struct TextureShape {
    pub width: u32,
    pub height: u32,
    pub depth_or_array_layers: u32,
    pub mip_level_count: u32,
    pub sample_count: u32,
    /// WebGPU's name: "1d", "2d" or "3d".
    pub dimension: &'static str,
    /// WebGPU's name for the format ("rgba16float", "depth32float"…).
    pub format: String,
}

/// One live texture: its label, shape and bytes (the lab's `GpuTextureRow`).
#[derive(Clone, Debug, PartialEq)]
pub struct TextureRow {
    pub label: &'static str,
    pub shape: TextureShape,
    pub bytes: u64,
}

impl TextureRow {
    /// `texture`'s row, under `label`.
    pub fn of(label: &'static str, texture: &wgpu::Texture) -> Self {
        let shape = TextureShape {
            width: texture.width(),
            height: texture.height(),
            depth_or_array_layers: texture.depth_or_array_layers(),
            mip_level_count: texture.mip_level_count(),
            sample_count: texture.sample_count(),
            dimension: match texture.dimension() {
                wgpu::TextureDimension::D1 => "1d",
                wgpu::TextureDimension::D2 => "2d",
                wgpu::TextureDimension::D3 => "3d",
            },
            format: format_name(texture.format()),
        };
        let bytes = texture_bytes(&shape);
        Self {
            label,
            shape,
            bytes,
        }
    }
}

/// WebGPU's name for `format` (what the lab's census reports, and budget.spec reads).
pub fn format_name(format: wgpu::TextureFormat) -> String {
    use wgpu::TextureFormat as F;
    let name = match format {
        F::R8Unorm => "r8unorm",
        F::Rg8Unorm => "rg8unorm",
        F::R16Float => "r16float",
        F::Rg16Float => "rg16float",
        F::Rgba16Float => "rgba16float",
        F::R32Float => "r32float",
        F::Rg32Float => "rg32float",
        F::Rgba32Float => "rgba32float",
        F::Rgba8Unorm => "rgba8unorm",
        F::Rgba8UnormSrgb => "rgba8unorm-srgb",
        F::Bgra8Unorm => "bgra8unorm",
        F::Bgra8UnormSrgb => "bgra8unorm-srgb",
        F::Rg11b10Ufloat => "rg11b10ufloat",
        F::Depth16Unorm => "depth16unorm",
        F::Depth24Plus => "depth24plus",
        F::Depth32Float => "depth32float",
        F::Depth32FloatStencil8 => "depth32float-stencil8",
        // The rest go by wgpu's own name, lower-cased (none of Rubirium's textures are one).
        other => return format!("{other:?}").to_lowercase(),
    };
    name.to_owned()
}

/// Bytes per block, and the block's side in texels, for formats that aren't 4 × 1 (the lab's
/// `FORMATS`, for the formats WebGPU names here).
fn block(format: &str) -> (u64, u32) {
    match format {
        "r8unorm" | "r8snorm" | "r8uint" | "r8sint" | "stencil8" => (1, 1),
        "rg8unorm" | "rg8snorm" | "rg8uint" | "rg8sint" | "r16uint" | "r16sint" | "r16float"
        | "depth16unorm" => (2, 1),
        "rg16float" => (4, 1),
        "rg32float" | "rgba16float" | "rgba16uint" | "rgba16sint" | "depth32float-stencil8" => {
            (8, 1)
        }
        "rgba32float" | "rgba32uint" | "rgba32sint" => (16, 1),
        // rgba8unorm, bgra8unorm, depth24plus (taken as 4, as Metal stores it), depth32float,
        // rg11b10ufloat, r32float and the rest.
        _ => (4, 1),
    }
}

/// A texture's size in bytes, as the lab's `gpuTextureBytes` counts it: every mip level of every
/// layer, times its samples. A 3D texture's depth shrinks with its mip levels; an array's or a
/// cube's layers don't.
pub fn texture_bytes(shape: &TextureShape) -> u64 {
    let (bytes, side) = block(&shape.format);
    let is_3d = shape.dimension == "3d";
    let mut total = 0;
    for level in 0..shape.mip_level_count {
        let width = (shape.width >> level).max(1);
        let height = (shape.height >> level).max(1);
        let layers = if is_3d {
            (shape.depth_or_array_layers >> level).max(1)
        } else {
            shape.depth_or_array_layers
        };
        total += u64::from(width.div_ceil(side))
            * u64::from(height.div_ceil(side))
            * bytes
            * u64::from(layers);
    }
    total * u64::from(shape.sample_count)
}

/// Whether a texture `width` × `height` follows a drawing buffer `buffer_width` ×
/// `buffer_height`: its size or a mip of it, either rounding (the lab's `followsViewport`), down
/// to a 32nd. These grow with the view and shrink with adaptive resolution.
pub fn follows_viewport(width: u32, height: u32, buffer_width: u32, buffer_height: u32) -> bool {
    (0..=5).any(|k| {
        let scale = f64::from(1u32 << k);
        (f64::from(width) - f64::from(buffer_width) / scale).abs() <= 1.0
            && (f64::from(height) - f64::from(buffer_height) / scale).abs() <= 1.0
    })
}

/// The census's two totals, in bytes: every texture, and those following the drawing buffer.
pub fn totals(rows: &[TextureRow], buffer_width: u32, buffer_height: u32) -> (u64, u64) {
    rows.iter().fold((0, 0), |(all, viewport), row| {
        let follows = follows_viewport(
            row.shape.width,
            row.shape.height,
            buffer_width,
            buffer_height,
        );
        (
            all + row.bytes,
            viewport + if follows { row.bytes } else { 0 },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(width: u32, height: u32, layers: u32, mips: u32, format: &str) -> TextureShape {
        TextureShape {
            width,
            height,
            depth_or_array_layers: layers,
            mip_level_count: mips,
            sample_count: 1,
            dimension: "2d",
            format: format.into(),
        }
    }

    #[test]
    fn counts_bytes_as_the_labs_census() {
        // A Lab High drawing's light: 2560 × 1440 half floats, 28.125 MiB.
        assert_eq!(
            texture_bytes(&shape(2560, 1440, 1, 1, "rgba16float")),
            2560 * 1440 * 8
        );
        // The day sky: a cube of 1024² half floats with eleven levels (the survey's 67,108,848).
        assert_eq!(
            texture_bytes(&shape(1024, 1024, 6, 11, "rgba16float")),
            67_108_848
        );
        // Depth is 4 bytes; an r8 target 1; an unknown format 4.
        assert_eq!(texture_bytes(&shape(10, 10, 1, 1, "depth32float")), 400);
        assert_eq!(texture_bytes(&shape(10, 10, 1, 1, "r8unorm")), 100);
        assert_eq!(texture_bytes(&shape(10, 10, 1, 1, "something")), 400);
        // Four samples, four times the bytes; a 3D texture's depth halves with its levels.
        let mut msaa = shape(8, 8, 1, 1, "rgba8unorm");
        msaa.sample_count = 4;
        assert_eq!(texture_bytes(&msaa), 8 * 8 * 4 * 4);
        let mut volume = shape(4, 4, 4, 2, "r8unorm");
        volume.dimension = "3d";
        assert_eq!(texture_bytes(&volume), 64 + 8);
    }

    #[test]
    fn names_formats_as_webgpu_does() {
        assert_eq!(
            format_name(wgpu::TextureFormat::Depth32Float),
            "depth32float"
        );
        assert_eq!(
            format_name(wgpu::TextureFormat::Rgba8UnormSrgb),
            "rgba8unorm-srgb"
        );
        assert_eq!(format_name(wgpu::TextureFormat::Rg16Float), "rg16float");
    }

    #[test]
    fn follows_the_viewport_and_its_halvings() {
        assert!(follows_viewport(2560, 1440, 2560, 1440));
        assert!(follows_viewport(1280, 720, 2560, 1440));
        // Rounded either way at an odd size.
        assert!(follows_viewport(641, 361, 1281, 721));
        assert!(follows_viewport(80, 45, 2560, 1440));
        assert!(!follows_viewport(40, 22, 2560, 1440));
        assert!(!follows_viewport(1024, 1024, 2560, 1440));
        let rows = [
            TextureRow {
                label: "a",
                shape: shape(100, 50, 1, 1, "r8unorm"),
                bytes: 5000,
            },
            TextureRow {
                label: "b",
                shape: shape(64, 64, 1, 1, "r8unorm"),
                bytes: 4096,
            },
        ];
        assert_eq!(totals(&rows, 100, 50), (9096, 5000));
    }
}
