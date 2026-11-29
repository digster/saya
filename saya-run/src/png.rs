//! A frame as a PNG (moved here from Rubirium's Mac window at the graphics library plan's
//! checkpoint 3): written by the window runner's `--capture`, read and compared by its
//! `--compare`, which is how a frame drawn in the iOS simulator is held to the Mac's.

use std::path::Path;

use saya_gfx::capture::Image;

/// Writes `image` (sRGB-encoded RGBA, as a capture is) to `path`.
pub fn write(path: &Path, image: &Image) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = ::png::Encoder::new(std::io::BufWriter::new(file), image.width, image.height);
    encoder.set_color(::png::ColorType::Rgba);
    encoder.set_depth(::png::BitDepth::Eight);
    // The capture is sRGB-encoded, as a PNG expects.
    encoder.set_source_srgb(::png::SrgbRenderingIntent::Perceptual);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&image.rgba))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Reads an eight-bit RGBA PNG at `path`, as [`write`] writes them.
pub fn read(path: &Path) -> Result<Image, String> {
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let file = std::fs::File::open(path).map_err(|e| fail(&e))?;
    let mut reader = ::png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .map_err(|e| fail(&e))?;
    let info = reader.info();
    if info.color_type != ::png::ColorType::Rgba || info.bit_depth != ::png::BitDepth::Eight {
        return Err(fail(&"not an eight-bit RGBA PNG, as a capture is"));
    }
    let mut rgba = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| fail(&"too big"))?
    ];
    let frame = reader.next_frame(&mut rgba).map_err(|e| fail(&e))?;
    rgba.truncate(frame.buffer_size());
    Ok(Image {
        width: frame.width,
        height: frame.height,
        rgba,
    })
}

/// How far two frames are apart, per channel, 0 to 255.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Difference {
    pub mean: f64,
    pub worst: u8,
}

/// The difference between two frames of the same size.
pub fn difference(a: &Image, b: &Image) -> Result<Difference, String> {
    if (a.width, a.height) != (b.width, b.height) {
        return Err(format!(
            "the frames' sizes differ: {}×{} and {}×{}",
            a.width, a.height, b.width, b.height
        ));
    }
    let (total, worst) = a
        .rgba
        .iter()
        .zip(&b.rgba)
        .map(|(x, y)| x.abs_diff(*y))
        .fold((0u64, 0u8), |(total, worst), d| {
            (total + u64::from(d), worst.max(d))
        });
    Ok(Difference {
        mean: total as f64 / a.rgba.len().max(1) as f64,
        worst,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: u32, height: u32, fill: u8) -> Image {
        Image {
            width,
            height,
            rgba: vec![fill; (width * height * 4) as usize],
        }
    }

    #[test]
    fn writes_and_reads_back_the_same_frame() {
        let dir = std::env::temp_dir().join(format!("saya-run-png-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("frame.png");
        let mut frame = image(4, 3, 10);
        frame.rgba[5] = 200;
        write(&path, &frame).unwrap();
        let back = read(&path).unwrap();
        assert_eq!((back.width, back.height), (4, 3));
        assert_eq!(back.rgba, frame.rgba);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn measures_the_mean_and_the_worst() {
        let a = image(2, 2, 100);
        let mut b = image(2, 2, 100);
        b.rgba[0] = 104;
        let d = difference(&a, &b).unwrap();
        assert_eq!(d.worst, 4);
        assert!((d.mean - 4.0 / 16.0).abs() < 1e-9);
        assert_eq!(difference(&a, &a).unwrap().worst, 0);
        assert!(
            difference(&a, &image(3, 2, 100))
                .unwrap_err()
                .contains("sizes differ")
        );
    }

    #[test]
    fn a_missing_file_says_where() {
        assert!(
            read(Path::new("/nonexistent/frame.png"))
                .unwrap_err()
                .contains("/nonexistent/frame.png")
        );
    }
}
