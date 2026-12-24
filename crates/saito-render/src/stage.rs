//! The battle stage: the scrolling background (layer priority 3) and the
//! field's panels (priority 2), which share one set of tiles and the first
//! nine background palettes.
//!
//! The field is the game's (docs/design/rules-in-luau.md §7.4, as
//! built; a match plays one game, docs/design/content-model-v2.md §4.0):
//! its tiles, palettes and their cycles, highlights and front edges. A
//! panel type that field doesn't draw is a normal panel of its owner's,
//! tinted, never a hole; so is a highlight it lacks ([`FieldArt`]).

use crate::audit::Problems;
use crate::compose::Layer;
use crate::lookups;
use crate::graphics::Graphics;
use saito_assets::{AnimTarget, Background, Field, GfxAnim, MapEntry, Palette, PaletteAnim};
use saito_battle::Battle;
use saito_battle::content::Content;
use saito_battle::field::{self, PanelType};

/// The field's first tile column per panel column x (0..=7), by whether
/// the view is mirrored (`byte_800C0AA`; -5 is off screen).
const PANEL_COLUMNS: [[i32; 8]; 2] = [[-5, 0, 5, 10, 15, 20, 25, 30], [30, 25, 20, 15, 10, 5, 0, -5]];

/// The color a panel the field doesn't draw is tinted toward (magenta), by
/// half: a normal panel that shows it is no panel of the field's own.
const TINT: [u16; 3] = [31, 0, 31];

/// Where a panel type's or a highlight's art comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Art {
    /// The game's field draws it.
    Field,
    /// The field doesn't draw it: a normal panel, tinted.
    Tint,
}

/// Whether the game's field draws each panel type and each highlight
/// (docs/design/rules-in-luau.md §7.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldArt {
    /// By the game's panel types' numbers.
    panels: Vec<Art>,
    highlights: [Art; 2],
}

impl FieldArt {
    /// The art of the game's arena: a panel type is the game's field's if
    /// it draws the type, else tinted; so is a highlight.
    pub fn of(c: &Content, graphics: &Graphics) -> FieldArt {
        Self::for_field(c, &graphics.bundle().field)
    }

    fn for_field(c: &Content, field: &Field) -> FieldArt {
        let panels = c.rules().panels.names.iter().map(|t| if field.draws(t) { Art::Field } else { Art::Tint }).collect();
        let highlights = [1, 2].map(|h| if field.highlights.len() >= h { Art::Field } else { Art::Tint });
        FieldArt { panels, highlights }
    }

    /// Panel type `t`'s art (a type its game hasn't, tinted).
    pub fn panel(&self, t: PanelType) -> Art {
        self.panels.get(t.0 as usize).copied().unwrap_or(Art::Tint)
    }

    /// Highlight `h`'s art (1 or 2; a larger number reads as 2, as the
    /// original reads it).
    pub fn highlight(&self, h: u8) -> Art {
        self.highlights[highlight_index(h)]
    }
}

/// A highlight's place in a field's `highlights` (`highlight - 1`, at most
/// the second).
fn highlight_index(h: u8) -> usize {
    (h.max(1) as usize - 1).min(1)
}

/// Background tiles and palettes at one moment.
pub struct Stage<'a> {
    /// The arena's panels, or the game's default.
    field: &'a Field,
    /// The background, from its own game's graphics.
    background: Option<&'a Background>,
    /// Effective tile wrap dimensions `(width, height)` for `background`.
    /// On a non-scrolling axis whose tilemap repeats a smaller motif whose
    /// period does not divide the full map dimension (e.g. EXE4.5 Internet 2's
    /// 10-tile vertical motif inside a 32-tile GBA screenblock), wrapping at
    /// the motif's period keeps the GBA viewport identical while eliminating
    /// seams in extended widescreen/portrait viewports.
    background_wrap: (i32, i32),
    /// Background palettes 0..16.
    pub palettes: [Palette; 16],
    /// Tile replacements from running animations: (first tile, frame).
    tile_anims: Vec<(u16, &'a saito_assets::Tiles)>,
    /// Background scroll in pixels.
    scroll: (i32, i32),
    /// The part of a pixel past `scroll`, in sixteenths, of a scroll by
    /// sixteenths of a pixel a frame (the game's scroll counters keep it:
    /// the screen shows the whole pixels; the smooth motion's glide shows
    /// it, `Stage::draw_background_wide`).
    sub: (u8, u8),
    /// Whether the game's field draws each panel type and highlight.
    art: FieldArt,
}

/// Frame counters that drive the stage's animations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StageClock {
    /// Frames the background has scrolled and animated for.
    pub background: u32,
    /// Times the field has been drawn (panel palettes cycle with it): the
    /// battle's ticks, one a frame from its first (whose intro starts a
    /// speeding scroll, `saito_assets::Speeding`), through the custom
    /// screen and the pause.
    pub field: u32,
}

impl StageClock {
    /// The clock for a battle. The background has moved once per frame
    /// since the round's init began (one frame more in the first round of
    /// a set of a game whose intro waits a tick after its init, EXE6's and
    /// EXE5's: the background is set up a frame earlier; none in EXE4's,
    /// whose intro goes on from its init on the same tick, `flow`'s
    /// `intro_steps_on_init`; measured against the originals); the field is
    /// drawn once per running tick.
    pub fn of(b: &Battle) -> StageClock {
        let head_start = (b.setup.score.round == 0 && !b.game_rules().flow.intro_steps_on_init) as u32;
        StageClock { background: b.round.frames.wrapping_add(head_start), field: b.round.ticks }
    }

    /// This clock moved on by `by`'s frames, each counter wrapping as the
    /// battle's do.
    pub fn ahead(self, by: StageClock) -> StageClock {
        StageClock { background: self.background.wrapping_add(by.background), field: self.field.wrapping_add(by.field) }
    }

    /// A frame more, as a tick of `b` would have moved [`StageClock::of`]
    /// with nothing else of it changing: the background's frame, and the
    /// field's where the round runs (in a round's end state the battle's
    /// ticks stand still, `round.ticks`, and its field's clock with them).
    pub fn step(&mut self, b: &Battle) {
        self.background = self.background.wrapping_add(1);
        if b.round.top == saito_battle::battle::top::RUNNING {
            self.field = self.field.wrapping_add(1);
        }
    }
}

