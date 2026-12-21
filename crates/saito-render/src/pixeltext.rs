//! The original's strings where the graphics can't spell the language shown
//! (Chinese, which no GBA ROM has a font for; every game's graphics have both
//! releases' fonts, English's and Japanese's), drawn at their own size
//! into the 240x160 frame in pixel fonts (docs/design/text-rendering.md
//! §15): MuzaiPixel for the 8x16 font's strings (chip names, enemy names,
//! the telop), its hanzi 7 pixels wide in an 8-pixel cell as the game's
//! letters are, and Fusion Pixel 12px for the chatbox's (fonts/muzai-pixel,
//! fonts/fusion-pixel).
//!
//! The places that draw text lay the strings out as the sharp text does
//! (a [`TextSink`](crate::textlayer::TextSink) that measures with
//! [`PixelText::width`], boxes as wide as the text); [`PixelText::draw`]
//! then draws each item where it is, a pixel of a glyph a pixel of the
//! frame, in the item's face color with the original's shadow right and
//! below, faded as the item is and hidden where something in front of it
//! won the pixel. A string is never narrowed. The hanzi end on the row the
//! original's letters end on (on the bar of an enemy's name, in the
//! telop's band). What the game's own font has of a string's plain
//! characters (digits, Latin letters, ASCII's signs) is the game's glyph, as
//! tall as the original's (the pixel fonts' are half-width, smaller); so is
//! a mark of the game's (the stacked EX, SP, DS...: characters of the
//! Private Use Area, §10.5), never the fonts' own glyphs there, which are
//! other things.

use crate::compose::apply_fade;
use crate::render::Frame;
use crate::textlayer::{Align, Rect, TextItem};
use crate::vfont::{Cut, Role};
use saito_assets::Hud;
use std::collections::HashMap;
use std::rc::Rc;
use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::Format;
use swash::{CacheKey, FontRef, GlyphId};

/// Both fonts' pixels an em: their glyphs lie on a 12-pixel grid (1200
/// units an em, 100 a pixel), so at this size a glyph's pixels are whole.
const SIZE: f32 = 12.0;

/// Where a glyph's shadow falls from each of its pixels: right, below, and
/// both (the 8x16 font's directional drop shadow in EXE3–6).
const SHADOW: [(i32, i32); 3] = [(1, 0), (0, 1), (1, 1)];

/// 8-connected 3x3 structuring element for morphological dilation of an
/// all-around pixel outline (EXE2's `HudFont8x16`).
const OUTLINE: [(i32, i32); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

/// Whether `c` is of the Private Use Area: a mark of the game's, which the
/// pack draws.
fn private(c: char) -> bool {
    ('\u{E000}'..='\u{F8FF}').contains(&c)
}

/// Whether the game's own glyph draws `c` where it has one: a mark of the
/// game's, or a plain character (ASCII's).
fn packs(c: char) -> bool {
    private(c) || c.is_ascii_graphic() || c == ' '
}

/// One of the two fonts.
struct Face {
    data: &'static [u8],
    offset: u32,
    key: CacheKey,
    /// Where its hanzi's ink ends, in pixels above the baseline (below it:
    /// negative).
    bottom: f32,
}

impl Face {
    fn new(data: &'static [u8], scaler: &mut ScaleContext) -> Face {
        let f = FontRef::from_index(data, 0).expect("the bundled pixel font parses");
        let mut s = scaler.builder(f).size(SIZE).build();
        let ink = s.scale_outline(f.charmap().map('国')).map(|o| o.bounds());
        let bottom = ink.map_or(0.0, |b| b.min.y);
        Face { data, offset: f.offset, key: f.key, bottom }
    }

    fn font(&self) -> FontRef<'_> {
        FontRef { data: self.data, offset: self.offset, key: self.key }
    }
}

