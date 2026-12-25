//! Crisp 12px pixel font renderer for the 240x160 Battle Chip GP dialogue box.
//! Uses the repository's bundled Fusion Pixel 12px Simplified Chinese font
//! (covering Simplified Chinese, Japanese Kana/Kanji, and ASCII).

use std::collections::HashMap;
use std::sync::OnceLock;
use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::Format;
use swash::FontRef;

static PACKED_FONT: &[u8] =
    include_bytes!("../../saito-render/fonts/fusion-pixel/fusion-pixel-12px-monospaced-zh_hans.woff2");

static UNPACKED_FONT: OnceLock<Vec<u8>> = OnceLock::new();

fn font_bytes() -> &'static [u8] {
    UNPACKED_FONT.get_or_init(|| {
        wuff::decompress_woff2(PACKED_FONT).expect("bundled fusion-pixel woff2 decompresses")
    })
}

struct Glyph {
    left: i32,
    top: i32,
    w: usize,
    h: usize,
    advance: i32,
    alpha: Vec<u8>,
}

pub struct PixelFont {
    scaler: ScaleContext,
    cache: HashMap<char, Glyph>,
}

impl Default for PixelFont {
    fn default() -> Self {
        Self::new()
    }
}

impl PixelFont {
    pub fn new() -> Self {
        Self {
            scaler: ScaleContext::new(),
            cache: HashMap::new(),
        }
    }

    fn glyph(&mut self, ch: char) -> &Glyph {
        if !self.cache.contains_key(&ch) {
            let font = FontRef::from_index(font_bytes(), 0).expect("valid bundled font");
            let gid = font.charmap().map(ch);
            let mut scaler = self.scaler.builder(font).size(12.0).build();
            let advance = font
                .metrics(&[])
                .units_per_em
                .max(1);
            let raw_adv = font.glyph_metrics(&[]).advance_width(gid);
            let adv_px = ((raw_adv * 12.0 / f32::from(advance)).round() as i32).max(6);
            let rendered = Render::new(&[Source::Outline])
                .format(Format::Alpha)
                .render(&mut scaler, gid);
            let g = match rendered {
                Some(img) => Glyph {
                    left: img.placement.left,
                    top: img.placement.top,
                    w: img.placement.width as usize,
                    h: img.placement.height as usize,
                    advance: adv_px,
                    alpha: img.data,
                },
                None => Glyph {
                    left: 0,
                    top: 0,
                    w: 0,
                    h: 0,
                    advance: if ch == ' ' { 6 } else { adv_px },
                    alpha: Vec::new(),
                },
            };
            self.cache.insert(ch, g);
        }
        &self.cache[&ch]
    }