/// A field's palettes at a moment: its own from `first_palette` on, and
/// its cycling panel palettes' frames.
fn field_palettes(f: &Field, clock: StageClock) -> [Palette; 16] {
    let mut palettes = [[0u16; 16]; 16];
    for (i, p) in f.palettes.iter().enumerate() {
        if let Some(slot) = palettes.get_mut(f.first_palette as usize + i) {
            *slot = *p;
        }
    }
    for anim in &f.palette_anims {
        if let (Some(p), Some(slot)) = (panel_palette(anim, clock.field), palettes.get_mut(anim.slot as usize)) {
            *slot = p;
        }
    }
    palettes
}

/// A color tinted toward [`TINT`] by half.
fn tint(c: u16) -> u16 {
    let ch = |shift: u16, to: u16| (((c >> shift) & 31) + to) / 2;
    ch(0, TINT[0]) | ch(5, TINT[1]) << 5 | ch(10, TINT[2]) << 10
}

/// What a panel shows: a block of the game's field, and whether tinted.
type Shown<'f> = (&'f [MapEntry], bool);

/// How many palettes, from background palette 0, a palette flash fills
/// with white (`sub_80E10C0`, EXE4's 0x080E2A34: the stage's nine).
const FLASH_PALETTES: usize = 9;

impl<'a> Stage<'a> {
    /// The field of the arena's game (`arena`, its root) and the fields it
    /// borrows from, of `packs`, behind `background` (none: the backdrop).
    /// `flashed`: a palette flash that comes before the fades fills the
    /// stage's palettes with white this frame, in the palette transforms'
    /// first slot: after the palettes' own frames, before the background's
    /// palette shifts (EXE4's 0x0800258C runs its slots in order: the
    /// flash's 0, a background's shift 3, the dimming's 18), so a shifted
    /// palette shows the shifted white.
    pub fn new(graphics: &Graphics<'a>, c: &Content, background: Option<&'a Background>, clock: StageClock, flashed: bool) -> Stage<'a> {
        let flash = if flashed { crate::compose::Fade::White(16) } else { crate::compose::Fade::None };
        Self::with_panels(graphics, c, background, None, clock, flash, crate::compose::Fade::None)
    }

    pub(crate) fn with_panels(
        graphics: &Graphics<'a>,
        c: &Content,
        background: Option<&'a Background>,
        panels: Option<&'a Field>,
        clock: StageClock,
        flash_before: crate::compose::Fade,
        pre_flash_dim: crate::compose::Fade,
    ) -> Stage<'a> {
        let field = panels.or_else(|| background.and_then(|bg| bg.field.as_deref())).unwrap_or(&graphics.bundle().field);
        let art = FieldArt::for_field(c, field);
        let mut palettes = field_palettes(field, clock);
        let mut tile_anims = Vec::new();
        let mut scroll = (0, 0);
        let mut sub = (0, 0);
        let mut shifts = Vec::new();
        let background_wrap = background.map_or((0, 0), background_wrap_tiles);
        if let Some(bg) = background {
            if let Some(p) = bg.palette {
                palettes[0] = p;
            }
            let n = clock.background;
            let counter = |step: i32| (((step.wrapping_mul(n as i32)) as u32 >> 4) & 0xFFFF) as i32;
            // (A speeding scroll on the background's clock, or from the
            // battle's first frame on its ticks: the background's runs from
            // the round's init, which a recording starts past.)
            scroll = match bg.speeding {
                Some(s) => s.offset(if s.from_battle { clock.field } else { n }),
                None => (counter(bg.scroll.0), counter(bg.scroll.1)),
            };
            // (The counter's low four bits, below the pixel it shows. A
            // speeding scroll moves by whole pixels a frame: none.)
            let part = |step: i32| (step.wrapping_mul(n as i32) & 15) as u8;
            if bg.speeding.is_none() {
                sub = (part(bg.scroll.0), part(bg.scroll.1));
            }
            for anim in &bg.anims {
                let Some(frame) = anim_frame(anim, n) else { continue };
                let fr = &anim.frames[frame];
                match anim.target {
                    AnimTarget::Tiles { first, .. } => tile_anims.push((first, &fr.tiles)),
                    AnimTarget::Palettes { first, .. } => {
                        for (i, p) in fr.palettes.iter().enumerate() {
                            if let Some(slot) = palettes.get_mut(first as usize + i) {
                                *slot = *p;
                            }
                        }
                    }
                    // (After the palettes' own frames: EXE4's 0x0800258C
                    // shifts the palettes as shown.)
                    AnimTarget::PaletteShift { first, count, darken } => shifts.push((first, count, darken, fr.shift)),
                    AnimTarget::Nothing => {}
                }
            }
        }
        if flash_before != crate::compose::Fade::None {
            for slot in palettes.iter_mut().take(FLASH_PALETTES) {
                *slot = slot.map(|c| crate::compose::apply_fade(c, flash_before));
            }
        }
        for (first, count, darken, by) in shifts {
            for slot in palettes.iter_mut().skip(first as usize).take(count as usize) {
                *slot = slot.map(|c| saito_assets::shift_color(c, by, darken));
            }
        }
        if pre_flash_dim != crate::compose::Fade::None {
            for slot in palettes.iter_mut().take(FLASH_PALETTES) {
                *slot = slot.map(|c| crate::compose::apply_fade(c, pre_flash_dim));
            }
        }
        Stage { field, background, background_wrap, palettes, tile_anims, scroll, sub, art }
    }

    /// A tile of the shared tile block by number.
    fn tile(&self, n: u16) -> Option<&'a [u8]> {
        for &(first, tiles) in self.tile_anims.iter().rev() {
            if n >= first {
                if let Some(t) = tiles.get((n - first) as usize) {
                    return Some(t);
                }
            }
        }
        if let Some(bg) = self.background {
            if n >= bg.first_tile {
                if let Some(t) = bg.tiles.get((n - bg.first_tile) as usize) {
                    return Some(t);
                }
            }
        }
        let f = self.field;
        n.checked_sub(f.first_tile).and_then(|i| f.tiles.get(i as usize))
    }

    fn put(&self, layer: &mut Layer, e: MapEntry, x: i32, y: i32) {
        if let Some(t) = self.tile(e.tile) {
            layer.draw_tile(t, &self.palettes[e.palette as usize & 15], x, y, e.hflip, e.vflip);
        }
    }

    /// A map entry of the game's field, with the stage's tiles and
    /// palettes; `tinted`, its colors tinted ([`tint`]).
    pub(crate) fn put_from(&self, layer: &mut Layer, e: MapEntry, x: i32, y: i32, tinted: bool) {
        if !tinted {
            return self.put(layer, e, x, y);
        }
        let (tile, palette) = (self.tile(e.tile), &self.palettes[e.palette as usize & 15]);
        let Some(tile) = tile else { return };
        match tinted {
            true => layer.draw_tile(tile, &palette.map(tint), x, y, e.hflip, e.vflip),
            false => layer.draw_tile(tile, palette, x, y, e.hflip, e.vflip),
        }
    }

    /// The background layer, across the whole of it (it wraps both ways): a
    /// layer larger than the original's screen shows it on past each of
    /// that screen's edges.
    pub fn draw_background(&self, layer: &mut Layer) {
        let Some(bg) = self.background else { return };
        let (wrap_w, wrap_h) = self.background_wrap;
        let (w, h) = (wrap_w * 8, wrap_h * 8);
        if w == 0 || h == 0 {
            return;
        }
        // Draw the tiles overlapping the layer, from its first column and
        // row (on the original's screen), then let the layer clip.
        let (sx, sy) = (self.scroll.0.rem_euclid(w), self.scroll.1.rem_euclid(h));
        let (left, top) = (-layer.origin().0, -layer.origin().1);
        let (first, first_row) = (left - (left + sx).rem_euclid(8), top - (top + sy).rem_euclid(8));
        for ty in 0..=(layer.height as i32 / 8 + 1) {
            for tx in 0..=(layer.width as i32 / 8 + 1) {
                let (px, py) = (first + tx * 8, first_row + ty * 8);
                let mx = ((px + sx) / 8).rem_euclid(wrap_w) as usize;
                let my = ((py + sy) / 8).rem_euclid(wrap_h) as usize;
                let e = bg.map[my * bg.map_width as usize + mx];
                self.put(layer, e, px, py);
            }
        }
    }

    /// The part of a pixel the background has scrolled past what the
    /// screen shows, in sixteenths of a pixel on each axis.
    pub fn background_sub(&self) -> (u8, u8) {
        self.sub
    }

    /// The background as [`Stage::draw_background`] draws it, `w` by `h`
    /// pixels from the original screen's column `left` and row `top` (wider
    /// and taller than the frame: the pixels a glide shows past its edges),
    /// its colors through `color`, `backdrop` where it is clear.
    pub fn draw_background_wide(&self, (left, top): (i32, i32), (w, h): (usize, usize), backdrop: u16, color: impl Fn(u16) -> u16) -> Vec<u16> {
        let mut out = vec![color(backdrop); w * h];
        let Some(bg) = self.background else { return out };
        let (wrap_w, wrap_h) = self.background_wrap;
        let (mw, mh) = (wrap_w * 8, wrap_h * 8);
        if mw == 0 || mh == 0 {
            return out;
        }
        let (sx, sy) = (self.scroll.0.rem_euclid(mw), self.scroll.1.rem_euclid(mh));
        // (Its columns and rows from `out`'s first; the tiles from the one
        // that holds it.)
        let (first, first_row) = (-(left + sx).rem_euclid(8), -(top + sy).rem_euclid(8));
        for ty in 0..=(h as i32 / 8 + 1) {
            for tx in 0..=(w as i32 / 8 + 1) {
                let (px, py) = (first + tx * 8, first_row + ty * 8);
                let mx = ((left + px + sx) / 8).rem_euclid(wrap_w) as usize;
                let my = ((top + py + sy) / 8).rem_euclid(wrap_h) as usize;
                let e = bg.map[my * bg.map_width as usize + mx];
                let Some(tile) = self.tile(e.tile) else { continue };
                let palette = &self.palettes[e.palette as usize & 15];
                for row in 0..8 {
                    let y = py + row;
                    if !(0..h as i32).contains(&y) {
                        continue;
                    }
                    let r = if e.vflip { 7 - row } else { row } as usize;
                    for col in 0..8 {
                        let x = px + col;
                        if !(0..w as i32).contains(&x) {
                            continue;
                        }
                        let c = if e.hflip { 7 - col } else { col } as usize;
                        let i = tile[r * 8 + c];
                        if i != 0 {
                            out[y as usize * w + x as usize] = color(palette[i as usize] & 0x7FFF);
                        }
                    }
                }
            }
        }
        out
    }

    /// The field layer, as `sub_800C5E0` draws it every frame: each
    /// panel's 5x3 tile block by its displayed type and owner (from the
    /// viewer's side), highlights, missing panels, and front edges, each
    /// from the field [`FieldArt`] says. The layer scrolls with the camera
    /// (a shake moves it by whole pixels).
    pub fn draw_field(&self, b: &Battle, layer: &mut Layer, local_side: u8, view: &crate::objects::View, problems: &mut Problems) {
        let (cx, cy) = (view.camera.0 >> 16, view.camera.1 >> 16);
        let f = self.field;
        if f.panels.is_empty() {
            return;
        }
        let mirror = (local_side & 1) as usize;
        let block = |layer: &mut Layer, entries: &[MapEntry], col: i32, row: i32, w: i32, tinted: bool| {
            for (i, &e) in entries.iter().enumerate() {
                let (dx, dy) = (i as i32 % w, i as i32 / w);
                self.put_from(layer, e, (col + dx) * 8 - cx, (row + dy) * 8 - cy, tinted);
            }
        };
        let blank = |layer: &mut Layer, col: i32, row: i32, w: i32, h: i32| {
            for y in row * 8 - cy..(row + h) * 8 - cy {
                for x in col * 8 - cx..(col + w) * 8 - cx {
                    layer.clear_pixel(x, y);
                }
            }
        };
        let void_broken = b.content.rules().panels.roles.broken == b.content.rules().panels.roles.missing;
        let broken_kind = b.content.rules().panels.roles.broken;
        let is_void = |panel: &field::Panel| {
            !panel.visible || (void_broken && panel.blink.map_or(panel.display_kind, |(k, _)| k) == broken_kind)
        };
        for y in 0..5u8 {
            for x in 0..8u8 {
                if !field::is_valid(x, y) {
                    continue;
                }
                let p = &b.field.panels[y as usize][x as usize];
                let col = PANEL_COLUMNS[mirror][x as usize];
                let row = 3 * y as i32 + 6;
                let edge_row = 3 * (y as i32 + 1) + 6;
                if !p.visible {
                    blank(layer, col, row, 5, 3);
                    blank(layer, col, edge_row, 5, 1);
                    // A highlighted panel the game's drawing left alone
                    // shows what it last did (`Panel::kept`).
                    if let Some(kept) = kept_look(&b.content, p)
                        && let Some((entries, tinted)) = shown(&b.content, &self.art, f, &kept, local_side, y, problems)
                    {
                        block(layer, entries, col, row, 5, tinted);
                    }
                    continue;
                }
                if let Some((entries, tinted)) = shown(&b.content, &self.art, f, p, local_side, y, problems) {
                    block(layer, entries, col, row, 5, tinted);
                }
                let draw_edge = if void_broken {
                    !is_void(p) && (p.front_edge || (y < 3 && is_void(&b.field.panels[(y + 1) as usize][x as usize])))
                } else {
                    p.front_edge
                };
                if draw_edge {
                    let owner = (p.display_alliance ^ local_side) as usize & 1;
                    block(layer, &f.front_edges[owner], col, edge_row, 5, false);
                }
            }
        }
    }
}

