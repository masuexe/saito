//! The battle HUD: the player's HP box, the custom gauge and the chip name
//! on the HUD layer (the game's priority: 1, EXE4's 0); the mugshot, the
//! opponent's HP, the chip icons over the navis and the banners as sprites.
//!
//! The rolling numbers are presentation state the engine doesn't keep, so
//! `HudState` follows them tick by tick (`sub_801C840`, `sub_801C168`).

pub(crate) mod real_op;

use crate::audit::Problems;
use crate::compose::{Anchor, Layer, SpritePart};
use crate::fonts;
use crate::seat::{At, Seat, Shows};
use crate::objects::{SpriteList, View, project_hud, project_hud_fine};
use crate::smooth::Smooth;
use crate::textlayer::{Align, Plane, Rect, TextItem, TextSink};
use crate::vfont::{LetteringFont, Lettering, Role};
use saito_assets::letters::Digits;
use saito_assets::{Bundle, Hud, MapEntry, Palette, TelopLook, TelopTiles, Tiles};
use saito_battle::Battle;
use saito_battle::actor::status;
use saito_battle::transform::{SequencerState, TransformPhase};
use saito_battle::battle::{fight, mode, top};
use saito_battle::content::{BannerId, ChipFlags, ChipIcons, StatRole};
use saito_battle::kinds::player::{Emotion, EmotionRole, emotion_of_stats, emotion_role};
use saito_content_api::{ChipHandle, FieldValue, FormHandle, NaviHandle, Registry};
use saito_battle::hud::{Banner, HpNumber};
use saito_battle::object::ObjectRef;
use saito_battle::perspective::{ShownTelop, TelopName};

/// The player navi's action while it stands waiting for input.
const FULL: u16 = saito_battle::hud::CustomGauge::FULL;

/// HUD presentation state that rolls from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct HudState {
    hp: Option<RollingHp>,
    /// The local console's HP numbers under objects, by place.
    hp_numbers: [Option<HpNumberShown>; HpNumber::PLACES],
    /// The HUD's animation counter (`eStruct2035280` +0): "Cstmzing..."
    /// counts it from 0 around 0x40 while it waits, and every draw of the
    /// full gauge counts it on, around 0x70 (`sub_801CA28`, `sub_801C4E4`).
    /// The full gauge's stripes and its "L or R" go by it, from wherever
    /// the last wait left it. EXE1/OSS have a separate gauge counter
    /// (HUD +6), unaffected by waiting. Its 16-tick cycle also divides 0x70.
    frame: u8,
    /// BR4J 0x080157D8 advances independently of the full gauge.
    real_op_tick: u8,
    /// BR4J HUD +0x32, independent of the slot cursor phase.
    shuffle_remaining: u8,
    /// BR4J HUD +0x1F and +0x30. The chip info viewer blinks only
    /// the inspected name, restarting the phase on a slot change.
    inspected_chip: Option<(u8, u8)>,
    /// The mugshot's mood and its change blink.
    mood: Option<Mood>,
    /// The navi the emotion window shows, and its blink as it changes.
    navi_face: NaviFace,
    /// As of the previous tick: whether the round was decided (the HUD
    /// thins out a frame after the decision) and the gauge was running.
    was_over: bool,
    gauge_was_on: bool,
    is_over: bool,
    gauge_is_on: bool,
    /// The custom screen showed the form chosen there in the emotion window
    /// as it was last up (EXE6's Beast Out and Crosses: `eStruct2035280`
    /// +0x4C, which takes the window down as the screen closes; EXE5's soul
    /// choice shows none).
    form_face_shown: bool,
    /// What last loaded the sprite tiles and the palette the banners share
    /// with the telops (`TelopTiles`: EXE4's).
    shared: SharedLoads,
}

/// What loaded a part of the sprite tiles or the palette the banners
/// share with the telops (`TelopTiles`) last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Load {
    #[default]
    Nothing,
    /// A banner as it started (0x0801617E): its glyphs, the banners'
    /// palette.
    Banner(BannerId),
    /// A telop as it started (0x0801650C): its name, the '×' and '2'
    /// pieces, the telops' palette.
    Telop(TelopName),
    /// "PAUSE" as it started (0x080166BC): its tiles, the banners' palette
    /// where the graphics say (`pause_loads_banner_palette`).
    Pause,
}

/// The loads into the tiles and the palette the banners share with the
/// telops, as the HUD starts its pieces, and what showed the tick before
/// (to see each start).
#[derive(Clone, Copy, Debug, Default)]
struct SharedLoads {
    /// The right-hand telop's name tiles.
    right: Load,
    /// The '×' and '2' pieces' tiles.
    signs: Load,
    palette: Load,
    was_banner: Option<(BannerId, u8)>,
    /// The telops (`Battle::telops_for`: the banner block's, the other
    /// player's block's), each with its block's step.
    was_telops: [Option<(ShownTelop, u8)>; 2],
    was_used: Option<(ChipHandle, u8)>,
    was_paused: bool,
}

impl SharedLoads {
    /// Follow a tick: "PAUSE" (the fight's state), a banner (the flow's),
    /// a telop on the banner block, one on the other player's block and the
    /// other player's used chip (the navis' chips), in the order a tick
    /// starts them; each start loads what it shares (the original reloads
    /// nothing while a piece shows), on `local`'s console.
    fn tick(&mut self, b: &Battle, local: u8) {
        let paused = b.round.mode == mode::FIGHTING && b.fight.state == fight::PAUSE;
        if paused && !self.was_paused {
            self.palette = Load::Pause;
        }
        self.was_paused = paused;
        let restarted = |step: u8, was: Option<u8>| was.is_some_and(|w| step == 0 && w != 0);
        let telops = b.telops_for(local);
        let step = b.banner_block_for(local).step;
        let banner = b.banner_for(local).filter(|_| telops[0].is_none());
        if let Some(id) = banner
            && (self.was_banner.map(|(w, _)| w) != Some(id) || restarted(step, self.was_banner.map(|(_, s)| s)))
        {
            (self.right, self.signs, self.palette) = (Load::Banner(id), Load::Banner(id), Load::Banner(id));
        }
        self.was_banner = banner.map(|id| (id, step));
        for (k, telop) in telops.into_iter().enumerate() {
            let was = self.was_telops[k];
            self.was_telops[k] = telop.map(|(t, block)| (t, block.step));
            if let Some((t, block)) = telop
                && (was.map(|(w, _)| w) != Some(t) || restarted(block.step, was.map(|(_, s)| s)))
            {
                self.telop_started(t.name, t.remote);
            }
        }
        let used = b.used_chip_for(local);
        if let Some(u) = used
            && self.was_used.is_none_or(|(chip, ticks)| chip != u.chip || u.ticks > ticks)
        {
            self.telop_started(TelopName::Chip(u.chip), true);
        }
        self.was_used = used.map(|u| (u.chip, u.ticks));
    }

    /// A telop's start (0x0801650C): its name into its place's tiles, the
    /// '×' and '2' pieces, the telops' palette.
    fn telop_started(&mut self, name: TelopName, right: bool) {
        if right {
            self.right = Load::Telop(name);
        }
        (self.signs, self.palette) = (Load::Telop(name), Load::Telop(name));
    }
}

/// The glyphs of the banner and of the right-hand telop that the other's
/// loads have made (`TelopTiles`: EXE4's banners and telops share sprite
/// tiles 0x380 to 0x387), and the palette each shows where the other
/// loaded the one they share. Made before the frame's sprites, whose parts
/// borrow its tiles.
#[derive(Default)]
pub struct SharedGlyphs {
    tiles: Tiles,
    /// The emotion window's count box, its digits taken off (the enhanced
    /// mode's count in the numbers' font: `count_blank`).
    count_blank: Tiles,
    /// The banner's glyphs (by number) drawn from `tiles` (from their first
    /// tile there).
    banner: Vec<(usize, usize)>,
    /// The right-hand telop's name glyphs drawn from `tiles`.
    right: Vec<(usize, usize)>,
    /// A telop's '×' and '2' drawn from `tiles` (their first tiles there).
    signs: Option<[usize; 2]>,
    /// The palette the banner shows, and the telops', where not their own.
    banner_palette: Option<Palette>,
    telop_palette: Option<Palette>,
    /// Tiles the HUD makes as it draws (a flipped count box with its digits
    /// upright: `upright_count`), for its sprites to borrow.
    made: MadeTiles,
}

/// Tiles made while a frame is drawn, kept for its sprites to borrow: a few
/// slots, each filled once.
pub struct MadeTiles {
    slots: Vec<std::cell::OnceCell<Tiles>>,
    used: std::cell::Cell<usize>,
}

impl Default for MadeTiles {
    fn default() -> MadeTiles {
        // (A frame makes one at most: the right seat's count box.)
        MadeTiles { slots: (0..2).map(|_| std::cell::OnceCell::new()).collect(), used: std::cell::Cell::new(0) }
    }
}

impl MadeTiles {
    /// Keep `tiles` for the frame; none once every slot is filled.
    fn make(&self, tiles: Tiles) -> Option<&Tiles> {
        let slot = self.slots.get(self.used.get())?;
        self.used.set(self.used.get() + 1);
        slot.set(tiles).ok()?;
        slot.get()
    }
}

impl SharedGlyphs {
    /// Make up a glyph of two tiles; its first tile in `tiles`.
    fn push(&mut self, halves: [(&Tiles, usize); 2]) -> usize {
        let first = self.tiles.len();
        for (tiles, t) in halves {
            let px = tiles.pixels.get(t * Tiles::TILE..(t + 1) * Tiles::TILE).unwrap_or(&[0; Tiles::TILE]);
            self.tiles.pixels.extend_from_slice(px);
        }
        first
    }

    /// A telop's style in the palette the telops show (the banners', where
    /// a banner or "PAUSE" loaded it last).
    fn telop_style<'a>(&self, style: TelopStyle<'a>) -> TelopStyle<'a> {
        TelopStyle { palette: self.telop_palette.unwrap_or(style.palette), ..style }
    }

    /// Draw a telop's '×' and '2' (its parts `at` and `at + 1`) from the
    /// made-up tiles.
    fn patch_signs<'a>(&'a self, group: &mut [SpritePart<'a>], at: Option<usize>) {
        if let (Some(at), Some(made)) = (at, self.signs) {
            for (k, first) in made.into_iter().enumerate() {
                if let Some(part) = group.get_mut(at + k) {
                    (part.tiles, part.first_tile) = (&self.tiles, first);
                }
            }
        }
    }

    /// Draw a group's glyphs from the made-up tiles: glyph `k` of `made` is
    /// the group's part `at + k`, of its first `count`.
    fn patch<'a>(&'a self, group: &mut [SpritePart<'a>], made: &[(usize, usize)], at: usize, count: usize) {
        for &(k, first) in made.iter().filter(|(k, _)| *k < count) {
            if let Some(part) = group.get_mut(at + k) {
                (part.tiles, part.first_tile) = (&self.tiles, first);
            }
        }
    }
}

/// Which of a banner's glyph tiles (two a glyph: its top, its bottom) is its
/// VRAM tile `o` from its first: its twenty glyphs are five 32x16 sprites,
/// each four tiles of tops then four of bottoms (0x0801617E's transfers).
fn banner_tile(o: usize) -> usize {
    2 * (4 * (o / 8) + o % 4) + (o % 8) / 4
}

/// What the banners and the telops show of each other's loads this frame
/// (`TelopTiles`): the tiles a load put where the other's glyphs are (a
/// banner's 40 tiles from `banner` as five 32x16 sprites: tile `o` glyph
/// 4 (o / 8) + o % 4, its top half for o % 8 < 4; a telop's name two
/// tiles a glyph from its place's tile, padded to eight with glyph 0; the
/// '×' and '2' pieces a 16x16 sprite), and the palette. `seat`'s console's
/// (`state` its HUD's), of the pieces it draws.
pub fn shared_glyphs<'a>(
    b: &Battle,
    assets: &'a Bundle,
    graphics: &crate::graphics::Graphics<'a>,
    state: &HudState,
    seat: Seat,
    text: &TextSink,
    problems: &mut Problems,
) -> SharedGlyphs {
    let mut out = SharedGlyphs::default();
    if text.draws_numbers() {
        out.count_blank = assets.hud.letters.counts.blank.clone();
    }
    let hud = &assets.hud;
    let Some((look, t)) = hud.layout.telop.as_ref().and_then(|l| l.tiles.map(|t| (l, t))) else { return out };
    let s = &state.shared;
    let local = seat.side;
    let version = graphics.theme_version(b, local);
    let banner_palette = matches!(s.palette, Load::Banner(_)) || s.palette == Load::Pause && t.pause_loads_banner_palette;
    out.telop_palette = banner_palette.then_some(hud_banner_palette(hud, version));
    out.banner_palette = matches!(s.palette, Load::Telop(_)).then_some(look.palette);
    // A telop's name glyphs, as its start renders them (none in the enhanced
    // mode, whose name is the text layer's).
    let name_tiles = |name: TelopName, problems: &mut Problems| -> Option<Vec<(&'a Tiles, usize)>> {
        let codes = match name {
            TelopName::Chip(chip) => {
                let words = text.strings.chip_name(&b.content, chip);
                if text.takes(words, Role::Cell) {
                    return None;
                }
                name_glyphs(b, hud, words, chip, problems)
            }
            TelopName::Escape => {
                let words = text.strings.escape_name(&b.content);
                if text.takes(words, Role::Cell) {
                    return None;
                }
                let (glyphs, missing) = fonts::cell_glyphs(hud, words);
                if missing.is_empty() { glyphs } else { fonts::cell_glyphs(hud, "Escape").0 }
            }
            TelopName::Hidden => {
                if text.takes("????", Role::Cell) {
                    return None;
                }
                fonts::cell_glyphs(hud, "????").0
            }
            TelopName::Unknown => Vec::new(),
        };
        Some((0..8).map(|k| fonts::cell_glyph(hud, codes.get(k).copied().unwrap_or(0))).collect())
    };
    let in_banner = |tile: u16| tile.checked_sub(t.banner).filter(|&o| o < TelopTiles::BANNER_TILES).map(|o| o as usize);
    let telops = telops_of(b, seat);
    // The right-hand telop's name where a banner loaded over it.
    let right_shown = b.used_chip_for(local).is_some() || telops.iter().flatten().any(|(x, _)| x.remote);
    if right_shown
        && let Load::Banner(id) = s.right
        && let Some((_, layout, _)) = crate::lookups::banner(graphics, &b.content, id, problems)
    {
        // (A glyph whose two tiles the banner's load covers: EXE4's first
        // two, tiles 0x384 to 0x387, whose glyphs fall in or out whole.)
        for k in 0..(TelopTiles::NAME_TILES / 2) as usize {
            let tiles = [t.names[1] + 2 * k as u16, t.names[1] + 2 * k as u16 + 1];
            let (Some(top), Some(bottom)) = (in_banner(tiles[0]), in_banner(tiles[1])) else { continue };
            let first = out.push([(&layout.glyphs, banner_tile(top)), (&layout.glyphs, banner_tile(bottom))]);
            out.right.push((k, first));
        }
    }
    // A telop's '×' and '2' (either place's: one 16x16 sprite at `signs`,
    // the '×' its left column, 0x08015522) where a banner loaded over them.
    // (With the strings laid out, the telops keep their glyphs: their names
    // are the text layer's.)
    let telop_shown = b.used_chip_for(local).is_some() || telops.iter().any(Option::is_some);
    if telop_shown
        && !text.lays_out_strings()
        && let Load::Banner(id) = s.signs
        && let Some((_, layout, _)) = crate::lookups::banner(graphics, &b.content, id, problems)
    {
        let column = |c: u16| Some([in_banner(t.signs + c)?, in_banner(t.signs + c + 2)?].map(banner_tile));
        if let (Some(times), Some(two)) = (column(0), column(1)) {
            out.signs = Some([times, two].map(|[top, bottom]| out.push([(&layout.glyphs, top), (&layout.glyphs, bottom)])));
        }
    }
    // The banner's glyphs where a telop loaded over them.
    let banner = banner_of(b, seat);
    let banner_shown = banner.is_some() && telops[0].is_none();
    let signs = matches!(s.signs, Load::Telop(_));
    let right = match s.right {
        Load::Telop(name) => name_tiles(name, problems),
        _ => None,
    };
    if banner_shown
        && (signs || right.is_some())
        && let Some(id) = banner
        && let Some((_, layout, _)) = crate::lookups::banner(graphics, &b.content, id, problems)
    {
        let sign = |o: u16| -> Option<(&'a Tiles, usize)> {
            // (The 16x16 sprite's tiles: the '×' and the '2' side by side,
            // top row first.)
            let g = TelopLook::TIMES + (o % 2) as usize;
            signs.then_some((&look.glyphs, 2 * g + (o / 2) as usize))
        };
        for g in 0..20usize {
            let offsets = [8 * (g / 4) + g % 4, 8 * (g / 4) + g % 4 + 4].map(|o| t.banner + o as u16);
            let halves = offsets.map(|v| {
                let from_signs = v.checked_sub(t.signs).filter(|&o| o < TelopTiles::SIGN_TILES).and_then(sign);
                let from_name = v
                    .checked_sub(t.names[1])
                    .filter(|&o| o < TelopTiles::NAME_TILES)
                    .and_then(|o| right.as_ref().map(|r| (r[o as usize / 2].0, r[o as usize / 2].1 + o as usize % 2)));
                from_signs.or(from_name)
            });
            if halves.iter().all(Option::is_none) {
                continue;
            }
            let own = |h: usize| (&layout.glyphs, 2 * g + h);
            let first = out.push([halves[0].unwrap_or(own(0)), halves[1].unwrap_or(own(1))]);
            out.banner.push((g, first));
        }
    }
    out
}

/// The local navi's face in the emotion window (`sub_801E6A8`): what its
/// form's definition shows for its emotion (`mugshot`), and the count
/// beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Face {
    /// The mugshot (none: the form names no face).
    picture: Option<saito_battle::content::MugshotId>,
    /// One of MegaMan's own faces (the base form's: pictures 0..=4 in
    /// EXE6), which blink when they change.
    own: bool,
    full_synchro: bool,
    /// EXE5DS Danger (Critical) state active on this live navi.
    danger: bool,
    count: u8,
    /// The form and the emotion it is the face of (its lookup's), and
    /// whether of the form's second set by the side's rules (the chaos
    /// look's is the moment's, as the window draws).
    form: FormHandle,
    emotion: Emotion,
    /// The base form's variant set index, as the side's rules ask
    /// (0 own, 1 ProtoMan Hub Style gold, 2 Colonel Hub Style silver,
    /// 3 Sol Cross).
    base_variant: u8,
}

impl Face {
    fn of(b: &Battle, r: ObjectRef) -> Face {
        let side = b.objects.get(r).alliance;
        let stats = &b.stats[side as usize & 1];
        Face::for_window(b, side, stats, true, stats.form)
    }

    /// The face `stats` shows in `form` (evaluating live-only flags and variants only when `live`).
    fn for_window(
        b: &Battle,
        side: u8,
        stats: &saito_battle::setup::NaviStats,
        live: bool,
        form: FormHandle,
    ) -> Face {
        let emotion = emotion_of_stats(b, side, stats, live, Some(form));
        let f = b.content.form(form);
        let looks = b.looks[side as usize & 1];
        let base_variant = if !f.base {
            0
        } else if looks.face_variant_sol {
            3
        } else if looks.face_variant_alt {
            2
        } else if looks.face_variant {
            1
        } else {
            0
        };
        let variant = if live && saito_battle::kinds::player::face_variant_any_form(b, side) {
            1
        } else {
            base_variant
        };
        let danger = live && looks.danger;
        let picture = f.mugshot.as_ref().map(|faces| {
            if danger {
                faces.shown_danger(variant).unwrap_or_else(|| faces.shown(&b.game_rules().emotion, emotion, variant))
            } else {
                faces.shown(&b.game_rules().emotion, emotion, variant)
            }
        });
        Face {
            picture,
            own: f.base,
            full_synchro: !danger && b.game_rules().emotion.role(emotion) == Some(EmotionRole::FullSynchro),
            danger,
            // (The count the emotion window's box shows: a stat of the
            // game's own, by its role: EXE6's Beast Out turns.)
            count: match b.stat(side, saito_battle::content::StatRole::WindowCount) {
                Some(saito_content_api::FieldValue::U8(n)) => n,
                _ => 0,
            },
            form,
            emotion,
            base_variant,
        }
    }
}

/// The emotion window's face and, for 12 ticks after its picture changes,
/// its blink (`sub_801CB38`): back to the picture (and count) before on
/// two ticks of every four; to Full Synchro, white on those instead; to
/// Hub Style's Full Synchro, both, a tick of the twelve each. The forms'
/// pictures change at once.
#[derive(Clone, Copy, Debug)]
struct Mood {
    now: Face,
    before: Face,
    blink: u8,
    /// Show `before` this frame.
    flash: bool,
    /// Show the face white this frame.
    white: bool,
}

impl Mood {
    fn shown(self) -> Face {
        if self.flash { self.before } else { self.now }
    }
}

/// The navi the emotion window shows: the side's window navi
/// (`Battle::window_navis`: one a switch on the custom screen picked), else
/// the side's navi. When it changes, by a switch on the screen or in
/// battle, the window blinks back to the navi before (EXE5 DS's
/// 0x0206FA00: a timer of 10 at the HUD's +0x14, the face before on its
/// counts 7, 6, 3 and 2), and the HP box shows the new navi's HP at once
/// (`sub_801E0C8`, `sub_801E0D0`).
#[derive(Clone, Copy, Debug, Default)]
struct NaviFace {
    navi: Option<NaviHandle>,
    /// The navi shown before the last change.
    before: Option<NaviHandle>,
    timer: u8,
    /// Show `before`'s face this frame.
    flash: bool,
}

/// The ticks of the blink as the emotion window's navi changes.
const NAVI_BLINK: u8 = 10;

/// The stats the emotion window and the HP box show for `navi` of side
/// `side`: the side's navi's, live, else its party member's block.
fn window_stats(b: &Battle, side: usize, navi: NaviHandle) -> &saito_battle::setup::NaviStats {
    let field = &b.stats[side];
    if navi == field.navi {
        return field;
    }
    b.party[side].member_of(navi).and_then(|m| b.party[side].member(m)).unwrap_or(field)
}

#[derive(Clone, Copy, Debug)]
struct RollingHp {
    shown: u16,
    /// 0 normal, 1 healing, 2 hurt or low.
    color: u8,
    hold: u8,
}

/// An HP number as it rolls (`sub_801C168`, an entry of `byte_203EB50`).
#[derive(Clone, Copy, Debug)]
struct HpNumberShown {
    /// What its place numbers (a new one starts over).
    number: HpNumber,
    shown: u16,
    /// 0 normal, 1 dropping, 2 rising.
    color: u8,
    timer: u8,
}

/// A step toward `target` of an eighth of the distance plus `extra`.
fn roll(shown: u16, target: u16, extra: u16) -> u16 {
    if target > shown {
        (shown + ((target - shown) >> 3) + extra).min(target)
    } else {
        shown.saturating_sub(((shown - target) >> 3) + extra).max(target)
    }
}

impl HudState {
    /// Follow one tick of the battle, as `local`'s console's HUD does.
    pub fn tick(&mut self, b: &Battle, local: u8) {
        self.shared.tick(b, local);
        self.inspected_chip = b.tactics.as_ref().and_then(|t| {
            let saito_battle::tactics::TacticsPhase::ChipInfo { slot, .. } = t.sides[local as usize & 1].phase else { return None };
            let tick = match self.inspected_chip {
                Some((prev, tick)) if prev == slot => (tick + 1) % 64,
                _ => 1,
            };
            Some((slot, tick))
        });
        let hand = b.real_op_hud[local as usize & 1];
        let running = !b.paused && !b.is_dimmed() && b.tactics.is_none();
        if hand.is_some() && running {
            self.real_op_tick = (self.real_op_tick + 1) % 36;
        }
        if !hand.is_some_and(|h| h.shuffling) {
            self.shuffle_remaining = 0;
        } else if self.shuffle_remaining == 0 {
            self.shuffle_remaining = 50;
        } else if running {
            self.shuffle_remaining -= 1;
        }
        if crate::custom::screens_open(b) {
            self.form_face_shown = crate::custom::face(b, local as usize).is_some();
        }
        (self.was_over, self.gauge_was_on) = (self.is_over, self.gauge_is_on);
        if let Some(n) = waiting_ticks(b, local).filter(|_| !classic_hud_layout(b)) {
            self.frame = (n & 0x3F) as u8;
        } else if gauge_shown(b, self, local) && b.gauge_for(local) >= FULL && !b.late_turns() {
            self.frame = if self.frame + 1 >= 0x70 { 0 } else { self.frame + 1 };
        }
        // The navi the emotion window shows: a change blinks back to the
        // navi before, and the HP box takes the new navi's HP at once.
        let i = local as usize & 1;
        let window = b.window_navis[i];
        let shown = b.player(local).map(|_| window.unwrap_or(b.stats[i].navi));
        let f = &mut self.navi_face;
        if shown != f.navi {
            let before = f.navi;
            let changed = before.is_some() && shown.is_some();
            *f = NaviFace { navi: shown, before, timer: if changed { NAVI_BLINK } else { 0 }, flash: false };
            if changed {
                self.hp = None;
                self.mood = None;
            }
        } else {
            f.timer = f.timer.saturating_sub(1);
            f.flash = f.timer & 2 != 0;
        }
        if b.player(local).is_some() {
            let navi = window.unwrap_or(b.stats[i].navi);
            let stats = window_stats(b, i, navi);
            let live = std::ptr::eq(stats, &b.stats[i]);
            let now = Face::for_window(b, local, stats, live, stats.form);
            let m = self.mood.get_or_insert(Mood { now, before: now, blink: 0, flash: false, white: false });
            if now.danger {
                // EXE5DS Danger state takes over the emotion window immediately without
                // blinking back to the previous non-danger face.
                *m = Mood { now, before: now, blink: 0, flash: false, white: false };
            } else if now.picture != m.now.picture || now.danger != m.now.danger {
                *m = Mood { now, before: m.now, blink: 12, flash: false, white: false };
            } else if now.count != m.now.count {
                m.before.count = m.now.count;
                m.now = now;
            }
            (m.flash, m.white) = (false, false);
            if m.now.own && m.blink > 0 {
                let on = m.blink & 2 != 0;
                m.blink -= 1;
                if m.now.full_synchro && m.now.base_variant != 0 {
                    // The second set's Full Synchro face (EXE5's Hub
                    // Style's, picture 14, 0x08019614) is among the faces
                    // that blink back to
                    // the picture before and among those that flash white,
                    // and each takes a tick off the blink: six ticks,
                    // white and the picture before by turns.
                    m.flash = on;
                    m.white = m.blink & 2 != 0;
                    m.blink = m.blink.saturating_sub(1);
                } else if m.now.full_synchro {
                    m.white = on;
                } else {
                    m.flash = on;
                }
            }
        }
        (self.is_over, self.gauge_is_on) = (decided(b), b.gauge.enabled);
        // The local navi's HP box (the window navi's, if the side has one).
        if let Some(r) = b.player(local) {
            let o = b.objects.get(r);
            let inf = infinite_damage_for(b, r);
            let (h, m) = match (inf, window.map(|n| window_stats(b, i, n))) {
                (Some(dmg), _) => (dmg, u16::MAX),
                (None, Some(s)) => (s.hp, s.max_hp),
                (None, None) => (o.hp, o.max_hp),
            };
            let s = self.hp.get_or_insert(RollingHp { shown: h, color: 0, hold: 0 });
            if inf.is_some() {
                if h > s.shown {
                    s.color = 2;
                    s.shown = roll(s.shown, h, 4);
                    s.hold = 15;
                } else if h < s.shown {
                    s.shown = h;
                    s.color = 0;
                    s.hold = 0;
                } else {
                    if s.hold > 0 {
                        s.hold -= 1;
                    }
                    if s.hold == 0 {
                        s.color = 0;
                    }
                }
            } else if h > s.shown {
                s.color = 1;
                s.shown = roll(s.shown, h, 4);
                s.hold = 15;
            } else if h < s.shown {
                s.color = 2;
                s.shown = roll(s.shown, h, 4);
                s.hold = 15;
            } else {
                if s.hold > 0 {
                    s.hold -= 1;
                }
                if s.hold == 0 {
                    s.color = if h <= m / 4 { 2 } else { 0 };
                }
            }
        }
        // The HP numbers under objects (the opponent's navi, LilBoiler):
        // from the HP when asked for, rolling to it.
        for (place, shown) in b.hp_numbers[local as usize & 1].iter().zip(&mut self.hp_numbers) {
            let Some(number) = *place else {
                *shown = None;
                continue;
            };
            let inf = infinite_damage_for(b, number.object);
            let e = match shown {
                Some(e) if e.number == number => e,
                _ => shown.insert(HpNumberShown { number, shown: inf.unwrap_or(number.hp), color: 0, timer: 0 }),
            };
            if let Some(dmg) = inf {
                if e.shown < dmg {
                    e.color = 1;
                    e.timer = 10;
                    e.shown = roll(e.shown, dmg, 4);
                } else if e.shown > dmg {
                    e.shown = dmg;
                    e.color = 0;
                    e.timer = 0;
                } else if e.timer > 0 {
                    e.timer -= 1;
                    if e.timer == 0 {
                        e.color = 0;
                    }
                }
                continue;
            }
            let o = b.objects.get(number.object);
            let poisoned = o.collision.is_some_and(|c| b.collision.get(c).standing_count != 0);
            if e.shown < o.hp {
                e.color = 2;
                e.timer = 10;
                e.shown = roll(e.shown, o.hp, 2);
            } else if e.shown > o.hp {
                e.color = 1;
                e.timer = 1;
                e.shown = roll(e.shown, o.hp, 2);
            } else if poisoned {
                e.color = 1;
                e.timer = 2;
            } else if e.timer > 0 {
                e.timer -= 1;
                if e.timer == 0 {
                    e.color = 0;
                }
            }
        }
    }
}

/// If `r` is a player with practice infinite-HP enabled, return its accumulated
/// combo damage (clamped to the 4-digit HUD maximum 9999).
fn infinite_damage_for(b: &Battle, r: ObjectRef) -> Option<u16> {
    (0..2u8)
        .find(|&s| b.player(s) == Some(r) && b.infinite_hp[s as usize].enabled)
        .map(|s| b.infinite_hp[s as usize].damage.min(9999) as u16)
}

/// Decimal digits right-aligned in four places (10 = blank).
fn digits4(v: u16) -> [usize; 4] {
    let s = v.min(9999).to_string();
    let mut out = [10usize; 4];
    for (i, c) in s.bytes().enumerate() {
        out[4 - s.len() + i] = (c - b'0') as usize;
    }
    out
}

/// Whether `local`'s player's custom screen covers the left of its screen.
fn custom_open(b: &Battle, local: u8) -> bool {
    b.round.mode == mode::CUSTOM && b.custom.sides[local as usize & 1].in_custom
}

