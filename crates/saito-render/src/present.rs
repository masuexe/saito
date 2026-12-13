//! Showing a frame at the output's size: the picture (160 rows of 240
//! columns or more, `Frame::width`) scaled up, then its text items drawn
//! over it at the output's resolution (the window and the PNG writer,
//! [`write_png`], share this).
//!
//! The scaling policy: the picture takes the largest whole multiple of its
//! size that fits the output, centered on black, so every frame pixel is
//! the same square of output pixels whatever the window's size; only an
//! output smaller than the frame gets a fractional (shrunk) picture. Text
//! is drawn at the same placement and scale.

use crate::compose::to_rgb;
use crate::render::Frame;
use crate::vfont::TextRenderer;
use std::path::Path;

/// Where the frame lands in the output: its top left, its size and the
/// output pixels a frame pixel takes; and the frame's columns and rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f32,
    pub columns: i32,
    pub rows: i32,
}

impl Placement {
    /// A frame `columns` wide and `rows` tall in an output of `w` by `h`
    /// pixels, by the policy above.
    pub fn fit(columns: usize, rows: usize, w: usize, h: usize) -> Placement {
        let k = (w / columns).min(h / rows);
        let (width, height, scale) = if k >= 1 {
            (columns * k, rows * k, k as f32)
        } else {
            let s = (w as f32 / columns as f32).min(h as f32 / rows as f32);
            (((columns as f32 * s) as usize).max(1), ((rows as f32 * s) as usize).max(1), s)
        };
        let (x, y) = ((w - width.min(w)) as i32 / 2, (h - height.min(h)) as i32 / 2);
        Placement { x, y, width: width as i32, height: height as i32, scale, columns: columns as i32, rows: rows as i32 }
    }

    /// The frame pixel an output pixel shows, if it shows one.
    pub fn frame_pixel(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let (dx, dy) = (x - self.x, y - self.y);
        if dx < 0 || dy < 0 || dx >= self.width || dy >= self.height {
            return None;
        }
        Some((dx * self.columns / self.width, dy * self.rows / self.height))
    }
}

/// Reusable per-frame scratch buffers for [`present_with_scratch`], avoiding
/// repeated large heap allocations (notably the output-sized overlay depth
/// `cover` buffer, which at 720p/1080p otherwise triggers `mmap`/`munmap`
/// page-fault churn every frame).
#[derive(Default)]
pub struct PresentScratch {
    cover: Vec<u32>,
    panel_cover: Vec<u32>,
    columns: Vec<usize>,
    nudged: Vec<bool>,
    glided: Vec<usize>,
    colors: Vec<u32>,
    moved: Vec<u32>,
    background: Vec<u32>,
    shows: Vec<bool>,
    moved_shows: Vec<bool>,
}

/// Output placement for an independently-scaled [`crate::custom::CustomPanel`]
/// within the battle frame's [`Placement`]: keeps 1:1 with the battle scale when
/// the battle height fits the panel (`place.height / panel.height >= place.scale`),
/// and scales down cleanly to fill `place.height` otherwise.
pub fn panel_placement(place: &Placement, panel: &crate::custom::CustomPanel) -> Placement {
    let scale = place.scale.min(place.height as f32 / panel.height.max(1) as f32);
    let width = ((panel.width as f32 * scale).round() as i32).max(1);
    let height = ((panel.height as f32 * scale).round() as i32).max(1).min(place.height);
    let x = if panel.right_aligned { place.x + place.width - width } else { place.x };
    Placement { x, y: place.y, width, height, scale, columns: panel.width as i32, rows: panel.height as i32 }
}

/// Draw `frame` into `out` (0RGB, `w` by `h` pixels): the picture scaled
/// as [`Placement::fit`] places it, black around it, and with `text` its
/// text items over it.
pub fn present(frame: &Frame, text: Option<&mut TextRenderer>, out: &mut [u32], w: usize, h: usize) -> Placement {
    let mut scratch = PresentScratch::default();
    present_with_scratch(frame, text, out, w, h, &mut scratch)
}

