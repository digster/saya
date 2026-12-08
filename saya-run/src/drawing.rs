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
    /// How far in from each edge the view is clear of a phone's notch, rounded corners and home
    /// bar (the additions plan, checkpoint 2): what an app keeps its buttons and text inside. The
    /// scene still draws to the edges. None on a desktop.
    pub insets: Insets,
}

impl View {
    /// A view `width` × `height` points at `scale` pixels a point, with no insets.
    pub const fn new(width: f32, height: f32, scale: f32) -> Self {
        Self {
            width,
            height,
            scale,
            insets: Insets::NONE,
        }
    }
}

/// How far in from each of a view's edges, in points, the screen is clear of what covers it: a
/// phone's safe area, as UIKit's `safeAreaInsets` and a page's `env(safe-area-inset-*)` give it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Insets {
    /// None: the whole view is clear, as on a desktop.
    pub const NONE: Insets = Insets {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.0,
    };

    /// The insets a shell or a page passes, each kept finite and not below zero.
    pub fn clean(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        let clean = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        Self {
            top: clean(top),
            right: clean(right),
            bottom: clean(bottom),
            left: clean(left),
        }
    }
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
        let phone = View::new(402.0, 874.0, 3.0);
        let capped = phone.drawing(2.0);
        assert_eq!((capped.width, capped.height), (804, 1748));
        assert_eq!(capped.pixel_ratio, 2.0);
        let full = phone.drawing(3.0);
        assert_eq!((full.width, full.height), (1206, 2622));
    }

    #[test]
    fn a_window_under_the_cap_draws_every_pixel() {
        let window = View::new(960.0, 540.0, 2.0);
        assert_eq!(window.drawing(2.0).width, 1920);
        let plain = View {
            scale: 1.0,
            ..window
        };
        assert_eq!(plain.drawing(2.0).width, 960);
    }

    #[test]
    fn a_view_with_no_size_yet_draws_one_pixel() {
        let none = View::new(0.0, 0.0, 3.0);
        let drawing = none.drawing(2.0);
        assert_eq!((drawing.width, drawing.height), (1, 1));
        assert!(drawing.pixel_ratio.is_finite() && drawing.pixel_ratio > 0.0);
        let broken = View::new(f32::NAN, -5.0, f32::NAN);
        assert_eq!(broken.drawing(2.0).width, 1);
    }

    #[test]
    fn a_shells_insets_are_kept_finite_and_not_below_zero() {
        assert_eq!(View::new(390.0, 844.0, 3.0).insets, Insets::NONE);
        let notch = Insets::clean(47.0, 0.0, 34.0, f32::NAN);
        assert_eq!(
            notch,
            Insets {
                top: 47.0,
                right: 0.0,
                bottom: 34.0,
                left: 0.0
            }
        );
        assert_eq!(Insets::clean(-1.0, f32::INFINITY, 0.0, 2.0).right, 0.0);
        assert_eq!(Insets::clean(-1.0, 0.0, 0.0, 2.0).top, 0.0);
    }

    #[test]
    fn rounding_follows_the_page() {
        // 393.5 points at 2× rounds to 787 pixels, and the ratio is measured after it.
        let odd = View::new(393.5, 852.25, 2.0);
        let drawing = odd.drawing(2.0);
        assert_eq!((drawing.width, drawing.height), (787, 1705));
        assert!((drawing.pixel_ratio - 787.0 / 393.5).abs() < 1e-6);
    }
}