/// The custom gauge's frame: from column 6 of the top two rows, 18 columns
/// wide.
const GAUGE_COLUMN: i32 = 6;
const GAUGE_COLUMNS: i32 = 18;
/// Where the custom gauge is drawn, in pixels (x, y, width, height): its
/// frame's tiles.
pub const GAUGE_AREA: (i32, i32, i32, i32) = (GAUGE_COLUMN * 8, 0, GAUGE_COLUMNS * 8, 16);

fn classic_hud_layout(b: &Battle) -> bool {
    b.game_rules().effects.classic_hud_layout
}

/// While `local`'s player's result is sent and the opponent's isn't in:
/// the ticks "Cstmzing..." has been up on its console (`sub_801E474` starts
/// it).
fn waiting_ticks(b: &Battle, local: u8) -> Option<u32> {
    let sent = b.custom.sides[local as usize & 1].sent.as_ref()?;
    // (On the tick the custom mode starts the screens haven't opened yet:
    // what was sent is the last screen's.)
    (crate::custom::screens_open(b) && !b.custom.committed).then(|| b.round.ticks.saturating_sub(sent.sent_at + 1))
}

/// Whether `local`'s console draws the custom gauge (a chip's effect may
/// hide it: `Battle::hud_hidden`).
fn gauge_shown(b: &Battle, state: &HudState, local: u8) -> bool {
    (b.gauge.enabled || state.gauge_was_on)
        && !b.hud_hidden.gauge
        && !state.was_over
        && !custom_open(b, local)
        && !crate::custom::gauge_held(b, local)
        && !transform_hides(b, state, local).1
}

/// The gauge counter's units a pixel of its bar: its 0x4000 over the
/// bar's 16 cells of 8 pixels (a cell's tile fills by eighths: `draw`).
const GAUGE_UNITS_A_PIXEL: u32 = (FULL as u32) / (16 * 8);

/// Where the custom gauge's fill ends past its whole pixels, in sixteenths
/// of a pixel (0: on a whole pixel, full, or not drawn). The original draws
/// the fill to the counter's whole pixels, a cell's tile by eighths, so it
/// grows a pixel every 2, 4 or 8 ticks (the counter's 0x40, 0x20 or 0x10 a
/// tick: 128 a pixel); the smooth motion shows the counter's part
/// of a pixel at the output's resolution (`Frame::nudge`). The local
/// console's (`state` its HUD's).
pub fn gauge_sub(b: &Battle, state: &HudState, custom_gauge: bool) -> u8 {
    let local = b.setup.local_side;
    let g = b.gauge_for(local) as u32;
    if !custom_gauge || !gauge_shown(b, state, local) || g >= FULL as u32 {
        return 0;
    }
    (g % GAUGE_UNITS_A_PIXEL * 16 / GAUGE_UNITS_A_PIXEL) as u8
}

/// The round's result has started: the fight's win, loss or draw past its
/// first tick, which hides the HUD's parts (`sub_80081A4`, `sub_800825A`
/// and `sub_80082DC`: `sub_801DACC(0xE4C53)`; EXE4's 0x080071A6, 0x0800725C
/// and 0x080072FA with 0x33449A), the defensive chips' marks among them;
/// the damage judge before it hides none of them.
fn result_started(b: &Battle) -> bool {
    b.round.top == top::END
        || b.round.mode == mode::FADE_OUT
        || (b.round.mode == mode::FIGHTING && matches!(b.fight.state, fight::WIN | fight::LOSE | fight::DRAW) && b.fight.init != 0)
}

/// Whether the round has been decided (the HUD thins out).
fn decided(b: &Battle) -> bool {
    b.round.top == top::END
        || b.round.mode == mode::FADE_OUT
        || (b.round.mode == mode::FIGHTING
            && matches!(b.fight.state, fight::WIN | fight::LOSE | fight::DRAW | fight::JUDGE))
}

// Framed, single-line labels use the same palette and depth as their tiles.
fn custom_label<'a>(
    drawing: Option<&saito_assets::shapes::Drawing>,
    palette: &Palette,
    at: (i32, i32),
    plane: Plane,
    text: &mut TextSink,
    lookup: impl Fn(&str) -> Option<&'a str>,
    problems: &mut Problems,
) -> bool {
    let Some(d) = drawing.filter(|d| text.draws_shapes() && !d.words.is_empty()) else { return false };
    let color = |_: u8, c: u8| palette[c as usize & 15];
    let words = crate::shapes::words_with(d, color, text, lookup, problems);
    // Keep the original tiles if any part of the label cannot be shown.
    if words.len() != d.words.len() {
        return false;
    }
    let drawn = crate::shapes::drawn(d, color, (false, false), None);
    text.push(plane, crate::shapes::item(drawn, at, (d.size[0].into(), d.size[1].into())));
    for mut item in words {
        item.rect = item.rect.offset(at.0, at.1);
        text.push(plane, item);
    }
    true
}

// OSS NetBattle strip (B6XJ OV0 0x020682D8), below the HP row.
fn remaining_turns(b: &Battle, assets: &Bundle, layer: &mut Layer, base_x: i32, plane: Plane, text: &mut TextSink, problems: &mut Problems) {
    if !b.hud_hidden.hp_box
        && assets.custom.remaining_turns.len() >= 18
        && b.setup.settings.effects & saito_battle::setup::effects::LINK != 0
        && !b.round.max_mode
    {
        let max_turn = b.game_rules().flow.max_mode_turn.unwrap_or(16);
        let rem = max_turn.saturating_sub(b.round.turn);
        if rem > 0 {
            let pal = assets.custom.frame_palettes.first().unwrap_or(&assets.hud.hp_palettes[0]);
            if text.draws_shapes()
                && let Some((before, after)) = text.strings.lettering(&b.content, "remaining-turns").and_then(|s| s.split_once("{n}"))
            {
                let number = rem.to_string();
                let label = |key: &str| match key {
                    "before" => Some(before.trim()),
                    "number" => Some(number.as_str()),
                    "after" => Some(after.trim()),
                    _ => None,
                };
                if custom_label(assets.custom.shapes.remaining_turns.as_ref(), pal, (base_x, 16), plane, text, label, problems) {
                    return;
                }
            }
            let tens = (rem / 10) as usize;
            let ones = (rem % 10) as usize;
            for col in 0..8usize {
                let tile_idx = match col {
                    2 if tens > 0 => 8 + tens,
                    3 => 8 + ones,
                    _ => col,
                };
                if let Some(tile) = assets.custom.remaining_turns.get(tile_idx) {
                    layer.draw_tile(tile, pal, base_x + 8 * col as i32, 16, false, false);
                }
            }
        }
    }
}

/// While the navis change form the HUD steps aside: the mugshot from the
/// start of the fade out, the HP box and gauge once the screen is dark.
/// The mugshot of a player who chose a form on the custom screen is gone
/// from the tick the fight resumes when the screen showed the form's face
/// in the window: closing takes the window down with it (`sub_802A0F8`;
/// EXE5's close has no such step, its soul choice shows no face). On
/// `local`'s console.
fn transform_hides(b: &Battle, state: &HudState, local: u8) -> (bool, bool) {
    let chose = b.transform_requests[local as usize & 1].form.is_some() && state.form_face_shown;
    match b.transform_seq.state {
        SequencerState::Transform { phase: TransformPhase::FadeOut, started } => (started || chose, false),
        SequencerState::Transform { .. } => (true, true),
        _ => (chose && b.round.mode == mode::FIGHTING && b.round.init == 0, false),
    }
}

/// Draw the HUD layer and queue the HUD sprites of `seat`'s console
/// (`state` its HUD's), where `seat` puts them: a console's own screen, or
/// its share of a screen of both (`crate::seat`). What the HUD needs and
/// the game's assets or the content doesn't have (a chip's icon, a character of its
/// name, a banner's glyphs) goes to `problems`. Without
/// `custom_gauge`, the custom gauge (`Renderer::custom_gauge`). `smooth`
/// is the smooth motion: the gauge's fill drawn between whole
/// pixels. `scratch` is a layer to lay a piece out in before it is put in
/// its place (the right seat's chip name, right-aligned). `screen_layer` is
/// the seat's side's custom screen layer (`saito_battle::custom::Layer`:
/// its SELECT's hiding, its hover's fade).
#[allow(clippy::too_many_arguments)]
pub fn draw<'a>(
    b: &Battle,
    assets: &'a Bundle,
    graphics: &crate::graphics::Graphics<'a>,
    state: &HudState,
    shared: &'a SharedGlyphs,
    (seat, view, screen_layer, custom_peek): (Seat, &View, Option<&saito_battle::custom::Layer>, u32),
    custom_gauge: bool,
    smooth: Smooth,
    (layer, scratch): (&mut Layer, &mut Layer),
    list: &mut SpriteList<'a>,
    text: &mut TextSink,
    problems: &mut Problems,
) {
    let hud = &assets.hud;
    if hud.tiles.is_empty() {
        return;
    }
    // (Both windows up, over both headers: nothing of the HUD's but the
    // time left between them, `time_between`.)
    if matches!(seat.shows, Shows::Window | Shows::Nothing) {
        return;
    }
    let local = seat.side;
    let version = graphics.theme_version(b, local);
    let player = b.player(local);
    // Keep the two consoles' announcements together, even if one hand is empty.
    let real_bar = real_op::bar(b, hud, seat);
    if let Some(bar) = real_bar && b.tactics.is_none() {
        real_op::draw_reticle(b, assets, local, view, smooth, list, text);
        real_op::draw_bonus(b, bar, seat, view, smooth, list, text);
    }
    let bar = real_bar.is_some();
    let columns = bar && seat.both() && b.real_op_hud.iter().any(Option::is_some);
    let real_hand = bar && b.real_op_hud[local as usize & 1].is_some();
    let open = custom_open(b, local);
    let color = state.hp.map(|h| h.color).unwrap_or(0) as usize;

    let (hide_mugshot, hide_boxes) = transform_hides(b, state, local);
    // (Each piece kept to the edge the original draws it against, or with
    // the field where it centers it: docs/frontend.md §3, "Wider than the
    // original".)
    // HP box, top left (moved right with the custom screen's window). On
    // the right of a screen of both, at the top right: the box flipped, its
    // digits in their cells' mirrored place.
    keep_to(seat, Anchor::TOP_LEFT, (&mut *layer, &mut *scratch), list, text);
    let shift = crate::custom::hud_shift_for(b, screen_layer, local, custom_peek, &assets.custom, layer.height);
    if let Some(r) = player.filter(|_| !hide_boxes && !b.hud_hidden.hp_box) {
        let shown = state.hp.map(|h| h.shown).unwrap_or_else(|| infinite_damage_for(b, r).unwrap_or(b.objects.get(r).hp));
        let pal = hud_hp_palette(hud, version, color.min(2));
        let digits_x = seat.x(shift + 8, 32);
        // With the sharp HUD the HP in the numbers' font over the cells
        // left blank (the box's glyph 10), and the box drawn as shapes where
        // the game's graphics have its drawing.
        let lettered = hp_box_number(hud, pal, shown, (digits_x, 0), text, problems);
        let drawn = hud.shapes.hp_box.as_ref().filter(|_| lettered.is_some() && text.draws_shapes());
        match drawn {
            Some(d) => {
                let d = crate::shapes::drawn(d, |_, c| pal[c as usize & 15], (seat.mirrored(), false), None);
                text.push(Plane::Hud, crate::shapes::item(d, (seat.x(shift, 48), 0), (48, 16)));
            }
            None => {
                for (i, &e) in hud.hp_box.iter().enumerate() {
                    let e = MapEntry { hflip: seat.flip(e.hflip), ..e };
                    put_px(layer, hud, pal, e, seat.x(shift + 8 * (i as i32 % 6), 8), 8 * (i as i32 / 6));
                }
            }
        }
        for (k, d) in digits4(shown).into_iter().enumerate().filter(|_| drawn.is_none()) {
            let d = if lettered.is_some() { HP_BLANK } else { d };
            let top = MapEntry { tile: hud.first_tile + 2 * d as u16, hflip: false, vflip: false, palette: 13 };
            put_px(layer, hud, pal, top, digits_x + 8 * k as i32, 0);
            put_px(layer, hud, pal, MapEntry { tile: top.tile + 1, ..top }, digits_x + 8 * k as i32, 8);
        }
        for item in lettered.into_iter().flatten() {
            text.push(Plane::Hud, item);
        }
    }

    // Two half-screen HUDs are clipped independently. Draw their shared
    // turn count after clipping, together with the selection timer.
    if open && !hide_boxes && seat.shows != Shows::Half {
        remaining_turns(b, assets, layer, seat.x(shift, 64), Plane::Hud, text, problems);
    }

    // Custom gauge, top center (one on a screen of both: the gauge is the
    // battle's).
    keep_to(seat, Anchor::TOP, (&mut *layer, &mut *scratch), list, text);
    if custom_gauge && seat.draws_shared() && gauge_shown(b, state, local) {
        let pal = hud_gauge_palette(hud, version);
        let color = |_: u8, c: u8| pal[c as usize & 15];
        // With the sharp HUD the frame's word in the lettering font, in
        // its look, its cells with their letters taken off (their plate);
        // and the frame and its cells drawn as shapes where the game's graphics have
        // their drawings (`shapes`), the word over them.
        let word = gauge_word(b, hud, pal, text, problems);
        let frame_drawn = hud.shapes.gauge_frame.as_ref().filter(|_| text.draws_shapes());
        if let Some(m) = frame_drawn {
            for part in &m.parts {
                let mut d = crate::shapes::drawn(&part.drawing, color, (false, false), None);
                d.cells = Some(part.cells.clone());
                text.push(Plane::Hud, crate::shapes::item(d, (GAUGE_COLUMN * 8, 0), (GAUGE_COLUMNS * 8, 16)));
            }
        }
        for (i, &e) in hud.gauge_frame.iter().enumerate() {
            let (col, row) = (GAUGE_COLUMN + (i as i32 % GAUGE_COLUMNS), i as i32 / GAUGE_COLUMNS);
            if frame_drawn.is_some_and(|m| m.covers(i % GAUGE_COLUMNS as usize, i / GAUGE_COLUMNS as usize)) {
                continue;
            }
            match &word {
                Some((cells, erased, _)) if cells.contains(&i) => {
                    let k = cells.iter().position(|&c| c == i).unwrap_or(0);
                    if let Some(t) = erased.get(k) {
                        layer.draw_tile(t, pal, col * 8, row * 8, e.hflip, e.vflip);
                    }
                }
                _ => put(layer, hud, pal, e, col, row),
            }
        }
        if let Some((_, _, item)) = word {
            text.push(Plane::Hud, item);
        }
        // (The local console's: EXE4's keeps it full until its own send.)
        let g = b.gauge_for(local);
        let g0 = hud.gauge_first_tile;
        let cell = |tile: u16| MapEntry { tile, hflip: false, vflip: false, palette: 9 };
        let (bar_frame, prompt_frame) = if g >= FULL && classic_hud_layout(b) {
            // AREE 0x0801567C / AREJ 0x08015600 / B6XJ OV0 0x0206918C:
            // one 16-cell row per phase, including the prompt's edges.
            // Extraction expands the two bar tiles into [42, 42, 34, 34].
            let row = usize::from((state.frame & 0x0F) >= 7);
            (2 * row, row)
        } else {
            ((state.frame as usize / 7) & 3, usize::from(state.frame & 8 != 0))
        };
        let real_op = b.game_rules().flow.real_operation();
        // BR4J 0x080161B8 switches only the fill's palette. The border and
        // its four marks keep the frame palette, even at full charge.
        let fill_pal = if real_op && let Some(bar) = &hud.real_op_bar {
            match saito_battle::hud::operation_gauge_level(g) {
                0 => pal,
                level => &bar.gauge_palettes[level - 1],
            }
        } else {
            pal
        };
        let show_prompt = !real_op && g >= FULL;
        let l_or_r = show_prompt
            .then(|| {
                let found = hud.letters.words.l_or_r[prompt_frame].as_ref();
                lettered_word(b, text, "gauge.l-or-r", found.map(|f| &f.letters), pal, Lettering::wide, problems).zip(found)
            })
            .flatten();
        // The cells drawn as shapes (the game's, where each cell filling by
        // eighths is its filled cell cut short): the fill's end where the
        // counter is, between the pixels in the smooth motion.
        let cells_drawn = hud.shapes.gauge_cells.as_ref().filter(|c| {
            text.draws_shapes() && c.cut && (!show_prompt || (l_or_r.is_some() && bar_frame < c.full.len() && prompt_frame < c.l_or_r.len()))
        });
        if let Some(c) = cells_drawn {
            let color = |_: u8, c: u8| fill_pal[c as usize & 15];
            let at = |i: usize| ((Hud::GAUGE_FILL_COLUMN + i) as f32 * 8.0, Hud::GAUGE_FILL_ROW as f32 * 8.0);
            let mut parts = Vec::new();
            if show_prompt {
                let look = &c.full[bar_frame];
                for i in 0..Hud::GAUGE_FILL_CELLS {
                    let column = Hud::GAUGE_FILL_COLUMN + i;
                    if (Hud::GAUGE_L_OR_R_COLUMN..Hud::GAUGE_L_OR_R_COLUMN + 4).contains(&column) {
                        continue;
                    }
                    parts.push((crate::shapes::drawn(look, color, (false, false), Some((0.0, 8.0))), at(i)));
                }
                let d = &c.l_or_r[prompt_frame];
                parts.push((crate::shapes::drawn(d, color, (false, false), None), ((Hud::GAUGE_L_OR_R_COLUMN as f32) * 8.0, Hud::GAUGE_FILL_ROW as f32 * 8.0)));
            } else {
                let filled = if smooth.on { g as f32 / GAUGE_UNITS_A_PIXEL as f32 } else { (g as u32 >> 7) as f32 };
                for i in 0..Hud::GAUGE_FILL_CELLS {
                    let past = (filled - 8.0 * i as f32).clamp(0.0, 8.0);
                    if past > 0.0 {
                        parts.push((crate::shapes::drawn(&c.filled, color, (false, false), Some((0.0, past))), at(i)));
                    }
                    if past < 8.0 {
                        parts.push((crate::shapes::drawn(&c.empty, color, (false, false), Some((past, 8.0))), at(i)));
                    }
                }
            }
            text.push(Plane::Hud, crate::shapes::item(crate::shapes::joined(parts), (GAUGE_COLUMN * 8, 0), (GAUGE_COLUMNS * 8, 16)));
        } else {
            // (Its fill a pixel longer, for the output to show the part of
            // a pixel the counter is past its whole pixels: `gauge_sub`. A
            // gauge a pixel short of full shows its cells all filled, not
            // full.)
            let fill = if smooth.nudged && g < FULL { g as u32 + GAUGE_UNITS_A_PIXEL } else { g as u32 };
            for i in 0..16u32 {
                let tile = if show_prompt {
                    g0 + GAUGE_FULL + bar_frame as u16
                } else if i < fill >> 10 {
                    g0 + GAUGE_FILLED
                } else if i == fill >> 10 {
                    g0 + ((fill >> 7) & 7) as u16
                } else {
                    g0
                };
                put(layer, hud, fill_pal, cell(tile), 7 + i as i32, 1);
            }
        }
        if show_prompt {
            let first = g0 + GAUGE_L_OR_R + 4 * prompt_frame as u16;
            // With the sharp HUD the cells with their letters taken off
            // (the gauge's own ground, or its drawing), and the words in the
            // lettering font in this frame's look.
            match l_or_r {
                Some(((words, look), found)) => {
                    if cells_drawn.is_none() {
                        let erased = &found.blank;
                        for i in 0..4 {
                            if let Some(t) = erased.get(i) {
                                layer.draw_tile(t, pal, (13 + i as i32) * 8, 8, false, false);
                            }
                        }
                    }
                    // (A ring mark is drawn about the capitals, 1.15 times
                    // their height: the picture's ring is the first letter.)
                    // (In the picture's bands, as CUSTOM: `gauge_word`.)
                    let look = ringed(look, words).stepped();
                    text.push(Plane::Hud, look.in_place(words, (13 * 8, 8), 8));
                }
                None => {
                    for i in 0..4 {
                        put(layer, hud, pal, cell(first + i), 13 + i as i32, 1);
                    }
                }
            }
        }
    }

    // "Cstmzing...": once the local player's result is sent, while waiting
    // for the opponent's; it blinks every 32 frames.
    // (Two rows as wide as its words: eight tiles in English, seven in
    // Japanese, where `sub_801CA34` copies one column fewer.) On a screen of
    // both, once, the left's: both consoles show it while both wait for the
    // round to go on, each blinking in its own time, and two would trade
    // sides as they blink.
    if seat.draws_shared() && waiting_ticks(b, local).is_some_and(|n| (n / 32) % 2 == 0) {
        // Unless the game supplies its own position, start at column 22
        // or pull left for wider labels such as EXE3's "Customizing".
        keep_to(seat, Anchor::TOP_RIGHT, (&mut *layer, &mut *scratch), list, text);
        let columns = (hud.waiting.len() / 2).max(1);
        let (left, y) = hud.layout.waiting.map(|(x, y)| (i32::from(x), i32::from(y))).unwrap_or(((30 - columns as i32).min(22) * 8, 32));
        let x = seat.x(left, 8 * columns as i32);
        // With the sharp HUD its words in the lettering font, in its look.
        let lettered = if hud.shapes.waiting.is_some() {
            let words = text.strings.lettering(&b.content, "waiting");
            custom_label(hud.shapes.waiting.as_ref(), &hud.waiting_palette, (x, y), Plane::Hud, text, |_| words, problems)
        } else if let Some((words, look)) = lettered_word(b, text, "waiting", hud.letters.words.waiting.as_ref(), &hud.waiting_palette, Lettering::display, problems) {
            text.push(Plane::Hud, look.in_place(words, (x, y), 16));
            true
        } else {
            false
        };
        for i in (0..2 * columns).filter(|_| !lettered) {
            if let Some(t) = hud.waiting.get(i) {
                layer.draw_tile(t, &hud.waiting_palette, x + 8 * (i % columns) as i32, y + (i / columns) as i32 * 8, false, false);
            }
        }
    }

    // "????" beside the mugshot while the local side has a defensive chip
    // set (a trap, a barrier chip's record), and at the right edge while
    // the other side has (`sub_801C984`, `sub_801C9A4`: four '?' of the
    // HUD layer's tiles). The custom screen's opening takes them off
    // (`sub_801DACC(0x400)`), and they are back with the gauge, once the
    // local result is sent. A message takes them off too, for as long as it
    // shows (`sub_801E1E4`: "COUNTER HIT!" is laid from column 7, over the
    // local side's; the same routine in EXE5), and for good where its end
    // finds the battle over (`sub_801E1A4`: `Battle::hud_hidden`). The
    // round's result takes them off with the gauge (`result_started`).
    // (Their tiles keep the HUD's plain colors while the HP box's turn with
    // the HP: `byte_801D964`'s entries, laid once.) On a screen of both each
    // side's beside its own emotion window (the right's at its mirrored
    // place), and none at the edges.
    let marks_hidden = b.message.is_some() || b.hud_hidden.defensive_marks || result_started(b);
    if !open && !hide_boxes && !crate::custom::gauge_held(b, local) && !marks_hidden {
        let pal = hud_hp_palette(hud, version, 0);
        // Without an emotion window (EXE2/EXE3, A6BE `0x0801049E`), local "????" sits flush at column 0 under the HP box.
        let local_column = if columns { 10 } else if b.game_rules().emotion.enabled { 6 } else { 0 };
        for (side, column, anchor) in [(local, local_column, Anchor::TOP_LEFT), (local ^ 1, 26, Anchor::TOP_RIGHT)] {
            if b.linked[side as usize & 1].chip.is_none() || (side != local && !seat.draws_other()) {
                continue;
            }
            keep_to(seat, anchor, (&mut *layer, &mut *scratch), list, text);
            let x = seat.x(8 * column, 32);
            // With the sharp text the marks as a telop draws a hidden chip's
            // name: the text layer's cell role in the palette's face and
            // shadow (the user: "the ???? trap font should use the telop
            // font").
            if text.takes("????", Role::Cell) {
                text.push(Plane::Hud, fonts::cell_item(hud, "????", Role::Cell, Rect::new(x, 16, 32, 16), pal[1], pal[2]));
                continue;
            }
            for i in 0..8i32 {
                let e = MapEntry { tile: hud.first_tile + 2 * HIDDEN_GLYPH as u16 + (i / 4) as u16, hflip: false, vflip: false, palette: 13 };
                put_px(layer, hud, pal, e, x + 8 * (i % 4), 8 * (2 + i / 4));
            }
        }
    }

    // Timed or finite-use PAs with a separate countdown keep the hand window intact.
    // Both sides render in their own 120px half (`AREE 0x08018094`, `B6XJ OV0 0x0206AD48`).
    let (local_at, local_anchor, other_at, other_anchor) = if seat.at == At::Right {
        (At::Right, Anchor::TOP_RIGHT, At::Left, Anchor::TOP_LEFT)
    } else {
        (At::Left, Anchor::TOP_LEFT, At::Right, Anchor::TOP_RIGHT)
    };
    if !open && !hide_boxes && !b.is_dimmed() && !state.was_over && !result_started(b) {
        let pal = hud_hp_palette(hud, version, 0);
        let classic = classic_hud_layout(b);
        for (side, anchor, side_at) in [(local, local_anchor, local_at), (local ^ 1, other_anchor, other_at)] {
            if side != local && !seat.draws_other() {
                continue;
            }
            if let Some(countdown) = pa_countdown(b, side) {
                keep_to(seat, anchor, (&mut *layer, &mut *scratch), list, text);
                let chip = countdown.chip();
                let words = text.strings.chip_name(&b.content, chip);
                let name = name_glyphs(b, hud, words, chip, problems);
                draw_pa_countdown(side_at, layer, hud, pal, text, (words, &name), countdown, classic);
            }
        }
    }

    // NumberMan DieBomb 2-line formula banner (`AREJ 0x08017DF8`, `B6XJ OV0 0x0206AB38`).
    if !open && !hide_boxes && !state.was_over && !result_started(b) {
        let pal = hud_hp_palette(hud, version, 0);
        for (side, anchor, side_at) in [(local, local_anchor, local_at), (local ^ 1, other_anchor, other_at)] {
            if side != local && !seat.draws_other() {
                continue;
            }
            if let Some(banner) = b.die_bomb[side as usize & 1] {
                keep_to(seat, anchor, (&mut *layer, &mut *scratch), list, text);
                draw_die_bomb_banner(side_at, layer, hud, pal, text, banner);
            }
        }
    }

    // The judge's numbers under its banner: the damage each side dealt,
    // the local side's on the left, around "VS" (`sub_801D048`: the HUD
    // layer's damage digits, the left number ending at column 13, the
    // right one starting at column 17), until the banner slides out.
    // (The banner's layout is its game's, by its number there; the
    // banner's lookup is the banner's own, below.)
    // (The graphics say when: EXE4's only from the banner's hold, until its
    // release slides it out.)
    keep_to(seat, Anchor::CENTER, (&mut *layer, &mut *scratch), list, text);
    let step = b.banner_block_for(local).step;
    let judge_shown = if hud.layout.judge_from_hold { step == 4 } else { step < 8 };
    if seat.draws_shared() && b.banner_for(local).is_some_and(|id| crate::lookups::is_judge(graphics, &b.content, id)) && judge_shown {
        let pal = hud_hp_palette(hud, version, 0);
        let j = &b.fight.judge;
        // While the digits roll the numbers are random; then the damage
        // the other side took and the local side took. The numbers are
        // drawn on the ticks that roll and the ticks that show the damage:
        // the tick between leaves what was there.
        let rolling = j.step == 4 && (j.sub == 4 && j.timer != 0x3C || j.sub == 8 && !j.sub_init);
        let taken = |side: u8| j.damage[1 - (side as usize & 1)];
        let (left, right) = if rolling { (j.rolled[0], j.rolled[1]) } else { (taken(local ^ 1), taken(local)) };
        let digit = |layer: &mut Layer, d: u8, col: i32| {
            for half in 0..2u16 {
                let e = MapEntry { tile: hud.first_tile + 2 * (DAMAGE_DIGIT as u16 + (d - b'0') as u16) + half, hflip: false, vflip: false, palette: 13 };
                put(layer, hud, pal, e, col, 5 + half as i32);
            }
        };
        let (left, right) = (left.min(9999).to_string(), right.min(9999).to_string());
        // With the sharp HUD the numbers in the numbers' font, in the
        // digits' look (`numbers::laid`): the left one ending where the
        // original's does, the right one starting where it does.
        let set = text
            .draws_numbers()
            .then(|| crate::lookups::letters(hud.letters.damage_digits.as_ref(), || "the damage digits".into(), problems))
            .flatten()
            .map(|d| crate::numbers::NumberSet::of(d, pal));
        let lettered = set.and_then(|set| {
            let ends = crate::numbers::picture_span(&set, 8 * (13 - left.len() as i32), left.len()).1;
            let starts = crate::numbers::picture_span(&set, 17 * 8, right.len()).0;
            let mut items = crate::numbers::laid(text, &[(left.clone(), &set)], 5 * 8, crate::numbers::Anchor::Right(ends))?.0;
            items.extend(crate::numbers::laid(text, &[(right.clone(), &set)], 5 * 8, crate::numbers::Anchor::Left(starts))?.0);
            Some(items)
        });
        match lettered {
            Some(items) => items.into_iter().for_each(|item| text.push(Plane::Hud, item)),
            None => {
                for (i, d) in left.bytes().enumerate() {
                    digit(layer, d, 13 - left.len() as i32 + i as i32);
                }
                for (i, d) in right.bytes().enumerate() {
                    digit(layer, d, 17 + i as i32);
                }
            }
        }
        let (vs, _) = fonts::cell_glyphs(hud, "VS");
        fonts::layer_text(text, Plane::Hud, layer, hud, "VS", &vs, vs.len(), pal, (14 * 8, 5 * 8), (Role::Cell, Align::Left));
    }

    // The HUD's text lines, in the HP box's palette as the chip's name is.
    // The turn timer's seconds (from the 15th turn of a netbattle), then
    // "TIME UP!", at the top (`sub_801E398`: 8 glyphs from column 11),
    // while the fight runs.
    // "TIME UP!" stays for the judge's first second.
    // (The timer and the message under the gauge keep to the top, with it.)
    keep_to(seat, Anchor::TOP, (&mut *layer, &mut *scratch), list, text);
    let text_palette = hud_hp_palette(hud, version, color.min(2));
    let timed = match b.fight.state {
        fight::FIGHTING | fight::PAUSE => b.fight.turn_timer != TURN_TICKS,
        fight::JUDGE => b.fight.sub == 0 && !hud.layout.timer_uses_banner_digits,
        _ => false,
    };
    // The timer's text and a message's are rendered into one line of tiles,
    // the timer's eight glyphs over the message's first eight
    // (`sub_801E398` and `sub_801E270`, both to 0x6009560; EXE4's
    // 0x08016362 and 0x080162CC to 0x06009580): the timer's every tick the
    // fight runs from the 15th turn (`sub_800A1AA`'s caller; EXE4's
    // 0x08008094), the message's as it starts, later in its tick. So on a
    // message's first frame the timer's row reads the message's first
    // eight glyphs, and from the next the message's row starts with the
    // timer's ("    1    HIT!", "TIME UP! HIT!"). (The original's tiles:
    // laid-out strings' lines stay whole.)
    let timer_seconds = (b.fight.turn_timer / 60) as usize;
    let timer_line = TEXT_TIME_UP + timer_seconds;
    let late = b.late_turns() && b.round.mode == mode::FIGHTING;
    let one_line = late && !hud.layout.timer_uses_banner_digits && !text.lays_out_strings();
    let message = b.message.map(|m| {
        let line = match m.message {
            saito_battle::hud::Message::CounterHit => TEXT_COUNTER_HIT,
        };
        (line, m.ticks == saito_battle::hud::MessageLine::SHOWN_TICKS - 1)
    });
    if late && timed && seat.draws_shared() {
        if hud.layout.timer_uses_banner_digits {
            draw_timer_digits(hud, version, timer_seconds, list, text, problems);
        } else {
            let line = match message {
                Some((line, true)) if one_line => line,
                _ => timer_line,
            };
            draw_text(layer, text, hud, text_palette, line, (11, 0, 8), problems);
        }
    }
    // The custom screen's time limit (saito's own, not the original's:
    // `RoundSetup::custom_screen_limit`): the seconds left on the local
    // player's screen, the whole time it counts (`time_left`).
    if let Some(left) = b.custom_time_left(local) {
        keep_to(seat, Anchor::TOP_RIGHT, (&mut *layer, &mut *scratch), list, text);
        time_left(layer, text, hud, left, TimeAt::Corner(seat), problems);
        keep_to(seat, Anchor::TOP, (&mut *layer, &mut *scratch), list, text);
    }
    // The message under the gauge (`sub_801E270`: 17 glyphs from column 7;
    // the game's place), which every console shows.
    if let Some((line, first)) = message.filter(|_| seat.draws_shared()) {
        let (column, row, width) = hud.layout.message;
        let over = (one_line && !first).then_some(timer_line);
        let row = if columns {
            keep_to(seat, Anchor::BOTTOM, (&mut *layer, &mut *scratch), list, text);
            16
        } else {
            row
        };
        draw_text_under(layer, text, hud, text_palette, line, over, (column as i32, row as i32, width as usize), problems);
    }

    // The next chip's name (and damage) at the bottom left, while the
    // navi stands holding chips.
    if let Some(r) = player.filter(|_| !real_hand) {
        let o = b.objects.get(r);
        let hand = &b.hands[local as usize];
        let pa = pa_countdown(b, local).is_none().then(|| pa_chip(b, local)).flatten();
        if pa.is_some() && !b.paused && !b.is_dimmed() && !state.was_over {
            keep_to(seat, Anchor::BOTTOM_LEFT, (&mut *layer, &mut *scratch), list, text);
            draw_pa_meter(b, local, seat, layer);
        }
        if b.chip_hud_for(local).window
            && let Some(chip) = pa.or_else(|| hand.next_chip().filter(|_| o.chips_held != 0))
        {
            let damage = if pa.is_some() {
                (saito_battle::hand::chip_damage(b, pa, local), 0, false)
            } else {
                let base = hand.damage[hand.cursor as usize];
                let bonus = saito_battle::kinds::player::next_chip_bonus(b, r);
                (base, bonus, saito_battle::kinds::player::next_chip_doubles(b, r))
            };
            let pal = hud_hp_palette(hud, version, color.min(2));
            keep_to(seat, Anchor::BOTTOM_LEFT, (&mut *layer, &mut *scratch), list, text);
            // (On the right of a screen of both, at the bottom right: laid
            // out from the left in the scratch layer as its console lays it,
            // then put against the right edge.)
            let end = if seat.mirrored() {
                scratch.clear();
                let mark = text.mark();
                let end = draw_chip_name(b, scratch, text, hud, pal, chip, damage, problems);
                let dx = seat.x(0, end);
                layer.put_moved(scratch, dx);
                text.move_since(mark, dx);
                end
            } else {
                draw_chip_name(b, layer, text, hud, pal, chip, damage, problems)
            };
            // (Shown by the screen's close, before the navi's first
            // decision, where the caller asks.)
            const AT_CLOSE: &str = "chip-window-at-close";
            if b.chip_hud_for(local).from_close && problems.wants(AT_CLOSE) {
                problems.mark(seat.rect([0, 18 * 8, end, 20 * 8]), AT_CLOSE.to_string());
            }
        }
    }

    // Sprites, in the HUD tasks' order (`sub_801BF64`), each where its task
    // puts it among the sprite layers: the chip icons and the opponents' HP
    // among the field's sprites, by depth bucket (an object low on the
    // screen covers them); the mugshot, the banner and the other player's
    // chip name in the front layer.
    keep_to(seat, Anchor::CENTER, (&mut *layer, &mut *scratch), list, text);
    if !state.was_over {
        // In a netbattle the other player's navi has no icons: its entry is
        // taken out as it is set up (`sub_80172F0`), and again whenever the
        // local navi's status is reset (`sub_80144C0`), unless its form's
        // reset puts it back (EXE5's SearchSoul, 0x08011C0C: the chip HUD's
        // `opponent`). On a screen of both each navi's are its own console's.
        let filled = layer.size() != crate::compose::Size::ORIGINAL;
        let link = b.setup.settings.effects & saito_battle::setup::effects::LINK != 0;
        let shows_opponent = b.chip_hud_for(local).opponent;
        for side in 0..2u8 {
            if let Some(r) = b.player(side).filter(|_| side == local || (seat.draws_other() && (!link || shows_opponent))) {
                icon_parts(b, graphics, r, view, seat, filled, list, problems);
            }
        }
    }
    // The HP numbers, each place in turn (`sub_801C202`), but none while
    // the console's navi is blind: its visibility routine (`sub_8016934`,
    // EXE4's 0x08010430) shows their draw task each tick and ends it while
    // the navi is blind (`sub_801DA48`, `sub_801DACC` with task 2; EXE6's
    // and EXE5's only while the navi has an action, as a fighting navi
    // has). The places stay, and their numbers roll on (the update task).
    let blind = b
        .player(local)
        .and_then(|p| b.objects.get(p).collision)
        .is_some_and(|c| b.collision.get(c).f1 & saito_battle::collision::f1::BLIND != 0);
    // (On a screen of both, none under a navi: both navis' HP are in the
    // corners' boxes; and the right console's none under what the left's
    // numbers.)
    let filled = layer.size() != crate::compose::Size::ORIGINAL;
    let navi = |r: ObjectRef| (0..2).any(|side| b.player(side) == Some(r));
    let numbered_left = |r: ObjectRef| b.hp_numbers[(local ^ 1) as usize & 1].iter().flatten().any(|n| n.object == r);
    for e in state.hp_numbers.iter().flatten().filter(|_| !blind) {
        // Under the object wherever its position is on the screen, seen or
        // not (`sub_800362C`): a navi that blinks after a hit keeps its
        // number; in EXE1–3 and OSS (`invis_hides_from_opponent`), an
        // opponent hidden by Invis hides its overhead HP number too
        // (`AREE 0x0807BA5E`, `AE2E 0x0800DBA4`, `A6BE 0x080103F0`).
        let number = e.number;
        if seat.shows == Shows::Own && (navi(number.object) || (seat.mirrored() && numbered_left(number.object))) {
            continue;
        }
        let o = b.objects.get(number.object);
        let invis_hidden = b.game_rules().invis_hides_from_opponent
            && navi(number.object)
            && o.alliance & 1 != local & 1
            && !b.visible_to(number.object, local)
            && o.collision.is_some_and(|c| b.collision.get(c).f1 & saito_battle::collision::f1::INVISIBLE != 0);
        if invis_hidden {
            continue;
        }
        let p = project_hud((o.pos.x, o.pos.y, o.pos.z), view);
        if !on_screen(p) || (filled && crate::objects::combatant_parked_offscreen(b, number.object)) {
            continue;
        }
        // The damage taken instead (`sub_801C296`'s flag 0x10), from the
        // place without centering (flag 8).
        let value = if number.damage { o.max_hp.wrapping_sub(e.shown) } else { e.shown };
        let n = value.min(9999).to_string().len() as i32;
        // (Its four cells; mirrored about the object where the seat
        // mirrors, as its digits' pixels are, upright: `Seat::ink_shift`.)
        let x = seat.about(p.x, number.dx as i32 + if number.damage { 0 } else { 4 * n - 32 }, 32);
        let dy = if navi(number.object) && number.dy == 0 {
            match text.opponent_hp_position() {
                crate::render::OpponentHpPosition::Original => hud.layout.navi_hp_dy as i32,
                crate::render::OpponentHpPosition::Above => crate::render::OpponentHpPosition::ABOVE_DY,
                crate::render::OpponentHpPosition::Below => crate::render::OpponentHpPosition::BELOW_DY,
            }
        } else {
            number.dy as i32
        };
        let y = p.y + dy;
        let digits = &hud.enemy_digits[e.color.min(2) as usize];
        let shown: Vec<SpritePart> = digits4(value)
            .into_iter()
            .enumerate()
            .filter(|&(_, d)| d != 10)
            .map(|(k, d)| glyph(digits, d, hud.enemy_palette, x + 8 * k as i32, y, hud.layout.hp_number_priority, None))
            .collect();
        let x = x + seat.ink_shift(&shown, x, 32);
        let fine = project_hud_fine((o.pos.x, o.pos.y, o.pos.z), view);
        // With the sharp HUD the number (the HP, or the damage taken) in
        // the numbers' font, in the digits' look (`numbers::laid`): centered
        // where the original's is, or the damage taken from where it starts,
        // with blank parts in their places.
        let words = value.min(9999).to_string();
        let first = 4 - words.len() as i32;
        let found = text.draws_numbers().then(|| hud.letters.enemy_digits[e.color.min(2) as usize].as_ref()).flatten();
        let lettered = found
            .map(|d| crate::numbers::NumberSet::of(d, &hud.enemy_palette))
            .and_then(|set| {
                let (a, b) = crate::numbers::picture_span(&set, x + 8 * first, words.len());
                let anchor = if number.damage { crate::numbers::Anchor::Left(a) } else { crate::numbers::Anchor::Center((a + b) / 2.0) };
                crate::numbers::laid(text, &[(words, &set)], y, anchor).map(|l| l.0)
            });
        let mut group = Vec::new();
        for (k, d) in digits4(value).into_iter().enumerate() {
            if d == 10 {
                continue;
            }
            let (tiles, d) = if lettered.is_some() { (&*BLANK_GLYPH, 0) } else { (digits, d) };
            group.push(glyph(tiles, d, hud.enemy_palette, x + 8 * k as i32, y, hud.layout.hp_number_priority, None));
        }
        let tag = lettered.as_ref().map(|_| text.tag());
        list.insert_placed(FIELD_LAYER, HP_BUCKET, group, tag, (fine.x, fine.y));
        for item in lettered.into_iter().flatten() {
            // (Its true place between the frame's pixels, where the
            // smooth motion draws the digits there.)
            let item = if smooth.on { TextItem { fine: (item.fine.0 + fine.x, item.fine.1 + fine.y), ..item } } else { item };
            text.push(Plane::Sprite(tag.unwrap_or_default()), item);
        }
    }
    // A flickering emotion window is black two ticks of every four
    // (`sub_801CC94`: its palette blanks), and isn't drawn on the middle
    // two of the flicker's twelve (`sub_801CDEC`).
    let window = b.consoles[local as usize & 1].emotion_window;
    let flicker = window.flicker_ticks;
    // (The window stays through the damage judge, under its banner: its
    // task stops with the round's result.)
    let over = state.was_over && !window.running;
    let hidden = b.hud_hidden.emotion_window || !b.game_rules().emotion.enabled;
    if let Some(r) = player.filter(|_| !over && !hidden && !hide_mugshot && !matches!(flicker, 5 | 6)) {
        keep_to(seat, Anchor::TOP_LEFT, (&mut *layer, &mut *scratch), list, text);
        let mut group = Vec::new();
        let mut items = mugshot_parts(b, hud, graphics, state, r, (shift, seat, screen_layer), (shared, text), &mut group, problems);
        if window.flickers != 0 && (flicker + 1) & 2 != 0 {
            for part in &mut group {
                part.palette = [0; 16];
            }
            // (The count and the shapes black out with the window.)
            for item in &mut items {
                if let Some(f) = item.fitted.as_mut() {
                    f.fill.iter_mut().for_each(|c| *c = 0);
                    f.rim = f.rim.map(|_| 0);
                    f.shadow = f.shadow.map(|_| 0);
                }
                if let Some(d) = item.drawn.as_mut() {
                    d.pieces.iter_mut().for_each(|p| p.colors.iter_mut().for_each(|c| *c = 0));
                    d.hash = d.hash.wrapping_add(1);
                }
            }
        }
        if items.is_empty() {
            list.insert_at(FRONT_LAYER, 0, group);
        } else {
            let tag = text.tag();
            list.insert_tagged(FRONT_LAYER, 0, group, Some(tag));
            for item in items {
                text.push(Plane::Sprite(tag), item);
            }
        }
    }
    // The banner block's banner, where no telop lays on it. (The banner's
    // own game's HUD draws it, by its number there.) On a screen of both the
    // round's result banner is drawn once in the center from the left player's
    // perspective (S-137).
    let banner = banner_of(b, seat);
    let block = b.banner_block_for(seat.side);
    let telops = telops_of(b, seat);
    if let (Some(id), None) = (banner, telops[0]) {
        keep_to(seat, if is_program_advance_banner(b, id) { Anchor::TOP_LEFT } else { Anchor::CENTER }, (&mut *layer, &mut *scratch), list, text);
        let mut group = Vec::new();
        let mut words = Vec::new();
        if let Some((h, layout, number)) = crate::lookups::banner(graphics, &b.content, id, problems) {
            // With the sharp HUD its words in the lettering font over its
            // bar, where the strings have them; blank parts stand in for
            // its glyphs. (Not where a telop's load changed its glyphs or
            // its palette: `TelopTiles`, EXE4's.)
            let clean = shared.banner.is_empty() && shared.banner_palette.is_none();
            // (A logo drawn whole as shapes where the game's graphics have its drawing,
            // its words on it as text: the Program Advance's; else the
            // words over the bar.)
            if clean && text.draws_shapes()
                && let Some(logo) = &layout.logo
            {
                let (x, y) = (layout.x as i32, layout.y as i32);
                let vscale = Some(banner_scale(block));
                let clip = Rect::new(x, 0, 160, crate::compose::HEIGHT as i32);
                let bpal = hud_banner_palette(h, version);
                let d = crate::shapes::drawn(logo, |_, c| bpal[c as usize & 15], (false, false), None);
                let item = TextItem { vscale, ..crate::shapes::item(d, (x, y), (logo.size[0] as i32, logo.size[1] as i32)) };
                words = vec![TextItem { clip, ..item }];
                // (Its words on it, as text, squashed with it.)
                for item in crate::shapes::words(logo, |_, c| bpal[c as usize & 15], text, &b.content, problems) {
                    words.push(TextItem { rect: item.rect.offset(x, y), vscale, clip, ..item });
                }
            } else {
                words = clean.then(|| lettered_banner(b, block, h, version, layout, number, id, text, problems)).flatten().unwrap_or_default();
            }
            banner_parts(b, block, h, version, layout, id, number, !words.is_empty(), &mut group);
            if words.is_empty() {
                // (The glyphs and the palette a telop loaded over the
                // banner's: `TelopTiles`.)
                let at = if layout.number_at.is_some() { 2 } else { 0 };
                shared.patch(&mut group, &shared.banner, at, 20);
                if let Some(p) = shared.banner_palette {
                    group.iter_mut().for_each(|part| part.palette = p);
                }
            }
            if seat.mirrored() && is_program_advance_banner(b, id) {
                // A Program Advance banner mirrors alongside the mirrored PA chip names.
                let (from, to) = banner_ink(layout);
                let (x, w) = (layout.x as i32 + from, to - from);
                crate::seat::move_parts(&mut group, &mut words, seat.x(x, w) - x);
            }
        }
        insert_named(list, text, 0, group, words);
    }
    keep_to(seat, Anchor::CENTER, (&mut *layer, &mut *scratch), list, text);
    // The telops: the banner block's, and the other player's on its own
    // block where telops run apart from the banners (beside a banner, then).
    // (A telop shows whether or not its banner has an id: a game whose telop
    // has no banner of its own, EXE4's, draws it in its HUD's own look.)
    let announcement_style = |style| {
        let mut style = shared.telop_style(style);
        if columns {
            style.at.1 = 144;
        }
        style
    };
    let announcement_anchor = |anchor: Anchor| {
        if columns { Anchor::new(anchor.horizontal, crate::compose::Vertical::Bottom) } else { anchor }
    };
    for (telop, block) in telops.into_iter().flatten() {
        // (Centered in its half of the screen: the viewer's left, the other
        // player's right — or centered across the top when `telop.centered`.)
        let anchor = if telop.centered {
            Anchor::TOP
        } else if telop.remote {
            Anchor::TOP_RIGHT
        } else {
            Anchor::TOP_LEFT
        };
        keep_to(seat, announcement_anchor(anchor), (&mut *layer, &mut *scratch), list, text);
        let mut group = Vec::new();
        let style = match (&hud.layout.telop, banner) {
            (Some(look), _) if telop.centered => Some(TelopStyle::own_centered(hud, look)),
            (Some(look), _) => Some(TelopStyle::own(hud, look, telop.remote)),
            (None, Some(id)) => crate::lookups::telop(graphics, &b.content, id, problems).map(|(h, layout, _)| TelopStyle::banner(h, layout)),
            (None, None) => {
                crate::lookups::telop_without_look(problems);
                None
            }
        };
        let style = style.map(announcement_style);
        let named = style.map(|style| telop_parts(b, style, telop, &block, &mut group, text, problems));
        let laid = named.unwrap_or_default();
        if telop.remote && !telop.centered {
            shared.patch(&mut group, &shared.right, 0, laid.glyphs);
        }
        shared.patch_signs(&mut group, laid.signs);
        insert_named(list, text, NAME_BUCKET, group, laid.name);
    }
    if let Some(used) = b.used_chip_for(local) {
        // (On a screen of both the right console's at the left: its
        // mirrored place, `seat::mirror_run`.)
        keep_to(seat, announcement_anchor(Anchor::TOP_RIGHT), (&mut *layer, &mut *scratch), list, text);
        let mut group = Vec::new();
        // (In the place of the other player's telop: the game's own, or its
        // telop banner's.)
        let style = match &hud.layout.telop {
            Some(look) => Some(TelopStyle::own(hud, look, true)),
            None => match b.roles().try_banner(saito_battle::content::BannerRole::TelopRemote) {
                Some(remote) => {
                    crate::lookups::telop(graphics, &b.content, remote, problems).map(|(_, layout, _)| TelopStyle::banner(hud, layout))
                }
                None => {
                    crate::lookups::telop_without_look(problems);
                    None
                }
            },
        };
        if let Some(style) = style.map(announcement_style) {
            let mut laid = used_chip_parts(b, style, used, &mut group, text, problems);
            shared.patch(&mut group, &shared.right, 0, laid.glyphs);
            shared.patch_signs(&mut group, laid.signs);
            // (The left player's on a screen of both: as the right console
            // names it, at the mirrored place, read as laid.)
            crate::seat::mirror_run(seat, &mut group, &mut laid.name);
            insert_named(list, text, NAME_BUCKET, group, laid.name);
        }
    }
    // "PAUSE" in the middle while a player holds the battle (`sub_801C9E4`:
    // a 32x16 and an 8x16 sprite at its place, EXE6's (100, 63), in the
    // opponents' HP digits' palette).
    keep_to(seat, Anchor::CENTER, (&mut *layer, &mut *scratch), list, text);
    if seat.draws_shared() && b.round.mode == mode::FIGHTING && b.fight.state == fight::PAUSE {
        let (x, y) = (hud.layout.pause.0 as i32, hud.layout.pause.1 as i32);
        // With the sharp HUD its word in the lettering font, in its look,
        // with blank parts in its glyphs' places.
        let word = lettered_word(b, text, "pause", hud.letters.pause.as_ref(), &hud.enemy_palette, Lettering::display, problems)
            .map(|(words, look)| look.in_place(words, (x, y), 16));
        let tiles = if word.is_some() { &*BLANK_GLYPH } else { &hud.pause };
        let group = (0..5).map(|k| glyph(tiles, if word.is_some() { 0 } else { k }, hud.enemy_palette, x + 8 * k as i32, y, 0, None)).collect();
        insert_named(list, text, NAME_BUCKET, group, word);
    }
    warning_parts(b, hud, view, seat, list, problems);
}

