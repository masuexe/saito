//! The custom screen as the original draws it on the local player's
//! console (`sub_8026A28` and its states): the window on the HUD layer
//! (BG3) with the chip under the cursor, the dealt chips and the picked
//! ones; the cursor, the navi's emblem and the Regular chip's frame as
//! sprites; the enemy names on BG0; and what the screen does to the rest
//! of the picture (the HUD and the field move aside, Beast Out's fade).
//!
//! It draws from the engine's `Screen` and its presentation state
//! (`Screen::look`), the side's own layer (`saito_battle::custom::Layer`:
//! the cursor, the chip window, the window's counters and sprites, the dark
//! chips' shade, SELECT's hiding, the form list), the content (chip names,
//! codes, elements, damage) and the game's custom-screen graphics,
//! composing the tile numbers the original's window map names: the tiles
//! the battle loads at fixed places and the ones the screen copies in as it
//! runs. A side drawn with no layer shows none of what the layer holds.
//! docs/frontend.md §3.

use crate::audit::Problems;
use crate::compose::{Affine, Anchor, Fade, Layer, SpritePart};
use crate::fonts;
use crate::objects::SpriteList;
use crate::textlayer::{Align, Plane, Rect, TextItem, TextSink};
use crate::vfont::{Lettering, LetteringFont, Role};
use saito_assets::letters::{HelpLetters, VersionLetters};
use saito_assets::{Bundle, ButtonPictures, ButtonSets, CustomScreen, Hud, MapEntry, Palette, Picture, Tiles, VersionPictures};
use saito_battle::{Battle, Content};
use saito_battle::battle::{FadeMode, mode};
use saito_battle::content::{ButtonView, ChipFlags, ChipTraits, VariableDamageShows, WindowView};
use saito_battle::rules::Flight;
use saito_battle::custom::layer::{HiddenStage, ListStage, Target};
use saito_battle::custom::look::{ChipWindow, WindowLook};
use saito_battle::custom::screen::{OK_SLOT, SPECIAL_SLOT};
use saito_battle::custom::{ButtonCell, FolderChip, Layer as ScreenLayer, Phase, Screen, Side, SlotKind, SlotState};
use saito_content_api::{ChipHandle, FormHandle, NaviHandle};

/// Visual drop target indicator rendered over the custom screen during desktop drag-and-drop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropVisual {
    /// Horizontal insert bar between (or above/below) picked chips in the column.
    InsertLine { x: i32, y: i32, w: i32 },
    /// Highlight rectangle around a swap/replace row or special button target.
    Highlight(Rect),
    /// Red tint on the dragged icon when dropping outside the column will cancel/unpick it.
    Remove,
}

/// Translucent dragged chip overlay and drop-target indicator passed to `Renderer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DragOverlay {
    pub side: u8,
    pub chip: Option<ChipHandle>,
    pub x: i32,
    pub y: i32,
    pub target: Option<DropVisual>,
}

/// Resolved drag overlay carried by `Frame` and composited in `present()`
/// after `sharp_hud` / `TextRenderer::draw_over` so it floats on top of
/// the custom screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DragVisual {
    pub x: i32,
    pub y: i32,
    pub target: Option<DropVisual>,
    /// Resolved 16x16 chip icon in 0x00RRGGBB (`None` = transparent pixel).
    /// Outer `None` falls back to a translucent placeholder box when no icon asset exists.
    pub icon: Option<Box<[Option<u32>; 256]>>,
}

/// An independently-scaled custom screen panel for games whose native custom
/// window is taller than the 160-pixel GBA viewport (e.g. DS OSS's 15x22 =
/// 120x176 layout). `present()` composites it at `place.scale.min(place.height / height)`
/// directly onto the output buffer so the battle scene stays at exact GBA scale
/// while the custom screen renders crisp without cropping or misaligned seams.
#[derive(Clone, Debug, PartialEq)]
pub struct CustomPanel {
    pub width: usize,
    pub height: usize,
    /// Pre-faded BGR555 pixels (`width * height`), `None` = transparent.
    pub pixels: Vec<Option<u16>>,
    /// Per-pixel panel depth keys (`width * height`) for panel-local `text` items.
    pub depth: Vec<u32>,
    /// Sharp-HUD / vector text / HD art items laid out in panel coordinates (`0..width`, `0..height`).
    pub text: Vec<TextItem>,
    /// True when docked to the right edge (`Consoles::Both` mirrored seat).
    pub right_aligned: bool,
    /// Optional horizontal clip `[x0, x1]` in battle frame coordinates (`0..frame.width()`).
    pub clip_x: Option<[i32; 2]>,
    /// Depth key of this panel in the battle frame so frontmost layers (chatbox/dialogue)
    /// occlude the panel cleanly.
    pub depth_key: u32,
}

#[derive(Clone, Copy, Debug)]
enum PanelPixelKind {
    Hud,
    HudPastRanged,
    Sprite(Option<Fade>),
}

#[derive(Clone, Copy, Debug)]
struct PanelPixel {
    color: u16,
    kind: PanelPixelKind,
    depth: u32,
}

/// Unfaded custom screen panel built by [`draw`] before `Renderer::render`
/// computes final fades, jitter, and depth keys.
pub(crate) struct PendingCustomPanel {
    width: usize,
    height: usize,
    pixels: Vec<Option<PanelPixel>>,
    text: Vec<(Plane, TextItem)>,
    sprite_tags: Vec<(u32, u32, Option<Fade>)>,
    pub(crate) right_aligned: bool,
    pub(crate) clip_x: Option<[i32; 2]>,
    window_depth: u32,
}

impl PendingCustomPanel {
    pub(crate) fn finalize(
        self,
        fades: crate::compose::Fades,
        jitter: (i32, i32),
        depth_key: u32,
    ) -> CustomPanel {
        let (w, h) = (self.width, self.height);
        let (dx, dy) = jitter;
        let (hud_fade, past_fade) = if self.right_aligned {
            (fades.other_hud, fades.other_hud_past_ranged)
        } else {
            (fades.hud, fades.hud_past_ranged)
        };
        let mut pixels = vec![None; w * h];
        let mut depth = vec![u32::MAX; w * h];
        for y in 0..h as i32 {
            let sy = y - dy;
            if !(0..h as i32).contains(&sy) {
                continue;
            }
            for x in 0..w as i32 {
                let sx = x - dx;
                if !(0..w as i32).contains(&sx) {
                    continue;
                }
                if let Some(p) = self.pixels[sy as usize * w + sx as usize] {
                    let layer_fade = match p.kind {
                        PanelPixelKind::Hud => hud_fade,
                        PanelPixelKind::HudPastRanged => past_fade,
                        PanelPixelKind::Sprite(f) => f.unwrap_or(fades.sprites),
                    };
                    let color = crate::compose::apply_fade(crate::compose::apply_fade(p.color, layer_fade), fades.screen);
                    let dst = y as usize * w + x as usize;
                    pixels[dst] = Some(color);
                    depth[dst] = p.depth;
                }
            }
        }
        let full = Rect::new(0, 0, w as i32, h as i32);
        let text = self
            .text
            .into_iter()
            .filter_map(|(plane, mut item)| {
                let (item_depth, item_fade) = match plane {
                    Plane::Hud | Plane::OtherHud => (self.window_depth, if item.past_ranged { past_fade } else { hud_fade }),
                    Plane::Bg0 | Plane::OtherBg0 => (self.window_depth, hud_fade),
                    Plane::Sprite(tag) => {
                        let &(_, d, f) = self.sprite_tags.iter().find(|&&(t, _, _)| t == tag)?;
                        (d, f.unwrap_or(fades.sprites))
                    }
                };
                item.rect = item.rect.offset(dx, dy);
                item.clip = if item.clip == Rect::SCREEN { full } else { item.clip.offset(dx, dy).intersect(full) };
                item.depth = item_depth;
                item.fades = [item_fade, fades.screen];
                Some(item)
            })
            .collect();
        CustomPanel {
            width: w,
            height: h,
            pixels,
            depth,
            text,
            right_aligned: self.right_aligned,
            clip_x: self.clip_x,
            depth_key,
        }
    }
}

/// Scale factor applied to an independently-scaled custom panel of `panel_height`
/// pixels relative to a battle frame of `frame_height` pixels: `1.0` whenever
/// the frame is tall enough, else `frame_height / panel_height`.
pub fn panel_scale_ratio(panel_height: usize, frame_height: usize) -> f32 {
    if panel_height <= frame_height || panel_height == 0 {
        1.0
    } else {
        frame_height as f32 / panel_height as f32
    }
}

fn scale_rect(r: Rect, ratio: f32) -> Rect {
    if (ratio - 1.0).abs() < 1e-6 {
        return r;
    }
    let x0 = (r.x as f32 * ratio).round() as i32;
    let y0 = (r.y as f32 * ratio).round() as i32;
    let x1 = ((r.x + r.w) as f32 * ratio).round() as i32;
    let y1 = ((r.y + r.h) as f32 * ratio).round() as i32;
    Rect::new(x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
}

fn tint_remove_bgr555(c: u16) -> u16 {
    let r = ((c & 0x1F) + 14).min(31);
    let g = ((c >> 5) & 0x1F) >> 1;
    let b = ((c >> 10) & 0x1F) >> 1;
    r | (g << 5) | (b << 10)
}

fn blend_rgb(bg: u32, fg: u32, alpha: u8) -> u32 {
    if alpha == 255 {
        return fg & 0x00FF_FFFF;
    }
    if alpha == 0 {
        return bg;
    }
    let a = alpha as u32;
    let inv = 255 - a;
    let mix = |shift: u32| {
        let c = (fg >> shift) & 0xFF;
        let b = (bg >> shift) & 0xFF;
        ((c * a + b * inv + 127) / 255) << shift
    };
    mix(16) | mix(8) | mix(0)
}

/// Resolves the active desktop drag overlay (`DragOverlay`) into output-ready
/// 0RGB data for `present()` to composite above `sharp_hud`.
pub fn prepare_drag_overlay(overlay: DragOverlay, b: &Battle, graphics: &crate::graphics::Graphics<'_>) -> DragVisual {
    let remove = overlay.target == Some(DropVisual::Remove);
    let icon = overlay
        .chip
        .and_then(|id| crate::lookups::chip_icon(graphics, &b.content, id, &mut Problems::default()))
        .map(|(tiles, palette)| {
            let mut pxs = Box::new([None; 256]);
            for py in 0..16 {
                for px in 0..16 {
                    let tile = 2 * (py / 8) + (px / 8);
                    let idx = tiles.pixels.get(tile * 64 + (py % 8) * 8 + (px % 8)).copied().unwrap_or(0);
                    if idx != 0 {
                        let fg = palette[idx as usize & 15];
                        let fg = if remove { tint_remove_bgr555(fg) } else { fg };
                        pxs[py * 16 + px] = Some(crate::compose::to_rgb(fg));
                    }
                }
            }
            pxs
        });
    DragVisual { x: overlay.x, y: overlay.y, target: overlay.target, icon }
}

/// Composites a prepared `DragVisual` onto `out` (`0RGB`, `out_w` pixels/row)
/// in frame coordinates mapped via `place`, above `sharp_hud` and text items.
pub fn draw_drag_visual(drag: &DragVisual, place: &crate::present::Placement, out: &mut [u32], out_w: usize) {
    if out_w == 0 || place.width <= 0 || place.height <= 0 || place.columns <= 0 || place.rows <= 0 {
        return;
    }
    let out_h = (out.len() / out_w) as i32;
    let clip_x0 = place.x.max(0);
    let clip_x1 = (place.x + place.width).min(out_w as i32);
    let clip_y0 = place.y.max(0);
    let clip_y1 = (place.y + place.height).min(out_h);
    if clip_x0 >= clip_x1 || clip_y0 >= clip_y1 {
        return;
    }

    let map_x = |fx: i32| place.x + (fx as i64 * place.width as i64).div_euclid(place.columns as i64) as i32;
    let map_y = |fy: i32| place.y + (fy as i64 * place.height as i64).div_euclid(place.rows as i64) as i32;

    let mut fill_frame_rect = |fx: i32, fy: i32, fw: i32, fh: i32, fg: u32, alpha: u8| {
        if fw <= 0 || fh <= 0 {
            return;
        }
        let x0 = map_x(fx).clamp(clip_x0, clip_x1);
        let x1 = map_x(fx + fw).clamp(clip_x0, clip_x1);
        let y0 = map_y(fy).clamp(clip_y0, clip_y1);
        let y1 = map_y(fy + fh).clamp(clip_y0, clip_y1);
        for y in y0..y1 {
            let row = y as usize * out_w;
            for x in x0..x1 {
                let idx = row + x as usize;
                out[idx] = blend_rgb(out[idx], fg, alpha);
            }
        }
    };

    const GOLD: u32 = 0x00FF_D000;
    const SHADOW: u32 = 0x0000_0000;
    match drag.target {
        Some(DropVisual::InsertLine { x, y, w: lw }) => {
            fill_frame_rect(x, y - 1, lw, 1, SHADOW, 160);
            fill_frame_rect(x, y, lw, 2, GOLD, 255);
            fill_frame_rect(x, y - 2, 1, 6, GOLD, 255);
            fill_frame_rect(x + lw - 1, y - 2, 1, 6, GOLD, 255);
        }
        Some(DropVisual::Highlight(r)) => {
            fill_frame_rect(r.x + 1, r.y + 1, r.w - 2, r.h - 2, 0x00FF_FFFF, 48);
            fill_frame_rect(r.x, r.y, r.w, 1, GOLD, 255);
            fill_frame_rect(r.x, r.y + r.h - 1, r.w, 1, GOLD, 255);
            fill_frame_rect(r.x, r.y, 1, r.h, GOLD, 255);
            fill_frame_rect(r.x + r.w - 1, r.y, 1, r.h, GOLD, 255);
        }
        Some(DropVisual::Remove) | None => {}
    }

    let remove = drag.target == Some(DropVisual::Remove);
    let gx0 = drag.x - 8;
    let gy0 = drag.y - 8;
    match &drag.icon {
        Some(icon) => {
            for py in 0..16 {
                for px in 0..16 {
                    if let Some(rgb) = icon[py * 16 + px] {
                        fill_frame_rect(gx0 + px as i32, gy0 + py as i32, 1, 1, rgb, 192);
                    }
                }
            }
        }
        None => {
            let fill = if remove { 0x00FF_2020 } else { 0x00FF_FFFF };
            let border = if remove { 0x00C0_0000 } else { GOLD };
            fill_frame_rect(gx0 + 2, gy0 + 2, 12, 12, fill, 96);
            fill_frame_rect(gx0 + 1, gy0 + 1, 14, 1, border, 224);
            fill_frame_rect(gx0 + 1, gy0 + 14, 14, 1, border, 224);
            fill_frame_rect(gx0 + 1, gy0 + 2, 1, 12, border, 224);
            fill_frame_rect(gx0 + 14, gy0 + 2, 1, 12, border, 224);
        }
    }
}

/// The window: 15 columns of 20 rows at the HUD layer's top left.
const COLUMNS: usize = 15;
const ROWS: usize = 20;
/// Where the screen's tiles go in the HUD layer's character block: the
/// window frame from tile 1, the rest where the game loads them
/// (`CustomScreen::layout`: EXE6's `CustomLayout::EXE6`, the chip window's
/// name from 0x9B, EXE5's from 0x59).
const WINDOW_TILE: u16 = CustomScreen::WINDOW_TILE;
/// The forms' names in the form list's window (9x2 each, EXE6's Cross
/// window's, `byte_8029DF8`, from the layout's `form_names`).
pub(crate) const FORM_NAME_TILES: usize = CustomScreen::FORM_NAME_TILES;
/// The form list window's maps: three opening steps, then the window with
/// one to five forms (EXE6's Cross window's).
const FORM_LIST_OPENING_MAPS: usize = CustomScreen::FORM_LIST_OPENING_MAPS;
/// The Program Advance animation's names (`sub_802B80C`): 9 cells of the
/// 8x16 font from the chip window's picture's first tile (EXE6's 0xAB), 18
/// tiles a name; a pick's code in its last cell; a name every 3 rows from
/// row 5, a column right of the layer's scroll; the recipe's in palette 10,
/// the others' in 13.
const ADVANCE_NAME_CELLS: usize = 9;
const ADVANCE_FIRST_ROW: i32 = 5;
/// Tile capacity of the custom-screen HUD character block: 1024 tiles (the
/// GBA's full 10-bit BG tile index space `0..0x3FF`) so games whose chip art
/// sits near the end of charblock 0 (EXE3: `layout.art = 0x1C8`, 56 tiles to
/// `0x1FF`) can still place up to 6 Program Advance chip names (`0x1C8 + 18 * 6
/// = 0x234`) without wrapping onto window frame tiles (S-181) or panicking on
/// the 5th pick (S-183).
const LAYER_TILES: usize = 0x400;
/// The window's background colors: what the original copies over cells
/// the chip window leaves empty (`byte_802A6C0`, `byte_802A680`: solid 8
/// and 7; a hidden slot's, the layout's `slot_blank`).
const BLANK_8: u8 = 8;
const BLANK_7: u8 = 7;
/// The chip window's name: 8 cells, its pixels shifted to the window's
/// colors from 8 (`sub_80284E2`).
const NAME_CELLS: usize = 8;
const NAME_SHIFT: u8 = 8;
/// A code no chip has: the invalid chip's (blank in the slots).
pub(crate) const NO_CODE: u8 = 0x1B;
/// The slot code glyph an empty slot shows.
const EMPTY_SLOT_CODE: u8 = 0x1B;
/// The damage digits' '?' (`0xAAA` for Muramasa).
const DIGIT_UNKNOWN: usize = 10;
/// The enemy names' cells (`sub_801E574`: 9 a name, 4 names at most).
const ENEMY_NAME_CELLS: usize = 9;
/// The window's offset off the screen.
pub const SLIDE: u32 = 0x78;
/// The field and the sprites move down 1.5 pixels a tick of the slide
/// (`sub_8026B04`: the camera's Y, 16.16).
const CAMERA_STEP: i32 = 0x18000;
const SLIDE_TICKS: i32 = 10;
/// The sprite layer and bucket the screen's sprites go into (the raw OAM
/// list `sub_8009FF8` fills: layer 1, bucket 0).
const SPRITE_LAYER: usize = 1;

/// The local player's custom screen while the battle is on the custom
/// screen.
/// Whether this custom mode's screens are open: on the mode's first tick
/// they open (`sub_8026840`); until then a side's screen is the last one.
pub(crate) fn screens_open(b: &Battle) -> bool {
    b.round.mode == mode::CUSTOM && b.round.init != 0
}

pub fn local(b: &Battle) -> Option<(&Side, &Screen)> {
    screen_of(b, b.setup.local_side)
}

/// How long each side's custom screen stays up yet, by side, as a rank (a
/// screen of both draws the one that stays longer as the screen, the
/// other's window leaving over it): none up or its result sent, 0; its
/// window out, playing the Program Advance, 1; sliding out, 2 and the
/// slide's ticks left; else (opening, choosing, hidden) past all of those.
pub fn screens_left(b: &Battle) -> [u8; 2] {
    [0u8, 1].map(|side| match screen_of(b, side).map(|(_, s)| s.phase) {
        None | Some(Phase::Sending { .. }) => 0,
        Some(Phase::ProgramAdvance { .. }) => 1,
        Some(Phase::Closing { tick }) => 2 + (SLIDE_TICKS - tick as i32).max(0) as u8,
        Some(_) => u8::MAX,
    })
}

/// Side `side`'s custom screen while the battle is on the custom screen.
pub fn screen_of(b: &Battle, side: u8) -> Option<(&Side, &Screen)> {
    if !screens_open(b) {
        return None;
    }
    let side = &b.custom.sides[side as usize & 1];
    Some((side, side.screen.as_ref()?))
}

/// Each side's layer (`saito_battle::custom::Layer`), by side: what each
/// player's own screen shows besides the battle's (none: a side drawn
/// without it).
pub type Layers<'a> = [Option<&'a ScreenLayer>; 2];

/// The window's counters and sprites as `layer` drew them (none: as a
/// screen starts them, nothing drawn).
fn window_look(layer: Option<&ScreenLayer>) -> WindowLook {
    layer.map_or_else(WindowLook::new, |l| l.look)
}

/// The console's first fade record as the screen shows it: the screen's
/// fade, or its hover's where that started last (`Layer::fade`).
fn first_record(s: &Screen, layer: Option<&ScreenLayer>) -> saito_battle::battle::Fade {
    layer.map_or(s.fade, |l| l.fade(s))
}

/// Where the window is: the HUD layer's horizontal scroll (BG3HOFS) and
/// the columns of the window map on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub scroll: u32,
    /// Window columns on the layer: from..15.
    pub from: usize,
    pub to: usize,
    /// Slide ticks the window has made in (0-10): the camera follows.
    pub slid: i32,
}

impl Placement {
    const IN: Placement = Placement { scroll: 0, from: 0, to: COLUMNS, slid: SLIDE_TICKS };
    const OUT: Placement = Placement { scroll: SLIDE, from: 0, to: 0, slid: 0 };
}

/// Columns the slide in has copied after `k` ticks (`sub_8026B04`: one or
/// two a tick, by bit 2 of the offset, from the right).
fn copied_in(k: u32) -> usize {
    (1..=k).map(|i| ((SLIDE - 12 * i) & 4) as usize / 4 + 1).sum::<usize>().min(COLUMNS)
}

/// Columns the slide out has cleared after `k` ticks (`sub_8026BF4`, from
/// the left).
fn cleared_out(k: u32) -> usize {
    (1..=k).map(|i| ((12 * i) & 4) as usize / 4 ^ 1).map(|n| n + 1).sum::<usize>().min(COLUMNS)
}

/// The window's placement for a screen in this phase, and as its layer
/// hides it (SELECT).
pub fn placement(s: &Screen, layer: Option<&ScreenLayer>) -> Placement {
    placement_with_peek(s, layer, 0)
}

/// Like [`placement`], plus an optional local pointer peek scroll (`0..=SLIDE`)
/// that smoothly slides the custom screen off to the left while dragged.
pub fn placement_with_peek(s: &Screen, layer: Option<&ScreenLayer>, peek: u32) -> Placement {
    // SELECT: the tick after it takes the window off the layer and
    // scrolls the layer out; a key brings it back.
    if layer.and_then(|l| l.hidden()) == Some(HiddenStage::Waiting) {
        return Placement { slid: SLIDE_TICKS, ..Placement::OUT };
    }
    if peek > 0 && s.phase == Phase::Choosing && layer.and_then(|l| l.hidden()).is_none() {
        let scroll = peek.min(SLIDE);
        if scroll >= SLIDE {
            return Placement { slid: SLIDE_TICKS, ..Placement::OUT };
        }
        return Placement { scroll, from: (scroll / 8) as usize, to: COLUMNS, slid: SLIDE_TICKS };
    }
    match s.phase {
        Phase::Opening { tick: 0 } => Placement { scroll: 0, from: COLUMNS, to: COLUMNS, slid: 0 },
        Phase::Opening { tick } => {
            let k = tick as u32;
            Placement { scroll: SLIDE - 12 * k, from: COLUMNS - copied_in(k), to: COLUMNS, slid: tick as i32 }
        }
        Phase::Closing { tick } => {
            let k = tick as u32;
            Placement { scroll: 12 * k, from: cleared_out(k), to: COLUMNS, slid: SLIDE_TICKS - tick as i32 }
        }
        Phase::ProgramAdvance { .. } | Phase::Sending { .. } => Placement::OUT,
        _ => Placement::IN,
    }
}

/// How far the HUD's HP box and mugshot move right while the custom
/// screen is up (the HUD's `+0x12` and the HP box at column 15 under the
/// layer's scroll): 120 less the scroll, from the slide's first tick until
/// the result is sent. On `side`'s console (`layer`, its layer).
pub fn hud_shift(b: &Battle, layer: Option<&ScreenLayer>, side: u8) -> i32 {
    hud_shift_with_peek(b, layer, side, 0)
}

/// Like [`hud_shift`], accounting for a local pointer peek scroll (`peek`).
pub fn hud_shift_with_peek(b: &Battle, layer: Option<&ScreenLayer>, side: u8, peek: u32) -> i32 {
    let Some((_, s)) = screen_of(b, side) else { return 0 };
    match s.phase {
        Phase::Opening { tick: 0 } | Phase::ProgramAdvance { .. } | Phase::Sending { .. } => 0,
        _ => SLIDE as i32 - placement_with_peek(s, layer, peek).scroll as i32,
    }
}

/// Like [`hud_shift_with_peek`], scaled proportionally when an independently-scaled
/// custom screen (`assets.rows() > 20`) shrinks to fit `frame_height`.
pub fn hud_shift_for(b: &Battle, layer: Option<&ScreenLayer>, side: u8, peek: u32, assets: &CustomScreen, frame_height: usize) -> i32 {
    let shift = hud_shift_with_peek(b, layer, side, peek);
    let rows = assets.rows();
    if rows <= ROWS || shift <= 0 {
        return shift;
    }
    let ratio = panel_scale_ratio(8 * rows, frame_height);
    (shift as f32 * ratio).ceil() as i32
}

/// The form whose face the emotion window shows while `side`'s screen is
/// up (the Beast Out or Cross chosen there).
pub fn face(b: &Battle, side: usize) -> Option<saito_content_api::FormHandle> {
    if !screens_open(b) {
        return None;
    }
    b.custom.sides[side & 1].screen.as_ref()?.look.face
}

/// The HUD layer's shake: in the screen's sub-screens that let it
/// (`sub_80269E2`: Beast Out, the Cross window and a Cross's description
/// from it, the scrap, the re-deal), the camera's jitter moves the HUD layer
/// too (`sub_8030158`), in whole pixels. On `side`'s console (`layer`, its
/// layer: the form list's).
pub fn hud_jitter(b: &Battle, layer: Option<&ScreenLayer>, side: u8) -> (i32, i32) {
    let Some((_, s)) = screen_of(b, side) else { return (0, 0) };
    let shakes = matches!(s.phase, Phase::Window { .. } | Phase::Scrapping { .. } | Phase::Redealing { .. })
        || layer.is_some_and(|l| l.list_stage().is_some() && s.phase == Phase::Choosing);
    if !shakes {
        return (0, 0);
    }
    let (x, y) = b.consoles[side as usize & 1].camera.jitter;
    (x >> 16, y >> 16)
}

/// The custom gauge stays off a console's HUD (`side`'s) from the screen's
/// opening until its own result is sent (HUD task 4: `sub_8026840` stops
/// it, `sub_8027D78` starts it), even once the other player's result has
/// restarted the battle's gauge.
pub fn gauge_held(b: &Battle, side: u8) -> bool {
    screen_of(b, side).is_some_and(|(_, s)| !matches!(s.phase, Phase::Sending { started: true }))
}

/// The camera's offset (16.16, added to its Y) while the window is in, on
/// `side`'s console (`layer`, its layer).
pub fn camera_y(b: &Battle, layer: Option<&ScreenLayer>, side: u8) -> i32 {
    screen_of(b, side).map_or(0, |(_, s)| -CAMERA_STEP * placement(s, layer).slid)
}

/// The screen fade the local screen runs on the stage and the battle's
/// objects (`off_8006040`): Beast Out's darkens background palettes 0-13
/// (the stage and the HUD layer) and sprite palettes 0-10 half way (modes
/// 0x64 and 0x60); the Program Advance's and a dark chip's background
/// palettes 0-8 and sprite palettes 0-9 (0x14 and 0x10, 0x54 and 0x50); a
/// Cross's choice whitens every palette (4, and 0 back). On `side`'s
/// console (`layer`, its layer: the dark chip's hover runs the same record).
pub fn fade(b: &Battle, layer: Option<&ScreenLayer>, side: u8) -> Option<Fade> {
    let (_, s) = screen_of(b, side)?;
    let f = first_record(s, layer);
    let (shown, white) = match f.mode {
        FadeMode::HalfOut | FadeMode::ProgramAdvance | FadeMode::Shade => (true, false),
        // Back toward clear: once it gets there the original takes the
        // palettes' transform off.
        FadeMode::HalfOutBack | FadeMode::ProgramAdvanceBack | FadeMode::ShadeBack => (f.active, false),
        FadeMode::EndToWhite => (true, true),
        FadeMode::IntroFromWhite => (f.active, true),
        _ => (false, false),
    };
    let n = (f.level >> 4).min(16) as u8;
    (shown && n > 0).then_some(if white { Fade::White(n) } else { Fade::Black(n) })
}

/// The battle's objects' share of the screen's fade (a white fade is every
/// sprite's: `sprite_fade`).
pub fn object_fade(b: &Battle, layer: Option<&ScreenLayer>, side: u8) -> Option<Fade> {
    fade(b, layer, side).filter(|f| !matches!(f, Fade::White(_)))
}

/// The screen's fade of every sprite palette: a Cross's choice's white.
pub fn sprite_fade(b: &Battle, layer: Option<&ScreenLayer>, side: u8) -> Option<Fade> {
    fade(b, layer, side).filter(|f| matches!(f, Fade::White(_)))
}

/// The second fade record's, which only a dark chip's hover runs (modes
/// 0x5C and 0x58, the layer's): background palettes 9-13 (the window) and
/// sprite palettes 10-13 (the screen's sprites). On `side`'s console
/// (`layer`, its layer).
pub fn window_fade(b: &Battle, layer: Option<&ScreenLayer>, side: u8) -> Option<Fade> {
    screen_of(b, side)?;
    let f = layer?.hover.window_fade;
    let shown = match f.mode {
        FadeMode::ShadeWindow => true,
        FadeMode::ShadeWindowBack => f.active,
        _ => false,
    };
    let n = (f.level >> 4).min(16) as u8;
    (shown && n > 0).then_some(Fade::Black(n))
}

/// The HUD layer's fade: Beast Out's and a Cross's (its palettes are among
/// the first record's), else the second record's. On `side`'s console
/// (`layer`, its layer).
pub fn hud_fade(b: &Battle, layer: Option<&ScreenLayer>, side: u8) -> Option<Fade> {
    let (_, s) = screen_of(b, side)?;
    match first_record(s, layer).mode {
        FadeMode::HalfOut | FadeMode::HalfOutBack | FadeMode::EndToWhite | FadeMode::IntroFromWhite => fade(b, layer, side),
        _ => window_fade(b, layer, side),
    }
}

/// The custom screen's tiles of the HUD layer, by tile number.
struct LayerTiles {
    pixels: Vec<u8>,
}

