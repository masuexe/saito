//! The game's two fonts, as the frontend draws strings with them. Every
//! string the frontend draws (the HUD's, the custom screen's, the
//! chatbox's) goes through these helpers, so that a later step can change
//! what is behind them without touching the places that draw text
//! (docs/design/text-rendering.md).
//!
//! - The 8x16 font ([`cell_text`]): one glyph a cell of 8x16 pixels,
//!   chip names, the enemy names, the Program Advance's names.
//! - The dialogue font ([`dialogue_text`]): proportional 16x12 glyphs,
//!   the chatbox's descriptions and messages.
//!
//! With the sharp text the same places hand their strings to the text
//! layer instead ([`layer_text`], [`layer_line`]; the telop, the custom
//! screen's names and the chatbox ask the `TextSink` themselves), in the
//! box the original's glyphs take.

use crate::compose::Layer;
use crate::textlayer::{Align, Ink, Plane, Rect, TextItem, TextSink};
use crate::vfont::Role;
use saito_assets::{DialogueFont, Hud, Palette, Tiles};

/// Outer stroke width (in frame pixels) for games whose 8x16 HUD font wraps
/// bold glyphs in an all-around dark outline (`HudLayout::font_outlined`:
/// EXE2's `HudFont8x16`).
pub const CELL_OUTLINE_RIM: f32 = 1.1;

/// Build a [`TextItem`] for an 8x16 HUD-font string: an all-around outer
/// stroke (`Ink::rim`) when `hud.layout.font_outlined` is set, or a
/// directional drop shadow otherwise.
pub fn cell_item(hud: &Hud, text: impl Into<String>, role: Role, rect: Rect, face: u16, edge: u16) -> TextItem {
    if hud.layout.font_outlined {
        TextItem {
            ink: Some(Ink { fill: vec![face], rim: Some(edge), rim_width: CELL_OUTLINE_RIM, stepped: true }),
            ..TextItem::new(text, role, rect, face, None)
        }
    } else {
        TextItem::new(text, role, rect, face, Some(edge))
    }
}

/// A string in an 8x16 tiled [`DialogueFont`], packed into column-paired 8x8
/// GBA tiles (top, then bottom) for `cells` cells at palette shift 0, padded
/// with glyph 0 (the font's ground plate). Used by EXE2's Custom Screen chip
/// name (`0x0800C5FC` US / `0x0800C4B4` JP).
pub fn dialogue_cell_text(hud: &Hud, glyphs: &[u16], cells: usize) -> Tiles {
    let font = &hud.dialogue_font;
    let ground = font.ground();
    let (gw, gh) = font.glyph_size();
    let mut out = Tiles { pixels: Vec::with_capacity(cells * 2 * Tiles::TILE) };
    for k in 0..cells {
        let g = glyphs.get(k).copied().unwrap_or(0) as usize;
        match font.glyph(g) {
            Some(px) if gw == DialogueFont::TILED_WIDTH && gh == DialogueFont::TILED_HEIGHT => {
                out.pixels.extend_from_slice(&px[..Tiles::TILE]);
                out.pixels.extend_from_slice(&px[Tiles::TILE..2 * Tiles::TILE]);
            }
            _ => out.pixels.extend(std::iter::repeat_n(ground, 2 * Tiles::TILE)),
        }
    }
    out
}

/// A string in the 8x16 font, laid into tiles as `renderTextGfx_8045F8C`
/// does: `cells` glyph cells of two tiles each (top, then bottom), the
/// string's glyphs first and spaces after; every pixel's color index
/// plus `shift` (the original adds 0, 4, 8 or 12 to each pixel, so a
/// non-zero shift paints the font's blank pixels too). Glyphs past
/// `cells` are cut.
pub fn cell_text(hud: &Hud, glyphs: &[u16], cells: usize, shift: u8) -> Tiles {
    let mut out = Tiles { pixels: Vec::with_capacity(cells * 2 * Tiles::TILE) };
    for k in 0..cells {
        let g = glyphs.get(k).copied().unwrap_or(0) as usize;
        for half in 0..2 {
            match hud.font.get(2 * g + half) {
                Some(t) => out.pixels.extend(t.iter().map(|&v| v.wrapping_add(shift) & 15)),
                None => out.pixels.extend(std::iter::repeat_n(shift & 15, Tiles::TILE)),
            }
        }
    }
    out
}