/// What panel `p` (in row `y`) shows, with the lookups drawing it makes: a
/// highlight (a blink, `object_setPanelTypeBlink`, shows before one), else
/// its block by its displayed type (or its blink's) and owner, from the
/// viewer's side (a road's direction mirrored on the right-hand console: the
/// road carrying the other way), each from the game's `field` where `art`
/// says it draws it, or a normal panel tinted.
fn shown<'f>(
    c: &Content,
    art: &FieldArt,
    field: &'f Field,
    p: &field::Panel,
    local_side: u8,
    y: u8,
    problems: &mut Problems,
) -> Option<Shown<'f>> {
    let (mut kind, alliance) = p.blink.unwrap_or((p.display_kind, p.display_alliance));
    let owner = (alliance ^ local_side) as usize & 1;
    // A tinted normal panel of the owner's (`what`: the type or highlight
    // no field draws).
    let normal = c.rules().panels.roles.normal;
    let tinted = |what: u8, problems: &mut Problems| {
        lookups::panel_tint(c, what, problems);
        match art.panel(normal) {
            Art::Field => lookups::panel_block(c, field, normal, owner, y, problems).map(|e| (e, true)),
            Art::Tint => None,
        }
    };
    // A blink shows over a highlight where the panel holds what it is drawn
    // as (`sub_800C5E0` reads the blink's latch first); where the game keeps
    // that in tables of its own, its drawing reads the highlight first
    // (`PanelDrawn::OwnTables`), and the highlight shows through a blink.
    let highlight_first = c.rules().panels.drawn == saito_battle::content::PanelDrawn::OwnTables;
    if p.highlight != 0 && (p.blink.is_none() || highlight_first) {
        return match art.highlight(p.highlight) {
            Art::Field => Some((&field.highlights[highlight_index(p.highlight)][..], false)),
            Art::Tint => tinted(lookups::HIGHLIGHT_TINT + highlight_index(p.highlight) as u8 + 1, problems),
        };
    }
    if local_side & 1 == 1 {
        kind = c.rules().panels.mirrored(kind);
    }
    match art.panel(kind) {
        Art::Field => lookups::panel_block(c, field, kind, owner, y, problems).map(|e| (e, false)),
        Art::Tint => tinted(kind.0, problems),
    }
}