/// What `seat`'s console draws next keeps to `anchor` (on the right of a
/// screen of both, the other edge: `Seat::edge`), in a frame wider than the
/// original's: the HUD layer's tiles and the scratch layer's, the sprites
/// queued and the text items.
pub(crate) fn keep_to(seat: Seat, anchor: Anchor, (layer, scratch): (&mut Layer, &mut Layer), list: &mut SpriteList, text: &mut TextSink) {
    let anchor = seat.edge(anchor);
    layer.keep_to(anchor);
    scratch.keep_to(anchor);
    list.anchor = anchor;
    text.anchor = anchor;
}

/// The columns of a banner's picture that show (its twenty 8x16 glyphs,
/// `banner_parts`), from its left: the first, one past the last (all of
/// them where none shows).
fn banner_ink(layout: &saito_assets::BannerLayout) -> (i32, i32) {
    let shows = |column: usize| {
        let (glyph, x) = (column / 8, column % 8);
        (0..2).any(|half| layout.glyphs.get(2 * glyph + half).is_some_and(|t| (0..8).any(|y| t[y * 8 + x] != 0)))
    };
    let columns = (layout.glyphs.len() / 2) * 8;
    match ((0..columns).find(|&c| shows(c)), (0..columns).rev().find(|&c| shows(c))) {
        (Some(first), Some(last)) => (first as i32, last as i32 + 1),
        _ => (0, columns as i32),
    }
}

/// The telops `seat` draws: its console's ([`Battle::telops_for`]); on a
/// screen of both, the left's draws both players', each on its own side and
/// named as its user's console names it ([`Battle::telops_for_both`]), and
/// the right's none.
fn telops_of(b: &Battle, seat: Seat) -> [Option<(ShownTelop, Banner)>; 2] {
    match (seat.shows, seat.at) {
        (Shows::Screen, _) => b.telops_for(seat.side),
        (_, At::Right) => [None, None],
        _ => b.telops_for_both(seat.side),
    }
}

fn is_program_advance_banner(b: &Battle, id: BannerId) -> bool {
    let roles = b.roles();
    roles.try_banner(saito_battle::content::BannerRole::ProgramAdvance) == Some(id)
        || roles.try_banner(saito_battle::content::BannerRole::ProgramAdvanceEmpty) == Some(id)
}

/// The banner `seat` draws: its console's ([`Battle::banner_for`]); on the
/// right of a screen of both, its own Program Advance's alone (all other
/// banners, including the round's result banner, are drawn once in the center
/// from the left seat's perspective: S-137).
fn banner_of(b: &Battle, seat: Seat) -> Option<BannerId> {
    match (seat.shows, seat.at) {
        (Shows::Own, At::Right) => None,
        (Shows::Half, At::Right) => b.banner_for(seat.side).filter(|&id| is_program_advance_banner(b, id)),
        _ => b.banner_for(seat.side),
    }
}

/// Queue a front-layer group; one whose words are on the text layer
/// (`items`: a chip's name, its numbers, a banner's words) is tagged, so
/// the items are as deep as its parts.
fn insert_named<'a>(list: &mut SpriteList<'a>, text: &mut TextSink, bucket: usize, group: Vec<SpritePart<'a>>, items: impl IntoIterator<Item = TextItem>) {
    let mut items = items.into_iter().peekable();
    if items.peek().is_none() {
        return list.insert_at(FRONT_LAYER, bucket, group);
    }
    let tag = text.tag();
    list.insert_tagged(FRONT_LAYER, bucket, group, Some(tag));
    for item in items {
        text.push(Plane::Sprite(tag), item);
    }
}

/// Where a warning marker over the custom gauge is.
const GAUGE_WARNING: (i32, i32) = (0x78, 0x0C);

/// The warning markers the console shows this tick (`sub_800AE90`), which
/// the main loop queues after the HUD's sprites (`sub_8009FCC`): a 16x16
/// arrow over the custom gauge or over a place on the field (projected as
/// the HUD's pieces are), the second frame while bit 3 of the console's
/// frame counter is set; none unless its place is within 16 pixels of the
/// screen's top left and its bottom right below (x + 16, y + 16) < (0xFF,
/// 0xB0). (A place left of or above the screen, within 16 pixels, makes
/// the original write a garbled sprite: not drawn here, and no netbattle
/// marker goes there.) `seat`'s console's: on the right of a screen of
/// both, those the left's doesn't show, a place's mirrored about it.
fn warning_parts<'a>(b: &Battle, hud: &'a Hud, view: &View, seat: Seat, list: &mut SpriteList<'a>, problems: &mut Problems) {
    let console = seat.side as usize & 1;
    let saved_anchor = list.anchor;
    for w in &b.warnings[console] {
        if seat.mirrored() && b.warnings[console ^ 1].contains(w) {
            continue;
        }
        let ((x, y), fine) = match w.at {
            None => (GAUGE_WARNING, (0, 0)),
            Some(at) => {
                let p = project_hud((at.x, at.y, at.z), view);
                let f = project_hud_fine((at.x, at.y, at.z), view);
                ((seat.about(p.x, 0, 16), p.y), (f.x, f.y))
            }
        };
        if !(0..0xFF - 16).contains(&x) || !(0..0xB0 - 16).contains(&y) {
            continue;
        }
        if !crate::lookups::warning(hud, problems) {
            continue;
        }
        let frame = if b.consoles[console].frames & 8 != 0 { 4 } else { 0 };
        let part = SpritePart { first_tile: frame, priority: 0, ..block(&hud.warning, 16, 16, hud.warning_palette, x, y) };
        // (A place's mirrored as its arrow's pixels are, upright.)
        let shift = if w.at.is_some() { seat.ink_shift(std::slice::from_ref(&part), x, 16) } else { 0 };
        let part = SpritePart { x: x + shift, ..part };
        // A gauge warning (FstGauge / SloGauge arrow, `w.at == None`) belongs to the custom gauge
        // anchored at the top edge (`Anchor::TOP`), whereas a field warning stays with the field
        // (`Anchor::CENTER`).
        list.anchor = if w.at.is_none() { Anchor::TOP } else { Anchor::CENTER };
        list.insert_placed(FRONT_LAYER, 0, vec![part], None, fine);
    }
    list.anchor = saved_anchor;
}

/// The sprite layers the HUD's tasks insert into (`sub_802FE28`'s r2), and
/// their depth buckets (r3): the front layer's first bucket for the mugshot
/// and the banners, its bucket 6 for a telop and the other player's chip
/// name; among the field's sprites, bucket 0xDF for the opponents' HP and
/// 0xD0 plus the chips left for each chip icon.
const FRONT_LAYER: usize = 0;
const FIELD_LAYER: usize = 2;
const NAME_BUCKET: usize = 6;
const HP_BUCKET: usize = 0xDF;
const ICON_BUCKET: usize = 0xD0;

fn put(layer: &mut Layer, hud: &Hud, pal: &Palette, e: MapEntry, tx: i32, ty: i32) {
    put_px(layer, hud, pal, e, tx * 8, ty * 8);
}

/// `put` at a pixel position.
fn put_px(layer: &mut Layer, hud: &Hud, pal: &Palette, e: MapEntry, x: i32, y: i32) {
    // (The gauge's tiles follow the HUD layer's in EXE6's and EXE5's VRAM,
    // and come before them in EXE4's: a tile is the block's it falls in.)
    let tile = e
        .tile
        .checked_sub(hud.gauge_first_tile)
        .and_then(|i| hud.gauge_tiles.get(i as usize))
        .or_else(|| e.tile.checked_sub(hud.first_tile).and_then(|i| hud.tiles.get(i as usize)));
    if let Some(t) = tile {
        layer.draw_tile(t, pal, x, y, e.hflip, e.vflip);
    }
}