/// The 8x16 font's glyphs for a string (`Hud::glyphs`), and the characters
/// it has none for.
pub fn cell_glyphs(hud: &Hud, text: &str) -> (Vec<u16>, Vec<char>) {
    hud.glyphs(text)
}

/// Glyphs of the 8x16 font on a tile layer, as `cell_text` lays them
/// (`cells` cells, spaces after the glyphs), the first cell's top left at
/// (x, y).
pub fn draw_cell_text(layer: &mut Layer, hud: &Hud, glyphs: &[u16], cells: usize, palette: &Palette, x: i32, y: i32) {
    let text = cell_text(hud, glyphs, cells, 0);
    for k in 0..cells {
        for half in 0..2 {
            if let Some(t) = text.get(2 * k + half) {
                layer.draw_tile(t, palette, x + 8 * k as i32, y + 8 * half as i32, false, false);
            }
        }
    }
}

/// Where a glyph of the 8x16 font is drawn from as a sprite: its two
/// tiles (top, then bottom) from this one of these.
pub fn cell_glyph(hud: &Hud, glyph: u16) -> (&Tiles, usize) {
    (&hud.font, 2 * glyph as usize)
}

/// The cells a string of the 8x16 font takes on the text layer: as many as
/// the text in `role` at its own width, in every language, so that nothing
/// narrows it (the user: "don't force anything into any fixed cells", "i
/// don't think english and japanese should do that either"); the original's
/// glyphs' (`glyphs`) where nothing measures it.
pub fn box_cells(sink: &TextSink, text: &str, glyphs: usize, role: Role) -> usize {
    sink.fitted_width(text, role, i32::MAX).map_or(glyphs, |w| (w / 8.0).ceil() as usize)
}

/// A string of the 8x16 font on a tile layer: as [`draw_cell_text`] draws
/// its glyphs (`cells` cells from (x, y)); with the sharp text, when the
/// font has the string, a text item of `role` (one of the 8x16 font's) in
/// the glyphs' box instead, in the palette's face and shadow colors.
#[allow(clippy::too_many_arguments)]
pub fn layer_text(
    sink: &mut TextSink,
    plane: Plane,
    layer: &mut Layer,
    hud: &Hud,
    text: &str,
    glyphs: &[u16],
    cells: usize,
    palette: &Palette,
    (x, y): (i32, i32),
    (role, align): (Role, Align),
) {
    if sink.takes(text, role) {
        let n = box_cells(sink, text, glyphs.len().min(cells), role) as i32;
        let item = cell_item(hud, text, role, Rect::new(x, y, 8 * n, 16), palette[1], palette[2]);
        sink.push(plane, TextItem { align, ..item });
    } else {
        draw_cell_text(layer, hud, glyphs, cells, palette, x, y);
    }
}

/// A line of the game's HUD text (glyph numbers, `Hud::texts`) on a tile
/// layer, a cell a glyph from (x, y); with the sharp HUD its words without
/// the spaces that pad it, in the cells they take.
pub fn layer_line(sink: &mut TextSink, plane: Plane, layer: &mut Layer, hud: &Hud, glyphs: &[u16], palette: &Palette, (x, y): (i32, i32)) {
    let words: Vec<&str> = glyphs.iter().map(|&g| hud.font_chars.get(g as usize).map_or("", String::as_str)).collect();
    let blank = |w: &&&str| w.trim().is_empty();
    let lead = words.iter().take_while(blank).count();
    let used = (words.len() - words.iter().rev().take_while(blank).count()).max(lead);
    let text = words[lead..used].concat();
    if !text.is_empty() && sink.takes(&text, Role::Cell) {
        let rect = Rect::new(x + 8 * lead as i32, y, 8 * (used - lead) as i32, 16);
        sink.push(plane, cell_item(hud, text, Role::Cell, rect, palette[1], palette[2]));
    } else {
        draw_cell_text(layer, hud, glyphs, glyphs.len(), palette, x, y);
    }
}