impl LayerTiles {
    fn new() -> LayerTiles {
        LayerTiles { pixels: vec![0; LAYER_TILES * Tiles::TILE] }
    }

    /// Copy `tiles` to tile number `at` on.
    fn put(&mut self, at: u16, tiles: &Tiles) {
        let from = at as usize * Tiles::TILE;
        if from >= self.pixels.len() {
            return;
        }
        let n = tiles.pixels.len().min(self.pixels.len() - from);
        self.pixels[from..from + n].copy_from_slice(&tiles.pixels[..n]);
    }

    /// Copy tiles `first..first + n` of `tiles` to tile number `at` on.
    fn put_part(&mut self, at: u16, tiles: &Tiles, first: usize, n: usize) {
        let src = &tiles.pixels[(first * Tiles::TILE).min(tiles.pixels.len())..((first + n) * Tiles::TILE).min(tiles.pixels.len())];
        self.put(at, &Tiles { pixels: src.to_vec() });
    }

    /// Fill `n` tiles from `at` with one color index.
    fn fill(&mut self, at: u16, n: usize, index: u8) {
        let from = at as usize * Tiles::TILE;
        if from >= self.pixels.len() {
            return;
        }
        let to = (from + n * Tiles::TILE).min(self.pixels.len());
        self.pixels[from..to].fill(index);
    }

    fn tile(&self, t: u16) -> &[u8] {
        let from = (t as usize % LAYER_TILES) * Tiles::TILE;
        &self.pixels[from..from + Tiles::TILE]
    }
}

/// What the screen draws this frame, worked out once.
struct View<'a> {
    b: &'a Battle,
    side: u8,
    screen: &'a Screen,
    /// The side's layer: the cursor, the chip window, the window's
    /// counters and sprites, the hover, what it has up over the chips.
    layer: Option<&'a ScreenLayer>,
    assets: &'a CustomScreen,
    /// The version pictures the side's buttons draw (`button_pictures`): the
    /// player's version's, unless its navi is in a form of another version
    /// (EXE6's Beast Out button: the other game's Cross's Beast). A button's
    /// look is this version's own, if it has one.
    buttons: &'a VersionPictures,
    /// The letters of that version's lettered pictures (`button_letters`).
    button_letters: &'a VersionLetters,
    /// The navi's emblem's palette (`lookups::emblem`; zeros: it has no
    /// emblem), which is sprite palette 11: the cursor's and the Regular
    /// chip's frame's too (`sub_802812C`).
    emblem_palette: Palette,
    hud: &'a Hud,
    /// The game's graphics: a chip's icon and picture are its game's.
    graphics: crate::graphics::Graphics<'a>,
}

/// A button of the rules as the frontend draws it (docs/design/rules-in-luau.md
/// §4.8): the game's look of the name its content registers it under
/// (`ButtonPictures`: its tiles by set, which set a state shows, the cursor
/// over it, its picture in the chip window), and its tiles a set, its
/// cells' (the content's `cells`).
#[derive(Clone, Copy)]
struct ButtonLook<'a> {
    pack: &'a ButtonPictures,
    count: usize,
}

impl<'a> ButtonLook<'a> {
    /// The tile set a button shows for this slot state and selection.
    fn set(&self, state: usize, has_picks: bool) -> usize {
        match self.pack.sets {
            ButtonSets::Each => state,
            ButtonSets::Other => (state != 0) as usize,
            ButtonSets::Unavailable => (state == 1) as usize,
            ButtonSets::WithPicks => has_picks as usize,
        }
    }

    /// Its picture in the chip window, in the `palette`th of its palettes
    /// (0: its own).
    fn details(&self, palette: usize) -> Picture {
        let own = self.pack.picture.palette;
        let palette = if palette == 0 { own } else { self.pack.palettes.get(palette).copied().unwrap_or(own) };
        Picture { palette, ..self.pack.picture.clone() }
    }

    fn cursor(&self) -> (i32, i32, CursorShape) {
        cursor_at(&self.pack.cursor)
    }
}

impl<'a> View<'a> {
    /// The look of button `button`: the game's of its name (the Beast's
    /// version's own first: `VersionPictures::buttons`). A name the game's graphics
    /// has no look for is drawn as nothing (`lookups::button` says so); a
    /// button that shows a chip (`Slot::face`: EXE5's capsules) is drawn as
    /// that chip's slot whatever its name.
    fn button_look(&self, button: saito_battle::content::ButtonHandle) -> Option<ButtonLook<'a>> {
        let d = self.b.content.defs.button(button);
        let pack = crate::lookups::button_of(self.assets, self.buttons, &d.name)?;
        Some(ButtonLook { pack, count: pack.width as usize * pack.height as usize * d.cells.max(1) as usize })
    }

    /// The HD gallery picture for the versioned button chip (EXE6's Beast Out button & chip),
    /// matching whichever Beast version `button_pictures` draws for this side.
    fn button_chip_hd_art(&self) -> Option<std::sync::Arc<crate::pictures::Image>> {
        let chip = self.b.roles().try_chip(saito_battle::content::ChipRole::ButtonChip)?;
        let local = saito_content_api::keys::local(&self.b.content.defs.chip(chip).key);
        let version = button_version(self.b, self.side).unwrap_or(&self.assets.versioned.base_version);
        self.graphics.hd_chip_art(&format!("{local}-{version}"))
    }

    /// What the special slot shows with no button in it: the hidden set of
    /// a button its content registers there, if the game's look has one
    /// (EXE6's Beast Out button's fourth; EXE5's soul button has none: the
    /// window's fill, as its handler for no special button copies nothing
    /// in, 0x080240D8).
    fn hidden_special(&self) -> Option<(&'a ButtonPictures, usize, String)> {
        self.b.content.defs.buttons.iter().filter(|d| d.slot == SPECIAL_SLOT).find_map(|d| {
            let pack = crate::lookups::button_of(self.assets, self.buttons, &d.name)?;
            Some((pack, pack.hidden? as usize, d.name.clone()))
        })
    }
}

/// Whether slot `slot` of the screen is a button that offers a form
/// (`ButtonView::FormOffer`: EXE5's soul button).
fn offers_form(b: &Battle, screen: &Screen, slot: u8) -> bool {
    matches!(screen.slots[slot as usize].kind, SlotKind::Button { button, .. } if b.content.defs.button(button).view == Some(ButtonView::FormOffer))
}

/// What the window up on `screen` shows (its `view`), if one is up and has
/// a view.
fn window_view(b: &Battle, screen: &Screen) -> Option<WindowView> {
    let Phase::Window { window, .. } = screen.phase else { return None };
    b.content.defs.window(window).view
}

/// The game's look of the content's button with view `view` (by the
/// button's name, the key of its look).
fn view_look<'a>(v: &View<'a>, view: ButtonView) -> Option<&'a ButtonPictures> {
    let d = v.b.content.defs.buttons.iter().find(|d| d.view == Some(view))?;
    crate::lookups::button_of(v.assets, v.buttons, &d.name)
}

/// The icon of the form the button that offers a form (the view
/// `form_offer`) offers or gave, if the special slot is that button: the
/// game's `icons` of the button and the icon's first tile in them, the
/// offer's place (`offer_icon`). (EXE5's soul button: the soul's icon,
/// Chaos Unison's the 13th, 0x0802341C.)
fn offered_icon<'a>(v: &View<'a>) -> Option<(&'a Tiles, usize)> {
    if !offers_form(v.b, v.screen, SPECIAL_SLOT) {
        return None;
    }
    let b = view_look(v, ButtonView::FormOffer)?;
    let n = offer_icon(v.b, screen_navi(v.b, v.side, v.screen), v.b.offer(v.side)?);
    (b.icons.len() >= 4 * (n + 1)).then_some((&b.icons, 4 * n))
}

/// The navi side `side`'s screen is for (its +0x10): the party member a
/// switch on it took (EXE5 DS's state 0x40), else the side's navi.
pub(crate) fn screen_navi(b: &Battle, side: u8, screen: &Screen) -> NaviHandle {
    let i = side as usize & 1;
    screen.member.and_then(|m| b.party[i].member(m)).map_or(b.stats[i].navi, |s| s.navi)
}

/// An offer's icon among its button's: the offered form's place in
/// `navi`'s form list that holds it, from 1 (the list is in the icons'
/// order: EXE5's and EXE4's souls, the original's soul numbers), and the
/// form's alternate (`offer_chaos`) the one after the list's; 0, the empty
/// icon, for no form or one none of the navi's lists holds.
fn offer_icon(b: &Battle, navi: NaviHandle, offer: saito_battle::rules::Offer) -> usize {
    match form_place(b, navi, offer.form) {
        Some((_, len)) if offer.alternate => len + 1,
        Some((place, _)) => place + 1,
        None => 0,
    }
}

/// Where `form` is among `navi`'s forms: its place in the first of the
/// navi's form lists that holds it (from 0), and the list's length.
fn form_place(b: &Battle, navi: NaviHandle, form: Option<FormHandle>) -> Option<(usize, usize)> {
    let (place, list) = b.content.navi(navi).forms.as_ref()?.holding(form?)?;
    Some((place, list.len()))
}

/// The flight of the offered form's icon (EXE5's soul choice, its state 9,
/// 0x080232D0: the window whose view is `offer_flight`, at its step and
/// count, `at`): the icon as a 16x16 sprite (sprite palette 13) over the
/// picked column's cell after the picks (0x0802330C: y = 24 + 16 picks,
/// x 0x60), drawn from the tick after it is loaded (0x08023360) through the
/// white flashes, rising 2 pixels a tick for 8 ticks onto the first cell
/// (0x0802337A), whitened by its flash (fades 0x34 and 0x30, the sprite
/// palette's), until the form takes the first cell (0x080233E0). A screen
/// whose windows are states of the choosing draws a state's sprites after
/// its step, the icon from the tick it is loaded on (EXE4's soul choice,
/// 0x08020DE2: steps 4 to 0x14).
fn offered_flight<'a>(v: &View<'a>, at: Flight, problems: &mut Problems) -> Option<SpritePart<'a>> {
    let (tiles, first) = offered_icon(v)?;
    let form = v.b.offer(v.side)?.form;
    flight(v, tiles, first, at, form, problems)
}

/// Why a console draws an offered form's flying icon otherwise than the
/// frontend: the game draws every form's in its own version's outline, the
/// frontend each form's in the form's version's (EXE5's souls).
pub const OTHER_VERSIONS_ICON: &str = "an offered form's icon in its own version's outline (the console's ROM draws every one in the console's)";

/// The row of the offer button's icon palettes that is `form`'s own
/// version's, of the game's base version's (0) and then each other
/// version's (`icon_palettes`, by name): the form's own `version` (EXE5's
/// souls: Team ProtoMan's or Team Colonel's). No form, one of no version,
/// or one of the base version: the base version's.
fn icon_palette_row(b: &Battle, form: Option<FormHandle>, palettes: &[(String, [u16; 16])]) -> usize {
    let version = form.and_then(|f| b.content.form(f).version.as_deref());
    version.and_then(|v| palettes.iter().position(|(name, _)| name == v)).map_or(0, |i| i + 1)
}

/// EXE5's capsule's mix (its state 0x3C, 0x0802373A: the window whose view
/// is `chip_flight`): the capsule's icon, its chip's (0x08023770: the chip
/// records' icons are the table it loads from, 0x0874A738), flies to the
/// last pick's cell as the soul's icon does to the first (the soul's
/// choice's steps and sprite, 0x080254D8). The chip is the one the flight's
/// button shows: which of the screen's buttons that show a chip, in the
/// slots' order.
fn capsule_flight<'a>(v: &View<'a>, graphics: &crate::graphics::Graphics<'a>, problems: &mut Problems) -> Option<SpritePart<'a>> {
    if window_view(v.b, v.screen) != Some(WindowView::ChipFlight) {
        return None;
    }
    let (button, at) = v.b.chip_flight(v.side)?;
    let mut shown = v.screen.slots.iter().filter_map(|s| match s.kind {
        SlotKind::Button { cell: ButtonCell::Right, .. } => None,
        SlotKind::Button { .. } => s.face,
        _ => None,
    });
    let chip = shown.nth((button as usize).checked_sub(1)?)?;
    let (tiles, _) = crate::lookups::chip_icon(graphics, &v.b.content, chip, problems)?;
    // (In the palette of the form the side is in: the capsules' soul's.)
    let form = Some(v.b.stats[v.side as usize & 1].form);
    flight(v, tiles, 0, at, form, problems)
}

/// The sprite of an icon's flight (EXE5's soul's choice and capsule's mix,
/// 0x080254D8): the icon `first` of `tiles`, at the sequence's step and
/// count (`at`), in the icons' palette of the button that offers a form:
/// `form`'s own version's (`icon_palette_row`), where the game draws its
/// console's version's, so on a console of another version (a recording's)
/// it is a known difference.
fn flight<'a>(v: &View<'a>, tiles: &'a Tiles, first: usize, at: Flight, form: Option<FormHandle>, problems: &mut Problems) -> Option<SpritePart<'a>> {
    let screen = v.screen;
    let after_step = v.b.content.rules().custom_screen.states_in_choosing;
    let rise = match at.step {
        4 if at.count > 0 || after_step => 0,
        8 => 2 * at.count as i32,
        12 | 16 | 20 => 16,
        _ => return None,
    };
    let b = view_look(v, ButtonView::FormOffer)?;
    // (The form's version's: Team Colonel's souls' outline is another color.)
    let row = icon_palette_row(v.b, form, &b.icon_palettes);
    let colors = row.checked_sub(1).and_then(|i| b.icon_palettes.get(i)).map_or(b.icon_palette, |(_, p)| *p);
    // The row a console of the recording's version draws every icon in.
    let console = v.graphics.version().map(|version| b.icon_palettes.iter().position(|(name, _)| name == version).map_or(0, |i| i + 1));
    let f = first_record(screen, v.layer);
    let palette = match f.mode {
        saito_battle::battle::FadeMode::Flash | saito_battle::battle::FadeMode::FlashBack => {
            let n = (f.level >> 4).min(16) as u8;
            colors.map(|c| crate::compose::apply_fade(c, Fade::White(n)))
        }
        _ => colors,
    };
    let y = 24 + 16 * screen.selection().len() as i32 - rise;
    if console.is_some_and(|console| console != row) {
        problems.known(0x60, y, 16, 16, OTHER_VERSIONS_ICON);
    }
    Some(SpritePart {
        x: 0x60,
        y,
        width: 16,
        height: 16,
        tiles,
        first_tile: first,
        hflip: false,
        vflip: false,
        palette,
        priority: v.hud.layout.hud_priority,
        alpha: None,
        mosaic: None,
        vscale: None,
        affine: None,
        fade: None,
        clip: None,
        anchor: crate::compose::Anchor::CENTER,
    })
}

impl View<'_> {
    fn icon(&self, c: FolderChip, problems: &mut Problems) -> Option<&Tiles> {
        crate::lookups::chip_icon(&self.graphics, &self.b.content, c.id, problems).map(|(icon, _)| icon)
    }

    /// Sprite palette 11, as the second fade record leaves it.
    fn emblem_palette(&self) -> Palette {
        self.faded(self.emblem_palette)
    }

    /// The cursor's and the Regular chip's frame's palette: the screen's
    /// own (EXE4's sprite palette 13, `CustomScreen::cursor_palette`), else
    /// the emblem's (sprite palette 11).
    fn cursor_palette(&self) -> Palette {
        self.assets.cursor_palette.map_or_else(|| self.emblem_palette(), |p| self.faded(p))
    }

    /// A sprite palette of the screen's, as the second fade record leaves
    /// it.
    fn faded(&self, p: Palette) -> Palette {
        match window_fade(self.b, self.layer, self.side) {
            Some(f) => p.map(|c| crate::compose::apply_fade(c, f)),
            None => p,
        }
    }

    fn theme_version(&self) -> &str {
        self.graphics.theme_version(self.b, self.side)
    }

    fn frame_palettes(&self) -> &[Palette] {
        self.assets
            .versioned
            .version(self.theme_version())
            .filter(|v| !v.frame_palettes.is_empty())
            .map_or(self.assets.frame_palettes.as_slice(), |v| v.frame_palettes.as_slice())
    }

    fn icon_palette(&self) -> Palette {
        self.assets
            .versioned
            .version(self.theme_version())
            .and_then(|v| v.icon_palette)
            .unwrap_or(self.assets.icon_palette)
    }

    fn gray_palette(&self) -> Palette {
        self.assets
            .versioned
            .version(self.theme_version())
            .and_then(|v| v.gray_palette)
            .unwrap_or(self.assets.gray_palette)
    }

    fn hud_hp_palette(&self) -> Palette {
        self.hud
            .versioned
            .version(self.theme_version())
            .and_then(|v| v.hp_palettes.first().copied())
            .unwrap_or(self.hud.hp_palettes[0])
    }
}

/// A navi's forms of a version of its game: its form list named for the
/// version, in the order its definition lists them (`NaviForms::listed`:
/// EXE6's Crosses), the order of a version's names and colors.
pub fn version_forms<'c>(c: &'c Content, navi: NaviHandle, version: &str) -> &'c [FormHandle] {
    c.navi(navi).forms.as_ref().map_or(&[], |f| f.listed(version))
}

/// A form's name pictures and colors in the form list's window, by the
/// form's own version (a Gregar Cross shows Gregar's name in any player's
/// window): its version's custom-screen pictures (the form's `version`) and
/// its number among that version's forms as `navi`, whose form it is, lists
/// them (`version_forms`). Its name is `form_names`' 18 tiles from
/// `18 * number` on the cursor's row (`18 * (number + 5)` on the others'),
/// its colors `form_name_palettes[number]` (`[number + 5]` once used). None: a
/// form of no version, or one the navi doesn't list.
pub fn form_name_picture<'a>(c: &Content, a: &'a CustomScreen, navi: NaviHandle, form: FormHandle) -> Option<(&'a VersionPictures, usize)> {
    let version = c.form(form).version.as_deref()?;
    let number = version_forms(c, navi, version).iter().position(|&f| f == form)?;
    Some((a.versioned.get(version), number))
}

/// The version pictures a side's buttons draw (a button's look, its picture
/// in the chip window, its chip's): those of its navi's form's version when
/// the form isn't the base form and has one (another's than the player's
/// when their Crosses hold one of its), else the player's version's. (EXE6's
/// Beast Out button: the Beast its navi goes into, or is in; rules/beast's
/// rule, docs/engine/custom-screen.md §4.1.)
pub fn button_pictures<'a>(b: &Battle, a: &'a CustomScreen, side: u8) -> &'a VersionPictures {
    button_version(b, side).map_or(&a.versioned.base, |v| a.versioned.get(v))
}

/// The letters of the lettered pictures of the version `button_pictures`
/// draws.
fn button_letters<'a>(b: &Battle, a: &'a CustomScreen, side: u8) -> &'a VersionLetters {
    let versioned = &a.letters.pictures.versioned;
    button_version(b, side).map_or(&versioned.base, |v| versioned.get(v))
}

/// The version whose pictures a side's buttons draw (`button_pictures`):
/// none, the base's.
fn button_version(b: &Battle, side: u8) -> Option<&str> {
    let side = side & 1;
    let form = b.content.form(b.stats[side as usize].form);
    match form.version.as_deref() {
        Some(own) if !form.base => Some(own),
        _ => version_name(b, side),
    }
}

/// The version of their game a side's player brought, by the name the
/// game's pack keeps a version's pictures under (`Versioned`):
/// `PlayerFact::Version`'s (EXE6's Cybeast's, "gregar" or "falzar":
/// `Battle::version`); none for a game whose players bring none.
pub fn version_name(b: &Battle, side: u8) -> Option<&str> {
    b.version(side)
}

/// The version a side's console is of, by that name: what the frontend
/// says of the console (`Graphics::version`: a recording's), else the side's
/// player's (`version_name`), else the base version of the game's graphics.
pub fn console_version<'x, 'a: 'x>(b: &'x Battle, graphics: &crate::graphics::Graphics<'a>, side: u8) -> &'x str {
    graphics.version().or_else(|| version_name(b, side)).unwrap_or(&graphics.bundle().custom.versioned.base_version)
}

/// The emblem's sprite (`sub_8029C08`): 4x4 tiles with a navi's emblem
/// (2x2) in the middle four; empty for a navi with none.
pub fn emblem_sprite(emblem: Option<&saito_assets::Emblem>) -> Tiles {
    let mut t = Tiles { pixels: vec![0; 16 * Tiles::TILE] };
    for (k, place) in [5usize, 6, 9, 10].into_iter().enumerate() {
        if let Some(src) = emblem.and_then(|e| e.tiles.get(k)) {
            t.pixels[place * Tiles::TILE..(place + 1) * Tiles::TILE].copy_from_slice(src);
        }
    }
    t
}

/// Why a navi's emblem isn't the one the console shows, if it isn't: a
/// console has no emblem for another version's link navi (a navi that says
/// its `version`) and shows its own counterpart's picture in the navi's
/// colors; the game's graphics have every navi's own (deliberately: docs/frontend.md).
fn known_emblem(b: &Battle, graphics: &crate::graphics::Graphics, side: u8) -> Option<&'static str> {
    let navi = b.content.navi(b.stats[side as usize & 1].navi);
    let console = console_version(b, graphics, side);
    navi.version.as_deref().is_some_and(|v| v != console).then_some("another version's link navi's emblem (its own)")
}

/// The window's map, the tiles and the palettes it draws with.
struct Window {
    rows: usize,
    slot_row: usize,
    map: Vec<MapEntry>,
    tiles: LayerTiles,
    palettes: [Palette; 16],
    /// Why the chip window's picture isn't the one the console shows, if
    /// it isn't: a known difference (`known_picture`).
    picture_known: Option<&'static str>,
    /// The chip window's picture's mark, where the caller names its chip
    /// (`chip:KEY`, or a button's `button:NAME`: `Problems::marking`).
    picture_mark: Option<String>,
    /// The mark of what the chip window draws by the chip's record, where
    /// the caller names it (`chip-window:KEY`): the cells drawn in the
    /// frame's colors by class (palette 9), the picture's (10) and the
    /// element's (11), and the damage's digits.
    record_mark: Option<String>,
    /// With the sharp text, the strings whose tiles were left blank for
    /// the text layer: the chip window's name, and the Program Advance
    /// animation's names by their place (each with the cells it has, and
    /// the pick's code).
    name: Option<(String, usize)>,
    advance_names: Vec<Option<(String, usize, Option<String>)>>,
    /// The chip window's picture's key among the lettered pictures
    /// (`pictures.ok`, `pictures.redeal`), where it shows one; and in the
    /// sharp HUD its words, each line where the picture's stands (from
    /// its top left: `help_items`), its letters taken off its tiles.
    help: Option<(String, Option<HelpLetters>)>,
    help_lines: Vec<TextItem>,
    /// Optional Legacy Collection HD chip art (512×432 RGBA8) to overlay on the 56×48 chip picture box.
    hd_art: Option<std::sync::Arc<crate::pictures::Image>>,
    /// Optional Legacy Collection HD element icon (108×108 RGBA8) to overlay on the 16×16 element box.
    hd_element: Option<std::sync::Arc<crate::pictures::Image>>,
    /// Optional EXE6 Legacy Collection HD Cross-selection bars (288×64 RGBA8): `(first_tile, image)`.
    hd_form_names: Vec<(u16, std::sync::Arc<crate::pictures::Image>)>,
    /// The damage's digits' words, with the sharp HUD (their cells blank).
    damage: Option<String>,
    /// With the sharp HUD, the window's labels it shows (`letter_labels`):
    /// each one's cells (their first column, row and how many columns) and
    /// its words from the cells' top left, the letters taken off the tiles.
    labels: Vec<(usize, usize, usize, TextItem)>,
    /// The chip codes the window shows (the chip window's, the slots'):
    /// each one's tiles (the first, how many), its letter, whether it is a
    /// slot's and its glyph, for the sharp HUD to draw in the numbers'
    /// font (`letter_codes`).
    codes: Vec<(u16, u16, char, bool, usize)>,
    /// The form list's names it shows: each one's first tile, its form and
    /// the look of its name it shows (`letter_form_names`).
    form_name_tiles: Vec<(u16, FormHandle, usize)>,
    /// Where the blocks go among the layer's tile numbers (the game's).
    layout: saito_assets::CustomLayout,
    /// Tile count of the chip window's picture (42 for 7x6 in EXE4–6, 56 for 8x7 in EXE3).
    picture_tiles: u16,
    /// With the sharp HUD, the frames drawn as shapes (`shape_frames`):
    /// each one's cells (their first column, row and how many columns) and
    /// its item from the cells' top left; and the cells they stand in for,
    /// whose tiles aren't drawn.
    shapes: Vec<(usize, usize, usize, TextItem)>,
    drawn_cells: Vec<bool>,
    /// The cells (top left, as column and row) where an empty slot's box
    /// was laid (the slots' and the picked column's), for the sharp HUD
    /// to draw as shapes (`shape_frames`).
    empty_icons: Vec<(usize, usize)>,
    /// The first tiles of the empty slots' code plates (no letter), for
    /// the sharp HUD to draw as shapes as the others' are.
    blank_plates: Vec<u16>,
    /// The buttons laid in the slots' run or at their places: each one's
    /// first tile, how many, its name and the set it shows, for the
    /// sharp HUD to draw as shapes.
    buttons_laid: Vec<(u16, usize, String, usize)>,
    /// Those buttons' tiles (the first, how many), for a mirrored window's
    /// blocks (`upright`).
    buttons: Vec<(u16, usize)>,
    /// The element whose icon was laid without its frame (its family), for
    /// the sharp HUD to draw the frame under it as a shape.
    element_framed: Option<usize>,
    /// The form list window's map it lays (`form_list_map`), if it lays one.
    form_list: Option<usize>,
    /// True when `CustomScreenLayout::chip_rows() == 3` (EXE1 15-slot 3x5 tray without per-slot codes).
    three_row: bool,
}

/// A slot's state as the original's byte holds it.
fn state_number(s: SlotState) -> usize {
    match s {
        SlotState::Selectable => 0,
        SlotState::Unavailable => 1,
        SlotState::Selected => 2,
    }
}

/// The tick of a form's choice the white fade is over and the form put
/// on (EXE6's Cross, `sub_8027AAE`; rules/cross's `PUT_ON_TICK`): the
/// window's map is the chips' again.
const FORM_PUT_ON_TICK: u16 = 25;

/// Where a form list's window is (EXE6's Cross window): the layer's, opening,
/// up (or a form's description from it) and closing (`ListStage`), or the
/// screen's window whose view is `form_chosen`, a form chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormListStage {
    /// `sub_8027834`, 12 ticks.
    Opening(u16),
    /// `sub_802794A`, or a form's description from it.
    Up,
    /// `sub_802790C`, 6 ticks.
    Closing(u16),
    /// `sub_8027A58`, 34 ticks.
    Chosen(u16),
}

/// The stage of the form list's window on screen `s` (with its side's
/// layer), if one is up.
pub fn form_list_stage(b: &Battle, s: &Screen, layer: Option<&ScreenLayer>) -> Option<FormListStage> {
    match s.phase {
        Phase::Window { window, tick } => match b.content.defs.window(window).view? {
            WindowView::FormChosen => Some(FormListStage::Chosen(tick)),
            WindowView::OfferFlight | WindowView::ChipFlight => None,
        },
        Phase::Choosing => Some(match layer?.list_stage()? {
            ListStage::Opening(tick) => FormListStage::Opening(tick),
            ListStage::Up(_) => FormListStage::Up,
            ListStage::Closing(tick) => FormListStage::Closing(tick),
        }),
        _ => None,
    }
}

/// The ticks each of the form list window's opening maps holds
/// (`sub_8027834`).
const FORM_LIST_STEP_TICKS: u16 = 3;

/// The form list window's map the screen shows, if it shows one: its
/// opening steps every 3 ticks (`sub_8027834`), then the window with its
/// forms, until it closes (`sub_802790C`, 5 ticks) or the form chosen is
/// put on (`sub_8027AAE`).
fn form_list_map(v: &View) -> Option<usize> {
    let stage = form_list_stage(v.b, v.screen, v.layer)?;
    let count = v.b.form_list(v.side).map_or(0, |w| w.count);
    let full = FORM_LIST_OPENING_MAPS + count.max(1) as usize - 1;
    match stage {
        FormListStage::Opening(tick) if tick >= FORM_LIST_STEP_TICKS => Some((tick / FORM_LIST_STEP_TICKS) as usize - 1),
        FormListStage::Up | FormListStage::Closing(_) => Some(full),
        FormListStage::Chosen(tick) if tick < FORM_PUT_ON_TICK => Some(full),
        _ => None,
    }
}

/// The form list window's panel as it opens, drawn between the original's
/// steps (the smooth motion). The original's opening maps are one panel
/// (EXE6's Cross window: its CROSSSELECT header, its bars) laid higher
/// each step: from the tab's row (CROSSSELECT under the chip window), its
/// header at rows 7, 3, then the window's top, every 3 ticks. The smooth
/// motion moves it there at whole pixels every tick: on each step's first
/// tick where the original lays it (the same picture as the original's
/// map; on a mirrored seat its bars read upright, as the last step's do),
/// between them as far on as the tick is. It is always at or above the
/// original's panel, so what the original shows above that is what it
/// rises over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rise {
    /// How far down the panel's top is: the last opening map, which lays
    /// it at the window's top, is drawn that far down.
    top: i32,
    /// Where it shows: the tab's columns, from `top` to the foot of the
    /// tab's row (the panel goes on under the window's CHIP SELECT row).
    rect: Rect,
}

impl Rise {
    fn holds(&self, x: i32, y: i32) -> bool {
        (self.rect.x..self.rect.x + self.rect.w).contains(&x) && (self.rect.y..self.rect.y + self.rect.h).contains(&y)
    }

    /// The parts of `r` the panel doesn't cover: above, below, left and
    /// right of it (all of `r` where they don't meet).
    fn outside(&self, r: Rect) -> Vec<Rect> {
        let c = self.rect;
        if r.intersect(c).is_empty() {
            return vec![r];
        }
        let (top, foot) = (c.y.max(r.y), (c.y + c.h).min(r.y + r.h));
        [
            Rect::new(r.x, r.y, r.w, c.y - r.y),
            Rect::new(r.x, c.y + c.h, r.w, r.y + r.h - (c.y + c.h)),
            Rect::new(r.x, top, c.x - r.x, foot - top),
            Rect::new(c.x + c.w, top, r.x + r.w - (c.x + c.w), foot - top),
        ]
        .into_iter()
        .map(|p| p.intersect(r))
        .filter(|p| !p.is_empty())
        .collect()
    }
}