/// A chip's name in the font's glyphs: its display text (the content's
/// own, or the player's language's: `DisplayText::chip_name`), written in the
/// characters the game's font has (`sub_8027D10`'s text for the chip, at
/// most eight glyphs).
fn name_glyphs(b: &Battle, hud: &Hud, name: &str, chip: ChipHandle, problems: &mut Problems) -> Vec<u16> {
    let mut glyphs = crate::lookups::chip_name(hud, &b.content, chip, name, problems);
    glyphs.truncate(8);
    glyphs
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PaCountdown {
    Timed(ChipHandle, u16),
    Uses(ChipHandle, u8),
}

impl PaCountdown {
    fn chip(self) -> ChipHandle {
        match self {
            Self::Timed(chip, _) | Self::Uses(chip, _) => chip,
        }
    }
}

fn pa_countdown(b: &Battle, side: u8) -> Option<PaCountdown> {
    let FieldValue::Ref(Some((Registry::Chip, chip))) = b.stat(side, StatRole::PaCountdown)? else { return None };
    let chip = ChipHandle(chip);
    if let Some(FieldValue::U8(uses)) = b.stat(side, StatRole::PaUses)
        && uses > 0
    {
        return Some(PaCountdown::Uses(chip, uses));
    }
    let FieldValue::U16(ticks) = b.stat(side, StatRole::PaTicks)? else { return None };
    (ticks > 0).then_some(PaCountdown::Timed(chip, ticks))
}

#[allow(clippy::too_many_arguments)]
fn draw_pa_countdown(
    side_at: At,
    layer: &mut Layer,
    hud: &Hud,
    pal: &Palette,
    text: &mut TextSink,
    (words, name): (&str, &[u16]),
    countdown: PaCountdown,
    exe1_layout: bool,
) {
    let sharp_name = text.takes(words, Role::FittedCell);
    let cells = if sharp_name { fonts::box_cells(text, words, name.len(), Role::FittedCell) } else { name.len() };
    let name_w = if sharp_name {
        text.fitted_width(words, Role::FittedCell, 8 * cells as i32).map_or(8 * cells as i32, |w| w.ceil() as i32)
    } else {
        8 * cells as i32
    };
    let mut digits = [0usize; 5];
    let (count, clock_str) = match countdown {
        PaCountdown::Timed(_, ticks) => {
            digits = pa_clock_glyphs(ticks);
            let secs = (ticks as usize / 60).min(99);
            let frac = (ticks as usize % 60 * 0x1AAAA) >> 16;
            (5, format!("{secs:02}:{frac:02}"))
        }
        PaCountdown::Uses(_, uses) => {
            let n = usize::from(uses.min(99));
            if n >= 10 {
                digits[0] = DAMAGE_DIGIT + n / 10;
                digits[1] = DAMAGE_DIGIT + n % 10;
                (2, format!("{n}"))
            } else {
                digits[0] = DAMAGE_DIGIT + n;
                (1, format!("{n}"))
            }
        }
    };
    let sharp_clock = sharp_name && text.takes(&clock_str, Role::FittedCell);
    let clock_w = if sharp_clock {
        text.fitted_width(&clock_str, Role::FittedCell, i32::MAX).map_or(count as i32 * 8, |w| w.ceil() as i32)
    } else {
        count as i32 * 8
    };
    let gap = if sharp_name { 4 } else { 8 };
    let total_w = name_w + gap + clock_w;
    let y = hud.layout.pa_countdown_y.map(i32::from).unwrap_or(if exe1_layout { 24 } else { 32 });
    let is_right = side_at == At::Right;
    let x = if exe1_layout {
        // EXE1 (`AREE 0x08018094`, y=24) / OSS (`B6XJ OV0 0x0206AD48`, y=32):
        // centered in the caster's 120px half, clamped to the 240px viewport.
        let half_x = if is_right { 120 } else { 0 };
        (half_x + (120 - total_w) / 2).clamp(0, (crate::compose::WIDTH as i32 - total_w).max(0))
    } else if !is_right {
        0
    } else {
        (crate::compose::WIDTH as i32 - total_w).max(0)
    };
    fonts::layer_text(text, Plane::Hud, layer, hud, words, name, cells, pal, (x, y), (Role::FittedCell, Align::Left));
    let clock_x = x + name_w + gap;
    if sharp_clock {
        let clock_cells = fonts::box_cells(text, &clock_str, count, Role::FittedCell);
        let item = fonts::cell_item(hud, clock_str, Role::FittedCell, Rect::new(clock_x, y, 8 * clock_cells as i32, 16), pal[1], pal[2]);
        text.push(Plane::Hud, item);
        return;
    }
    for (i, &glyph) in digits[..count].iter().enumerate() {
        for half in 0..2 {
            let tile = hud.first_tile + (2 * glyph + half) as u16;
            let entry = MapEntry { tile, hflip: false, vflip: false, palette: 13 };
            put_px(layer, hud, pal, entry, clock_x + i as i32 * 8, y + half as i32 * 8);
        }
    }
}

fn draw_die_bomb_banner(
    side_at: At,
    layer: &mut Layer,
    hud: &Hud,
    pal: &Palette,
    text: &mut TextSink,
    banner: saito_battle::hud::DieBombBanner,
) {
    let lang = text.strings.language().unwrap_or(hud.language.as_str());
    let title = match lang {
        "zh-Hans" | "zh-Hant" if text.takes("骰子炸弹", Role::Cell) => "骰子炸弹",
        "ja" => "ダイボム",
        _ => "DieBomb",
    };
    let times = if text.takes("×", Role::Cell) || hud.font_chars.iter().any(|c| c == "×") { "×" } else { "x" };
    let formula = format!("{} {} {} = {}", banner.mult, times, banner.roll, banner.total);
    let half_x = if side_at == At::Right { 120 } else { 0 };
    for (line, y) in [(title, 16i32), (formula.as_str(), 32i32)] {
        if text.takes(line, Role::Cell) {
            let w = text.fitted_width(line, Role::Cell, i32::MAX).map_or(line.chars().count() as i32 * 8, |w| w.ceil() as i32);
            let cells = fonts::box_cells(text, line, line.chars().count(), Role::Cell);
            let x = (half_x + (120 - w) / 2).clamp(0, (crate::compose::WIDTH as i32 - w).max(0));
            let item = fonts::cell_item(hud, line, Role::Cell, Rect::new(x, y, 8 * cells as i32, 16), pal[1], pal[2]);
            text.push(Plane::Hud, item);
        } else {
            let (glyphs, _) = fonts::cell_glyphs(hud, line);
            let w = glyphs.len() as i32 * 8;
            let x = (half_x + (120 - w) / 2).clamp(0, (crate::compose::WIDTH as i32 - w).max(0));
            fonts::draw_cell_text(layer, hud, &glyphs, glyphs.len(), pal, x, y);
        }
    }
}

// A6BE 0x08000CEC truncates the fixed-point fraction. The separator is
// glyph 12 in the damage digit set, next to the plus and question mark.
fn pa_clock_glyphs(ticks: u16) -> [usize; 5] {
    let seconds = (ticks as usize / 60).min(99);
    let fraction = (ticks as usize % 60 * 0x1AAAA) >> 16;
    [seconds / 10, seconds % 10, 12, fraction / 10, fraction % 10].map(|n| DAMAGE_DIGIT + n)
}

/// A temporary chip takes priority over the hand without moving its cursor.
fn pa_chip(b: &Battle, side: u8) -> Option<ChipHandle> {
    match b.stat(side, StatRole::PaChip)? {
        FieldValue::Ref(Some((Registry::Chip, id))) => Some(ChipHandle(id)),
        _ => None,
    }
}

/// Above the chip name, show one pip per remaining use or a continuous
/// time bar. Keep the meter visible while the chip itself is firing.
fn draw_pa_meter(b: &Battle, side: u8, seat: Seat, layer: &mut Layer) {
    let (tiles, filled, segmented) = match b.stat(side, StatRole::PaUses) {
        Some(FieldValue::U8(n)) if n > 0 => (i32::from(n.min(9)), 0, true),
        _ => {
            let Some(FieldValue::U16(left)) = b.stat(side, StatRole::PaTicks) else { return };
            let Some(FieldValue::U16(total)) = b.stat(side, StatRole::PaDuration) else { return };
            if total == 0 || left == 0 {
                return;
            }
            (6, (i32::from(left) * 46 + i32::from(total) - 1) / i32::from(total), false)
        }
    };
    let mut palette = [0; 16];
    // Dark outline, empty track, aqua fill and highlight.
    palette[1..5].copy_from_slice(&[0x2041, 0x4144, 0x6f05, 0x7ff6]);
    for i in 0..tiles {
        let mut tile = [0; 64];
        for x in 0..8 {
            if segmented && x == 7 {
                continue;
            }
            let column = i * 8 + x as i32;
            let edge = if segmented { x == 0 || x == 6 } else { column == 0 || column == 47 };
            for y in 1..6 {
                tile[y * 8 + x] = if edge || y == 1 || y == 5 {
                    1
                } else if !segmented && column > filled {
                    2
                } else if y == 2 {
                    4
                } else {
                    3
                };
            }
        }
        layer.draw_tile(&tile, &palette, seat.x(2 + i * 8, 8), 137, seat.mirrored(), false);
    }
}

/// Whether a chip's damage shows after its name.
fn shows_damage(b: &Battle, chip: ChipHandle) -> bool {
    b.content.chip(chip).flags.0 & ChipFlags::HAS_DAMAGE != 0
}

#[allow(clippy::too_many_arguments)]
fn draw_chip_name(
    b: &Battle,
    layer: &mut Layer,
    text: &mut TextSink,
    hud: &Hud,
    pal: &Palette,
    chip: ChipHandle,
    (damage, bonus, doubled): (u16, u16, bool),
    problems: &mut Problems,
) -> i32 {
    let words = text.strings.chip_name(&b.content, chip);
    let name = name_glyphs(b, hud, words, chip, problems);
    // (The text layer's box: the name's own width.)
    let cells = if text.takes(words, Role::FittedCell) { fonts::box_cells(text, words, name.len(), Role::FittedCell) } else { name.len() };
    fonts::layer_text(text, Plane::Hud, layer, hud, words, &name, cells, pal, (0, 18 * 8), (Role::FittedCell, Align::Left));
    // The damage follows the name: after the cells its glyphs take, or in
    // the sharp text after the name as the text layer draws it.
    let mut x = 8 * cells as i32;
    let mut words_end = None;
    if text.takes(words, Role::FittedCell)
        && let Some(w) = text.fitted_width(words, Role::FittedCell, 8 * cells as i32)
    {
        x = w.ceil() as i32 + 1;
        // (Where the name's ink ends: the numbers follow it ink to ink.)
        words_end = text.ink_extent(words, Role::FittedCell, 8 * cells as i32).map(|(_, end)| end).or(Some(w));
    }
    if !shows_damage(b, chip) {
        return x;
    }
    // With the sharp HUD the numbers in the numbers' font, in their
    // glyphs' looks, a word's space after the name's words.
    if let Some(looks) = NumberSets::of(hud_number_letters(hud), pal, text) {
        let from = words_end.unwrap_or(x as f32);
        if let Some((items, end)) = looks.items(text, (damage, bonus, doubled), (from, 18 * 8), Role::FittedCell) {
            for item in items {
                text.push(Plane::Hud, item);
            }
            return end.ceil() as i32;
        }
    }
    let number = |layer: &mut Layer, v: u16, x: &mut i32| {
        for c in v.to_string().bytes() {
            let d = (c - b'0') as u16;
            for half in 0..2u16 {
                let e = MapEntry { tile: hud.first_tile + 2 * (DAMAGE_DIGIT as u16 + d) + half, hflip: false, vflip: false, palette: 13 };
                put_px(layer, hud, pal, e, *x, (18 + half as i32) * 8);
            }
            *x += 8;
        }
    };
    number(layer, damage, &mut x);
    if bonus != 0 {
        for half in 0..2u16 {
            let e = MapEntry { tile: hud.first_tile + 2 * PLUS_GLYPH as u16 + half, hflip: false, vflip: false, palette: 13 };
            put_px(layer, hud, pal, e, x, (18 + half as i32) * 8);
        }
        x += 8;
        number(layer, bonus, &mut x);
    }
    // "x2" while the use would double it (two glyphs: `TIMES_GLYPH`).
    if doubled {
        for k in 0..2u16 {
            for half in 0..2u16 {
                let e = MapEntry { tile: hud.first_tile + 2 * (TIMES_GLYPH as u16 + k) + half, hflip: false, vflip: false, palette: 13 };
                put_px(layer, hud, pal, e, x + 8 * k as i32, (18 + half as i32) * 8);
            }
        }
        x += 16;
    }
    x
}

/// The game's text lines (`Hud::texts`): "TIME UP!", then the seconds 1-10;
/// and "COUNTER HIT!".
pub const TEXT_TIME_UP: usize = 3;
/// The turn timer's start: it shows once it has counted.
const TURN_TICKS: u16 = 0xA5 * 4 - 1;
pub const TEXT_COUNTER_HIT: usize = 14;

/// Draw the game's text line `line` on the HUD layer: up to `width` glyphs
/// from tile column `col`, on tile rows `row` and `row + 1`.
/// The row of the emotion window under the HP box (`mugshot_parts`): the
/// custom screen's time left's (`time_left`).
const EMOTION_WINDOW_Y: i32 = 18;

/// The custom screen's time limit's seconds left (saito's own; the user:
/// "just put it in a plain box under the name on the right side right
/// aligned", "align it with the emotion window", "maybe no box and use the
/// regular font and don't change the color", "it should have the same
/// offset as the enemy name"): the seconds of `left` (in ticks) in the 8x16
/// font, in the HP box's plain colors, set as the custom screen's enemy name
/// is (`custom::draw_names`: its cells ending at the screen's right edge, the
/// text layer's words from their left), on the emotion window's row: under
/// the opponent's name, level with the local player's emotion window. In
/// the sharp HUD, where the numbers' font draws it (the user: "for the
/// custom timer you should use the number font"), in that font in the
/// place of the HP box's digits, a cell a digit, the last ending at the
/// screen's right edge, in the plain text's colors.
/// On the right of a screen of both, at the left edge, read as laid.
///
/// Between the two windows of a screen of both where both players choose
/// (`TimeAt::Between`, C1), centered at the bottom where the windows meet.
fn time_left(layer: &mut Layer, text: &mut TextSink, hud: &Hud, left: u16, at: TimeAt, problems: &mut Problems) {
    let seconds = left.div_ceil(60).to_string();
    let pal = &hud.hp_palettes[0];
    let width = crate::compose::WIDTH as i32;
    let y = match at {
        TimeAt::Corner(_) => EMOTION_WINDOW_Y,
        TimeAt::Between => BETWEEN_WINDOWS_Y,
    };
    let lettered = text
        .draws_numbers()
        .then(|| crate::lookups::letters(hud.letters.hp_digits.as_ref(), || "the HP box's digits".into(), problems))
        .flatten()
        .and_then(|digits| {
            // (In the plain text's colors, the HP box palette's 1 with its 2 a shadow: no box is under it.)
            let set = crate::numbers::NumberSet { fill: vec![pal[1]], rim: None, shadow: Some(pal[2]), ..crate::numbers::NumberSet::of(digits, pal) };
            let end = crate::numbers::picture_span(&set, width - crate::numbers::CELL, 1).1;
            let anchor = match at {
                TimeAt::Corner(seat) if seat.mirrored() => crate::numbers::Anchor::Left(width as f32 - end),
                TimeAt::Corner(_) => crate::numbers::Anchor::Right(end),
                TimeAt::Between => crate::numbers::Anchor::Center(width as f32 / 2.0),
            };
            crate::numbers::laid(text, &[(seconds.clone(), &set)], y, anchor).map(|l| l.0)
        });
    if let Some(items) = lettered {
        items.into_iter().for_each(|item| text.push(Plane::Hud, item));
        return;
    }
    let (glyphs, _) = fonts::cell_glyphs(hud, &seconds);
    let cells = if text.takes(&seconds, Role::FittedCell) { fonts::box_cells(text, &seconds, glyphs.len(), Role::FittedCell) } else { glyphs.len() };
    let x = match at {
        TimeAt::Corner(seat) => seat.x(width - 8 * cells as i32, 8 * cells as i32),
        TimeAt::Between => (width - 8 * cells as i32) / 2,
    };
    fonts::layer_text(text, Plane::Hud, layer, hud, &seconds, &glyphs, cells, pal, (x, y), (Role::FittedCell, Align::Left));
}

/// The custom screens' time left between the two windows of a screen of
/// both where both players choose (C1): the screen's that ends first, once,
/// over the windows' edges.
pub fn time_between(b: &Battle, assets: &Bundle, (layer, names): (&mut Layer, &mut Layer), text: &mut TextSink, problems: &mut Problems) {
    // The DS panels composite over equal-depth HUD pixels in present().
    // The names layer stays above both panels and does not shake with P1.
    if [0, 1].into_iter().any(|side| custom_open(b, side)) {
        let kept = (names.anchor, text.anchor);
        names.keep_to(Anchor::TOP);
        text.anchor = Anchor::TOP;
        remaining_turns(b, assets, names, (crate::compose::WIDTH as i32 - 64) / 2, Plane::Bg0, text, problems);
        names.keep_to(kept.0);
        text.anchor = kept.1;
    }
    let hud = &assets.hud;
    if let Some(left) = [0, 1].into_iter().filter_map(|side| b.custom_time_left(side)).min() {
        // (Kept to the top with the windows it is between.)
        let kept = (layer.anchor, text.anchor);
        layer.keep_to(Anchor::TOP);
        text.anchor = Anchor::TOP;
        time_left(layer, text, hud, left, TimeAt::Between, problems);
        layer.keep_to(kept.0);
        text.anchor = kept.1;
    }
}

/// Where the custom screen's time left goes: in a console's corner (its
/// own screen's, or mirrored on the right of a screen of both), or between
/// the two windows of a screen of both.
#[derive(Clone, Copy)]
enum TimeAt {
    Corner(Seat),
    Between,
}

/// The row of the time left between two windows (C1): the windows' last
/// rows above their bottom edge (17 and 18 of 20), where they meet at the
/// screen's middle (between EXE5's two UNITE buttons).
const BETWEEN_WINDOWS_Y: i32 = 8 * 17;

fn draw_text(
    layer: &mut Layer,
    text: &mut TextSink,
    hud: &Hud,
    pal: &Palette,
    line: usize,
    (col, row, width): (i32, i32, usize),
    problems: &mut Problems,
) {
    let Some(glyphs) = crate::lookups::text_line(hud, line, problems) else { return };
    let shown = &glyphs[..glyphs.len().min(width)];
    fonts::layer_line(text, Plane::Hud, layer, hud, shown, pal, (col * 8, row * 8));
}

/// [`draw_text`], with the game's text line `over` (if any) in the place
/// of the line's first glyphs: the lines' tiles are one line's (the turn
/// timer's eight glyphs, rendered over a message's).
#[allow(clippy::too_many_arguments)]
fn draw_text_under(
    layer: &mut Layer,
    text: &mut TextSink,
    hud: &Hud,
    pal: &Palette,
    line: usize,
    over: Option<usize>,
    (col, row, width): (i32, i32, usize),
    problems: &mut Problems,
) {
    let Some(glyphs) = crate::lookups::text_line(hud, line, problems) else { return };
    let over = over.and_then(|o| crate::lookups::text_line(hud, o, problems));
    let shown = line_under(glyphs, over.unwrap_or(&[]), width);
    fonts::layer_line(text, Plane::Hud, layer, hud, &shown, pal, (col * 8, row * 8));
}

/// The first `width` glyphs of a line whose first glyphs the line `over`
/// was rendered over.
fn line_under(glyphs: &[u16], over: &[u16], width: usize) -> Vec<u16> {
    let mut shown = glyphs[..glyphs.len().min(width)].to_vec();
    for (cell, &g) in shown.iter_mut().zip(over) {
        *cell = g;
    }
    shown
}

/// An 8x16 glyph (tiles 2k and 2k + 1 of `tiles`) as a sprite.
fn glyph(tiles: &Tiles, k: usize, palette: Palette, x: i32, y: i32, priority: u8, vscale: Option<i32>) -> SpritePart<'_> {
    SpritePart {
        x,
        y,
        width: 8,
        height: 16,
        tiles,
        first_tile: 2 * k,
        hflip: false,
        vflip: false,
        palette,
        priority,
        alpha: None,
        mosaic: None,
        vscale,
        affine: None,
        fade: None,
        clip: None,
        anchor: crate::compose::Anchor::CENTER,
    }
}

fn block(tiles: &Tiles, w: u8, h: u8, palette: Palette, x: i32, y: i32) -> SpritePart<'_> {
    SpritePart { width: w, height: h, first_tile: 0, ..glyph(tiles, 0, palette, x, y, 2, None) }
}

/// The mugshot (by the navi's emotion and form) and the count box beside
/// it; a link navi's own face (plain, or in Full Synchro) and the box
/// beside it (`sub_801CC34`). From `x` on `seat`'s console; where the seat
/// mirrors, at the mirrored place, the face and the box flipped (the face
/// looks toward the middle) and the count upright in its mirrored place.
#[allow(clippy::too_many_arguments)]
fn mugshot_parts<'a>(
    b: &Battle,
    hud: &'a Hud,
    graphics: &crate::graphics::Graphics<'a>,
    state: &HudState,
    r: ObjectRef,
    (x, seat, screen_layer): (i32, Seat, Option<&saito_battle::custom::Layer>),
    (shared, text): (&'a SharedGlyphs, &TextSink),
    out: &mut Vec<SpritePart<'a>>,
    problems: &mut Problems,
) -> Vec<TextItem> {
    let mut items = Vec::new();
    let side = b.objects.get(r).alliance as usize;
    // (The navi the window shows, `NaviFace`: the side's window navi, else
    // its navi, whose stats are live; the one before on the ticks of the
    // blink as it changes.)
    let navi = match state.navi_face.flash.then_some(state.navi_face.before).flatten() {
        Some(before) => before,
        None => b.window_navis[side].unwrap_or(b.stats[side].navi),
    };
    let stats = window_stats(b, side, navi);
    let live = std::ptr::eq(stats, &b.stats[side]);
    let flip = seat.mirrored();
    // (The face's place and the box's.)
    let at = (seat.x(x, 32), seat.x(x + 32, 16));
    // A link navi's own face, its definition's (MegaMan's, the navi that
    // changes form, is his form's): in its second palette in Full Synchro,
    // or its EXE5DS Danger face/box (or pulsing red fallback tint) in Danger.
    let navi = b.content.navi(stats.navi);
    if !navi.changes_form() {
        let Some((tiles, palettes, number)) = crate::lookups::navi_face(graphics, &b.content, stats.navi, problems) else { return items };
        if live && b.looks[side & 1].danger {
            if let Some(d) = hud.navi_danger_mugshot(number) {
                let pal = window_faded(b, screen_layer, side as u8, d.palette);
                out.push(SpritePart { hflip: flip, ..block(&d.tiles, 32, 16, pal, at.0, EMOTION_WINDOW_Y) });
                let box_tiles = if d.box_tiles.is_empty() { &hud.navi_box } else { &d.box_tiles };
                out.push(box_part(None, box_tiles, &pal, (at.1, flip), text, &mut items));
                note_true_face(b, graphics, side, navi.version.as_deref(), seat.x(x, 48), problems);
                return items;
            }
            let base_pal = palettes.first().copied().unwrap_or_default();
            let danger_pal = danger_fallback_palette(base_pal, b.consoles[side & 1].frames);
            let pal = window_faded(b, screen_layer, side as u8, danger_pal);
            let tiles = face_with_ring(hud, number, tiles, &pal, (at.0, flip), text, &mut items);
            out.push(SpritePart { hflip: flip, ..block(tiles, 32, 16, pal, at.0, EMOTION_WINDOW_Y) });
            out.push(box_part(hud.shapes.navi_box.as_ref(), &hud.navi_box, &pal, (at.1, flip), text, &mut items));
            note_true_face(b, graphics, side, navi.version.as_deref(), seat.x(x, 48), problems);
            return items;
        }
        let full_synchro = live && emotion_role(b, side as u8) == Some(EmotionRole::FullSynchro);
        let pal = window_faded(b, screen_layer, side as u8, palettes.get(full_synchro as usize).or(palettes.first()).copied().unwrap_or_default());
        let tiles = face_with_ring(hud, number, tiles, &pal, (at.0, flip), text, &mut items);
        out.push(SpritePart { hflip: flip, ..block(tiles, 32, 16, pal, at.0, EMOTION_WINDOW_Y) });
        out.push(box_part(hud.shapes.navi_box.as_ref(), &hud.navi_box, &pal, (at.1, flip), text, &mut items));
        note_true_face(b, graphics, side, navi.version.as_deref(), seat.x(x, 48), problems);
        return items;
    }
    let mut face = if live {
        state.mood.map(|m| m.shown()).unwrap_or_else(|| Face::of(b, r))
    } else {
        Face::for_window(b, side as u8, stats, false, stats.form)
    };
    // A form chosen on the custom screen shows in the window until the
    // screens close (`sub_802A040`, `sub_802A088`).
    if let Some(form) = crate::custom::face(b, side) {
        face = Face::for_window(b, side as u8, stats, live, form);
    }
    // Always reflect live `looks.danger` immediately even if `state.mood` has
    // not ticked since `looks.danger` flipped.
    if live && b.looks[side & 1].danger {
        face.danger = true;
    }
    let face_variant = if live && saito_battle::kinds::player::face_variant_any_form(b, side as u8) {
        1
    } else {
        face.base_variant
    };
    let (picture, used_danger_art, face_gfx) = if face.danger {
        match crate::lookups::form_danger_face(graphics, &b.content, face.form, face_variant, problems) {
            (pic, Some(gfx)) => (pic, true, Some(gfx)),
            _ => {
                let (pic, gfx) = crate::lookups::form_face(graphics, &b.content, face.form, face.emotion, face_variant, problems);
                (pic, false, gfx)
            }
        }
    } else {
        let (pic, gfx) = crate::lookups::form_face(graphics, &b.content, face.form, face.emotion, face_variant, problems);
        (pic, false, gfx)
    };
    let Some((gfx, palettes)) = face_gfx else { return items };
    // (The white of a change to Full Synchro: `byte_801CD80`.)
    let base_pal = if !face.danger && state.mood.is_some_and(|m| m.white) {
        [0x7FFF; 16]
    } else {
        palettes.first().copied().unwrap_or_default()
    };
    let pal = if face.danger && !used_danger_art {
        danger_fallback_palette(base_pal, b.consoles[side & 1].frames)
    } else {
        base_pal
    };
    let pal = window_faded(b, screen_layer, side as u8, pal);
    let face_hud = hud;
    let gfx = match picture {
        Some(m) => face_with_ring(face_hud, m, gfx, &pal, (at.0, flip), text, &mut items),
        None => gfx,
    };
    out.push(SpritePart { hflip: flip, ..block(gfx, 32, 16, pal, at.0, EMOTION_WINDOW_Y) });
    // The box beside it: the face's own (EXE5's), a count, or the box
    // without one. A game whose faces bring their boxes has no box
    // without a count: a face that brings none (EXE5's souls') shows its
    // side's count (`window_count`). (Each box's drawing where the game's graphics have
    // one, for the sharp HUD.)
    let own_drawing = picture.and_then(|m| face_hud.shapes.mugshot_boxes.get(m as usize)).and_then(Option::as_ref);
    let (tiles, count) = match picture.and_then(|m| face_hud.mugshot_box(m)) {
        Some(own) => (Some(own), None),
        None if face_hud.count_box.is_empty() => {
            let n = window_count(b, side as u8).map(|n| n as usize);
            (n.and_then(|n| face_hud.counts.get(n)), n.filter(|&n| n < face_hud.counts.len()).map(|n| (face_hud, n)))
        }
        None if b.looks[side & 1].window_count => {
            let n = face.count as usize;
            (hud.counts.get(n).or(Some(&hud.count_box)), (n < hud.counts.len()).then_some((hud, n)))
        }
        None => (Some(&hud.count_box), None),
    };
    // With the sharp HUD a count in the numbers' font on the empty box
    // (the counts' own box, their digits taken off: `count_blank`; the HUD's
    // box without a count is another picture).
    let number = count.and_then(|(h, n)| count_number(&h.letters.counts, n, &pal, (at.1, EMOTION_WINDOW_Y), flip, text));
    let blank_count = is_blank_count_box(count, tiles);
    let (tiles, drawing) = match (&number, tiles) {
        (Some(_), Some(_)) => (Some(&shared.count_blank), count.and_then(|(h, _)| h.shapes.count_blank.as_ref())),
        (None, Some(t)) if blank_count => (Some(t), count.and_then(|(h, _)| h.shapes.count_blank.as_ref())),
        (_, Some(t)) if std::ptr::eq(t, &hud.count_box) => (Some(t), hud.shapes.count_box.as_ref()),
        (_, Some(t)) if own_drawing.is_some() && picture.and_then(|m| face_hud.mugshot_box(m)).is_some_and(|own| std::ptr::eq(own, t)) => (Some(t), own_drawing),
        // (A face's own box with no drawing of its own: its frame drawn apart where the game's graphics have it.)
        (_, Some(t)) if let Some(m) = picture.filter(|m| face_hud.mugshot_box(*m).is_some_and(|own| std::ptr::eq(own, t))) => {
            (Some(box_with_ring(face_hud, m, t, &pal, (at.1, flip), text, &mut items)), None)
        }
        (_, tiles) => (tiles, None),
    };
    push_count_or_box(tiles, drawing, count, (number.is_some(), blank_count), &pal, (at.1, flip), shared, text, out, &mut items);
    note_true_face(b, graphics, side, b.content.form(face.form).version.as_deref(), seat.x(x, 48), problems);
    items.extend(number);
    items
}

fn is_blank_count_box(count: Option<(&Hud, usize)>, tiles: Option<&Tiles>) -> bool {
    count.is_some_and(|(h, _)| !h.letters.counts.blank.is_empty() && tiles.is_some_and(|t| t.pixels == h.letters.counts.blank.pixels))
}

#[allow(clippy::too_many_arguments)]
fn push_count_or_box<'a>(
    tiles: Option<&'a Tiles>,
    drawing: Option<&saito_assets::shapes::Drawing>,
    count: Option<(&'a Hud, usize)>,
    (has_number, blank_count): (bool, bool),
    pal: &Palette,
    (x, flip): (i32, bool),
    shared: &'a SharedGlyphs,
    text: &TextSink,
    out: &mut Vec<SpritePart<'a>>,
    items: &mut Vec<TextItem>,
) {
    let Some(tiles) = tiles else { return };
    // (A count's picture with its digits in it, where the box is
    // flipped: the digits put back upright, `upright_count`.)
    let digits = count.filter(|_| !has_number && !blank_count && flip).map(|(h, n)| h.letters.counts.counts.get(n).and_then(Option::as_ref));
    match digits {
        Some(digits) => {
            let (tiles, flip) = match digits.and_then(|d| shared.made.make(upright_count(tiles, d))) {
                Some(made) => (made, false),
                // (A count whose digits' places the graphics don't
                // have: the box as drawn, so they read.)
                None => (tiles, false),
            };
            out.push(box_part(None, tiles, pal, (x, flip), text, items));
        }
        None => out.push(box_part(drawing, tiles, pal, (x, flip), text, items)),
    }
}

/// A count's 16x16 box (2x2 tiles) flipped, with its digits (their boxes in
/// it, `digits`) upright in the mirrored place of the box they take
/// together, in their order: the emotion window's count on the right of a
/// screen of both, where the original draws the digits into the box's
/// picture.
fn upright_count(tiles: &Tiles, digits: &saito_assets::letters::CountDigits) -> Tiles {
    const SIZE: usize = 16;
    let at = |x: usize, y: usize| ((y / 8) * 2 + x / 8) * Tiles::TILE + (y % 8) * 8 + x % 8;
    let pixel = |x: usize, y: usize| tiles.pixels.get(at(x, y)).copied().unwrap_or(0);
    let mut out = Tiles { pixels: vec![0; 4 * Tiles::TILE] };
    for y in 0..SIZE {
        for x in 0..SIZE {
            out.pixels[at(x, y)] = pixel(SIZE - 1 - x, y);
        }
    }
    if let Some([x0, y0, x1, y1]) = digits_box(digits) {
        let (x0, y0, x1, y1) = (x0 as usize, y0 as usize, x1 as usize, y1 as usize);
        for y in y0..y1 {
            for x in x0..x1 {
                out.pixels[at(SIZE - x1 + (x - x0), y)] = pixel(x, y);
            }
        }
    }
    out
}

/// The box a count's digits take together in their 16x16 box (left, top,
/// right, bottom; none: no digits, or one past the box).
fn digits_box(digits: &saito_assets::letters::CountDigits) -> Option<[i32; 4]> {
    let mut boxes = digits.glyphs.iter().map(|&[x, y, w, h]| [x as i32, y as i32, x as i32 + w as i32, y as i32 + h as i32]);
    let first = boxes.next()?;
    let [x0, y0, x1, y1] = boxes.fold(first, |a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
    (x1 <= 16 && y1 <= 16).then_some([x0, y0, x1, y1])
}

/// Four blank tiles: the part a box drawn as shapes stands in, so the
/// sprite limit counts the box's.
static BLANK_BOX: std::sync::LazyLock<Tiles> = std::sync::LazyLock::new(|| Tiles { pixels: vec![0; 4 * Tiles::TILE] });

/// The emotion window's box beside the face (16x16 at `x` on its row,
/// flipped as `flip` says): its drawing as shapes where it has one and the
/// frame draws them (a blank part in its place), else its tiles.
fn box_part<'a>(drawing: Option<&saito_assets::shapes::Drawing>, tiles: &'a Tiles, pal: &Palette, (x, flip): (i32, bool), text: &TextSink, items: &mut Vec<TextItem>) -> SpritePart<'a> {
    match drawing.filter(|_| text.draws_shapes()) {
        Some(d) => {
            items.push(crate::shapes::item(crate::shapes::drawn(d, |_, c| pal[c as usize & 15], (flip, false), None), (x, EMOTION_WINDOW_Y), (16, 16)));
            block(&BLANK_BOX, 16, 16, *pal, x, EMOTION_WINDOW_Y)
        }
        None => SpritePart { hflip: flip, ..block(tiles, 16, 16, *pal, x, EMOTION_WINDOW_Y) },
    }
}