/// The panel a highlighted panel that isn't visible still shows, where the
/// game's drawing leaves such a panel as it was (`PanelDrawn::OwnTables`):
/// what it last showed, if it was visible then (`Panel::kept`).
fn kept_look(c: &Content, p: &field::Panel) -> Option<field::Panel> {
    let own_tables = c.rules().panels.drawn == saito_battle::content::PanelDrawn::OwnTables;
    let k = p.kept;
    (own_tables && p.highlight != 0 && k.visible).then(|| field::Panel {
        visible: true,
        highlight: k.highlight,
        blink: None,
        display_kind: k.kind,
        display_alliance: k.alliance,
        ..*p
    })
}

/// The lookups `Stage::draw_field` makes, without drawing (`--audit`): what
/// each shown panel shows.
pub fn field_lookups(b: &Battle, graphics: &Graphics, local_side: u8, problems: &mut Problems) {
    let art = FieldArt::of(&b.content, graphics);
    let field = &graphics.bundle().field;
    if field.panels.is_empty() {
        return;
    }
    for y in 0..5u8 {
        for x in 0..8u8 {
            let p = &b.field.panels[y as usize][x as usize];
            if field::is_valid(x, y) && p.visible {
                shown(&b.content, &art, field, p, local_side, y, problems);
            }
        }
    }
}

/// Which frame of a panel palette animation shows after `calls` draws
/// (`sub_800C192`: when the timer runs out the next frame shows and holds
/// for its duration). None = the palette loaded at battle start still
/// shows.
fn panel_palette(anim: &PaletteAnim, calls: u32) -> Option<Palette> {
    let n = anim.frames.len();
    if n == 0 || calls < anim.initial_timer.max(1) as u32 {
        return None;
    }
    let mut frame = 0usize;
    let mut timer = anim.initial_timer as i32;
    for _ in 0..calls {
        timer -= 1;
        if timer > 0 {
            continue;
        }
        frame = (frame + 1) % n;
        timer = anim.frames[frame].1 as i32;
    }
    Some(anim.frames[frame].0)
}