/// [`present`], reusing `scratch` across frames so steady-state presentation
/// performs no output-sized allocations.
pub fn present_with_scratch(
    frame: &Frame,
    mut text: Option<&mut TextRenderer>,
    out: &mut [u32],
    w: usize,
    h: usize,
    scratch: &mut PresentScratch,
) -> Placement {
    let place = Placement::fit(frame.width(), frame.height(), w, h);
    clear_around(&place, out, w, h);
    draw_picture(frame, &place, out, w, scratch);
    // (The overlays' depth keys on the output pixels they draw, for the text
    // layer's items behind them: an emblem spinning over a window drawn as
    // shapes. Only populated when there is text to composite over them.)
    let has_text = text.is_some() && !frame.text.is_empty();
    let has_panels = !frame.custom_panels.is_empty();
    let mut use_cover = false;
    if !frame.overlays.is_empty() {
        if has_text || has_panels {
            scratch.cover.resize(out.len(), u32::MAX);
            scratch.cover.fill(u32::MAX);
            crate::smooth::draw_overlays_covering(
                &frame.overlays,
                &frame.depth,
                frame.nudge.as_ref(),
                frame.lift.as_ref(),
                &place,
                out,
                w,
                Some(&mut scratch.cover),
            );
            use_cover = true;
        } else {
            crate::smooth::draw_overlays_covering(
                &frame.overlays,
                &frame.depth,
                frame.nudge.as_ref(),
                frame.lift.as_ref(),
                &place,
                out,
                w,
                None,
            );
        }
    }
    if has_panels {
        let front_panel_depth = frame.custom_panels.iter().map(|p| p.depth_key).min().unwrap_or(u32::MAX);
        let mut front_text: Vec<crate::textlayer::TextItem> = Vec::new();
        if let Some(t) = text.as_deref_mut()
            && !frame.text.is_empty()
        {
            if let Some(d) = &frame.drawings {
                t.rasters.prepare_all(d, place.scale);
            }
            let (front, back): (Vec<_>, Vec<_>) = frame.text.iter().cloned().partition(|item| item.depth < front_panel_depth);
            front_text = front;
            if !back.is_empty() {
                t.draw_over(&back, &frame.depth, use_cover.then_some(&scratch.cover[..]), &place, out, w);
            }
        }
        draw_custom_panels(frame, &place, use_cover, text.as_deref_mut(), out, w, scratch);
        if let Some(t) = text.as_deref_mut()
            && !front_text.is_empty()
        {
            if let Some(d) = &frame.drawings {
                t.rasters.prepare_all(d, place.scale);
            }
            t.draw_over(&front_text, &frame.depth, use_cover.then_some(&scratch.cover[..]), &place, out, w);
        }
    } else if let Some(t) = text
        && !frame.text.is_empty()
    {
        // (The drawings rasterized at this scale before the first
        // is drawn: once, or again away from the frames when it changes.)
        if let Some(d) = &frame.drawings {
            t.rasters.prepare_all(d, place.scale);
        }
        t.draw_over(&frame.text, &frame.depth, use_cover.then_some(&scratch.cover[..]), &place, out, w);
    }
    if let Some(drag) = &frame.drag {
        crate::custom::draw_drag_visual(drag, &place, out, w);
    }
    place
}