/// Face `number` of `face_hud`'s for the emotion window (at `x`, flipped as
/// `flip` says): where its game's graphics have the window's frame apart from its faces
/// and draws it as shapes, the face without its ring and the ring drawn in
/// its color (an item in `items`); else the face as it is.
fn face_with_ring<'a>(face_hud: &'a Hud, number: u8, tiles: &'a Tiles, pal: &Palette, (x, flip): (i32, bool), text: &TextSink, items: &mut Vec<TextItem>) -> &'a Tiles {
    let ring = face_hud.shapes.mugshot_frame.as_ref().filter(|_| text.draws_shapes());
    let apart = face_hud.mugshot_frame.as_ref().and_then(|f| f.face(number));
    match (ring, apart) {
        (Some(d), Some((color, face))) => {
            items.push(crate::shapes::item(crate::shapes::drawn(d, |_, _| pal[color as usize & 15], (flip, false), None), (x, EMOTION_WINDOW_Y), (32, 16)));
            face
        }
        _ => tiles,
    }
}

/// Box `number` of `face_hud`'s, a face's own, for beside the face (at `x`,
/// flipped as `flip` says): where its game's graphics have the boxes' frame apart from
/// them and draws it as shapes, the box without its frame and the frame
/// drawn in its color (an item in `items`); else the box as it is.
fn box_with_ring<'a>(face_hud: &'a Hud, number: u8, tiles: &'a Tiles, pal: &Palette, (x, flip): (i32, bool), text: &TextSink, items: &mut Vec<TextItem>) -> &'a Tiles {
    let ring = face_hud.shapes.mugshot_box_frame.as_ref().filter(|_| text.draws_shapes());
    let apart = face_hud.mugshot_box_frame.as_ref().and_then(|f| f.of(number));
    match (ring, apart) {
        (Some(d), Some((color, b))) => {
            items.push(crate::shapes::item(crate::shapes::drawn(d, |_, _| pal[color as usize & 15], (flip, false), None), (x, EMOTION_WINDOW_Y), (16, 16)));
            b
        }
        _ => tiles,
    }
}

/// The emotion window's count `n` in the numbers' font, if the text layer
/// draws numbers and the game's graphics have its digits' places (`CountLetters`: each
/// a single digit's box, the union of theirs; a count of two digits, its
/// own two): in their colors in `palette`, on the box at (x, y); in a
/// flipped box (`flip`), each digit's box at its mirrored place, upright.
fn count_number(counts: &saito_assets::letters::CountLetters, n: usize, palette: &Palette, (x, y): (i32, i32), flip: bool, text: &TextSink) -> Option<TextItem> {
    let chars = n.to_string();
    if !text.draws_numbers() || !crate::numbers::digits_font().covers(&chars) {
        return None;
    }
    let d = counts.counts.get(n)?.as_ref()?;
    if d.glyphs.len() != chars.chars().count() {
        return None;
    }
    let color = |c: u8| palette[c as usize & 15];
    // (In a flipped box the digits' box at its mirrored place, the digits in
    // it as they stand: read left to right whichever way the box faces.)
    let dx = match digits_box(d) {
        Some([x0, _, x1, _]) if flip => 16 - x1 - x0,
        _ => 0,
    };
    let glyphs = chars.chars().zip(&d.glyphs).map(|(c, &[gx, gy, gw, gh])| (c, [(gx as i32 + dx) as f32, gy as f32, gw as f32, gh as f32])).collect();
    let fitted = crate::numbers::Fitted { glyphs, set: crate::numbers::DIGITS.into(), fill: d.fill.iter().map(|&c| color(c)).collect(), rim: d.rim.map(color), shadow: d.shadow.map(color), face: crate::numbers::Face::Digits, ids: Vec::new() };
    Some(TextItem::fitted(fitted, Rect::new(x, y, 16, 16)))
}

/// Pulsing crimson/rose Danger fallback tint for Team Navis (or forms without
/// dedicated Danger art) when no EXE5DS ROM is provided.
fn danger_fallback_palette(palette: Palette, frames: u32) -> Palette {
    // Gentle 32-frame triangle pulse (`0..=3`) so Danger stands out unmistakably.
    let phase = (frames / 4) & 7;
    let pulse = (if phase < 4 { phase } else { 7 - phase }) as u16;
    let mut out = [0u16; 16];
    for (i, &c) in palette.iter().enumerate() {
        if i == 0 || c == 0 {
            out[i] = c & 0x7FFF;
            continue;
        }
        let r = c & 31;
        let g = (c >> 5) & 31;
        let b = (c >> 10) & 31;
        let lum = (r * 3 + g * 5 + b * 2) / 10;
        let nr = (lum + 10 + pulse).min(31);
        let ng = ((lum * 2) / 5).min(22);
        let nb = ((lum * 3) / 5 + 3 + (pulse / 2)).min(27);
        out[i] = nr | (ng << 5) | (nb << 10);
    }
    out
}

/// The emotion window's palette (sprite palette 12: `byte_30016D0`) as
/// the custom screen's second fade record leaves it: a dark chip's hover
/// darkens sprite palettes 10-13 (`custom::window_fade`), the window's face
/// among them.
fn window_faded(b: &Battle, screen_layer: Option<&saito_battle::custom::Layer>, side: u8, palette: Palette) -> Palette {
    match crate::custom::window_fade(b, screen_layer, side) {
        Some(f) => palette.map(|c| crate::compose::apply_fade(c, f)),
        None => palette,
    }
}

/// The count a side's emotion window shows beside a face that brings no
/// box, in a game whose faces bring their own (EXE5's souls': the turns
/// left, AIData +0x0F): the turns left in the form the side's button that
/// offers a form gave (`Battle::form_turns`), if it has such a button.
fn window_count(b: &Battle, side: u8) -> Option<u8> {
    b.form_turns(side)
}

/// A console shows every form's and navi's true face, where the original
/// has none for another version's (a form or link navi that says its
/// `version`: `owner`, its faces being that version's ROM's own) and shows
/// its own counterpart's (deliberately: docs/frontend.md §5): the face and
/// the box beside it, in the face's palette, are a known difference.
fn note_true_face(b: &Battle, graphics: &crate::graphics::Graphics, side: usize, owner: Option<&str>, x: i32, problems: &mut Problems) {
    let console = crate::custom::console_version(b, graphics, b.setup.local_side);
    if owner.is_some_and(|v| v != console) && side == b.setup.local_side as usize & 1 {
        problems.known(x, 18, 48, 16, "the other game's face on this console (the true face)");
    }
}

/// Whether an object's HUD pieces show (`sub_800362C`): its position
/// projects onto the screen or its margin.
fn on_screen(p: crate::objects::Projected) -> bool {
    (-0x20..0x110).contains(&p.x) && (-0x20..0xE0).contains(&p.y)
}

/// The chip icons stacked over a navi (`sub_801C082`): its next chip's
/// icon, once for every chip it holds, wherever the navi's position is on
/// the screen (seen or not), but not while its navi chip's navi stands in
/// for it. As `seat`'s console draws them, where it puts them (`view` the
/// view drawn).
#[allow(clippy::too_many_arguments)]
fn icon_parts<'a>(
    b: &Battle,
    graphics: &crate::graphics::Graphics<'a>,
    r: ObjectRef,
    view: &View,
    seat: Seat,
    filled: bool,
    list: &mut SpriteList<'a>,
    problems: &mut Problems,
) {
    let o = b.objects.get(r);
    if b.game_rules().effects.chip_icons == ChipIcons::NaviOffset {
        return own_icon_parts(b, graphics, r, view, seat, filled, list, problems);
    }
    let vanished = o.actor.is_some_and(|a| b.actors.get(a).status & status::VANISHED != 0);
    if o.chips_held == 0 || vanished || !b.chip_hud_for(o.alliance).icons {
        return;
    }
    let hand = &b.hands[o.alliance as usize];
    let Some(chip) = hand.ids.get(hand.cursor as usize).copied().flatten() else { return };
    // A chip's icon is its game's image under the chip's key, in
    // that HUD's icon palette; the other player's in a link battle outside
    // battle mode 1, the hidden chip's (EXE5's 0x08018B48: its entries of
    // the remote navi).
    let link = b.setup.settings.effects & saito_battle::setup::effects::LINK != 0;
    let hidden = link && o.alliance != seat.side && b.round.mode_copy != 1;
    let (tiles, icon_palette) = if hidden {
        let hud = &graphics.bundle().hud;
        (&hud.hidden_icon, &hud.icon_palette)
    } else {
        let Some(icon) = crate::lookups::chip_icon(graphics, &b.content, chip, problems) else { return };
        icon
    };
    let p = project_hud((o.pos.x, o.pos.y, o.pos.z), view);
    if !on_screen(p) || (filled && crate::objects::combatant_parked_offscreen(b, r)) {
        return;
    }
    let fine = project_hud_fine((o.pos.x, o.pos.y, o.pos.z), view);
    let fine = (fine.x, fine.y);
    // (The console's own direction: `object_getAllianceDirection` of the
    // local side, whichever navi the icons are over.)
    let a = if seat.side & 1 == 0 { 1 } else { -1 };
    let f = saito_battle::kinds::common::facing(o.alliance, o.flip);
    // Attach point 3 of the navi's sprite (player NameIDs 0x1A0..=0x1C3).
    let (ax, ay) = if b.content.identity(o.identity).class.is_player() {
        let Some(p) = b.content.try_attach_point(o.identity, 3) else {
            problems.note(format!("identity {} has no attach point 3: its chip icons aren't drawn", b.content.identity(o.identity).key));
            return;
        };
        (p.x as i32, p.y as i32)
    } else {
        (8, 48)
    };
    // (The first icon's place from the navi's on its console.)
    let (dx, y0) = (a * (ax * f - 1) - 8, p.y - ay - 8);
    // The first icon is the front one; each next is a bucket back.
    let count = o.chips_held.min(6) as i32;
    // (The stack's reach: from its leftmost icon, 16 and its steps wide.)
    let back = 2 * (count - 1);
    let reach = seat.about(p.x, if a * f > 0 { dx - back } else { dx }, 16 + back);
    // (The other version's chip's icon is its own ROM's: the stack's reach
    // is a known difference.)
    if !hidden && crate::lookups::other_versions_icon(graphics, b, chip) {
        problems.known(reach, y0 - back, 16 + back, 16 + back, crate::lookups::OTHER_VERSIONS_ART);
    }
    // (The stack's reach, where the caller asks for the chip's icon.)
    if !hidden && !problems.marking.is_empty() {
        let what = crate::lookups::chip_icon_mark(&b.content, chip);
        if problems.wants(&what) {
            problems.mark([reach, y0 - back, reach + 16 + back, y0 + 16], what);
        }
    }
    for k in 0..count {
        let icon = block(tiles, 16, 16, *icon_palette, seat.about(p.x, dx - 2 * k * a * f, 16), y0 - 2 * k);
        list.insert_placed(FIELD_LAYER, ICON_BUCKET + (count - k) as usize, vec![icon], None, fine);
    }
}

/// The chip icons over the local navi where each chip shows its own
/// (`ChipIcons::NaviOffset`: EXE4's 0x08014860 places them and loads each
/// icon, 0x08015000 draws them): while the icons show, at the navi's
/// identity's `chip_icons_at` from its place on the screen (none while
/// its place is off it), each chip in the hand from the next one on by
/// its own icon, the next one in front and each after it two pixels up
/// and two left, a bucket further back. A next chip that shows no icon
/// there (its trait `no_icon_when_next`: EXE4's souls' chips, 0x0801502E)
/// leaves the icons to the chips after it. As `seat`'s console draws
/// them, where it puts them (`view` the view drawn).
#[allow(clippy::too_many_arguments)]
fn own_icon_parts<'a>(
    b: &Battle,
    graphics: &crate::graphics::Graphics<'a>,
    r: ObjectRef,
    view: &View,
    seat: Seat,
    filled: bool,
    list: &mut SpriteList<'a>,
    problems: &mut Problems,
) {
    let o = b.objects.get(r);
    let side = o.alliance;
    if side != seat.side || !b.chip_hud_for(side).icons {
        return;
    }
    let p = project_hud((o.pos.x, o.pos.y, o.pos.z), view);
    if !on_screen(p) || (filled && crate::objects::combatant_parked_offscreen(b, r)) {
        return;
    }
    let fine = project_hud_fine((o.pos.x, o.pos.y, o.pos.z), view);
    let fine = (fine.x, fine.y);
    let identity = b.content.identity(o.identity);
    let Some((dx, dy)) = identity.chip_icons_at else {
        problems.note(format!("identity {} has no `chip_icons_at`: its chip icons aren't drawn", identity.key));
        return;
    };
    let hand = &b.hands[side as usize];
    let mut chips: Vec<ChipHandle> = hand.ids.iter().skip(hand.cursor as usize).map_while(|c| *c).collect();
    if chips.first().is_some_and(|&c| b.content.chip(c).traits.has(saito_battle::content::ChipTraits::NO_ICON_WHEN_NEXT)) {
        chips.remove(0);
    }
    if pa_countdown(b, side).is_none()
        && let Some(chip) = pa_chip(b, side)
    {
        chips.insert(0, chip);
    }
    let count = chips.len();
    let y0 = p.y + dy as i32;
    for (k, &chip) in chips.iter().enumerate() {
        let Some((tiles, palette)) = crate::lookups::chip_icon(graphics, &b.content, chip, problems) else { continue };
        let (x, y) = (seat.about(p.x, dx as i32 - 2 * k as i32, 16), y0 - 2 * k as i32);
        if crate::lookups::other_versions_icon(graphics, b, chip) {
            problems.known(x, y, 16, 16, crate::lookups::OTHER_VERSIONS_ART);
        }
        if !problems.marking.is_empty() {
            let what = crate::lookups::chip_icon_mark(&b.content, chip);
            if problems.wants(&what) {
                problems.mark([x, y, x + 16, y + 16], what);
            }
        }
        let icon = SpritePart { priority: OWN_ICON_PRIORITY, ..block(tiles, 16, 16, *palette, x, y) };
        list.insert_placed(FIELD_LAYER, count - k, vec![icon], None, fine);
    }
}

/// The priority of `own_icon_parts`' sprites (EXE4's 0x08015000: 1).
const OWN_ICON_PRIORITY: u8 = 1;

fn hud_version<'a>(hud: &'a Hud, version: &str) -> Option<&'a saito_assets::HudVersion> {
    hud.versioned.version(version)
}

fn hud_banner_palette(hud: &Hud, version: &str) -> Palette {
    hud_version(hud, version).and_then(|v| v.banner_palette).unwrap_or(hud.banner_palette)
}

fn hud_hp_palette<'a>(hud: &'a Hud, version: &str, idx: usize) -> &'a Palette {
    hud_version(hud, version).and_then(|v| v.hp_palettes.get(idx)).unwrap_or(&hud.hp_palettes[idx])
}

fn hud_gauge_palette<'a>(hud: &'a Hud, version: &str) -> &'a Palette {
    hud_version(hud, version).and_then(|v| v.gauge_palette.as_ref()).unwrap_or(&hud.gauge_palette)
}

/// Build (and cache by width) a sharp-HUD pointed `<===>` banner bar SVG matching
/// EXE3 Black (`A3XJ`) end caps (`LEFT_CAP` / `RIGHT_CAP`, glyphs 28 & 29).
fn pointed_banner_bar(width: u16) -> Option<saito_assets::shapes::Drawing> {
    use std::collections::BTreeMap;
    use std::sync::{Mutex, OnceLock};
    if width < 16 {
        return None;
    }
    static CACHE: OnceLock<Mutex<BTreeMap<u16, saito_assets::shapes::Drawing>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(d) = guard.get(&width)
    {
        return Some(d.clone());
    }
    let w = width as f32;
    let svg = format!(
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{sw}" height="128" viewBox="0 0 {width} 16">"##,
            r##"<path d="M6 3 L{r_in} 3 L{r_tip} 7 L{r_tip} 9 L{r_in} 13 L6 13 L2 9 L2 7 Z" fill="#60f880" data-color="3"/>"##,
            r##"<path d="M2 8 L{r_tip} 8 L{r_tip} 9 L{r_in} 13 L6 13 L2 9 Z" fill="#087820" data-color="5"/>"##,
            r##"<path d="M6.414 4 L{r_body} 4 L{r_inner} 7.414 L{r_inner} 8.586 L{r_body} 12 L6.414 12 L3 8.586 L3 7.414 Z" fill="#28b828" data-color="4"/>"##,
            r##"</svg>"##,
        ),
        sw = width as u32 * 8,
        width = width,
        r_in = w - 7.0,
        r_tip = w - 3.0,
        r_body = w - 7.414,
        r_inner = w - 4.0,
    );
    let drawn = saito_assets::shapes::from_svg(&svg).ok()?;
    if let Ok(mut guard) = cache.lock() {
        guard.insert(width, drawn.clone());
    }
    Some(drawn)
}

/// The banner's five 32x16 sprites (as 8x16 glyphs) with its vertical
/// squash: grow over 5 frames, hold, shrink (`sub_801CE28`).
/// `layout` is banner `id`'s (its number in `hud`'s game's graphics).
/// `blank`: blank parts in the glyphs' places, as many (the sharp text's
/// lettering draws the words: `lettered_banner`).
fn banner_parts<'a>(b: &Battle, block: &Banner, hud: &'a Hud, version: &str, layout: &'a saito_assets::BannerLayout, id: BannerId, number: u8, blank: bool, out: &mut Vec<SpritePart<'a>>) {
    let vscale = Some(banner_scale(block));
    let pal = hud_banner_palette(hud, version);
    let tiles = |own: &'a Tiles| if blank { &*BLANK_GLYPH } else { own };
    let k_of = |k: usize| if blank { 0 } else { k };
    let cells = layout.glyphs.len() / 2;
    let caps = hud_version(hud, version)
        .and_then(|v| v.banner_caps.as_ref())
        .filter(|c| !blank && layout.bar.is_some() && cells >= 2 && c.len() >= 4);
    for k in 0..cells {
        let (t, idx) = match caps {
            Some(c) if k == 0 => (c, 0),
            Some(c) if k + 1 == cells => (c, 1),
            _ => (tiles(&layout.glyphs), k_of(k)),
        };
        out.push(glyph(t, idx, pal, layout.x as i32 + 8 * k as i32, layout.y as i32, 0, vscale));
    }
    if let Some((nx, ny)) = layout.number_at {
        let n = banner_number(b, id, number);
        let (tens, ones) = (n / 10 % 10, n % 10);
        let (tens, nx) = if tens == 0 { (10, nx as i32 - 4) } else { (tens, nx as i32) };
        // The number is drawn in front of the text.
        out.insert(0, glyph(tiles(&hud.banner_digits), k_of(ones), pal, nx + 8, ny as i32, 0, vscale));
        out.insert(0, glyph(tiles(&hud.banner_digits), k_of(tens), pal, nx, ny as i32, 0, vscale));
    }
}

/// The Final Turn countdown in a game whose timer is drawn with the
/// banners' digits (EXE3's `0x080102E0`: `BANNER_DIGITS` in `banner_palette`
/// at y = 8, single digit at x = 0x74, two digits at x = 0x70 / 0x78).
fn draw_timer_digits<'a>(hud: &'a Hud, version: &str, seconds: usize, list: &mut SpriteList<'a>, text: &mut TextSink, problems: &mut Problems) {
    if seconds == 0 || hud.banner_digits.is_empty() {
        return;
    }
    let pal = hud_banner_palette(hud, version);
    let digits = seconds.min(99).to_string();
    let count = digits.len();
    let first_x = if count == 1 { 0x74 } else { 0x70 };
    let y = 8;
    let items = text
        .draws_numbers()
        .then(|| crate::lookups::letters(hud.letters.banner_digits.as_ref(), || "the banners' digits".into(), problems))
        .flatten()
        .and_then(|d| {
            let set = crate::numbers::NumberSet::of(d, &pal).in_font(crate::numbers::Face::banner_digits(hud.layout.banner_style));
            let faces = crate::numbers::picture_span(&set, first_x, count);
            crate::numbers::laid(text, &[(digits.clone(), &set)], y, crate::numbers::Anchor::Left(faces.0)).map(|l| l.0)
        })
        .unwrap_or_default();
    let blank = !items.is_empty();
    let group: Vec<SpritePart<'a>> = digits
        .bytes()
        .enumerate()
        .map(|(i, d)| {
            let tiles = if blank { &*BLANK_GLYPH } else { &hud.banner_digits };
            let k = if blank { 0 } else { (d - b'0') as usize };
            glyph(tiles, k, pal, first_x + 8 * i as i32, y, 0, None)
        })
        .collect();
    insert_named(list, text, 0, group, items);
}

/// The HP box's blank cell: glyph 10 of its digits' (`digits4`'s blank).
const HP_BLANK: usize = Hud::HP_BLANK;

/// The HP box's number with the sharp HUD, if the lettering font draws
/// it: right-aligned in the box's four cells from (x, y), ending where the
/// original's last digit does (`numbers::laid`), in the numbers' font in
/// the look of the box's digits (glyphs 0 to 9 of the HUD layer's tiles, on
/// the colors of the blank cell, glyph 10).
fn hp_box_number(hud: &Hud, palette: &Palette, shown: u16, (x, y): (i32, i32), text: &TextSink, problems: &mut Problems) -> Option<Vec<TextItem>> {
    if !text.draws_numbers() {
        return None;
    }
    let digits = crate::lookups::letters(hud.letters.hp_digits.as_ref(), || "the HP box's digits".into(), problems)?;
    let set = crate::numbers::NumberSet::of(digits, palette);
    let words = shown.min(9999).to_string();
    let end = crate::numbers::picture_span(&set, x + crate::numbers::CELL * 3, 1).1;
    crate::numbers::laid(text, &[(words, &set)], y, crate::numbers::Anchor::Right(end)).map(|l| l.0)
}

/// The custom gauge's frame's word with the sharp HUD, if the strings and
/// a font have it: the cells of the frame's top row that draw it (the game's
/// `GaugeWord`), their tiles with the letters taken off (their plate's
/// color), and the word laid out as text where the cells' letters are, in
/// their look (the user: "the text above the custom gauge CUSTOM looks
/// really bad too"): in the numbers' font, as the window's labels are (the
/// lettering font where it lacks a character), its capitals as high as the
/// picture's letters' ink, at the font's own spacing, narrowed as a whole
/// where wider than their columns, standing as they stand in the cells.
fn gauge_word(b: &Battle, hud: &Hud, pal: &Palette, text: &TextSink, problems: &mut Problems) -> Option<(Vec<usize>, Tiles, TextItem)> {
    let words = text.strings.lettering(&b.content, "gauge.custom")?;
    let Some(font) = [GAUGE_WORD_FONT, LetteringFont::Display].into_iter().find(|&f| text.takes_lettering_in(words, f)) else {
        text.lettering_in(words, LetteringFont::Display, || "the picture of \"gauge.custom\"".into(), problems);
        return None;
    };
    let found = crate::lookups::letters(hud.letters.words.gauge.as_ref(), || "the picture of \"gauge.custom\"".into(), problems)?;
    let cells: Vec<usize> = found.cells.iter().map(|&c| c as usize).collect();
    let x = (GAUGE_COLUMN + *cells.first()? as i32) * 8;
    let l = &found.letters;
    let lettering = Lettering { font, ..Lettering::wide(l.top, l.cap) };
    // (Its colors in the picture's bands, not a ramp: the user, "remove the
    // gradient on the custom bar in enhanced mode".)
    let look = crate::lettering::Look { role: Role::Lettering(lettering), ..crate::lettering::Look::of(l, pal, Lettering::wide) }.stepped();
    let [from, to] = l.span.map(i32::from);
    let item = look.item(words, Rect::new(x + from, 0, to - from, 8), crate::custom::align_of(found.align));
    Some((cells, found.blank.clone(), item))
}

/// The font of the gauge's word (CUSTOM): the window's labels'.
const GAUGE_WORD_FONT: LetteringFont = LetteringFont::Numbers;

/// A look whose picture's first letter is a button's ring (Ⓛ) where the
/// words have one the text layer draws (`vfont`'s marks): its capitals
/// made as high as the ring, drawn 1.15 times their height about their
/// middle, needs them, on the same middle.
fn ringed(look: crate::lettering::Look, words: &str) -> crate::lettering::Look {
    let Role::Lettering(l) = look.role else { return look };
    let font = crate::vfont::lettering_font();
    if !words.chars().next().is_some_and(|c| font.draws_ring(c)) {
        return look;
    }
    let cap = (l.cap as f32 / crate::vfont::BUTTON_RING).round().max(1.0) as u8;
    let top = l.top + (l.cap - cap.min(l.cap)) / 2;
    crate::lettering::Look { role: Role::Lettering(Lettering { top, cap, ..l }), ..look }
}

/// A lettered picture's words and their look, where the sharp HUD draws
/// them in its place: the strings' words for it (`lettering`'s `key`) where
/// the lettering font draws them, and the look of the picture's letters
/// (the game's `letters`; none is a problem) in `palette`.
pub(crate) fn lettered_word<'b>(
    b: &'b Battle,
    text: &TextSink<'b>,
    key: &str,
    letters: Option<&saito_assets::letters::Letters>,
    palette: &Palette,
    lettering: fn(u8, u8) -> Lettering,
    problems: &mut Problems,
) -> Option<(&'b str, crate::lettering::Look)> {
    let words = text.strings.lettering(&b.content, key)?;
    if !text.lettering_in(words, LetteringFont::Display, || format!("the picture of {key:?}"), problems) {
        return None;
    }
    let letters = crate::lookups::letters(letters, || format!("the picture of {key:?}"), problems)?;
    Some((words, crate::lettering::Look::of(letters, palette, lettering)))
}

/// The number a numbered banner shows (`sub_801CE28`): the turn's on the
/// turn's banner (`BannerRole::TurnStart`, or its game's number 0x0C), else
/// the round's.
fn banner_number(b: &Battle, id: BannerId, number: u8) -> usize {
    let is_turn = b.roles().try_banner(saito_battle::content::BannerRole::TurnStart) == Some(id) || number == 0x0C;
    (if is_turn { b.round.turn } else { b.round.round }) as usize
}

/// A banner as the sharp HUD draws it, if the content's strings have
/// its words (`lettering`'s `banner.NAME`, the number where the words
/// say `{n}`) and the lettering font draws them: the words in the lettering
/// font, centered on the picture's letters (and its number), in the
/// picture's look (its capitals' rows, its face's colors down them, its
/// rim), over its bar drawn as shapes (the game's drawing: none for a
/// picture with no bar), with the banners' squash. `number` is its number
/// in `hud`'s game's graphics.
fn lettered_banner(
    b: &Battle,
    block: &Banner,
    hud: &Hud,
    version: &str,
    layout: &saito_assets::BannerLayout,
    number: u8,
    id: BannerId,
    text: &TextSink,
    problems: &mut Problems,
) -> Option<Vec<TextItem>> {
    let name = crate::graphics::name(&b.content, saito_content_api::AssetKind::Banner, id.0)?;
    let words = text.strings.lettering(&b.content, &format!("banner.{}", saito_content_api::keys::local(name)))?;
    let what = || format!("banner {name:?}");
    // (By its place in the game's graphics' banners: its number there over 4.)
    let found = crate::lookups::letters(hud.letters.words.banners.get(number as usize / 4).and_then(Option::as_ref), what, problems)?;
    let pal = &hud_banner_palette(hud, version);
    let letters = &found.letters;
    let (x, y) = (layout.x as i32, layout.y as i32);
    let vscale = Some(banner_scale(block));
    let (face, shadow) = crate::lettering::face(letters, pal);
    // A run of the words, centered on the picture's letters in its columns
    // `span` (where it has letters there).
    let words_in = |words: &str, span: Option<[i16; 2]>, style: fn(u8, u8) -> Lettering| -> Option<TextItem> {
        let [from, to] = span?.map(i32::from);
        let rect = Rect::new(x + from, y, to - from, 16);
        let item = TextItem::new(words, crate::lettering::role(letters, style), rect, face, shadow);
        Some(TextItem { align: Align::Center, vscale, ink: Some(crate::lettering::ink(letters, pal)), ..item })
    };
    let mut items = Vec::new();
    match (layout.number_at, words.split_once("{n}")) {
        // A numbered banner: its words on either side of the number, which
        // is drawn in the numbers' font in the banner digits' look where the
        // picture's number is (`banner_parts`).
        (Some((nx, ny)), Some((before, after))) => {
            let n = banner_number(b, id, number);
            let (tens, nx) = if n / 10 % 10 == 0 { (None, nx as i32 - 4) } else { (Some(n / 10 % 10), nx as i32) };
            let digits = tens.map_or(format!("{}", n % 10), |t| format!("{t}{}", n % 10));
            let (before, after) = (before.trim_end(), after.trim_start());
            if ![before, after, &digits].iter().all(|w| w.is_empty() || text.lettering_in(w, LetteringFont::Display, what, problems)) {
                return None;
            }
            let banner_style = hud.layout.banner_style;
            let style = if [before, after].iter().all(|w| w.is_empty() || text.takes_lettering_in(w, LetteringFont::Banner(banner_style))) {
                Lettering::banner_fn(banner_style)
            } else {
                Lettering::display
            };
            let set = crate::lookups::letters(hud.letters.banner_digits.as_ref(), || "the banners' digits".into(), problems)?;
            let set = crate::numbers::NumberSet::of(set, pal).in_font(crate::numbers::Face::banner_digits(banner_style));
            // (Where the original's are, the gaps the original's: the number's
            // faces on the picture's digits' (its tens at `nx`, a single
            // digit's ones a half cell on, `banner_parts`), each side's words
            // centered on the picture's letters on that side; the user, "gap
            // should match the original".)
            let [before_span, after_span] = if tens.is_some() { found.two_digits? } else { found.one_digit? };
            let first_cell = if tens.is_some() { nx } else { nx + crate::numbers::CELL };
            let faces = crate::numbers::picture_span(&set, first_cell, digits.chars().count());
            if !before.is_empty() {
                items.push(words_in(before, before_span, style)?);
            }
            let (number, _) = crate::numbers::laid(text, &[(digits.clone(), &set)], ny as i32, crate::numbers::Anchor::Left(faces.0))?;
            items.extend(number.into_iter().map(|item| TextItem { vscale, ..item }));
            if !after.is_empty() {
                items.push(words_in(after, after_span, style)?);
            }
        }
        _ => {
            let words = words.replace("{n}", &banner_number(b, id, number).to_string());
            if !text.lettering_in(&words, LetteringFont::Display, what, problems) {
                return None;
            }
            let banner_style = hud.layout.banner_style;
            let style = if text.takes_lettering_in(&words, LetteringFont::Banner(banner_style)) {
                Lettering::banner_fn(banner_style)
            } else {
                Lettering::display
            };
            items.extend(words_in(&words, Some(letters.span), style));
        }
    }
    // The bar under the words: the game's drawing of it (none: the picture
    // has none), squashed with them.
    items.first()?;
    let box_width = (layout.glyphs.len() / 2).max(1) as i32 * 8;
    if let Some(bar) = &layout.bar {
        let pointed = hud_version(hud, version)
            .filter(|v| v.pointed_banner_bar)
            .and_then(|_| pointed_banner_bar(bar.size[0]));
        let bar = pointed.as_ref().unwrap_or(bar);
        let d = crate::shapes::drawn(bar, |_, c| pal[c as usize & 15], (false, false), None);
        items.insert(0, TextItem { vscale, ..crate::shapes::item(d, (x, y), (bar.size[0] as i32, bar.size[1] as i32)) });
    }
    // Every item cut to the banner's box.
    for item in &mut items {
        item.clip = Rect::new(x, 0, box_width, crate::compose::HEIGHT as i32);
    }
    Some(items)
}