/// Where the form list window's panel is on this tick of its opening,
/// with the smooth motion (`Rise`): none before it moves or once the last
/// step lays it at the window's top, nor for a game without the tab.
fn form_list_rise(v: &View, place: Placement) -> Option<Rise> {
    let FormListStage::Opening(tick) = form_list_stage(v.b, v.screen, v.layer)? else { return None };
    let a = v.assets;
    // The tab: the cells the window's map with it lays otherwise than the
    // one without, in the first row they differ (CROSSSELECT's).
    let (without, with) = (a.window_maps.first()?, a.window_maps.get(1)?);
    let differs = |r: usize, c: usize| without.get(r * COLUMNS + c) != with.get(r * COLUMNS + c);
    let tab_row = (0..ROWS).find(|&r| (0..COLUMNS).any(|c| differs(r, c)))?;
    let c0 = (0..COLUMNS).find(|&c| differs(tab_row, c))?;
    let c1 = (0..COLUMNS).rfind(|&c| differs(tab_row, c))? + 1;
    // Each opening map's panel top: the row that lays the last map's top
    // row in the tab's columns.
    let last = a.form_list_maps.get(FORM_LIST_OPENING_MAPS - 1)?;
    let top_row = |m: &[MapEntry]| (0..ROWS).find(|&r| (c0..c1).all(|c| m.get(r * COLUMNS + c).is_some_and(|e| Some(e) == last.get(c))));
    // Where it is on each step's first tick: the tab's row before the first.
    let mut steps = vec![(0, 8 * tab_row as i32)];
    for k in 0..FORM_LIST_OPENING_MAPS {
        steps.push((((k + 1) as u16 * FORM_LIST_STEP_TICKS) as i32, 8 * top_row(a.form_list_maps.get(k)?)? as i32));
    }
    let top = rise_top(&steps, tick as i32)?;
    let (x, _) = Window::columns_at_place(c0, c1 - c0, place)?;
    let foot = 8 * (tab_row as i32 + 1);
    Some(Rise { top, rect: Rect::new(x, top, 8 * (c1 - c0) as i32, foot - top) })
}

/// Where a panel laid at `steps` (each a tick and its top on that tick, the
/// ticks in order) is on tick `t`: as far on from one to the next as the
/// tick is, to the nearest pixel; none before the first step's tick or
/// from the last's.
fn rise_top(steps: &[(i32, i32)], t: i32) -> Option<i32> {
    if t >= steps.last()?.0 {
        return None;
    }
    let &[(t0, y0), (t1, y1)] = steps.windows(2).find(|s| s[0].0 < t && t <= s[1].0)? else { return None };
    Some((2 * (y0 * (t1 - t) + y1 * (t - t0)) + (t1 - t0)).div_euclid(2 * (t1 - t0)))
}

impl Window {
    fn build(v: &View, text: &TextSink, problems: &mut Problems) -> Window {
        Window::build_as(v, form_list_map(v), text, problems)
    }

    /// The window as the screen shows it, but with the form list window's
    /// map `form_list` (none: the chips' window).
    fn build_as(v: &View, form_list: Option<usize>, text: &TextSink, problems: &mut Problems) -> Window {
        let a = v.assets;
        let rows = a.rows();
        let slot_row = a.layout.slot_row.unwrap_or(13) as usize;
        let mut w = Window {
            rows,
            slot_row,
            map: vec![MapEntry::default(); COLUMNS * rows],
            tiles: LayerTiles::new(),
            palettes: [[0; 16]; 16],
            picture_known: None,
            picture_mark: None,
            record_mark: None,
            name: None,
            advance_names: Vec::new(),
            help: None,
            help_lines: Vec::new(),
            hd_art: None,
            hd_element: None,
            hd_form_names: Vec::new(),
            damage: None,
            labels: Vec::new(),
            codes: Vec::new(),
            form_name_tiles: Vec::new(),
            layout: a.layout,
            picture_tiles: a.picture_tiles() as u16,
            shapes: Vec::new(),
            drawn_cells: vec![false; COLUMNS * rows],
            empty_icons: Vec::new(),
            blank_plates: Vec::new(),
            buttons_laid: Vec::new(),
            buttons: Vec::new(),
            element_framed: None,
            form_list,
            three_row: v.b.content.rules().custom_screen.chip_rows() == 3,
        };
        // sub_8026840: the window's map, with the form list's tab (EXE6's
        // Cross tab) or without; or the form list window's.
        let (map, patches) = match form_list {
            Some(i) => (a.form_list_maps.get(i), &a.form_list_patches),
            // (A game without the tab has one map: EXE5.)
            None => (a.window_maps.get(v.screen.look.form_list_tab as usize).or(a.window_maps.first()), &a.window_patches),
        };
        if let Some(m) = map {
            for (cell, e) in w.map.iter_mut().zip(m) {
                *cell = *e;
            }
        }
        // Its patches, numbered on from their first tile.
        let mut tile = patches.first_tile;
        for p in &patches.patches {
            for j in 0..p.height as u16 {
                for i in 0..p.width as u16 {
                    let n = if p.by_column { i * p.height as u16 + j } else { j * p.width as u16 + i };
                    let (x, y) = (p.x as usize + i as usize, p.y as usize + j as usize);
                    if x < COLUMNS && y < w.rows {
                        w.map[y * COLUMNS + x] = MapEntry { tile: tile + n, hflip: false, vflip: false, palette: p.palette };
                    }
                }
            }
            tile += p.width as u16 * p.height as u16;
        }
        let emblem_frame = w.window_emblem(v);
        w.tiles.put(WINDOW_TILE, &a.window_tiles);
        w.tiles.put(w.layout.column_cells, &a.column_cells);
        w.tiles.put(w.layout.turn_limit, &a.turn_limit);
        w.tiles.put(w.layout.name_bar, &a.name_bar);
        w.palettes[11] = v.icon_palette();
        w.palettes[12] = v.gray_palette();
        w.palettes[14] = a.other_palette;
        w.palettes[13] = v.hud_hp_palette();
        w.chip_window(v, text, problems);
        w.letter_help(v, text, problems);
        w.slots(v, problems);
        w.column(v, problems);
        if form_list.is_some_and(|i| i >= FORM_LIST_OPENING_MAPS) {
            w.form_names(v, text, problems);
        }
        if window_look(v.layer).turn_limit {
            // sub_8029D34: "FINAL TURN", 7x2 at column 15, row 4 (past the
            // window's columns: drawn on the layer apart).
        }
        w.letter_codes(v, text, problems);
        w.letter_form_names(v, text, problems);
        w.shape_frames(v, form_list, emblem_frame, text, problems);
        w.letter_labels(v, text, problems);
        w
    }

    fn cover_box(&mut self, x: usize, y: usize, w: usize, h: usize) {
        // Independently scaled DS panels can land between output pixels.
        // Keep the tiles under opaque boxes and plates so rounding their
        // separate rasters never exposes a seam through to the field.
        for r in y..y + h {
            let start = r * COLUMNS + x;
            self.drawn_cells[start..start + w].fill(self.rows <= ROWS);
        }
    }

    /// With the sharp HUD, the frames the game's graphics have drawings of drawn as
    /// shapes (`saito_assets::shapes`): the window's map's (the drawings
    /// of its cells, each where the cell is laid as the map says: a cell the
    /// screen laid otherwise is drawn as its tiles, a problem), and the
    /// picked column's cells, flipped as they are laid; each in the palette
    /// its cells are drawn in.
    fn shape_frames(&mut self, v: &View, form_list: Option<usize>, emblem_frame: Option<usize>, text: &TextSink, problems: &mut Problems) {
        if !text.draws_shapes() {
            return;
        }
        let a = v.assets;
        let (drawing, map) = match form_list {
            Some(i) => (a.shapes.form_list_maps.get(i), a.form_list_maps.get(i)),
            None => {
                let k = (v.screen.look.form_list_tab as usize).min(a.window_maps.len().saturating_sub(1));
                (a.shapes.window_maps.get(k), a.window_maps.get(k))
            }
        };
        if let (Some(Some(m)), Some(map)) = (drawing, map) {
            for part in &m.parts {
                let mut cells: Vec<[u8; 2]> = part
                    .cells
                    .iter()
                    .copied()
                    .filter(|&[c, r]| {
                        let i = r as usize * COLUMNS + c as usize;
                        let same = map.get(i).is_some_and(|e| *e == self.map[i]);
                        if !same {
                            problems.note(format!("the window's drawing {:?} stands in for cell ({c}, {r}), which the screen laid otherwise: drawn as its tiles", part.name));
                        }
                        same
                    })
                    .collect();
                // (And its holes the screen lays plain in the color the
                // drawing paints there: the chip window's box under a name
                // on the text layer, its corner round across them.)
                cells.extend(part.plain.iter().filter_map(|&([c, r], [p, k])| {
                    let i = r as usize * COLUMNS + c as usize;
                    let e = self.map.get(i)?;
                    let plain = e.palette & 15 == p && self.tiles.tile(e.tile).iter().all(|&px| px == k);
                    (plain && !self.drawn_cells[i]).then_some([c, r])
                }));
                if cells.is_empty() {
                    continue;
                }
                // The frame map normally cuts out the emblem's tiles. Restore
                // the continuous ring only when its entire animation is drawn.
                let face = emblem_frame.and_then(|index| {
                    let e = a.window_emblem.as_ref()?;
                    let face = a.shapes.window_emblem.get(index)?;
                    let (x, y) = (e.x as usize, e.y as usize);
                    let (w, h) = (e.width as usize, e.height as usize);
                    if m.parts.len() != 1 || x + w > COLUMNS || y + h > self.rows {
                        return None;
                    }
                    for (k, entry) in e.frames.get(index)?.iter().enumerate() {
                        if self.map[(y + k / w) * COLUMNS + x + k % w] != *entry {
                            return None;
                        }
                    }
                    for row in e.y..e.y + e.height {
                        cells.extend((e.x..e.x + e.width).map(|col| [col, row]));
                    }
                    Some((face, ((8 * x) as f32, (8 * y + 4) as f32)))
                });
                for &[c, r] in &cells {
                    self.drawn_cells[r as usize * COLUMNS + c as usize] = true;
                }
                let palettes = self.palettes;
                // (Its words where it stands in for the cell their box's
                // middle is in: on the drawing, over it.)
                let u = saito_assets::shapes::Drawing::UNIT;
                let ours = |t: &saito_assets::shapes::Words| {
                    let [x, y, w, h] = t.rect.map(|v| v as f32 / u);
                    let (c, r) = (((x + w / 2.0) / 8.0) as u8, ((y + h / 2.0) / 8.0) as u8);
                    cells.contains(&[c, r])
                };
                let shown = saito_assets::shapes::Drawing { words: part.drawing.words.iter().filter(|t| ours(t)).cloned().collect(), ..Default::default() };
                for item in crate::shapes::words(&shown, |p, c| palettes[p as usize & 15][c as usize & 15], text, &v.b.content, problems) {
                    self.labels.push((0, 0, COLUMNS, item));
                }
                let color = |p: u8, c: u8| palettes[p as usize & 15][c as usize & 15];
                let mut d = crate::shapes::drawn(&part.drawing, color, (false, false), None);
                if let Some((face, at)) = face {
                    let symbol = crate::shapes::drawn(face, color, (false, false), None);
                    d = crate::shapes::joined(vec![(d, (0.0, 0.0)), (symbol, at)]);
                }
                d.cells = Some(cells);
                self.shapes.push((0, 0, COLUMNS, crate::shapes::item(d, (0, 0), (8 * COLUMNS as i32, 8 * self.rows as i32))));
            }
        }
        // The empty slots' boxes, where `slots` and `column` laid them, each
        // in its cells' palette.
        for (x, y) in std::mem::take(&mut self.empty_icons) {
            let column = x == self.layout.column_columns[0] as usize + 1;
            let icon = if column && a.empty_column_icon.is_some() { &a.shapes.empty_column_icon } else { &a.shapes.empty_icon };
            if let Some(d) = icon {
                if x + 1 >= COLUMNS || y + 1 >= self.rows {
                    continue;
                }
                let palette = self.palettes[self.map[y * COLUMNS + x].palette as usize & 15];
                let d = crate::shapes::drawn(d, |_, c| palette[c as usize & 15], (false, false), None);
                self.shapes.push((x, y, 2, crate::shapes::item(d, (0, 0), (16, 16))));
                self.cover_box(x, y, 2, 2);
            }
        }
        // The buttons, each set's drawing over the cells its tiles were laid
        // in (a block its drawing's size), its words over it.
        for (first, count, name, set) in std::mem::take(&mut self.buttons_laid) {
            let name = if v.buttons.button(&name).is_some() {
                a.versioned.name(&name, button_version(v.b, v.side))
            } else {
                name
            };
            let Some(d) = a.shapes.buttons.iter().find(|(n, _)| *n == name).and_then(|(_, sets)| sets.get(set)) else { continue };
            let Some(block) = self.block(first..first + count as u16) else { continue };
            if [8 * block.w, 8 * block.h] != [d.size[0] as usize, d.size[1] as usize] {
                problems.note(format!("button {name:?}'s drawing is {}x{}, its cells {}x{}: drawn as its tiles", d.size[0], d.size[1], 8 * block.w, 8 * block.h));
                continue;
            }
            let palette = self.palettes[block.palette as usize & 15];
            for mut item in crate::shapes::words(d, |_, c| palette[c as usize & 15], text, &v.b.content, problems) {
                item.rect = item.rect.offset(8 * block.col as i32, 8 * block.row as i32);
                self.labels.push((0, 0, COLUMNS, item));
            }
            let drawn = crate::shapes::drawn(d, |_, c| palette[c as usize & 15], (false, false), None);
            self.shapes.push((block.col, block.row, block.w, crate::shapes::item(drawn, (0, 0), (8 * block.w as i32, 8 * block.h as i32))));
            self.cover_box(block.col, block.row, block.w, block.h);
        }
        // The element's icon's frame under its symbol, as `chip_details`
        // laid it: kept off the symbol's pixels inside its ring, which stay
        // the tiles' (the icon's own pixels of the frame, under the drawing).
        if let (Some(d), Some(family)) = (&a.shapes.element_frame, self.element_framed.take())
            && let Some(block) = self.block(self.layout.element..self.layout.element + 4)
            && [8 * block.w, 8 * block.h] == [d.size[0] as usize, d.size[1] as usize]
        {
            let palette = self.palettes[block.palette as usize & 15];
            let mut drawn = crate::shapes::drawn(d, |_, c| palette[c as usize & 15], (false, false), None);
            drawn.off = symbol_off(a, family);
            self.shapes.push((block.col, block.row, block.w, crate::shapes::item(drawn, (0, 0), (8 * block.w as i32, 8 * block.h as i32))));
        }
        // The empty slots' code plates, as the others' (`letter_codes`).
        if let Some(plate) = &a.shapes.slot_code {
            for first in std::mem::take(&mut self.blank_plates) {
                let Some(block) = self.block(first..first + 2) else { continue };
                let palette = self.palettes[block.palette as usize & 15];
                let d = crate::shapes::drawn(plate, |_, c| palette[c as usize & 15], (false, false), None);
                self.shapes.push((block.col, block.row, block.w, crate::shapes::item(d, (0, 0), (8 * block.w as i32, 8 * block.h as i32))));
                self.cover_box(block.col, block.row, block.w, block.h);
            }
        }
        // The picked column's cells, as `column` laid them.
        if a.shapes.column_cells.len() >= 2 {
            let [left, right] = self.layout.column_columns.map(usize::from);
            for i in 0..5 {
                let row = self.layout.column_row as usize + 2 * i;
                for x in [left, right] {
                    let e = self.map[row * COLUMNS + x];
                    let Some(k) = e.tile.checked_sub(self.layout.column_cells).map(|k| k as usize / 2).filter(|&k| k < a.shapes.column_cells.len()) else { continue };
                    let palette = self.palettes[e.palette as usize & 15];
                    let d = crate::shapes::drawn(&a.shapes.column_cells[k], |_, c| palette[c as usize & 15], (e.hflip, e.vflip), None);
                    self.shapes.push((x, row, 1, crate::shapes::item(d, (0, 0), (8, 16))));
                    self.cover_box(x, row, 1, 2);
                }
            }
        }
    }

    /// The frames drawn as shapes (`shape_frames`) where the window shows
    /// them, before the words on them.
    fn shape_items(&self, text: &mut TextSink, place: Placement) {
        for (col, row, w, item) in &self.shapes {
            let Some((x, clip)) = self.columns_at(*col, *w, place) else { continue };
            let rect = item.rect.offset(x, 8 * *row as i32);
            text.push(Plane::Hud, TextItem { rect, clip: clip.intersect(rect), ..item.clone() });
        }
    }

    /// With the sharp HUD, the chip codes the window shows (`codes`) in a
    /// font of the game's codes (the user: "also the chip letters", then "you
    /// should trace ABCDEFGHIJKLMNOPQRSTUVWXYZ* for the chip codes font like
    /// you did digits"): the chip window's in Saito Chip Codes, the slots'
    /// in Saito Slot Codes. Each code's cell with its letter taken off (the
    /// game's `letters`), and the letter drawn in the box the picture's
    /// letters fill, a glyph pixel a frame pixel across and the box's height
    /// down, in its colors and its rim or shadow, where it stood.
    fn letter_codes(&mut self, v: &View, text: &TextSink, problems: &mut Problems) {
        if !text.draws_numbers() {
            return;
        }
        let a = v.assets;
        let slot_face = slot_code_face(&a.letters.slot_codes);
        for (first, count, code, slot, glyph) in std::mem::take(&mut self.codes) {
            let face = if slot { slot_face } else { crate::numbers::Face::ChipCodes };
            if !face.font().covers(&code.to_string()) {
                continue;
            }
            let set = if slot { &a.letters.slot_codes } else { &a.letters.codes };
            let what = || format!("{} code {code:?}", if slot { "a slot's" } else { "the chip window's" });
            let look_glyph = if set.glyphs.get(glyph).and_then(Option::as_ref).is_some() { glyph } else { 0 };
            let Some(look) = crate::lookups::letters(set.glyphs.get(look_glyph).and_then(Option::as_ref), what, problems) else { continue };
            let Some(block) = self.block(first..first + count) else { continue };
            self.tiles.put_part(first, &set.blank, 2 * look_glyph, 2);
            let palette = self.palettes[block.palette as usize & 15];
            let color = |c: u8| palette[c as usize & 15];
            // (In the box all the set's codes fill, each where its font has
            // it in its face.)
            let Some([x, y, w, h]) = set.face.map(|f| f.map(f32::from)) else { continue };
            let fitted = crate::numbers::Fitted {
                glyphs: vec![(code, [x, y, w, h])],
                set: crate::numbers::CODES.into(),
                fill: look.fill.iter().map(|&c| color(c)).collect(),
                rim: look.rim.map(color),
                shadow: look.shadow.map(color),
                face,
                ids: Vec::new(),
            };
            let item = TextItem::fitted(fitted, Rect::new(0, 0, 8 * block.w as i32, 8 * block.h as i32));
            self.labels.push((block.col, block.row, block.w, item));
            // (A slot's code's plate drawn as shapes, where the game's graphics have
            // its drawing, under the letter.)
            if let Some(plate) = a.shapes.slot_code.as_ref().filter(|_| slot && text.draws_shapes()) {
                let d = crate::shapes::drawn(plate, |_, c| palette[c as usize & 15], (false, false), None);
                self.shapes.push((block.col, block.row, block.w, crate::shapes::item(d, (0, 0), (8 * block.w as i32, 8 * block.h as i32))));
                self.cover_box(block.col, block.row, block.w, block.h);
            }
        }
    }

    /// With the sharp HUD, the form list's names (`form_name_tiles`: EXE6's
    /// Crosses' on their bars, the user: "also ... the text in the cross
    /// select screen") as text, where the strings have them (`crosses.FORM`,
    /// the ROMs' short names): their letters (the outlines the bar's own
    /// edge color draws apart from the bar, and what they enclose) taken
    /// off the bar, each pixel the bar's color nearest it on its row, and the
    /// words drawn in their look (their face's colors, a rim in the outline's
    /// color) over their span, in one font for both languages
    /// (`CROSS_NAME_FONT`, `CROSS_NAME_WEIGHT`), as wide and as tall as the
    /// picture's letters. The Cross's face stays the picture's.
    fn letter_form_names(&mut self, v: &View, text: &TextSink, problems: &mut Problems) {
        if !text.draws_numbers() {
            return;
        }
        for (first, form, look) in std::mem::take(&mut self.form_name_tiles) {
            let key = format!("crosses.{}", saito_content_api::keys::local(&v.b.content.defs.form(form).key));
            let Some(words) = text.strings.lettering(&v.b.content, &key) else { continue };
            let Some(own) = v.b.content.form(form).version.as_deref().map(|version| v.assets.letters.pictures.versioned.get(version)) else { continue };
            let what = || format!("form {key:?}'s name, look {look}");
            let Some(found) = crate::lookups::letters(own.form_names.get(look).and_then(Option::as_ref), what, problems) else { continue };
            let Some(block) = self.block(first..first + FORM_NAME_TILES as u16) else { continue };
            let palette = self.palettes[block.palette as usize & 15];
            let ([col0, col1], [row0, row1]) = (found.columns.map(usize::from), found.rows.map(usize::from));
            // The face's color on each of its rows, the outline's.
            let fill: Vec<u16> = found.fill.iter().map(|&c| palette[c as usize & 15]).collect();
            let rim = Some(palette[found.rim as usize & 15]);
            // One font for every language (the user: "i would prefer the same
            // font for the cross names in en and jp", then "yes do that use
            // murecho"; since, the bundled Noto Sans CJK, the text font: "you
            // should use one unified font for all languages"), as wide and as
            // tall as the picture's letters.
            if !text.lettering_in(words, CROSS_NAME_FONT, || format!("form {key:?}'s name"), problems) {
                continue;
            }
            // (Centered in the box all the names' letters take, every bar's
            // alike, at the font's own width, narrowed only where wider than
            // it: the user, "you should bounding box them to the longest one
            // (e.g. tomahawk in japanese) and center align them in the same
            // spot on each label, so you don't force the original metrics".)
            let cap = (row1 + 1 - row0) as u8;
            let [box0, box1] = v.assets.letters.form_name_box.unwrap_or([col0 as u8, col1 as u8]).map(i32::from);
            let lettering = Lettering { weight: CROSS_NAME_WEIGHT, font: CROSS_NAME_FONT, ..Lettering::wide(row0 as u8, cap) };
            let item = TextItem::new(words, Role::Lettering(lettering), Rect::new(box0, 0, box1 + 1 - box0, 8 * block.h as i32), fill[0], None);
            let item = TextItem { align: Align::Center, ..item };
            let item = TextItem { ink: Some(crate::textlayer::Ink { fill, rim, rim_width: crate::vfont::RIM, stepped: false }), ..item };
            // (Its tiles with the letters taken off, the bar's own colors
            // where they were.)
            self.tiles.put_part(first, &own.form_names_blank, FORM_NAME_TILES * look, FORM_NAME_TILES);
            self.labels.push((block.col, block.row, block.w, item));
            // (The bar drawn as shapes where the game's graphics have its drawing, kept
            // off its portrait's pixels, which stay the picture's.)
            if let Some(d) = v.assets.shapes.form_name_bar.as_ref().filter(|d| text.draws_shapes() && [8 * block.w, 8 * block.h] == [d.size[0] as usize, d.size[1] as usize]) {
                let (w, h) = (8 * block.w, 8 * block.h);
                let tiles = own.form_name_portraits.pixels.get(FORM_NAME_TILES * look * 64..FORM_NAME_TILES * (look + 1) * 64);
                let off = tiles.map(|t| {
                    let mut off = vec![false; w * h];
                    for (i, &p) in t.iter().enumerate() {
                        let (k, j) = (i / 64, i % 64);
                        let (x, y) = (8 * (k % block.w) + j % 8, 8 * (k / block.w) + j / 8);
                        if p != 0 && x < w && y < h {
                            off[y * w + x] = true;
                        }
                    }
                    (w, off)
                });
                let mut drawn = crate::shapes::drawn(d, |_, c| palette[c as usize & 15], (false, false), None);
                drawn.off = off;
                // (Its cells' tiles drawn still, for the portrait.)
                self.shapes.push((block.col, block.row, block.w, crate::shapes::item(drawn, (0, 0), (w as i32, h as i32))));
            }
        }
    }

    /// With the sharp HUD, the window's labels its map shows (the game's
    /// `labels`: BATTLE CHIP, CHIP SELECT...), where the strings have their
    /// words (`window.NAME`) and the lettering font draws them: their
    /// letters taken off the tiles (each letter pixel the window's own
    /// color nearest it on its row), and the words in the lettering font in
    /// the letters' look, where they stood.
    fn letter_labels(&mut self, v: &View, text: &TextSink, problems: &mut Problems) {
        let a = v.assets;
        for (k, label) in a.labels.iter().enumerate() {
            let Some(words) = text.strings.lettering(&v.b.content, &format!("window.{}", label.name)) else { continue };
            let Some(block) = self.block(label.first..label.last + 1) else { continue };
            // The drawing may already have lettered this block. Keep the tile
            // label for mirroring and for maps where the drawing is unavailable.
            if self.labels.iter().any(|(col, row, _, item)| {
                let x = 8 * *col as i32 + item.rect.x + item.rect.w / 2;
                let y = 8 * *row as i32 + item.rect.y + item.rect.h / 2;
                item.text == words && (block.col..block.col + block.w).contains(&(x as usize / 8)) && y as usize / 8 == block.row
            }) {
                continue;
            }
            let what = || format!("window label {:?}", label.name);
            if !text.lettering_in(words, LetteringFont::Numbers, what, problems) {
                continue;
            }
            let Some(found) = crate::lookups::letters(a.letters.labels.get(k).and_then(Option::as_ref), what, problems) else { continue };
            if block.h != 1 {
                continue;
            }
            let palette = self.palettes[block.palette as usize & 15];
            // Its tiles with the letters taken off (the window's own colors
            // where they were).
            let n = (label.last + 1 - label.first) as usize;
            self.tiles.put_part(label.first, &a.letters.window_blank, (label.first - WINDOW_TILE) as usize, n);
            // Its words laid out as text in the numbers' font (the user:
            // "pick bungee", then "the custom box fonts like BATTLE CHIP and
            // CROSSSELECT are forcibly packed into the grid which makes it
            // look really bad, instead of laid out naturally"): one run, the
            // font's own spacing, its capitals as high as the picture's
            // letters' ink, narrowed as a whole where it is wider than their
            // columns, standing as they stand in the label's tiles; in their
            // look.
            // (Then the run as wide as their columns, the user: "BATTLE CHIP
            // and CHIP SELECT and CROSS SELECT should be stretched to fill the
            // frame": its ink from the first letter's ink to the last's, one
            // factor for the whole run.)
            let [row0, row1] = found.rows;
            let natural = Lettering { font: LetteringFont::Numbers, ..Lettering::wide(row0, row1 + 1 - row0) };
            let [from, to] = found.letters.span.map(i32::from);
            let Some((ink0, ink1)) = text.ink_extent(words, Role::Lettering(natural), 10_000) else { continue };
            let width = (100.0 * (to - from) as f32 / (ink1 - ink0).max(1.0)).round().clamp(25.0, 255.0) as u8;
            let lettering = Lettering { width, ..natural };
            let look = crate::lettering::Look { role: Role::Lettering(lettering), ..crate::lettering::Look::of(&found.letters, &palette, Lettering::wide) };
            // (The box from where the first glyph's pen starts, so that its
            // ink starts at the letters' first column.)
            let scale = width as f32 / 100.0;
            let pen = from - (ink0 * scale).round() as i32;
            let item = look.item(words, Rect::new(pen, 0, to - pen + 8, 8), Align::Left);
            self.labels.push((block.col, block.row, block.w, item));
        }
    }

    /// The window's labels (`letter_labels`) where the window shows them.
    fn label_items(&self, text: &mut TextSink, place: Placement) {
        for (col, row, w, item) in &self.labels {
            let Some((x, clip)) = self.columns_at(*col, *w, place) else { continue };
            let rect = item.rect.offset(x, 8 * *row as i32);
            text.push(Plane::Hud, TextItem { rect, clip, ..item.clone() });
        }
    }

    /// The screen's own emblem on the window's map (EXE4's orb, 0x08020028),
    /// in the frame its turn's step shows: the step the emblem was drawn
    /// with this tick, else the screen's (0 at rest).
    fn window_emblem(&mut self, v: &View) -> Option<usize> {
        let e = v.assets.window_emblem.as_ref()?;
        self.tiles.put(e.first_tile, &e.tiles);
        let look = window_look(v.layer);
        let step = look.drawn.emblem.map_or(look.spin, |(_, spin)| spin);
        let index = e.frame(step as usize);
        let frame = e.frames.get(index)?;
        for (k, entry) in frame.iter().enumerate() {
            let (x, y) = (e.x as usize + k % e.width as usize, e.y as usize + k / e.width.max(1) as usize);
            if x < COLUMNS && y < self.rows {
                self.map[y * COLUMNS + x] = *entry;
            }
        }
        Some(index)
    }

    /// A button's cells at its own place on the window's map
    /// (`ButtonPictures::place`: EXE4's UNITE button, 0x0801FF14), its set
    /// `set`'s tiles from the place's first tile.
    fn placed_button(&mut self, b: &ButtonPictures, p: saito_assets::ButtonPlace, set: usize) {
        let n = b.width as usize * b.height as usize;
        self.tiles.put_part(p.first_tile, &b.tiles, n * set, n);
        for k in 0..n {
            let (x, y) = (p.x as usize + k % b.width as usize, p.y as usize + k / b.width.max(1) as usize);
            if x < COLUMNS && y < self.rows {
                self.map[y * COLUMNS + x] = MapEntry { tile: p.first_tile + k as u16, hflip: false, vflip: false, palette: p.palette };
            }
        }
    }

