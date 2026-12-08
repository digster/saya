//! Pictures decoded to pixels (the additions plan, checkpoint 5): PNG and JPEG, in Rust, so a
//! window, a page and a phone get the same pixels from the same bytes and a still means the same
//! everywhere (decision A6: no browser's or UIKit's decoder, each with its own colours). Behind
//! the `images` feature, through the two decoders the image crate itself uses (png and
//! zune-jpeg), called directly: the image crate's conversions between every colour type cost a
//! page's module 450 KB that two formats don't need.
//!
//! What comes out is 8-bit RGBA, top row first, its alpha straight (not multiplied in): a 16-bit
//! PNG is taken down to 8 bits, a grey or paletted one spread to RGBA, a JPEG made opaque. Which
//! colours the numbers mean (sRGB, or data such as a normal) is the texture's to say
//! (saya-gfx's `texture::TextureUse`), not the file's.

use std::io::Cursor;

use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

/// A picture's pixels: `width` × `height`, RGBA, four bytes a pixel, top row first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Pixels {
    /// The pixel at (`x`, `y`), from the top left, as RGBA.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * self.width + x) * 4) as usize;
        [
            self.rgba[at],
            self.rgba[at + 1],
            self.rgba[at + 2],
            self.rgba[at + 3],
        ]
    }
}

/// The formats this module reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
}

/// Why bytes didn't decode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageError {
    /// They don't start as a PNG or a JPEG does.
    NotAPicture,
    /// They start as one but don't decode: the decoder's words.
    Decode(Format, String),
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAPicture => write!(f, "not a PNG or a JPEG"),
            Self::Decode(format, why) => write!(f, "a {format:?} that doesn't decode: {why}"),
        }
    }
}

impl std::error::Error for ImageError {}

/// The format `bytes` start as, from their first bytes alone; none for anything else.
pub fn format_of(bytes: &[u8]) -> Option<Format> {
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF];
    if bytes.starts_with(PNG) {
        Some(Format::Png)
    } else if bytes.starts_with(JPEG) {
        Some(Format::Jpeg)
    } else {
        None
    }
}

/// `bytes`, a PNG or a JPEG, as RGBA pixels.
pub fn decode(bytes: &[u8]) -> Result<Pixels, ImageError> {
    match format_of(bytes) {
        Some(Format::Png) => decode_png(bytes).map_err(|why| ImageError::Decode(Format::Png, why)),
        Some(Format::Jpeg) => {
            decode_jpeg(bytes).map_err(|why| ImageError::Decode(Format::Jpeg, why))
        }
        None => Err(ImageError::NotAPicture),
    }
}

/// A PNG of any colour type and depth: a palette and a transparent colour expanded, 16 bits
/// taken down to 8, grey spread to RGB, a missing alpha made opaque.
fn decode_png(bytes: &[u8]) -> Result<Pixels, String> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let size = reader
        .output_buffer_size()
        .ok_or("too big to hold in memory")?;
    let mut buffer = vec![0; size];
    let frame = reader.next_frame(&mut buffer).map_err(|e| e.to_string())?;
    buffer.truncate(frame.buffer_size());
    let rgba = match frame.color_type {
        png::ColorType::Rgba => buffer,
        png::ColorType::Rgb => buffer
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buffer
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => buffer.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err("a palette left unexpanded".into()),
    };
    Ok(Pixels {
        width: frame.width,
        height: frame.height,
        rgba,
    })
}