/// A banner's vertical scale this frame (the texture rows step by this
/// over 256 per screen row): sliding in, from 0xC0 at its first tick to
/// 0x40 (whole) at its last, a line, and back so sliding out (EXE6's
/// `sub_801CE28`: 0xE0 less 0x20 a tick, 5 ticks; EXE4's 0x08014994: 0xD0
/// less 0x10, 9 ticks); holding, whole, but for a game's bounce (EXE6's:
/// 0x34 and 0x38 at its hold's first two ticks and last two). `block`: the
/// block it runs on (a telop's may be the other player's).
fn banner_scale(block: &Banner) -> i32 {
    if let Some(frame) = block.ds_frame() {
        // B6XJ OV0 0x02082A08 / 0x02082A14. Scale 16 is 1:1 in DS units.
        const ENTRY: [i32; 9] = [64, 48, 32, 16, 14, 12, 12, 14, 16];
        const EXIT: [i32; 8] = [14, 12, 12, 14, 16, 32, 48, 64];
        let scale = match frame {
            0..=8 => ENTRY[frame as usize],
            60..=67 => EXIT[frame as usize - 60],
            _ => 16,
        };
        return scale * 16;
    }
    let t = block.timer as i32;
    let steps = block.steps;
    let slope = |ticks: Option<u8>| 0x80 / (ticks.unwrap_or(5) as i32 - 1).max(1);
    let scale = match block.step {
        0 => {
            let n = steps.map_or(5, |s| s.slide_in as i32);
            0x40 + slope(steps.map(|s| s.slide_in)) * (n - t)
        }
        4 if steps.is_none_or(|s| s.bounces) => {
            let last = steps.map_or(0x30, |s| s.hold as i32);
            match t {
                _ if t == 1 || t == last - 1 => 0x34,
                _ if t == 2 || t == last - 2 => 0x38,
                _ => 0x40,
            }
        }
        4 => 0x40,
        _ => 0x40 + slope(steps.map(|s| s.slide_out)) * t,
    };
    scale * 4
}

/// How a telop is laid out and drawn: the place its glyphs are centered
/// from (as fifteen glyphs), its palette, the HUD whose font writes the
/// chip's name, and the glyphs of its numbers (the digits from `digit`,
/// '+', the two of "x2").
#[derive(Clone, Copy)]
struct TelopStyle<'a> {
    hud: &'a Hud,
    at: (u8, u8),
    palette: Palette,
    numbers: &'a Tiles,
    digit: usize,
    plus: usize,
    times: usize,
    /// The looks of those glyphs (the game's letters).
    letters: Option<[&'a Digits; 3]>,
}

impl<'a> TelopStyle<'a> {
    /// A telop banner's (EXE6's `sub_801E95C`): at the banner's place, in
    /// the HP box's palette, with the HUD layer's damage digits and signs.
    fn banner(hud: &'a Hud, layout: &saito_assets::BannerLayout) -> TelopStyle<'a> {
        TelopStyle {
            hud,
            at: (layout.x, layout.y),
            palette: hud.hp_palettes[0],
            numbers: &hud.tiles,
            digit: DAMAGE_DIGIT,
            plus: PLUS_GLYPH,
            times: TIMES_GLYPH,
            letters: hud_number_letters(hud),
        }
    }

    /// The game's own (`HudLayout::telop`: EXE4's 0x0801650C), on its
    /// user's console or on the other player's (`remote`).
    fn own(hud: &'a Hud, look: &'a TelopLook, remote: bool) -> TelopStyle<'a> {
        TelopStyle {
            hud,
            at: look.places[remote as usize],
            palette: look.palette,
            numbers: &look.glyphs,
            digit: 0,
            plus: TelopLook::PLUS,
            times: TelopLook::TIMES,
            letters: hud.letters.telop.as_ref().map(|[d, p, t]| [d, p, t]),
        }
    }

    /// Centered across the top of the screen (midpoint of local and remote
    /// telop columns: EXE3 banner 0x0F at x=120).
    fn own_centered(hud: &'a Hud, look: &'a TelopLook) -> TelopStyle<'a> {
        let mut style = Self::own(hud, look, false);
        style.at.0 = look.places[0].0.midpoint(look.places[1].0);
        style
    }
}

/// A telop (`sub_801E95C` lays it out, `sub_801CF9E` draws it): the chip's
/// name in the font's glyphs, then for a chip whose damage shows the
/// damage, "+bonus" and "x2", centered in the viewer's half of the screen,
/// with the banners' squash, its block's (`block`).
fn telop_parts<'a>(
    b: &Battle,
    style: TelopStyle<'a>,
    telop: ShownTelop,
    block: &Banner,
    out: &mut Vec<SpritePart<'a>>,
    text: &TextSink,
    problems: &mut Problems,
) -> Laid {
    let hud = style.hud;
    let name = match telop.name {
        TelopName::Chip(chip) => {
            let words = text.strings.chip_name(&b.content, chip);
            (words, name_glyphs(b, hud, words, chip, problems))
        }
        TelopName::Escape => {
            let words = text.strings.escape_name(&b.content);
            let (glyphs, missing) = fonts::cell_glyphs(hud, words);
            if missing.is_empty() { (words, glyphs) } else { (words, fonts::cell_glyphs(hud, "Escape").0) }
        }
        TelopName::Hidden => ("????", fonts::cell_glyphs(hud, "????").0),
        TelopName::Unknown => {
            crate::lookups::telop_unknown(problems);
            ("", Vec::new())
        }
    };
    let numbers = (telop.damage, telop.bonus, telop.doubled);
    name_parts(style, name, numbers, telop.remote, Some(banner_scale(block)), out, text)
}

/// The chip the other player just used (`sub_801EB18` lays it out as a
/// telop on the right, `sub_801D1F6` draws it; EXE4's 0x080164B4, a banner
/// of the second block shown without sliding): its name and numbers,
/// without the banners' squash, in the other player's telop's place.
fn used_chip_parts<'a>(
    b: &Battle,
    style: TelopStyle<'a>,
    used: saito_battle::hud::UsedChip,
    out: &mut Vec<SpritePart<'a>>,
    text: &TextSink,
    problems: &mut Problems,
) -> Laid {
    let words = text.strings.chip_name(&b.content, used.chip);
    let name = (words, name_glyphs(b, style.hud, words, used.chip, problems));
    name_parts(style, name, (used.damage, used.bonus, used.doubled), true, None, out, text)
}

/// Two blank tiles: the part that stands in for a glyph the text layer
/// draws, so the sprite limit counts the parts the original's glyphs take.
static BLANK_GLYPH: std::sync::LazyLock<Tiles> = std::sync::LazyLock::new(|| Tiles { pixels: vec![0; 2 * Tiles::TILE] });

/// A chip's name (its words and the font's glyphs for them) with its
/// numbers (damage, bonus, doubled) as `sub_801E95C` lays them out from a
/// telop's place (`style`): centered as fifteen glyphs are; the other
/// player's (`remote`) moves over for the "x2". With the sharp text the name
/// is a text item in the cells its glyphs take, returned (`Laid`), and
/// blank parts stand in for the glyphs.
#[allow(clippy::too_many_arguments)]
fn name_parts<'a>(
    style: TelopStyle<'a>,
    (words, name): (&str, Vec<u16>),
    (number, bonus_value, doubled): (u16, u16, bool),
    remote: bool,
    vscale: Option<i32>,
    out: &mut Vec<SpritePart<'a>>,
    text: &TextSink,
) -> Laid {
    let hud = style.hud;
    // Glyph d of the damage digits, '+' before a bonus.
    let digits = |v: u16| -> Vec<usize> { v.to_string().bytes().map(|c| style.digit + (c - b'0') as usize).collect() };
    let (damage, bonus, doubled) = match number {
        0 => (Vec::new(), Vec::new(), false),
        d => (digits(d), if bonus_value != 0 { std::iter::once(style.plus).chain(digits(bonus_value)).collect() } else { Vec::new() }, doubled),
    };
    let font = !words.is_empty() && text.takes(words, Role::Cell);
    let cells = if font { fonts::box_cells(text, words, name.len(), Role::Cell) } else { name.len() };
    let width = (cells + damage.len() + bonus.len()) as i32;
    let mut x = style.at.0 as i32 + (15 - width) * 4;
    if remote && doubled {
        x -= 16;
    }
    if !font {
        x &= 0xFF;
    }
    let y = style.at.1 as i32;
    let pal = style.palette;
    let sets = (!damage.is_empty()).then(|| NumberSets::of(style.letters, &pal, text)).flatten();
    if font && sets.is_none() {
        let total_px = 8 * (width + if doubled { 2 } else { 0 });
        if remote {
            if x + total_px > crate::compose::WIDTH as i32 {
                x = (crate::compose::WIDTH as i32 - total_px).max(0);
            }
        } else if x < 0 {
            x = 0;
        }
    }
    let mut items: Vec<TextItem> = font
        .then(|| {
            let item = fonts::cell_item(hud, words, Role::Cell, Rect::new(x, y, 8 * cells as i32, 16), pal[1], pal[2]);
            TextItem { align: Align::Center, vscale, ..item }
        })
        .into_iter()
        .collect();
    let after = x + 8 * cells as i32;
    let glyphs = if font { 0 } else { name.len() };
    // (With the words on the text layer, blank parts in the cells they take:
    // the group has parts, and so its items their depth, however few of
    // the words the game's font has glyphs for, none of a Chinese name's.)
    let parts: Vec<(&Tiles, usize)> = if font { vec![(&*BLANK_GLYPH, 0); cells] } else { name.iter().map(|&c| fonts::cell_glyph(hud, c)).collect() };
    for (tiles, first) in parts {
        out.push(SpritePart { first_tile: first, ..glyph(tiles, 0, pal, x, y, 0, vscale) });
        x += 8;
    }
    x = after;
    // With the sharp HUD the numbers in the numbers' font, in their
    // glyphs' looks, with blank parts in their glyphs' places. With the
    // name on the text layer they follow it a pixel after its words, as the
    // hand window's do, and the two are centered where the original's name
    // and numbers are (its name's glyphs fill their cells; the text layer's
    // words, narrower, centered in them, stood apart from the numbers).
    let mut at = after as f32;
    if let (Some(item), Some(looks)) = (items.first_mut(), sets.as_ref())
        && let Some((i0, i1)) = text.ink_extent(words, Role::Cell, 8 * cells as i32)
        && let Some((_, end)) = looks.items(text, (number, bonus_value, false), (0.0, y), Role::Cell)
    {
        // (The name's ink and its numbers' but the "x2" centered where the
        // original's are; the "x2" after them, as the original's.)
        let shown = (i1 - i0) + end;
        let mut ink = item.rect.x as f32 + ((8 * width) as f32 - shown) / 2.0;
        if remote {
            let full = looks
                .items(text, (number, bonus_value, doubled), (0.0, y), Role::Cell)
                .map_or(shown, |(_, full_end)| (i1 - i0) + full_end);
            if ink + full > crate::compose::WIDTH as f32 {
                ink = (crate::compose::WIDTH as f32 - full).max(0.0);
            }
        } else if ink < 0.0 {
            ink = 0.0;
        }
        let pen = ink - i0;
        let fine = (((pen - pen.floor()) * 65536.0) as i32, item.fine.1);
        *item = TextItem { align: Align::Left, rect: Rect { x: pen.floor() as i32, ..item.rect }, fine, ..item.clone() };
        at = ink + (i1 - i0);
    }
    let numbers = sets.and_then(|looks| looks.items(text, (number, bonus_value, doubled), (at, y), Role::Cell));
    let lettered = numbers.is_some();
    if let Some((numbers, _)) = numbers {
        items.extend(numbers.into_iter().map(|item| TextItem { vscale, ..item }));
    }
    let numbers = |g: usize| if lettered { (&*BLANK_GLYPH, 0) } else { (style.numbers, g) };
    for g in damage.into_iter().chain(bonus) {
        let (tiles, g) = numbers(g);
        out.push(glyph(tiles, g, pal, x, y, 0, vscale));
        x += 8;
    }
    let signs = (doubled && !lettered).then_some(out.len());
    if doubled {
        let ((tiles, times), (_, two)) = (numbers(style.times), numbers(style.times + 1));
        out.push(glyph(tiles, times, pal, x, y, 0, vscale));
        out.push(glyph(tiles, two, pal, x + 8, y, 0, vscale));
    }
    Laid { name: items, glyphs, signs }
}

/// The looks of a chip's damage, its bonus's '+' and the "x2" of a doubled
/// chip, from the glyphs that draw them in the original (the HUD layer's,
/// a telop's own: `numbers::NumberSet`), for the sharp HUD's numbers:
/// none with no enhancements, or where the glyphs have no ink.
pub(crate) struct NumberSets {
    digits: crate::numbers::NumberSet,
    plus: crate::numbers::NumberSet,
    times: crate::numbers::NumberSet,
}

impl NumberSets {
    /// The digits', the '+''s and the "x2"'s looks (the game's, read off
    /// their glyphs), in `palette`.
    pub(crate) fn of(letters: Option<[&Digits; 3]>, palette: &Palette, text: &TextSink) -> Option<NumberSets> {
        if !text.draws_numbers() {
            return None;
        }
        let [digits, plus, times] = letters?.map(|d| crate::numbers::NumberSet::of(d, palette));
        Some(NumberSets { digits, plus: plus.with_set("+"), times: times.with_set(&format!("{}2", crate::numbers::times())) })
    }

    /// A chip's damage, then "+bonus" (where it has one) and "x2" (where
    /// the use doubles it), in the numbers' font laid as every number is
    /// (`numbers::laid`), their ink a set gap after a name's ink ending at
    /// `x` (frame pixels; `role` the name's), on cells' rows `y`; and where
    /// their ink ends.
    pub(crate) fn items(&self, text: &TextSink, (damage, bonus, doubled): (u16, u16, bool), (x, y): (f32, i32), role: Role) -> Option<(Vec<TextItem>, f32)> {
        let mut parts = vec![(damage.to_string(), &self.digits)];
        if bonus != 0 {
            parts.push(("+".to_string(), &self.plus));
            parts.push((bonus.to_string(), &self.digits));
        }
        if doubled {
            parts.push((format!("{}2", crate::numbers::times()), &self.times));
        }
        // (Ink to ink, so neither font's sidebearings add to the gap.)
        let from = x + NAME_GAP * role.cap();
        let (items, (_, end)) = crate::numbers::laid(text, &parts, y, crate::numbers::Anchor::LeftInk(from))?;
        Some((items, end))
    }
}

/// The gap between a chip's name's ink and its numbers' ink, over the
/// name's capitals' height.
const NAME_GAP: f32 = 0.25;

/// A telop as `name_parts` laid it out: the text layer's item for its name
/// (the sharp text's), how many of its parts, from the first, are the
/// name's glyphs (none with the sharp text), and where among them the '×' of
/// a doubled chip is (the '2' after it).
#[derive(Default)]
struct Laid {
    name: Vec<TextItem>,
    glyphs: usize,
    signs: Option<usize>,
}

/// Glyphs of the HUD layer's tiles (tile `first_tile + 2k`; EXE6's from
/// 0x1A0, EXE5's from 0x180): the HP digits (from the first), the damage
/// digits (EXE6's tiles 0x1B8..), the '?' of a defensive chip's "????"
/// (0x1CC), '+' (0x1CE), and the 'x' and '2' of a doubled chip (0x1D2,
/// 0x1D4).
const DAMAGE_DIGIT: usize = Hud::DAMAGE_DIGIT;
const HIDDEN_GLYPH: usize = Hud::HIDDEN_GLYPH;
const PLUS_GLYPH: usize = Hud::PLUS_GLYPH;
const TIMES_GLYPH: usize = Hud::TIMES_GLYPH;

/// The looks of the HUD layer's damage digits, '+' and "x2" (the game's
/// letters), where it has all three.
fn hud_number_letters(hud: &Hud) -> Option<[&Digits; 3]> {
    let l = &hud.letters;
    Some([l.damage_digits.as_ref()?, l.plus.as_ref()?, l.times.as_ref()?])
}
/// The custom gauge's tiles (from `gauge_first_tile`: EXE6's 0x222, EXE5's
/// 0x202): its cell filling by eighths (from the first), filled, full (four
/// frames), and its "L or R" (two frames of four).
const GAUGE_FILLED: u16 = Hud::GAUGE_FILLED;
const GAUGE_FULL: u16 = Hud::GAUGE_FULL;
const GAUGE_L_OR_R: u16 = Hud::GAUGE_L_OR_R;

#[cfg(test)]
mod tests {
    use super::*;
    use saito_assets::BannerLayout;

    use saito_battle::content::{BannerId, testing};
    use saito_battle::hud::{Telop, TelopHidden};

    const CHARS: &str = " 0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz?";

    /// A HUD whose font draws `CHARS` (glyph k its kth character) and
    /// whose telops sit where EXE6's do.
    fn hud() -> Hud {
        let mut banners = vec![BannerLayout::default(); 21];
        banners[0x4C / 4] = BannerLayout { x: 0, y: 32, kind: 3, ..BannerLayout::default() };
        banners[0x50 / 4] = BannerLayout { x: 120, y: 32, kind: 3, ..BannerLayout::default() };
        let mut hud = Hud {
            tiles: Tiles { pixels: vec![1; 0x36 * Tiles::TILE] },
            first_tile: 0x1A0,
            font: Tiles { pixels: vec![1; 2 * CHARS.len() * Tiles::TILE] },
            font_chars: CHARS.chars().map(String::from).collect(),
            banners,
            ..Hud::default()
        };
        // (Its glyphs' letters and digits, as extraction reads them.)
        hud.letters = saito_extract::letters::hud_letters(&hud, &mut |_| {});
        hud
    }

    fn battle() -> Battle {
        Battle::new(testing::round_setup(testing::LINK_BATTLE, testing::stats(100)), testing::content())
    }

    fn glyph_of(c: char) -> usize {
        2 * CHARS.find(c).unwrap()
    }

    #[test]
    fn full_gauge_pairs_the_bar_with_the_correct_prompt_on_every_tick() {
        for classic in [true, false] {
            let mut b = battle();
            std::sync::Arc::make_mut(&mut b.content).rules_mut().effects.classic_hud_layout = classic;
            b.gauge.enabled = true;
            b.gauge.value = FULL;
            let mut h = hud();
            h.gauge_palette = std::array::from_fn(|i| i as u16);
            // Color each bar frame and each prompt cell by its source tile.
            h.gauge_tiles.pixels.resize(GAUGE_FULL as usize * Tiles::TILE, 0);
            let bars = if !classic { [1, 2, 3, 4] } else { [1, 1, 2, 2] };
            for color in bars.into_iter().chain(5..=12) {
                h.gauge_tiles.pixels.extend([color; Tiles::TILE]);
            }
            let assets = Bundle { hud: h, ..Bundle::default() };
            let graphics = crate::graphics::Graphics::of(&assets);
            let seat = Seat::alone(0);
            let view = crate::render::Renderer::view(&b);
            let mut state = HudState::default();
            let mut problems = Problems::default();
            let mut text = TextSink::original();
            let shared = shared_glyphs(&b, &assets, &graphics, &state, seat, &text, &mut problems);
            let (mut layer, mut scratch) = (Layer::new(1, 3), Layer::new(1, 3));
            // One complete HUD counter cycle plus the first tick after wrap.
            for tick in 1..=113 {
                state.tick(&b, 0);
                layer.clear();
                let mut list = SpriteList::default();
                draw(&b, &assets, &graphics, &state, &shared, (seat, &view, None, 0), true, Smooth::default(), (&mut layer, &mut scratch), &mut list, &mut text, &mut problems);
                let (bar, prompt) = if !classic {
                    (1 + tick / 7 % 4, 5 + 4 * (tick / 8 % 2))
                } else if tick % 16 < 7 {
                    (1, 5)
                } else {
                    (2, 9)
                };
                for col in 7..23 {
                    let expected = if (13..17).contains(&col) { prompt + (col - 13) as u16 } else { bar };
                    assert_eq!(layer.pixels[8 * crate::compose::WIDTH + col * 8], expected, "classic={classic} tick {tick} column {col}");
                }
            }
        }
    }

    #[test]
    fn pa_countdown_uses_the_rom_fraction_and_damage_digits() {
        for (ticks, expected) in [(300, [0, 5, 12, 0, 0]), (299, [0, 4, 12, 9, 8]), (30, [0, 0, 12, 4, 9]), (1, [0, 0, 12, 0, 1])] {
            assert_eq!(pa_clock_glyphs(ticks), expected.map(|n| DAMAGE_DIGIT + n));
        }
    }

    #[test]
    fn pa_countdown_draws_both_tile_rows_in_reading_order_for_either_seat() {
        let mut h = hud();
        let palette = std::array::from_fn(|i| i as u16);
        for glyph in 0..=12 {
            let start = (DAMAGE_DIGIT + glyph) * 2 * Tiles::TILE;
            h.tiles.pixels[start..start + 2 * Tiles::TILE].fill(glyph as u8 + 2);
        }
        for at in [At::Alone, At::Left, At::Right] {
            let is_right = at == At::Right;
            let mut layer = Layer::new(1, 3);
            draw_pa_countdown(at, &mut layer, &h, &palette, &mut TextSink::original(), ("Z", &[1]), PaCountdown::Timed(ChipHandle(0), 299), false);
            let x = if is_right { 240 - 7 * 8 } else { 0 };
            for y in [32, 40] {
                let pixel = |column: usize| layer.pixels[y * crate::compose::WIDTH + x + column * 8];
                assert_eq!(pixel(0), 1);
                assert_eq!([2, 3, 4, 5, 6].map(pixel), [2, 6, 14, 11, 10]);
            }
            let mut uses_layer = Layer::new(1, 3);
            draw_pa_countdown(at, &mut uses_layer, &h, &palette, &mut TextSink::original(), ("B", &[1]), PaCountdown::Uses(ChipHandle(0), 6), false);
            let ux = if is_right { 240 - 3 * 8 } else { 0 };
            for y in [32, 40] {
                let pixel = |column: usize| uses_layer.pixels[y * crate::compose::WIDTH + ux + column * 8];
                assert_eq!(pixel(0), 1);
                assert_eq!(pixel(2), 8);
            }
            // EXE1 layout centers within the player's 120px half at y = 24; OSS sets pa_countdown_y = Some(32).
            let mut e1_layer = Layer::new(1, 3);
            draw_pa_countdown(at, &mut e1_layer, &h, &palette, &mut TextSink::original(), ("B", &[1]), PaCountdown::Uses(ChipHandle(0), 6), true);
            let ex = if is_right { 168 } else { 48 };
            for y in [24, 32] {
                let pixel = |column: usize| e1_layer.pixels[y * crate::compose::WIDTH + ex + column * 8];
                assert_eq!(pixel(0), 1);
                assert_eq!(pixel(2), 8);
            }
            let mut oss_h = h.clone();
            oss_h.layout.pa_countdown_y = Some(32);
            let mut oss_layer = Layer::new(1, 3);
            draw_pa_countdown(at, &mut oss_layer, &oss_h, &palette, &mut TextSink::original(), ("B", &[1]), PaCountdown::Uses(ChipHandle(0), 6), true);
            for y in [32, 40] {
                let pixel = |column: usize| oss_layer.pixels[y * crate::compose::WIDTH + ex + column * 8];
                assert_eq!(pixel(0), 1);
                assert_eq!(pixel(2), 8);
            }
        }
    }

    /// The turn timer's eight glyphs are rendered over a message's first
    /// eight (EXE4's " COUNTER HIT! " under "    1   ").
    #[test]
    fn the_timers_text_takes_a_messages_first_glyphs() {
        let message: Vec<u16> = (10..24).collect();
        let timer = [0, 0, 0, 0, 2, 0, 0, 0];
        assert_eq!(line_under(&message, &timer, 14), [0, 0, 0, 0, 2, 0, 0, 0, 18, 19, 20, 21, 22, 23]);
        assert_eq!(line_under(&message, &[], 14), message);
        assert_eq!(line_under(&message, &timer, 6), [0, 0, 0, 0, 2, 0], "cut to the message's place");
    }

    #[test]
    fn a_telop_names_the_chip_with_its_damage_and_bonus() {
        let mut b = battle();
        let chip = testing::chip_in(&b.content, testing::SUN_GUN_3);
        assert!(b.start_banner(BannerId(0x4C)));
        b.banner.telop =
            Some(Telop { side: 0, chip: Some(chip), damage: 120, doubled: true, bonus: 10, hidden: TelopHidden::No, centered: false, escape: false });
        let hud = hud();
        let mut problems = Problems::default();
        // Its user's console: "SunGun3" "120" "+10" is 13 glyphs, centered as
        // 15 are, then "x2".
        let mut parts = Vec::new();
        telop_parts(&b, TelopStyle::banner(&hud, &hud.banners[0x4C / 4]), b.telop_for(0).unwrap(), &b.banner, &mut parts, &TextSink::original(), &mut problems);
        let xs: Vec<i32> = parts.iter().map(|p| p.x).collect();
        assert_eq!(xs, (0..15).map(|i| 8 + 8 * i).collect::<Vec<i32>>());
        assert!(parts.iter().all(|p| p.y == 32 && p.priority == 0 && p.vscale.is_some()));
        let name: Vec<usize> = parts[..7].iter().map(|p| p.first_tile).collect();
        assert_eq!(name, "SunGun3".chars().map(glyph_of).collect::<Vec<_>>());
        // The digits and the signs are the HUD layer's tiles.
        let after: Vec<usize> = parts[7..].iter().map(|p| p.first_tile).collect();
        let digit = |d: usize| 2 * (DAMAGE_DIGIT + d);
        let signs = [2 * PLUS_GLYPH, 2 * TIMES_GLYPH, 2 * TIMES_GLYPH + 2];
        assert_eq!(after, [digit(1), digit(2), digit(0), signs[0], digit(1), digit(0), signs[1], signs[2]]);
        // The other player's console: on the right, moved over for the "x2".
        let mut parts = Vec::new();
        telop_parts(&b, TelopStyle::banner(&hud, &hud.banners[0x50 / 4]), b.telop_for(1).unwrap(), &b.banner, &mut parts, &TextSink::original(), &mut problems);
        assert_eq!(parts[0].x, 120 + 8 - 16);
        assert!(problems.is_empty(), "{:?}", problems.lines());
    }

    /// EXE4's shared tiles: a banner's 40 from 0x360, the right-hand
    /// telop's name from 0x384.
    #[test]
    fn a_banners_tiles_are_its_sprites_rows() {
        // Glyph 0's top and bottom, glyph 4's (the second sprite's first).
        assert_eq!([banner_tile(0), banner_tile(4), banner_tile(8), banner_tile(12)], [0, 1, 8, 9]);
        // Tiles 0x384 to 0x387, the right-hand telop's first two glyphs:
        // the bottoms of the banner's glyphs 16 to 19.
        assert_eq!([36, 37, 38, 39].map(banner_tile), [33, 35, 37, 39]);
    }

    /// On a screen of both the right console's HP box is at the top right:
    /// its frame flipped, its digits upright in their cells' mirrored place;
    /// the left's stays where its console draws it.
    #[test]
    fn the_right_seat_puts_its_hp_box_at_the_top_right() {
        use crate::compose::CLEAR;
        let mut b = battle();
        for _ in 0..4 {
            b.tick(&[saito_battle::input::PlayerTick::default(); 2], Default::default());
        }
        let mut hud = hud();
        // A frame cell lit on its left half (color 2), so its flip shows.
        let frame = hud.tiles.len() as u16;
        hud.tiles.pixels.extend((0..Tiles::TILE).map(|i| if i % 8 < 4 { 2 } else { 0 }));
        hud.hp_box = vec![MapEntry { tile: hud.first_tile + frame, hflip: false, vflip: false, palette: 13 }; 12];
        hud.hp_palettes[0] = std::array::from_fn(|i| 0x100 * i as u16);
        let assets = saito_assets::Bundle { hud, ..saito_assets::Bundle::default() };
        let graphics = crate::graphics::Graphics::of(&assets);
        let at = |layer: &Layer, x: usize, y: usize| layer.pixels[y * crate::compose::WIDTH + x];
        for (seat, lit, dark, digits) in [(Seat { side: 0, at: At::Left, shows: Shows::Own }, 0, 4, 8), (Seat { side: 1, at: At::Right, shows: Shows::Own }, 236, 232, 200)] {
            let (mut layer, mut scratch) = (Layer::new(1, 3), Layer::new(1, 3));
            let mut list = SpriteList::default();
            let mut text = TextSink::original();
            let mut problems = Problems::default();
            let state = HudState::default();
            let shared = shared_glyphs(&b, &assets, &graphics, &state, seat, &text, &mut problems);
            let view = crate::render::Renderer::view(&b);
            draw(&b, &assets, &graphics, &state, &shared, (seat, &view, None, 0), false, Smooth::default(), (&mut layer, &mut scratch), &mut list, &mut text, &mut problems);
            let pal = assets.hud.hp_palettes[0];
            assert_eq!((at(&layer, lit, 0), at(&layer, dark, 0)), (pal[2], CLEAR), "{seat:?}: the outer frame cell's lit half");
            assert_eq!(at(&layer, digits + 8, 0), pal[1], "{seat:?}: the digits' cells");
            // (Nothing of it on the other side.)
            let other = if seat.mirrored() { 0 } else { 236 };
            assert_eq!(at(&layer, other, 0), CLEAR, "{seat:?}");
        }
    }

