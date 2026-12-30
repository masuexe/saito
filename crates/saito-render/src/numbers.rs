//! The game's numbers with the sharp HUD: each digit (and the '+', the
//! "x" of "x2", the '?' marks) drawn in a font made of the game's own
//! digits: Saito Digits (fonts/saito-digits: the HP box's digits, the
//! HUD's '?', '+' and the times sign '×', traced from their pixels with
//! sharp corners; a variable font whose weight keeps its bars the game's
//! 2 pixels however short a place draws it, [`Face::weight`]) and,
//! for the numbered banners, Saito Banner Digits (fonts/saito-banner-digits:
//! the banners' own drawing), at the output's resolution
//! (docs/design/text-rendering.md §12.4). The numbers were Bungee first (the
//! user, 2026-10-19: "i like bungee"), then Teko 600 and Saira 75/700 (the
//! user, 2026-10-20: "use saira 75/700"); on 2026-10-21 the user asked for
//! the game's own ("could you trace a vector font of the game's numbers?",
//! "you should just create the font yourself as an otf and commit it", "the
//! font should have sharp edges and not rounded", "can it not just be the
//! same base font? and exclude the variants that don't fit", the banners'
//! "actually a different font", then "replace them outright"). The chip
//! codes are fonts of the game's codes the same way, Saito Chip Codes (the
//! chip window's) and Saito Slot Codes (the slots'; the user: "you should
//! trace ABCDEFGHIJKLMNOPQRSTUVWXYZ* for the chip codes font like you did
//! digits", §12.11). Bungee stays the HUD's lettering font ([`font`]: the
//! words on the buttons, the window's labels).
//!
//! The digit fonts keep the game's metrics: a glyph pixel is 100 units, each
//! glyph in the game's 8-pixel cell (its advance), its face 6 pixels wide a
//! pixel in from the cell's left. A set of the game's number glyphs (the HP
//! box's digits, the enemies' in each color, the damage digits, the chip
//! window's, a telop's, the banners') says how its numbers look: the box its
//! faces fill in their 8x16 cells, the face's colors down its rows, and its
//! outline (a rim all round, or a shadow right and down), as the game's graphics have
//! read them off the glyphs (`saito_assets::letters::Digits`). Each
//! character is drawn a glyph pixel a frame pixel across and as tall as its
//! set's face box (the user, of the game's own sets: "aren't the fonts just
//! stretched or boldened or condensed or whatever?": the enemies' 8 pixels
//! tall, the chip window's 11, at one width), set as the font sets it
//! (`laid`: one run, each digit the one advance, a game cell), the run's
//! faces placed where the picture's are (against its right, its left, its
//! middle) or its first ink after a chip's name. So a number has the
//! original's spacing and box.

use crate::textlayer::{Rect, TextItem, TextSink};
use saito_assets::Palette;
use saito_assets::letters::Digits;

/// Bungee: the HUD's lettering font (its words in capitals: the window's
/// labels).
pub const FONT: &[u8] = include_bytes!("../fonts/bungee/Bungee-Regular.ttf");

/// The HUD's lettering font, parsed once.
pub fn font() -> &'static std::sync::Arc<crate::vfont::VectorFont> {
    static FONT_PARSED: std::sync::LazyLock<std::sync::Arc<crate::vfont::VectorFont>> =
        std::sync::LazyLock::new(|| std::sync::Arc::new(crate::vfont::VectorFont::from_bytes(FONT, "Bungee (bundled)").expect("the bundled numbers font parses")));
    &FONT_PARSED
}

/// Saito Digits: the numbers' font (the game's own digits), a variable
/// font whose weight axis (`wght`, 400 to 700) thickens its bars into their
/// counters (the user: "the numbering font looks weird when used as-is for
/// enemy hp. you should implement opentype variable weight and thicken the
/// font appropriately to match the hp"): [`Face::weight`].
pub const DIGITS_FONT: &[u8] = include_bytes!("../fonts/saito-digits/SaitoDigits[wght].otf");

/// The digits' design's bars, frame pixels at its own height (10): the
/// game's own sets keep them at every height (the enemies' 8 tall, the chip
/// window's 11).
const DIGIT_BAR: f32 = 2.0;