fn draw_custom_panels(
    frame: &Frame,
    place: &Placement,
    use_cover: bool,
    mut text: Option<&mut TextRenderer>,
    out: &mut [u32],
    w: usize,
    scratch: &mut PresentScratch,
) {
    use crate::smooth::{lifted_row, nudged_column};
    let out_h = if w > 0 { out.len() / w } else { 0 };
    let frame_w = frame.width();
    let frame_h = frame.height();
    for panel in &frame.custom_panels {
        if panel.width == 0 || panel.height == 0 {
            continue;
        }
        let pplace = panel_placement(place, panel);
        let (clip_x0, clip_x1) = match panel.clip_x {
            Some([cx0, cx1]) => (
                (place.x + (cx0 as i64 * place.width as i64 / place.columns.max(1) as i64) as i32).max(place.x),
                (place.x + (cx1 as i64 * place.width as i64 / place.columns.max(1) as i64) as i32).min(place.x + place.width),
            ),
            None => (place.x, place.x + place.width),
        };
        let has_panel_text = text.is_some() && !panel.text.is_empty();
        let mut any_occluded = panel.clip_x.is_some();
        if has_panel_text {
            scratch.panel_cover.resize(out.len(), u32::MAX);
            scratch.panel_cover.fill(u32::MAX);
        }
        let x_start = pplace.x.max(0);
        let x_end = (pplace.x + pplace.width).min(w as i32);
        let y_start = pplace.y.max(0);
        let y_end = (pplace.y + pplace.height).min(out_h as i32);
        for oy in y_start..y_end {
            let py = (((oy - pplace.y) as i64 * panel.height as i64) / pplace.height.max(1) as i64).clamp(0, panel.height as i64 - 1) as usize;
            let bdy = oy - place.y;
            let fy = if bdy >= 0 && bdy < place.height {
                ((bdy as i64 * frame_h as i64) / place.height.max(1) as i64).clamp(0, frame_h as i64 - 1) as usize
            } else {
                0
            };
            let lifted = frame.lift.as_ref().filter(|l| bdy >= 0 && bdy < place.height && lifted_row(l, bdy, place));
            let row_off = oy as usize * w;
            let prow_off = py * panel.width;
            for ox in x_start..x_end {
                if ox < clip_x0 || ox >= clip_x1 {
                    if has_panel_text {
                        scratch.panel_cover[row_off + ox as usize] = 0;
                    }
                    continue;
                }
                let bdx = ox - place.x;
                let mut front = u32::MAX;
                if bdx >= 0 && bdx < place.width && bdy >= 0 && bdy < place.height {
                    let fx = ((bdx as i64 * frame_w as i64) / place.width.max(1) as i64).clamp(0, frame_w as i64 - 1) as usize;
                    let idx = fy * frame_w + fx;
                    front = match (lifted, frame.nudge.as_ref()) {
                        (Some(l), _) => l.depth[idx],
                        (None, Some(n)) if nudged_column(n, bdx, place) => n.depth[idx],
                        _ => frame.depth[idx],
                    };
                    if use_cover {
                        front = front.min(scratch.cover[row_off + ox as usize]);
                    }
                }
                if front < panel.depth_key {
                    any_occluded = true;
                    if has_panel_text {
                        scratch.panel_cover[row_off + ox as usize] = 0;
                    }
                    continue;
                }
                let px = (((ox - pplace.x) as i64 * panel.width as i64) / pplace.width.max(1) as i64).clamp(0, panel.width as i64 - 1) as usize;
                if let Some(color) = panel.pixels[prow_off + px] {
                    out[row_off + ox as usize] = to_rgb(color);
                }
            }
        }
        if let Some(t) = text.as_deref_mut()
            && !panel.text.is_empty()
        {
            if let Some(d) = &frame.drawings {
                t.rasters.prepare_all(d, pplace.scale);
            }
            t.draw_over(&panel.text, &panel.depth, any_occluded.then_some(&scratch.panel_cover[..]), &pplace, out, w);
        }
    }
}

/// Black in `out` (`w` by `h` pixels) around the picture's place, which
/// [`draw_picture`] covers whole.
fn clear_around(place: &Placement, out: &mut [u32], w: usize, h: usize) {
    let (x, y) = (place.x as usize, place.y as usize);
    let (right, bottom) = ((x + place.width as usize).min(w), (y + place.height as usize).min(h));
    out[..y * w].fill(0);
    out[bottom * w..h * w].fill(0);
    for row in out[y * w..bottom * w].chunks_exact_mut(w) {
        row[..x].fill(0);
        row[right..].fill(0);
    }
}

/// The frame pixel output pixel `d` of a span of `span` over `size` frame
/// pixels falls in, its place taken in sixteenths of a frame pixel and
/// `sub` sixteenths on (a glide's).
fn sixteenths(d: i32, size: usize, span: i32, sub: u8) -> usize {
    ((d as i64 * 16 * size as i64 / span as i64) as usize + sub as usize) / 16
}

