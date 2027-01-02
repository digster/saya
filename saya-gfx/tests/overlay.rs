//! What's drawn over the frame (the additions plan, checkpoint 9), on a GPU: text at scales of 1, 2
//! and 3, each glyph's pixels the same as fontdue's own glyph made at that scale's size, texel for
//! pixel (sharp: made at its size, never stretched), on whole pixels though it was placed at a
//! fraction of a point; a solid quad covering exactly its points' pixels, standing or turned; and a
//! line through a camera's view. Runs where the machine has an adapter (a Mac, or Linux's lavapipe on Vulkan);
//! elsewhere it says so and passes.

use glam::{Mat4, Vec3};
use saya_gfx::capture::{Image, Readback};
use saya_gfx::gpu::{Gpu, GpuRequest};
use saya_gfx::instances::InstanceBatch;
use saya_gfx::lines::{LineList, Lines};
use saya_gfx::overlay::{AtlasKind, Overlay, Quad};
use saya_gfx::text::{Font, TextAtlas};

/// A plain, not sRGB, target: a glyph's coverage over black reads back as itself.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const FONT: &[u8] = include_bytes!("fixtures/fonts/DMMono-Regular.ttf");
/// The drawing's size in points.
const POINTS: (u32, u32) = (120, 40);
const TEXT: &str = "Ag|7";
const SIZE: f32 = 14.0;
/// Where the text is placed: a fraction of a point off, which must still land on whole pixels.
const AT: [f32; 2] = [3.3, 2.7];

fn gpu() -> Option<Gpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    match pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default())) {
        Ok(gpu) => Some(gpu),
        Err(error) => {
            eprintln!("no GPU here ({error}): the overlay isn't drawn");
            None
        }
    }
}