/// How much thicker the weight axis makes a top or bottom bar a unit up it,
/// in design pixels (2 + (w - 400) / 600: half a pixel at 700).
const BAR_PER_WEIGHT: f32 = 1.0 / 600.0;

/// The numbers' font, parsed once.
pub fn digits_font() -> &'static std::sync::Arc<crate::vfont::VectorFont> {
    static FONT_PARSED: std::sync::LazyLock<std::sync::Arc<crate::vfont::VectorFont>> =
        std::sync::LazyLock::new(|| std::sync::Arc::new(crate::vfont::VectorFont::digits_from_bytes(DIGITS_FONT, "Saito Digits (bundled)").expect("the bundled numbers font parses")));
    &FONT_PARSED
}

/// Saito Banner Digits: the numbered banners' fonts, traced per Battle Network
/// generation (EXE2, EXE3, EXE4/4.5, and EXE5/6).
pub const BANNER_DIGITS_FONT: &[u8] = include_bytes!("../fonts/saito-banner-digits/SaitoBannerDigits-Regular.otf");
pub const BANNER_DIGITS_EXE2_FONT: &[u8] = include_bytes!("../fonts/saito-banner-digits/SaitoBannerDigitsExe2-Regular.otf");
pub const BANNER_DIGITS_EXE3_FONT: &[u8] = include_bytes!("../fonts/saito-banner-digits/SaitoBannerDigitsExe3-Regular.otf");
pub const BANNER_DIGITS_EXE4_FONT: &[u8] = include_bytes!("../fonts/saito-banner-digits/SaitoBannerDigitsExe4-Regular.otf");

/// The EXE5/EXE6 banners' numbers' font, parsed once.
pub fn banner_digits_font() -> &'static std::sync::Arc<crate::vfont::VectorFont> {
    static FONT_PARSED: std::sync::LazyLock<std::sync::Arc<crate::vfont::VectorFont>> = std::sync::LazyLock::new(|| {
        std::sync::Arc::new(crate::vfont::VectorFont::digits_from_bytes(BANNER_DIGITS_FONT, "Saito Banner Digits (bundled)").expect("the bundled banner numbers font parses"))
    });
    &FONT_PARSED
}

/// The EXE2 banners' numbers' font, parsed once.
pub fn banner_digits_exe2_font() -> &'static std::sync::Arc<crate::vfont::VectorFont> {
    static FONT_PARSED: std::sync::LazyLock<std::sync::Arc<crate::vfont::VectorFont>> = std::sync::LazyLock::new(|| {
        std::sync::Arc::new(crate::vfont::VectorFont::digits_from_bytes(BANNER_DIGITS_EXE2_FONT, "Saito Banner Digits EXE2 (bundled)").expect("the bundled EXE2 banner numbers font parses"))
    });
    &FONT_PARSED
}

/// The EXE3 banners' numbers' font, parsed once.
pub fn banner_digits_exe3_font() -> &'static std::sync::Arc<crate::vfont::VectorFont> {
    static FONT_PARSED: std::sync::LazyLock<std::sync::Arc<crate::vfont::VectorFont>> = std::sync::LazyLock::new(|| {
        std::sync::Arc::new(crate::vfont::VectorFont::digits_from_bytes(BANNER_DIGITS_EXE3_FONT, "Saito Banner Digits EXE3 (bundled)").expect("the bundled EXE3 banner numbers font parses"))
    });
    &FONT_PARSED
}

/// The EXE4/EXE4.5 banners' numbers' font, parsed once.
pub fn banner_digits_exe4_font() -> &'static std::sync::Arc<crate::vfont::VectorFont> {
    static FONT_PARSED: std::sync::LazyLock<std::sync::Arc<crate::vfont::VectorFont>> = std::sync::LazyLock::new(|| {
        std::sync::Arc::new(crate::vfont::VectorFont::digits_from_bytes(BANNER_DIGITS_EXE4_FONT, "Saito Banner Digits EXE4 (bundled)").expect("the bundled EXE4 banner numbers font parses"))
    });
    &FONT_PARSED
}

/// Saito Chip Codes: the chip window's codes' font (the game's big chip
/// codes, A to Z and '*', 7 by 11 pixels).
pub const CHIP_CODES_FONT: &[u8] = include_bytes!("../fonts/saito-chip-codes/SaitoChipCodes-Regular.otf");