    /// The Program Advance animation's names on the layer (`sub_802B80C`:
    /// the picks', one every 8 ticks; `sub_802B8E0`: the recipe's taken
    /// off; `sub_802B920`: the Program Advance's in their place at 16
    /// ticks, all taken off at 96), as (name, row, palette) with each
    /// name's tiles copied in, and palette 10's colors.
    fn program_advance(&mut self, v: &View, text: &TextSink, problems: &mut Problems) -> Vec<(usize, i32, u8)> {
        use saito_battle::custom::screen::ProgramAdvanceStep as S;
        let s = v.screen;
        let (Phase::ProgramAdvance { anim }, Some(pa)) = (s.phase, s.program_advance) else { return Vec::new() };
        if pa.len == 0 {
            return Vec::new();
        }
        // (The picks as the animation lists them: every one the hand holds,
        // a unison's soul chip too, which the selection leaves out.)
        let picks: Vec<_> = pa.names.iter().flatten().copied().collect();
        let in_recipe = |k: usize| (pa.start as usize..(pa.start + pa.len) as usize).contains(&k);
        let row = |k: usize| ADVANCE_FIRST_ROW + 3 * k as i32;
        let palette = |k: usize| if in_recipe(k) { 10 } else { 13 };
        let shown: Vec<usize> = match anim.step {
            S::Names => (0..picks.len().min((anim.timer as usize).div_ceil(8))).collect(),
            S::Pause => (0..picks.len()).collect(),
            S::Result => (0..picks.len()).filter(|&k| !in_recipe(k)).collect(),
            _ => Vec::new(),
        };
        let mut out = Vec::new();
        for k in shown {
            let n = picks[k];
            self.put_advance_text(v, k, n.chip, text.strings.chip_name(&v.b.content, n.chip), n.code.map(|c| c.0), text, problems);
            out.push((k, row(k), palette(k)));
        }
        if matches!(anim.step, S::Result) && anim.timer >= 0x10 {
            let k = pa.start as usize;
            let name = text.strings.chip_name(&v.b.content, pa.chip);
            self.put_advance_text(v, k, pa.chip, name, None, text, problems);
            out.push((k, row(k), 10));
        }
        if let Some(c) = v.assets.advance_name_colors.get(v.screen.look.pa_palette as usize) {
            self.palettes[10][..4].copy_from_slice(c);
        }
        out
    }

    /// A name (chip `chip`'s, and a pick's code in its last cell) into name
    /// `k`'s tiles; with the sharp HUD blank tiles, and the words for the
    /// text layer.
    #[allow(clippy::too_many_arguments)]
    fn put_advance_text(
        &mut self,
        v: &View,
        k: usize,
        chip: ChipHandle,
        name: &str,
        code: Option<u8>,
        text: &TextSink,
        problems: &mut Problems,
    ) {
        let mut glyphs = crate::lookups::advance_name(v.hud, chip, name, problems);
        let letter = code.map(|code| if code < 26 { char::from(b'A' + code).to_string() } else { "*".to_string() });
        let at = self.layout.art + (2 * ADVANCE_NAME_CELLS * k) as u16;
        if text.takes(name, Role::Cell) && letter.as_deref().is_none_or(|l| text.takes(l, Role::Cell)) {
            // (The name's box: the cells before the code's, which nothing
            // else uses.)
            let cells = ADVANCE_NAME_CELLS - 1;
            self.tiles.put(at, &fonts::cell_text(v.hud, &[], ADVANCE_NAME_CELLS, 0));
            if self.advance_names.len() <= k {
                self.advance_names.resize(k + 1, None);
            }
            self.advance_names[k] = Some((name.to_string(), cells, letter));
            return;
        }
        glyphs.resize(ADVANCE_NAME_CELLS, 0);
        if let Some(letter) = letter
            && let Some(&g) = fonts::cell_glyphs(v.hud, &letter).0.first()
        {
            glyphs[ADVANCE_NAME_CELLS - 1] = g;
        }
        self.tiles.put(at, &fonts::cell_text(v.hud, &glyphs, ADVANCE_NAME_CELLS, 0));
    }

    /// `sub_802794A`: the offered forms' names (`sub_8029D94`: the one
    /// under the cursor in its own look) over the form list window's map,
    /// and palette 10 the form under the cursor's (`sub_8029EAC`: a used
    /// one's darker).
    fn form_names(&mut self, v: &View, text: &TextSink, problems: &mut Problems) {
        let Some(w) = v.b.form_list(v.side) else { return };
        // (The entry under the list's cursor: the layer's.)
        let cursor = v.layer.map_or(0, |l| l.list_cursor) as usize;
        // Each form's name and colors are its own version's (a player's
        // Crosses can hold another's: docs/engine/custom-screen.md §4.1).
        let navi = v.b.stats[v.side as usize].navi;
        let mut picture = |slot: usize| crate::lookups::form_name(v.assets, &v.b.content, navi, w.forms[slot]?, problems);
        for slot in 0..w.count.min(5) as usize {
            let Some((own, number)) = picture(slot) else { continue };
            let name = number + if slot == cursor { 0 } else { 5 };
            let at = self.layout.form_names + (FORM_NAME_TILES * slot) as u16;
            self.tiles.put_part(at, &own.form_names, FORM_NAME_TILES * name, FORM_NAME_TILES);
            if let Some(form) = w.forms[slot] {
                let state = if slot != cursor {
                    1
                } else if w.marked[slot] {
                    2
                } else {
                    0
                };
                if text.draws_hd_chip_art()
                    && let Some(version) = v.b.content.form(form).version.as_deref()
                    && let Some(img) = v.graphics.hd_cross_bar(version, number, state)
                {
                    self.hd_form_names.push((at, img));
                } else {
                    self.form_name_tiles.push((at, form, name));
                }
            }
            let [x0, y0] = self.layout.form_names_at.map(usize::from);
            for i in 0..FORM_NAME_TILES {
                let (x, y) = (x0 + i % 9, y0 + 2 * slot + i / 9);
                self.map[y * COLUMNS + x] = MapEntry { tile: at + i as u16, hflip: false, vflip: false, palette: 10 };
            }
        }
        let c = cursor;
        if let Some((own, number)) = picture(c) {
            let index = number + if w.marked[c] { 5 } else { 0 };
            if let Some(p) = own.form_name_palettes.get(index) {
                self.palettes[10] = *p;
            }
        }
    }

    /// Tile range occupied by the chip window's picture (42 tiles for 7x6, 56 for 8x7).
    fn art_tiles(&self) -> std::ops::Range<u16> {
        self.layout.art..self.layout.art + self.picture_tiles
    }

    /// Blit a chip-window `Picture` into the layer's art tile block and record its tile count
    /// (supporting both 7x6 = 42 tiles and 8x7 = 56 tiles without clipping).
    fn put_picture(&mut self, picture: &Picture) {
        if !picture.tiles.is_empty() {
            self.picture_tiles = picture.tile_count() as u16;
        }
        self.tiles.put(self.layout.art, &picture.tiles);
    }

    /// `sub_8028476`: the chip window shows what it was last drawn for: a
    /// chip's name, picture, code, element and damage (`sub_80284E2`), or
    /// a button's picture (`sub_80286D4`, `sub_802871C`, `sub_80287A4`,
    /// `sub_802877C`) with the window's colors where the chip's details
    /// go.
    fn chip_window(&mut self, v: &View, text: &TextSink, problems: &mut Problems) {
        let a = v.assets;
        // (As the layer last drew it; none: nothing drawn.)
        let cw = v.layer.map_or(ChipWindow::default(), |l| l.chip_window);
        // Palette 11's colors from 10 are the last chip's element's.
        if let Some(c) = cw.last_chip {
            let family = v.b.content.chip_icon_family(c.id).0 as usize;
            if let Some(colors) = a.element_colors.get(family) {
                self.palettes[11][10..].copy_from_slice(colors);
            }
        }
        let name_blank = if self.layout.name_uses_dialogue_font { v.hud.dialogue_font.ground() } else { BLANK_8 };
        let blank_details = |w: &mut Window, picture: &Picture| {
            // sub_80287D2: the name's cells and the window's colors.
            w.tiles.fill(w.layout.name, 2 * NAME_CELLS, name_blank);
            w.palettes[9] = v.frame_palettes().first().copied().unwrap_or([0; 16]);
            w.put_picture(picture);
            w.palettes[10] = picture.palette;
            // sub_802869E
            w.tiles.fill(w.layout.code, 2, w.layout.detail_blank);
            w.blank_element(a);
            w.tiles.fill(w.layout.digits, 6, w.layout.detail_blank);
        };
        // (Drawn for nothing, the pointer away: the window empty, its frame
        // in the standard colors, its ground where the picture goes.)
        if cw.empty {
            let standard = v.frame_palettes().first().copied().unwrap_or([0; 16]);
            let len = if a.pictures.ok.tiles.is_empty() { a.picture_tiles() * Tiles::TILE } else { a.pictures.ok.tiles.pixels.len() };
            let ground = Picture { tiles: Tiles { pixels: vec![name_blank; len] }, palette: standard };
            blank_details(self, &ground);
            return;
        }
        // EXE1's third row follows OK and ADD in the slot table.
        let Some(slot) = v.screen.slots.get(cw.slot as usize) else { return };
        match slot.kind {
            SlotKind::Chip { .. } | SlotKind::Offered(_) => {
                let Some(c) = cw.last_chip else { return };
                self.chip_details(v, c, text, problems);
            }
            SlotKind::Ok => {
                let (p, key) = if cw.picks == 0 { (&a.pictures.ok, "ok") } else { (&a.pictures.ok_picked, "ok-picked") };
                blank_details(self, p);
                let letters = if cw.picks == 0 { &a.letters.pictures.ok } else { &a.letters.pictures.ok_picked };
                self.help = Some((format!("pictures.{key}"), letters.clone()));
            }
            SlotKind::Button { button, .. } => {
                if let Some(chip) = slot.face {
                    // EXE5's capsules (0x08024422): the chip's name and
                    // picture alone; the frame's colors stay the last
                    // drawn.
                    self.chip_name_and_art(v, chip, text, problems);
                    self.palettes[9] = self.frame_palette(v, cw.framed, problems);
                    // sub_802869E
                    self.tiles.fill(self.layout.code, 2, self.layout.detail_blank);
                    self.blank_element(a);
                    self.tiles.fill(self.layout.digits, 6, self.layout.detail_blank);
                } else if let Some(look) = v.button_look(button) {
                    // (EXE5's soul button, 0x08024540: its picture in its
                    // first palette, a Chaos Unison's in its second, the
                    // slot's +6, whatever its state.)
                    let palette = if offers_form(v.b, v.screen, cw.slot) {
                        v.b.offer(v.side).map_or(0, |o| o.alternate as usize)
                    } else {
                        0
                    };
                    blank_details(self, &look.details(palette));
                    if v.b.content.defs.button(button).view == Some(ButtonView::ChipPicture) && text.draws_hd_chip_art() {
                        self.hd_art = v.button_chip_hd_art();
                    }
                    let name = saito_content_api::keys::local(&v.b.content.defs.button(button).name);
                    // (The letters of the picture the look's is: the
                    // version's own button's, else the game's.)
                    let pack_name = &v.b.content.defs.button(button).name;
                    let letters = if v.buttons.button(pack_name).is_some() { v.button_letters.button(pack_name) } else { a.letters.pictures.button(pack_name) };
                    self.help = Some((format!("pictures.{name}"), letters.cloned()));
                    // (The button's picture is marked where the caller
                    // names the button: `button:NAME`.)
                    let what = format!("button:{name}");
                    if problems.wants(&what) {
                        self.picture_mark = Some(what);
                    }
                    if look.pack.uses_digit {
                        // 0x080245C8: the uses left (the button's first
                        // cell's, +4) as the window was drawn, over the
                        // damage's last cell.
                        self.tiles.put_part(self.layout.digits + 4, &a.digits, 2 * (cw.uses as usize).min(9), 2);
                    }
                }
            }
            SlotKind::Empty | SlotKind::Hidden => {}
        }
    }

    /// `sub_802869E`'s element cells, blank (a screen whose element icon is
    /// a sprite has none: EXE4's, `CustomScreen::element_sprite`).
    fn blank_element(&mut self, a: &CustomScreen) {
        if a.element_sprite.is_none() {
            let blank = if self.layout.name_uses_dialogue_font { self.layout.detail_blank } else { BLANK_7 };
            self.tiles.fill(self.layout.element, 4, blank);
        }
    }

    /// `sub_80284E2`: a chip's name (8 cells of the 8x16 font in the
    /// window's colors), its picture and palette, the window's colors by
    /// the chip's class, its code, its element's icon (and colors), and
    /// its damage if it shows, right-aligned in three cells: "???" for a
    /// chip that hides it as an A (`ChipTraits::HIDES_DAMAGE_AS_A`), and
    /// for a chip of `damage_shown_variable` where the game's rule says so
    /// (`custom_screen.variable_damage_shows`: EXE4's 0x0801FCE2).
    fn chip_details(&mut self, v: &View, c: FolderChip, text: &TextSink, problems: &mut Problems) {
        let a = v.assets;
        let data = v.b.content.chip(c.id);
        let what = format!("chip-window:{}", saito_content_api::keys::local(&v.b.content.defs.chip(c.id).key));
        if problems.wants(&what) {
            self.record_mark = Some(what);
        }
        self.chip_name_and_art(v, c.id, text, problems);
        // The frame's colors by class, a dark chip's (of the first
        // three classes) dark; the code's glyph, the element's icon.
        self.palettes[9] = self.frame_palette(v, Some(c), problems);
        let code = c.code.0.min(NO_CODE) as usize;
        self.tiles.put_part(self.layout.code, &a.codes, 2 * code, 2);
        if let Some(letter) = code_letter(c.code.0) {
            self.codes.push((self.layout.code, 2, letter, false, code));
        }
        let family = v.b.content.chip_icon_family(c.id).0 as usize;
        if family < a.element_colors.len() {
            if text.draws_hd_chip_art()
                && let Some(img) = v.graphics.hd_element_icon(family as u8)
            {
                // Blank the pixelated element tiles so the HD rounded corners don't show pixel bleed.
                self.blank_element(a);
                self.hd_element = Some(img);
                self.element_framed = None;
            } else {
                // (The frame with the icon over it, as the game's; in the
                // sharp HUD, where the game's graphics draw the frame, the symbol on
                // the frame's ground, the frame's drawing over it but for the
                // symbol: `shape_frames`. The ground fills the square round the
                // ring, as the window's own panel round it.)
                let framed = text.draws_shapes() && a.shapes.element_frame.is_some() && !a.element_frame.is_empty();
                if let Some(symbol) = framed.then(|| element_symbol(a, family)).flatten() {
                    self.tiles.put(self.layout.element, &symbol);
                } else if let Some(icon) = a.element_icon(family) {
                    self.tiles.put(self.layout.element, &icon);
                }
                self.element_framed = framed.then_some(family);
            }
        }
        let shows = data.flags.0 & (ChipFlags::HAS_DAMAGE | ChipFlags::DAMAGE_SHOWN_VARIABLE) != 0;
        let digits: Vec<usize> = if !shows {
            Vec::new()
        } else if (data.traits.has(ChipTraits::HIDES_DAMAGE_AS_A) && c.code.0 == 0)
            || (data.flags.0 & ChipFlags::DAMAGE_SHOWN_VARIABLE != 0
                && v.b.content.rules().custom_screen.variable_damage_shows == VariableDamageShows::QuestionMarks)
        {
            // (The trait: the original compares the whole chip word,
            // number and code, with Muramasa's number: only an A matches.)
            vec![DIGIT_UNKNOWN; 3]
        } else {
            let damage = saito_battle::hand::chip_damage(v.b, Some(c.id), v.side);
            damage.min(999).to_string().bytes().map(|d| (d - b'0') as usize).collect()
        };
        // With the sharp HUD the digits in the lettering font (`damage_item`),
        // their cells blank.
        let words: String = digits.iter().map(|&d| if d == DIGIT_UNKNOWN { '?' } else { char::from(b'0' + d as u8) }).collect();
        if !words.is_empty()
            && text.draws_numbers()
            && crate::numbers::font().covers(&words)
            && crate::lookups::letters(a.letters.digits.as_ref(), || "the chip window's damage digits".into(), problems).is_some()
        {
            self.tiles.fill(self.layout.digits, 6, self.layout.detail_blank);
            self.damage = Some(words);
            return;
        }
        let blanks = 3 - digits.len();
        self.tiles.fill(self.layout.digits, 2 * blanks, self.layout.detail_blank);
        for (i, &d) in digits.iter().enumerate() {
            self.tiles.put_part(self.layout.digits + 2 * (blanks + i) as u16, &a.digits, 2 * d, 2);
        }
    }

    /// The frame's colors (palette 9) for the chip that last set them: by
    /// its class, a dark chip's (of the first three classes) dark; the
    /// standard ones for none (OK's and a button's picture, `sub_80287D2`).
    fn frame_palette(&self, v: &View, c: Option<FolderChip>, problems: &mut Problems) -> Palette {
        let a = v.assets;
        let frame = c.map_or(0, |c| crate::lookups::chip_window(a, &v.b.content, c.id, c.code.0, problems));
        v.frame_palettes().get(frame).copied().unwrap_or([0; 16])
    }

    /// A chip's name (8 cells of the 8x16 font in the window's colors) and
    /// its picture and palette: `sub_80284E2`'s first part, and all a
    /// button's chip shows (EXE5's capsules, 0x08024422).
    fn chip_name_and_art(&mut self, v: &View, chip: ChipHandle, text: &TextSink, problems: &mut Problems) {
        let c = chip;
        let data = v.b.content.chip(c);
        let name = text.strings.chip_name(&v.b.content, c);
        if self.layout.name_uses_dialogue_font {
            let glyphs = crate::lookups::dialogue_chip_name(v.hud, &v.b.content, c, name, problems);
            if text.takes(name, Role::FittedDialogue) {
                self.tiles.fill(self.layout.name, 2 * NAME_CELLS, v.hud.dialogue_font.ground());
                self.name = Some((name.to_string(), NAME_CELLS));
            } else {
                self.tiles.put(self.layout.name, &fonts::dialogue_cell_text(v.hud, &glyphs, NAME_CELLS));
            }
        } else {
            let glyphs = crate::lookups::chip_name(v.hud, &v.b.content, c, name, problems);
            if text.takes(name, Role::FittedCell) {
                // The name's cells in the window's color, the words on the
                // text layer in all eight of them (nothing follows the name).
                self.tiles.put(self.layout.name, &fonts::cell_text(v.hud, &[], NAME_CELLS, NAME_SHIFT));
                self.name = Some((name.to_string(), NAME_CELLS));
            } else {
                self.tiles.put(self.layout.name, &fonts::cell_text(v.hud, &glyphs, NAME_CELLS, NAME_SHIFT));
            }
        }
        // (The button chip's picture is its button's: EXE6's BeastOut's, the
        // Beast's the navi goes into.)
        let beast_out = v.b.roles().try_chip(saito_battle::content::ChipRole::ButtonChip) == Some(c);
        // A chip whose palette no ROM holds has its definition's
        // (`art_palette`). A version's own chip's picture is its own ROM's:
        // a console of the other version shows its counterpart's. (The
        // picture is marked where the caller names its chip: `chip:KEY`.)
        let art = if beast_out {
            view_look(v, ButtonView::ChipPicture).map(|b| (&b.picture, None))
        } else {
            crate::lookups::chip_art(&v.graphics, &v.b.content, c, problems).map(|art| (&art.picture, Some(art)))
        };
        if let Some((p, art)) = art {
            self.put_picture(p);
            self.palettes[10] = if beast_out { p.palette } else { data.art_palette.unwrap_or(p.palette) };
            let console_version = console_version(v.b, &v.graphics, v.side);
            self.picture_known = match art {
                Some(a) if a.version.as_deref().is_some_and(|g| g != console_version) => Some(crate::lookups::OTHER_VERSIONS_ART),
                _ => None,
            };
            let local = saito_content_api::keys::local(&v.b.content.defs.chip(c).key);
            if text.draws_hd_chip_art() {
                self.hd_art = if beast_out { v.button_chip_hd_art() } else { v.graphics.hd_chip_art(local) };
            }
            let what = format!("chip:{local}");
            if art.is_some() && problems.wants(&what) {
                self.picture_mark = Some(what);
            }
        }
    }