/// The frame's picture into `out` (`w` pixels a row) where `place` puts
/// it: each output pixel the frame pixel it shows; the nudged frame's on
/// the output columns that show it (`smooth::Nudge`); the lifted frame's on
/// the output rows that show it (`smooth::Lift`; the gauge's nudge is on
/// the others); and a glide's (`Glide`) where the frame's pixel is the
/// background's (or the backdrop's): the background a part of a pixel on,
/// at the output's resolution, each output pixel the background pixel its
/// place, in sixteenths of a frame pixel, plus the glide's falls in.
///
/// (What an output column shows is worked out once a frame, a frame row's
/// colors once a row; an output row that shows what the row above it shows,
/// the same frame row the same way and the same row of the glide, is that
/// row copied.)
fn draw_picture(frame: &Frame, place: &Placement, out: &mut [u32], w: usize, scratch: &mut PresentScratch) {
    use crate::compose::BACKDROP_DEPTH;
    use crate::smooth::{lifted_row, nudged_column};
    let width = place.width as usize;
    let frame_width = frame.width();
    // By output column: the frame column it shows, whether it shows the
    // nudged frame, and the glide's column (reusing scratch buffers across frames).
    scratch.columns.clear();
    scratch.columns.extend((0..place.width).map(|dx| (dx * frame_width as i32 / place.width) as usize));
    scratch.nudged.clear();
    if let Some(n) = &frame.nudge {
        scratch.nudged.extend((0..place.width).map(|dx| nudged_column(n, dx, place)));
    }
    scratch.glided.clear();
    if let Some(g) = &frame.glide {
        scratch.glided.extend((0..place.width).map(|dx| sixteenths(dx, frame_width, place.width, g.sub.0).min(g.width - 1)));
    }
    // A frame row's colors and the nudged frame's, the glide's row's, and
    // where each frame shows the glide.
    let glide_width = frame.glide.as_ref().map_or(0, |g| g.width);
    scratch.colors.resize(frame_width, 0);
    scratch.moved.resize(frame_width, 0);
    scratch.background.resize(glide_width, 0);
    scratch.shows.resize(frame_width, false);
    scratch.moved_shows.resize(frame_width, false);
    let columns = &scratch.columns;
    let nudged = &scratch.nudged;
    let glided = &scratch.glided;
    let colors = &mut scratch.colors[..frame_width];
    let moved = &mut scratch.moved[..frame_width];
    let background = &mut scratch.background[..glide_width];
    let shows = &mut scratch.shows[..frame_width];
    let moved_shows = &mut scratch.moved_shows[..frame_width];
    let mut above = None;
    for dy in 0..place.height {
        let fy = (dy * place.rows / place.height) as usize;
        let lifted = frame.lift.as_ref().filter(|l| lifted_row(l, dy, place));
        let gy = frame.glide.as_ref().map(|g| sixteenths(dy, frame.height(), place.height, g.sub.1).min(g.height() - 1));
        let at = (place.y + dy) as usize * w + place.x as usize;
        let shown = (fy, lifted.is_some(), gy);
        if above == Some(shown) {
            out.copy_within(at - w..at - w + width, at);
            continue;
        }
        above = Some(shown);
        let (pixels, depth) = match lifted {
            Some(l) => (&l.pixels, &l.depth),
            None => (&frame.pixels, &frame.depth),
        };
        let nudge = frame.nudge.as_ref().filter(|_| lifted.is_none());
        let row = fy * frame_width..(fy + 1) * frame_width;
        for (c, &p) in colors.iter_mut().zip(&pixels[row.clone()]) {
            *c = to_rgb(p);
        }
        let line = &mut out[at..at + width];
        match nudge {
            Some(n) => {
                for (c, &p) in moved.iter_mut().zip(&n.pixels[row.clone()]) {
                    *c = to_rgb(p);
                }
                for ((o, &fx), &on) in line.iter_mut().zip(columns).zip(nudged) {
                    *o = if on { moved[fx] } else { colors[fx] };
                }
            }
            None => {
                for (o, &fx) in line.iter_mut().zip(columns) {
                    *o = colors[fx];
                }
            }
        }
        let (Some(g), Some(gy)) = (&frame.glide, gy) else { continue };
        for (c, &p) in background.iter_mut().zip(&g.pixels[gy * glide_width..(gy + 1) * glide_width]) {
            *c = to_rgb(p);
        }
        let glides = |d: u32| d == g.depth || d == BACKDROP_DEPTH;
        for (s, &d) in shows.iter_mut().zip(&depth[row.clone()]) {
            *s = glides(d);
        }
        match nudge {
            Some(n) => {
                for (s, &d) in moved_shows.iter_mut().zip(&n.depth[row]) {
                    *s = glides(d);
                }
                for (((o, &fx), &on), &gx) in line.iter_mut().zip(columns).zip(nudged).zip(glided) {
                    if if on { moved_shows[fx] } else { shows[fx] } {
                        *o = background[gx];
                    }
                }
            }
            None => {
                for ((o, &fx), &gx) in line.iter_mut().zip(columns).zip(glided) {
                    if shows[fx] {
                        *o = background[gx];
                    }
                }
            }
        }
    }
}

/// Write a frame as an RGB PNG, scaled up by an integer factor, with its
/// text items drawn at that scale by `text` ([`present`]).
pub fn write_png(path: &Path, frame: &Frame, scale: usize, text: Option<&mut TextRenderer>) -> std::io::Result<()> {
    let scale = scale.max(1);
    let (w, h) = (frame.width() * scale, frame.height() * scale);
    let mut out = vec![0u32; w * h];
    present(frame, text, &mut out, w, h);
    write_rgb_png(path, &out, w, h)
}