/// The chip window's codes' font, parsed once.
pub fn chip_codes_font() -> &'static std::sync::Arc<crate::vfont::VectorFont> {
    static FONT_PARSED: std::sync::LazyLock<std::sync::Arc<crate::vfont::VectorFont>> =
        std::sync::LazyLock::new(|| std::sync::Arc::new(crate::vfont::VectorFont::from_bytes(CHIP_CODES_FONT, "Saito Chip Codes (bundled)").expect("the bundled chip codes font parses")));
    &FONT_PARSED
}

/// Saito Slot Codes: the slots' codes' font (the game's small chip codes
/// under the slots' icons, 6 by 5 pixels).
pub const SLOT_CODES_FONT: &[u8] = include_bytes!("../fonts/saito-slot-codes/SaitoSlotCodes-Regular.otf");

/// The slots' codes' font, parsed once.
pub fn slot_codes_font() -> &'static std::sync::Arc<crate::vfont::VectorFont> {
    static FONT_PARSED: std::sync::LazyLock<std::sync::Arc<crate::vfont::VectorFont>> =
        std::sync::LazyLock::new(|| std::sync::Arc::new(crate::vfont::VectorFont::from_bytes(SLOT_CODES_FONT, "Saito Slot Codes (bundled)").expect("the bundled slot codes font parses")));
    &FONT_PARSED
}

/// Saito Slot Codes Thin: the narrow 4 by 5 (1px-stroke) slot codes used by
/// games whose slot-code plates carry slim letters (EXE2, `0x086CD820`).
pub const THIN_SLOT_CODES_FONT: &[u8] = include_bytes!("../fonts/saito-slot-codes/SaitoSlotCodesThin-Regular.otf");

/// The narrow slot codes' font, parsed once.
pub fn thin_slot_codes_font() -> &'static std::sync::Arc<crate::vfont::VectorFont> {
    static FONT_PARSED: std::sync::LazyLock<std::sync::Arc<crate::vfont::VectorFont>> = std::sync::LazyLock::new(|| {
        std::sync::Arc::new(crate::vfont::VectorFont::from_bytes(THIN_SLOT_CODES_FONT, "Saito Slot Codes Thin (bundled)").expect("the bundled thin slot codes font parses"))
    });
    &FONT_PARSED
}

/// Which font a [`Fitted`] is drawn in, each a font of the game's own
/// glyphs: the numbers' (Saito Digits), the banners' numbers' (Saito
/// Banner Digits), the chip window's codes' (Saito Chip Codes), or the
/// slots' (Saito Slot Codes / Saito Slot Codes Thin).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    Digits,
    BannerDigits,
    BannerDigitsExe2,
    BannerDigitsExe3,
    BannerDigitsExe4,
    ChipCodes,
    SlotCodes,
    ThinSlotCodes,
}

impl Face {
    /// The banner digits font matching `style`'s ROM generation.
    pub fn banner_digits(style: saito_assets::BannerStyle) -> Face {
        use saito_assets::BannerStyle;
        match style {
            BannerStyle::Exe2 => Face::BannerDigitsExe2,
            BannerStyle::Exe3 => Face::BannerDigitsExe3,
            BannerStyle::Exe4 => Face::BannerDigitsExe4,
            BannerStyle::Exe1 | BannerStyle::Oss | BannerStyle::Exe5 => Face::BannerDigits,
        }
    }