    /// `sub_8028250`: each slot's tiles, from tile 0xE1 on, as its kind
    /// takes them; and `sub_80283C8`: the chip slots' icon palettes by
    /// their state.
    fn slots(&mut self, v: &View, problems: &mut Problems) {
        let a = v.assets;
        let slot_count = if self.three_row { saito_battle::custom::screen::MAX_SLOTS } else { saito_battle::custom::screen::SLOTS };
        let mut at = self.layout.slots;
        for (s, &slot) in v.screen.slots.iter().enumerate().take(slot_count) {
            let state = state_number(slot.state);
            let chip_at = if self.three_row && is_chip_slot(s, true) {
                self.layout.slots + 4 * visual_chip_slot(s) as u16
            } else {
                at
            };
            match slot.kind {
                SlotKind::Chip { .. } | SlotKind::Offered(_) => {
                    let Some(c) = v.screen.look.slot_chips[s] else { continue };
                    let picked = v.screen.look.slot_picked[s];
                    if picked {
                        self.tiles.put(chip_at, &a.empty_icon);
                        self.empty_icon_at(s);
                    } else if let Some(icon) = v.icon(c, problems) {
                        self.tiles.put(chip_at, icon);
                    }
                    if !self.three_row {
                        // sub_8028214: the code's glyph; the special codes
                        // show blank.
                        match c.code.0 {
                            _ if picked && self.layout.hide_picked_code => self.empty_slot_code(a, at + 4),
                            0x1B | 0x1C => self.tiles.fill(at + 4, 2, self.layout.slot_blank),
                            code => {
                                self.tiles.put_part(at + 4, &a.slot_codes, 2 * code.min(EMPTY_SLOT_CODE) as usize, 2);
                                if let Some(letter) = code_letter(code) {
                                    self.codes.push((at + 4, 2, letter, true, code.min(EMPTY_SLOT_CODE) as usize));
                                }
                            }
                        }
                        at += 6;
                    }
                }
                SlotKind::Ok | SlotKind::Button { cell: ButtonCell::Right, .. } => {}
                SlotKind::Button { button, .. } => {
                    if let Some(chip) = slot.face {
                        // A button that shows a chip (EXE5's capsules,
                        // 0x08024114): a chip's slot, its icon the empty
                        // one once it is used, its code blank.
                        if slot.state == SlotState::Selected {
                            self.tiles.put(chip_at, &a.empty_icon);
                            self.empty_icon_at(s);
                        } else if let Some((icon, _)) = crate::lookups::chip_icon(&v.graphics, &v.b.content, chip, problems) {
                            self.tiles.put(chip_at, icon);
                        }
                        if !self.three_row {
                            self.tiles.fill(at + 4, 2, self.layout.slot_blank);
                            at += 6;
                        }
                    } else if crate::lookups::button(a, v.buttons, &v.b.content, button, problems).is_some()
                        && let Some(look) = v.button_look(button)
                    {
                        let name = v.b.content.defs.button(button).name.clone();
                        let set = look.set(state, !v.screen.selection().is_empty());
                        match look.pack.place {
                            // (At its own place: EXE4's UNITE button.)
                            Some(p) => {
                                self.placed_button(look.pack, p, set);
                                let n = look.pack.width as usize * look.pack.height as usize;
                                self.buttons_laid.push((p.first_tile, n, name, set));
                                self.buttons.push((p.first_tile, n));
                            }
                            // (The slots after it start past its tiles; the
                            // special slot is the last.)
                            None => {
                                self.tiles.put_part(chip_at, &look.pack.tiles, set * look.count, look.count);
                                self.buttons_laid.push((chip_at, look.count, name, set));
                                self.buttons.push((chip_at, look.count));
                                if !self.three_row {
                                    at += look.count as u16;
                                }
                            }
                        }
                    }
                }
                SlotKind::Empty => {
                    self.tiles.put(chip_at, &a.empty_icon);
                    self.empty_icon_at(s);
                    if !self.three_row {
                        self.empty_slot_code(a, at + 4);
                        at += 6;
                    }
                }
                // (The special slot's button's hidden look, if it has one;
                // else the window's fill, as a hidden slot's.)
                SlotKind::Hidden if s as u8 == SPECIAL_SLOT => match v.hidden_special() {
                    Some((b, set, name)) => {
                        let n = b.width as usize * b.height as usize;
                        match b.place {
                            Some(p) => {
                                self.placed_button(b, p, set);
                                self.buttons_laid.push((p.first_tile, n, name, set));
                                self.buttons.push((p.first_tile, n));
                            }
                            None => {
                                self.tiles.put_part(at, &b.tiles, n * set, n);
                                self.buttons_laid.push((at, n, name, set));
                                self.buttons.push((at, n));
                            }
                        }
                    }
                    None if !self.three_row => self.tiles.fill(at, 6, self.layout.slot_blank),
                    None => {}
                },
                SlotKind::Hidden => {
                    if self.three_row {
                        self.tiles.fill(chip_at, 4, self.layout.slot_blank);
                    } else {
                        self.tiles.fill(at, 6, self.layout.slot_blank);
                        at += 6;
                    }
                }
            }
        }
        // The icons' palettes (the 2x2 icon cells of all chip slots).
        for s in (0..slot_count).filter(|&s| is_chip_slot(s, self.three_row)) {
            let slot = v.screen.slots[s];
            // (The empty icon in the game's graphics' palette for it: EXE4's 9.)
            let empty = self.layout.empty_palette.unwrap_or(11);
            let palette = match slot.kind {
                SlotKind::Empty => empty,
                SlotKind::Chip { .. } | SlotKind::Offered(_) if slot.state == SlotState::Unavailable => 12,
                SlotKind::Chip { .. } | SlotKind::Offered(_) if v.screen.look.slot_picked[s] => empty,
                SlotKind::Chip { .. } | SlotKind::Offered(_) => 11,
                SlotKind::Ok => continue,
                // (A button's chip: a chip's, 0x08024200.)
                SlotKind::Button { .. } if slot.face.is_some() => {
                    if slot.state == SlotState::Unavailable {
                        12
                    } else {
                        11
                    }
                }
                _ => 9,
            };
            let (x, y) = slot_cell_in_row(s, self.three_row, self.slot_row);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                self.map[(y + dy) * COLUMNS + x + dx].palette = palette;
            }
        }
    }

    fn empty_slot_code(&mut self, a: &CustomScreen, at: u16) {
        self.tiles.put_part(at, &a.slot_codes, 2 * EMPTY_SLOT_CODE as usize, 2);
        self.blank_plates.push(at);
    }

    /// Slot `s`'s icon cells (the chip slots': `slots`' palettes'),
    /// where its empty box was laid.
    fn empty_icon_at(&mut self, s: usize) {
        if is_chip_slot(s, self.three_row) {
            self.empty_icons.push(slot_cell_in_row(s, self.three_row, self.slot_row));
        }
    }

    /// The window's parts that read, each the box of its cells on the
    /// screen as the window is at `place` (a block of `seat::Mirror`, moved
    /// whole where the window is mirrored): the chip window (its runs, the
    /// layout's tiles from the name's to the slots', with the box they are
    /// drawn in: its rows and a row about them (none under it where a
    /// label stands there), the window's columns but
    /// its edge's before the picked column's, moved as the box, which is in
    /// the middle of those columns, mirrors), or the form list's bars in
    /// its place (EXE6's Cross window: its Crosses' faces and names upright
    /// as the chip window's picture and name, in the box about them, which
    /// mirrors), the hand (the slots' cells),
    /// the buttons, OK (the cells its cursor's corners go about), the
    /// labels (their letters' columns, where the graphics say them: EXE6's
    /// CROSSSELECT tab's cells hold its arrow too, which mirrors), the
    /// picked column's icons and the screen's own emblem. A part within one
    /// before it goes with that one. Each part but the labels and the chip
    /// window goes where what it draws mirrors (`ink`), as the frame about
    /// it, mirrored pixel by pixel, has it.
    fn upright(&self, assets: &CustomScreen, place: Placement) -> Vec<crate::seat::Block> {
        let l = &self.layout;
        // (Where the cells are as the window slides: its columns past the
        // screen's left edge left of it, not wrapped as the layer wraps
        // them, which the screen shows only once they are in.)
        let rect = |[c0, r0, c1, r1]: [usize; 4]| Rect::new(8 * c0 as i32 - place.scroll as i32, 8 * r0 as i32, 8 * (c1 - c0) as i32, 8 * (r1 - r0) as i32);
        let mut out: Vec<crate::seat::Block> = Vec::new();
        let tiles_box = |tiles: std::ops::Range<u16>| self.block(tiles).map(|b| [b.col, b.row, b.col + b.w, b.row + b.h]);
        // (A part laid in its cells with a margin of the frame about it is
        // the box of what it draws, `ink`, which goes where its pixels
        // mirror; the margin is the frame's, mirrored pixel by pixel.)
        let inked = |cells: [usize; 4]| {
            let r = rect(cells);
            crate::seat::Block::whole(self.ink(cells).map_or(r, |[a, b]| Rect::new(r.x + a, r.y, b - a, r.h)))
        };
        let chip_window_block = || -> Option<crate::seat::Block> {
            let (cols, r0, r1) = if l.name < l.slots {
                let [_, r0, _, r1] = tiles_box(l.name..l.slots)?;
                (None, r0, r1)
            } else {
                // EXE2/EXE3 lay out element/digits before `l.slots` and code/name/art after it, so `l.name..l.slots` is empty.
                // Their 8-column chip card (`cols 1..9`, borders in `col 0` and `col 9`) is left of the `col 10` panel margin
                // rather than centered in `0..column_columns[0]`, so only `c0..c1` moves upright while `col 0`/`col 9`/`col 10`
                // mirror symmetrically around `x = 162..238` to match row 12's bottom card border.
                let ranges = [
                    l.name..l.name.saturating_add(2 * NAME_CELLS as u16),
                    l.art..l.art.saturating_add(self.picture_tiles),
                    l.code..l.code.saturating_add(2),
                    l.element..l.element.saturating_add(4),
                    l.digits..l.digits.saturating_add(6),
                ];
                let (mut c0, mut r0, mut c1, mut r1) = (usize::MAX, usize::MAX, 0usize, 0usize);
                for range in ranges {
                    if let Some([a0, b0, a1, b1]) = tiles_box(range) {
                        c0 = c0.min(a0);
                        r0 = r0.min(b0);
                        c1 = c1.max(a1);
                        r1 = r1.max(b1);
                    }
                }
                if !(c0 < c1 && r0 < r1) {
                    return None;
                }
                (Some([c0, c1]), r0, r1)
            };
            // (The row under it, but where a label stands there: EXE6's
            // CROSSSELECT tab, whose arrow mirrors with the frame. On taller
            // screens whose CHIP SELECT capsule spans two rows above `slot_row`
            // (OSS rows 13..15), extend to `slot_row` so both rows stay upright.)
            let labelled = assets.labels.iter().filter_map(|label| tiles_box(label.first..label.last + 1)).any(|[_, row, _, _]| row == r1);
            let bottom = if labelled {
                r1
            } else if self.rows > ROWS && self.slot_row > r1 {
                self.slot_row
            } else {
                r1 + 1
            };
            let (r0, r1) = (r0.saturating_sub(1), bottom.min(self.rows));
            Some(match cols {
                Some([c0, c1]) => crate::seat::Block::whole(rect([c0, r0, c1, r1])),
                None => {
                    let right = l.column_columns[0] as usize;
                    crate::seat::Block { area: rect([1, r0, right, r1]), frame: rect([0, r0, right, r1]) }
                }
            })
        };
        if self.form_list.is_some() {
            let [x0, y0] = l.form_names_at.map(usize::from);
            let bars = [x0, y0, x0 + CustomScreen::FORM_NAME_COLUMNS, y0 + 2 * saito_battle::custom::screen::FORM_LIST_ENTRIES];
            out.push(inked(bars));
        } else if let Some(block) = chip_window_block() {
            out.push(block);
        }
        let mut boxes: Vec<crate::seat::Block> = Vec::new();
        let (x0, y0) = slot_cell_in_row(0, self.three_row, self.slot_row);
        let last_slot = if self.three_row { saito_battle::custom::screen::MAX_SLOTS - 1 } else { HAND_SLOTS - 1 };
        let (x1, y1) = slot_cell_in_row(last_slot, self.three_row, self.slot_row);
        let slot_h = if self.three_row { 2 } else { 3 };
        boxes.push(crate::seat::Block::whole(rect([x0, y0, x1 + 2, y1 + slot_h])));
        boxes.extend(self.buttons.iter().filter_map(|&(first, n)| tiles_box(first..first + n as u16)).map(inked));
        boxes.push(inked(cursor_cells(&l.ok_cursor)));
        for (k, label) in assets.labels.iter().enumerate() {
            let Some(cells) = tiles_box(label.first..label.last + 1) else { continue };
            let r = rect(cells);
            boxes.push(crate::seat::Block::whole(match assets.letters.labels.get(k).and_then(Option::as_ref) {
                Some(found) if cells[3] - cells[1] == 1 => {
                    let [from, to] = found.letters.span.map(i32::from);
                    Rect::new(r.x + from, r.y, to - from, r.h)
                }
                _ => r,
            }));
        }
        boxes.extend(tiles_box(l.column_icons..l.column_icons + 4 * 5).map(inked));
        if let Some(e) = &assets.window_emblem {
            boxes.push(inked([e.x as usize, e.y as usize, e.x as usize + e.width as usize, e.y as usize + e.height as usize]));
        }
        for b in boxes {
            let (mx, my) = (b.area.x + b.area.w / 2, b.area.y + b.area.h / 2);
            if !out.iter().any(|o| (o.area.x..o.area.x + o.area.w).contains(&mx) && (o.area.y..o.area.y + o.area.h).contains(&my)) {
                out.push(b);
            }
        }
        out
    }

    /// The color the window's map draws at pixel (x, y) of the window (none:
    /// a clear pixel).
    fn color_at(&self, x: usize, y: usize) -> Option<u16> {
        let e = self.map[(y / 8) * COLUMNS + x / 8];
        let (tx, ty) = (if e.hflip { 7 - x % 8 } else { x % 8 }, if e.vflip { 7 - y % 8 } else { y % 8 });
        let index = self.tiles.tile(e.tile)[ty * 8 + tx];
        (index != 0).then(|| self.palettes[e.palette as usize & 15][index as usize])
    }

    /// What the window's map draws in cells `[c0, r0, c1, r1]` (the first
    /// column and row, one past the last): its columns but those at either
    /// side that only carry on what is above or below the cells (one color
    /// top to bottom, the pixel's over or under them: the ground they are
    /// laid on, a line of the frame through them), as pixels from the cells'
    /// left; none where all do. A part laid in its cells with a margin of
    /// the frame (OK's cells about it, 1 pixel to its left and none to its
    /// right; EXE6's Beast Out button's, with the picked column's edge) is
    /// the box of what it draws.
    fn ink(&self, [c0, r0, c1, r1]: [usize; 4]) -> Option<[i32; 2]> {
        let (rows, x0, x1) = (8 * r0..8 * r1.min(self.rows), 8 * c0, 8 * c1.min(COLUMNS));
        let about = [rows.start.checked_sub(1), Some(rows.end).filter(|&y| y < 8 * self.rows)];
        let margin = |x: usize| {
            let c = self.color_at(x, rows.start);
            rows.clone().all(|y| self.color_at(x, y) == c) && about.iter().flatten().any(|&y| self.color_at(x, y) == c)
        };
        let a = (x0..x1).find(|&x| !margin(x))?;
        let b = (x0..x1).rev().find(|&x| !margin(x))? + 1;
        Some([(a - x0) as i32, (b - x0) as i32])
    }

    /// The picked chips' column: the icons the screen copied in
    /// (`sub_80281D4`), and the cells' frames (`sub_8029CD4`).
    fn column(&mut self, v: &View, problems: &mut Problems) {
        let a = v.assets;
        let picks = v.screen.selection();
        for i in 0..5usize {
            let at = self.layout.column_icons + 4 * i as u16;
            let icon = match v.screen.look.column[i] {
                Some(c) => v.icon(c, problems).map(|t| (t, 0)),
                // The offered form, given for a chip: its icon (EXE5's
                // soul's, 0x0802341C).
                None if picks.get(i) == Some(&SPECIAL_SLOT) => offered_icon(v),
                None => None,
            };
            if icon.is_none() {
                self.empty_icons.push((self.layout.column_columns[0] as usize + 1, self.layout.column_row as usize + 2 * i));
            }
            let (tiles, first) = icon.unwrap_or((a.empty_column_icon.as_ref().unwrap_or(&a.empty_icon), 0));
            self.tiles.put_part(at, tiles, first, 4);
            let filled = (i < picks.len() || v.screen.look.column_kept == Some(i as u8)) as u16;
            let tile = self.layout.column_cells + 2 * filled;
            let [left, right] = self.layout.column_columns.map(usize::from);
            let row = self.layout.column_row as usize + 2 * i;
            let mirror = a.column_cells.len() < 8;
            let right_tile = if mirror { tile } else { tile + 4 };
            for (x, tile, hflip) in [(left, tile, false), (right, right_tile, mirror)] {
                self.map[row * COLUMNS + x] = MapEntry { tile, hflip, vflip: false, palette: 9 };
                self.map[(row + 1) * COLUMNS + x] = MapEntry { tile: tile + 1, hflip, vflip: false, palette: 9 };
            }
            // (An empty cell's icon in the empty icon's palette, where the
            // pack has one: EXE4's 0x0801FB6E.)
            if let Some(p) = self.layout.empty_palette.filter(|_| filled == 0) {
                for (x, y) in [(left + 1, row), (left + 2, row), (left + 1, row + 1), (left + 2, row + 1)] {
                    self.map[y * COLUMNS + x].palette = p;
                }
            }
        }
    }

    /// Draw window columns `from..to` on the layer, scrolled (but the cells
    /// drawn as shapes: `shape_frames`).
    fn draw(&self, layer: &mut Layer, place: Placement) {
        self.draw_where(layer, place, 0, |_, _| true);
    }

    /// [`draw`](Self::draw) `dy` pixels down, only the pixels whose places
    /// on the screen `keep` keeps.
    fn draw_where(&self, layer: &mut Layer, place: Placement, dy: i32, keep: impl Fn(i32, i32) -> bool) {
        for y in 0..self.rows {
            for x in place.from..place.to {
                if self.drawn_cells[y * COLUMNS + x] {
                    continue;
                }
                let e = self.map[y * COLUMNS + x];
                let Some(px) = screen_x(x as i32, place.scroll) else { continue };
                let past_ranged = e.palette & 15 >= 14;
                layer.draw_tile_where(self.tiles.tile(e.tile), &self.palettes[e.palette as usize & 15], past_ranged, px, 8 * y as i32 + dy, e.hflip, e.vflip, &keep);
            }
        }
    }

    /// The chip window's picture, where it shows, as a known difference.
    fn known_picture(&self, place: Placement, why: &'static str, problems: &mut Problems) {
        self.known_tiles(place, self.art_tiles(), why, problems);
    }

    /// The icons of the other version's chips (`lookups::other_versions_icon`)
    /// in the slots and the picked chips' column, where they show, as known
    /// differences.
    fn known_icons(&self, v: &View, place: Placement, problems: &mut Problems) {
        let other = |c: FolderChip| crate::lookups::other_versions_icon(&v.graphics, v.b, c.id);
        for s in (0..v.screen.slots.len()).filter(|&s| is_chip_slot(s, self.three_row)) {
            let slot = v.screen.slots[s];
            let shown = matches!(slot.kind, SlotKind::Chip { .. } | SlotKind::Offered(_)) && !v.screen.look.slot_picked[s];
            if shown && v.screen.look.slot_chips[s].is_some_and(other) {
                // (The slot's 2x2 icon cells: `slots`.)
                let (cx, cy) = slot_cell_in_row(s, self.three_row, self.slot_row);
                let first = self.map[cy * COLUMNS + cx].tile;
                self.known_tiles(place, first..first + 4, crate::lookups::OTHER_VERSIONS_ART, problems);
            }
        }
        for i in 0..5usize {
            if v.screen.look.column[i].is_some_and(other) {
                let first = self.layout.column_icons + 4 * i as u16;
                self.known_tiles(place, first..first + 4, crate::lookups::OTHER_VERSIONS_ART, problems);
            }
        }
    }

    /// The chips' icons in the slots and the picked chips' column, where
    /// they show, marked for the caller that asks for a chip's
    /// (`lookups::chip_icon_mark`).
    fn mark_icons(&self, v: &View, place: Placement, problems: &mut Problems) {
        if problems.marking.is_empty() {
            return;
        }
        let mut cells: Vec<(u16, String)> = Vec::new();
        for s in (0..v.screen.slots.len()).filter(|&s| is_chip_slot(s, self.three_row)) {
            let slot = v.screen.slots[s];
            let shown = matches!(slot.kind, SlotKind::Chip { .. } | SlotKind::Offered(_)) && !v.screen.look.slot_picked[s];
            if let (true, Some(c)) = (shown, v.screen.look.slot_chips[s]) {
                // (The slot's 2x2 icon cells: `slots`.)
                let (cx, cy) = slot_cell_in_row(s, self.three_row, self.slot_row);
                cells.push((self.map[cy * COLUMNS + cx].tile, crate::lookups::chip_icon_mark(&v.b.content, c.id)));
            }
        }
        for i in 0..5usize {
            if let Some(c) = v.screen.look.column[i] {
                cells.push((self.layout.column_icons + 4 * i as u16, crate::lookups::chip_icon_mark(&v.b.content, c.id)));
            }
        }
        for (first, what) in cells {
            if problems.wants(&what)
                && let Some(rect) = self.tiles_rect(place, first..first + 4)
            {
                problems.mark(rect, what);
            }
        }
    }

    /// The window's cells that show `tiles` of its block, where they show,
    /// as a known difference.
    fn known_tiles(&self, place: Placement, tiles: std::ops::Range<u16>, why: &'static str, problems: &mut Problems) {
        if let Some([x0, y0, x1, y1]) = self.tiles_rect(place, tiles) {
            problems.known(x0, y0, x1 - x0, y1 - y0, why);
        }
    }

    /// Where the window's cells that show `tiles` of its block are, on the
    /// screen (none: none shows).
    /// The rectangles of the layer's cells on screen that `drawn` picks
    /// (by their map entry), a run of neighbors in a row each.
    fn cells_rects(&self, place: Placement, drawn: impl Fn(&MapEntry) -> bool) -> Vec<[i32; 4]> {
        let mut out = Vec::new();
        for y in 0..self.rows {
            let mut run: Option<[i32; 4]> = None;
            for x in place.from..place.to {
                let px = screen_x(x as i32, place.scroll).filter(|_| drawn(&self.map[y * COLUMNS + x]));
                match (px, run.as_mut()) {
                    (Some(px), Some(r)) if r[2] == px => r[2] = px + 8,
                    (Some(px), _) => {
                        out.extend(run.take());
                        run = Some([px, 8 * y as i32, px + 8, 8 * y as i32 + 8]);
                    }
                    (None, _) => out.extend(run.take()),
                }
            }
            out.extend(run);
        }
        out.into_iter()
            .map(|[x0, y0, x1, y1]| [x0.max(0), y0, x1.min(240), y1])
            .filter(|r| r[0] < r[2])
            .collect()
    }

    fn tiles_rect(&self, place: Placement, tiles: std::ops::Range<u16>) -> Option<[i32; 4]> {
        let mut rect: Option<[i32; 4]> = None;
        for y in 0..self.rows {
            for x in place.from..place.to {
                if !tiles.contains(&self.map[y * COLUMNS + x].tile) {
                    continue;
                }
                let Some(px) = screen_x(x as i32, place.scroll) else { continue };
                let py = 8 * y as i32;
                rect = Some(match rect {
                    None => [px, py, px + 8, py + 8],
                    Some(r) => [r[0].min(px), r[1].min(py), r[2].max(px + 8), r[3].max(py + 8)],
                });
            }
        }
        let [x0, y0, x1, y1] = rect?;
        let (x0, x1) = (x0.max(0), x1.min(240));
        (x0 < x1).then_some([x0, y0, x1, y1])
    }

    /// Draw a tile of the layer's character block at a cell of the layer.
    fn cell(&self, layer: &mut Layer, e: MapEntry, col: i32, row: i32, scroll: u32) {
        if let Some(px) = screen_x(col, scroll) {
            let past_ranged = e.palette & 15 >= 14;
            layer.draw_tile_past(self.tiles.tile(e.tile), &self.palettes[e.palette as usize & 15], past_ranged, px, 8 * row, e.hflip, e.vflip);
        }
    }

    /// The chip window's name on the text layer (the sharp text): over the
    /// name's cells where the window's map puts them, in their palette's
    /// dialogue ink (when `name_uses_dialogue_font`) or colors from 8
    /// (`NAME_SHIFT`), cut to the window's columns on the layer.
    fn name_item(&self, hud: &Hud, text: &mut TextSink, place: Placement) {
        let Some((name, cells)) = &self.name else { return };
        let Some(i) = self.map.iter().position(|e| e.tile == self.layout.name) else { return };
        let (col, row) = (i % COLUMNS, i / COLUMNS);
        let palette = &self.palettes[self.map[i].palette as usize & 15];
        // The cells the window shows, and where: the string sits where its
        // last shown cell puts it (sliding in, its first cells are still
        // past the screen's left edge, which the layer wraps to its right).
        let shown: Vec<(usize, i32)> =
            (col..col + cells).filter(|c| (place.from..place.to).contains(c)).filter_map(|c| Some((c, screen_x(c as i32, place.scroll)?))).collect();
        let Some(&(last, last_x)) = shown.last() else { return };
        let x = last_x - 8 * (last - col) as i32;
        let along: Vec<i32> = shown.iter().filter(|&&(c, px)| px == x + 8 * (c - col) as i32).map(|&(_, px)| px).collect();
        let (Some(&x0), Some(&x1)) = (along.first(), along.last()) else { return };
        let rect = Rect::new(x, 8 * row as i32, 8 * *cells as i32, 16);
        let item = if self.layout.name_uses_dialogue_font {
            let ink = palette[hud.dialogue_font.ink() as usize & 15];
            TextItem::new(name.as_str(), Role::FittedDialogue, rect, ink, None)
        } else {
            let shift = NAME_SHIFT as usize;
            fonts::cell_item(hud, name.as_str(), Role::FittedCell, rect, palette[1 + shift], palette[2 + shift])
        };
        let clip = Rect::new(x0, 0, x1 + 8 - x0, (8 * self.rows) as i32);
        let past_ranged = self.map[i].palette & 15 >= 14;
        text.push(Plane::Hud, TextItem { clip, past_ranged, ..item });
    }

    /// Where columns `col..col + cells` of the window are on the screen: the
    /// first's place (sliding in, past the screen's left edge, which the
    /// layer wraps to its right), and a clip to those it shows.
    fn columns_at(&self, col: usize, cells: usize, place: Placement) -> Option<(i32, Rect)> {
        Self::columns_at_place_height(col, cells, place, (8 * self.rows) as i32)
    }

    /// [`columns_at`](Self::columns_at) of any 20-row window.
    fn columns_at_place(col: usize, cells: usize, place: Placement) -> Option<(i32, Rect)> {
        Self::columns_at_place_height(col, cells, place, crate::compose::HEIGHT as i32)
    }

    fn columns_at_place_height(col: usize, cells: usize, place: Placement, height: i32) -> Option<(i32, Rect)> {
        let shown: Vec<(usize, i32)> =
            (col..col + cells).filter(|c| (place.from..place.to).contains(c)).filter_map(|c| Some((c, screen_x(c as i32, place.scroll)?))).collect();
        let &(last, last_x) = shown.last()?;
        let x = last_x - 8 * (last - col) as i32;
        let along: Vec<i32> = shown.iter().filter(|&&(c, px)| px == x + 8 * (c - col) as i32).map(|&(_, px)| px).collect();
        let (&x0, &x1) = (along.first()?, along.last()?);
        Some((x, Rect::new(x0, 0, x1 + 8 - x0, height)))
    }

    /// The window's cells that show `tiles` of its block (a picture, the
    /// damage's digits), where the map puts them.
    fn block(&self, tiles: std::ops::Range<u16>) -> Option<Block> {
        let cells: Vec<(usize, usize, MapEntry)> =
            self.map.iter().enumerate().filter(|(_, e)| tiles.contains(&e.tile)).map(|(i, e)| (i % COLUMNS, i / COLUMNS, *e)).collect();
        let (col, row) = (cells.iter().map(|c| c.0).min()?, cells.iter().map(|c| c.1).min()?);
        let w = cells.iter().map(|c| c.0).max()? + 1 - col;
        let h = cells.iter().map(|c| c.1).max()? + 1 - row;
        let palette = cells[0].2.palette;
        Some(Block { col, row, w, h, palette })
    }

    /// With the sharp HUD, the chip window's lettered picture's words
    /// (`help`), if the strings have them for its title and its words and
    /// the lettering font draws them: each line of the picture (`lettering::
    /// lines`) the words' line in its place and its color, the title's
    /// bold and narrowed as the game's display letters, and the picture's
    /// letters taken off its tiles, each pixel its panel's or its frame's
    /// color, as the window fills a blank name cell with its own. The
    /// picture stays where the lines don't match the words'.
    fn letter_help(&mut self, v: &View, text: &TextSink, problems: &mut Problems) {
        let Some((key, letters)) = self.help.clone() else { return };
        let line = |part: &str| text.strings.lettering(&v.b.content, &format!("{key}.{part}"));
        let (Some(title), Some(words)) = (line("title"), line("words")) else { return };
        let what = || format!("the chip window's picture {key:?}");
        if !text.lettering_in(&format!("{title}\n{words}"), LetteringFont::Display, what, problems) {
            return;
        }
        let Some(found) = crate::lookups::letters(letters.as_ref(), what, problems) else { return };
        let Some(block) = self.block(self.art_tiles()) else { return };
        let palette = self.palettes[block.palette as usize & 15];
        let wanted: Vec<(&str, bool)> = title.lines().map(|l| (l, true)).chain(words.lines().map(|l| (l, false))).collect();
        if found.lines.len() != wanted.len() {
            problems.note(format!("{}: {} lines of letters, its words {}, so it stays a picture", what(), found.lines.len(), wanted.len()));
            return;
        }
        // (Its tiles with the letters taken off: its panel's or its
        // frame's color where they were.)
        self.tiles.put(self.layout.art, &found.blank);
        // (Drawn as shapes where the game's graphics have its drawing: the language's
        // own, else the game's.)
        if text.draws_shapes() {
            let name = key.trim_start_matches("pictures.");
            let own = format!("{name}-{}", v.hud.language());
            let find = |n: &str| v.assets.shapes.pictures.iter().find(|(k, _)| k == n).map(|(_, d)| d);
            if let Some(d) = find(&own).or_else(|| find(name)).filter(|d| [8 * block.w, 8 * block.h] == [d.size[0] as usize, d.size[1] as usize]) {
                let drawn = crate::shapes::drawn(d, |_, c| palette[c as usize & 15], (false, false), None);
                self.shapes.push((block.col, block.row, block.w, crate::shapes::item(drawn, (0, 0), (8 * block.w as i32, 8 * block.h as i32))));
                for c in block.col..block.col + block.w {
                    for r in block.row..block.row + block.h {
                        self.drawn_cells[r * COLUMNS + c] = true;
                    }
                }
            }
        }
        // The short Chinese lines share the card center. The original
        // English and Japanese spans can be off-center and a pixel apart.
        // On the wide OK card (EXE2/3), "a chip!" also has taller
        // capitals than "Choose". Both translated rows need the same cap.
        let wide_ok = key == "pictures.ok" && self.picture_tiles as usize == CustomScreen::WIDE_PICTURE_TILES;
        let centered_body = text.strings.language().is_some_and(|l| l.starts_with("zh"))
            && (wide_ok || matches!(v.b.content.rules().custom_screen.add_mode, saito_battle::content::AddMode::TemporaryExpand { .. }));
        let title_lines = title.lines().count();
        let body_lines = found.lines.len() - title_lines;
        // The bottom rule on EXE1's two OK cards sits one pixel below
        // ADD's. Keep the same gap from that rule to the first line.
        let body_top = match key.as_str() {
            "pictures.ok" | "pictures.ok-picked" if self.three_row => 30,
            _ if body_lines == 3 => 25,
            _ => 29,
        };
        self.help_lines = found
            .lines
            .iter()
            .zip(wanted)
            .enumerate()
            .map(|(i, (line, (words, title)))| {
                let (top, baseline, left, width) = if centered_body && !title {
                    let row = (i - title_lines) as i32;
                    let top = body_top + row * if body_lines == 3 { 10 } else { 12 };
                    (top, top + 7, 4, block.w as i32 * 8 - 8)
                } else {
                    (line.top as i32, line.baseline as i32, line.span[0] as i32, line.span[1] as i32 - line.span[0] as i32)
                };
                let cap = (baseline - top).clamp(1, 16) as u8;
                let lettering = if title { Lettering::wide(0, cap) } else { Lettering { weight: HELP_WEIGHT, ..Lettering::wide(0, cap) } };
                let rect = Rect::new(left, top, width, cap as i32 + 2);
                let color = palette[line.color as usize & 15] & 0x7FFF;
                TextItem { align: Align::Center, ..TextItem::new(words, Role::Lettering(lettering), rect, color, None) }
            })
            .collect();
    }

    /// The help picture's lines (`letter_help`) where the window shows them.
    fn help_items(&self, text: &mut TextSink, place: Placement) {
        if self.help_lines.is_empty() {
            return;
        }
        let Some(block) = self.block(self.art_tiles()) else { return };
        let Some((x, clip)) = self.columns_at(block.col, block.w, place) else { return };
        let past_ranged = block.palette & 15 >= 14;
        for item in &self.help_lines {
            let rect = item.rect.offset(x, 8 * block.row as i32);
            text.push(Plane::Hud, TextItem { rect, clip, past_ranged, ..item.clone() });
        }
    }

    /// The Legacy Collection HD chip artwork overlaid on the chip picture box when enabled and present.
    fn hd_art_item(&self, text: &mut TextSink, place: Placement) {
        let Some(img) = &self.hd_art else { return };
        let Some(block) = self.block(self.art_tiles()) else { return };
        let Some((x, clip)) = self.columns_at(block.col, block.w, place) else { return };
        let past_ranged = block.palette & 15 >= 14;
        let rect = Rect::new(x, 8 * block.row as i32, 8 * block.w as i32, 8 * block.h as i32);
        text.push(Plane::Hud, TextItem { clip, past_ranged, ..TextItem::raster(img.clone(), rect) });
    }

    /// The Legacy Collection HD element icon overlaid on the 16×16 element box when enabled and present.
    fn hd_element_item(&self, text: &mut TextSink, place: Placement) {
        let Some(img) = &self.hd_element else { return };
        let Some(block) = self.block(self.layout.element..self.layout.element + 4) else { return };
        let Some((x, clip)) = self.columns_at(block.col, block.w, place) else { return };
        let past_ranged = block.palette & 15 >= 14;
        let rect = Rect::new(x, 8 * block.row as i32, 8 * block.w as i32, 8 * block.h as i32);
        text.push(Plane::Hud, TextItem { clip, past_ranged, ..TextItem::raster(img.clone(), rect) });
    }

    /// EXE6 Legacy Collection HD Cross-selection bars overlaid on the 72×16 Cross bar slots.
    fn hd_form_name_items(&self, text: &mut TextSink, place: Placement) {
        for (first, img) in &self.hd_form_names {
            let Some(block) = self.block(*first..*first + FORM_NAME_TILES as u16) else { continue };
            let Some((x, clip)) = self.columns_at(block.col, block.w, place) else { continue };
            let past_ranged = block.palette & 15 >= 14;
            let rect = Rect::new(x, 8 * block.row as i32, 8 * block.w as i32, 8 * block.h as i32);
            text.push(Plane::Hud, TextItem { clip, past_ranged, ..TextItem::raster(img.clone(), rect) });
        }
    }

    /// The damage's digits in the numbers' font (the sharp HUD's:
    /// `damage`), in their glyphs' look, laid as every number is
    /// (`numbers::laid`), ending where the original's last digit does.
    fn damage_item(&self, v: &View, text: &mut TextSink, place: Placement) {
        let Some(words) = &self.damage else { return };
        let Some(block) = self.block(self.layout.digits..self.layout.digits + 6) else { return };
        let Some((x, clip)) = self.columns_at(block.col, block.w, place) else { return };
        let Some(digits) = v.assets.letters.digits.as_ref() else { return };
        let set = crate::numbers::NumberSet::of(digits, &self.palettes[block.palette as usize & 15]);
        let end = crate::numbers::picture_span(&set, x + 8 * block.w as i32 - crate::numbers::CELL, 1).1;
        let Some((items, _)) = crate::numbers::laid(text, &[(words.clone(), &set)], 8 * block.row as i32, crate::numbers::Anchor::Right(end)) else { return };
        let past_ranged = block.palette & 15 >= 14;
        for item in items {
            text.push(Plane::Hud, TextItem { clip, past_ranged, ..item });
        }
    }
}

/// Where words stand in their box, as the picture's letters stand in theirs.
pub(crate) fn align_of(a: saito_assets::letters::TextAlign) -> Align {
    match a {
        saito_assets::letters::TextAlign::Left => Align::Left,
        saito_assets::letters::TextAlign::Center => Align::Center,
        saito_assets::letters::TextAlign::Right => Align::Right,
    }
}

/// A chip code's letter: A to Z, then `*` (none for the special codes past
/// it).
/// Pick the slot-code vector font matching the ROM's extracted glyph widths:
/// slim 4x5 1px-stroke letters (median width <= 5, e.g. EXE2) use
/// `Face::ThinSlotCodes`, while bold 6x5 2px-stroke letters (EXE3-EXE6) use
/// `Face::SlotCodes`.
fn slot_code_face(set: &saito_assets::letters::GlyphLetters) -> crate::numbers::Face {
    let mut widths: Vec<u8> = set.glyphs.iter().flatten().map(|g| g.face[2]).collect();
    if widths.is_empty() {
        return crate::numbers::Face::SlotCodes;
    }
    widths.sort_unstable();
    if widths[widths.len() / 2] <= 5 {
        crate::numbers::Face::ThinSlotCodes
    } else {
        crate::numbers::Face::SlotCodes
    }
}

fn code_letter(code: u8) -> Option<char> {
    match code {
        0..26 => Some(char::from(b'A' + code)),
        26 => Some('*'),
        _ => None,
    }
}

/// The font of the form list's names (EXE6's Crosses'), in both languages,
/// and its weight.
pub(crate) const CROSS_NAME_FONT: LetteringFont = LetteringFont::Text;
const CROSS_NAME_WEIGHT: u16 = 900;

/// The weight of the help pictures' words (their title's is the display
/// lettering's): the game's small letters are thin.
const HELP_WEIGHT: u16 = 500;

/// Cells of the window's map that show a block of its tiles: their first
/// column and row, how many columns and rows they span, and their palette
/// (the first's).
struct Block {
    col: usize,
    row: usize,
    w: usize,
    h: usize,
    palette: u8,
}

/// Where a column of the 256-pixel layer is on the screen, scrolled, as a
/// signed place (past the left edge is negative).
fn layer_x(col: i32, scroll: u32) -> i32 {
    let px = (8 * col - scroll as i32).rem_euclid(256);
    if px >= 240 { px - 256 } else { px }
}

/// Where a column of the 256-pixel layer shows, scrolled: what scrolls off
/// the left comes back on the right, past the screen's edge.
fn screen_x(col: i32, scroll: u32) -> Option<i32> {
    let px = (8 * col - scroll as i32).rem_euclid(256);
    match px {
        248.. => Some(px - 256),
        240.. => None,
        _ => Some(px),
    }
}

/// The enemy names (`sub_801E574` renders them, HUD task 13 shows them):
/// on the round's first screen, once the window is in, until it slides out
/// or hides. Each name's 9 cells of the 8x16 font on BG0 end at column 30,
/// on a bar on the HUD layer (`sub_801E4F4`: its slanted end, then a cell
/// a glyph).
fn names_shown(b: &Battle, s: &Screen, layer: Option<&ScreenLayer>) -> bool {
    b.round.turn == 1
        && layer.and_then(|l| l.hidden()) != Some(HiddenStage::Waiting)
        && !matches!(s.phase, Phase::Opening { .. } | Phase::Closing { tick: 1.. } | Phase::ProgramAdvance { .. } | Phase::Sending { .. })
}

/// Truncate a player ID so it fits inside `max_cells * 8` pixels (leaving room
/// for `Role::Cell`'s 1px right margin so `vfont` never horizontally narrows
/// the glyphs) without colliding with the HP box on the left.
fn fit_player_name(text: &TextSink, raw: &str, max_cells: usize) -> String {
    let max_px = (max_cells * 8) as f32 - 1.0;
    let ellipsis = if text.has_font_for("…") || text.takes("…", Role::Cell) { "…" } else { "..." };
    if let Some(w) = text.fitted_width(raw, Role::Cell, i32::MAX) {
        if w <= max_px {
            return raw.to_string();
        }
        let chars: Vec<char> = raw.chars().collect();
        for keep in (1..chars.len()).rev() {
            let mut candidate: String = chars[..keep].iter().collect();
            candidate.push_str(ellipsis);
            if text.fitted_width(&candidate, Role::Cell, i32::MAX).is_some_and(|cw| cw <= max_px) {
                return candidate;
            }
        }
        let mut fallback: String = chars[..1.min(chars.len())].iter().collect();
        fallback.push_str(ellipsis);
        return fallback;
    }
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() <= max_cells {
        raw.to_string()
    } else {
        let keep = max_cells.saturating_sub(ellipsis.chars().count()).max(1);
        let mut candidate: String = chars[..keep].iter().collect();
        candidate.push_str(ellipsis);
        candidate
    }
}