    /// A count's box flipped for the right seat keeps its digits upright, in
    /// the mirrored place of their box.
    #[test]
    fn a_flipped_count_box_keeps_its_digits_upright() {
        let at = |x: usize, y: usize| ((y / 8) * 2 + x / 8) * Tiles::TILE + (y % 8) * 8 + x % 8;
        // The box all 3, its right column 4; a digit at x 10..13, rows 4..12,
        // its left column 5 and the rest 6.
        let mut tiles = Tiles { pixels: vec![3; 4 * Tiles::TILE] };
        for y in 0..16 {
            tiles.pixels[at(15, y)] = 4;
        }
        for y in 4..12 {
            for x in 10..13 {
                tiles.pixels[at(x, y)] = if x == 10 { 5 } else { 6 };
            }
        }
        let digits = saito_assets::letters::CountDigits { glyphs: vec![[10, 4, 3, 8]], ..Default::default() };
        let out = upright_count(&tiles, &digits);
        let px = |x: usize, y: usize| out.pixels[at(x, y)];
        // The box flipped: its right column on the left.
        assert_eq!((px(0, 0), px(15, 0)), (4, 3));
        // The digit at 3..6, read as it was: its first column 5.
        assert_eq!((px(3, 4), px(4, 4), px(5, 4), px(6, 4)), (5, 6, 6, 3));
        assert_eq!(px(3, 12), 3, "below the digit's box, the box");
    }

    #[test]
    fn the_last_start_owns_the_shared_tiles_and_palette() {
        let mut b = battle();
        let chip = testing::chip_in(&b.content, testing::SUN_GUN_3);
        let used = saito_battle::hud::UsedChip { chip, damage: 0, doubled: false, bonus: 0, ticks: 33 };
        let local = b.setup.local_side as usize;
        let mut loads = SharedLoads::default();
        // The other player's chip, then a banner over it: the banner's.
        b.used_chips[local ^ 1] = Some(used);
        loads.tick(&b, local as u8);
        let name = Load::Telop(TelopName::Chip(chip));
        assert_eq!((loads.right, loads.signs, loads.palette), (name, name, name));
        assert!(b.start_banner(BannerId(0x10)));
        loads.tick(&b, local as u8);
        let banner = Load::Banner(BannerId(0x10));
        assert_eq!((loads.right, loads.signs, loads.palette), (banner, banner, banner));
        // The name runs on (fewer ticks left): no new load.
        b.used_chips[local ^ 1] = Some(saito_battle::hud::UsedChip { ticks: 32, ..used });
        loads.tick(&b, local as u8);
        assert_eq!(loads.right, banner);
        // The chip used again: its telop's start loads over the banner's.
        b.used_chips[local ^ 1] = Some(used);
        loads.tick(&b, local as u8);
        assert_eq!((loads.right, loads.signs, loads.palette), (name, name, name));
        // "PAUSE" loads the palette alone.
        b.round.mode = mode::FIGHTING;
        b.fight.state = fight::PAUSE;
        loads.tick(&b, local as u8);
        assert_eq!((loads.right, loads.palette), (name, Load::Pause));
    }

    #[test]
    fn a_hidden_telop_shows_question_marks_to_the_other_player() {
        let mut b = battle();
        let chip = testing::chip_in(&b.content, testing::SUN_GUN_3);
        assert!(b.start_banner(BannerId(0x4C)));
        let hidden = TelopHidden::FromOpponent;
        b.banner.telop = Some(Telop { side: 0, chip: Some(chip), damage: 0, doubled: false, bonus: 0, hidden, centered: false, escape: false });
        let hud = hud();
        let mut problems = Problems::default();
        let mut parts = Vec::new();
        telop_parts(&b, TelopStyle::banner(&hud, &hud.banners[0x50 / 4]), b.telop_for(1).unwrap(), &b.banner, &mut parts, &TextSink::original(), &mut problems);
        assert_eq!(parts.iter().map(|p| p.first_tile).collect::<Vec<_>>(), [glyph_of('?'); 4]);
        // Four glyphs centered as fifteen are, from the right banner's place.
        assert_eq!(parts[0].x, 120 + 44);
        let mut parts = Vec::new();
        telop_parts(&b, TelopStyle::banner(&hud, &hud.banners[0x4C / 4]), b.telop_for(0).unwrap(), &b.banner, &mut parts, &TextSink::original(), &mut problems);
        assert_eq!(parts.len(), 7, "its user sees the name");
    }

    #[test]
    fn hidden_telop_shared_glyphs_respects_text_sink() {
        let mut b = battle();
        assert!(b.start_banner(BannerId(0x10)));
        let mut hud = hud();
        hud.banners[0x10 / 4] = BannerLayout {
            x: 40,
            y: 32,
            kind: 0,
            glyphs: Tiles { pixels: vec![1; 40 * Tiles::TILE] },
            ..BannerLayout::default()
        };
        hud.layout.telop = Some(saito_assets::TelopLook {
            places: [(0, 32), (120, 32)],
            glyphs: Tiles { pixels: vec![1; 2 * saito_assets::TelopLook::GLYPHS * Tiles::TILE] },
            palette: [0x1111; 16],
            tiles: Some(saito_assets::TelopTiles {
                banner: 0x360,
                names: [0x360, 0x384],
                signs: 0x380,
                pause_loads_banner_palette: true,
            }),
        });
        let mut numbers = saito_battle::content::AssetNumbers::default();
        numbers.banners = vec![0x10; 0x11];
        let assets = saito_assets::Bundle { hud, ..saito_assets::Bundle::default() };
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);
        let mut state = HudState::default();
        state.shared.right = Load::Telop(TelopName::Hidden);
        let mut problems = Problems::default();

        let shared_orig = shared_glyphs(&b, &assets, &graphics, &state, Seat::alone(0), &TextSink::original(), &mut problems);
        assert!(!shared_orig.banner.is_empty(), "original tile mode patches shared banner tiles with ????");

        let vf = crate::vfont::VectorFont::bundled();
        let sink_all = TextSink::new(crate::textlayer::Enhancements::ALL, Some(&vf));
        let shared_all = shared_glyphs(&b, &assets, &graphics, &state, Seat::alone(0), &sink_all, &mut problems);
        assert!(
            shared_all.banner.is_empty(),
            "sharp text takes ???? so shared.banner must remain empty (got {:?})",
            shared_all.banner
        );