    pub fn font(self) -> &'static std::sync::Arc<crate::vfont::VectorFont> {
        match self {
            Face::Digits => digits_font(),
            Face::BannerDigits => banner_digits_font(),
            Face::BannerDigitsExe2 => banner_digits_exe2_font(),
            Face::BannerDigitsExe3 => banner_digits_exe3_font(),
            Face::BannerDigitsExe4 => banner_digits_exe4_font(),
            Face::ChipCodes => chip_codes_font(),
            Face::SlotCodes => slot_codes_font(),
            Face::ThinSlotCodes => thin_slot_codes_font(),
        }
    }

    /// The characters its metrics are read off (its digits, or its codes).
    fn chars(self) -> &'static str {
        match self {
            Face::Digits | Face::BannerDigits | Face::BannerDigitsExe2 | Face::BannerDigitsExe3 | Face::BannerDigitsExe4 => "0123456789",
            Face::ChipCodes | Face::SlotCodes | Face::ThinSlotCodes => CODES,
        }
    }

    /// Whether its glyphs stand where the game's stand down their face box
    /// (a code font: its face's top to the baseline the box's height, '*'
    /// at its own rows), rather than each centered down it (the digits, all
    /// one height but the signs).
    pub fn rows_as_drawn(self) -> bool {
        matches!(self, Face::ChipCodes | Face::SlotCodes | Face::ThinSlotCodes)
    }

    /// The weight its glyphs are drawn at in a face box `height` frame pixels
    /// tall, where its font has a weight axis (Saito Digits): the box
    /// squeezes its design (10 pixels) by `s = height / 10`, its bars with
    /// it, and the weight gives them back the game's 2 pixels, 400 + 600 x
    /// (2 / s - 2), within the axis (the enemies' 8: 700; the HP box's 10:
    /// 400; the chip window's 11: 400, the axis's least). None: a font
    /// without one.
    pub fn weight(self, height: f32) -> Option<f32> {
        let f = self.font().font();
        let axis = f.variations().find(|v| v.tag() == swash::tag_from_bytes(b"wght"))?;
        let s = height / self.game().tall.max(1e-3);
        let w = axis.default_value() + (DIGIT_BAR / s.max(1e-3) - DIGIT_BAR) / BAR_PER_WEIGHT;
        Some(w.clamp(axis.min_value(), axis.max_value()))
    }

    /// Its game metrics.
    pub fn game(self) -> GameMetrics {
        static DIGITS: std::sync::LazyLock<GameMetrics> = std::sync::LazyLock::new(|| GameMetrics::of(Face::Digits));
        static BANNER: std::sync::LazyLock<GameMetrics> = std::sync::LazyLock::new(|| GameMetrics::of(Face::BannerDigits));
        static BANNER_EXE2: std::sync::LazyLock<GameMetrics> = std::sync::LazyLock::new(|| GameMetrics::of(Face::BannerDigitsExe2));
        static BANNER_EXE3: std::sync::LazyLock<GameMetrics> = std::sync::LazyLock::new(|| GameMetrics::of(Face::BannerDigitsExe3));
        static BANNER_EXE4: std::sync::LazyLock<GameMetrics> = std::sync::LazyLock::new(|| GameMetrics::of(Face::BannerDigitsExe4));
        static CHIP: std::sync::LazyLock<GameMetrics> = std::sync::LazyLock::new(|| GameMetrics::of(Face::ChipCodes));
        static SLOT: std::sync::LazyLock<GameMetrics> = std::sync::LazyLock::new(|| GameMetrics::of(Face::SlotCodes));
        static THIN_SLOT: std::sync::LazyLock<GameMetrics> = std::sync::LazyLock::new(|| GameMetrics::of(Face::ThinSlotCodes));
        match self {
            Face::Digits => *DIGITS,
            Face::BannerDigits => *BANNER,
            Face::BannerDigitsExe2 => *BANNER_EXE2,
            Face::BannerDigitsExe3 => *BANNER_EXE3,
            Face::BannerDigitsExe4 => *BANNER_EXE4,
            Face::ChipCodes => *CHIP,
            Face::SlotCodes => *SLOT,
            Face::ThinSlotCodes => *THIN_SLOT,
        }
    }
}

/// A font's metrics as the game's: frame pixels a font unit across (its
/// glyphs' advance one game cell), its glyphs' faces' insets in their cell
/// (frame pixels: from the cell's left to the faces' left, from the faces'
/// right to the cell's right), and their design's height (frame pixels at
/// a pixel a glyph pixel), read off the font.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameMetrics {
    pub across: f32,
    pub inset: (f32, f32),
    pub tall: f32,
}

impl GameMetrics {
    fn of(face: Face) -> GameMetrics {
        let f = face.font().font();
        let cmap = f.charmap();
        let advance = f.glyph_metrics(&[]).advance_width(cmap.map(face.chars().chars().next().unwrap_or('0')));
        let across = CELL as f32 / advance.max(1.0);
        let inks: Vec<[f32; 4]> = face.chars().chars().filter_map(|c| ink_box(face, cmap.map(c), None)).collect();
        let left = inks.iter().map(|b| b[0]).fold(f32::MAX, f32::min);
        let right = inks.iter().map(|b| b[2]).fold(f32::MIN, f32::max);
        let tall = inks.iter().map(|b| b[3] - b[1]).fold(0.0, f32::max) * across;
        GameMetrics { across, inset: (left * across, (advance - right) * across), tall }
    }
}