/// A `width` × `height` target cleared black, drawn into by `draw` in the overlay's pass, and
/// read back.
fn drawn(
    gpu: &Gpu,
    (width, height): (u32, u32),
    draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
) -> Image {
    let (device, queue) = (&gpu.device, &gpu.queue);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("overlay test"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("black"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    {
        let mut pass = Overlay::begin_pass(&mut encoder, &view);
        draw(&mut pass);
    }
    let readback = Readback::record(device, &mut encoder, &texture).expect("an RGBA texture");
    queue.submit([encoder.finish()]);
    let read = readback.read();
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    pollster::block_on(read).expect("the frame reads back")
}

/// Checks each of `laid`'s glyphs (of `text` at `size` points, `scale` pixels a point) in `image`
/// (`size_px` pixels): on whole pixels, and its pixels fontdue's own glyph at that size. Returns
/// which pixels the glyphs cover.
fn assert_glyphs_drawn(
    font: &Font,
    image: &Image,
    size_px: (u32, u32),
    laid: &saya_gfx::text::Laid,
    text: &str,
    size: f32,
    scale: f32,
) -> Vec<bool> {
    let drawn: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    assert_eq!(laid.quads.len(), drawn.len(), "a quad a glyph of {text:?}");
    let mut inside = vec![false; (size_px.0 * size_px.1) as usize];
    for (quad, &character) in laid.quads.iter().zip(&drawn) {
        let (metrics, coverage) = font.rasterize(character, size * scale);
        let [x, y, w, h] = quad.rect.map(|v| v * scale);
        for v in [x, y, w, h] {
            assert!(
                (v - v.round()).abs() < 1e-3,
                "{character:?} at {scale}: {v} px"
            );
        }
        let (x, y) = (x.round() as u32, y.round() as u32);
        assert_eq!(
            (w.round() as usize, h.round() as usize),
            (metrics.width, metrics.height)
        );
        for row in 0..metrics.height as u32 {
            for column in 0..metrics.width as u32 {
                let want = coverage[(row * metrics.width as u32 + column) as usize];
                let got = image.pixel(x + column, y + row)[0];
                assert!(
                    want.abs_diff(got) <= 1,
                    "{character:?} at scale {scale}, texel ({column}, {row}): \
                     {got} drawn, {want} made"
                );
                inside[((y + row) * size_px.0 + x + column) as usize] = true;
            }
        }
    }
    inside
}

/// `laid` drawn over black at `scale` from `atlas`'s glyphs, on a drawing of `POINTS`.
fn draw_laid(
    gpu: &Gpu,
    overlay: &Overlay,
    text: &TextAtlas,
    laid: &saya_gfx::text::Laid,
    scale: f32,
) -> ((u32, u32), Image) {
    let (device, queue) = (&gpu.device, &gpu.queue);
    let atlas = overlay.atlas(device, "glyphs", text.view(), AtlasKind::Coverage);
    let mut quads = InstanceBatch::new(device, "text", laid.quads.len());
    quads.write(device, queue, &laid.quads);
    let size = (
        (POINTS.0 as f32 * scale).round() as u32,
        (POINTS.1 as f32 * scale).round() as u32,
    );
    overlay.set_screen(queue, size, scale);
    let image = drawn(gpu, size, |pass| {
        overlay.draw(pass, FORMAT, &atlas, &quads);
    });
    (size, image)
}

// soccer-sim's screens lost their text after a window was resized by hand: drawn within a budget
// of pixels, each frame of the drag had a new pixels-per-point, each frame's glyphs were new
// ones, and the atlas filled. An atlas keeps one scale's glyphs and starts over at another.
#[test]
fn a_resize_never_fills_the_atlas() {
    let Some(gpu) = gpu() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let overlay = Overlay::new(device, &[FORMAT]);
    let font = Font::from_bytes(FONT).expect("the test's font reads");
    let mut text = TextAtlas::new(device, Font::from_bytes(FONT).unwrap(), 128);
    let words = "Score 3:2";
    // A drag from one pixel a point to two, a frame at each step.
    for step in 0..=40 {
        let scale = 1.0 + step as f32 / 40.0;
        let laid = text.layout(words, AT, SIZE, scale, [1.0; 4]);
        text.upload(queue);
        assert_eq!(
            laid.quads.len(),
            words.chars().filter(|c| !c.is_whitespace()).count(),
            "every glyph laid out at {scale} pixels a point"
        );
        assert!(
            text.glyphs() <= words.chars().count(),
            "{} glyphs held at {scale}: only this scale's",
            text.glyphs()
        );
        if step % 10 == 0 {
            let (size, image) = draw_laid(&gpu, &overlay, &text, &laid, scale);
            assert_glyphs_drawn(&font, &image, size, &laid, words, SIZE, scale);
        }
    }
}

// Too many glyphs at one scale: what doesn't fit isn't drawn in that frame, and the atlas starts
// over once the frame's glyphs are written, so the next frame's text is drawn whole.
#[test]
fn a_full_atlas_starts_over_after_its_frame() {
    let Some(gpu) = gpu() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let overlay = Overlay::new(device, &[FORMAT]);
    let font = Font::from_bytes(FONT).expect("the test's font reads");
    let mut text = TextAtlas::new(device, Font::from_bytes(FONT).unwrap(), 64);
    let crowd = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let laid = text.layout(crowd, AT, 24.0, 1.0, [1.0; 4]);
    assert!(
        laid.quads.len() < crowd.len(),
        "a 64-texel atlas holds fewer than 26 glyphs of 24 px ({})",
        laid.quads.len()
    );
    text.upload(queue);
    // The next frame: a text that fits, drawn whole and right.
    let words = "Ag|7";
    let laid = text.layout(words, AT, SIZE, 1.0, [1.0; 4]);
    text.upload(queue);
    let (size, image) = draw_laid(&gpu, &overlay, &text, &laid, 1.0);
    assert_glyphs_drawn(&font, &image, size, &laid, words, SIZE, 1.0);
    // And `clear` starts it over by hand.
    assert!(text.glyphs() > 0);
    text.clear();
    assert_eq!(text.glyphs(), 0);
    let laid = text.layout(words, AT, SIZE, 1.0, [1.0; 4]);
    text.upload(queue);
    let (size, image) = draw_laid(&gpu, &overlay, &text, &laid, 1.0);
    assert_glyphs_drawn(&font, &image, size, &laid, words, SIZE, 1.0);
}

#[test]
fn text_is_made_at_each_scale_and_drawn_texel_for_pixel() {
    let Some(gpu) = gpu() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let overlay = Overlay::new(device, &[FORMAT]);
    let font = Font::from_bytes(FONT).expect("the test's font reads");
    let mut glyph_heights = Vec::new();
    for scale in [1.0_f32, 2.0, 3.0] {
        let mut text = TextAtlas::new(device, Font::from_bytes(FONT).unwrap(), 256);
        let laid = text.layout(TEXT, AT, SIZE, scale, [1.0; 4]);
        text.upload(queue);
        assert_eq!(laid.quads.len(), TEXT.chars().count(), "a quad a glyph");
        let atlas = overlay.atlas(device, "glyphs", text.view(), AtlasKind::Coverage);
        let mut quads = InstanceBatch::new(device, "text", laid.quads.len());
        quads.write(device, queue, &laid.quads);
        let size = (
            (POINTS.0 as f32 * scale) as u32,
            (POINTS.1 as f32 * scale) as u32,
        );
        overlay.set_screen(queue, size, scale);
        let image = drawn(&gpu, size, |pass| {
            assert_eq!(overlay.draw(pass, FORMAT, &atlas, &quads), 1, "one call");
        });

        // Each glyph on whole pixels, its pixels fontdue's own glyph at this scale's size.
        let inside = assert_glyphs_drawn(&font, &image, size, &laid, TEXT, SIZE, scale);
        for (quad, character) in laid.quads.iter().zip(TEXT.chars()) {
            if character == '|' {
                glyph_heights.push(quad.rect[3] * scale);
            }
        }
        // Nothing drawn outside the glyphs.
        for (i, pixel) in image.rgba.chunks_exact(4).enumerate() {
            if !inside[i] {
                assert_eq!(pixel[0], 0, "a pixel outside every glyph at scale {scale}");
            }
        }
    }
    // Made again at each scale, never stretched: the bar is two and three times as tall.
    let [one, two, three] = glyph_heights[..] else {
        unreachable!()
    };
    assert!((two / one - 2.0).abs() < 0.15, "{one} then {two}");
    assert!((three / one - 3.0).abs() < 0.2, "{one} then {three}");
}

#[test]
fn a_font_measures_what_an_atlas_lays_out() {
    let Some(gpu) = gpu() else {
        return;
    };
    let font = Font::from_bytes(FONT).expect("the test's font reads");
    let mut text = TextAtlas::new(&gpu.device, Font::from_bytes(FONT).unwrap(), 512);
    for words in ["", "A", "To Ty AV", "one\nand a longer line\ntwo"] {
        for scale in [1.0, 2.0] {
            let laid = text.layout(words, AT, SIZE, scale, [1.0; 4]);
            let measured = font.width(words, SIZE);
            assert!(
                (laid.size[0] - measured).abs() < 1e-3,
                "{words:?} at {scale}: {measured} measured, {} laid out",
                laid.size[0]
            );
        }
    }
    // A capital stands on the baseline: its bottom is the ascent below the box's top, to the
    // pixel it's placed on.
    let laid = text.layout("H", [0.0, 10.0], SIZE, 1.0, [1.0; 4]);
    let [_, y, _, height] = laid.quads[0].rect;
    let baseline = 10.0 + font.ascent(SIZE);
    assert!(
        (y + height - baseline).abs() <= 0.5,
        "{} and {baseline}",
        y + height
    );
}

#[test]
fn a_solid_quad_covers_its_points_pixels_and_a_line_its_path() {
    let Some(gpu) = gpu() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let overlay = Overlay::new(device, &[FORMAT]);
    let white = overlay.white(device, queue);
    let scale = 2.0;
    let size = (POINTS.0 * 2, POINTS.1 * 2);
    overlay.set_screen(queue, size, scale);
    let mut quads = InstanceBatch::new(device, "panel", 1);
    // 10 points in and 5 down, 20 by 8: pixels 20 to 59 across, 10 to 25 down, at half alpha.
    quads.write(
        device,
        queue,
        &[Quad::solid([10.0, 5.0, 20.0, 8.0], [1.0, 0.0, 0.0, 0.5])],
    );
    // A line across the middle, through a camera looking along −Z at the origin.
    let mut list = LineList::new();
    list.line(
        Vec3::new(-1.0, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        [0.0, 1.0, 0.0, 1.0],
    );
    let view_proj = glam::camera::rh::proj::directx::orthographic(-1.0, 1.0, -1.0, 1.0, 0.1, 10.0)
        * glam::camera::rh::view::look_to_mat4(Vec3::new(0.0, 0.0, 5.0), Vec3::NEG_Z, Vec3::Y);
    let mut lines = Lines::new(device, &[FORMAT]);
    lines.write(device, queue, &list, view_proj * Mat4::IDENTITY);
    assert_eq!(lines.written(), 1);
    let image = drawn(&gpu, size, |pass| {
        overlay.draw(pass, FORMAT, &white, &quads);
        lines.draw(pass, FORMAT);
    });
    for y in 0..size.1 {
        for x in 0..size.0 {
            let red = image.pixel(x, y)[0];
            let inside = (20..60).contains(&x) && (10..26).contains(&y);
            if inside {
                assert!((127..=129).contains(&red), "({x}, {y}): {red}");
            } else {
                assert_eq!(red, 0, "({x}, {y}) is outside the quad");
            }
        }
    }
    // The line: one row of green, at the middle, across the drawing (its last pixel may be left
    // out, as a line's end is).
    let green = |y: u32| (0..size.0).filter(|&x| image.pixel(x, y)[1] == 255).count() as u32;
    let rows: Vec<u32> = (0..size.1).filter(|&y| green(y) > 0).collect();
    assert_eq!(rows.len(), 1, "one row of the line: {rows:?}");
    assert!(rows[0].abs_diff(size.1 / 2) <= 1, "at the middle: {rows:?}");
    assert!(green(rows[0]) >= size.0 - 1, "across: {}", green(rows[0]));
}

/// `quads` of plain red over black, on a drawing of `POINTS` at two pixels a point: which pixels
/// are red, as (x, y).
fn red(gpu: &Gpu, overlay: &Overlay, quads: &[Quad]) -> Vec<(u32, u32)> {
    let (device, queue) = (&gpu.device, &gpu.queue);
    let white = overlay.white(device, queue);
    let size = (POINTS.0 * 2, POINTS.1 * 2);
    overlay.set_screen(queue, size, 2.0);
    let mut batch = InstanceBatch::new(device, "turned", quads.len());
    batch.write(device, queue, quads);
    let image = drawn(gpu, size, |pass| {
        overlay.draw(pass, FORMAT, &white, &batch);
    });
    (0..size.1)
        .flat_map(|y| (0..size.0).map(move |x| (x, y)))
        .filter(|&(x, y)| image.pixel(x, y)[0] == 255)
        .collect()
}

#[test]
fn a_turned_quad_goes_clockwise_about_its_point_and_an_unturned_one_stays() {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
    let Some(gpu) = gpu() else {
        return;
    };
    let overlay = Overlay::new(&gpu.device, &[FORMAT]);
    let colour = [1.0, 0.0, 0.0, 1.0];
    // 20 points by 6, from (30, 10).
    let quad = Quad::solid([30.0, 10.0, 20.0, 6.0], colour);
    let pixels = |x: std::ops::Range<u32>, y: std::ops::Range<u32>| -> Vec<(u32, u32)> {
        y.flat_map(|y| x.clone().map(move |x| (x, y))).collect()
    };
    // Left as it is, its own pixels, a turn of nothing about anywhere the same.
    assert_eq!(red(&gpu, &overlay, &[quad]), pixels(60..100, 20..32));
    let nothing = quad.turned(0.0, [7.0, 3.0]);
    assert_eq!(red(&gpu, &overlay, &[nothing]), pixels(60..100, 20..32));
    // A quarter turn clockwise about its top left: what ran right runs down, and what ran down
    // runs left, so it's 6 wide to the left of (30, 10) and 20 down. (A pixel each way, for where
    // a quarter turn's own rounding lands its edges.)
    let quarter = quad.turned(FRAC_PI_2, [30.0, 10.0]);
    let turned = red(&gpu, &overlay, &[quarter]);
    let (left, right) = (48, 60);
    for &(x, y) in &turned {
        assert!(
            (left - 1..=right).contains(&x) && (19..=60).contains(&y),
            "({x}, {y})"
        );
    }
    for at in pixels(left + 1..right - 1, 21..59) {
        assert!(turned.contains(&at), "{at:?} is inside it");
    }
    // An eighth about its own middle keeps its middle and its size, and leans: its right end is
    // lower than its left.
    let eighth = quad.turned(FRAC_PI_4, quad.centre());
    let turned = red(&gpu, &overlay, &[eighth]);
    let (area, count) = (40.0 * 12.0, turned.len() as f32);
    assert!(
        (count / area - 1.0).abs() < 0.05,
        "{count} of {area} pixels"
    );
    let mean = |of: fn(&(u32, u32)) -> u32| {
        turned.iter().map(|at| of(at) as f32 + 0.5).sum::<f32>() / count
    };
    assert!((mean(|at| at.0) - 80.0).abs() < 0.5 && (mean(|at| at.1) - 26.0).abs() < 0.5);
    let end = |right: bool| {
        let ends = turned.iter().filter(|at| (at.0 >= 80) == right);
        let (sum, n) = ends.fold((0, 0), |(sum, n), at| (sum + at.1, n + 1));
        sum / n
    };
    assert!(
        end(true) > end(false) + 8,
        "{} and {}",
        end(true),
        end(false)
    );
}