/// Cells needed for a `Role::Cell` opponent name so `rect.w - margin` fits its
/// natural width without horizontal narrowing.
fn player_name_cells(text: &TextSink, display: &str) -> usize {
    let cells = text
        .fitted_width(display, Role::Cell, i32::MAX)
        .map_or_else(|| display.chars().count(), |w| ((w + 1.0) / 8.0).ceil() as usize);
    cells.clamp(1, ENEMY_NAME_CELLS)
}

/// Whether `text` contains a glyph with a visible descender below the baseline (`g`, `j`, `p`, `q`, `y`,
/// punctuation/Greek/Latin descenders) that needs a taller nameplate strip behind it (`S-313`).
fn has_descender(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(
            c,
            'g' | 'j'
                | 'p'
                | 'q'
                | 'y'
                | ','
                | ';'
                | '_'
                | 'ç'
                | 'Ç'
                | 'ğ'
                | 'ģ'
                | 'į'
                | 'ĵ'
                | 'ķ'
                | 'ļ'
                | 'ņ'
                | 'ŋ'
                | 'ŗ'
                | 'ş'
                | 'Ş'
                | 'ţ'
                | 'Ţ'
                | 'ý'
                | 'ÿ'
                | 'ŷ'
                | 'ą'
                | 'ę'
                | 'ų'
                | 'μ'
                | 'ρ'
                | 'φ'
                | 'χ'
                | 'ψ'
                | 'р'
                | 'у'
                | 'ф'
                | 'ц'
                | 'щ'
                | 'д'
                | '，'
                | '；'
        )
    })
}

/// Cached continuous slanted trapezoid backing bar for EXE5/EXE6 vector opponent names (`S-313`).
/// Keeps the 2:1 left slant where space permits, with `y = 2` top edge (clearing tall ascenders / `i` dots / CJK tops)
/// while fully backing `Role::Cell` text (height `16` normally; stretched to `19` when the display text
/// contains descenders like `g/y/p/j`).
fn fitted_name_bar_drawing(w: u16, h: u16, top_left_halfpx: u16) -> Option<saito_assets::shapes::Drawing> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<(u16, u16, u16), saito_assets::shapes::Drawing>>> = OnceLock::new();
    let key = (w, h, top_left_halfpx);
    let cache = CACHE.get_or_init(Default::default);
    if let Ok(map) = cache.lock()
        && let Some(d) = map.get(&key)
    {
        return Some(d.clone());
    }
    let top_left = top_left_halfpx as f32 * 0.5;
    let slant = (h as f32 - 2.0) * 0.5;
    let bot_left = (top_left - slant).max(0.0);
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {w} {h}\">\
         <polygon points=\"{top_left:.1},2 {w},2 {w},{h} {bot_left:.1},{h}\" fill=\"#292929\" data-color=\"2\"/>\
         </svg>",
        w as u32 * 8,
        h as u32 * 8,
    );
    let drawing = saito_assets::shapes::from_svg(&svg).ok()?;
    if let Ok(mut map) = cache.lock() {
        map.insert(key, drawing.clone());
    }
    Some(drawing)
}

/// Compute `(bar_x, bar_w, bar_h, top_left_halfpx)` for the continuous fitted name bar backing
/// a right-aligned `Role::Cell` label ending at `x = 239` (`S-313`).
fn fitted_name_bar_bounds(text: &TextSink, display: &str, name_col: i32, len: usize) -> (i32, u16, u16, u16) {
    let screen_w = crate::compose::WIDTH as f32;
    let h: u16 = if has_descender(display) { 19 } else { 16 };
    let slant = (h as f32 - 2.0) * 0.5;
    let text_w = text
        .fitted_width(display, Role::Cell, 8 * ENEMY_NAME_CELLS as i32)
        .unwrap_or((8 * len) as f32);
    let text_left = (screen_w - 1.0 - text_w).max((8 * name_col) as f32);
    // The nine name cells start immediately after the shifted HP and emotion windows (S-327).
    // Spend spare width on the 3px padding first, then the slant, keeping both corners in the slot.
    let slot_left = screen_w - (8 * ENEMY_NAME_CELLS) as f32;
    let bar_top_left = (text_left - 3.0).floor().max(slot_left);
    let bar_x = (bar_top_left - slant).floor().max(slot_left) as i32;
    let bar_w = (crate::compose::WIDTH as i32 - bar_x).max(8) as u16;
    let top_left_halfpx = (((bar_top_left - bar_x as f32).max(0.0)) * 2.0).round() as u16;
    (bar_x, bar_w, h, top_left_halfpx)
}

/// Draw the EXE5/EXE6 dark slanted backing bar sized cleanly around a vector `Role::Cell` name (`S-313`),
/// returning `true` when the bar was emitted (or `false` if this game has no `name_bar`).
fn draw_fitted_name_bar(v: &View, text: &mut TextSink, palette: &Palette, display: &str, name_col: i32, len: usize) -> bool {
    if v.assets.name_bar.is_empty() {
        return false;
    }
    let (bar_x, bar_w, bar_h, top_left_halfpx) = fitted_name_bar_bounds(text, display, name_col, len);
    let Some(drawing) = fitted_name_bar_drawing(bar_w, bar_h, top_left_halfpx) else {
        return false;
    };
    let item = crate::shapes::item(
        crate::shapes::drawn(&drawing, |_, c| palette[c as usize & 15], (false, false), None),
        (bar_x, 0),
        (bar_w as i32, bar_h as i32),
    );
    text.push(Plane::Hud, item);
    true
}

fn draw_name_bar(v: &View, w: &Window, hud_layer: &mut Layer, text: &mut TextSink, palette: &Palette, len: usize) {
    if v.assets.name_bar.is_empty() {
        return;
    }
    // The bar: the slanted end, then one cell a glyph (eight at most; a
    // ninth glyph has bar cells from column 21 on, no end). In the enhanced
    // mode drawn as shapes where the game's graphics have its drawings, under the name.
    let bar = |tile: u16| MapEntry { tile, hflip: false, vflip: false, palette: 13 };
    let cells = len.min(8);
    let mut col = 0x1D - cells as i32;
    let drawn = (text.draws_shapes() && v.assets.shapes.name_bar.len() >= 2).then_some(&v.assets.shapes.name_bar);
    let piece = |text: &mut TextSink, d: &saito_assets::shapes::Drawing, col: i32| {
        let item = crate::shapes::item(crate::shapes::drawn(d, |_, c| palette[c as usize & 15], (false, false), None), (layer_x(col, 0), 0), (8, 16));
        text.push(Plane::Hud, item);
    };
    if len < ENEMY_NAME_CELLS {
        match drawn {
            Some(d) => piece(text, &d[0], col),
            None => {
                w.cell(hud_layer, bar(w.layout.name_bar), col, 0, 0);
                w.cell(hud_layer, bar(w.layout.name_bar + 1), col, 1, 0);
            }
        }
        col += 1;
    }
    let n = if len < ENEMY_NAME_CELLS { len } else { ENEMY_NAME_CELLS };
    for k in 0..n as i32 {
        match drawn {
            Some(d) => piece(text, &d[1], col + k),
            None => {
                w.cell(hud_layer, bar(w.layout.name_bar + 2), col + k, 0, 0);
                w.cell(hud_layer, bar(w.layout.name_bar + 3), col + k, 1, 0);
            }
        }
    }
}

/// Returns the names' upright block on the screen when pixel tiles or tile-based
/// bar pieces are drawn (their cells to the right edge, leaving any slanted end
/// cap outside so `Mirror` flips it). When the continuous fitted vector bar is
/// drawn instead, returns `None` so `Mirror` flips the whole bar polygon while
/// keeping the vector text upright at the mirrored corner (`S-410`).
fn draw_names(v: &View, w: &Window, hud_layer: &mut Layer, names_layer: &mut Layer, text: &mut TextSink, problems: &mut Problems, mirrored: bool) -> Option<Rect> {
    let side = (v.side ^ 1) as usize;
    let palette = &w.palettes[13];
    let align = if mirrored { Align::Left } else { Align::Right };
    if text.opponent_name_display() == crate::render::OpponentNameDisplay::PlayerId
        && let Some(raw_player_name) = text.player_name(side)
    {
        if text.takes(raw_player_name, Role::Cell) {
            let display = fit_player_name(text, raw_player_name, ENEMY_NAME_CELLS);
            let len = player_name_cells(text, &display);
            let name_col = 0x1E - len as i32;
            let fitted = (v.assets.shapes.name_bar.len() >= 2 || !v.assets.name_bar.is_empty())
                && draw_fitted_name_bar(v, text, palette, &display, name_col, len);
            if !fitted {
                draw_name_bar(v, w, hud_layer, text, palette, len);
            }
            let item = fonts::cell_item(v.hud, display, Role::Cell, Rect::new(8 * name_col, 0, 8 * len as i32, 16), palette[1], palette[2]);
            text.push(Plane::Bg0, TextItem { align, ..item });
            return (!fitted).then(|| Rect::new(8 * name_col, 0, crate::compose::WIDTH as i32 - 8 * name_col, 16));
        }
        let (mut glyphs, missing) = fonts::cell_glyphs(v.hud, raw_player_name);
        if missing.is_empty() && !glyphs.is_empty() {
            glyphs.truncate(ENEMY_NAME_CELLS);
            let len = glyphs.len();
            let name_col = 0x1E - len as i32;
            draw_name_bar(v, w, hud_layer, text, palette, len);
            fonts::draw_cell_text(names_layer, v.hud, &glyphs, len, palette, 8 * name_col, 0);
            return Some(Rect::new(8 * name_col, 0, crate::compose::WIDTH as i32 - 8 * name_col, 16));
        }
        if text.has_font_for(raw_player_name) {
            let display = fit_player_name(text, raw_player_name, ENEMY_NAME_CELLS);
            let len = player_name_cells(text, &display);
            let name_col = 0x1E - len as i32;
            let fitted = draw_fitted_name_bar(v, text, palette, &display, name_col, len);
            if !fitted {
                draw_name_bar(v, w, hud_layer, text, palette, len);
            }
            let item = fonts::cell_item(v.hud, display, Role::Cell, Rect::new(8 * name_col, 0, 8 * len as i32, 16), palette[1], palette[2]);
            text.push(Plane::Bg0, TextItem { align, ..item });
            return (!fitted).then(|| Rect::new(8 * name_col, 0, crate::compose::WIDTH as i32 - 8 * name_col, 16));
        }
    }

    let other = v.b.stats[side].navi;
    // (Its variant name when its side's rules ask: EXE5's Hub Style in a link
    // battle, 0x0801AE3A's NameID 0xEA.)
    let variant = if v.b.looks[side].name_variant_sol {
        text.strings.navi_variant_name_sol(&v.b.content, other)
    } else if v.b.looks[side].name_variant {
        text.strings.navi_variant_name(&v.b.content, other)
    } else {
        None
    };
    let name = variant.unwrap_or_else(|| text.strings.navi_name(&v.b.content, other));
    let glyphs = crate::lookups::navi_name(v.hud, other, variant.is_some(), name, problems);
    // (On the text layer as wide as the name is, which still ends at column
    // 30: right-aligned in its cells on the left seat, left-aligned once mirrored.)
    let len = if text.takes(name, Role::Cell) { fonts::box_cells(text, name, glyphs.len(), Role::Cell) } else { glyphs.len() };
    let name_col = 0x1E - len as i32;
    let fitted = text.takes(name, Role::Cell) && text.draws_shapes() && draw_fitted_name_bar(v, text, palette, name, name_col, len);
    if !fitted {
        draw_name_bar(v, w, hud_layer, text, palette, len);
    }
    fonts::layer_text(text, Plane::Bg0, names_layer, v.hud, name, &glyphs, ENEMY_NAME_CELLS, palette, (8 * name_col, 0), (Role::Cell, align));
    (!fitted).then(|| Rect::new(8 * name_col, 0, crate::compose::WIDTH as i32 - 8 * name_col, 16))
}

/// The cursor's corners (`sub_8028820`): where its slot's frame is
/// (`jt_802886C`'s routines, less 3) and the four 8x8 corners in each of
/// its two frames (`byte_80288B0` and the others: y, x, flips). OK's and a
/// button's are the game's (`CustomLayout::ok_cursor`,
/// `ButtonPictures::cursor`: EXE5's sit otherwise).
#[derive(Clone, Copy)]
struct CursorShape {
    corners: [[(i32, i32, bool, bool); 4]; 2],
}

const CHIP_CURSOR: CursorShape = CursorShape {
    corners: [
        [(0, 0, false, false), (0, 0xE, true, false), (0xE, 0xE, true, true), (0xE, 0, false, true)],
        [(1, 1, false, false), (1, 0xC, true, false), (0xC, 0xC, true, true), (0xC, 1, false, true)],
    ],
};

/// The slots of the hand (`slots`' first ten: two rows of five), and where
/// slot `s`'s cells start (its icon's top left; its code under it, two rows
/// in all and a row apart from the next).
const HAND_SLOTS: usize = 10;

const fn visual_chip_slot(s: usize) -> usize {
    if s >= 12 { s - 2 } else { s }
}

const fn is_chip_slot(s: usize, three_row: bool) -> bool {
    s < HAND_SLOTS || (three_row && s >= 12 && s < saito_battle::custom::screen::MAX_SLOTS)
}

#[cfg(test)]
fn slot_cell(s: usize) -> (usize, usize) {
    slot_cell_in(s, false)
}

#[cfg(test)]
fn slot_cell_in(s: usize, three_row: bool) -> (usize, usize) {
    slot_cell_in_row(s, three_row, 13)
}

fn slot_cell_in_row(s: usize, three_row: bool, first_row: usize) -> (usize, usize) {
    let vs = visual_chip_slot(s);
    let step = if three_row { 2 } else { 3 };
    (1 + 2 * (vs % 5), first_row + step * (vs / 5))
}

/// The cells a cursor at `p` goes about (its corners sit 3 pixels out from
/// the place's edges), to the nearest cell edges: their first column and
/// row, one past their last.
fn cursor_cells(p: &saito_assets::CursorPlace) -> [usize; 4] {
    let (x, y, shape) = cursor_at(p);
    shape_box(x, y, &shape).map(|v| (v / 8) as usize)
}

/// The box of cells a cursor of `shape` at `(x, y)` goes about, in pixels
/// (`cursor_cells`'s): left, top, right, bottom.
fn shape_box(x: i32, y: i32, shape: &CursorShape) -> [i32; 4] {
    let corners = &shape.corners[0];
    let xs = corners.iter().map(|c| x - 3 + c.1);
    let ys = corners.iter().map(|c| y - 3 + c.0);
    let edge = |v: i32| 8 * (v + 4).div_euclid(8).max(0);
    let (min_x, max_x) = (xs.clone().min().unwrap_or(0), xs.max().unwrap_or(0) + 8);
    let (min_y, max_y) = (ys.clone().min().unwrap_or(0), ys.max().unwrap_or(0) + 8);
    // EXE4-6 cursor corners sit 3px outside the button cells (22px+ span); EXE3's 6x6 corner tiles wrap tighter
    // around OK (19px) and ADD (13px), so skip the 3px inset when the vertical span is <= 20px.
    let pad_x = if max_x - min_x > 20 { 3 } else { 0 };
    let pad_y = if max_y - min_y > 20 { 3 } else { 0 };
    [edge(min_x + pad_x), edge(min_y + pad_y), edge(max_x - pad_x), edge(max_y - pad_y)]
}

/// Where a pointer finds what it can do on a side's screen (its layer's
/// `Target`s), in the original's 240 by 160 pixels, from where the screen
/// draws its cursor and those parts: each slot the cursor goes to, a chip's
/// whole cell edge to edge (a button in the slots' run too), OK and a
/// button at a place of its own about its cursor's cells (a button two
/// cells wide halved); the column's picks; the form list's tab (the window
/// label its rules name, where the window's map shows it) and, while its
/// window is up, its entries and its exit label (the rules' too) alone,
/// each entry's row as wide as the exit label (the window's frame either
/// side with it), so that a click on none of them is off the window. None
/// while the window isn't at rest.
fn targets(v: &View, w: &Window, place: Placement) -> Vec<(Target, Rect)> {
    let mut out = Vec::new();
    if place.scroll != 0 || place.from != 0 || place.to != COLUMNS {
        return out;
    }
    let a = v.assets;
    let rect = |[x0, y0, x1, y1]: [i32; 4]| Rect::new(x0, y0, x1 - x0, y1 - y0);
    let rules = v.b.content.rules().custom_screen.form_list.as_ref();
    // (A window label the rules name, where the window's map shows it: the
    // box of its tiles' cells.)
    let label = |name: Option<&str>| {
        let name = name?;
        let drawn = a.labels.iter().filter(|l| l.name == name).filter_map(|l| w.tiles_rect(place, l.first..l.last + 1));
        drawn.reduce(|r, s| [r[0].min(s[0]), r[1].min(s[1]), r[2].max(s[2]), r[3].max(s[3])]).map(rect)
    };
    if let Some(r) = label(rules.and_then(|r| r.tab.as_deref())) {
        out.push((Target::FormTab, r));
    }
    if let Some(stage) = v.layer.and_then(|l| l.list_stage()) {
        if let (ListStage::Up(_), Some(list)) = (stage, v.b.form_list(v.side)) {
            let [x0, y0] = w.layout.form_names_at.map(i32::from);
            let exit = label(rules.and_then(|r| r.exit.as_deref()));
            let (left, width) = exit.map_or((8 * x0, 8 * 9), |r| (r.x, r.w));
            for k in 0..list.count.min(5) {
                out.push((Target::Form(k), Rect::new(left, 8 * (y0 + 2 * k as i32), width, 16)));
            }
            if let Some(r) = exit {
                out.push((Target::FormExit, r));
            }
        }
        return out;
    }
    let slot_count = if w.three_row { saito_battle::custom::screen::MAX_SLOTS } else { saito_battle::custom::screen::SLOTS };
    for (s, slot) in v.screen.slots.iter().enumerate().take(slot_count) {
        if slot.kind.is_absent() {
            continue;
        }
        let (x, y, shape, chip) = cursor_place(v, a, s as u8);
        let placed_box = match slot.kind {
            SlotKind::Button { button, .. } => v.button_look(button).and_then(|l| {
                let p = l.pack.place?;
                Some([
                    8 * p.x as i32,
                    8 * p.y as i32,
                    8 * (p.x + l.pack.width) as i32,
                    8 * (p.y + l.pack.height) as i32,
                ])
            }),
            _ => None,
        };
        let r = if chip || (is_chip_slot(s, w.three_row) && placed_box.is_none()) {
            let vs = visual_chip_slot(s) as i32;
            let row_step = if w.three_row { 0x10 } else { 0x18 };
            let row_h = if w.three_row { 16 } else { 24 };
            let (x, y) = (16 * (vs % 5) + 8, 8 * w.slot_row as i32 + row_step * (vs / 5));
            [x, y, x + 16, y + row_h]
        } else {
            let [x0, y0, x1, y1] = placed_box.unwrap_or_else(|| shape_box(x, y, &shape));
            let mid = (x0 + x1) / 2;
            match slot.kind {
                SlotKind::Button { cell: ButtonCell::Left, .. } => [x0, y0, mid, y1],
                SlotKind::Button { cell: ButtonCell::Right, .. } => [mid, y0, x1, y1],
                _ => [x0, y0, x1, y1],
            }
        };
        out.push((Target::Slot(s as u8), rect(r)));
    }
    let [left, right] = w.layout.column_columns.map(i32::from);
    let row = w.layout.column_row as i32;
    for k in 0..v.screen.selection().len().min(5) {
        out.push((Target::Pick(k as u8), Rect::new(8 * left, 8 * (row + 2 * k as i32), 8 * (right + 1 - left), 16)));
    }
    out
}

/// Bounding rectangle of the 5-slot picked chip column in frame coordinates when
/// the window is at rest and no form list is open.
fn column_rect(v: &View, w: &Window, place: Placement) -> Option<Rect> {
    if place.scroll != 0 || place.from != 0 || place.to != COLUMNS {
        return None;
    }
    if v.layer.and_then(|l| l.list_stage()).is_some() {
        return None;
    }
    let [left, right] = w.layout.column_columns.map(i32::from);
    let row = w.layout.column_row as i32;
    Some(Rect::new(8 * left, 8 * row, 8 * (right + 1 - left), 5 * 16))
}

/// The cursor at a place the graphics give (OK's, a button's).
fn cursor_at(p: &saito_assets::CursorPlace) -> (i32, i32, CursorShape) {
    let corners = p.corners.map(|frame| frame.map(|(y, x, h, v)| (y as i32, x as i32, h, v)));
    (p.x as i32, p.y as i32, CursorShape { corners })
}

/// `sub_80289E4`: the form list window's cursor, a box around the form
/// under it: four corners, then seven edge pieces above and below
/// (`byte_8028A30`: y, x, flips), in sprite palette 14.
fn form_list_cursor_parts<'a>(v: &View, a: &'a CustomScreen, frame: u8) -> Vec<SpritePart<'a>> {
    let cursor = v.layer.map_or(0, |l| l.list_cursor);
    let (x, y) = (5, 5 + 16 * cursor as i32);
    let corners = [(2, 3, false, false), (2, 0x43, true, false), (0xC, 0x43, true, true), (0xC, 3, false, true)];
    let edges = (0..7).map(|i| (2, 0xB + 8 * i, false, false)).chain((0..7).map(|i| (0xC, 0xB + 8 * i, false, true)));
    let pieces = corners.into_iter().map(|c| (c, 0)).chain(edges.map(|e| (e, 1)));
    let palette = a.form_list_cursor_palette;
    pieces
        .map(|((dy, dx, hflip, vflip), edge)| SpritePart {
            x: x + dx,
            y: y + dy,
            width: 8,
            height: 8,
            tiles: &a.form_list_cursor,
            first_tile: 2 * (frame as usize & 1) + edge,
            hflip,
            vflip,
            palette,
            priority: v.hud.layout.hud_priority,
            alpha: None,
            mosaic: None,
            vscale: None,
            affine: None,
            fade: None,
            clip: None,
            anchor: crate::compose::Anchor::CENTER,
        })
        .collect()
}

fn chip_cursor(a: &CustomScreen, x: i32, y: i32) -> (i32, i32, CursorShape) {
    let Some(p) = &a.layout.slot_cursor else { return (x, y, CHIP_CURSOR) };
    let (dx, dy, shape) = cursor_at(p);
    (x + dx, y + dy, shape)
}

/// Where the cursor is drawn on slot `slot`, and its shape: a chip's
/// (the slot's cell, `true`), or OK's or a button's own.
fn cursor_place(v: &View, a: &CustomScreen, slot: u8) -> (i32, i32, CursorShape, bool) {
    let s = v.screen;
    let three_row = v.b.content.rules().custom_screen.chip_rows() == 3;
    let chip = || {
        let (col, row) = slot_cell_in_row(slot as usize, three_row, a.layout.slot_row.unwrap_or(13) as usize);
        let (x, y, shape) = chip_cursor(a, 8 * col as i32, 8 * row as i32);
        (x, y, shape, true)
    };
    match s.slots[slot as usize].kind {
        SlotKind::Chip { .. } | SlotKind::Offered(_) | SlotKind::Empty | SlotKind::Hidden => chip(),
        SlotKind::Ok => {
            let (x, y, shape) = cursor_at(&a.layout.ok_cursor);
            (x, y, shape, false)
        }
        // (A button that shows a chip: a chip's cursor, 0x080246B8.)
        SlotKind::Button { .. } if s.slots[slot as usize].face.is_some() => chip(),
        // (A button the game's graphics have no look for: a chip's cursor on its slot.)
        SlotKind::Button { button, .. } => match v.button_look(button) {
            Some(look) => {
                let (x, y, shape) = look.cursor();
                (x, y, shape, false)
            }
            None => chip(),
        },
    }
}

/// Where the cursor is drawn on pick `k` (the pointer's place, the layer's
/// `pick_cursor`): a chip's cursor about the pick's icon in its column cell
/// (the cell's frame on its left and right, the icon between).
fn pick_cursor_place(a: &CustomScreen, k: u8) -> (i32, i32, CursorShape) {
    let [left, _] = a.layout.column_columns.map(i32::from);
    let row = a.layout.column_row as i32;
    chip_cursor(a, 8 * (left + 1), 8 * (row + 2 * k as i32))
}

fn cursor_parts<'a>(v: &View, a: &'a CustomScreen, frame: u8) -> Vec<SpritePart<'a>> {
    let slot = v.layer.map_or(0, |l| l.cursor);
    let pick = v.layer.and_then(|l| l.pick_cursor).filter(|&k| (k as usize) < v.screen.selection().len());
    let (x, y, shape) = match pick {
        Some(k) => pick_cursor_place(a, k),
        None => {
            let (x, y, shape, _) = cursor_place(v, a, slot);
            (x, y, shape)
        }
    };
    let palette = v.cursor_palette();
    // Queued last corner first (`sub_8028820`).
    shape.corners[frame as usize & 1]
        .iter()
        .rev()
        .map(|&(dy, dx, hflip, vflip)| SpritePart {
            x: x - 3 + dx,
            y: y - 3 + dy,
            width: 8,
            height: 8,
            tiles: &a.cursor,
            first_tile: (frame % a.layout.cursor_frames.unwrap_or(2).max(1)) as usize,
            hflip,
            vflip,
            palette,
            priority: v.hud.layout.hud_priority,
            alpha: None,
            mosaic: None,
            vscale: None,
            affine: None,
            fade: None,
            clip: None,
            anchor: crate::compose::Anchor::CENTER,
        })
        .collect()
}

/// Sixteen blank tiles (a 32x32 part's): the parts drawn as shapes stand
/// in, so the sprite limit counts theirs.
static BLANK_TILES: std::sync::LazyLock<Tiles> = std::sync::LazyLock::new(|| Tiles { pixels: vec![0; 16 * Tiles::TILE] });

/// With the sharp HUD, parts that have a drawing (`drawings`, by the
/// part's first tile over `per`, the tiles a drawing is) drawn as shapes:
/// each part blank in its place,
/// its drawing flipped as it is and in its palette on the text layer as
/// deep as it (`tags`, by the parts' places in the queue from `at`).
fn drawn_parts<'a>(parts: Vec<SpritePart<'a>>, drawings: &[saito_assets::shapes::Drawing], per: usize, mirrored: bool, text: &mut TextSink, tags: &mut Vec<Option<u32>>, at: usize) -> Vec<SpritePart<'a>> {
    tags.resize(at, None);
    if !text.draws_shapes() || drawings.is_empty() {
        tags.resize(at + parts.len(), None);
        return parts;
    }
    parts
        .into_iter()
        .map(|part| match drawings.get(part.first_tile / per.max(1)).filter(|_| part.first_tile % per.max(1) == 0) {
            Some(d) => {
                let tag = text.tag();
                tags.push(Some(tag));
                let (x, y) = (part.x, part.y);
                let palette = part.palette;
                let sprite = part.affine.map(|m| emblem_pose([m.pa, m.pb, m.pc, m.pd], mirrored));
                let drawn = crate::shapes::make_drawing(d, |_, c| palette[c as usize & 15], (part.hflip, part.vflip), None, sprite);
                text.push(Plane::Sprite(tag), crate::shapes::item(drawn, (x, y), (part.width as i32, part.height as i32)));
                SpritePart { tiles: &BLANK_TILES, first_tile: 0, ..part }
            }
            None => {
                tags.push(None);
                part
            }
        })
        .collect()
}

/// Only the emblem turns. Map its center (8.5, 7.5) in the 16px drawing
/// to the socket at (17, 15.5) in the 32px sprite. On the other seat
/// the socket mirrors with the frame to (15, 15.5), while the face stays upright.
pub(crate) fn emblem_pose(matrix: [i32; 4], mirrored: bool) -> saito_assets::shapes::SpriteTransform {
    saito_assets::shapes::SpriteTransform { matrix, size: [32, 32], source_offset: [1, -1], destination_offset: [if mirrored { -2 } else { 2 }, -1] }
}

/// The emblem (`sub_8029C08`): a 32x32 affine sprite with the navi's
/// emblem in its middle, over the picked column, at the window's offset;
/// nudged while it spins; turned and scaled by its matrix.
fn emblem_part<'a>(v: &View, tiles: &'a Tiles, x_slide: u32, spin: u8) -> SpritePart<'a> {
    let mut x = 0x57 - x_slide as i32;
    // (0xFC: four rows above the screen's top, as the hardware wraps it.)
    let mut y = -4;
    if (2..=6).contains(&spin) {
        y -= 1;
        if (3..=4).contains(&spin) {
            y -= 1;
        }
    }
    if (5..=0xB).contains(&spin) {
        x += 1;
    } else if (2..=3).contains(&spin) {
        x -= 1;
    }
    let (angle, scale) = window_look(v.layer).emblem_matrix;
    let sine = &v.b.game_rules().sine;
    let at = |i: usize| sine.get(i % 256).copied().unwrap_or(0) as i32;
    let (sin, cos) = (at(angle as usize), at(angle as usize + 64));
    // sub_802FE7A: the angle's sine and cosine times a quarter of the
    // scale, over 16.
    let q = scale as i32 >> 2;
    let m = |v: i32| (v * q) >> 4;
    SpritePart {
        x,
        y,
        width: 32,
        height: 32,
        tiles,
        first_tile: 0,
        hflip: false,
        vflip: false,
        palette: v.emblem_palette(),
        priority: v.hud.layout.hud_priority,
        alpha: None,
        mosaic: None,
        vscale: None,
        affine: Some(Affine { pa: m(cos), pb: m(sin), pc: m(-sin), pd: m(cos), double: false }),
        fade: None,
        clip: None,
        anchor: crate::compose::Anchor::CENTER,
    }
}