/// Effective `(width, height)` in tiles to wrap `bg` by when rendering.
///
/// GBA battle backgrounds live in a 32x32 screenblock, but the hardware screen
/// is only 30x20 tiles. When a background does not scroll along an axis, its
/// repeating motif's period sometimes does not divide 32 (e.g. EXE4.5
/// Internet 2's 10-tile vertical motif or EXE4 Lan's HP's 18-tile vertical
/// motif, both scrolling horizontally only). Wrapping at the motif's period
/// keeps every tile inside `0..map_dim` identical to the original map while
/// preventing cut-off seams in extended widescreen/portrait views.
fn background_wrap_tiles(bg: &Background) -> (i32, i32) {
    let mw = bg.map_width as usize;
    let mh = bg.map_height as usize;
    if mw == 0 || mh == 0 || bg.map.len() < mw * mh {
        return (mw as i32, mh as i32);
    }
    let scrolls_x = bg.scroll.0 != 0 || bg.speeding.is_some_and(|s| s.step.0 != 0);
    let scrolls_y = bg.scroll.1 != 0 || bg.speeding.is_some_and(|s| s.step.1 != 0);
    let wrap_w = if scrolls_x {
        mw
    } else {
        axis_wrap_period(mw, |x1, x2| (0..mh).all(|y| bg.map[y * mw + x1] == bg.map[y * mw + x2]))
    };
    let wrap_h = if scrolls_y {
        mh
    } else {
        axis_wrap_period(mh, |y1, y2| bg.map[y1 * mw..(y1 + 1) * mw] == bg.map[y2 * mw..(y2 + 1) * mw])
    };
    (wrap_w as i32, wrap_h as i32)
}

/// Smallest period `p` along a non-scrolling axis of length `len` that covers
/// at least 1.5 non-uniform cycles (`3 * p <= 2 * len`) and does not evenly
/// divide `len`; otherwise `len`.
fn axis_wrap_period(len: usize, eq: impl Fn(usize, usize) -> bool) -> usize {
    let max_period = (2 * len) / 3;
    for p in 1..=max_period {
        let overlap = len - p;
        if (0..overlap).all(|i| eq(i, i + p)) {
            if len % p != 0 && (1..overlap).any(|i| !eq(0, i)) {
                return p;
            }
            return len;
        }
    }
    len
}

