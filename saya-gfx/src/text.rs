//! Text over the frame (the additions plan, checkpoint 9, behind the `text` feature): a font's
//! glyphs made by fontdue (A8) at the size they're drawn in pixels, kept in a coverage atlas, and
//! laid out as the overlay's quads ([`crate::overlay`]).
//!
//! Sharp at any scale: a glyph is made at its size in points times the screen's pixels per point,
//! and every glyph's corner lands on a whole pixel, so the atlas is drawn texel for pixel, read
//! with no filtering. At a scale of 2 the same text is made again at twice the pixels, never
//! stretched from 1.
//!
//! What it lays out is a run of characters on lines broken at `\n`, kerned as the font says, left
//! to right, unshaped: Latin, Greek, Cyrillic and the like read right; scripts that join or
//! reorder their letters (Arabic, Devanagari) don't (A8). The project brings the font, read by
//! name like any file of its own.
//!
//! An atlas holds one scale's glyphs, and never fills for good. Laid out at another pixels per
//! point, it starts over: a drawing within a budget of pixels has a new scale every frame of a
//! resize, whose glyphs would otherwise pile up until none fit (soccer-sim's screens lost their
//! text so). And when a frame's glyphs don't all fit, those that don't aren't drawn in that frame,
//! and the atlas starts over once [`TextAtlas::upload`] has written the frame's, so the next frame
//! makes only what it lays out. Lay a frame's text out at one scale, then upload once.

use std::collections::HashMap;

use crate::overlay::Quad;

/// What went wrong reading a font.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontError(pub String);

impl std::fmt::Display for FontError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the font couldn't be read: {}", self.0)
    }
}

impl std::error::Error for FontError {}

/// A font: a TrueType or OpenType file's glyphs and metrics.
pub struct Font(fontdue::Font);

impl std::fmt::Debug for Font {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Font").field(&self.0.name()).finish()
    }
}

impl Font {
    /// The font in `bytes` (a `.ttf` or `.otf` file's).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, FontError> {
        fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())
            .map(Self)
            .map_err(|e| FontError(e.to_string()))
    }

    /// The glyph for `character` at `pixels` a em: its metrics and coverage, a byte a pixel, rows
    /// from the top (fontdue's own rasterizing, as the atlas keeps it).
    pub fn rasterize(&self, character: char, pixels: f32) -> (fontdue::Metrics, Vec<u8>) {
        self.0.rasterize(character, pixels)
    }

    /// How wide `text`'s widest line is at `size` a em, in `size`'s own unit, kerned as
    /// [`TextAtlas::layout`] lays it out. It needs no GPU and no atlas: a screen is laid out round
    /// its words before any is drawn.
    pub fn width(&self, text: &str, size: f32) -> f32 {
        text.split('\n')
            .map(|line| {
                let mut before: Option<char> = None;
                let mut wide = 0.0;
                for character in line.chars() {
                    wide += before
                        .and_then(|before| self.0.horizontal_kern(before, character, size))
                        .unwrap_or(0.0);
                    wide += self.0.metrics(character, size).advance_width;
                    before = Some(character);
                }
                wide
            })
            .fold(0.0, f32::max)
    }

    /// How far down a line's box its letters stand at `size` a em, in `size`'s own unit: from the
    /// top [`TextAtlas::layout`] places it by to its baseline.
    pub fn ascent(&self, size: f32) -> f32 {
        self.line(size).ascent
    }

    /// The font's line at `size` a em: its own, or for a font that says nothing of it, an em over
    /// the baseline and a fifth more a line.
    fn line(&self, size: f32) -> fontdue::LineMetrics {
        self.0
            .horizontal_line_metrics(size)
            .unwrap_or(fontdue::LineMetrics {
                ascent: size,
                descent: 0.0,
                line_gap: 0.0,
                new_line_size: size * 1.2,
            })
    }
}