/// Element icon `family`'s symbol (its pixels inside the frame's ring:
/// `CustomScreen::element_inside`) on the frame's ground, its tiles.
fn element_symbol(a: &CustomScreen, family: usize) -> Option<Tiles> {
    let (ground, _) = a.element_outside()?;
    let inside = a.element_inside()?;
    let icon = a.elements.pixels.get(4 * family * Tiles::TILE..4 * (family + 1) * Tiles::TILE)?;
    Some(Tiles { pixels: icon.iter().zip(&inside).map(|(&p, &i)| if i && p != 0 { p } else { ground }).collect() })
}

/// Element icon `family`'s pixels (16x16, row by row) its frame's drawing
/// over it is kept off: its symbol's, inside the frame's ring
/// (`CustomScreen::element_inside`).
fn symbol_off(a: &CustomScreen, family: usize) -> Option<(usize, Vec<bool>)> {
    let inside = a.element_inside()?;
    let t = a.elements.pixels.get(4 * family * Tiles::TILE..4 * (family + 1) * Tiles::TILE)?;
    let mut off = vec![false; 4 * Tiles::TILE];
    for (i, &p) in t.iter().enumerate() {
        let (k, j) = (i / 64, i % 64);
        let (x, y) = (8 * (k % 2) + j % 8, 8 * (k / 2) + j / 8);
        off[16 * y + x] = p != 0 && inside[i];
    }
    Some((16, off))
}

/// The chip window's element icon as a sprite (EXE4's, 0x0801EECC: 16x16
/// in its own palette, at the window's left edge less its scroll while the
/// scroll is 40 or less), on the ticks the screen's states draw it (the
/// look's `drawn.element`: the slide in, the chips' state, a description or
/// a message over them; not the tick a key leaves the choosing, nor while
/// SELECT hides the window): the last chip's element's.
fn element_part<'a>(v: &View, a: &'a CustomScreen, place: Placement) -> Option<SpritePart<'a>> {
    let e = a.element_sprite?;
    let layer = v.layer?;
    if !layer.look.drawn.element || place.scroll > ELEMENT_SHOWN_TO {
        return None;
    }
    let c = layer.chip_window.last_chip?;
    let family = v.b.content.chip_icon_family(c.id).0 as usize;
    if a.elements.len() < 4 * (family + 1) {
        return None;
    }
    Some(SpritePart {
        x: e.x as i32 - place.scroll as i32,
        y: e.y as i32,
        width: 16,
        height: 16,
        tiles: &a.elements,
        first_tile: 4 * family,
        hflip: false,
        vflip: false,
        palette: v.faded(e.palette),
        priority: v.hud.layout.hud_priority,
        alpha: None,
        mosaic: None,
        vscale: None,
        affine: None,
        fade: None,
        clip: None,
        anchor: crate::compose::Anchor::CENTER,
    })
}

/// The element sprite's parts with their tags (`tags`, as `drawn_parts`):
/// the frame with the icon in front of it, as the game's sprite; in the
/// sharp HUD, where the game's graphics draw the frame, the icon alone with the
/// frame drawn over it as a shape as deep as it, kept off the symbol's
/// pixels inside its ring, the window's panel showing round the ring.
fn framed_element<'a>(
    part: SpritePart<'a>,
    a: &'a CustomScreen,
    graphics: &crate::graphics::Graphics<'a>,
    text: &mut TextSink,
    tags: &mut Vec<Option<u32>>,
    at: usize,
) -> Vec<SpritePart<'a>> {
    tags.resize(at, None);
    let family = part.first_tile / 4;
    if text.draws_hd_chip_art()
        && let Some(img) = graphics.hd_element_icon(family as u8)
    {
        let tag = text.tag();
        tags.push(Some(tag));
        let rect = Rect::new(part.x, part.y, 16, 16);
        text.push(Plane::Sprite(tag), TextItem::raster(img, rect));
        return vec![SpritePart { tiles: &BLANK_TILES, first_tile: 0, ..part }];
    }
    let frame = a.shapes.element_frame.as_ref().filter(|d| text.draws_shapes() && d.size == [16, 16] && !a.element_frame.is_empty());
    let Some(d) = frame else {
        let under = (!a.element_frame.is_empty()).then(|| SpritePart { tiles: &a.element_frame, first_tile: 0, ..part.clone() });
        let parts: Vec<SpritePart<'a>> = under.into_iter().chain([part]).collect();
        tags.resize(at + parts.len(), None);
        return parts;
    };
    let tag = text.tag();
    tags.push(Some(tag));
    let (x, y) = (part.x, part.y);
    let palette = part.palette;
    let mut drawn = crate::shapes::drawn(d, |_, c| palette[c as usize & 15], (false, false), None);
    drawn.off = symbol_off(a, family);
    text.push(Plane::Sprite(tag), crate::shapes::item(drawn, (x, y), (16, 16)));
    vec![part]
}

/// The window's scroll past which the element sprite isn't drawn
/// (0x0801EECC).
const ELEMENT_SHOWN_TO: u32 = 40;

/// The Regular chip's frame (`sub_802899C`): a 32x32 sprite around the
/// first slot.
/// The chip a button holds, over the button (EXE5's Arm Change, 0x080254F4):
/// its icon as a 16x16 sprite where the button's look says, in sprite
/// palette 10 (the HUD's icons').
fn held_part<'a>(v: &View, graphics: &crate::graphics::Graphics<'a>, problems: &mut Problems) -> Option<SpritePart<'a>> {
    let h = v.screen.hold?;
    let SlotKind::Button { button, .. } = v.screen.slots[h.button as usize].kind else { return None };
    let (x, y) = v.button_look(button)?.pack.held_at.map(|(x, y)| (x as i32, y as i32))?;
    let chip = v.screen.look.slot_chips[h.chip as usize]?;
    let (tiles, palette) = crate::lookups::chip_icon(graphics, &v.b.content, chip.id, problems)?;
    Some(SpritePart {
        x,
        y,
        width: 16,
        height: 16,
        tiles,
        first_tile: 0,
        hflip: false,
        vflip: false,
        palette: *palette,
        priority: v.hud.layout.hud_priority,
        alpha: None,
        mosaic: None,
        vscale: None,
        affine: None,
        fade: None,
        clip: None,
        anchor: crate::compose::Anchor::CENTER,
    })
}

fn regular_part<'a>(v: &View, a: &'a CustomScreen) -> SpritePart<'a> {
    SpritePart {
        x: a.layout.regular.0 as i32,
        y: a.layout.regular.1 as i32,
        width: 32,
        height: 32,
        tiles: &a.regular,
        first_tile: 16 * (window_look(v.layer).regular_frame as usize & 1),
        hflip: false,
        vflip: false,
        palette: v.cursor_palette(),
        priority: v.hud.layout.hud_priority,
        alpha: None,
        mosaic: None,
        vscale: None,
        affine: None,
        fade: None,
        clip: None,
        anchor: crate::compose::Anchor::CENTER,
    }
}

/// Draw `seat`'s player's custom screen as its console draws it: the window
/// on the HUD layer, the enemy names on the names layer (BG0), the sprites
/// into `list`. `emblem` holds the emblem sprite's tiles (`emblem_sprite`)
/// and `emblem_palette` the emblem's palette (`lookups::emblem`); the
/// strings and lettering go to `text`. Where the seat mirrors (the right
/// of a screen of both), it is drawn in the `scratch` layers as its console
/// draws it and put in the right half by a `seat::Mirror`: the frame
/// mirrored, the parts that read moved whole (`Window::upright`, the
/// Program Advance's names, the late turns' block, the enemy names), its
/// sprites in their console's fade of them (`sprite_fade`, which the
/// frame's sprites' isn't); a window sliding in or out drawn whole and slid
/// as its console's, the other way. `layer` is the seat's side's (none:
/// drawn without the cursor and what else the layer holds).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw<'a>(
    b: &'a Battle,
    layer: Option<&'a ScreenLayer>,
    assets: &'a Bundle,
    graphics: &crate::graphics::Graphics<'a>,
    emblem: &'a Tiles,
    emblem_palette: Palette,
    (seat, sprite_fade, peek): (crate::seat::Seat, Fade, u32),
    smooth: crate::smooth::Smooth,
    (out_hud, out_names): (&mut Layer, &mut Layer),
    (scratch_hud, scratch_names): (&mut Layer, &mut Layer),
    list: &mut SpriteList<'a>,
    text: &mut TextSink,
    problems: &mut Problems,
) -> (Vec<(Target, Rect)>, Option<Rect>, Option<PendingCustomPanel>) {
    let Some((_, screen)) = screen_of(b, seat.side) else { return (Vec::new(), None, None) };
    let a = &assets.custom;
    if !crate::lookups::custom_graphics(a, problems) {
        return (Vec::new(), None, None);
    }
    let side = seat.side & 1;
    let mirrored = seat.mirrored();
    if mirrored {
        scratch_hud.clear();
        scratch_names.clear();
    }
    // (The window, and what goes beside it, keep to the left edge, as the
    // original docks it; its names to the right edge. On the right of a
    // screen of both, the other edges: `Seat::edge`.)
    crate::hud::keep_to(seat, Anchor::TOP_LEFT, (&mut *out_hud, &mut *out_names), list, text);
    crate::hud::keep_to(seat, Anchor::TOP_LEFT, (&mut *scratch_hud, &mut *scratch_names), list, text);
    let mark = text.mark();
    let frame_height = out_hud.height;
    let (hud_layer, names_layer): (&mut Layer, &mut Layer) = if mirrored { (&mut *scratch_hud, &mut *scratch_names) } else { (&mut *out_hud, &mut *out_names) };
    // (The parts that read beside the window's own, for the mirror.)
    let mut upright: Vec<crate::seat::Block> = Vec::new();
    let v = View {
        b,
        side,
        screen,
        layer,
        assets: a,
        buttons: button_pictures(b, a, side),
        button_letters: button_letters(b, a, side),
        emblem_palette,
        hud: &assets.hud,
        graphics: graphics.clone(),
    };
    let place = placement_with_peek(screen, layer, peek);
    let peek_active = peek > 0 && screen.phase == Phase::Choosing && layer.and_then(|l| l.hidden()).is_none();
    let peek_shift = if peek_active { peek.min(SLIDE) as i32 } else { 0 };
    let peek_hidden = peek_active && peek >= SLIDE;
    // (Where it mirrors, a sliding window is drawn whole where it comes to
    // rest and put where it is by the mirror: the mirrored window slides in
    // and out whole, its columns the console hasn't shown yet nearest the
    // middle, where they come in.)
    let (place, slide) = match place {
        Placement { scroll, from, to, slid } if mirrored && from < to && scroll != 0 => (Placement { scroll: 0, from: 0, to, slid }, scroll as i32),
        _ => (place, 0),
    };
    let mut w = Window::build(&v, text, problems);
    let standalone_panel = w.rows > ROWS;
    let panel_w = 8 * COLUMNS;
    let panel_h = 8 * w.rows;
    let mut panel_layer = standalone_panel.then(|| Layer::standalone(v.hud.layout.hud_priority, 2, panel_w, panel_h));
    let advance_names = w.program_advance(&v, text, problems);
    // (With the smooth motion, the form list window's panel as it opens,
    // over the window the original shows: `Rise`. What it notes of its map
    // is noted on the ticks the original shows that map.)
    let rise = if smooth.on && !standalone_panel { form_list_rise(&v, place) } else { None };
    let panel = rise.map(|r| (r, Window::build_as(&v, Some(FORM_LIST_OPENING_MAPS - 1), text, &mut Problems::default())));
    if let Some(pl) = panel_layer.as_mut() {
        w.draw(pl, place);
    } else {
        match &panel {
            Some((r, p)) => {
                w.draw_where(hud_layer, place, 0, |x, y| !r.holds(x, y));
                p.draw_where(hud_layer, place, r.top, |x, y| r.holds(x, y));
            }
            None => w.draw(hud_layer, place),
        }
    }
    // (What a pointer finds where, on a seat that shows its own console's
    // screen as it is.)
    let (found, column) = if mirrored {
        (Vec::new(), None)
    } else {
        let ratio = if standalone_panel { panel_scale_ratio(panel_h, frame_height) } else { 1.0 };
        let found = targets(&v, &w, place).into_iter().map(|(t, r)| (t, scale_rect(r, ratio))).collect();
        let column = column_rect(&v, &w, place).map(|r| scale_rect(r, ratio));
        (found, column)
    };
    if let Some(why) = w.picture_known {
        w.known_picture(place, why, problems);
    }
    if let Some(what) = w.record_mark.take() {
        // (A console whose record of the chip is another, the US release's
        // placeholder of a chip it cut, draws these otherwise: its class's
        // and element's colors, no picture, no damage.)
        let digits = w.layout.digits..w.layout.digits + 6;
        let (jx, jy) = hud_jitter(b, layer, side);
        for [x0, y0, x1, y1] in w.cells_rects(place, |e| matches!(e.palette & 15, 9..=11) || digits.contains(&e.tile)) {
            problems.mark([x0 - jx, y0 - jy, x1 - jx, y1 - jy], what.clone());
        }
    }
    if let Some(what) = w.picture_mark.take() {
        let tiles = w.art_tiles();
        if let Some([x0, y0, x1, y1]) = w.tiles_rect(place, tiles) {
            // (Where the layer's shake leaves it: a button's window shakes
            // the layer, `hud_jitter`.)
            let (jx, jy) = hud_jitter(b, layer, side);
            problems.mark([x0 - jx, y0 - jy, x1 - jx, y1 - jy], what);
        }
    }
    w.known_icons(&v, place, problems);
    w.mark_icons(&v, place, problems);
    let items = text.mark();
    w.shape_items(text, place);
    w.name_item(v.hud, text, place);
    w.help_items(text, place);
    w.hd_art_item(text, place);
    w.hd_element_item(text, place);
    w.hd_form_name_items(text, place);
    w.damage_item(&v, text, place);
    w.label_items(text, place);
    let mut panel_text: Vec<(Plane, TextItem)> = if standalone_panel { text.drain_since(items) } else { Vec::new() };
    if let Some((r, p)) = &panel {
        // (The window's items but where the panel covers them; then the
        // panel's, down with it, where it shows.)
        text.rework_since(items, |plane, item| match plane {
            Plane::Hud if !item.clip.intersect(item.rect).intersect(r.rect).is_empty() => r.outside(item.clip).into_iter().map(|clip| TextItem { clip, ..item.clone() }).collect(),
            _ => vec![item],
        });
        let items = text.mark();
        p.shape_items(text, place);
        p.name_item(v.hud, text, place);
        p.help_items(text, place);
        p.hd_art_item(text, place);
        p.hd_element_item(text, place);
        p.hd_form_name_items(text, place);
        p.damage_item(&v, text, place);
        p.label_items(text, place);
        text.rework_since(items, |_, item| {
            let clip = item.clip.offset(0, r.top).intersect(r.rect);
            if clip.is_empty() { Vec::new() } else { vec![TextItem { rect: item.rect.offset(0, r.top), clip, ..item }] }
        });
    }
    // The Program Advance's names, a column right of the layer's scroll
    // (`sub_802BA18`), each 9x2 cells column by column.
    let col = (place.scroll >> 3) as i32 + 1;
    for (k, row, palette) in advance_names {
        upright.push(crate::seat::Block::whole(Rect::new(layer_x(col, place.scroll), 8 * row, 8 * ADVANCE_NAME_CELLS as i32, 16)));
        let first = w.layout.art + (2 * ADVANCE_NAME_CELLS * k) as u16;
        for i in 0..2 * ADVANCE_NAME_CELLS as u16 {
            let e = MapEntry { tile: first + i, hflip: false, vflip: false, palette };
            w.cell(hud_layer, e, col + (i / 2) as i32, row + (i % 2) as i32, place.scroll);
        }
        // With the sharp HUD, the name and the code on the text layer.
        if let Some(Some((name, cells, code))) = w.advance_names.get(k) {
            let colors = &w.palettes[palette as usize & 15];
            let at = |c: i32, n: usize| Rect::new(layer_x(col + c, place.scroll), 8 * row, 8 * n as i32, 16);
            let past_ranged = palette & 15 >= 14;
            text.push(Plane::Hud, TextItem { past_ranged, ..fonts::cell_item(v.hud, name.as_str(), Role::Cell, at(0, *cells), colors[1], colors[2]) });
            if let Some(code) = code {
                let last = ADVANCE_NAME_CELLS as i32 - 1;
                text.push(Plane::Hud, TextItem { past_ranged, ..fonts::cell_item(v.hud, code.as_str(), Role::Cell, at(last, 1), colors[1], colors[2]) });
            }
        }
    }
    // (Beside the window, over the field: not for a window leaving over
    // the other console's screen; in its half, where the other player's
    // window is beside it, none of it shows.)
    let look = window_look(layer);
    if look.turn_limit && !a.turn_limit.is_empty() && place.to == COLUMNS && matches!(seat.shows, crate::seat::Shows::Screen | crate::seat::Shows::Half) {
        // sub_8029D34: 7x2 at column 15, row 4, in the layout's palette. In
        // the sharp HUD its words in the lettering font, in its look,
        // and its cells with the letters taken off (its own ground).
        upright.push(crate::seat::Block::whole(Rect::new(layer_x(15, place.scroll), 4 * 8, 7 * 8, 16)));
        let palette = w.palettes[w.layout.turn_limit_palette as usize & 15];
        let found = a.letters.turn_limit.as_ref();
        let banner_style = v.hud.layout.banner_style;
        let style = if text.strings.lettering(&b.content, "turn-limit").is_some_and(|w| text.takes_lettering_in(w, LetteringFont::Banner(banner_style))) {
            Lettering::banner_fn(banner_style)
        } else {
            Lettering::display
        };
        if let Some((words, look)) = crate::hud::lettered_word(b, text, "turn-limit", found.map(|f| &f.letters), &palette, style, problems) {
            // (Its cells with the letters taken off: its own ground.)
            if let Some(f) = found {
                w.tiles.put(w.layout.turn_limit, &f.blank);
            }
            let past_ranged = w.layout.turn_limit_palette & 15 >= 14;
            text.push(Plane::Hud, TextItem { past_ranged, ..look.in_place(words, (layer_x(15, place.scroll), 4 * 8), 16) });
        }
        for i in 0..14u16 {
            let e = MapEntry { tile: w.layout.turn_limit + i, hflip: false, vflip: false, palette: w.layout.turn_limit_palette };
            w.cell(hud_layer, e, 15 + (i % 7) as i32, 4 + (i / 7) as i32, place.scroll);
        }
    }
    // (Games without a `name_bar` background strip, such as EXE1-4, still draw
    // the opponent name text at the top right on turn 1; `Hidden` suppresses both.
    // Nor does a window leaving over the other console's screen show it.)
    if !peek_hidden
        && names_shown(b, screen, layer)
        && text.opponent_name_display() != crate::render::OpponentNameDisplay::Hidden
        && matches!(seat.shows, crate::seat::Shows::Screen | crate::seat::Shows::Half)
    {
        crate::hud::keep_to(seat, Anchor::TOP_RIGHT, (&mut *hud_layer, &mut *names_layer), list, text);
        if let Some(block) = draw_names(&v, &w, hud_layer, names_layer, text, problems, mirrored) {
            upright.push(crate::seat::Block::whole(block));
        }
        crate::hud::keep_to(seat, Anchor::TOP_LEFT, (&mut *hud_layer, &mut *names_layer), list, text);
    }
    // The sprites, as their routines queue them (each in front of the
    // one before).
    let drawn = look.drawn;
    let mut queue: Vec<SpritePart<'a>> = Vec::new();
    // (Parts drawn as shapes with the sharp HUD, each queued with its
    // tag: `drawn_parts`.)
    let mut tags: Vec<Option<u32>> = Vec::new();
    // (Each sprite's parts, for the mirror to place as one.)
    let mut sprites: Vec<std::ops::Range<usize>> = Vec::new();
    let mut from = 0;
    let mut sprite_ends = |queue: &Vec<SpritePart<'a>>| {
        if queue.len() > from {
            sprites.push(from..queue.len());
            from = queue.len();
        }
    };
    // Where the screen's states are the choosing's, its tick queues the
    // Regular chip's frame before the state's own sprites (EXE4's
    // 0x0801E3FC, then 0x0801E41E: the cursor is over the frame); else
    // after the cursor (EXE6's `sub_8026CCC`).
    let regular_first = b.content.rules().custom_screen.states_in_choosing;
    let shift_opt = |part: Option<SpritePart<'a>>| -> Option<SpritePart<'a>> {
        part.map(|mut p| {
            p.x -= peek_shift;
            p
        })
    };
    let shift_parts = |mut parts: Vec<SpritePart<'a>>| -> Vec<SpritePart<'a>> {
        if peek_shift != 0 {
            for p in &mut parts {
                p.x -= peek_shift;
            }
        }
        parts
    };
    let sprite_text_mark = text.mark();
    if !peek_hidden {
        // (The Regular chip's frame: as shapes where the game's graphics have its drawings,
        // by its frame, 16 tiles each.)
        if drawn.regular && regular_first {
            let parts = drawn_parts(shift_parts(vec![regular_part(&v, a)]), &a.shapes.regular, 16, mirrored, text, &mut tags, queue.len());
            queue.extend(parts);
            sprite_ends(&queue);
        }
        // The offered form's flying icon (EXE5's soul choice's: its state 9's
        // routines draw it before the screen's others).
        if window_view(b, screen) == Some(WindowView::OfferFlight)
            && let Some(at) = b.offer_flight(v.side)
        {
            queue.extend(shift_opt(offered_flight(&v, at, problems)));
            sprite_ends(&queue);
        }
        // Its capsule's mix's (state 0x3C's).
        queue.extend(shift_opt(capsule_flight(&v, graphics, problems)));
        sprite_ends(&queue);
        if let Some(frame) = drawn.cursor {
            let parts = drawn_parts(shift_parts(cursor_parts(&v, a, frame)), &a.shapes.cursor, 1, mirrored, text, &mut tags, queue.len());
            queue.extend(parts);
            sprite_ends(&queue);
        }
        // (Not once the rising form list panel reaches it.)
        let covered = |p: &SpritePart| rise.is_some_and(|r| !Rect::new(p.x, p.y, p.width as i32, p.height as i32).intersect(r.rect).is_empty());
        if let Some(part) = element_part(&v, a, place).filter(|p| !covered(p)) {
            let parts = framed_element(part, a, graphics, text, &mut tags, queue.len());
            queue.extend(parts);
            sprite_ends(&queue);
        }
        // (A screen with an emblem of its own draws it on the window's map.)
        if let Some((x, spin)) = drawn.emblem.filter(|_| a.window_emblem.is_none()) {
            let navi = &b.content.defs.navi(screen_navi(b, side, screen)).key;
            let face = a.shapes.emblems.iter().find(|(key, _)| key == navi);
            // The original pixel nudges compensate for its off-center
            // pivot. The drawing rotates about the socket directly.
            let nudge = if face.is_some() && text.draws_shapes() { 0 } else { spin };
            let part = emblem_part(&v, emblem, x + peek_shift as u32, nudge);
            if let Some(why) = known_emblem(b, graphics, side) {
                // (Where the sprite is.)
                problems.known(part.x, part.y, 32, 32, why);
            }
            if let Some((_, d)) = face {
                let parts = drawn_parts(vec![part], std::slice::from_ref(d), 16, mirrored, text, &mut tags, queue.len());
                queue.extend(parts);
            } else {
                queue.push(part);
            }
            sprite_ends(&queue);
        }
        if drawn.regular && !regular_first {
            let parts = drawn_parts(shift_parts(vec![regular_part(&v, a)]), &a.shapes.regular, 16, mirrored, text, &mut tags, queue.len());
            queue.extend(parts);
            sprite_ends(&queue);
        }
        if drawn.held {
            queue.extend(shift_opt(held_part(&v, graphics, problems)));
            sprite_ends(&queue);
        }
        if let Some(frame) = drawn.form_list_cursor {
            let parts = drawn_parts(shift_parts(form_list_cursor_parts(&v, a, frame)), &a.shapes.form_list_cursor, 1, mirrored, text, &mut tags, queue.len());
            queue.extend(parts);
            sprite_ends(&queue);
        }
    }
    if standalone_panel {
        panel_text.extend(text.drain_since(sprite_text_mark));
    }
    let pending_panel = if let Some(mut pl) = panel_layer {
        if mirrored {
            // Mirror battle-screen items (PA names, opponent names) as usual.
            let battle_mirror = crate::seat::Mirror::new(upright).slid(slide);
            battle_mirror.layer(scratch_hud, out_hud);
            battle_mirror.layer(scratch_names, out_names);
            text.rework_since(mark, |_, item| battle_mirror.item(item));
            // Mirror the standalone custom panel within its own width.
            let mut dst = Layer::standalone(v.hud.layout.hud_priority, 2, panel_w, panel_h);
            let panel_mirror = crate::seat::Mirror::new(w.upright(v.assets, place)).spanning(panel_w as i32).slid(slide);
            panel_mirror.layer(&pl, &mut dst);
            pl = dst;
            let before: Vec<i32> = queue.iter().map(crate::seat::part_x).collect();
            for range in sprites {
                panel_mirror.group(&mut queue[range]);
            }
            for part in &mut queue {
                part.fade = Some(sprite_fade);
            }
            let moved: Vec<(u32, i32)> =
                queue.iter().zip(&before).enumerate().filter_map(|(k, (p, &x))| Some((tags.get(k).copied().flatten()?, crate::seat::part_x(p) - x))).collect();
            let mut reworked = Vec::with_capacity(panel_text.len());
            for (plane, item) in panel_text {
                match plane {
                    Plane::Sprite(tag) => {
                        let dx = moved.iter().find(|(t, _)| *t == tag).map_or(0, |&(_, dx)| dx);
                        let clip = if item.clip == Rect::SCREEN { item.clip } else { item.clip.offset(dx, 0) };
                        reworked.push((plane, TextItem { rect: item.rect.offset(dx, 0), clip, ..item }));
                    }
                    _ => {
                        for it in panel_mirror.item(item) {
                            reworked.push((plane, it));
                        }
                    }
                }
            }
            panel_text = reworked;
        }
        (place.from < place.to).then(|| rasterize_custom_panel(&pl, &queue, &tags, panel_text, mirrored))
    } else {
        if mirrored {
            // The window as its console draws it, put in the right half: the
            // layers' pixels, the sprites (each as one; the items of a sprite
            // drawn as shapes with it), the text items.
            let mut blocks = w.upright(v.assets, place);
            if let Some((r, p)) = &panel {
                // (The window's but where the panel covers them, after the
                // panel's, down with it, where it shows.)
                let window = blocks.into_iter().flat_map(|b| r.outside(b.area).into_iter().map(move |area| crate::seat::Block { area, frame: b.frame }));
                let risen = p.upright(v.assets, place).into_iter().filter_map(|b| {
                    let area = b.area.offset(0, r.top).intersect(r.rect);
                    (!area.is_empty()).then_some(crate::seat::Block { area, frame: b.frame.offset(0, r.top) })
                });
                blocks = risen.chain(window).collect();
            }
            upright.splice(0..0, blocks);
            let mirror = crate::seat::Mirror::new(upright).slid(slide);
            mirror.layer(scratch_hud, out_hud);
            mirror.layer(scratch_names, out_names);
            let before: Vec<i32> = queue.iter().map(crate::seat::part_x).collect();
            for range in sprites {
                mirror.group(&mut queue[range]);
            }
            for part in &mut queue {
                part.fade = Some(sprite_fade);
            }
            let moved: Vec<(u32, i32)> =
                queue.iter().zip(&before).enumerate().filter_map(|(k, (p, &x))| Some((tags.get(k).copied().flatten()?, crate::seat::part_x(p) - x))).collect();
            text.rework_since(mark, |plane, item| match plane {
                Plane::Sprite(tag) => {
                    let dx = moved.iter().find(|(t, _)| *t == tag).map_or(0, |&(_, dx)| dx);
                    let clip = if item.clip == Rect::SCREEN { item.clip } else { item.clip.offset(dx, 0) };
                    vec![TextItem { rect: item.rect.offset(dx, 0), clip, ..item }]
                }
                _ => mirror.item(item),
            });
        }
        for (k, part) in queue.into_iter().enumerate() {
            list.insert_tagged(SPRITE_LAYER, 0, vec![part], tags.get(k).copied().flatten());
        }
        None
    };
    let _ = OK_SLOT;
    crate::hud::keep_to(seat, Anchor::CENTER, (&mut *out_hud, &mut *out_names), list, text);
    crate::hud::keep_to(seat, Anchor::CENTER, (&mut *scratch_hud, &mut *scratch_names), list, text);
    (found, column, pending_panel)
}

