//! How big the drawing is (graphics library plan, checkpoint 3; moved here from Rubirium's
//! session): the view's size on screen, in points (a browser's CSS pixels, UIKit's points, a
//! window's logical pixels), at the screen's scale, capped by the pixels per point the app allows
//! (Rubirium's render tier's `maxPixelRatio`). It's Rubirium's page's `pixelRatioFor` and
//! `drawingSize` (`tiers.ts`, `options.ts`), so a view of the same size draws the same pixels on
//! every host.
//!
//! The drawing may be smaller than the screen's pixels: the host's surface (a canvas, a Metal
//! layer) stretches it to the view, as a browser stretches a canvas.

/// The view on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Its width and height in points, which pointer positions are measured in.
    pub width: f32,
    pub height: f32,
    /// The screen's pixels per point: 2 or 3 on a phone, 2 on a Mac's Retina screen.
    pub scale: f32,
}

/// The drawing's size in pixels, and the pixels per point it draws at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawing {
    pub width: u32,
    pub height: u32,
    /// Drawn pixels per point, as the renderer measures pointers and lines by.
    pub pixel_ratio: f32,
}

/// The fewest pixels per point the page ever draws at (`drawingSize`'s floor).
const MIN_RATIO: f32 = 0.25;

impl View {
    /// The drawing for this view, at most `max_pixel_ratio` pixels per point. A view with no
    /// size yet (before the first layout) draws one pixel.
    pub fn drawing(&self, max_pixel_ratio: f64) -> Drawing {
        let max = (max_pixel_ratio as f32).max(MIN_RATIO);
        let scale = if self.scale.is_finite() && self.scale > 0.0 {
            self.scale
        } else {
            1.0
        };
        let ratio = scale.min(max).max(MIN_RATIO);
        let points = |n: f32| if n.is_finite() { n.max(0.0) } else { 0.0 };
        let (width, height) = (points(self.width), points(self.height));
        let pixels = |n: f32| ((n * ratio).round() as u32).max(1);
        let drawing_width = pixels(width);
        Drawing {
            width: drawing_width,
            height: pixels(height),
            // As the page's `ratioOf`: the drawing's pixels over the view's points, after rounding.
            pixel_ratio: drawing_width as f32 / width.max(1.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_draws_at_its_scale_up_to_the_tiers_cap() {
        // An iPhone 17 Pro upright: 402 × 874 points at 3×.
        let phone = View {
            width: 402.0,
            height: 874.0,
            scale: 3.0,
        };
        let capped = phone.drawing(2.0);
        assert_eq!((capped.width, capped.height), (804, 1748));
        assert_eq!(capped.pixel_ratio, 2.0);
        let full = phone.drawing(3.0);
        assert_eq!((full.width, full.height), (1206, 2622));
    }

    #[test]
    fn a_window_under_the_cap_draws_every_pixel() {
        let window = View {
            width: 960.0,
            height: 540.0,
            scale: 2.0,
        };
        assert_eq!(window.drawing(2.0).width, 1920);
        let plain = View {
            scale: 1.0,
            ..window
        };
        assert_eq!(plain.drawing(2.0).width, 960);
    }

    #[test]
    fn a_view_with_no_size_yet_draws_one_pixel() {
        let none = View {
            width: 0.0,
            height: 0.0,
            scale: 3.0,
        };
        let drawing = none.drawing(2.0);
        assert_eq!((drawing.width, drawing.height), (1, 1));
        assert!(drawing.pixel_ratio.is_finite() && drawing.pixel_ratio > 0.0);
        let broken = View {
            width: f32::NAN,
            height: -5.0,
            scale: f32::NAN,
        };
        assert_eq!(broken.drawing(2.0).width, 1);
    }

    #[test]
    fn rounding_follows_the_page() {
        // 393.5 points at 2× rounds to 787 pixels, and the ratio is measured after it.
        let odd = View {
            width: 393.5,
            height: 852.25,
            scale: 2.0,
        };
        let drawing = odd.drawing(2.0);
        assert_eq!((drawing.width, drawing.height), (787, 1705));
        assert!((drawing.pixel_ratio - 787.0 / 393.5).abs() < 1e-6);
    }
}