        let pt = std::cell::RefCell::new(crate::pixeltext::PixelText::new(crate::vfont::Cut::Simplified).unwrap());
        pt.borrow_mut().use_pack(&assets.hud);
        let sink_px = TextSink::new(crate::textlayer::Enhancements::NONE, None).with_pixels(Some(&pt));
        let shared_px = shared_glyphs(&b, &assets, &graphics, &state, Seat::alone(0), &sink_px, &mut problems);
        assert!(
            shared_px.banner.is_empty(),
            "pixeltext takes ???? so shared.banner must remain empty (got {:?})",
            shared_px.banner
        );
    }

    #[test]
    fn wide_font_mode_telop_does_not_wrap_off_screen() {
        let mut b = battle();
        let chip = testing::chip_in(&b.content, testing::SUN_GUN_3);
        let key = b.content.defs.chip(chip).key.clone();
        let hud = hud();

        // Wide Japanese chip name ("エレメントラップ", 13 cells in VectorFont).
        let ja_table = format!("language = \"ja\"\n[chips]\n\"{key}\" = {{ name = \"エレメントラップ\" }}\n");
        let ja_strings = saito_content::locale::parse(&ja_table, "ja.toml").unwrap();
        let font = crate::vfont::bundled_font(crate::vfont::Cut::Japanese);
        let tr = std::cell::RefCell::new(crate::vfont::TextRenderer::new(font.clone()));
        let mut problems = Problems::default();

        assert!(b.start_banner(BannerId(0x4C)));
        b.banner.telop =
            Some(Telop { side: 0, chip: Some(chip), damage: 240, doubled: false, bonus: 0, hidden: TelopHidden::No, centered: false, escape: false });

        // 1. Enhancements::ALL (VectorFont + sharp numbers) on left banner (remote = false).
        let sink_all = TextSink::new(crate::textlayer::Enhancements::ALL, Some(font.as_ref()))
            .measuring(Some(&tr))
            .with_language(Some(&ja_strings));
        let mut parts = Vec::new();
        let laid = telop_parts(
            &b,
            TelopStyle::banner(&hud, &hud.banners[0x4C / 4]),
            b.telop_for(0).unwrap(),
            &b.banner,
            &mut parts,
            &sink_all,
            &mut problems,
        );
        assert!(!laid.name.is_empty());
        assert!(!laid.name[1..].is_empty());
        let name_item = &laid.name[0];
        let (i0, _) = sink_all.ink_extent(&name_item.text, Role::Cell, name_item.rect.w).unwrap();
        let ink_x = name_item.rect.x as f32 + name_item.fine.0 as f32 / 65536.0 + i0;
        assert!(
            (-0.01..120.0).contains(&ink_x) && laid.name[1..].iter().all(|item| (0..120).contains(&item.rect.x)),
            "wide sharp telop on left banner wrapped off-screen: ink_x={ink_x}, items={:?}",
            laid.name.iter().map(|i| (i.text.as_str(), i.rect.x, i.rect.w)).collect::<Vec<_>>()
        );

        // 2. Enhancements { text: true, ..NONE } (VectorFont + bitmap numbers) on left banner.
        let sink_text = TextSink::new(
            crate::textlayer::Enhancements { text: true, ..crate::textlayer::Enhancements::NONE },
            Some(font.as_ref()),
        )
        .measuring(Some(&tr))
        .with_language(Some(&ja_strings));
        let mut parts = Vec::new();
        let laid = telop_parts(
            &b,
            TelopStyle::banner(&hud, &hud.banners[0x4C / 4]),
            b.telop_for(0).unwrap(),
            &b.banner,
            &mut parts,
            &sink_text,
            &mut problems,
        );
        assert!(
            laid.name.iter().all(|item| (0..120).contains(&item.rect.x)),
            "text-only sharp telop wrapped off-screen: {:?}",
            laid.name.iter().map(|i| (i.text.as_str(), i.rect.x)).collect::<Vec<_>>()
        );
        assert!(
            parts.iter().all(|p| (0..240).contains(&p.x)),
            "bitmap damage parts wrapped past 240: {:?}",
            parts.iter().map(|p| p.x).collect::<Vec<_>>()
        );

        // 3. Left (0x4C) and right (0x50) banners with bonus + doubled under Enhancements::ALL.
        b.banner.telop =
            Some(Telop { side: 0, chip: Some(chip), damage: 240, doubled: true, bonus: 50, hidden: TelopHidden::No, centered: false, escape: false });
        for (banner_id, view) in [(0x4C, 0u8), (0x50, 1u8)] {
            let mut parts = Vec::new();
            let laid = telop_parts(
                &b,
                TelopStyle::banner(&hud, &hud.banners[banner_id / 4]),
                b.telop_for(view).unwrap(),
                &b.banner,
                &mut parts,
                &sink_all,
                &mut problems,
            );
            assert!(!laid.name.is_empty());
            assert!(!laid.name[1..].is_empty());
            let name_item = &laid.name[0];
            let (i0, _) = sink_all.ink_extent(&name_item.text, Role::Cell, name_item.rect.w).unwrap();
            let ink_x = name_item.rect.x as f32 + name_item.fine.0 as f32 / 65536.0 + i0;
            assert!(
                (-0.01..240.0).contains(&ink_x) && laid.name[1..].iter().all(|item| (0..240).contains(&item.rect.x)),
                "view={view} boosted+doubled telop out of bounds: ink_x={ink_x}, items={:?}",
                laid.name.iter().map(|i| (i.text.as_str(), i.rect.x, i.rect.w)).collect::<Vec<_>>()
            );
        }

        // 4. PixelText (zh-Hans) with a long name.
        let zh_table = format!("language = \"zh-Hans\"\n[chips]\n\"{key}\" = {{ name = \"元素陷阱超长测试名\" }}\n");
        let zh_strings = saito_content::locale::parse(&zh_table, "zh-Hans.toml").unwrap();
        let pt = std::cell::RefCell::new(crate::pixeltext::PixelText::new(crate::vfont::Cut::Simplified).unwrap());
        pt.borrow_mut().use_pack(&hud);
        let sink_px = TextSink::new(crate::textlayer::Enhancements::NONE, None)
            .with_pixels(Some(&pt))
            .with_language(Some(&zh_strings));
        let mut parts = Vec::new();
        let laid = telop_parts(
            &b,
            TelopStyle::banner(&hud, &hud.banners[0x4C / 4]),
            b.telop_for(0).unwrap(),
            &b.banner,
            &mut parts,
            &sink_px,
            &mut problems,
        );
        assert!(
            laid.name.iter().all(|item| (0..240).contains(&item.rect.x)),
            "pixeltext wide telop out of bounds: {:?}",
            laid.name.iter().map(|i| (i.text.as_str(), i.rect.x, i.rect.w)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_font_mode_telop_is_a_text_item_over_blank_parts() {
        let mut b = battle();
        let chip = testing::chip_in(&b.content, testing::SUN_GUN_3);
        assert!(b.start_banner(BannerId(0x4C)));
        b.banner.telop =
            Some(Telop { side: 0, chip: Some(chip), damage: 120, doubled: true, bonus: 10, hidden: TelopHidden::No, centered: false, escape: false });
        let hud = hud();
        let font = crate::vfont::VectorFont::bundled();
        let text = TextSink::new(crate::textlayer::Enhancements::ALL, Some(&font));
        let mut problems = Problems::default();
        let mut parts = Vec::new();
        let item = telop_parts(&b, TelopStyle::banner(&hud, &hud.banners[0x4C / 4]), b.telop_for(0).unwrap(), &b.banner, &mut parts, &text, &mut problems).name.into_iter().next().unwrap();
        // The same parts where the original's go (so the sprite limit
        // counts the same), the name's blank; the item in the name's cells.
        let xs: Vec<i32> = parts.iter().map(|p| p.x).collect();
        assert_eq!(xs, (0..15).map(|i| 8 + 8 * i).collect::<Vec<i32>>());
        assert!(parts[..7].iter().all(|p| p.tiles.pixels.iter().all(|&v| v == 0)));
        // (Its numbers in the numbers' font: their parts blank too.)
        assert!(parts[7..].iter().all(|p| p.tiles.pixels.iter().all(|&v| v == 0)));
        assert_eq!((item.text.as_str(), item.rect), ("SunGun3", Rect::new(8, 32, 56, 16)));
        assert_eq!((item.align, item.vscale), (Align::Center, parts[0].vscale));
        assert_eq!((item.face, item.shadow), (hud.hp_palettes[0][1], Some(hud.hp_palettes[0][2])));
        // With no enhancements there is none.
        let mut parts = Vec::new();
        assert!(telop_parts(&b, TelopStyle::banner(&hud, &hud.banners[0x4C / 4]), b.telop_for(0).unwrap(), &b.banner, &mut parts, &TextSink::original(), &mut problems).name.is_empty());
    }

    #[test]
    fn a_telop_names_the_chip_in_the_players_language() {
        let mut b = battle();
        let chip = testing::chip_in(&b.content, testing::SUN_GUN_3);
        assert!(b.start_banner(BannerId(0x4C)));
        b.banner.telop =
            Some(Telop { side: 0, chip: Some(chip), damage: 0, doubled: false, bonus: 0, hidden: TelopHidden::No, centered: false, escape: false });
        let hud = hud();
        let key = b.content.defs.chip(chip).key.clone();
        let table = format!("language = \"xx\"\n[chips]\n\"{key}\" = {{ name = \"Sol\" }}\n");
        let strings = saito_content::locale::parse(&table, "xx.toml").unwrap();
        let text = TextSink::original().with_language(Some(&strings));
        let mut problems = Problems::default();
        let mut parts = Vec::new();
        telop_parts(&b, TelopStyle::banner(&hud, &hud.banners[0x4C / 4]), b.telop_for(0).unwrap(), &b.banner, &mut parts, &text, &mut problems);
        assert_eq!(parts.iter().map(|p| p.first_tile).collect::<Vec<_>>(), "Sol".chars().map(glyph_of).collect::<Vec<_>>());
        // Centered as fifteen glyphs are: the translation's three.
        assert_eq!(parts[0].x, 6 * 8);
        assert!(text.strings.take_missing().is_empty());
        // A chip the table has no name for shows the definition's, noted.
        let empty = saito_content::locale::parse("language = \"xx\"\n", "xx.toml").unwrap();
        let text = TextSink::original().with_language(Some(&empty));
        let mut parts = Vec::new();
        telop_parts(&b, TelopStyle::banner(&hud, &hud.banners[0x4C / 4]), b.telop_for(0).unwrap(), &b.banner, &mut parts, &text, &mut problems);
        assert_eq!(parts.len(), 7);
        assert_eq!(text.strings.take_missing(), [format!("chips.{key}.name")]);
    }

    #[test]
    fn a_chip_name_the_font_cannot_write_is_a_problem() {
        let b = battle();
        let chip = testing::chip_in(&b.content, testing::SUN_GUN_3);
        let mut hud = hud();
        hud.font_chars.retain(|c| c != "G");
        let mut problems = Problems::default();
        assert_eq!(name_glyphs(&b, &hud, "SunGun3", chip, &mut problems).len(), 6);
        assert_eq!(problems.len(), 1);
        assert!(problems.lines()[0].contains("no glyph for ['G']"), "{:?}", problems.lines());
    }

    /// EXE4's BATTLE START (its banner 0: twenty 8x16 glyphs at (52, 64)
    /// whose outlines reach the glyphs' first and last rows, as all of
    /// EXE4's banners' do; EXE5's and EXE6's leave those rows clear but
    /// their PROGRAM ADVANCE) in Enhanced, at three and at five times the
    /// frame: on every tick of its 9 in, 30 held and 9 out
    /// (content/exe4/rules/effects.luau), each glyph's overlay draws every
    /// frame pixel the frame's own sprite draws, the first output pixel of
    /// it in the frame's texel, and while the banner is whole, the whole
    /// pixel and nothing else: the last row's outline whole, not cut by the
    /// box.
    #[test]
    fn exe4s_battle_start_overlay_covers_its_sprite_on_every_tick() {
        use crate::compose::{BACKDROP_DEPTH, Fade, Fades, HEIGHT, WIDTH, compose_with_depth, sprite_depth, to_rgb};
        use crate::present::Placement;
        use crate::smooth::{Overlay, draw_overlays};
        use saito_battle::content::{BannerRelease, BannerSteps};

        // Every texel opaque, colored by its row (rows 0 and 15 alike).
        let mut pixels = vec![0u8; 40 * Tiles::TILE];
        for g in 0..20 {
            for row in 0..16 {
                for col in 0..8 {
                    pixels[(2 * g + row / 8) * Tiles::TILE + (row % 8) * 8 + col] = 1 + (row % 15) as u8;
                }
            }
        }
        let layout = BannerLayout { x: 52, y: 64, kind: 0, glyphs: Tiles { pixels }, number_at: None, bar: None, logo: None };
        let hud = Hud { banner_palette: std::array::from_fn(|i| i as u16 * 0x0421), ..hud() };
        let steps = BannerSteps { slide_in: 9, hold: 30, slide_out: 9, release: BannerRelease::SlidesOut, bounces: false };
        let mut b = battle();
        assert!(b.banner.start(BannerId(0), false, steps));
        const UNDRAWN: u32 = u32::MAX;
        let mut ticks = 0;
        while b.banner.active {
            let mut parts = Vec::new();
            banner_parts(&b, &b.banner, &hud, "", &layout, BannerId(0), 0, false, &mut parts);
            assert_eq!(parts.len(), 20);
            let whole = banner_scale(&b.banner) == 0x100;
            for part in &parts {
                let (framed, _) = compose_with_depth(0, &[], std::slice::from_ref(part), Fades::default());
                let overlay = Overlay::of(part, crate::compose::Size::ORIGINAL, sprite_depth(0, 0), [Fade::None; 2], (0, 0)).expect("a squashed part is an overlay");
                for scale in [3, 5] {
                    let (w, h) = (scale * WIDTH, scale * HEIGHT);
                    let mut out = vec![UNDRAWN; w * h];
                    draw_overlays(std::slice::from_ref(&overlay), &vec![BACKDROP_DEPTH; WIDTH * HEIGHT], None, None, &Placement::fit(WIDTH, HEIGHT, w, h), &mut out, w);
                    for fy in 0..HEIGHT {
                        for fx in 0..WIDTH {
                            let color = framed[fy * WIDTH + fx];
                            let out = &out;
                            let mut block = (0..scale).flat_map(|j| (0..scale).map(move |i| out[(scale * fy + j) * w + scale * fx + i]));
                            let here = || format!("tick {ticks} (step {}), the glyph at x {}, frame pixel ({fx}, {fy}) at {scale} times", b.banner.step, part.x);
                            if color == 0 {
                                assert!(!whole || block.all(|c| c == UNDRAWN), "{}: drawn where the frame's sprite isn't", here());
                                continue;
                            }
                            assert_eq!(out[scale * fy * w + scale * fx], to_rgb(color), "{}: the frame's texel", here());
                            assert!(!whole || block.all(|c| c == to_rgb(color)), "{}: not all of the frame's pixel", here());
                        }
                    }
                }
            }
            b.banner.tick();
            ticks += 1;
        }
        assert!(ticks >= 9 + 30 + 9, "{ticks} ticks");
    }

    #[test]
    fn mirrored_program_advance_banner_moves_to_right_side() {
        use saito_battle::battle::mode;
        use saito_battle::content::BannerRole;
        let mut b = battle();
        let no_buttons = [saito_battle::input::PlayerTick::default(); 2];
        for _ in 0..600 {
            if b.round.mode == mode::CUSTOM && b.round.init != 0 {
                break;
            }
            b.tick(&no_buttons, Default::default());
        }
        assert!(b.round.mode == mode::CUSTOM && b.custom.sides.iter().all(|s| s.screen.is_some()));
        let pa = b.roles().banner(BannerRole::ProgramAdvance);
        let steps = b.content.rules().effects.banner;
        assert!(b.custom.sides[1].screen.as_mut().unwrap().hud.start(pa, true, steps));
        b.tick(&no_buttons, Default::default());

        let right_screen = Seat { side: 1, at: At::Right, shows: Shows::Screen };
        let right_half = Seat { side: 1, at: At::Right, shows: Shows::Half };
        assert_eq!(banner_of(&b, right_screen), Some(pa));
        assert_eq!(banner_of(&b, right_half), Some(pa));

        // 20 glyphs (160px), ink in columns 4..84 (width 80) placed at x = 8.
        let mut pixels = vec![0u8; 40 * Tiles::TILE];
        for g in 0..10 {
            for col in (if g == 0 { 4 } else { 0 })..8 {
                pixels[(2 * g) * Tiles::TILE + col] = 1;
            }
        }
        for col in 0..4 {
            pixels[(2 * 10) * Tiles::TILE + col] = 1;
        }
        let logo = saito_assets::shapes::from_svg("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 160 16\"><rect x=\"4\" y=\"2\" width=\"80\" height=\"12\" data-color=\"1\"/></svg>").unwrap();
        let mut hud = hud();
        let numbers = testing::asset_numbers(&b.content);
        let pa_number = numbers.number(saito_content_api::AssetKind::Banner, pa.0).unwrap() as usize;
        let pa_index = pa_number / 4;
        if hud.banners.len() <= pa_index {
            hud.banners.resize_with(pa_index + 1, BannerLayout::default);
        }
        hud.banners[pa_index] = BannerLayout { x: 8, y: 32, kind: 0, glyphs: Tiles { pixels }, number_at: None, bar: None, logo: Some(logo) };
        let assets = saito_assets::Bundle { hud, ..saito_assets::Bundle::default() };
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);
        let expected_dx = right_screen.x(8 + 4, 80) - (8 + 4);
        assert_eq!(expected_dx, 240 - 12 - 80 - 12);

        for seat in [right_screen, right_half] {
            let (mut layer, mut scratch) = (Layer::new(1, 3), Layer::new(1, 3));
            let mut list = SpriteList::default();
            let font = crate::vfont::VectorFont::bundled();
            let mut text = TextSink::new(crate::textlayer::Enhancements::ALL, Some(&font));
            let mut problems = Problems::default();
            let state = HudState::default();
            let shared = shared_glyphs(&b, &assets, &graphics, &state, seat, &text, &mut problems);
            let view = crate::render::Renderer::view(&b);
            draw(&b, &assets, &graphics, &state, &shared, (seat, &view, None, 0), false, Smooth::default(), (&mut layer, &mut scratch), &mut list, &mut text, &mut problems);
            let items: Vec<_> = text.into_items().into_iter().filter_map(|(_, it)| it.drawn.is_some().then_some(it)).collect();
            assert_eq!(items.len(), 1, "{seat:?}");
            assert_eq!(items[0].rect.x, 8 + expected_dx);
            assert_eq!(items[0].clip.x, 8 + expected_dx);
            assert_eq!(items[0].anchor, Anchor::TOP_RIGHT);
        }
    }

    #[test]
    fn mirrored_blank_count_box_flips_and_uses_shape() {
        let mut h = hud();
        let blank_tiles = Tiles { pixels: vec![7; 4 * Tiles::TILE] };
        let non_blank_tiles = Tiles { pixels: vec![8; 4 * Tiles::TILE] };
        h.letters.counts.blank = blank_tiles.clone();
        h.letters.counts.counts = vec![None, None];
        h.counts = vec![blank_tiles.clone(), non_blank_tiles.clone()];
        h.shapes.count_blank = saito_assets::shapes::from_svg("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 16\"><rect x=\"0\" y=\"0\" width=\"12\" height=\"16\" data-color=\"1\"/></svg>").ok();
        let pal = std::array::from_fn(|i| 0x0400 * i as u16);
        let shared = SharedGlyphs { count_blank: blank_tiles.clone(), ..SharedGlyphs::default() };

        // 1. Blank count box in Pixel mode: flipped (`hflip = true`), no shape items.
        let mut out = Vec::new();
        let mut items = Vec::new();
        let blank = is_blank_count_box(Some((&h, 0)), Some(&h.counts[0]));
        assert!(blank);
        push_count_or_box(Some(&h.counts[0]), h.shapes.count_blank.as_ref(), Some((&h, 0)), (false, blank), &pal, (176, true), &shared, &TextSink::original(), &mut out, &mut items);
        assert!(out[0].hflip);
        assert!(items.is_empty());

        // 2. Blank count box in Enhanced mode: draws `count_blank` shape with `flip = (true, false)`.
        let mut out = Vec::new();
        let mut items = Vec::new();
        let font = crate::vfont::VectorFont::bundled();
        let enhanced = TextSink::new(crate::textlayer::Enhancements::ALL, Some(&font));
        push_count_or_box(Some(&h.counts[0]), h.shapes.count_blank.as_ref(), Some((&h, 0)), (false, blank), &pal, (176, true), &shared, &enhanced, &mut out, &mut items);
        assert!(!out[0].hflip);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].drawn.as_ref().unwrap().pieces[0].flip, (true, false));

        // 3. Non-blank count box without extracted digits keeps `hflip = false`.
        let mut out = Vec::new();
        let mut items = Vec::new();
        let blank = is_blank_count_box(Some((&h, 1)), Some(&h.counts[1]));
        assert!(!blank);
        push_count_or_box(Some(&h.counts[1]), None, Some((&h, 1)), (false, blank), &pal, (176, true), &shared, &TextSink::original(), &mut out, &mut items);
        assert!(!out[0].hflip);
        assert!(items.is_empty());
    }

    #[test]
    fn switched_out_evil_megaman_window_shows_dark_mugshot_without_normal_blink() {
        use saito_battle::content::{FaceSet, Faces, MugshotId};

        let mut c = testing::build();
        let megaman = c.navi_by_key(testing::MEGAMAN);
        let base_form = c.base_form_for(megaman);
        let partner = c.navi_by_key(testing::LINK_NAVI);

        c.defs.forms[base_form.index()].record.mugshot = Some(Faces {
            own: FaceSet {
                by_emotion: vec![("normal".into(), MugshotId(0)), ("worn_out".into(), MugshotId(1))],
                every: None,
                danger: None,
            },
            variant: None,
            variant2: None,
            variant3: None,
        });
        c.defs.navis[partner.index()].record.mugshot = Some(MugshotId(2));

        let c = std::sync::Arc::new(c);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&c));
        testing::on(&mut setup, &c);
        let mut b = Battle::new(setup, c);
        b.tick(&[saito_battle::input::PlayerTick::default(); 2], Default::default());

        let mut partner_stats = b.stats[0];
        partner_stats.navi = partner;
        partner_stats.form = b.content.base_form_for(partner);
        partner_stats.mood = 0x80;

        // Evil MegaMan benched in members[0] (mood 0), partner active on field (mood 0x80).
        b.stats[0].mood = 0;
        b.party[0].members[0] = b.stats[0];
        let _ = b.party[0].join(partner_stats);
        b.party[0].active = 1;
        b.stats[0] = partner_stats;
        b.window_navis[0] = Some(megaman);

        let mut h = hud();
        let face_tiles = |mark: u8| Tiles { pixels: vec![mark; 8 * Tiles::TILE] };
        let pal = [0u16; 16];
        h.mugshots = vec![(face_tiles(1), pal), (face_tiles(2), pal), (face_tiles(3), pal)];
        let assets = saito_assets::Bundle { hud: h, ..saito_assets::Bundle::default() };
        let mut numbers = testing::asset_numbers(&b.content);
        numbers.mugshots = vec![0, 1, 2];
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);

        let r = b.player(0).unwrap();
        let face_mark = |b: &Battle, state: &HudState| {
            let mut out = Vec::new();
            let mut problems = Problems::default();
            let shared = SharedGlyphs::default();
            let text = TextSink::original();
            let _ = mugshot_parts(b, &assets.hud, &graphics, state, r, (0, Seat::alone(0), None), (&shared, &text), &mut out, &mut problems);
            out[0].tiles.pixels[0]
        };

        // 1. Custom screen previewing MegaMan while partner is active must show dark (2), never normal (1).
        let state = HudState::default();
        assert_eq!(face_mark(&b, &state), 2, "benched evil MegaMan must render worn_out/evil face");

        // 2. Switching on custom screen from active partner -> MegaMan: the 10-tick
        // NAVI_BLINK may briefly show the previous partner (3), never normal MegaMan (1),
        // then settles on evil MegaMan (2); landing party_change (`window_navis[0] = None`)
        // must not trigger any blink to normal (1) or partner (3).
        let mut state = HudState::default();
        b.window_navis[0] = None;
        state.tick(&b, 0);
        b.window_navis[0] = Some(megaman);
        for tick in 0..12 {
            state.tick(&b, 0);
            let m = face_mark(&b, &state);
            assert!(matches!(m, 2 | 3), "preview tick {tick} must never blink to normal face (got {m})");
        }
        assert_eq!(face_mark(&b, &state), 2, "custom screen preview settles on evil face");

        b.stats[0] = b.party[0].members[0];
        b.party[0].active = 0;
        b.window_navis[0] = None;
        for tick in 0..16 {
            state.tick(&b, 0);
            assert_eq!(face_mark(&b, &state), 2, "tick {tick} after switch-in must not blink to normal face");
        }

        // 3. Direct in-battle switch from partner back to evil MegaMan never flashes normal (1).
        b.party[0].active = 1;
        b.stats[0] = partner_stats;
        let mut state = HudState::default();
        state.tick(&b, 0);
        assert_eq!(face_mark(&b, &state), 3);
        b.stats[0] = b.party[0].members[0];
        b.party[0].active = 0;
        for tick in 0..16 {
            state.tick(&b, 0);
            let m = face_mark(&b, &state);
            assert!(matches!(m, 2 | 3), "in-battle switch tick {tick} must never flash normal face (got {m})");
        }
        assert_eq!(face_mark(&b, &state), 2);
    }

    /// S-071: A custom-gauge warning arrow (FstGauge / SloGauge, `w.at == None`) must anchor to
    /// `Anchor::TOP` so it stays with the custom gauge in tall portrait layouts, while a field
    /// warning (`w.at == Some(..)`) keeps `Anchor::CENTER` with the field.
    #[test]
    fn gauge_warning_anchors_to_top_while_field_warning_stays_centered() {
        let mut b = battle();
        b.warnings[0].push(saito_battle::hud::Warning { at: None });
        // A panel center on the field so `project_hud` lands inside the visible screen.
        b.warnings[0].push(saito_battle::hud::Warning { at: Some(saito_battle::object::Vec3::px(0, 0, 0)) });

        let mut h = hud();
        h.warning = Tiles { pixels: vec![1; 8 * Tiles::TILE] };
        let view = crate::render::Renderer::view(&b);
        let seat = Seat::of(crate::seat::Consoles::Both, &b)[0];
        let mut list = SpriteList::default();
        list.anchor = Anchor::CENTER;
        let mut problems = Problems::default();

        warning_parts(&b, &h, &view, seat, &mut list, &mut problems);
        assert_eq!(list.anchor, Anchor::CENTER, "warning_parts must restore list.anchor");

        let parts = list.into_parts();
        assert_eq!(parts.len(), 2, "expected both gauge and field warning sprites");
        let gauge = parts.iter().find(|p| p.x == GAUGE_WARNING.0 && p.y == GAUGE_WARNING.1).expect("gauge warning part");
        let field = parts.iter().find(|p| !(p.x == GAUGE_WARNING.0 && p.y == GAUGE_WARNING.1)).expect("field warning part");
        assert_eq!(gauge.anchor, Anchor::TOP, "gauge warning must anchor to TOP");
        assert_eq!(field.anchor, Anchor::CENTER, "field warning must stay anchored to CENTER");
    }

    #[test]
    fn danger_hud_renders_megaman_base_hub_colonel_and_sol_faces() {
        use saito_battle::content::{FaceSet, Faces, MugshotId};

        let mut c = testing::build();
        let megaman = c.navi_by_key(testing::MEGAMAN);
        let base_form = c.base_form_for(megaman);

        c.defs.forms[base_form.index()].record.mugshot = Some(Faces {
            own: FaceSet {
                by_emotion: vec![("normal".into(), MugshotId(0))],
                every: None,
                danger: Some(MugshotId(4)),
            },
            variant: Some(FaceSet {
                by_emotion: vec![("normal".into(), MugshotId(1))],
                every: None,
                danger: Some(MugshotId(5)),
            }),
            variant2: Some(FaceSet {
                by_emotion: vec![("normal".into(), MugshotId(2))],
                every: None,
                danger: Some(MugshotId(6)),
            }),
            variant3: Some(FaceSet {
                by_emotion: vec![("normal".into(), MugshotId(3))],
                every: None,
                danger: Some(MugshotId(7)),
            }),
        });

        let c = std::sync::Arc::new(c);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&c));
        testing::on(&mut setup, &c);
        let mut b = Battle::new(setup, c);
        b.tick(&[saito_battle::input::PlayerTick::default(); 2], Default::default());

        let mut h = hud();
        h.mugshots = (0..8u8)
            .map(|i| (Tiles { pixels: vec![i + 1; 8 * Tiles::TILE] }, [0x0400 * (i as u16 + 1); 16]))
            .collect();
        h.mugshot_boxes = (0..8u8).map(|i| Tiles { pixels: vec![i + 10; 4 * Tiles::TILE] }).collect();
        let assets = saito_assets::Bundle { hud: h, ..saito_assets::Bundle::default() };
        let mut numbers = testing::asset_numbers(&b.content);
        numbers.mugshots = (0..8).collect();
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);

        let r = b.player(0).unwrap();
        let draw = |b: &Battle, state: &HudState| {
            let mut out = Vec::new();
            let mut problems = Problems::default();
            let shared = SharedGlyphs::default();
            let text = TextSink::original();
            let _ = mugshot_parts(b, &assets.hud, &graphics, state, r, (0, Seat::alone(0), None), (&shared, &text), &mut out, &mut problems);
            (out[0].tiles.pixels[0], out[1].tiles.pixels[0])
        };

        let cases = [
            ("base", (false, false, false), 1u8, 10u8, 5u8, 14u8),
            ("hub-gold", (true, false, false), 2, 11, 6, 15),
            ("hub-colonel", (false, true, false), 3, 12, 7, 16),
            ("sol-cross", (false, false, true), 4, 13, 8, 17),
        ];

        for (label, (v1, v2, v3), norm_face, norm_box, danger_face, danger_box) in cases {
            b.looks[0].face_variant = v1;
            b.looks[0].face_variant_alt = v2;
            b.looks[0].face_variant_sol = v3;
            b.looks[0].danger = false;
            let mut state = HudState::default();
            state.tick(&b, 0);
            assert_eq!(draw(&b, &state), (norm_face, norm_box), "{label} normal face+box");

            // Flipping `looks.danger` shows the Danger face & box immediately and never blinks back.
            b.looks[0].danger = true;
            assert_eq!(draw(&b, &state), (danger_face, danger_box), "{label} immediate danger before tick");
            for tick in 0..8 {
                state.tick(&b, 0);
                assert_eq!(draw(&b, &state), (danger_face, danger_box), "{label} danger tick {tick}");
            }
        }
    }

    #[test]
    fn danger_hud_renders_team_navi_ds_art_and_gba_fallback() {
        use saito_assets::{NAVI_MUGSHOTS, NaviDangerFace, NaviMugshot};
        use saito_battle::content::MugshotId;

        let mut c = testing::build();
        let partner = c.navi_by_key(testing::LINK_NAVI);
        c.defs.navis[partner.index()].record.mugshot = Some(MugshotId(0));

        let c = std::sync::Arc::new(c);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&c));
        testing::on(&mut setup, &c);
        let mut b = Battle::new(setup, c);
        b.tick(&[saito_battle::input::PlayerTick::default(); 2], Default::default());

        // Put the Team Navi live on side 0.
        b.stats[0].navi = partner;
        b.stats[0].form = b.content.base_form_for(partner);
        b.looks[0].danger = true;

        let normal_pal: Palette = [
            0x0000,
            saito_assets::bgr555([0x20, 0x60, 0xE0]),
            saito_assets::bgr555([0xE0, 0xE0, 0xE0]),
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let ds_danger_pal: Palette = [0x0000, 0x7B9F, 0x66FF, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

        let mut h_fallback = hud();
        h_fallback.navi_mugshots = vec![NaviMugshot {
            tiles: Tiles { pixels: vec![3; 8 * Tiles::TILE] },
            palettes: [normal_pal, [0x03E0; 16]],
        }];
        h_fallback.navi_box = Tiles { pixels: vec![4; 4 * Tiles::TILE] };

        let mut h_ds = h_fallback.clone();
        h_ds.navi_danger_mugshots = vec![Some(NaviDangerFace {
            tiles: Tiles { pixels: vec![9; 8 * Tiles::TILE] },
            box_tiles: Tiles { pixels: vec![11; 4 * Tiles::TILE] },
            palette: ds_danger_pal,
        })];

        let mut numbers = testing::asset_numbers(&b.content);
        numbers.mugshots = vec![NAVI_MUGSHOTS];
        let r = b.player(0).unwrap();

        // 1. DS art path: draws DS danger face tiles (9), DS danger box (11), and DS danger palette.
        let assets_ds = saito_assets::Bundle { hud: h_ds, ..saito_assets::Bundle::default() };
        let gfx_ds = crate::graphics::Graphics::of(&assets_ds).with_numbers(&numbers);
        let mut out = Vec::new();
        let mut problems = Problems::default();
        let shared = SharedGlyphs::default();
        let text = TextSink::original();
        let _ = mugshot_parts(&b, &assets_ds.hud, &gfx_ds, &HudState::default(), r, (0, Seat::alone(0), None), (&shared, &text), &mut out, &mut problems);
        assert_eq!(out[0].tiles.pixels[0], 9, "DS danger face tiles");
        assert_eq!(out[0].palette, ds_danger_pal, "DS danger palette");
        assert_eq!(out[1].tiles.pixels[0], 11, "DS danger box tiles");

        // 2. GBA fallback path: draws normal tiles (3) and navi_box (4) with a crimson-tinted palette != normal_pal.
        let assets_fb = saito_assets::Bundle { hud: h_fallback, ..saito_assets::Bundle::default() };
        let gfx_fb = crate::graphics::Graphics::of(&assets_fb).with_numbers(&numbers);
        let mut out = Vec::new();
        let _ = mugshot_parts(&b, &assets_fb.hud, &gfx_fb, &HudState::default(), r, (0, Seat::alone(0), None), (&shared, &text), &mut out, &mut problems);
        assert_eq!(out[0].tiles.pixels[0], 3, "GBA fallback uses normal Team Navi tiles");
        assert_eq!(out[1].tiles.pixels[0], 4, "GBA fallback uses normal navi_box");
        assert_ne!(out[0].palette, normal_pal, "GBA fallback tints palette red for Danger");
        let tinted_r = out[0].palette[1] & 31;
        let tinted_g = (out[0].palette[1] >> 5) & 31;
        assert!(tinted_r > tinted_g, "Danger fallback tint must be strongly red-shifted (r={tinted_r}, g={tinted_g})");
    }

    /// S-137: In dual-view (`Consoles::Both`), the round-end result banner is drawn once
    /// in the center of the screen from the left (primary) player's perspective, rather than
    /// drawing two side-by-side result banners that collide in the middle.
    #[test]
    fn dual_view_draws_only_left_result_banner_centered() {
        let mut b = battle();
        b.round.mode = mode::FIGHTING;
        b.fight.state = fight::WIN;
        b.round.winner = b.setup.local_side;
        let win_id = b.result_banner(b.setup.local_side, true);
        let lose_id = b.result_banner(b.setup.local_side ^ 1, false);
        assert_ne!(win_id, lose_id, "left and right players have distinct win/lose banners");
        assert!(b.start_banner(win_id));

        let seats = Seat::of(crate::seat::Consoles::Both, &b);
        assert_eq!(seats.len(), 2);
        let (left, right) = (seats[0], seats[1]);
        assert_eq!((left.at, left.shows), (At::Left, Shows::Own));
        assert_eq!((right.at, right.shows), (At::Right, Shows::Own));

        // Left draws its own result banner; right draws none.
        assert_eq!(banner_of(&b, left), Some(win_id));
        assert_eq!(banner_of(&b, right), None);

        // Build a simple banner layout at x = 40 (centered on the 240px screen) and verify
        // `draw` keeps it centered at x = 40 without shifting it into the left half.
        let mut pixels = vec![0u8; 40 * Tiles::TILE];
        for g in 0..16 {
            pixels[(2 * g) * Tiles::TILE..((2 * g) + 1) * Tiles::TILE].fill(1);
        }
        let mut h = hud();
        h.tiles = Tiles { pixels: vec![1; 4 * Tiles::TILE] };
        let numbers = testing::asset_numbers(&b.content);
        let win_num = numbers.number(saito_content_api::AssetKind::Banner, win_id.0).unwrap() as usize;
        let win_idx = win_num / 4;
        if h.banners.len() <= win_idx {
            h.banners.resize_with(win_idx + 1, BannerLayout::default);
        }
        h.banners[win_idx] = BannerLayout { x: 40, y: 64, kind: 0, glyphs: Tiles { pixels }, number_at: None, bar: None, logo: None };
        let assets = saito_assets::Bundle { hud: h, ..saito_assets::Bundle::default() };
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);

        let draw_seat = |seat: Seat| -> Vec<(i32, i32)> {
            let (mut layer, mut scratch) = (Layer::new(1, 3), Layer::new(1, 3));
            let mut list = SpriteList::default();
            let mut text = TextSink::original();
            let mut problems = Problems::default();
            let state = HudState::default();
            let shared = shared_glyphs(&b, &assets, &graphics, &state, seat, &text, &mut problems);
            let view = crate::render::Renderer::view(&b);
            draw(&b, &assets, &graphics, &state, &shared, (seat, &view, None, 0), false, Smooth::default(), (&mut layer, &mut scratch), &mut list, &mut text, &mut problems);
            list.into_parts().into_iter().map(|p| (p.x, p.y)).collect()
        };

        let left_parts = draw_seat(left);
        let banner_xs: Vec<i32> = left_parts.iter().filter(|&&(_, y)| y == 64).map(|&(x, _)| x).collect();
        assert!(!banner_xs.is_empty(), "left seat must draw the result banner");
        assert_eq!(banner_xs.iter().copied().min(), Some(40), "result banner must stay centered at layout.x");

        let right_parts = draw_seat(right);
        assert!(right_parts.iter().all(|&(_, y)| y != 64), "right seat must not draw a second result banner");
    }

    #[test]
    fn navi_hp_dy_offsets_player_hp_number() {
        let mut b = battle();
        b.tick(&[saito_battle::input::PlayerTick::default(); 2], Default::default());
        let p1 = b.player(1).expect("opponent navi");
        b.show_hp(p1, 0, 0, false, Some(0));

        let mut state = HudState::default();
        state.tick(&b, 0);

        let draw_y = |navi_hp_dy: i8, position: crate::render::OpponentHpPosition| -> i32 {
            let mut h = hud();
            h.layout.navi_hp_dy = navi_hp_dy;
            h.enemy_digits = std::array::from_fn(|_| Tiles { pixels: vec![1; 20 * Tiles::TILE] });
            let assets = saito_assets::Bundle { hud: h, ..saito_assets::Bundle::default() };
            let numbers = testing::asset_numbers(&b.content);
            let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);
            let seat = Seat::of(crate::seat::Consoles::One, &b)[0];
            let (mut layer, mut scratch) = (Layer::new(1, 3), Layer::new(1, 3));
            let mut list = SpriteList::default();
            let enhancements = crate::render::Enhancements { opponent_hp_position: position, ..crate::render::Enhancements::NONE };
            let mut text = TextSink::new(enhancements, None);
            let mut problems = Problems::default();
            let shared = shared_glyphs(&b, &assets, &graphics, &state, seat, &text, &mut problems);
            let view = crate::render::Renderer::view(&b);
            draw(&b, &assets, &graphics, &state, &shared, (seat, &view, None, 0), false, Smooth::default(), (&mut layer, &mut scratch), &mut list, &mut text, &mut problems);
            list.into_parts().into_iter().next().expect("opponent HP digit").y
        };

        let below = draw_y(0, crate::render::OpponentHpPosition::Original);
        let above = draw_y(-50, crate::render::OpponentHpPosition::Original);
        assert_eq!(above, below - 50, "Original respects per-game navi_hp_dy (-50 in EXE3 vs 0 in EXE4-6)");
        assert_eq!(draw_y(0, crate::render::OpponentHpPosition::Above), above, "Above forces EXE4-6 opponent HP above head");
        assert_eq!(draw_y(-50, crate::render::OpponentHpPosition::Above), above, "Above keeps EXE3 opponent HP above head");
        assert_eq!(draw_y(-50, crate::render::OpponentHpPosition::Below), below, "Below forces EXE3 opponent HP below feet");
        assert_eq!(draw_y(0, crate::render::OpponentHpPosition::Below), below, "Below keeps EXE4-6 opponent HP below feet");
    }

    #[test]
    fn turn_start_banner_uses_role_for_turn_number_and_supports_variable_glyph_counts() {
        let mut b = battle();
        b.round.round = 0;
        b.round.turn = 7;
        let turn_id = b.roles().banner(saito_battle::content::BannerRole::TurnStart);
        let round_id = b.roles().banner(saito_battle::content::BannerRole::RoundStart);
        // Even with a non-0x0C numeric ID, BannerRole::TurnStart selects `b.round.turn`.
        assert_eq!(banner_number(&b, turn_id, 0x03), 7);
        assert_eq!(banner_number(&b, round_id, 0x30), 0);

        // A 21-glyph banner (e.g., JP EXE3 HIT DAMAGE JUDGE!) emits all 21 glyph parts instead of truncating at 20.
        let layout = BannerLayout {
            x: 36,
            y: 16,
            kind: 4,
            glyphs: Tiles { pixels: vec![1; 42 * Tiles::TILE] },
            number_at: None,
            bar: None,
            logo: None,
        };
        let h = hud();
        let mut parts = Vec::new();
        banner_parts(&b, &b.banner, &h, "white", &layout, turn_id, 0x10, false, &mut parts);
        assert_eq!(parts.len(), 21);
        assert_eq!(parts.last().unwrap().x, 36 + 20 * 8);
    }

    #[test]
    fn timer_uses_banner_digits_draws_centered_countdown_at_top() {
        let mut h = hud();
        h.banner_digits = Tiles { pixels: vec![1; 22 * Tiles::TILE] };
        let mut problems = Problems::default();

        // Single digit ("9"): centered at x = 0x74 (116), y = 8.
        let mut list = SpriteList::default();
        let mut text = TextSink::original();
        draw_timer_digits(&h, "white", 9, &mut list, &mut text, &mut problems);
        let parts: Vec<_> = list.into_parts().into_iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(parts, vec![(0x74, 8)]);

        // Two digits ("10"): x = 0x70 (112) and x = 0x78 (120), y = 8.
        let mut list = SpriteList::default();
        draw_timer_digits(&h, "white", 10, &mut list, &mut text, &mut problems);
        let parts: Vec<_> = list.into_parts().into_iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(parts, vec![(0x70, 8), (0x78, 8)]);
    }

    #[test]
    fn hud_version_selects_black_palette_and_pointed_bar_svg() {
        let mut h = hud();
        h.banner_palette = [1; 16];
        h.versioned = saito_assets::Versioned {
            base_version: "white".into(),
            base: saito_assets::HudVersion::default(),
            versions: vec![(
                "blue".into(),
                saito_assets::HudVersion {
                    banner_palette: Some([2; 16]),
                    hp_palettes: vec![[3; 16]],
                    gauge_palette: Some([4; 16]),
                    banner_caps: None,
                    pointed_banner_bar: true,
                },
            )],
        };
        assert_eq!(hud_banner_palette(&h, "white"), [1; 16]);
        assert_eq!(hud_banner_palette(&h, "blue"), [2; 16]);
        assert_eq!(*hud_hp_palette(&h, "blue", 0), [3; 16]);
        assert_eq!(*hud_gauge_palette(&h, "blue"), [4; 16]);
        let bar = pointed_banner_bar(136).expect("pointed banner bar SVG parses");
        assert_eq!(bar.size, [136, 16]);
        assert_eq!(bar.colors, vec![(0, 3), (0, 5), (0, 4)]);
    }

    #[test]
    fn defensive_marks_flush_left_without_emotion_window() {
        for (emotion_enabled, expected_x) in [(false, 0usize), (true, 6 * 8)] {
            let mut c = testing::build();
            c.rules_mut().emotion.enabled = emotion_enabled;
            let c = std::sync::Arc::new(c);
            let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::stats(100));
            setup.content = c.hash();
            let mut b = Battle::new(setup, c);
            b.round.mode = mode::FIGHTING;
            b.fight.state = fight::FIGHTING;
            b.linked[0].chip = Some(saito_content_api::ChipHandle(1));

            let mut h = hud();
            h.hp_palettes[0] = [0, 0x7FFF, 0x1084, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            let numbers = testing::asset_numbers(&b.content);
            let assets = saito_assets::Bundle { hud: h, ..saito_assets::Bundle::default() };
            let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);
            let state = HudState::default();
            let seat = Seat::alone(0);
            let mut layer = Layer::new(1, 3);
            let mut scratch = Layer::new(1, 3);
            let mut list = SpriteList::default();
            let mut text = TextSink::original();
            let mut problems = Problems::default();
            let shared = shared_glyphs(&b, &assets, &graphics, &state, seat, &text, &mut problems);
            let view = crate::render::Renderer::view(&b);
            draw(
                &b,
                &assets,
                &graphics,
                &state,
                &shared,
                (seat, &view, None, 0),
                false,
                Smooth::default(),
                (&mut layer, &mut scratch),
                &mut list,
                &mut text,
                &mut problems,
            );
            let row = 16 * crate::compose::WIDTH;
            assert_eq!(
                layer.pixels[row + expected_x],
                0x7FFF,
                "emotion_enabled={emotion_enabled}: local ???? must draw at x={expected_x}"
            );
            let other_x = if expected_x == 0 { 6 * 8 } else { 0 };
            assert_eq!(
                layer.pixels[row + other_x],
                0x8000,
                "emotion_enabled={emotion_enabled}: local ???? must NOT draw at x={other_x}"
            );
        }
    }

    #[test]
    fn oss_remaining_turns_aligns_with_hp_box() {
        let mut c = testing::build();
        c.rules_mut().flow.max_mode_turn = Some(16);
        let c = std::sync::Arc::new(c);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::stats(1000));
        setup.content = c.hash();
        let mut b = Battle::new(setup, c);
        let no_buttons = [saito_battle::input::PlayerTick::default(); 2];
        for _ in 0..600 {
            if b.round.mode == mode::CUSTOM && b.custom.sides[0].in_custom && crate::custom::hud_shift(&b, None, 0) > 0 {
                break;
            }
            b.tick(&no_buttons, Default::default());
        }
        assert!(custom_open(&b, 0));
        b.round.turn = 1; // 15 turns remaining

        let mut h = hud();
        h.hp_palettes[0] = [0, 0x7FFF, 0x1084, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let mut custom = saito_assets::CustomScreen::default();
        // Distinct non-zero nibble per tile (1..=15) so we can verify both alignment and digits.
        let mut pixels = vec![0u8; 18 * Tiles::TILE];
        for t in 0..18usize {
            let color = ((t % 15) + 1) as u8;
            pixels[t * Tiles::TILE..(t + 1) * Tiles::TILE].fill(color);
        }
        custom.remaining_turns = Tiles { pixels };
        let mut frame_pal = [0u16; 16];
        for (i, slot) in frame_pal.iter_mut().enumerate().skip(1) {
            *slot = 0x0400 + i as u16;
        }
        custom.frame_palettes = vec![frame_pal];

        let numbers = testing::asset_numbers(&b.content);
        let assets = saito_assets::Bundle { hud: h, custom, ..saito_assets::Bundle::default() };
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);
        let state = HudState::default();
        let seat = Seat::alone(0);
        let mut layer = Layer::new(1, 3);
        let mut scratch = Layer::new(1, 3);
        let mut list = SpriteList::default();
        let mut text = TextSink::original();
        let mut problems = Problems::default();
        let shared = shared_glyphs(&b, &assets, &graphics, &state, seat, &text, &mut problems);
        let view = crate::render::Renderer::view(&b);
        let shift = crate::custom::hud_shift_for(&b, None, 0, 0, &assets.custom, layer.height) as usize;
        draw(
            &b,
            &assets,
            &graphics,
            &state,
            &shared,
            (seat, &view, None, 0),
            false,
            Smooth::default(),
            (&mut layer, &mut scratch),
            &mut list,
            &mut text,
            &mut problems,
        );
        let row = 16 * crate::compose::WIDTH;
        // Tile 0 ("あ") aligns flush with the HP box left edge at `shift`.
        assert_eq!(layer.pixels[row + shift], frame_pal[1]);
        // Column 2 = tens digit '1' (tile 9 -> color 10), column 3 = ones digit '5' (tile 13 -> color 14).
        assert_eq!(layer.pixels[row + shift + 16], frame_pal[10]);
        assert_eq!(layer.pixels[row + shift + 24], frame_pal[14]);
        // Column 7 (tile 7 -> color 8) ends at shift + 56..64; shift + 64 must remain clear.
        assert_eq!(layer.pixels[row + shift + 56], frame_pal[8]);
        assert_eq!(layer.pixels[row + shift + 64], 0x8000);

        // A DS window is taller than the field and is composited separately
        // at presentation time. Both opaque panels overlap the centered strip.
        use crate::compose::{Size, to_rgb};
        use crate::render::{Enhancements, Renderer};
        for _ in 0..60 {
            b.tick(&no_buttons, Default::default());
        }
        let mut assets = assets;
        assets.custom.window_tiles = Tiles { pixels: vec![15; Tiles::TILE] };
        assets.custom.window_maps = vec![vec![saito_assets::MapEntry { tile: 1, palette: 9, ..Default::default() }; 15 * 22]];
        let mut renderer = Renderer::new(std::sync::Arc::new(assets));
        renderer.consoles = crate::seat::Consoles::Both;
        renderer.set_enhancements(Enhancements { fill: true, ..Enhancements::NONE }, None);
        for size in [Size::ORIGINAL, Size::new(288, 480), Size::new(400, 176)] {
            renderer.size = size;
            let frame = renderer.render(&b, [None; 2]);
            assert_eq!(frame.custom_panels.len(), 2);
            let mut output = vec![0; size.width * size.height];
            crate::present::present(&frame, None, &mut output, size.width, size.height);
            let center = 16 * size.width + size.width / 2;
            for (col, color) in [1, 2, 10, 14, 5, 6, 7, 8].into_iter().enumerate() {
                let x = center - 32 + col * 8;
                assert_eq!(&output[x..x + 8], &[to_rgb(frame_pal[color]); 8], "{size:?}, column {col}");
            }
        }
    }

    /// S-351: On Fill Screen, opponent HP numbers and stacked chip icons must not
    /// appear in the extended margins when a combatant is parked off-screen
    /// (e.g. ToadMan at panel (0, 0) -> projected x = -20).
    #[test]
    fn fill_screen_hides_hp_number_and_chip_icons_for_offscreen_parked_combatant() {
        let mut b = battle();
        b.tick(&[saito_battle::input::PlayerTick::default(); 2], Default::default());
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        b.show_hp(p1, 0, 0, false, Some(0));
        // Park both combatants at panel (0, 0): projected (-20, 60), which is within
        // GBA's `on_screen` margin (-32..272) but outside the original 240x160 screen.
        let offscreen = saito_battle::object::Vec3::px(-140, -20, 0);
        b.objects.get_mut(p0).pos = offscreen;
        b.objects.get_mut(p1).pos = offscreen;
        b.objects.get_mut(p0).chips_held = 1;
        b.hands[0].ids[0] = Some(ChipHandle(0));
        b.hands[0].cursor = 0;

        let mut h = hud();
        h.enemy_digits = std::array::from_fn(|_| Tiles { pixels: vec![1; 20 * Tiles::TILE] });
        h.hidden_icon = Tiles { pixels: vec![1; 4 * Tiles::TILE] };
        let numbers = testing::asset_numbers(&b.content);
        let assets = saito_assets::Bundle { hud: h, ..saito_assets::Bundle::default() };
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);

        let mut state = HudState::default();
        state.tick(&b, 0);
        let seat = Seat::alone(0);
        let view = crate::render::Renderer::view(&b);

        let run = |b: &Battle, size: crate::compose::Size| {
            let mut layer = Layer::new(1, 3);
            let mut scratch = Layer::new(1, 3);
            layer.set_size(size);
            scratch.set_size(size);
            let mut list = SpriteList::default();
            let mut text = TextSink::original();
            let mut problems = Problems::default();
            let shared = shared_glyphs(b, &assets, &graphics, &state, seat, &text, &mut problems);
            draw(
                b,
                &assets,
                &graphics,
                &state,
                &shared,
                (seat, &view, None, 0),
                false,
                Smooth::default(),
                (&mut layer, &mut scratch),
                &mut list,
                &mut text,
                &mut problems,
            );
            list.into_parts().len()
        };

        // On Fill Screen (427x160), neither p1's HP number nor p0's chip icon is queued.
        let wide_parts = run(&b, crate::compose::Size::new(427, 160));
        assert_eq!(wide_parts, 0, "off-screen parked combatant HUD sprites must stay hidden on Fill Screen");

        // Returning p1 to the battlefield makes its HP number appear again on Fill Screen.
        b.objects.get_mut(p1).pos = saito_battle::object::Vec3::px(60, 28, 0);
        let back_parts = run(&b, crate::compose::Size::new(427, 160));
        assert!(back_parts > 0, "on-field combatant HP number draws on Fill Screen");
    }

    #[test]
    fn invis_hides_opponent_hp_number_only_when_rule_enabled() {
        let count_hp_parts = |invis_hides: bool, f1_bits: u32, hidden_from_local: bool| {
            let mut b = battle();
            std::sync::Arc::make_mut(&mut b.content).rules_mut().invis_hides_from_opponent = invis_hides;
            b.tick(&[saito_battle::input::PlayerTick::default(); 2], Default::default());
            let p1 = b.player(1).expect("opponent navi");
            b.show_hp(p1, 0, 0, false, Some(0));
            let c1 = b.objects.get(p1).collision.expect("opponent collision");
            b.collision.get_mut(c1).f1 |= f1_bits;
            b.hide_from(p1, [hidden_from_local, false]);

            let mut h = hud();
            h.enemy_digits = std::array::from_fn(|_| Tiles { pixels: vec![1; 20 * Tiles::TILE] });
            let numbers = testing::asset_numbers(&b.content);
            let assets = saito_assets::Bundle { hud: h, ..saito_assets::Bundle::default() };
            let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);

            let mut state = HudState::default();
            state.tick(&b, 0);
            let seat = Seat::alone(0);
            let view = crate::render::Renderer::view(&b);
            let (mut layer, mut scratch) = (Layer::new(1, 3), Layer::new(1, 3));
            let mut list = SpriteList::default();
            let mut text = TextSink::original();
            let mut problems = Problems::default();
            let shared = shared_glyphs(&b, &assets, &graphics, &state, seat, &text, &mut problems);
            draw(
                &b,
                &assets,
                &graphics,
                &state,
                &shared,
                (seat, &view, None, 0),
                false,
                Smooth::default(),
                (&mut layer, &mut scratch),
                &mut list,
                &mut text,
                &mut problems,
            );
            list.into_parts().len()
        };

        use saito_battle::collision::f1;
        // EXE1–3 / OSS (`invis_hides_from_opponent = true`): Invis hides opponent HP number.
        assert_eq!(count_hp_parts(true, f1::INVISIBLE, true), 0, "Invis must hide opponent HP number in EXE1-3/OSS");
        // Mercy flash without Invis keeps opponent HP number even on off-blink ticks.
        assert!(count_hp_parts(true, f1::FLASHING, true) > 0, "Mercy flash alone must not hide opponent HP number");
        // EXE4–6 (`invis_hides_from_opponent = false`): Invis keeps opponent HP number.
        assert!(count_hp_parts(false, f1::INVISIBLE, true) > 0, "EXE4-6 must keep opponent HP number during Invis");
    }
}