fn rasterize_custom_panel(
    layer: &Layer,
    queue: &[SpritePart<'_>],
    tags: &[Option<u32>],
    text: Vec<(Plane, TextItem)>,
    right_aligned: bool,
) -> PendingCustomPanel {
    let (w, h) = (layer.width, layer.height);
    let window_depth = crate::compose::layer_depth(layer);
    let mut pixels: Vec<Option<PanelPixel>> = (0..w * h)
        .map(|i| {
            let c = layer.pixels[i];
            (c != crate::compose::CLEAR).then_some(PanelPixel {
                color: c & 0x7FFF,
                kind: if layer.past_ranged[i] { PanelPixelKind::HudPastRanged } else { PanelPixelKind::Hud },
                depth: window_depth,
            })
        })
        .collect();
    let mut sprite_tags = Vec::new();
    let n = queue.len();
    for (k, part) in queue.iter().enumerate() {
        let sprite_depth = crate::compose::sprite_depth(part.priority, n - 1 - k);
        if let Some(Some(tag)) = tags.get(k) {
            sprite_tags.push((*tag, sprite_depth, part.fade));
        }
        let (pw, ph) = (part.width as i32, part.height as i32);
        let per_row = (part.width / 8).max(1) as usize;
        for row in 0..ph {
            let dy = part.y + row;
            if !(0..h as i32).contains(&dy) {
                continue;
            }
            let ty = if part.vflip { ph - 1 - row } else { row } as usize;
            for col in 0..pw {
                let dx = part.x + col;
                if !(0..w as i32).contains(&dx) {
                    continue;
                }
                let tx = if part.hflip { pw - 1 - col } else { col } as usize;
                let idx = part.tiles.get(part.first_tile + (ty / 8) * per_row + tx / 8).map_or(0, |t| t[(ty % 8) * 8 + tx % 8]);
                if idx == 0 {
                    continue;
                }
                let dst = dy as usize * w + dx as usize;
                if pixels[dst].is_none_or(|p| sprite_depth < p.depth) {
                    pixels[dst] = Some(PanelPixel {
                        color: part.palette[idx as usize & 15] & 0x7FFF,
                        kind: PanelPixelKind::Sprite(part.fade),
                        depth: sprite_depth,
                    });
                }
            }
        }
    }
    PendingCustomPanel {
        width: w,
        height: h,
        pixels,
        text,
        sprite_tags,
        right_aligned,
        clip_x: None,
        window_depth,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn third_row_chip_previews_show_the_selected_chip_art() {
        use saito_battle::content::{ChipCode, testing};
        use saito_battle::custom::screen::chip_slot;

        let mut b = Battle::new(testing::round_setup(testing::LINK_BATTLE, testing::stats(100)), testing::content());
        for _ in 0..240 {
            if b.custom.sides[0].screen.is_some() {
                break;
            }
            b.tick(&[saito_battle::input::PlayerTick::default(); 2], Default::default());
        }
        let mut screen = b.custom.sides[0].screen.expect("custom screen");
        let mut folder = b.custom.sides[0].folder;
        let chip = testing::chip_in(&b.content, testing::SUN_GUN_3);
        let mut bundle = Bundle::default();
        bundle.custom.layout.art = 0x100;
        bundle.custom.chip_art.push(saito_assets::ChipArt {
            key: saito_content_api::keys::local(testing::SUN_GUN_3).to_owned(),
            picture: Picture { palette: [0x1234; 16], tiles: Tiles { pixels: vec![1; Tiles::TILE] } },
            ..Default::default()
        });
        let game = crate::graphics::GameGraphics::new(bundle.into());
        let assets = game.view().bundle();
        let text = TextSink::new(crate::textlayer::Enhancements::NONE, None);
        let mut layer = ScreenLayer::new(0, &b);
        for index in 10..15 {
            let slot = chip_slot(index);
            folder.chips[index as usize] = Some(FolderChip::new(chip, ChipCode(0)));
            screen.slots[slot as usize].kind = SlotKind::Chip { index, regular: false };
            screen.chip_window_at(slot, &mut layer.chip_window, &folder, &b.screen_view(0));
            let view = View {
                b: &b,
                side: 0,
                screen: &screen,
                layer: Some(&layer),
                assets: &assets.custom,
                hud: &assets.hud,
                buttons: &VersionPictures::default(),
                button_letters: &VersionLetters::default(),
                emblem_palette: [0; 16],
                graphics: game.view(),
            };
            let window = Window::build(&view, &text, &mut Problems::default());
            let art = &assets.custom.chip_art[0].picture;
            assert_eq!(window.tiles.tile(window.layout.art), art.tiles.pixels, "chip picture in slot {slot}");
            assert_eq!(window.palettes[10], art.palette, "chip palette in slot {slot}");
        }
    }

    /// OK's cells, from where its cursor's corners go about it (EXE5's:
    /// at (88, 112), 3 pixels out): columns 11 to 13, rows 14 to 16.
    #[test]
    fn a_cursors_corners_go_about_its_cells() {
        let p = saito_assets::CursorPlace { x: 88, y: 112, corners: [[(2, 1, false, false), (2, 22, true, false), (20, 22, true, true), (20, 1, false, true)]; 2] };
        assert_eq!(cursor_cells(&p), [11, 14, 14, 17]);
        // EXE3's compact 6x6 cursor corners around OK (cols 11..14, rows 14..17) and ADD (cols 11..14, rows 17..19).
        let exe3_ok = saito_assets::CursorPlace { x: 0x5B, y: 0x75, corners: [[(0, 0, false, false), (0, 16, true, false), (11, 16, true, true), (11, 0, false, true)]; 2] };
        let exe3_add = saito_assets::CursorPlace { x: 0x5B, y: 0x8D, corners: [[(0, 0, false, false), (0, 16, true, false), (5, 16, true, true), (5, 0, false, true)]; 2] };
        assert_eq!(cursor_cells(&exe3_ok), [11, 14, 14, 17]);
        assert_eq!(cursor_cells(&exe3_add), [11, 17, 14, 19]);
        assert_eq!((slot_cell(0), slot_cell(HAND_SLOTS - 1)), ((1, 13), (9, 16)));
        assert_eq!((slot_cell_in(12, true), slot_cell_in(16, true)), ((1, 17), (9, 17)));
    }

    #[test]
    fn the_cross_windows_panel_rises_every_tick_through_the_originals_steps() {
        // EXE6's: from the tab's row (88) to rows 7, 3 and 0, every 3 ticks.
        let steps = [(0, 88), (3, 56), (6, 24), (9, 0)];
        let tops: Vec<Option<i32>> = (0..12).map(|t| rise_top(&steps, t)).collect();
        assert_eq!(tops, [None, Some(77), Some(67), Some(56), Some(45), Some(35), Some(24), Some(16), Some(8), None, None, None]);
    }

    #[test]
    fn what_the_rising_panel_leaves_of_a_box_is_the_box_but_the_panel() {
        let rise = Rise { top: 45, rect: Rect::new(0, 45, 88, 51) };
        let held = |r: Rect, x: i32, y: i32| (r.x..r.x + r.w).contains(&x) && (r.y..r.y + r.h).contains(&y);
        for r in [Rect::new(0, 0, 120, 160), Rect::new(20, 30, 100, 20), Rect::new(-8, 90, 40, 20), Rect::new(90, 0, 30, 40)] {
            let parts = rise.outside(r);
            for y in -10..170 {
                for x in -10..130 {
                    let n = parts.iter().filter(|p| held(**p, x, y)).count();
                    assert_eq!(n, usize::from(held(r, x, y) && !rise.holds(x, y)), "{r:?} at ({x}, {y})");
                }
            }
        }
    }

    #[test]
    fn the_window_slides_in_and_out_a_column_or_two_a_tick() {
        let ins: Vec<usize> = (1..=10).map(copied_in).collect();
        assert_eq!(ins, [2, 3, 5, 6, 8, 9, 11, 12, 14, 15]);
        let outs: Vec<usize> = (1..=10).map(cleared_out).collect();
        assert_eq!(outs, [1, 3, 4, 6, 7, 9, 10, 12, 13, 15]);
    }

    #[test]
    fn custom_window_blits_7x6_and_8x7_pictures_without_clipping() {
        for (cols, rows, tile_count) in [(7usize, 6usize, 42usize), (8usize, 7usize, 56usize)] {
            let mut palette = [0u16; 16];
            palette[1] = 0x001F;
            palette[2] = 0x03E0;
            // Distinct corner pixels so we confirm the very last tile at (cols - 1, rows - 1) blits.
            let mut pixels = vec![1u8; tile_count * Tiles::TILE];
            pixels[(tile_count - 1) * Tiles::TILE + 63] = 2;
            let picture = Picture { tiles: Tiles { pixels }, palette };
            assert_eq!(picture.tile_dims(), (cols, rows));
            assert_eq!(picture.tile_count(), tile_count);

            let art_base = 0x80u16;
            let mut map = vec![MapEntry::default(); COLUMNS * ROWS];
            let (ox, oy) = (2usize, 3usize);
            for r in 0..rows {
                for c in 0..cols {
                    let t = art_base + (r * cols + c) as u16;
                    map[(oy + r) * COLUMNS + (ox + c)] = MapEntry { tile: t, hflip: false, vflip: false, palette: 10 };
                }
            }
            let mut w = Window {
                rows: ROWS,
                slot_row: 13,
                map,
                tiles: LayerTiles::new(),
                palettes: [[0; 16]; 16],
                picture_known: None,
                picture_mark: None,
                record_mark: None,
                name: None,
                advance_names: Vec::new(),
                help: None,
                help_lines: Vec::new(),
                hd_art: None,
                hd_element: None,
                hd_form_names: Vec::new(),
                damage: None,
                labels: Vec::new(),
                codes: Vec::new(),
                form_name_tiles: Vec::new(),
                layout: saito_assets::CustomLayout { art: art_base, ..Default::default() },
                picture_tiles: CustomScreen::PICTURE_TILES as u16,
                shapes: Vec::new(),
                drawn_cells: vec![false; COLUMNS * ROWS],
                empty_icons: Vec::new(),
                blank_plates: Vec::new(),
                buttons_laid: Vec::new(),
                buttons: Vec::new(),
                element_framed: None,
                form_list: None,
                three_row: false,
            };
            w.palettes[10] = palette;
            w.put_picture(&picture);
            assert_eq!(w.picture_tiles as usize, tile_count);
            let block = w.block(w.art_tiles()).expect("picture block on map");
            assert_eq!((block.col, block.row, block.w, block.h), (ox, oy, cols, rows));

            let mut layer = Layer::new(1, 3);
            w.draw(&mut layer, Placement::IN);
            let first_px = (oy * 8) * crate::compose::WIDTH + (ox * 8);
            let last_px = (oy * 8 + rows * 8 - 1) * crate::compose::WIDTH + (ox * 8 + cols * 8 - 1);
            assert_eq!(layer.pixels[first_px], 0x001F);
            assert_eq!(layer.pixels[last_px], 0x03E0);
        }
    }

    #[test]
    fn exe3_high_art_advance_names_fit_without_wrapping_or_panicking() {
        // EXE3 places its 8x7 chip art at 0x1C8..0x1FF. During a Program Advance
        // with 4, 5, or 6 picks, names at `art + 18 * k` reach up to tile 0x233.
        // Previously LAYER_TILES = 0x200 caused the 4th pick (k=3, 0x1FE..0x20F)
        // to wrap onto window frame tiles 0..15 (S-181) and the 5th pick (k=4,
        // 0x210) to panic in LayerTiles::put (S-183).
        let mut tiles = LayerTiles::new();
        // Seed window frame tiles 1..16 with a distinct sentinel color.
        tiles.fill(WINDOW_TILE, 16, 9);

        let exe3_art = 0x1C8u16;
        let stride = (2 * ADVANCE_NAME_CELLS) as u16;
        for k in 0..6u16 {
            let at = exe3_art + stride * k;
            let color = (k as u8) + 1;
            let name_tiles = Tiles { pixels: vec![color; stride as usize * Tiles::TILE] };
            tiles.put(at, &name_tiles);
            for offset in 0..stride {
                assert!(
                    tiles.tile(at + offset).iter().all(|&px| px == color),
                    "PA pick {k} tile 0x{:X} must hold its own pixels without wrapping onto window frame tiles",
                    at + offset
                );
            }
        }
        // Window frame tiles 1..16 must remain intact.
        for t in WINDOW_TILE..WINDOW_TILE + 16 {
            assert!(tiles.tile(t).iter().all(|&px| px == 9));
        }

        // Out-of-range writes past LAYER_TILES must be a safe no-op, never panicking.
        let past_end = LAYER_TILES as u16 + 16;
        tiles.put(past_end, &Tiles { pixels: vec![3; Tiles::TILE] });
        tiles.fill(past_end, 4, 5);
    }

    #[test]
    fn exe3_mirrored_chip_window_keeps_code_element_digits_upright() {
        // EXE3 places element/digits (0x15C..0x166) before slots (0x166) and code/name/art (0x1B6..0x200) after.
        // Previously `tiles_box(l.name..l.slots)` was empty, omitting the chip window from `upright()` and mirroring
        // the chip art and `[code, element, digits]` bar in spectator view.
        let layout = saito_assets::CustomLayout {
            element: 0x15C,
            digits: 0x160,
            slots: 0x166,
            column_icons: 0x1A2,
            code: 0x1B6,
            name: 0x1B8,
            art: 0x1C8,
            column_columns: [11, 14],
            ..Default::default()
        };
        let mut map = vec![MapEntry::default(); COLUMNS * ROWS];
        let mut put_box = |c0: usize, r0: usize, w: usize, h: usize, first: u16| {
            for r in 0..h {
                for c in 0..w {
                    map[(r0 + r) * COLUMNS + (c0 + c)].tile = first + (r * w + c) as u16;
                }
            }
        };
        put_box(1, 1, 8, 2, layout.name);
        put_box(1, 3, 8, 7, layout.art);
        put_box(1, 10, 1, 2, layout.code);
        put_box(3, 10, 2, 2, layout.element);
        put_box(6, 10, 3, 2, layout.digits);
        put_box(1, 12, 7, 1, 0x0F); // CHIP SELECT label on row 12
        put_box(1, 13, 10, 6, layout.slots);

        let w = Window {
            rows: ROWS,
            slot_row: 13,
            map,
            tiles: LayerTiles::new(),
            palettes: [[0; 16]; 16],
            picture_known: None,
            picture_mark: None,
            record_mark: None,
            name: None,
            advance_names: Vec::new(),
            help: None,
            help_lines: Vec::new(),
            hd_art: None,
            hd_element: None,
            hd_form_names: Vec::new(),
            damage: None,
            labels: Vec::new(),
            codes: Vec::new(),
            form_name_tiles: Vec::new(),
            layout,
            picture_tiles: 56,
            shapes: Vec::new(),
            drawn_cells: vec![false; COLUMNS * ROWS],
            empty_icons: Vec::new(),
            blank_plates: Vec::new(),
            buttons_laid: Vec::new(),
            buttons: Vec::new(),
            element_framed: None,
            form_list: None,
            three_row: false,
        };
        let mut assets = CustomScreen::default();
        assets.labels.push(saito_assets::WindowLabel { name: "chip-select".into(), first: 0x0F, last: 0x15, top: 3, bottom: 6, letters: vec![4] });
        let blocks = w.upright(&assets, Placement::IN);
        let chip_block = blocks.first().expect("EXE3 chip window must be an upright block");
        assert_eq!(chip_block.area, Rect::new(8, 0, 64, 96), "EXE3 chip preview block must cover cols 1..9, rows 0..12");
        assert_eq!(chip_block.frame, chip_block.area, "EXE3 chip preview block must shift by +160 to align with col 0/9 borders");
        // Verify code (col 1, x=8), element (cols 3..5, x=24), digits (cols 6..9, x=48) stay upright at x=168..232.
        let mirror = crate::seat::Mirror::new(blocks);
        let code_m = mirror.item(TextItem::new("F", Role::Cell, Rect::new(8, 80, 8, 16), 1, None));
        let elem_m = mirror.item(TextItem::new("E", Role::Cell, Rect::new(24, 80, 16, 16), 1, None));
        let dmg_m = mirror.item(TextItem::new("50", Role::Cell, Rect::new(48, 80, 24, 16), 1, None));
        assert_eq!(code_m[0].rect.x, 168);
        assert_eq!(elem_m[0].rect.x, 184);
        assert_eq!(dmg_m[0].rect.x, 208);

        // Verify pixel-level mirroring on Layer:
        // - Pixel art (`x=8..72`) stays upright at `x=168..232` (not horizontally flipped).
        // - Col 9 right border (`x=72..78`) mirrors to left border `x=162..168`, col 0 left border (`x=2..8`) mirrors
        //   to right border `x=232..238`, matching row 12's bottom card border (`x=2..78` -> `x=162..238`) with no seam.
        let mut src = Layer::new(0, 0);
        let mut dst = Layer::new(0, 0);
        src.drawn = true;
        dst.drawn = true;
        const WHITE: u16 = 0x7FFF;
        const BLACK: u16 = 0x1084;
        const PINK: u16 = 0x733F;
        const ART_L: u16 = 0x001F;
        const ART_R: u16 = 0x03E0;
        const RIM: u16 = 0x624E;
        let put = |layer: &mut Layer, x: usize, y: usize, color: u16| {
            layer.put_pixel(x, y, (color, false, Anchor::TOP_LEFT));
        };
        // Row y=30 (middle of chip art): white(0..2), black(2), pink(3..8), art(8..72), pink(72..77), black(77), white(78..86), rim(86..88).
        for x in 0..88 {
            let c = match x {
                0..2 | 78..86 => WHITE,
                2 | 77 => BLACK,
                3..8 | 72..77 => PINK,
                8 => ART_L,
                71 => ART_R,
                9..71 => 0x0421,
                _ => RIM,
            };
            put(&mut src, x, 30, c);
        }
        // Row y=97 (row 12 bottom black border of card: x=2..78).
        for x in 2..78 {
            put(&mut src, x, 97, BLACK);
        }
        mirror.layer(&src, &mut dst);
        let at = |x: usize, y: usize| dst.pixels[y * dst.width + x];
        // Outer rim & white panel from col 10 + col 9 mirror cleanly on the left (`152..162`).
        assert_eq!(at(152, 30), RIM);
        assert_eq!(at(160, 30), WHITE);
        assert_eq!(at(161, 30), WHITE);
        // Left card border (`162` black, `163..168` pink) mirrored from col 9.
        assert_eq!(at(162, 30), BLACK);
        for x in 163..168 {
            assert_eq!(at(x, 30), PINK, "left pink margin at x={x}");
        }
        // Pixel chip art stays upright (`ART_L` on left at 168, `ART_R` on right at 231).
        assert_eq!(at(168, 30), ART_L);
        assert_eq!(at(231, 30), ART_R);
        // Right card border (`232..237` pink, `237` black, `238..240` white) mirrored from col 0, no double border.
        for x in 232..237 {
            assert_eq!(at(x, 30), PINK, "right pink margin at x={x}");
        }
        assert_eq!(at(237, 30), BLACK);
        assert_eq!(at(238, 30), WHITE);
        // Row 12 bottom card border aligns pixel-exact with the left (`162`) and right (`237`) edges.
        assert_eq!(at(161, 97), crate::compose::CLEAR);
        assert_eq!(at(162, 97), BLACK);
        assert_eq!(at(237, 97), BLACK);
        assert_eq!(at(238, 97), crate::compose::CLEAR);
    }

    #[test]
    fn name_item_uses_fitted_dialogue_without_shadow_when_layout_uses_dialogue_font() {
        let n = saito_assets::DialogueFont::TILED_WIDTH * saito_assets::DialogueFont::TILED_HEIGHT;
        let mut g1 = vec![1u8; n]; // ground = 1
        g1[3 * 8 + 2] = 3; // ink = 3
        let mut hud = Hud {
            dialogue_font: saito_assets::DialogueFont { pixels: g1, advances: vec![8], chars: vec!["A".into()] },
            ..Hud::default()
        };
        hud.layout.font_outlined = true;
        let mut map = vec![MapEntry::default(); COLUMNS * ROWS];
        map[COLUMNS + 1] = MapEntry { tile: 0x1B8, hflip: false, vflip: false, palette: 9 };
        let mut palettes = [[0u16; 16]; 16];
        palettes[9][1] = 0x67BE; // cream plate
        palettes[9][2] = 0x56B5; // corner AA silver
        palettes[9][3] = 0x14A5; // charcoal ink
        let w = Window {
            rows: ROWS,
            slot_row: 13,
            tiles: LayerTiles::new(),
            map,
            palettes,
            layout: saito_assets::CustomLayout { name: 0x1B8, name_uses_dialogue_font: true, ..saito_assets::CustomLayout::default() },
            name: Some(("BigBomb".into(), NAME_CELLS)),
            help: None,
            help_lines: Vec::new(),
            advance_names: Vec::new(),
            damage: None,
            labels: Vec::new(),
            codes: Vec::new(),
            form_name_tiles: Vec::new(),
            record_mark: None,
            picture_mark: None,
            picture_known: None,
            hd_art: None,
            hd_element: None,
            hd_form_names: Vec::new(),
            picture_tiles: 56,
            shapes: Vec::new(),
            drawn_cells: vec![false; COLUMNS * ROWS],
            empty_icons: Vec::new(),
            blank_plates: Vec::new(),
            buttons_laid: Vec::new(),
            buttons: Vec::new(),
            element_framed: None,
            form_list: None,
            three_row: false,
        };
        let vf = crate::vfont::VectorFont::bundled();
        let mut sink = TextSink::new(crate::textlayer::Enhancements::ALL, Some(&vf));
        w.name_item(&hud, &mut sink, Placement::IN);
        let items = sink.into_items();
        assert_eq!(items.len(), 1);
        let (_, item) = &items[0];
        assert_eq!(item.role, Role::FittedDialogue);
        assert_eq!(item.face, 0x14A5);
        assert_eq!(item.shadow, None);
        assert!(item.ink.is_none(), "EXE2 chip name uses thin DialogueFont, not outlined HudFont8x16");
    }

    #[test]
    fn slot_code_face_selects_thin_font_for_narrow_rom_glyphs() {
        let cell = |w: u8| {
            Some(saito_assets::letters::CellLetter {
                face: [6, 1, w, 5],
                fill: vec![4; 5],
                rim: None,
                shadow: None,
            })
        };
        // EXE2-like 4x5 glyphs (median width 4) -> ThinSlotCodes
        let mut narrow = saito_assets::letters::GlyphLetters::default();
        narrow.glyphs = vec![cell(4), cell(4), cell(4), cell(1), cell(5)];
        assert_eq!(slot_code_face(&narrow), crate::numbers::Face::ThinSlotCodes);

        // EXE3-EXE6-like 6x5 glyphs (median width 6) -> SlotCodes
        let mut wide = saito_assets::letters::GlyphLetters::default();
        wide.glyphs = vec![cell(6), cell(6), cell(6), cell(2), cell(7)];
        assert_eq!(slot_code_face(&wide), crate::numbers::Face::SlotCodes);

        // Empty fallback -> SlotCodes
        assert_eq!(slot_code_face(&saito_assets::letters::GlyphLetters::default()), crate::numbers::Face::SlotCodes);
    }

    #[test]
    fn oss_mirrored_hand_block_keeps_full_width_when_edge_slots_are_empty() {
        let rows = 22usize;
        let slot_row = 15usize;
        let mut map = vec![MapEntry::default(); COLUMNS * rows];
        let mut tiles = LayerTiles::new();
        let mut palettes = [[0u16; 16]; 16];
        palettes[9][1] = 0x77BD; // tray light-gray
        palettes[9][14] = 0x35AD; // empty slot dark interior
        palettes[11][2] = 0x1084; // chip icon dark outline

        // Tray background tile (color 1 everywhere).
        let tray_tile = saito_assets::Tiles { pixels: vec![1u8; saito_assets::Tiles::TILE] };
        tiles.put(1, &tray_tile);
        for cell in &mut map {
            *cell = MapEntry { tile: 1, hflip: false, vflip: false, palette: 9 };
        }
        // Empty slot icon (16x16 = 4 tiles): 1px tray-color border (color 1) around dark interior (color 14).
        let mut empty_px = vec![14u8; 4 * saito_assets::Tiles::TILE];
        for t in 0..4 {
            let (tx, ty) = ((t % 2) * 8, (t / 2) * 8);
            for y in 0..8 {
                for x in 0..8 {
                    let (gx, gy) = (tx + x, ty + y);
                    if gx == 0 || gx == 15 || gy == 0 || gy == 15 {
                        empty_px[t * saito_assets::Tiles::TILE + y * 8 + x] = 1;
                    }
                }
            }
        }
        let empty_icon = saito_assets::Tiles { pixels: empty_px };
        // Filled chip icon (16x16): dark border (color 2).
        let chip_icon = saito_assets::Tiles { pixels: vec![2u8; 4 * saito_assets::Tiles::TILE] };
        tiles.put(10, &chip_icon);
        tiles.put(14, &empty_icon);
        for s in 0..HAND_SLOTS {
            let (cx, cy) = slot_cell_in_row(s, false, slot_row);
            let (base, pal) = if s == 0 { (10u16, 11u8) } else { (14u16, 9u8) };
            for dy in 0..2 {
                for dx in 0..2 {
                    map[(cy + dy) * COLUMNS + (cx + dx)] = MapEntry { tile: base + (dy * 2 + dx) as u16, hflip: false, vflip: false, palette: pal };
                }
            }
        }

        let w = Window {
            rows,
            slot_row,
            map,
            tiles,
            palettes,
            picture_known: None,
            picture_mark: None,
            record_mark: None,
            name: None,
            advance_names: Vec::new(),
            help: None,
            help_lines: Vec::new(),
            hd_art: None,
            hd_element: None,
            hd_form_names: Vec::new(),
            damage: None,
            labels: Vec::new(),
            codes: Vec::new(),
            form_name_tiles: Vec::new(),
            layout: saito_assets::CustomLayout {
                name: 0x1AC,
                art: 0x1BC,
                code: 0x1AA,
                element: 0x150,
                digits: 0x154,
                slots: 0x15A,
                column_icons: 0x196,
                slot_row: Some(slot_row as u8),
                ..saito_assets::CustomLayout::default()
            },
            picture_tiles: 56,
            shapes: Vec::new(),
            drawn_cells: vec![false; COLUMNS * rows],
            empty_icons: Vec::new(),
            blank_plates: Vec::new(),
            buttons_laid: Vec::new(),
            buttons: Vec::new(),
            element_framed: None,
            form_list: None,
            three_row: false,
        };

        let blocks = w.upright(&CustomScreen::default(), Placement::IN);
        let hand = blocks.iter().find(|b| b.area.y == 8 * slot_row as i32).expect("hand block");
        assert_eq!(hand.area, Rect::new(8, 120, 80, 48));
        let mirror = crate::seat::Mirror::new(blocks).spanning(120);
        // Slot 4's empty-icon shape must move intact to mirrored slot 4 (x=96..112) without emitting a flipped copy over slot 0 (x=32..48).
        let drawn = crate::textlayer::Drawn { pieces: Vec::new(), cells: None, off: None, hash: 0 };
        let slot4_empty = crate::shapes::item(drawn, (72, 120), (16, 16));
        let out = mirror.item(slot4_empty);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].rect, Rect::new(96, 120, 16, 16));
    }

    #[test]
    fn exe6_beast_out_button_and_chip_preview_follow_active_beast_version_hd_art() {
        use saito_battle::content::{ChipCode, testing};

        let mut b = Battle::new(testing::round_setup(testing::LINK_BATTLE, testing::stats(1000)), testing::content());
        for _ in 0..240 {
            if b.custom.sides[0].screen.is_some() {
                break;
            }
            b.tick(&[saito_battle::input::PlayerTick::default(); 2], Default::default());
        }
        let mut screen = b.custom.sides[0].screen.expect("custom screen");
        let beast_button = b.content.defs.buttons.iter().position(|d| d.view == Some(ButtonView::ChipPicture)).expect("beast_out button");
        let beast_chip = b.roles().try_chip(saito_battle::content::ChipRole::ButtonChip).expect("beastout chip");

        let make_png = |rgb: [u8; 3]| {
            let page = rgb.repeat(1920 * 1080);
            let mut bytes = Vec::new();
            let mut encoder = png::Encoder::new(&mut bytes, 1920, 1080);
            encoder.set_color(png::ColorType::Rgb);
            encoder.write_header().unwrap().write_image_data(&page).unwrap();
            bytes
        };
        let gregar_png = make_png([40, 120, 220]);
        let falzar_png = make_png([220, 60, 40]);
        let archive = std::env::temp_dir().join(format!("saito-custom-beastout-hd-{}.dat", std::process::id()));
        let mut archive_bytes = Vec::with_capacity(gregar_png.len() + falzar_png.len());
        archive_bytes.extend_from_slice(&gregar_png);
        archive_bytes.extend_from_slice(&falzar_png);
        std::fs::write(&archive, &archive_bytes).unwrap();

        let mut bundle = Bundle::default();
        let make_btn = || saito_assets::ButtonPictures {
            width: 4,
            height: 2,
            picture: Picture { tiles: Tiles { pixels: vec![1; 42 * Tiles::TILE] }, palette: [0x1111; 16] },
            ..Default::default()
        };
        bundle.custom.versioned.base_version = "falzar".into();
        bundle.custom.versioned.base.buttons.push(("beast_out".into(), make_btn()));
        bundle.custom.versioned.versions.push((
            "gregar".into(),
            VersionPictures { buttons: vec![("beast_out".into(), make_btn())], ..Default::default() },
        ));
        let mut hd = saito_assets::HdChipArtIndex { archive: archive.clone(), ..Default::default() };
        hd.gallery_pictures.insert("beastout-gregar".into(), (0, gregar_png.len() as u32));
        hd.gallery_pictures.insert("beastout-falzar".into(), (gregar_png.len() as u64, falzar_png.len() as u32));
        bundle.custom.hd_chip_art = Some(hd);

        let game = crate::graphics::GameGraphics::new(bundle.into());
        let assets = game.view().bundle();
        let hd_off = TextSink::new(crate::textlayer::Enhancements::NONE, None);
        let hd_on = TextSink::new(crate::textlayer::Enhancements { hd_chip_art: true, ..crate::textlayer::Enhancements::NONE }, None);
        let mut layer = ScreenLayer::new(0, &b);

        // 1. Hovering Beast Out button (base version = Falzar): OFF -> None, ON -> Falzar red.
        screen.slots[SPECIAL_SLOT as usize].kind = SlotKind::Button { button: saito_battle::content::ButtonHandle(beast_button as u16), cell: ButtonCell::Only };
        layer.chip_window.slot = SPECIAL_SLOT;
        let build = |b: &Battle, screen: &Screen, layer: &ScreenLayer, text: &TextSink| {
            let view = View {
                b,
                side: 0,
                screen,
                layer: Some(layer),
                assets: &assets.custom,
                hud: &assets.hud,
                buttons: button_pictures(b, &assets.custom, 0),
                button_letters: button_letters(b, &assets.custom, 0),
                emblem_palette: [0; 16],
                graphics: game.view(),
            };
            Window::build(&view, text, &mut Problems::default())
        };
        assert!(build(&b, &screen, &layer, &hd_off).hd_art.is_none());
        let falzar_btn = build(&b, &screen, &layer, &hd_on).hd_art.expect("Falzar HD art on Beast Out button");
        assert_eq!(&falzar_btn.rgba[..4], &[220, 60, 40, 255]);

        // 2. Switching the side's active version to Gregar switches Beast Out button HD art to Gregar blue.
        b.setup.players[0]
            .set_fact(&b.content, "version", &[saito_battle::rules::Fact::Name("gregar")])
            .expect("set gregar version");
        let gregar_btn = build(&b, &screen, &layer, &hd_on).hd_art.expect("Gregar HD art on Beast Out button");
        assert_eq!(&gregar_btn.rgba[..4], &[40, 120, 220, 255]);

        // 3. Viewing the BeastOut chip itself via chip_name_and_art also uses the active Beast version.
        screen.slots[0].kind = SlotKind::Chip { index: 0, regular: false };
        layer.chip_window.slot = 0;
        layer.chip_window.last_chip = Some(FolderChip::new(beast_chip, ChipCode(26)));
        let gregar_chip = build(&b, &screen, &layer, &hd_on).hd_art.expect("Gregar HD art on BeastOut chip");
        assert_eq!(&gregar_chip.rgba[..4], &[40, 120, 220, 255]);
        let _ = std::fs::remove_file(&archive);
    }
}