/// A set of digits' characters (and the chip window's '?').
pub const DIGITS: &str = "0123456789?";

/// The chip codes' characters.
pub const CODES: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ*";

impl NumberSet {
    /// The set as the set of `chars` (a sign's: '+', "x2").
    pub fn with_set(self, chars: &str) -> NumberSet {
        NumberSet { set: chars.into(), ..self }
    }

    /// The set in another digit font (the banners').
    pub fn in_font(self, font: Face) -> NumberSet {
        NumberSet { font, ..self }
    }
}

/// A game cell's width: a character a cell.
pub const CELL: i32 = 8;

/// Characters of a number (or a chip code) drawn in a font of the game's
/// glyphs ([`TextItem::fitted`]): each one's face box (x, y, width, height
/// in frame pixels from the item's box's top left), the characters of its
/// set (`set`: the glyphs are drawn a glyph pixel a frame pixel across, at
/// their places in their faces, and down at one scale, the set's ink the
/// boxes' height), and the paint.
#[derive(Clone, Debug, PartialEq)]
pub struct Fitted {
    pub glyphs: Vec<(char, [f32; 4])>,
    pub set: String,
    /// The face's colors down the boxes' rows (BGR555), its rim's and its
    /// shadow's.
    pub fill: Vec<u16>,
    pub rim: Option<u16>,
    pub shadow: Option<u16>,
    /// Its font.
    pub face: Face,
    /// Each glyph's glyph id, where its run was shaped (a tabular figure);
    /// none: its character's.
    pub ids: Vec<u16>,
}

/// How a set of the game's number glyphs looks ([`NumberSet::of`]).
#[derive(Clone, Debug, PartialEq)]
pub struct NumberSet {
    /// The box its faces fill in their cells: x, y, width, height.
    pub face: [i32; 4],
    /// Its font (a digit font: Saito Digits, or the banners').
    pub font: Face,
    /// Its characters (`Fitted::set`).
    pub set: String,
    pub fill: Vec<u16>,
    pub rim: Option<u16>,
    pub shadow: Option<u16>,
}

impl NumberSet {
    /// A set's look (the game's, read off its glyphs) in `palette`.
    pub fn of(d: &Digits, palette: &Palette) -> NumberSet {
        let color = |c: u8| palette[c as usize & 15];
        NumberSet {
            face: d.face.map(|v| v as i32),
            font: Face::Digits,
            set: DIGITS.into(),
            fill: d.fill.iter().map(|&c| color(c)).collect(),
            rim: d.rim.map(color),
            shadow: d.shadow.map(color),
        }
    }

    /// `chars` in this set's look, a character a cell from the left.
    pub fn fitted(&self, chars: &str) -> Fitted {
        let [x, y, w, h] = self.face.map(|v| v as f32);
        let glyphs = chars.chars().enumerate().filter(|(_, c)| *c != ' ').map(|(i, c)| (c, [(CELL * i as i32) as f32 + x, y, w, h])).collect();
        Fitted { glyphs, set: self.set.clone(), fill: self.fill.clone(), rim: self.rim, shadow: self.shadow, face: self.font, ids: Vec::new() }
    }
}

/// A glyph of a digit font's ink box, in font units: left, bottom, right,
/// top (none: no ink).
fn ink_box(face: Face, glyph: u16, weight: Option<f32>) -> Option<[f32; 4]> {
    let f = face.font().font();
    let mut ctx = swash::scale::ScaleContext::new();
    let mut scaler = ctx.builder(f).size(f.metrics(&coords(face, weight)).units_per_em as f32).variations(axes(weight)).build();
    scaler.scale_outline(glyph).map(|o| {
        let b = o.bounds();
        [b.min.x, b.min.y, b.max.x, b.max.y]
    })
}

/// A weight as a font's variation settings (none: its default).
pub fn axes(weight: Option<f32>) -> impl Iterator<Item = (&'static str, f32)> + Clone {
    weight.map(|w| ("wght", w)).into_iter()
}