/// Where a glyph is in the atlas, and how it sits on the line.
#[derive(Clone, Copy, Debug)]
struct Glyph {
    /// Its texels' top left in the atlas, and its size in texels (and pixels).
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    /// From the pen to its bitmap's left edge, and from the baseline up to its bitmap's bottom, in
    /// pixels.
    left: i32,
    bottom: i32,
}

/// Text laid out: its quads, and the size of the box it fills (points).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    pub quads: Vec<Quad>,
    pub size: [f32; 2],
}

/// A font's glyphs, made as they're first laid out, in an atlas on the GPU.
pub struct TextAtlas {
    font: Font,
    side: u32,
    pixels: Vec<u8>,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    /// Each glyph made, by character and size (the pixels a em's bits); `None` for one with
    /// nothing to draw (a space).
    glyphs: HashMap<(char, u32), Option<Glyph>>,
    /// The pixels a point its glyphs were made at (the bits of the scale last laid out at).
    scale: Option<u32>,
    /// The shelf the next glyph goes on: its left, its top, and its height so far.
    shelf: (u32, u32, u32),
    /// Whether the pixels changed since they were last written.
    dirty: bool,
    /// Whether a glyph didn't fit since the last upload, which then starts the atlas over.
    full: bool,
}

impl std::fmt::Debug for TextAtlas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextAtlas")
            .field("font", &self.font)
            .field("side", &self.side)
            .field("glyphs", &self.glyphs.len())
            .finish()
    }
}

/// Texels left clear round each glyph in the atlas.
const GAP: u32 = 1;