/// Which frame of a GFX animation shows after `calls` updates
/// (`LoadGFXAnim` shows the first frame at once; `ProcessGFXAnims` moves
/// on when a frame's delay runs out).
fn anim_frame(anim: &GfxAnim, calls: u32) -> Option<usize> {
    if anim.frames.is_empty() {
        return None;
    }
    let mut i = 0usize;
    let mut timer = anim.frames[0].delay as i32;
    for _ in 0..calls {
        timer -= 1;
        if timer > 0 {
            continue;
        }
        if i + 1 < anim.frames.len() {
            i += 1;
        } else if let Some(r) = anim.repeat_from {
            i = r.min(anim.frames.len() - 1);
        } else {
            // Ended: the last frame stays.
            timer = i32::MAX;
            continue;
        }
        timer = anim.frames[i].delay as i32;
    }
    Some(i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compose::{HEIGHT, WIDTH};
    use saito_assets::{Bundle, GfxAnimFrame, Tiles};
    use saito_battle::content::testing;

    const RED: u16 = 0x001F;

    #[test]
    fn the_arena_can_supply_its_own_panel_tiles_maps_and_palettes() {
        let b = battle(["normal", "normal", "normal"]);
        let a = Bundle { field: field(&["normal"], 0, [RED, 0]), ..Default::default() };
        let graphics = Graphics::of(&a);
        let mut other = field(&["normal", "sea"], 2, [0x7c00, RED]);
        other.tiles.pixels.fill(2);
        let bg = Background { field: Some(Box::new(other)), ..Default::default() };
        for (background, color, pixel, kind) in [(Some(&bg), 0x7c00, 2, Art::Field), (None, RED, 1, Art::Tint)] {
            let stage = Stage::new(&graphics, &b.content, background, StageClock::default(), false);
            assert_eq!(stage.palettes[1][1], color);
            assert_eq!(stage.tile(0xa3).unwrap()[0], pixel);
            assert_eq!(stage.art.panel(testing::panel("sea")), kind);
            assert_eq!(stage.art.highlight(2), kind);
        }
        let fixed = Stage::with_panels(&graphics, &b.content, Some(&bg), Some(&a.field), StageClock::default(), crate::compose::Fade::None, crate::compose::Fade::None);
        assert_eq!(fixed.palettes[1][1], RED);
        assert_eq!(fixed.tile(0xa3).unwrap()[0], 1);
        assert!(fixed.background.is_some());
    }

    /// A field of one solid tile (number 0xA3) drawing `types` (a block of
    /// palette slot 1 each, colored `colors[0]`), with `highlights`
    /// highlights (palette slot 2, `colors[1]`).
    fn field(types: &[&str], highlights: usize, colors: [u16; 2]) -> Field {
        let entry = |palette| MapEntry { tile: 0xA3, hflip: false, vflip: false, palette };
        let palette = |c: u16| std::array::from_fn(|i| if i == 1 { c } else { 0 });
        Field {
            tiles: Tiles { pixels: vec![1; Tiles::TILE] },
            first_tile: 0xA3,
            palettes: vec![palette(colors[0]), palette(colors[1])],
            first_palette: 1,
            panel_types: types.iter().map(|t| t.to_string()).collect(),
            panels: vec![[entry(1); 15]; 6 * types.len()],
            highlights: vec![[entry(2); 15]; highlights],
            ..Field::default()
        }
    }

    /// A battle on the test content, with a field with the panels `types`
    /// (by name) at (1, 1), (2, 1) and (3, 1), and highlight 2 at (1, 2).
    fn battle(types: [&str; 3]) -> Battle {
        let mut c = testing::build();
        c.define().unwrap_or_else(|e| panic!("{e}"));
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::stats(100));
        testing::on(&mut setup, &c);
        setup.settings = saito_battle::BattleSettings::on(&c, c.stage_by_key(testing::LINK_BATTLE));
        let mut b = Battle::new(setup, std::sync::Arc::new(c));
        for (x, t) in (1..=3).zip(types) {
            b.field.panels[1][x].display_kind = testing::panel(t);
        }
        b.field.panels[2][1].highlight = 2;
        for row in &mut b.field.panels[1..=3] {
            for p in &mut row[1..=6] {
                p.visible = true;
            }
        }
        b
    }

    /// docs/design/rules-in-luau.md §7.4: a panel type the game's field
    /// doesn't draw is a normal panel, tinted; so is a highlight it lacks
    /// (a match plays one game: nothing is borrowed from another's field).
    #[test]
    fn a_panel_the_field_doesnt_draw_is_a_tinted_normal_panel() {
        let b = battle(["sea", "lava", "normal"]);
        let c = &b.content;
        // The field draws every type but the sea and lava, and one
        // highlight.
        let own_types: Vec<&str> = c.rules().panels.names.iter().map(String::as_str).filter(|t| !matches!(*t, "sea" | "lava")).collect();
        let a = Bundle { field: field(&own_types, 1, [RED, 0]), ..Bundle::default() };
        let graphics = Graphics::of(&a);
        let art = FieldArt::of(c, &graphics);
        assert_eq!(art.panel(testing::panel("normal")), Art::Field);
        assert_eq!((art.panel(testing::panel("sea")), art.panel(testing::panel("lava"))), (Art::Tint, Art::Tint));
        assert_eq!((art.highlight(1), art.highlight(2)), (Art::Field, Art::Tint));

        let stage = Stage::new(&graphics, c, None, StageClock::default(), false);
        let mut layer = Layer::new(2, 2);
        let view = crate::objects::View { camera: (0, 0, 0), mirror: false, fade: Default::default() };
        let mut problems = Problems::default();
        stage.draw_field(&b, &mut layer, 0, &view, &mut problems);
        // Row 1's panels are 24 pixels from y 72, columns 40 wide from
        // x -40 (column 0 is off screen).
        let at = |layer: &Layer, x: usize, y: usize| layer.pixels[y * WIDTH + x];
        assert_eq!(at(&layer, 20, 84), tint(RED), "the sea: a normal panel, tinted");
        assert_eq!(at(&layer, 60, 84), tint(RED), "lava: a normal panel, tinted");
        assert_ne!(tint(RED), RED);
        assert_eq!(at(&layer, 100, 84), RED, "a normal panel");
        assert_eq!(at(&layer, 20, 108), tint(RED), "highlight 2, tinted");
    }

    /// Where a game keeps what its panels are drawn as in tables of its own,
    /// its drawing reads a panel's highlight first: a highlight shows
    /// through a blink, and a highlighted panel that isn't visible keeps
    /// what it last showed. Where the panel holds what it is drawn as, the
    /// blink shows, and a panel that isn't visible is drawn as none.
    #[test]
    fn a_highlight_comes_first_where_panels_are_drawn_from_their_own_tables() {
        use saito_battle::content::PanelDrawn;
        const GREEN: u16 = 0x03E0;
        let draw = |drawn: PanelDrawn| {
            let mut b = battle(["normal", "normal", "normal"]);
            let mut c = (*b.content).clone();
            c.rules_mut().panels.drawn = drawn;
            b.content = std::sync::Arc::new(c);
            // (1, 1): highlighted under a blink. (2, 1): highlighted while
            // visible, then not visible, still highlighted.
            let normal = testing::panel("normal");
            b.field.panels[1][1].highlight = 1;
            b.field.panels[1][1].blink = Some((normal, 0));
            b.field.panels[1][2].highlight = 1;
            b.keep_panel_looks();
            b.field.panels[1][2].visible = false;
            b.keep_panel_looks();
            let c = &b.content;
            let types: Vec<&str> = c.rules().panels.names.iter().map(String::as_str).collect();
            let a = Bundle { field: field(&types, 1, [RED, GREEN]), ..Bundle::default() };
            let graphics = Graphics::of(&a);
            let stage = Stage::new(&graphics, c, None, StageClock::default(), false);
            let mut layer = Layer::new(2, 2);
            let view = crate::objects::View { camera: (0, 0, 0), mirror: false, fade: Default::default() };
            stage.draw_field(&b, &mut layer, 0, &view, &mut Problems::default());
            let at = |x: usize, y: usize| layer.pixels[y * WIDTH + x];
            (at(20, 84), at(60, 84))
        };
        assert_eq!(draw(PanelDrawn::OwnTables), (GREEN, GREEN), "the highlight through the blink; the highlight kept");
        assert_eq!(draw(PanelDrawn::InPanel), (RED, crate::compose::CLEAR), "the blink; none");
    }

    /// A flash before the fades fills the stage's nine palettes with white
    /// before a background's palette shift: the shifted palette shows the
    /// shifted white (EXE4's darksoul under SparkMan's flash), the others
    /// white, those past them as they are; without it, the shift is of the
    /// background's own colors.
    #[test]
    fn a_flash_before_the_fades_fills_before_the_background_shifts() {
        let b = battle(["normal", "normal", "normal"]);
        let c = &b.content;
        let a = Bundle { field: field(&["normal"], 0, [RED, 0]), ..Bundle::default() };
        let graphics = Graphics::of(&a);
        let shift = 0x2268;
        let frame = GfxAnimFrame { shift, delay: 1, ..Default::default() };
        let bg = Background {
            palette: Some([0x1234; 16]),
            anims: vec![GfxAnim { target: AnimTarget::PaletteShift { first: 0, count: 1, darken: true }, frames: vec![frame], repeat_from: None }],
            ..Background::default()
        };
        let flashed = Stage::new(&graphics, c, Some(&bg), StageClock::default(), true);
        assert_eq!(flashed.palettes[0], [saito_assets::shift_color(0x7FFF, shift, true); 16]);
        assert_eq!(flashed.palettes[0][0], 23 | 12 << 5 | 23 << 10, "white less (8, 19, 8)");
        assert!(flashed.palettes[1..9].iter().all(|p| *p == [0x7FFF; 16]));
        assert_eq!(flashed.palettes[9], [0; 16]);
        let plain = Stage::new(&graphics, c, Some(&bg), StageClock::default(), false);
        assert_eq!(plain.palettes[0][0], saito_assets::shift_color(0x1234, shift, true));
        assert_eq!(plain.palettes[1][1], RED);
    }

    /// A scroll by sixteenths of a pixel a frame: the screen shows its whole
    /// pixels, and the stage keeps the part of a pixel past them (the
    /// counter's low bits, rounding down: left and up too). The wide
    /// background is the layer's where the two overlap, and goes on past it.
    #[test]
    fn a_scroll_by_sixteenths_keeps_the_part_of_a_pixel_past_the_screens() {
        let b = battle(["normal", "normal", "normal"]);
        let c = &b.content;
        let a = Bundle { field: field(&["normal"], 0, [RED, 0]), ..Bundle::default() };
        let graphics = Graphics::of(&a);
        // (Two tiles of 8x8, columns colored by their x: a picture that
        // shows where it is.)
        let tiles = Tiles { pixels: (0..2 * Tiles::TILE).map(|i| (1 + (i / 64) * 7 + i % 8) as u8).collect() };
        let entry = |tile| MapEntry { tile, hflip: false, vflip: false, palette: 0 };
        let palette: [u16; 16] = std::array::from_fn(|i| i as u16 * 0x421);
        let bg = Background {
            tiles,
            first_tile: 0x200,
            map: (0..32 * 32).map(|i| entry(0x200 + (i % 2) as u16)).collect(),
            map_width: 32,
            map_height: 32,
            palette: Some(palette),
            scroll: (-8, -4),
            ..Background::default()
        };
        let at = |frames: u32| Stage::new(&graphics, c, Some(&bg), StageClock { background: frames, field: 0 }, false);
        // Half a pixel left and a quarter up a frame.
        assert_eq!(at(0).background_sub(), (0, 0));
        assert_eq!((at(1).scroll, at(1).background_sub()), ((0xFFFF, 0xFFFF), (8, 12)));
        assert_eq!((at(2).scroll, at(2).background_sub()), ((0xFFFF, 0xFFFF), (0, 8)));
        assert_eq!((at(4).scroll, at(4).background_sub()), ((0xFFFE, 0xFFFF), (0, 0)));
        let stage = at(3);
        let mut layer = Layer::new(3, 1);
        stage.draw_background(&mut layer);
        let wide = stage.draw_background_wide((0, 0), (WIDTH + 1, HEIGHT + 1), 0x7C00, |c| c);
        for y in 0..HEIGHT {
            assert_eq!(&wide[y * (WIDTH + 1)..y * (WIDTH + 1) + WIDTH], &layer.pixels[y * WIDTH..(y + 1) * WIDTH], "row {y}");
        }
        // The column past the screen's edge goes on with the picture.
        assert_eq!(wide[WIDTH], wide[WIDTH - 16]);
        // A layer taller and wider than the screen: the screen's rows in its
        // middle, the picture going on above and below them, as the glide's
        // picture of the same place has it.
        let mut large = Layer::new(3, 1);
        large.set_size(crate::compose::Size::new(WIDTH + 8, HEIGHT + 41));
        stage.draw_background(&mut large);
        let (w, h) = (WIDTH + 8, HEIGHT + 41);
        for y in 0..HEIGHT {
            assert_eq!(&large.pixels[(y + 20) * w + 4..(y + 20) * w + 4 + WIDTH], &layer.pixels[y * WIDTH..(y + 1) * WIDTH], "row {y}");
        }
        let glide = stage.draw_background_wide((-4, -20), (w, h), 0x7C00, |c| c);
        assert_eq!(glide, large.pixels);
        assert_eq!(&large.pixels[..w], &large.pixels[16 * w..17 * w], "the picture goes on above the screen");
    }

    #[test]
    fn panel_palettes_switch_when_the_timer_runs_out() {
        let a = PaletteAnim { slot: 2, frames: vec![([0; 16], 3), ([1; 16], 2), ([2; 16], 4)], initial_timer: 2 };
        assert_eq!(panel_palette(&a, 0), None);
        assert_eq!(panel_palette(&a, 1), None);
        assert_eq!(panel_palette(&a, 2).unwrap()[0], 1);
        assert_eq!(panel_palette(&a, 3).unwrap()[0], 1);
        assert_eq!(panel_palette(&a, 4).unwrap()[0], 2);
        assert_eq!(panel_palette(&a, 7).unwrap()[0], 2);
        assert_eq!(panel_palette(&a, 8).unwrap()[0], 0);
    }

    #[test]
    fn void_broken_panels_draw_front_edges_only_under_solid_panels() {
        const EDGE: u16 = 0x7FE0;
        let mut b = battle(["normal", "normal", "normal"]);
        let mut c = (*b.content).clone();
        // EXE1-style field: no permanent `missing` role distinct from `broken`.
        let broken = c.rules().panels.roles.broken;
        c.rules_mut().panels.roles.missing = broken;
        b.content = std::sync::Arc::new(c);

        // Mark Row 3 panels with front_edge = true (matches EXE1 panels.luau).
        b.field.panels[2][1].highlight = 0;
        for x in 1..=6 {
            b.field.panels[3][x].front_edge = true;
        }
        // Col 1: Row 1 broken, Row 2 broken, Row 3 solid.
        b.field.panels[1][1].display_kind = broken;
        b.field.panels[2][1].display_kind = broken;
        // Col 2: Row 1 solid, Row 2 broken, Row 3 solid.
        b.field.panels[2][2].display_kind = broken;
        // Col 3: Row 1 solid, Row 2 solid, Row 3 broken.
        b.field.panels[3][3].display_kind = broken;

        let c = &b.content;
        let types: Vec<&str> = c.rules().panels.names.iter().map(String::as_str).collect();
        let mut f = field(&types, 0, [RED, EDGE]);
        // Broken block uses tile < first_tile (0x0000 < 0xA3), like EXE1 block[25] (`0x0200`).
        let empty = MapEntry { tile: 0, hflip: false, vflip: false, palette: 0 };
        let broken_idx = broken.0 as usize;
        for slot in &mut f.panels[6 * broken_idx..6 * (broken_idx + 1)] {
            *slot = [empty; 15];
        }
        let edge_entry = MapEntry { tile: 0xA3, hflip: false, vflip: false, palette: 2 };
        f.front_edges = [[edge_entry; 5]; 2];

        let a = Bundle { field: f, ..Bundle::default() };
        let graphics = Graphics::of(&a);
        let stage = Stage::new(&graphics, c, None, StageClock::default(), false);
        let mut layer = Layer::new(2, 2);
        let view = crate::objects::View { camera: (0, 0, 0), mirror: false, fade: Default::default() };
        stage.draw_field(&b, &mut layer, 0, &view, &mut Problems::default());

        let at = |x: usize, y: usize| layer.pixels[y * WIDTH + x];
        // Panel centers: col 1 -> x=20, col 2 -> x=60, col 3 -> x=100.
        // Rows: r1 y=72..96, r2 y=96..120 (r1 edge at y=96..104), r3 y=120..144 (r2 edge at y=120..128), r3 edge at y=144..152.
        assert_eq!(at(20, 84), crate::compose::CLEAR, "col 1 row 1 broken is pure void");
        assert_eq!(at(20, 100), crate::compose::CLEAR, "col 1 row 2 below broken row 1 has no floating ledge");
        assert_eq!(at(20, 148), EDGE, "col 1 solid row 3 draws bottom front edge");

        assert_eq!(at(60, 84), RED, "col 2 row 1 is solid");
        assert_eq!(at(60, 100), EDGE, "col 2 solid row 1 above broken row 2 draws its front ledge");
        assert_eq!(at(60, 112), crate::compose::CLEAR, "col 2 broken row 2 below ledge is pure void");

        assert_eq!(at(100, 108), RED, "col 3 row 2 is solid");
        assert_eq!(at(100, 124), EDGE, "col 3 solid row 2 above broken row 3 draws its front ledge");
        assert_eq!(at(100, 136), crate::compose::CLEAR, "col 3 broken row 3 below ledge is pure void");
        assert_eq!(at(100, 148), crate::compose::CLEAR, "col 3 broken row 3 suppresses bottom front edge");
    }

    #[test]
    fn gfx_anims_loop_or_hold() {
        let f = |d| GfxAnimFrame { delay: d, ..Default::default() };
        let mut a = GfxAnim { target: AnimTarget::Nothing, frames: vec![f(2), f(1), f(3)], repeat_from: Some(1) };
        let seq: Vec<usize> = (0..9).map(|n| anim_frame(&a, n).unwrap()).collect();
        assert_eq!(seq, vec![0, 0, 1, 2, 2, 2, 1, 2, 2]);
        a.repeat_from = None;
        assert_eq!(anim_frame(&a, 50), Some(2));
    }

    #[test]
    fn non_scrolling_periodic_backgrounds_wrap_seamlessly_in_extended_viewports() {
        let b = battle(["normal", "normal", "normal"]);
        let c = &b.content;
        let a = Bundle { field: field(&["normal"], 0, [RED, 0]), ..Bundle::default() };
        let graphics = Graphics::of(&a);
        // 10 distinct solid tiles (colors 1..=10) repeating every 10 rows inside a 32x32 map,
        // mirroring EXE4.5 Internet 2 (horizontal scroll only, 10-tile vertical motif).
        let tiles = Tiles {
            pixels: (0..10)
                .flat_map(|t| std::iter::repeat_n((t + 1) as u8, Tiles::TILE))
                .collect(),
        };
        let palette: [u16; 16] = std::array::from_fn(|i| i as u16 * 0x0421);
        let entry = |tile| MapEntry { tile, hflip: false, vflip: false, palette: 0 };
        let map: Vec<MapEntry> = (0..32)
            .flat_map(|y| std::iter::repeat_n(entry(0x200 + (y % 10) as u16), 32))
            .collect();
        let bg = Background {
            tiles,
            first_tile: 0x200,
            map,
            map_width: 32,
            map_height: 32,
            palette: Some(palette),
            scroll: (-8, 0),
            ..Background::default()
        };
        let stage = Stage::new(&graphics, c, Some(&bg), StageClock::default(), false);
        assert_eq!(stage.background_wrap, (32, 10));

        // Portrait layer spanning above y=0 and past y=256 (32 tiles): every row continues
        // the 10-tile vertical motif with no seam at y=0 or y=256.
        let mut portrait = Layer::new(3, 1);
        portrait.set_size(crate::compose::Size::new(WIDTH, 400));
        stage.draw_background(&mut portrait);
        let top = -portrait.origin().1;
        let wide = stage.draw_background_wide((0, top), (WIDTH, 400), 0, |p| p);
        assert_eq!(wide, portrait.pixels);
        for screen_y in 0..400 {
            let world_y = top + screen_y as i32;
            let expected_row = world_y.div_euclid(8).rem_euclid(10) as usize;
            assert_eq!(
                portrait.pixels[screen_y * WIDTH],
                palette[expected_row + 1],
                "world_y={world_y} should match motif row {expected_row}"
            );
        }

        // A vertically scrolling axis keeps the hardware 32-tile wrap.
        let scrolling = Background { scroll: (0, -4), ..bg.clone() };
        assert_eq!(background_wrap_tiles(&scrolling), (32, 32));

        // A scenic non-periodic map with uniform blank sky at top and bottom (rows 0..12 and 20..32)
        // must NOT be shrunk to period 20.
        let scenic_map: Vec<MapEntry> = (0..32)
            .flat_map(|y| {
                let tile = if (12..20).contains(&y) { 0x201 } else { 0x200 };
                std::iter::repeat_n(entry(tile), 32)
            })
            .collect();
        let scenic = Background { map: scenic_map, scroll: (0, 0), ..bg };
        assert_eq!(background_wrap_tiles(&scenic), (32, 32));
    }
}