/// A font's normalized coordinates at a weight.
fn coords(face: Face, weight: Option<f32>) -> Vec<swash::NormalizedCoord> {
    face.font().font().variations().normalized_coords(axes(weight).map(|(t, v)| swash::Setting { tag: swash::tag_from_str_lossy(t), value: v })).collect()
}

/// `text` shaped in a digit font at a weight, in font units: each glyph's
/// character, glyph, offset and advance.
fn shaped(face: Face, text: &str, weight: Option<f32>) -> Vec<(char, u16, f32, f32)> {
    let f = face.font().font();
    let upem = f.metrics(&coords(face, weight)).units_per_em as f32;
    let mut ctx = swash::shape::ShapeContext::new();
    let mut shaper = ctx.builder(f).size(upem).variations(axes(weight)).build();
    shaper.add_str(text);
    let chars: Vec<char> = text.chars().collect();
    let starts: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let mut out = Vec::new();
    shaper.shape_with(|cluster| {
        let at = starts.iter().position(|&i| i == cluster.source.start as usize).unwrap_or(0);
        for g in cluster.glyphs {
            out.push((chars.get(at).copied().unwrap_or(' '), g.id, g.x, g.advance));
        }
    });
    out
}

/// Where a run of numbers is placed: its first face's left edge, its last
/// face's right edge or its faces' middle at this x (frame pixels: where the
/// picture's are, [`picture_span`]), or its first glyph's ink's left edge
/// (`LeftInk`: after words, ink to ink).
#[derive(Clone, Copy, Debug)]
pub enum Anchor {
    Left(f32),
    Right(f32),
    Center(f32),
    LeftInk(f32),
}

/// Where the picture's number of `n` glyphs of `set` from cell column `x`
/// (frame pixels) has its ink: its first face's left and its last's right.
pub fn picture_span(set: &NumberSet, x: i32, n: usize) -> (f32, f32) {
    let [fx, _, fw, _] = set.face.map(|v| v as f32);
    (x as f32 + fx, x as f32 + (CELL * n.saturating_sub(1) as i32) as f32 + fx + fw)
}

/// Numbers and signs in their sets' looks set as one run of their digit
/// font on cells' rows `y`, with the font's own metrics (every glyph its
/// advance, a game cell), each glyph a glyph pixel a frame pixel across and
/// its part's set's face box tall, never squeezed; placed by `anchor`. An
/// item for each part (each glyph's box its face's: where the font's 6-pixel
/// face is in its cell), and where the run's ink starts and ends. None where
/// the text layer draws no numbers (the original), or a font lacks a
/// character.
pub fn laid(text: &TextSink, parts: &[(String, &NumberSet)], y: i32, anchor: Anchor) -> Option<(Vec<TextItem>, (f32, f32))> {
    if !text.draws_numbers() || parts.iter().any(|(chars, set)| !set.font.font().covers(chars)) {
        return None;
    }
    // (Each part shaped in its set's font, one after another.)
    struct Glyph {
        part: usize,
        c: char,
        glyph: u16,
        // (From the run's start, frame pixels: its face's left, and its ink's
        // left and width.)
        face: f32,
        ink: Option<(f32, f32)>,
    }
    let mut glyphs: Vec<Glyph> = Vec::new();
    let mut pen = 0.0;
    for (k, (chars, set)) in parts.iter().enumerate() {
        let metrics = set.font.game();
        let u = metrics.across;
        // (At the weight its set's face box gives it: `Face::weight`.)
        let weight = set.font.weight(set.face[3] as f32);
        for (c, glyph, dx, a) in shaped(set.font, &chars.replace(' ', ""), weight) {
            let origin = pen + dx * u;
            let ink = ink_box(set.font, glyph, weight).map(|[x0, _, x1, _]| (origin + x0 * u, (x1 - x0) * u));
            glyphs.push(Glyph { part: k, c, glyph, face: origin + metrics.inset.0, ink });
            pen += a * u;
        }
    }
    let first = parts.first()?.1.font.game();
    let last = parts.last()?.1.font.game();
    let first_ink = glyphs.iter().find_map(|g| g.ink).map_or(0.0, |i| i.0);
    let (faces_left, faces_right) = (first.inset.0, pen - last.inset.1);
    let start = match anchor {
        Anchor::Left(x) => x - faces_left,
        Anchor::Right(x) => x - faces_right,
        Anchor::Center(x) => x - (faces_left + faces_right) / 2.0,
        Anchor::LeftInk(x) => x - first_ink,
    };
    let mut boxes: Vec<(Vec<(char, [f32; 4])>, Vec<u16>)> = vec![(Vec::new(), Vec::new()); parts.len()];
    let (mut ink_start, mut ink_end) = (f32::MAX, f32::MIN);
    for g in &glyphs {
        let Some((x, w)) = g.ink else { continue };
        let set = parts[g.part].1;
        let [_, top, face_w, h] = set.face.map(|v| v as f32);
        boxes[g.part].0.push((g.c, [start + g.face, top, face_w, h]));
        boxes[g.part].1.push(g.glyph);
        ink_start = ink_start.min(start + x);
        ink_end = ink_end.max(start + x + w);
    }
    let mut out = Vec::new();
    for ((_, set), (glyphs, ids)) in parts.iter().zip(boxes) {
        let Some(left) = glyphs.iter().map(|g| g.1[0]).reduce(f32::min).map(f32::floor) else { continue };
        let right = glyphs.iter().map(|g| g.1[0] + g.1[2]).fold(left, f32::max);
        let glyphs = glyphs.into_iter().map(|(c, [x, top, w, h])| (c, [x - left, top, w, h])).collect();
        let rect = Rect::new(left as i32, y, (right - left).ceil() as i32 + 1, 16);
        let f = Fitted { glyphs, set: set.set.clone(), fill: set.fill.clone(), rim: set.rim, shadow: set.shadow, face: set.font, ids };
        out.push(TextItem::fitted(f, rect));
    }
    Some((out, (ink_start, ink_end)))
}

