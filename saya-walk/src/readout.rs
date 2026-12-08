//! The walk's readout (the additions plan, checkpoint 9): the frame's time and its draws, in a
//! corner inside the safe area, and with B the boxes of every copy the camera keeps, drawn over
//! the finished frame by saya-gfx's overlay, text and lines, so nothing in it is tone mapped or
//! bloomed.
//!
//! Its font is a file of the walk's own (`assets/fonts/`, DM Mono, under the SIL Open Font
//! License), read by name at the start like the pictures and the models, and kept for a start
//! again after a lost device. Its glyphs are made at the drawing's pixels per point, so the text is
//! sharp on a desktop, a Retina screen and a phone alike.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use glam::Mat4;
use saya_gfx::instances::InstanceBatch;
use saya_gfx::lines::{LineList, Lines};
use saya_gfx::overlay::{Atlas, AtlasKind, Overlay, Quad};
use saya_gfx::text::{Font, TextAtlas};
use saya_run::Insets;

use crate::{WalkError, look};

thread_local! {
    /// Every font read so far, by name, kept for a start again after a lost device.
    static READ: RefCell<HashMap<String, Rc<Vec<u8>>>> = RefCell::default();
}

/// The file named `name`, read (or as it was kept); an error names it.
async fn read_font(name: &str) -> Result<Rc<Vec<u8>>, WalkError> {
    if let Some(bytes) = READ.with(|read| read.borrow().get(name).cloned()) {
        return Ok(bytes);
    }
    let bytes = Rc::new(
        saya_run::files::read(name)
            .await
            .map_err(|e| WalkError::Font(e.to_string()))?,
    );
    READ.with(|read| read.borrow_mut().insert(name.to_owned(), Rc::clone(&bytes)));
    Ok(bytes)
}

/// The readout and the boxes, and what draws them.
pub struct Readout {
    overlay: Overlay,
    white: Atlas,
    glyphs: Atlas,
    text: TextAtlas,
    panel: InstanceBatch<Quad>,
    letters: InstanceBatch<Quad>,
    lines: Lines,
    /// The text laid out last, and its panel's place (points).
    said: String,
    panel_rect: [f32; 4],
}

impl Readout {
    /// Reads the font and builds the overlay's and the lines' pipelines for every format in
    /// `formats` (the screen's, a capture's).
    pub async fn load(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        formats: &[wgpu::TextureFormat],
    ) -> Result<Self, WalkError> {
        let bytes = read_font(look::READOUT_FONT).await?;
        let font = Font::from_bytes(&bytes)
            .map_err(|e| WalkError::Font(format!("{}: {e}", look::READOUT_FONT)))?;
        let text = TextAtlas::new(device, font, look::GLYPH_ATLAS);
        let overlay = Overlay::new(device, formats);
        let white = overlay.white(device, queue);
        let glyphs = overlay.atlas(device, "glyphs", text.view(), AtlasKind::Coverage);
        Ok(Self {
            white,
            glyphs,
            text,
            panel: InstanceBatch::new(device, "readout panel", 1),
            letters: InstanceBatch::new(device, "readout text", 32),
            lines: Lines::new(device, formats),
            overlay,
            said: String::new(),
            panel_rect: [0.0; 4],
        })
    }

    /// Lays out `said` in the top left corner inside `insets`, on a drawing `size` pixels big at
    /// `scale` pixels a point, on a panel; and writes `boxes`, drawn through `view_proj`.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        said: &str,
        size: (u32, u32),
        scale: f32,
        insets: Insets,
        boxes: &LineList,
        view_proj: Mat4,
    ) {
        self.overlay.set_screen(queue, size, scale);
        let pad = look::READOUT_PAD;
        let at = [
            insets.left + look::READOUT_MARGIN + pad,
            insets.top + look::READOUT_MARGIN + pad,
        ];
        let laid = self.text.layout(
            said,
            at,
            look::READOUT_SIZE,
            scale,
            look::READOUT_TEXT_COLOR,
        );
        self.text.upload(queue);
        self.letters.write(device, queue, &laid.quads);
        self.panel_rect = [
            at[0] - pad,
            at[1] - pad,
            laid.size[0] + 2.0 * pad,
            laid.size[1] + 2.0 * pad,
        ];
        self.panel.write(
            device,
            queue,
            &[Quad::solid(self.panel_rect, look::READOUT_PANEL_COLOR)],
        );
        self.lines.write(device, queue, boxes, view_proj);
        self.said = said.to_owned();
    }

    /// Draws the boxes, the panel and the text over `target` (a `format` texture) as it stands;
    /// returns the draws.
    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) -> u32 {
        let mut pass = Overlay::begin_pass(encoder, target);
        self.lines.draw(&mut pass, format)
            + self
                .overlay
                .draw(&mut pass, format, &self.white, &self.panel)
            + self
                .overlay
                .draw(&mut pass, format, &self.glyphs, &self.letters)
    }

    /// The text laid out last.
    pub fn said(&self) -> &str {
        &self.said
    }

    /// Where its panel is (points: left, top, width, height).
    pub fn panel(&self) -> [f32; 4] {
        self.panel_rect
    }

    /// The boxes' lines written last.
    pub fn box_lines(&self) -> u32 {
        self.lines.written()
    }
}

/// What the readout says: the frame's time (smoothed, in milliseconds; a dash before the first
/// frame, as in a capture drawn alone) and the draws it took.
pub fn said(frame_ms: Option<f32>, draws: u32) -> String {
    let time = frame_ms.map_or_else(|| "–".to_owned(), |ms| format!("{ms:.1}"));
    format!("{time} ms · {draws} draws")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_the_frame_s_time_and_its_draws() {
        assert_eq!(said(Some(16.66), 152), "16.7 ms · 152 draws");
        assert_eq!(said(None, 9), "– ms · 9 draws");
    }
}