    /// Draw wrapped crisp 12px pixel text inside `[x0..x0+max_w, y0..y0+max_h]`
    /// onto a `240x160` RGBA8 framebuffer.
    ///
    /// Inline color codes:
    /// - `\x01`: switch to `blue_ink` (P2 Navi/Chip names)
    /// - `\x03`: switch to `red_ink` (P1 Navi/Chip names, critical/delete emphasis)
    /// - `\x02`: reset to default `color`
    ///
    /// When `max_chars` is `Some(limit)`, stops after `limit` visible characters
    /// (control codes and newlines do not consume the typewriter budget).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_wrapped_rich(
        &mut self,
        rgba: &mut [u8],
        frame_w: usize,
        frame_h: usize,
        x0: i32,
        y0: i32,
        max_w: i32,
        max_h: i32,
        color: [u8; 4],
        blue_ink: [u8; 4],
        red_ink: [u8; 4],
        max_chars: Option<usize>,
        text: &str,
    ) {
        let line_h = 15;
        let baseline_offset = 11;
        let mut pen_x = x0;
        let mut pen_y = y0;
        let mut cur_color = color;
        let mut drawn = 0usize;

        for ch in text.chars() {
            if ch == '\x01' {
                cur_color = blue_ink;
                continue;
            }
            if ch == '\x03' {
                cur_color = red_ink;
                continue;
            }
            if ch == '\x02' {
                cur_color = color;
                continue;
            }
            if ch == '\n' {
                pen_x = x0;
                pen_y += line_h;
                if pen_y + 12 > y0 + max_h {
                    break;
                }
                continue;
            }
            if let Some(limit) = max_chars
                && drawn >= limit
            {
                break;
            }
            let adv = self.glyph(ch).advance;
            if pen_x > x0 && pen_x + adv > x0 + max_w {
                pen_x = x0;
                pen_y += line_h;
                if pen_y + 12 > y0 + max_h {
                    break;
                }
            }
            let g = self.glyph(ch);
            let gx0 = pen_x + g.left;
            let gy0 = pen_y + baseline_offset - g.top;
            for py in 0..g.h {
                let dy = gy0 + py as i32;
                if dy < y0 || dy >= y0 + max_h || dy < 0 || dy >= frame_h as i32 {
                    continue;
                }
                for px in 0..g.w {
                    if g.alpha[py * g.w + px] < 96 {
                        continue;
                    }
                    let dx = gx0 + px as i32;
                    if dx < x0 || dx >= x0 + max_w || dx < 0 || dx >= frame_w as i32 {
                        continue;
                    }
                    let di = (dy as usize * frame_w + dx as usize) * 4;
                    rgba[di..di + 4].copy_from_slice(&cur_color);
                }
            }
            pen_x += g.advance;
            drawn += 1;
        }
    }

    /// Draw wrapped crisp 12px pixel text inside `[x0..x0+max_w, y0..y0+max_h]`
    /// onto a `240x160` RGBA8 framebuffer. Supports `\x01` / `\x02` inline color
    /// toggles (`highlight` for Navi/Chip names, `color` for normal text).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_wrapped_styled(
        &mut self,
        rgba: &mut [u8],
        frame_w: usize,
        frame_h: usize,
        x0: i32,
        y0: i32,
        max_w: i32,
        max_h: i32,
        color: [u8; 4],
        highlight: [u8; 4],
        text: &str,
    ) {
        self.draw_wrapped_rich(
            rgba, frame_w, frame_h, x0, y0, max_w, max_h, color, highlight, highlight, None, text,
        );
    }

    /// Draw wrapped crisp 12px pixel text in a single color.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_wrapped(
        &mut self,
        rgba: &mut [u8],
        frame_w: usize,
        frame_h: usize,
        x0: i32,
        y0: i32,
        max_w: i32,
        max_h: i32,
        color: [u8; 4],
        text: &str,
    ) {
        self.draw_wrapped_styled(
            rgba, frame_w, frame_h, x0, y0, max_w, max_h, color, color, text,
        );
    }

    /// Draw a centered small outlined pixel popup string (e.g. `-50`, `+50`, `MISS`, `GUARD`).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_popup(
        &mut self,
        rgba: &mut [u8],
        frame_w: usize,
        frame_h: usize,
        center_x: i32,
        top_y: i32,
        color: [u8; 4],
        outline: [u8; 4],
        text: &str,
    ) {
        let total_w: i32 = text.chars().map(|ch| self.glyph(ch).advance).sum();
        let mut pen_x = center_x - total_w / 2;
        let baseline = top_y + 10;
        for ch in text.chars() {
            let (left, top, w, h, adv, alpha) = {
                let g = self.glyph(ch);
                (g.left, g.top, g.w, g.h, g.advance, g.alpha.clone())
            };
            let gx0 = pen_x + left;
            let gy0 = baseline - top;
            // 1px dark outline
            for py in 0..h {
                for px in 0..w {
                    if alpha[py * w + px] < 96 {
                        continue;
                    }
                    for (ox, oy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (1, 1)] {
                        let dx = gx0 + px as i32 + ox;
                        let dy = gy0 + py as i32 + oy;
                        if (0..frame_w as i32).contains(&dx) && (0..frame_h as i32).contains(&dy) {
                            let di = (dy as usize * frame_w + dx as usize) * 4;
                            rgba[di..di + 4].copy_from_slice(&outline);
                        }
                    }
                }
            }
            // Foreground ink
            for py in 0..h {
                for px in 0..w {
                    if alpha[py * w + px] < 96 {
                        continue;
                    }
                    let dx = gx0 + px as i32;
                    let dy = gy0 + py as i32;
                    if (0..frame_w as i32).contains(&dx) && (0..frame_h as i32).contains(&dy) {
                        let di = (dy as usize * frame_w + dx as usize) * 4;
                        rgba[di..di + 4].copy_from_slice(&color);
                    }
                }
            }
            pen_x += adv;
        }
    }
}