/// A JPEG, as RGBA (opaque).
fn decode_jpeg(bytes: &[u8]) -> Result<Pixels, String> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(Cursor::new(bytes), options);
    let rgba = decoder.decode().map_err(|e| e.to_string())?;
    let info = decoder.info().ok_or("no header")?;
    let (width, height) = (u32::from(info.width), u32::from(info.height));
    if rgba.len() != (width * height * 4) as usize {
        return Err(format!(
            "{} bytes for {width} × {height} pixels",
            rgba.len()
        ));
    }
    Ok(Pixels {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use image::{ImageEncoder, codecs::jpeg::JpegEncoder, codecs::png::PngEncoder};

    use super::*;

    /// A 4 × 3 picture of distinct colours, one see-through pixel among them.
    fn pixels() -> Pixels {
        let mut rgba = Vec::new();
        for y in 0..3u8 {
            for x in 0..4u8 {
                let alpha = if (x, y) == (1, 1) { 64 } else { 255 };
                rgba.extend([x * 60, y * 100, 200 - x * 40, alpha]);
            }
        }
        Pixels {
            width: 4,
            height: 3,
            rgba,
        }
    }

    fn png(pixels: &Pixels, color: image::ExtendedColorType) -> Vec<u8> {
        let mut bytes = Vec::new();
        PngEncoder::new(&mut bytes)
            .write_image(&pixels.rgba, pixels.width, pixels.height, color)
            .unwrap();
        bytes
    }

    #[test]
    fn a_png_decodes_to_exactly_its_pixels() {
        let picture = pixels();
        let decoded = decode(&png(&picture, image::ExtendedColorType::Rgba8)).unwrap();
        assert_eq!(decoded, picture);
        assert_eq!(decoded.pixel(1, 1)[3], 64, "alpha kept straight");
    }

    #[test]
    fn a_grey_png_is_spread_to_rgba() {
        let grey = Pixels {
            width: 2,
            height: 1,
            rgba: vec![30, 220],
        };
        let decoded = decode(&png(&grey, image::ExtendedColorType::L8)).unwrap();
        assert_eq!(decoded.rgba, [30, 30, 30, 255, 220, 220, 220, 255]);
    }

    #[test]
    fn a_sixteen_bit_png_keeps_its_high_bytes() {
        // Two pixels of 16-bit RGB, written as the PNG stores them (big-endian).
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Sixteen);
            let mut writer = encoder.write_header().unwrap();
            writer
                .write_image_data(&[
                    0x12, 0x34, 0xAB, 0xCD, 0xFF, 0xFF, 0, 1, 0x80, 0, 0x7F, 0xFF,
                ])
                .unwrap();
        }
        let decoded = decode(&bytes).unwrap();
        assert_eq!(decoded.rgba, [0x12, 0xAB, 0xFF, 255, 0, 0x80, 0x7F, 255]);
    }

    #[test]
    fn a_paletted_png_is_expanded_with_its_transparent_entry() {
        // A pack's palette picture: four colours by index, the last see-through.
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 4, 1);
            encoder.set_color(png::ColorType::Indexed);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_palette(vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 9, 9, 9]);
            encoder.set_trns(vec![255, 255, 255, 0]);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[3, 0, 1, 2]).unwrap();
        }
        let decoded = decode(&bytes).unwrap();
        assert_eq!(
            decoded.rgba,
            [9, 9, 9, 0, 255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255]
        );
    }

    #[test]
    fn a_jpeg_decodes_opaque_and_near_its_colours() {
        // A flat 16 × 16 orange, which a JPEG keeps nearly exactly.
        let flat = vec![[230u8, 120, 40]; 256].concat();
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, 95)
            .write_image(&flat, 16, 16, image::ExtendedColorType::Rgb8)
            .unwrap();
        assert_eq!(format_of(&bytes), Some(Format::Jpeg));
        let decoded = decode(&bytes).unwrap();
        assert_eq!((decoded.width, decoded.height), (16, 16));
        for pixel in decoded.rgba.chunks_exact(4) {
            assert_eq!(pixel[3], 255);
            for (got, want) in pixel[..3].iter().zip([230u8, 120, 40]) {
                assert!(got.abs_diff(want) <= 3, "{pixel:?}");
            }
        }
        // The same bytes, the same pixels.
        assert_eq!(decode(&bytes).unwrap(), decoded);
    }

    #[test]
    fn what_isnt_a_picture_says_so_and_a_broken_one_says_why() {
        assert_eq!(decode(b"GIF89a....."), Err(ImageError::NotAPicture));
        assert_eq!(format_of(&[]), None);
        let mut broken = png(&pixels(), image::ExtendedColorType::Rgba8);
        broken.truncate(30);
        let error = decode(&broken).unwrap_err();
        assert!(
            matches!(error, ImageError::Decode(Format::Png, _)),
            "{error}"
        );
        assert!(error.to_string().starts_with("a Png that doesn't decode"));
    }
}