/// A glyph's pixels: 0 clear, 1 its face, 2 its shadow (the game's glyphs
/// draw their own; the fonts' are face alone).
struct Bitmap {
    /// Its first column, right of the pen.
    left: i32,
    /// Its first row: above the baseline (a font's glyph), or down from the
    /// box's top (the game's, drawn where the original's glyph is).
    top: i32,
    w: usize,
    h: usize,
    /// How far it moves the pen (the game's: its cell, or the chatbox
    /// font's advance).
    advance: i32,
    px: Vec<u8>,
}

/// A character laid out: where its glyph goes, from the string's first pen
/// and its box's top.
struct Piece {
    x: i32,
    y: i32,
    glyph: Option<Rc<Bitmap>>,
    /// A font's glyph, which takes the shadow; the game's has its own.
    shadowed: bool,
}

/// A string laid out.
struct Laid {
    pieces: Vec<Piece>,
    width: i32,
}

/// The game's own glyphs the strings take: its fonts' marks of the game's
/// and plain characters ([`packs`]), copied when the pack changes.
#[derive(Default)]
struct Own {
    pack: usize,
    outlined: bool,
    cells: HashMap<char, Rc<Bitmap>>,
    dialogue: HashMap<char, Rc<Bitmap>>,
}

/// The original's pixel fonts in one language's cut, their glyphs
/// drawn as they are first wanted.
pub struct PixelText {
    text: Face,
    cells: Face,
    scaler: ScaleContext,
    glyphs: HashMap<(bool, GlyphId), Option<Rc<Bitmap>>>,
    own: Own,
}

impl PixelText {
    /// The fonts in `cut`'s forms (the language shown's: [`Cut::of`]); none
    /// in Japanese or Korean cuts, which spell battle strings in each game's own graphics. Fusion Pixel 12px draws
    /// the chatbox's strings in Simplified Chinese; MuzaiPixel, the 8x16 font's ([`crate::bundled`] holds both).
    pub fn new(cut: Cut) -> Option<PixelText> {
        match cut {
            Cut::Japanese | Cut::Korean => return None,
            Cut::Simplified => {}
        }
        let mut scaler = ScaleContext::new();
        let text = Face::new(crate::bundled::fusion_pixel(), &mut scaler);
        let cells = Face::new(crate::bundled::muzai_pixel(), &mut scaler);
        Some(PixelText { text, cells, scaler, glyphs: HashMap::new(), own: Own::default() })
    }