/// A line in the dialogue font, composed as the chatbox composes its line
/// buffer (`sub_3006F8C`): into `image`, palette indices `stride` pixels a
/// row, from row `row` down, each glyph's 16x12 pixels at the pen and
/// OR'd with what is there, the pen moving by the glyph's advance. A
/// glyph's pixels past its advance are cut, but never its first eight (the
/// original masks only the glyph row's second word). Pixels past the
/// image's edge are dropped. Returns the pen's place after the line.
pub fn dialogue_text(font: &DialogueFont, glyphs: &[u16], image: &mut [u8], stride: usize, row: usize) -> usize {
    let (w, h) = font.glyph_size();
    let mut pen = 0;
    for &g in glyphs {
        let (Some(pixels), Some(&advance)) = (font.glyph(g as usize), font.advances.get(g as usize)) else { continue };
        let shown = (advance as usize).max(8).min(w);
        for y in 0..h {
            for x in 0..shown {
                let (px, py) = (pen + x, row + y);
                if px < stride && py * stride + px < image.len() {
                    image[py * stride + px] |= pixels[y * w + x];
                }
            }
        }
        pen += advance as usize;
    }
    pen
}

/// The dialogue font's glyphs for a string (`DialogueFont::glyphs`), and
/// the characters it has none for.
pub fn dialogue_glyphs(font: &DialogueFont, text: &str) -> (Vec<u16>, Vec<char>) {
    font.glyphs(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_text_pads_with_spaces_and_shifts_every_pixel() {
        // Glyph 0 (space) blank, glyph 1 all color 1.
        let mut font = Tiles { pixels: vec![0; 4 * Tiles::TILE] };
        font.pixels[2 * Tiles::TILE..].fill(1);
        let hud = Hud { font, font_chars: vec![" ".into(), "A".into()], ..Hud::default() };
        let (glyphs, missing) = cell_glyphs(&hud, "A");
        assert_eq!((glyphs.clone(), missing), (vec![1], vec![]));
        let t = cell_text(&hud, &glyphs, 2, 8);
        assert_eq!(t.len(), 4);
        assert!(t.get(0).unwrap().iter().all(|&v| v == 9));
        assert!(t.get(2).unwrap().iter().all(|&v| v == 8), "the padding is the shifted blank");
        assert!(cell_text(&hud, &glyphs, 2, 0).get(3).unwrap().iter().all(|&v| v == 0));
    }

    #[test]
    fn a_hud_line_goes_to_the_text_layer_without_its_padding() {
        use crate::compose::CLEAR;
        use crate::textlayer::Enhancements;
        // Glyph 0 (space) blank, glyphs 1 and 2 ("U", "P") all color 1.
        let mut font = Tiles { pixels: vec![0; 6 * Tiles::TILE] };
        font.pixels[2 * Tiles::TILE..].fill(1);
        let hud = Hud { font, font_chars: vec![" ".into(), "U".into(), "P".into()], ..Hud::default() };
        let mut palette = [0u16; 16];
        (palette[1], palette[2]) = (0x7FFF, 0x2108);
        let line = [0, 0, 1, 2, 0];
        let vf = crate::vfont::VectorFont::bundled();
        let mut sink = TextSink::new(Enhancements::ALL, Some(&vf));
        let mut layer = Layer::new(1, 3);
        layer_line(&mut sink, Plane::Hud, &mut layer, &hud, &line, &palette, (8, 16));
        assert!(layer.pixels.iter().all(|&p| p == CLEAR), "nothing drawn into the frame");
        let items = sink.into_items();
        assert_eq!(items.len(), 1);
        let (plane, item) = &items[0];
        assert_eq!((*plane, item.text.as_str(), item.rect), (Plane::Hud, "UP", Rect::new(24, 16, 16, 16)));
        assert_eq!((item.face, item.shadow), (0x7FFF, Some(0x2108)));
        // The original draws the glyphs where they were.
        let mut sink = TextSink::original();
        layer_line(&mut sink, Plane::Hud, &mut layer, &hud, &line, &palette, (8, 16));
        assert!(sink.into_items().is_empty());
        assert_eq!(layer.pixels[16 * crate::compose::WIDTH + 24], 0x7FFF);
        assert_eq!(layer.pixels[16 * crate::compose::WIDTH + 23], CLEAR);
    }

    #[test]
    fn dialogue_text_ors_glyphs_at_the_pen_and_cuts_past_the_advance() {
        // Glyph 0: every pixel 1, advance 6 (drawn 8 wide); glyph 1: every
        // pixel 2, advance 10.
        let n = DialogueFont::WIDTH * DialogueFont::HEIGHT;
        let mut pixels = vec![1; n];
        pixels.extend(vec![2; n]);
        let font = DialogueFont { pixels, advances: vec![6, 10], chars: vec!["a".into(), "b".into()] };
        let (glyphs, missing) = dialogue_glyphs(&font, "ab");
        assert_eq!((glyphs.clone(), missing), (vec![0, 1], vec![]));
        let mut image = vec![0; 32 * 13];
        assert_eq!(dialogue_text(&font, &glyphs, &mut image, 32, 1), 16);
        let row = |y: usize| image[32 * y..32 * (y + 1)].to_vec();
        assert!(row(0).iter().all(|&v| v == 0));
        let mut want = vec![1; 6];
        want.extend([3, 3]);
        want.extend([2; 8]);
        want.extend([0; 16]);
        assert_eq!(row(1), want);
        assert_eq!(row(12), want);
    }

    #[test]
    fn dialogue_text_renders_8x16_tiled_glyphs_without_clipping() {
        let n = DialogueFont::TILED_WIDTH * DialogueFont::TILED_HEIGHT;
        let mut g0 = vec![0u8; n];
        // Mark top row (0) and bottom row (15) to verify full 16px height renders unclipped.
        g0[0..8].fill(1);
        g0[15 * 8..16 * 8].fill(2);
        let font = DialogueFont { pixels: g0, advances: vec![8], chars: vec!["A".into()] };
        assert_eq!(font.glyph_size(), (8, 16));
        let mut image = vec![0u8; 16 * 16];
        assert_eq!(dialogue_text(&font, &[0], &mut image, 16, 0), 8);
        assert_eq!(&image[0..8], &[1; 8]);
        assert_eq!(&image[8..16], &[0; 8]);
        assert_eq!(&image[15 * 16..15 * 16 + 8], &[2; 8]);
    }

    #[test]
    fn cell_item_switches_between_drop_shadow_and_all_around_outline() {
        let mut hud = Hud::default();
        let rect = Rect::new(8, 16, 48, 16);
        let shadowed = cell_item(&hud, "Canon", Role::Cell, rect, 0x7FFF, 0x18C6);
        assert_eq!(shadowed.shadow, Some(0x18C6));
        assert!(shadowed.ink.is_none());

        hud.layout.font_outlined = true;
        let outlined = cell_item(&hud, "Canon", Role::Cell, rect, 0x7FFF, 0x18C6);
        assert_eq!(outlined.shadow, None);
        let ink = outlined.ink.as_ref().expect("outlined HUD font emits Ink rim");
        assert_eq!(ink.fill, vec![0x7FFF]);
        assert_eq!(ink.rim, Some(0x18C6));
        assert_eq!(ink.rim_width, CELL_OUTLINE_RIM);
        assert!(outlined.is_string());
    }

    #[test]
    fn dialogue_cell_text_packs_8x16_tiles_and_pads_with_ground() {
        let n = DialogueFont::TILED_WIDTH * DialogueFont::TILED_HEIGHT;
        // Glyph 0 (space): all ground (1). Glyph 1 ('A'): top half 3, bottom half 2.
        let mut pixels = vec![1u8; n];
        let mut g1 = vec![3u8; Tiles::TILE];
        g1.extend(std::iter::repeat_n(2u8, Tiles::TILE));
        pixels.extend(g1);
        let hud = Hud {
            dialogue_font: DialogueFont { pixels, advances: vec![8, 8], chars: vec![" ".into(), "A".into()] },
            ..Hud::default()
        };
        let tiles = dialogue_cell_text(&hud, &[1], 2);
        assert_eq!(tiles.len(), 4);
        assert!(tiles.get(0).unwrap().iter().all(|&v| v == 3), "top tile of glyph 1");
        assert!(tiles.get(1).unwrap().iter().all(|&v| v == 2), "bottom tile of glyph 1");
        assert!(tiles.get(2).unwrap().iter().all(|&v| v == 1), "padded cell top = ground");
        assert!(tiles.get(3).unwrap().iter().all(|&v| v == 1), "padded cell bottom = ground");
    }
}