impl TextAtlas {
    /// An atlas `side` texels square (an `R8Unorm` texture) for `font`'s glyphs.
    pub fn new(device: &wgpu::Device, font: Font, side: u32) -> Self {
        let side = side.max(16);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glyphs"),
            size: wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            font,
            side,
            pixels: vec![0; (side * side) as usize],
            texture,
            view,
            glyphs: HashMap::new(),
            scale: None,
            shelf: (GAP, GAP, 0),
            dirty: true,
            full: false,
        }
    }

    /// The atlas's texture, to bind as an overlay atlas of [`crate::overlay::AtlasKind::Coverage`].
    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    /// The font.
    pub fn font(&self) -> &Font {
        &self.font
    }

    /// How many glyphs it holds (one for each character and size laid out).
    pub fn glyphs(&self) -> usize {
        self.glyphs.len()
    }

    /// Lets go of every glyph: the next layout makes what it needs again. Quads laid out before
    /// are stale after it. The atlas does this itself at a new scale and once it has filled.
    pub fn clear(&mut self) {
        self.glyphs.clear();
        self.shelf = (GAP, GAP, 0);
        self.pixels.fill(0);
        self.dirty = true;
        self.full = false;
    }

    /// `character` at `pixels` a em, made and placed in the atlas if it isn't yet; `None` when it
    /// has nothing to draw, or the atlas is full.
    fn glyph(&mut self, character: char, pixels: f32) -> Option<Glyph> {
        let key = (character, pixels.to_bits());
        if let Some(glyph) = self.glyphs.get(&key) {
            return *glyph;
        }
        let (metrics, coverage) = self.font.rasterize(character, pixels);
        let (width, height) = (metrics.width as u32, metrics.height as u32);
        if width == 0 || height == 0 {
            self.glyphs.insert(key, None);
            return None;
        }
        // On the shelf, or on a new one under it.
        let (mut x, mut y, mut tallest) = self.shelf;
        if x + width + GAP > self.side {
            (x, y, tallest) = (GAP, y + tallest + GAP, 0);
        }
        if y + height + GAP > self.side || width + 2 * GAP > self.side {
            if !self.full {
                tracing::warn!(
                    "the glyph atlas ({side} texels) is full: {character:?} at {pixels} px isn't \
                     drawn this frame, and the atlas starts over after it",
                    side = self.side
                );
            }
            self.full = true;
            return None;
        }
        for row in 0..height {
            let from = (row * width) as usize;
            let to = ((y + row) * self.side + x) as usize;
            self.pixels[to..to + width as usize]
                .copy_from_slice(&coverage[from..from + width as usize]);
        }
        self.shelf = (x + width + GAP, y, tallest.max(height));
        self.dirty = true;
        let glyph = Glyph {
            x,
            y,
            width,
            height,
            left: metrics.xmin,
            bottom: metrics.ymin,
        };
        self.glyphs.insert(key, Some(glyph));
        Some(glyph)
    }

    /// Lays out `text` in `color` (linear, straight alpha) at `size` points a em, its first line's
    /// box's top left at `at` (points), on a drawing of `scale` pixels a point: each glyph made at
    /// `size × scale` pixels and placed on whole pixels. Lines break at `\n`.
    pub fn layout(
        &mut self,
        text: &str,
        at: [f32; 2],
        size: f32,
        scale: f32,
        color: [f32; 4],
    ) -> Laid {
        let scale = scale.max(1e-3);
        // Another scale's glyphs are no use at this one: start over rather than keep them.
        if self.scale != Some(scale.to_bits()) {
            if !self.glyphs.is_empty() {
                self.clear();
            }
            self.scale = Some(scale.to_bits());
        }
        let pixels = (size * scale).max(1.0);
        let line = self.font.line(pixels);
        let left = (at[0] * scale).round();
        let mut baseline = (at[1] * scale + line.ascent).round();
        let side = self.side as f32;
        let mut laid = Laid::default();
        let mut widest: f32 = 0.0;
        let mut lines = 0;
        for text_line in text.split('\n') {
            lines += 1;
            let mut pen = left;
            let mut before: Option<char> = None;
            for character in text_line.chars() {
                if let Some(before) = before {
                    pen += self
                        .font
                        .0
                        .horizontal_kern(before, character, pixels)
                        .unwrap_or(0.0);
                }
                before = Some(character);
                let advance = self.font.0.metrics(character, pixels).advance_width;
                if let Some(glyph) = self.glyph(character, pixels) {
                    // The glyph's bitmap on whole pixels: its left from the pen, its top from the
                    // baseline (fontdue's ymin is its bottom's height above the baseline).
                    let x = pen.round() + glyph.left as f32;
                    let y = baseline - (glyph.bottom as f32 + glyph.height as f32);
                    laid.quads.push(Quad {
                        rect: [
                            x / scale,
                            y / scale,
                            glyph.width as f32 / scale,
                            glyph.height as f32 / scale,
                        ],
                        uv: [
                            glyph.x as f32 / side,
                            glyph.y as f32 / side,
                            (glyph.x + glyph.width) as f32 / side,
                            (glyph.y + glyph.height) as f32 / side,
                        ],
                        color,
                        ..Quad::default()
                    });
                }
                pen += advance;
            }
            widest = widest.max(pen - left);
            baseline += line.new_line_size.round();
        }
        laid.size = [widest / scale, (line.new_line_size * lines as f32) / scale];
        laid
    }

    /// Writes the glyphs made since the last write to the atlas's texture: once a frame, after
    /// its last layout. If a glyph didn't fit, the atlas then starts over for the next frame (the
    /// texture is written again with what that frame makes; this frame's draw reads what's
    /// written now, as a queue's writes land before the commands submitted after them).
    pub fn upload(&mut self, queue: &wgpu::Queue) {
        self.write(queue);
        if self.full {
            self.clear();
        }
    }

    fn write(&mut self, queue: &wgpu::Queue) {
        if !self.dirty {
            return;
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.side),
                rows_per_image: Some(self.side),
            },
            wgpu::Extent3d {
                width: self.side,
                height: self.side,
                depth_or_array_layers: 1,
            },
        );
        self.dirty = false;
    }
}