    /// Draw the marks and plain characters from `hud`'s fonts (the game's graphics
    /// whose frame this is).
    pub fn use_pack(&mut self, hud: &Hud) {
        let pack = hud as *const Hud as usize;
        if self.own.pack == pack {
            return;
        }
        let mark = |name: &String| {
            let mut chars = name.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if packs(c) => Some(c),
                _ => None,
            }
        };
        let mut cells = HashMap::new();
        for (k, name) in hud.font_chars.iter().enumerate() {
            let (Some(c), Some(top), Some(bottom)) = (mark(name), hud.font.get(2 * k), hud.font.get(2 * k + 1)) else { continue };
            // (An 8x16 cell: its top tile, then its bottom one, 8x8 each.)
            let px = top.chunks(8).chain(bottom.chunks(8)).flatten().map(|&v| [0, 1, 2][(v as usize & 15).min(2)]).collect();
            cells.entry(c).or_insert_with(|| Rc::new(Bitmap { left: 0, top: 0, w: 8, h: 16, advance: 8, px }));
        }
        let font = &hud.dialogue_font;
        let (ink, ground) = (font.ink(), font.ground());
        let (gw, gh) = font.glyph_size();
        let mut dialogue = HashMap::new();
        for (k, name) in font.chars.iter().enumerate() {
            let (Some(c), Some(pixels), Some(&advance)) = (mark(name), font.glyph(k), font.advances.get(k)) else { continue };
            let w = (advance as usize).max(8).min(gw);
            let px = pixels
                .chunks(gw)
                .flat_map(|row| &row[..w])
                .map(|&v| if v == ink { 1 } else if v == 0 || v == ground { 0 } else { 2 })
                .collect();
            dialogue.entry(c).or_insert_with(|| Rc::new(Bitmap { left: 0, top: 0, w, h: gh, advance: advance as i32, px }));
        }
        self.own = Own { pack, outlined: hud.layout.font_outlined, cells, dialogue };
    }

    /// Whether `role`'s font draws every character of `text`, and the
    /// game's graphics every mark of the game's in it (spaces always).
    pub fn covers(&self, text: &str, role: Role) -> bool {
        let own = if matches!(role, Role::Dialogue | Role::FittedDialogue) { &self.own.dialogue } else { &self.own.cells };
        let font = self.face(role).font();
        text.chars().all(|c| match private(c) {
            true => own.contains_key(&c),
            false => c.is_whitespace() || font.charmap().map(c) != 0,
        })
    }

    /// How wide `text` is drawn in `role`'s font, in frame pixels.
    pub fn width(&mut self, text: &str, role: Role) -> i32 {
        self.lay(text, role).width
    }

    /// Where `text`'s ink starts and ends, from its first pen (none without
    /// ink).
    pub fn ink_extent(&mut self, text: &str, role: Role) -> Option<(f32, f32)> {
        let laid = self.lay(text, role);
        let ink = laid.pieces.iter().filter_map(|p| p.glyph.as_ref().map(|g| (p.x + g.left, p.x + g.left + g.w as i32)));
        ink.fold(None, |r, (a, b)| Some(r.map_or((a, b), |(x, y): (i32, i32)| (x.min(a), y.max(b))))).map(|(a, b)| (a as f32, b as f32))
    }

    /// Draw the frame's strings into its pixels, back to front, and leave
    /// it only the sharp HUD's items. Also draws string items inside any
    /// standalone custom panels into each panel's pixels.
    pub fn draw(&mut self, frame: &mut Frame) {
        let (fw, fh) = (frame.width(), frame.height());
        self.draw_items(&mut frame.text, fw, fh, &mut frame.depth, |i, c| frame.pixels[i] = c);
        for panel in &mut frame.custom_panels {
            self.draw_items(&mut panel.text, panel.width, panel.height, &mut panel.depth, |i, c| panel.pixels[i] = Some(c));
        }
    }

    fn draw_items(&mut self, items: &mut Vec<TextItem>, width: usize, height: usize, depth: &mut [u32], mut write: impl FnMut(usize, u16)) {
        // Keep the original order available for ties, just as TextRenderer::draw_over does.
        let mut strings: Vec<_> = (0..items.len()).filter(|&i| items[i].is_string()).collect();
        strings.sort_by_key(|&i| std::cmp::Reverse(items[i].depth));
        for i in strings {
            let (earlier, rest) = items.split_at_mut(i);
            self.draw_item_onto(&rest[0], earlier, width, height, depth, &mut write);
        }
        items.retain(|item| !item.is_string());
    }

    fn face(&self, role: Role) -> &Face {
        if role == Role::Dialogue { &self.text } else { &self.cells }
    }

    fn lay(&mut self, text: &str, role: Role) -> Laid {
        let cells = role != Role::Dialogue;
        let use_dialogue_own = matches!(role, Role::Dialogue | Role::FittedDialogue);
        // The baseline, down from the box's top: the hanzi's ink ends on the
        // row the role's capitals end on (the row above its baseline).
        let baseline = role.baseline().ceil() as i32 + self.face(role).bottom.round() as i32;
        let mut pen = 0;
        let mut pieces = Vec::new();
        for c in text.chars() {
            let own = if use_dialogue_own { &self.own.dialogue } else { &self.own.cells };
            if let Some(g) = own.get(&c) {
                pieces.push(Piece { x: pen, y: g.top, glyph: Some(g.clone()), shadowed: false });
                pen += g.advance;
                continue;
            }
            if private(c) {
                continue;
            }
            let font = self.face(role).font();
            let id = font.charmap().map(c);
            let advance = font.glyph_metrics(&[]).scale(SIZE).advance_width(id).round() as i32;
            let glyph = self.glyph(cells, id);
            let y = glyph.as_ref().map_or(0, |g| baseline - g.top);
            pieces.push(Piece { x: pen, y, glyph, shadowed: true });
            pen += advance;
        }
        Laid { pieces, width: pen }
    }

    /// A font's glyph's pixels, drawn the first time it is wanted (none for
    /// a glyph with no ink).
    fn glyph(&mut self, cells: bool, id: GlyphId) -> Option<Rc<Bitmap>> {
        if let Some(g) = self.glyphs.get(&(cells, id)) {
            return g.clone();
        }
        let face = if cells { &self.cells } else { &self.text };
        let mut s = self.scaler.builder(face.font()).size(SIZE).build();
        let image = Render::new(&[Source::Outline]).format(Format::Alpha).render(&mut s, id);
        let g = image.filter(|i| i.placement.width > 0 && i.placement.height > 0).map(|i| {
            let p = i.placement;
            let px = i.data.iter().map(|&a| u8::from(a >= 128)).collect();
            Rc::new(Bitmap { left: p.left, top: p.top, w: p.width as usize, h: p.height as usize, advance: 0, px })
        });
        self.glyphs.insert((cells, id), g.clone());
        g
    }

    fn draw_item_onto(&mut self, item: &TextItem, earlier: &mut [TextItem], width: usize, height: usize, depth: &mut [u32], mut write_pixel: impl FnMut(usize, u16)) {
        let laid = self.lay(&item.text, item.role);
        let r = item.rect;
        let x0 = r.x
            + match item.align {
                Align::Left => 0,
                Align::Center => ((r.w - laid.width) as f32 / 2.0).round() as i32,
                Align::Right => r.w - laid.width,
            };
        let shown: Vec<&Piece> = laid.pieces.iter().take(item.shown.unwrap_or(usize::MAX)).collect();
        // The string's pixels on a canvas round its glyphs, a pixel more
        // right and down for the shadow: 1 face, 2 shadow.
        let placed = shown.iter().filter_map(|p| p.glyph.as_ref().map(|g| (x0 + p.x + g.left, r.y + p.y, g.w as i32, g.h as i32)));
        let Some((cx, cy, cx1, cy1)) = placed.fold(None, |b: Option<(i32, i32, i32, i32)>, (x, y, w, h)| {
            Some(b.map_or((x, y, x + w, y + h), |(a, b, c, d)| (a.min(x), b.min(y), c.max(x + w), d.max(y + h))))
        }) else {
            return;
        };
        let rim = item.ink.as_ref().and_then(|i| i.rim);
        let edge = rim.or(item.shadow);
        // Expand canvas by 1px on all 4 sides for an all-around outline, or
        // +1px right and down for a directional drop shadow.
        let (pad_lt, pad_rb) = if rim.is_some() { (1, 1) } else { (0, 1) };
        let (cx, cy) = (cx - pad_lt, cy - pad_lt);
        let (cw, ch) = ((cx1 - cx + pad_rb) as usize, (cy1 - cy + pad_rb) as usize);
        let mut canvas = vec![0u8; cw * ch];
        let at = |x: i32, y: i32| (y - cy) as usize * cw + (x - cx) as usize;
        for p in &shown {
            let Some(g) = &p.glyph else { continue };
            for (k, &v) in g.px.iter().enumerate() {
                let (x, y) = (x0 + p.x + g.left + (k % g.w) as i32, r.y + p.y + (k / g.w) as i32);
                let c = &mut canvas[at(x, y)];
                if v == 1 || (v == 2 && *c == 0) {
                    *c = v;
                }
            }
        }
        let footprint: &[(i32, i32)] = if rim.is_some() {
            &OUTLINE
        } else if item.shadow.is_some() {
            &SHADOW
        } else {
            &[]
        };
        if !footprint.is_empty() {
            // EXE4.5 chip bars request an outline even for the pack's
            // digits and Latin letters, which only have a drop shadow.
            let outline_pack = rim.is_some() && !self.own.outlined;
            for p in shown.iter().filter(|p| p.shadowed || outline_pack) {
                let Some(g) = &p.glyph else { continue };
                for (k, _) in g.px.iter().enumerate().filter(|&(_, &v)| v == 1) {
                    let (x, y) = (x0 + p.x + g.left + (k % g.w) as i32, r.y + p.y + (k / g.w) as i32);
                    for &(dx, dy) in footprint {
                        let c = &mut canvas[at(x + dx, y + dy)];
                        if *c == 0 {
                            *c = 2;
                        }
                    }
                }
            }
        }
        let clip = item.clip.intersect(Rect::new(0, 0, width as i32, height as i32));
        // Sharp panels are painted after the frame is scaled. Depth alone cannot
        // distinguish a label's backing from a later window on the same layer.
        // Mask just the visible ink in drawings that preceded the label.
        let bounds = match item.vscale {
            Some(_) => Rect::new(cx, r.y, cw as i32, r.h),
            None => Rect::new(cx, cy, cw as i32, ch as i32),
        }.intersect(clip);
        let mut backings: Vec<_> = earlier.iter_mut()
            .filter(|p| p.depth == item.depth && !p.rect.intersect(p.clip).intersect(bounds).is_empty())
            .filter_map(|p| {
                let drawing = p.drawn.as_mut()?;
                // Existing cutouts can cover just part of the panel. Keep their
                // coordinates when widening the mask for the label.
                if let Some((stride, mask)) = &mut drawing.off {
                    let (w, h) = (p.rect.w as usize, p.rect.h as usize);
                    if *stride < w {
                        let mut expanded = vec![false; w * h];
                        if *stride != 0 {
                            for (src, dst) in mask.chunks(*stride).zip(expanded.chunks_mut(w)) {
                                dst[..src.len()].copy_from_slice(src);
                            }
                        }
                        *stride = w;
                        *mask = expanded;
                    } else if mask.len() / *stride < h {
                        mask.resize(*stride * h, false);
                    }
                }
                Some((p.rect, drawing))
            })
            .collect();
        let fade = |c: u16| apply_fade(apply_fade(c, item.fades[0]), item.fades[1]);
        let colors = [0, fade(item.face), edge.map_or(0, fade)];
        let mut put = |x: i32, y: i32, v: u8| {
            if v == 0 || (v == 2 && edge.is_none()) || x < clip.x || x >= clip.x + clip.w || y < clip.y || y >= clip.y + clip.h {
                return;
            }
            let i = y as usize * width + x as usize;
            if depth.get(i).is_some_and(|&d| d < item.depth) {
                return;
            }
            write_pixel(i, colors[v as usize]);
            for (rect, drawing) in &mut backings {
                if rect.contains(x, y) {
                    let (stride, mask) = drawing.off.get_or_insert_with(|| (rect.w as usize, vec![false; rect.w as usize * rect.h as usize]));
                    mask[(y - rect.y) as usize * *stride + (x - rect.x) as usize] = true;
                }
            }
            // (Its depth too: what the output draws over the frame later, the
            // sharp HUD's drawings, the background's glide, keeps off it.)
            if let Some(d) = depth.get_mut(i) {
                *d = item.depth;
            }
        };
        match item.vscale {
            // The squash: each of the box's rows shows the canvas's row the
            // original's sprite rows step to about the box's middle
            // (`compose`'s sprites), none past the box.
            Some(n) => {
                for row in 0..r.h {
                    let from = ((n * (row - r.h / 2)) >> 8) + r.h / 2;
                    let sy = r.y + from;
                    if !(0..r.h).contains(&from) || sy < cy || sy >= cy + ch as i32 {
                        continue;
                    }
                    for x in cx..cx + cw as i32 {
                        put(x, r.y + row, canvas[at(x, sy)]);
                    }
                }
            }
            None => {
                for (k, &v) in canvas.iter().enumerate() {
                    put(cx + (k % cw) as i32, cy + (k / cw) as i32, v);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compose::{HEIGHT, WIDTH};

    fn frame(items: Vec<TextItem>) -> Frame {
        Frame { pixels: vec![0x1234; WIDTH * HEIGHT], depth: vec![u32::MAX; WIDTH * HEIGHT], text: items, ..Frame::default() }
    }

    /// A string goes into the frame's own pixels, in its face and shadow
    /// colors, round its box; nothing else changes, and the frame keeps no
    /// item for a window to draw again.
    #[test]
    fn a_string_is_drawn_into_the_frame_in_its_colors() {
        let mut p = PixelText::new(Cut::Simplified).unwrap();
        let (face, shadow) = (0x7FFF, 0x2108);
        let mut f = frame(vec![TextItem::new("加农炮 40", Role::FittedCell, Rect::new(16, 8, 64, 16), face, Some(shadow))]);
        p.draw(&mut f);
        assert!(f.text.is_empty());
        let changed: Vec<usize> = (0..WIDTH * HEIGHT).filter(|&i| f.pixels[i] != 0x1234).collect();
        assert!(changed.len() > 60, "the text is drawn ({} pixels)", changed.len());
        assert!(changed.iter().all(|&i| (16..16 + 64 + 2).contains(&(i % WIDTH)) && (6..8 + 16 + 2).contains(&(i / WIDTH))));
        assert!(changed.iter().all(|&i| f.pixels[i] == face || f.pixels[i] == shadow));
        assert!(f.pixels.contains(&face) && f.pixels.contains(&shadow));
    }

    #[test]
    fn pixel_ink_survives_its_sharp_backing_but_not_a_covering_panel() {
        use crate::custom::CustomPanel;
        use crate::vfont::{TextRenderer, VectorFont};

        let mut pixels = PixelText::new(Cut::Simplified).unwrap();
        let mut renderer = TextRenderer::new(std::sync::Arc::new(VectorFont::bundled()));
        let rect = Rect::new(8, 8, 64, 24);
        let drawing = saito_assets::shapes::from_svg(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 24"><rect width="64" height="24" data-color="1"/></svg>"#,
        ).unwrap();
        let plate = crate::shapes::drawn(&drawing, |_, _| 0x03E0, (false, false), None);
        let mut backing = crate::shapes::item(plate, (rect.x, rect.y), (rect.w, rect.h));
        backing.depth = 100;
        let mut label = TextItem::new("加农炮", Role::FittedCell, Rect::new(16, 12, 48, 16), 0x7FFF, Some(0));
        label.depth = backing.depth;
        for (stride, len) in [(0, 0), (4, 7), (64, 67)] {
            let mut partial = backing.clone();
            partial.drawn.as_mut().unwrap().off = Some((stride, vec![true; len]));
            let mut f = frame(vec![partial, label.clone()]);
            pixels.draw(&mut f);
            let (width, mask) = f.text[0].drawn.as_ref().unwrap().off.as_ref().unwrap();
            if len > 0 {
                assert!(mask[width + 2], "retain the partial second row");
                assert!(!mask[width + 3], "do not extend the cutout");
            }
            for i in (0..f.pixels.len()).filter(|&i| f.pixels[i] == label.face) {
                assert!(mask[(i / WIDTH - 8) * width + i % WIDTH - 8]);
            }
        }
        let mut render = |items: Vec<TextItem>, standalone: bool| {
            let mut f = frame(items);
            if standalone {
                f.custom_panels.push(CustomPanel {
                    width: 120, height: 176, pixels: vec![None; 120 * 176], depth: vec![u32::MAX; 120 * 176],
                    text: std::mem::take(&mut f.text), right_aligned: false, clip_x: None, depth_key: 100,
                });
            }
            pixels.draw(&mut f);
            let mut out = vec![0; 480 * 320];
            crate::present::present(&f, Some(&mut renderer), &mut out, 480, 320);
            out
        };
        for standalone in [false, true] {
            let ink = render(vec![label.clone()], standalone);
            let shown = render(vec![backing.clone(), label.clone()], standalone);
            let covered = render(vec![label.clone(), backing.clone()], standalone);
            let front = TextItem { depth: 99, ..backing.clone() };
            let occluded = render(vec![front, label.clone()], standalone);
            let green = crate::compose::to_rgb(0x03E0);
            assert!(shown.contains(&green), "the plate should still be visible around the ink");
            for color in [0x7FFF, 0] {
                let rgb = crate::compose::to_rgb(color);
                assert!(ink.contains(&rgb));
                for i in (0..ink.len()).filter(|&i| ink[i] == rgb) {
                    assert_eq!(shown[i], rgb, "lost {color:#x} ink, standalone={standalone}");
                    assert_eq!(covered[i], green, "a later panel must still cover the label");
                    assert_eq!(occluded[i], green, "a nearer panel wins regardless of order");
                }
            }
        }
    }

    /// The box is as wide as the text in its role's font, and its ink
    /// within it.
    #[test]
    fn a_box_is_as_wide_as_its_text() {
        let mut p = PixelText::new(Cut::Simplified).unwrap();
        let cells = p.width("加农炮", Role::FittedCell);
        let regular = p.width("加农炮", Role::Dialogue);
        assert!(cells > 0 && regular > 0, "{cells} {regular}");
        assert!(p.covers("加农炮Ⓑ", Role::Dialogue) && !p.covers("\u{E002}", Role::FittedCell), "a mark of the game's is the game's");
        let (i0, i1) = p.ink_extent("加农炮", Role::FittedCell).unwrap();
        assert!(i0 >= 0.0 && i1 <= cells as f32, "{i0} {i1}");
    }

    /// Japanese and Korean have no pixel fonts: every game's graphics spell them in
    /// Japanese graphics' own.
    #[test]
    fn only_chinese_has_pixel_fonts() {
        assert!(PixelText::new(Cut::Japanese).is_none());
        assert!(PixelText::new(Cut::Korean).is_none());
    }

    /// A mark of the game's (the stacked EX) is the game's own 8x16 glyph,
    /// a cell wide, never the font's glyph of that character.
    #[test]
    fn a_mark_is_the_packs_glyph() {
        use saito_assets::Tiles;
        let mut font = Tiles { pixels: vec![0; 2 * Tiles::TILE] };
        font.pixels.fill(1);
        let hud = Hud { font, font_chars: vec!["\u{E002}".into()], ..Hud::default() };
        let mut p = PixelText::new(Cut::Simplified).unwrap();
        assert!(!p.covers("冲锋人\u{E002}", Role::FittedCell));
        p.use_pack(&hud);
        assert!(p.covers("冲锋人\u{E002}", Role::FittedCell));
        assert_eq!(p.width("冲锋人\u{E002}", Role::FittedCell), p.width("冲锋人", Role::FittedCell) + 8);
    }

    /// Where something in front of the text won a pixel, the text leaves it;
    /// the clip cuts it; the chatbox printing shows only its first
    /// characters.
    #[test]
    fn depth_clip_and_printing_hide_what_they_hide() {
        let mut p = PixelText::new(Cut::Simplified).unwrap();
        let item = TextItem::new("进行攻击", Role::Dialogue, Rect::new(40, 100, 160, 12), 0x0421, None);
        let drawn = |item: TextItem, depth: u32| {
            let mut f = frame(vec![item]);
            f.depth.fill(depth);
            let mut p = PixelText::new(Cut::Simplified).unwrap();
            p.draw(&mut f);
            (0..WIDTH * HEIGHT).filter(|&i| f.pixels[i] != 0x1234).collect::<Vec<usize>>()
        };
        assert!(drawn(TextItem { depth: 5, ..item.clone() }, 4).is_empty(), "behind what won the pixels");
        let whole = drawn(item.clone(), u32::MAX);
        let clipped = drawn(TextItem { clip: Rect::new(40, 100, 20, 12), ..item.clone() }, u32::MAX);
        assert!(!clipped.is_empty() && clipped.iter().all(|&i| (40..60).contains(&(i % WIDTH))) && clipped.len() < whole.len());
        let two = drawn(TextItem { shown: Some(2), ..item.clone() }, u32::MAX);
        let width = p.width("进行", Role::Dialogue);
        assert!(!two.is_empty() && two.iter().all(|&i| ((i % WIDTH) as i32) < 40 + width + 1) && two.len() < whole.len());
    }

    /// Outlined items dilate all 8 neighbors around every face pixel (including
    /// top and left edges without clipping) and keep face pixels on top.
    #[test]
    fn outlined_item_dilates_all_eight_neighbors_without_clipping() {
        use crate::textlayer::Ink;
        let (face, rim) = (0x7FFF, 0x18C6);
        let item = TextItem {
            ink: Some(Ink { fill: vec![face], rim: Some(rim), rim_width: 1.0, stepped: true }),
            ..TextItem::new("大1", Role::Cell, Rect::new(20, 20, 16, 16), face, None)
        };
        let mut f = frame(vec![item]);
        let mut p = PixelText::new(Cut::Simplified).unwrap();
        // Mix a localized glyph and a digit from a pack with a drop shadow.
        let mut hud = Hud::default();
        hud.font_chars.push("1".into());
        hud.font.pixels = vec![0; 2 * saito_assets::Tiles::TILE];
        hud.font.pixels[4 * 8 + 3] = 1;
        hud.font.pixels[5 * 8 + 4] = 2;
        p.use_pack(&hud);
        p.draw(&mut f);
        assert_eq!(f.pixels[24 * WIDTH + 20 + p.width("大", Role::Cell) as usize + 3], face);
        let face_px: Vec<(usize, usize)> = (0..WIDTH * HEIGHT)
            .filter(|&i| f.pixels[i] == face)
            .map(|i| (i % WIDTH, i / WIDTH))
            .collect();
        assert!(!face_px.is_empty());
        // Every 8-neighbor of a face pixel that is not itself a face pixel must be rim.
        let mut had_above = false;
        let mut had_left = false;
        for &(x, y) in &face_px {
            for &(dx, dy) in &OUTLINE {
                let (nx, ny) = ((x as i32 + dx) as usize, (y as i32 + dy) as usize);
                let px = f.pixels[ny * WIDTH + nx];
                assert!(px == face || px == rim, "neighbor ({nx},{ny}) of face ({x},{y}) got {px:#x}");
                if px == rim && dy < 0 {
                    had_above = true;
                }
                if px == rim && dx < 0 {
                    had_left = true;
                }
            }
        }
        assert!(had_above && had_left, "outline must wrap above and left, not just drop shadow");
    }

    /// `Role::FittedDialogue` uses the pack's dialogue font for plain ASCII/marks
    /// alongside MuzaiPixel for CJK so mixed chip names stay thin and consistent.
    #[test]
    fn fitted_dialogue_uses_dialogue_own_glyphs_for_ascii() {
        use saito_assets::{DialogueFont, Tiles};
        let n = DialogueFont::TILED_WIDTH * DialogueFont::TILED_HEIGHT;
        let mut g_v = vec![1u8; n];
        // Put a single thin stroke (ink = 3) in the dialogue font's 'V'.
        g_v[5 * 8 + 3] = 3;
        let mut hud_font = Tiles { pixels: vec![0; 2 * Tiles::TILE] };
        hud_font.pixels.fill(1);
        let hud = Hud {
            font: hud_font,
            font_chars: vec!["V".into()],
            dialogue_font: DialogueFont { pixels: g_v, advances: vec![8], chars: vec!["V".into()] },
            ..Hud::default()
        };
        let mut p = PixelText::new(Cut::Simplified).unwrap();
        p.use_pack(&hud);
        let ink = 0x14A5;
        let mut f = frame(vec![TextItem::new("V", Role::FittedDialogue, Rect::new(16, 8, 16, 16), ink, None)]);
        p.draw(&mut f);
        let lit: Vec<usize> = (0..WIDTH * HEIGHT).filter(|&i| f.pixels[i] == ink).collect();
        assert_eq!(lit.len(), 1, "must draw the 1-pixel dialogue glyph, not the filled HUD font glyph");
        assert_eq!(lit[0], (8 + 5) * WIDTH + (16 + 3));
    }
}