/// Write 0RGB pixels, `w` by `h`, as an RGB PNG.
pub fn write_rgb_png(path: &Path, out: &[u32], w: usize, h: usize) -> std::io::Result<()> {
    let rgb: Vec<u8> = out.iter().flat_map(|&c| [(c >> 16) as u8, (c >> 8) as u8, c as u8]).collect();
    let file = std::io::BufWriter::new(saito_files::File::create(path)?);
    let mut enc = png::Encoder::new(file, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(std::io::Error::other)?;
    writer.write_image_data(&rgb).map_err(std::io::Error::other)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compose::{HEIGHT, WIDTH};

    #[test]
    fn whole_multiples_centered_and_shrunk_only_below_one() {
        assert_eq!(Placement::fit(WIDTH, HEIGHT, 960, 640), Placement { x: 0, y: 0, width: 960, height: 640, scale: 4.0, columns: 240, rows: 160 });
        // A window between multiples: the largest that fits, centered.
        let p = Placement::fit(WIDTH, HEIGHT, 1000, 700);
        assert_eq!((p.x, p.y, p.width, p.height, p.scale), (20, 30, 960, 640, 4.0));
        assert_eq!(p.frame_pixel(20, 30), Some((0, 0)));
        assert_eq!(p.frame_pixel(23, 33), Some((0, 0)));
        assert_eq!(p.frame_pixel(24, 33), Some((1, 0)));
        assert_eq!(p.frame_pixel(19, 30), None);
        assert_eq!(p.frame_pixel(980, 30), None);
        // Smaller than the frame: shrunk to fit.
        let p = Placement::fit(WIDTH, HEIGHT, 120, 100);
        assert_eq!((p.x, p.y, p.width, p.height, p.scale), (0, 10, 120, 80, 0.5));
        assert_eq!(p.frame_pixel(119, 89), Some((238, 158)));
    }

    #[test]
    fn a_frame_scales_by_whole_pixels() {
        let mut pixels = vec![0u16; WIDTH * HEIGHT];
        pixels[0] = 0x001F;
        pixels[WIDTH + 1] = 0x7C00;
        let frame = Frame { pixels, depth: vec![0; WIDTH * HEIGHT], text: Vec::new(), glide: None, ..Frame::default() };
        let (w, h) = (2 * WIDTH + 10, 2 * HEIGHT);
        let mut out = vec![0xABCDEF; w * h];
        present(&frame, None, &mut out, w, h);
        assert_eq!(out[0], 0, "the border is black");
        assert_eq!(out[5], to_rgb(0x001F));
        assert_eq!(out[w + 6], to_rgb(0x001F));
        assert_eq!(out[2 * w + 7], to_rgb(0x7C00));
        assert_eq!(out[7], to_rgb(0));
    }

    /// A glide shows the background a part of a pixel on, at the output's
    /// resolution, where the frame shows the background or the backdrop;
    /// what is in front of it stays on the frame's pixels.
    #[test]
    fn a_glide_moves_the_background_by_parts_of_a_pixel() {
        use crate::compose::{BACKDROP_DEPTH, depth_key};
        use crate::render::Glide;
        // The background's columns colored by their x; the frame shows it
        // at its whole pixels, a sprite over its column 3.
        let bg_depth = depth_key(3, 2, 0);
        let mut pixels: Vec<u16> = (0..WIDTH * HEIGHT).map(|i| (i % WIDTH) as u16).collect();
        let mut depth = vec![bg_depth; WIDTH * HEIGHT];
        pixels[3] = 0x7FFF;
        depth[3] = depth_key(0, 0, 1);
        depth[4] = BACKDROP_DEPTH;
        let glide = Glide { pixels: (0..(WIDTH + 1) * (HEIGHT + 1)).map(|i| (i % (WIDTH + 1)) as u16).collect(), width: WIDTH + 1, sub: (8, 0), depth: bg_depth };
        let mut frame = Frame { pixels, depth, text: Vec::new(), glide: None, ..Frame::default() };
        let (w, h) = (2 * WIDTH, 2 * HEIGHT);
        let mut still = vec![0; w * h];
        present(&frame, None, &mut still, w, h);
        frame.glide = Some(glide);
        let mut moved = vec![0; w * h];
        present(&frame, None, &mut moved, w, h);
        let row = |out: &[u32]| out[..10].to_vec();
        assert_eq!(row(&still), [0, 0, 1, 1, 2, 2, 0x7FFF, 0x7FFF, 4, 4].map(to_rgb));
        // Half a pixel on: each output pixel a column further, half the time;
        // the sprite's stays; the backdrop's glides.
        assert_eq!(row(&moved), [0, 1, 1, 2, 2, 3, 0x7FFF, 0x7FFF, 4, 5].map(to_rgb));
    }

    /// The picture as `present` drew it before what depends on a column or
    /// a row alone was worked out once (each output pixel's color, nudge
    /// and glide on its own, the whole output cleared first): kept to hold
    /// [`draw_picture`] to it.
    fn picture_one_pixel_at_a_time(frame: &Frame, out: &mut [u32], w: usize, h: usize) {
        use crate::compose::BACKDROP_DEPTH;
        let place = Placement::fit(WIDTH, HEIGHT, w, h);
        out[..w * h].fill(0);
        let columns: Vec<usize> = (0..place.width).map(|dx| (dx * WIDTH as i32 / place.width) as usize).collect();
        let nudged: Vec<bool> = match &frame.nudge {
            Some(n) => (0..place.width).map(|dx| crate::smooth::nudged_column(n, dx, &place)).collect(),
            None => Vec::new(),
        };
        for dy in 0..place.height {
            let fy = (dy * HEIGHT as i32 / place.height) as usize;
            let lifted = frame.lift.as_ref().filter(|l| crate::smooth::lifted_row(l, dy, &place));
            let (pixels, depth) = match lifted {
                Some(l) => (&l.pixels, &l.depth),
                None => (&frame.pixels, &frame.depth),
            };
            let nudge = frame.nudge.as_ref().filter(|_| lifted.is_none());
            let row = &pixels[fy * WIDTH..(fy + 1) * WIDTH];
            let at = (place.y + dy) as usize * w + place.x as usize;
            let line = &mut out[at..at + place.width as usize];
            for (o, &fx) in line.iter_mut().zip(&columns) {
                *o = to_rgb(row[fx]);
            }
            if let Some(n) = nudge {
                let moved = &n.pixels[fy * WIDTH..(fy + 1) * WIDTH];
                for ((o, &fx), _) in line.iter_mut().zip(&columns).zip(&nudged).filter(|(_, n)| **n) {
                    *o = to_rgb(moved[fx]);
                }
            }
            let Some(g) = &frame.glide else { continue };
            let depth = &depth[fy * WIDTH..(fy + 1) * WIDTH];
            let sixteenths = |d: i32, size: usize, span: i32, sub: u8| ((d as i64 * 16 * size as i64 / span as i64) as usize + sub as usize) / 16;
            let gy = sixteenths(dy, HEIGHT, place.height, g.sub.1).min(HEIGHT);
            let moved = nudge.map(|n| &n.depth[fy * WIDTH..(fy + 1) * WIDTH]);
            let source = &g.pixels[gy * (WIDTH + 1)..(gy + 1) * (WIDTH + 1)];
            for (dx, o) in line.iter_mut().enumerate() {
                let fx = (dx as i32 * WIDTH as i32 / place.width) as usize;
                let depth = match moved {
                    Some(m) if nudged[dx] => m,
                    _ => depth,
                };
                if depth[fx] == g.depth || depth[fx] == BACKDROP_DEPTH {
                    let gx = sixteenths(dx as i32, WIDTH, place.width, g.sub.0).min(WIDTH);
                    *o = to_rgb(source[gx]);
                }
            }
        }
    }

    /// The picture is, pixel for pixel, what working out each output pixel
    /// on its own makes: frames of every kind of motion (a glide, a nudge, a
    /// lift, each alone and together, at random parts of a pixel) at whole
    /// multiples, between them (centered on black) and shrunk.
    #[test]
    fn the_picture_is_each_pixel_worked_out_on_its_own() {
        use crate::compose::{BACKDROP_DEPTH, depth_key};
        use crate::render::Glide;
        use crate::smooth::{Lift, Nudge};
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let mut random = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let background = depth_key(3, 2, 0);
        let keys = [background, BACKDROP_DEPTH, depth_key(0, 0, 1), depth_key(1, 1, 0)];
        let sizes = [(240, 160), (480, 320), (720, 480), (960, 640), (1440, 960), (1000, 700), (963, 641), (500, 333), (120, 100), (200, 150), (239, 159)];
        for case in 0..32u32 {
            let mut pixels = |n: usize| (0..n).map(|_| (random() & 0x7FFF) as u16).collect::<Vec<u16>>();
            let (frame_pixels, glide_pixels, nudge_pixels, lift_pixels) = (pixels(WIDTH * HEIGHT), pixels((WIDTH + 1) * (HEIGHT + 1)), pixels(WIDTH * HEIGHT), pixels(WIDTH * HEIGHT));
            let mut depth = || (0..WIDTH * HEIGHT).map(|_| keys[(random() % 4) as usize]).collect::<Vec<u32>>();
            let (frame_depth, nudge_depth, lift_depth) = (depth(), depth(), depth());
            let mut sub = |n: u64| (random() % n) as u8;
            let (glide_sub, nudge_sub) = ((sub(16), sub(16)), sub(16));
            let lift_sub = (random() % 0x10000) as i32;
            let frame = Frame {
                pixels: frame_pixels,
                depth: frame_depth,
                glide: (case % 2 == 0).then(|| Glide { pixels: glide_pixels, width: WIDTH + 1, sub: glide_sub, depth: background }),
                nudge: (case % 4 < 2).then(|| Nudge { pixels: nudge_pixels, depth: nudge_depth, sub: nudge_sub }),
                lift: (case % 8 < 4).then(|| Lift { pixels: lift_pixels, depth: lift_depth, sub: lift_sub }),
                ..Frame::default()
            };
            for (w, h) in sizes {
                let (mut now, mut before) = (vec![0xABCDEF; w * h], vec![0x123456; w * h]);
                present(&frame, None, &mut now, w, h);
                picture_one_pixel_at_a_time(&frame, &mut before, w, h);
                assert!(now == before, "case {case} at {w}x{h}: {} pixels differ", now.iter().zip(&before).filter(|(a, b)| a != b).count());
            }
        }
    }

    /// A lift shows the lifted frame on the output rows whose middle, its
    /// part of a pixel further down, is in the next frame row: half a pixel
    /// at twice the frame's size, every second row; at three times, two of
    /// three; at four, two of four. A field whose top is at row 50 in the
    /// frame and 49 lifted shows from the output row a sprite's part half a
    /// pixel up from row 50 starts on.
    #[test]
    fn a_lift_steps_the_field_with_the_sprites_on_it() {
        use crate::smooth::{Lift, lifted_row};
        let lift = Lift { pixels: Vec::new(), depth: Vec::new(), sub: 0x8000 };
        for (scale, rows) in [(2, vec![false, true]), (3, vec![false, true, true]), (4, vec![false, false, true, true])] {
            let place = Placement::fit(WIDTH, HEIGHT, scale * WIDTH, scale * HEIGHT);
            let seen: Vec<bool> = (0..scale as i32).map(|dy| lifted_row(&lift, 30 * scale as i32 + dy, &place)).collect();
            assert_eq!(seen, rows, "at {scale} times");
        }
        let (field, sky) = (0x03E0, 0x001F);
        let picture = |top: usize| (0..WIDTH * HEIGHT).map(|i| if i / WIDTH >= top { field } else { sky }).collect::<Vec<u16>>();
        let frame = Frame {
            pixels: picture(50),
            depth: vec![0; WIDTH * HEIGHT],
            lift: Some(Lift { pixels: picture(49), depth: vec![0; WIDTH * HEIGHT], sub: 0x8000 }),
            ..Frame::default()
        };
        let (w, h) = (3 * WIDTH, 3 * HEIGHT);
        let mut out = vec![0; w * h];
        present(&frame, None, &mut out, w, h);
        let first = (0..h).find(|&y| out[y * w] == to_rgb(field)).unwrap();
        // (The overlay's first row: its texel row 0 from the output row whose
        // middle is past 49.5 frame rows.)
        let part = (0..h).find(|&y| (y as f64 + 0.5) / 3.0 - 49.5 >= 0.0).unwrap();
        assert_eq!((first, part), (148, 148));
    }

    /// A nudge shows on the output pixels left of its part of a pixel, and
    /// the frame's own on the rest: a half pixel at twice the frame's size,
    /// the left output pixel of each; a quarter at four times, the first of
    /// four.
    #[test]
    fn a_nudge_shows_left_of_its_part_of_a_pixel() {
        use crate::smooth::Nudge;
        let (here, moved) = (0x001F, 0x7C00);
        let frame = |sub| Frame {
            pixels: vec![here; WIDTH * HEIGHT],
            depth: vec![0; WIDTH * HEIGHT],
            nudge: Some(Nudge { pixels: vec![moved; WIDTH * HEIGHT], depth: vec![0; WIDTH * HEIGHT], sub }),
            ..Frame::default()
        };
        for (scale, sub, row) in [(2, 8, vec![moved, here, moved, here]), (4, 4, vec![moved, here, here, here, moved])] {
            let (w, h) = (scale * WIDTH, scale * HEIGHT);
            let mut out = vec![0; w * h];
            present(&frame(sub), None, &mut out, w, h);
            assert_eq!(out[w..w + row.len()].to_vec(), row.iter().map(|&c| to_rgb(c)).collect::<Vec<_>>(), "at {scale} times");
        }
    }

    #[test]
    fn present_with_scratch_matches_fresh_present_across_reused_frames() {
        let mut scratch = PresentScratch::default();
        let (w, h) = (2 * WIDTH, 2 * HEIGHT);
        let mut out_a = vec![0u32; w * h];
        let mut out_b = vec![0u32; w * h];
        for fill in [0x001Fu16, 0x03E0, 0x7C00] {
            let frame = Frame {
                pixels: vec![fill; WIDTH * HEIGHT],
                depth: vec![0; WIDTH * HEIGHT],
                ..Frame::default()
            };
            present(&frame, None, &mut out_a, w, h);
            present_with_scratch(&frame, None, &mut out_b, w, h, &mut scratch);
            assert_eq!(out_a, out_b);
            assert!(scratch.cover.is_empty(), "cover stays unallocated when no text/overlays need it");
        }
    }

    #[test]
    fn panel_placement_scales_independently_when_taller_than_frame_and_stays_1to1_when_tall_enough() {
        use crate::custom::CustomPanel;
        let panel = CustomPanel {
            width: 120,
            height: 176,
            pixels: vec![None; 120 * 176],
            depth: vec![u32::MAX; 120 * 176],
            text: Vec::new(),
            depth_key: 100,
            right_aligned: false,
            clip_x: None,
        };
        // 240x160 at 4x (960x640): panel is 176px tall > 160px frame, so it scales down to fit height (640px).
        let place_gba = Placement::fit(WIDTH, HEIGHT, 960, 640);
        let p_gba = panel_placement(&place_gba, &panel);
        assert_eq!((p_gba.x, p_gba.y, p_gba.height), (0, 0, 640));
        assert!((p_gba.scale - (640.0 / 176.0)).abs() < 1e-4, "got {}", p_gba.scale);
        assert_eq!(p_gba.width, (120.0 * 640.0 / 176.0_f32).round() as i32);

        // 347x199 at 3x: panel fits vertically without shrinking, so it stays 1:1 with battle pixels.
        let place_wide = Placement::fit(347, 199, 347 * 3, 199 * 3);
        let p_wide = panel_placement(&place_wide, &panel);
        assert_eq!((p_wide.x, p_wide.y, p_wide.width, p_wide.height), (0, 0, 120 * 3, 176 * 3));
        assert!((p_wide.scale - 3.0).abs() < 1e-4);

        // Right-aligned panel hugs the right edge of `place`.
        let mut right_panel = panel;
        right_panel.right_aligned = true;
        let p_right = panel_placement(&place_gba, &right_panel);
        assert_eq!(p_right.x + p_right.width, place_gba.x + place_gba.width);
        assert_eq!(p_right.y, place_gba.y);
    }

    #[test]
    fn custom_panel_composites_independently_and_respects_depth_occlusion_and_clip() {
        use crate::custom::CustomPanel;
        let bg = 0x001Fu16; // red in BGR555
        let fg = 0x03E0u16; // green in BGR555
        let front = 0x7C00u16; // blue in BGR555
        let mut pixels = vec![bg; WIDTH * HEIGHT];
        let mut depth = vec![200u32; WIDTH * HEIGHT];
        // Put an occluding dialogue box at battle pixels x=0..20, y=0..20 in front of panel (depth 50 < 100).
        for y in 0..20 {
            for x in 0..20 {
                pixels[y * WIDTH + x] = front;
                depth[y * WIDTH + x] = 50;
            }
        }
        let panel = CustomPanel {
            width: 120,
            height: 176,
            pixels: vec![Some(fg); 120 * 176],
            depth: vec![100; 120 * 176],
            text: Vec::new(),
            depth_key: 100,
            right_aligned: false,
            clip_x: Some([0, 80]),
        };
        let frame = Frame { pixels, depth, custom_panels: vec![panel], ..Frame::default() };
        let (w, h) = (4 * WIDTH, 4 * HEIGHT);
        let mut out = vec![0u32; w * h];
        present(&frame, None, &mut out, w, h);
        // Inside occluding region (battle pixel (5,5) -> output (20,20)): front wins over panel.
        assert_eq!(out[20 * w + 20], to_rgb(front));
        // Inside panel & clip_x (battle pixel (40,40) -> output (160,160)): panel wins over bg.
        assert_eq!(out[160 * w + 160], to_rgb(fg));
        // Outside clip_x ([0, 80) -> output x >= 320): clipped, bg stays.
        assert_eq!(out[160 * w + 340], to_rgb(bg));
        // Bottom row of output (y = 639, x = 160): panel fills all the way to the bottom edge.
        assert_eq!(out[639 * w + 160], to_rgb(fg));
    }
}