/// The character the font draws for the game's "x" of "x2": the times sign
/// (Saito Digits has no `x`: the user, "x shouldn't have a glyph in saito
/// digits, it should only be for multiply").
pub fn times() -> &'static str {
    "×"
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A set of digits with a rim: its face box, its colors the palette's,
    /// a digit a cell.
    #[test]
    fn a_sets_face_box_and_paint() {
        let palette: Palette = std::array::from_fn(|i| i as u16 * 0x421);
        let set = NumberSet::of(&Digits { face: [1, 4, 6, 8], fill: vec![1; 8], rim: Some(6), shadow: None }, &palette);
        assert_eq!(set.face, [1, 4, 6, 8]);
        assert_eq!((set.rim, set.shadow), (Some(palette[6]), None));
        assert!(set.fill.iter().all(|&c| c == palette[1]));
        let f = set.fitted("10");
        assert_eq!(f.glyphs, vec![('1', [1.0, 4.0, 6.0, 8.0]), ('0', [9.0, 4.0, 6.0, 8.0])]);
    }

    /// The digit fonts keep the game's metrics: every digit one advance, a
    /// game cell, and its face 6 frame pixels wide a pixel in from the
    /// cell's left.
    #[test]
    fn digits_are_a_cell_apart() {
        for face in [Face::Digits, Face::BannerDigits, Face::BannerDigitsExe2, Face::BannerDigitsExe3, Face::BannerDigitsExe4] {
            let shaped = shaped(face, "0123456789", None);
            let m = face.game();
            let cells: Vec<f32> = shaped.iter().map(|g| g.3 * m.across).collect();
            assert_eq!(cells, vec![CELL as f32; 10], "{face:?}");
            assert_eq!(m.inset, (1.0, 1.0), "{face:?}");
        }
    }

    /// Saito Digits' weight per place keeps its bars the game's 2 pixels:
    /// the enemies' 8-pixel box at the axis's bold end, the HP box's 10 and
    /// the chip window's 11 at its regular (the axis's least); the other
    /// fonts have no axis. At the bold end a digit keeps its cell and its
    /// ink box, and its bars are half a pixel thicker (the 0's counter).
    #[test]
    fn the_weight_keeps_the_bars() {
        let d = Face::Digits;
        assert_eq!([8.0, 10.0, 11.0, 14.0].map(|h| d.weight(h)), [Some(700.0), Some(400.0), Some(400.0), Some(400.0)]);
        assert!((d.weight(9.0).unwrap() - (400.0 + 600.0 * (2.0 / 0.9 - 2.0))).abs() < 1e-3);
        for face in [Face::BannerDigits, Face::ChipCodes, Face::SlotCodes, Face::ThinSlotCodes] {
            assert_eq!(face.weight(8.0), None, "{face:?}");
        }
        let m = d.game();
        assert_eq!(m.tall, 10.0);
        let cells: Vec<f32> = shaped(d, "0123456789", Some(700.0)).iter().map(|g| g.3 * m.across).collect();
        assert_eq!(cells, vec![CELL as f32; 10]);
        let zero = d.font().font().charmap().map('0');
        assert_eq!(ink_box(d, zero, Some(700.0)), ink_box(d, zero, None));
        // (The counter's top: the 0's inner edge 2 pixels under its top at 400, 2.5 at 700.)
        let counter_top = |w: f32| {
            let f = d.font().font();
            let mut ctx = swash::scale::ScaleContext::new();
            let mut scaler = ctx.builder(f).size(1000.0).variations(axes(Some(w))).build();
            let o = scaler.scale_outline(zero).unwrap();
            o.points().iter().filter(|p| p.x > 260.0 && p.x < 540.0 && p.y > 500.0 && p.y < 990.0).map(|p| p.y.round()).fold(0.0f32, f32::max)
        };
        assert_eq!((counter_top(400.0), counter_top(700.0)), (800.0, 750.0));
    }

    /// The code fonts keep the game's metrics too: every code one advance, a
    /// game cell; the chip window's faces from half a pixel in, 11 tall; the
    /// slots' from a pixel in, 5 tall (Q's tail to the cell's
    /// edge); each on the baseline, '*' within its letters' rows.
    #[test]
    fn codes_are_a_cell_apart() {
        for (face, left, tall) in [(Face::ChipCodes, 0.5, 11.0), (Face::SlotCodes, 1.0, 5.0), (Face::ThinSlotCodes, 1.0, 5.0)] {
            let shaped = shaped(face, CODES, None);
            let m = face.game();
            let cells: Vec<f32> = shaped.iter().map(|g| g.3 * m.across).collect();
            assert_eq!(cells, vec![CELL as f32; CODES.len()], "{face:?}");
            assert_eq!(m.inset.0, left, "{face:?}");
            assert!(m.inset.1 >= 0.0, "{face:?}: {m:?}");
            let cmap = face.font().font().charmap();
            let rows = |c: char| ink_box(face, cmap.map(c), None).map(|[_, y0, _, y1]| (y0 * m.across, y1 * m.across)).unwrap();
            assert_eq!(rows('A'), (0.0, tall), "{face:?}");
            let star = rows('*');
            assert!(star.0 >= 0.0 && star.1 <= tall, "{face:?}: {star:?}");
        }
    }

    /// A number laid where the picture's is lands on its faces: the HP box's
    /// four digits' faces from a cell's second column, a cell apart.
    #[test]
    fn a_laid_numbers_faces_are_the_pictures() {
        let palette: Palette = std::array::from_fn(|i| i as u16 * 0x421);
        let set = NumberSet::of(&Digits { face: [1, 3, 6, 10], fill: vec![1; 10], rim: None, shadow: None }, &palette);
        let text = TextSink::new(crate::textlayer::Enhancements::ALL, Some(font().as_ref()));
        let (a, b) = picture_span(&set, 16, 4);
        let (items, _) = laid(&text, &[("1234".to_string(), &set)], 0, Anchor::Right(b)).unwrap();
        let f = items[0].fitted.as_ref().unwrap();
        let x0 = items[0].rect.x as f32;
        let lefts: Vec<f32> = f.glyphs.iter().map(|g| x0 + g.1[0]).collect();
        assert_eq!(lefts, vec![a, a + 8.0, a + 16.0, a + 24.0]);
        assert!(f.glyphs.iter().all(|g| g.1[2] == 6.0 && g.1[3] == 10.0));
    }

    #[test]
    fn the_fonts_have_the_numbers_and_signs() {
        assert!(font().covers("0123456789+?"));
        assert!(digits_font().covers("0123456789+?"));
        assert!(digits_font().covers(times()));
        assert!(banner_digits_font().covers("0123456789"));
        assert!(banner_digits_exe2_font().covers("0123456789"));
        assert!(banner_digits_exe3_font().covers("0123456789"));
        assert!(banner_digits_exe4_font().covers("0123456789"));
    }
}
