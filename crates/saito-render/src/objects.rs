//! Battle objects as sprites: the original's projection of 16.16 field
//! positions to the screen, its culling, and the order it hands sprite
//! parts to the hardware in.
//!
//! The game draws objects pool by pool (actors, then attacks, then
//! effects), each pool in update order (`sub_8003E18`, `sub_8004218`,
//! `sub_8004510` walk the lists `RunBattleObjectLogic` builds). Each part
//! goes into a depth bucket of a layer (`sub_3006440`, `sub_3006920`), and
//! the hardware list is read layer by layer, deepest bucket first, most
//! recent part first (`copyTo_iObjectAttr3001D70_3006814`): a part drawn
//! later, or lower on the field, ends up in front.

use crate::audit::Problems;
use crate::compose::SpritePart;
use saito_assets::{Palette, Tiles};
use saito_battle::Battle;
use saito_battle::object::sprite::Shadow;
use saito_battle::kinds::EngineKind;
use saito_battle::object::{Object, ObjectRef, Pool, flags};

/// Where the camera looks and whether the field is shown mirrored (the
/// right-hand player sees their side on the left).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct View {
    /// 16.16 camera offset (shakes move it).
    pub camera: (i32, i32, i32),
    /// The right-hand player's console's view (side 1's).
    pub mirror: bool,
    /// A fade of the objects' palettes (the custom screen's Beast Out
    /// darkens sprite palettes 0-10, the battle's objects).
    pub fade: crate::compose::Fade,
}

impl View {
    /// The side whose console's view it is (the right-hand player's is
    /// mirrored).
    pub fn side(&self) -> u8 {
        self.mirror as u8
    }
}

/// The hardware sprite limit.
pub const MAX_PARTS: usize = 128;

/// Bucket counts per layer (`byte_802FD90`, the battle's sprite layers).
const BUCKETS: [usize; 4] = [8, 4, 0xE0, 4];

/// Where parts are ordered: four layers of depth buckets. A part may carry
/// a tag (the text layer's: `TextSink::tag`), so that what it stands for
/// can be found in the hardware order afterwards.
pub struct SpriteList<'a> {
    layers: [Vec<Bucket<'a>>; 4],
    count: usize,
    /// The columns the parts queued are kept to, while set
    /// (`SpritePart::clip`: a console's part of a screen of both).
    pub clip: Option<[i16; 2]>,
    /// Where the parts queued keep to in a frame larger than the original's
    /// (`SpritePart::anchor`): the battle's objects' with the field (the
    /// default), each of the HUD's pieces' where the original draws it.
    pub anchor: crate::compose::Anchor,
}

/// A depth bucket's parts, each with its tag and its fine offset.
type Bucket<'a> = Vec<(SpritePart<'a>, Option<u32>, Fine)>;

/// How far a part's true place is from where the frame draws it, in
/// 16.16 pixels right and down: the part of a pixel the battle projection
/// rounds off (`project`), which the smooth motion draws
/// (`smooth::Overlay`). (0, 0) for a part at its true place.
pub type Fine = (i32, i32);

impl Default for SpriteList<'_> {
    fn default() -> Self {
        SpriteList { layers: BUCKETS.map(|n| vec![Vec::new(); n]), count: 0, clip: None, anchor: crate::compose::Anchor::CENTER }
    }
}

impl<'a> SpriteList<'a> {
    /// Queue one sprite's parts as (layer, bucket, part). The whole group
    /// is dropped when it would pass the hardware limit; a part with a
    /// bucket out of range drops it and the rest of the group
    /// (`sub_3006920`).
    pub fn insert_group(&mut self, group: Vec<(usize, i32, SpritePart<'a>)>) {
        self.insert_placed_group(group.into_iter().map(|(layer, bucket, part)| (layer, bucket, part, (0, 0))).collect());
    }

    /// [`insert_group`](Self::insert_group), each part with its [`Fine`]
    /// offset.
    pub fn insert_placed_group(&mut self, group: Vec<(usize, i32, SpritePart<'a>, Fine)>) {
        self.insert_tagged_group(group, None);
    }

    /// Keep a drawing with its whole group, including the hardware admission check.
    pub(crate) fn insert_tagged_group(&mut self, group: Vec<(usize, i32, SpritePart<'a>, Fine)>, tag: Option<u32>) {
        self.insert_placed_group_budgeted(group.into_iter().map(|(l, b, p, f)| (l, b, p, f, false)).collect(), tag, |_, _, _| {});
    }

    /// Like [`insert_placed_group`](Self::insert_placed_group), but parts marked
    /// `extra = true` (restored only for Fill Screen margins past the GBA
    /// 240x160 culling window) do not count against `MAX_PARTS`, so restoring
    /// peripheral parts never drops the sprite itself or displaces later HUD
    /// parts. Calls `on_admit` only for parts actually accepted into the list.
    fn insert_placed_group_budgeted(
        &mut self,
        group: Vec<(usize, i32, SpritePart<'a>, Fine, bool)>,
        tag: Option<u32>,
        mut on_admit: impl FnMut(usize, i32, &SpritePart<'a>),
    ) {
        let gba_parts = group.iter().filter(|(_, _, _, _, extra)| !*extra).count();
        if gba_parts > 0 && self.count + gba_parts >= MAX_PARTS {
            return;
        }
        for (layer, bucket, part, fine, extra) in group {
            if bucket < 0 || bucket as usize >= self.layers[layer].len() {
                return;
            }
            let part = self.clipped(part);
            on_admit(layer, bucket, &part);
            self.layers[layer][bucket as usize].push((part, tag, fine));
            if !extra {
                self.count += 1;
            }
        }
    }

    /// Queue parts at a layer and depth bucket as the HUD's direct
    /// inserts do (`sub_30068E8`), in front of what the bucket holds; the
    /// first part ends up frontmost.
    pub fn insert_at(&mut self, layer: usize, bucket: usize, group: Vec<SpritePart<'a>>) {
        self.insert_tagged(layer, bucket, group, None);
    }

    /// [`insert_at`](Self::insert_at), every part tagged `tag`.
    pub fn insert_tagged(&mut self, layer: usize, bucket: usize, group: Vec<SpritePart<'a>>, tag: Option<u32>) {
        self.insert_placed(layer, bucket, group, tag, (0, 0));
    }

    /// [`insert_tagged`](Self::insert_tagged), every part `fine` off its
    /// true place ([`Fine`]).
    pub fn insert_placed(&mut self, layer: usize, bucket: usize, group: Vec<SpritePart<'a>>, tag: Option<u32>, fine: Fine) {
        for part in group.into_iter().rev() {
            if self.count >= MAX_PARTS {
                return;
            }
            let part = self.clipped(part);
            let Some(b) = self.layers[layer].get_mut(bucket) else { return };
            b.push((part, tag, fine));
            self.count += 1;
        }
    }

    /// A part kept to the columns the list keeps its parts to, and its own,
    /// and to where the list's parts keep to (preserving an explicit non-center
    /// anchor such as screen-space corner sprites).
    fn clipped(&self, part: SpritePart<'a>) -> SpritePart<'a> {
        let anchor = if part.anchor != crate::compose::Anchor::CENTER { part.anchor } else { self.anchor };
        let part = SpritePart { anchor, ..part };
        let Some([a, b]) = self.clip else { return part };
        let clip = match part.clip {
            Some([c, d]) => [a.max(c), b.min(d)],
            None => [a, b],
        };
        SpritePart { clip: Some(clip), ..part }
    }

    /// Parts in hardware order (front first).
    pub fn into_parts(self) -> Vec<SpritePart<'a>> {
        self.into_tagged_parts().0
    }

    /// Parts in hardware order (front first), and each part's tag.
    pub fn into_tagged_parts(self) -> (Vec<SpritePart<'a>>, Vec<Option<u32>>) {
        let (parts, tags, _) = self.into_placed_parts();
        (parts, tags)
    }

    /// Parts in hardware order (front first), each part's tag, and each
    /// part's [`Fine`] offset.
    pub fn into_placed_parts(self) -> (Vec<SpritePart<'a>>, Vec<Option<u32>>, Vec<Fine>) {
        let mut out = Vec::with_capacity(self.count);
        let mut tags = Vec::with_capacity(self.count);
        let mut fines = Vec::with_capacity(self.count);
        for layer in self.layers {
            for bucket in layer.into_iter().rev() {
                for (part, tag, fine) in bucket.into_iter().rev() {
                    out.push(part);
                    tags.push(tag);
                    fines.push(fine);
                }
            }
        }
        (out, tags, fines)
    }
}

const WHITE: Palette = [0x7FFF; 16];

/// A frame's sprite draw: what the frame's sprites took of its budget so
/// far, in draw order (the rules' `effects.sprite_budget`).
///
/// Before a drawn object's sprite goes to the part list, the game reserves
/// its frame's tiles in sprite VRAM and gives its palette a slot (EXE6's
/// `sub_3006028`, EXE5's 0x03006190, EXE4's 0x03005C00, called for every
/// object with its VISIBLE flag from the pools' draws, before the parts are
/// culled). The tiles: a frame another sprite reserved this frame is shared
/// (the cache `sub_30061A8` searches by the frame's tile block); else the
/// allocator, which starts each frame at 1 (`sub_80027B4`), less 0x30 plus
/// the frame's tiles must stay under the cap (`sub_3006404`), or the sprite
/// is flagged 0x10 and left out, with no palette slot taken. The palette
/// (`sub_3006108`): its 16 colors as the sprite shows them, color shader
/// and all; an equal one's slot is shared, else it takes the next, and with
/// all of them taken the sprite is flagged 0x10 and left out (its tiles
/// stay reserved). A whitened sprite is in slot 15 already
/// (`sprite_forceWhitePalette`) and takes none.
///
/// Not the game's: its cache holds 89 frames and writes past them, and a
/// count of 15 slots would give slot 15 to every later sprite; no battle's
/// caps (10 slots) reach either.
pub struct SpriteDraw<'a> {
    cap: i32,
    slots: usize,
    /// The tile allocator.
    next: i32,
    /// The frames reserved so far.
    frames: Vec<&'a Tiles>,
    /// The palette slots taken so far.
    palettes: Vec<Palette>,
    /// The objects' sprites left out (what `--objects` lists).
    left_out: Vec<String>,
}

/// What a frame's sprite draw took and left out ([`SpriteDraw`]), for
/// `--objects`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpriteDrawn {
    /// The tiles reserved, and the most a frame can reserve.
    pub tiles: u16,
    pub tile_room: u16,
    /// The palette slots taken, and the slots there are.
    pub palettes: u8,
    pub palette_slots: u8,
    /// The sprites left out, in draw order.
    pub left_out: Vec<String>,
}

/// The allocator's start and what the cap test takes off it.
const FIRST_TILE: i32 = 1;
const TILE_BASE: i32 = 0x30;

impl<'a> SpriteDraw<'a> {
    /// A frame's draw under the game's budget, in battle mode `mode`.
    pub fn new(rules: saito_battle::content::SpriteBudgetRules, mode: u8) -> SpriteDraw<'a> {
        let slots = match rules.palettes_in_battle_mode_1 {
            Some(n) if mode == 1 => n,
            _ => rules.palettes,
        };
        SpriteDraw { cap: rules.tiles as i32, slots: slots as usize, next: FIRST_TILE, frames: Vec::new(), palettes: Vec::new(), left_out: Vec::new() }
    }

    /// Whether a sprite showing the frame `tiles` in `palette` (none: a
    /// whitened sprite's, which takes no slot) is drawn: its frame's tiles
    /// reserved, then its palette's slot.
    pub fn take(&mut self, tiles: &'a Tiles, palette: Option<&Palette>) -> bool {
        if !self.frames.iter().any(|f| std::ptr::eq(*f, tiles)) {
            let n = (tiles.pixels.len() / Tiles::TILE) as i32;
            if self.next - TILE_BASE + n >= self.cap {
                return false;
            }
            self.frames.push(tiles);
            self.next += n;
        }
        let Some(palette) = palette else { return true };
        if self.palettes.contains(palette) {
            return true;
        }
        if self.palettes.len() >= self.slots {
            return false;
        }
        self.palettes.push(*palette);
        true
    }

    /// What the frame took and left out.
    pub fn drawn(self) -> SpriteDrawn {
        SpriteDrawn {
            tiles: (self.next - FIRST_TILE) as u16,
            tile_room: (self.cap + TILE_BASE - FIRST_TILE - 1).max(0) as u16,
            palettes: self.palettes.len() as u8,
            palette_slots: self.slots as u8,
            left_out: self.left_out,
        }
    }
}

/// A position projected to the screen (`sub_300638C`, the battle
/// projection): x and y are the field plane, z is height.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Projected {
    /// Screen x of the object's anchor.
    pub x: i32,
    /// Screen y of the ground under the object (also its depth).
    pub ground: i32,
    /// Screen y of the object at its height.
    pub y: i32,
}

pub fn project(pos: (i32, i32, i32), view: &View) -> Projected {
    let int = |v: i32| (v >> 16) as i16 as i32;
    let (cx, cy, cz) = (view.camera.0 >> 16, view.camera.1 >> 16, view.camera.2 >> 16);
    // (The right-hand player's console mirrors the field, not its camera:
    // a shake moves the sprites the way it moves the field layer.)
    let x = if view.mirror { -int(pos.0) } else { int(pos.0) };
    let x = (x - cx + 0x78) as i16 as i32;
    let ground = (int(pos.1) - cy + 0x50) as i16 as i32;
    let y = ground - (int(pos.2) - cz);
    Projected { x, ground, y }
}

/// B6XJ ITCM 0x01FF972C adds the sprite's pixel offsets after mirroring.
/// The original ground position still determines draw order.
fn project_sprite(pos: (i32, i32, i32), view: &View, (dx, dy): (i8, i8)) -> (Projected, i32) {
    let mut p = project(pos, view);
    let depth = p.ground;
    p.x += i32::from(dx);
    p.y += i32::from(dy);
    p.ground += i32::from(dy);
    (p, depth)
}

/// What [`project`] rounds off a position: its true place less the
/// projected one, in 16.16 pixels right and down, at its anchor (`x`, `y`)
/// and at its ground (`ground`). The projection takes the whole pixels of
/// the position and of the camera; what it leaves is their parts of a
/// pixel: an object's own (a thrown bomb's arc, 2.75 to 2.9 pixels a tick
/// across, its height a parabola) and the camera's (the custom screen's
/// slide moves it 1.5 pixels a tick; the field layer's the same:
/// `Stage::draw_field`). The right-hand player's console mirrors the
/// position, so its X's part goes the other way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FineProjected {
    pub x: i32,
    pub ground: i32,
    pub y: i32,
}

/// The part of a pixel of a 16.16 value, as `v >> 16` leaves it.
fn sub(v: i32) -> i32 {
    v & 0xFFFF
}

/// What [`project`] rounds off `pos` ([`FineProjected`]).
pub fn project_fine(pos: (i32, i32, i32), view: &View) -> FineProjected {
    let (cx, cy, cz) = view.camera;
    let x = if view.mirror { -sub(pos.0) } else { sub(pos.0) };
    let ground = sub(pos.1) - sub(cy);
    FineProjected { x: x - sub(cx), ground, y: ground - (sub(pos.2) - sub(cz)) }
}

/// What [`project_hud`] rounds off `pos`: on the right-hand player's
/// console the camera's X goes the other way.
pub fn project_hud_fine(pos: (i32, i32, i32), view: &View) -> FineProjected {
    let f = project_fine(pos, view);
    FineProjected { x: if view.mirror { f.x + 2 * sub(view.camera.0) } else { f.x }, ..f }
}

/// The HUD's projection of a position (`sub_800362C`, for the opponents' HP
/// numbers and the chip icons): the battle projection, except that the
/// right-hand player's console mirrors after the camera, so a shake moves
/// these the other way there.
pub fn project_hud(pos: (i32, i32, i32), view: &View) -> Projected {
    let p = project(pos, view);
    let cx = view.camera.0 >> 16;
    Projected { x: if view.mirror { p.x + 2 * cx } else { p.x }, ..p }
}

/// A color shader (`sprite_setColorShader`, applied by `sub_3005EF0`):
/// bit 15 clear adds the color to every palette entry, set subtracts it,
/// per channel and saturating.
pub fn shade(mut p: Palette, shader: u16) -> Palette {
    if shader == 0 {
        return p;
    }
    let ch = |c: u16, s: u32| ((c >> s) & 31) as i32;
    for c in p.iter_mut() {
        let mut out = 0u16;
        for s in [0, 5, 10] {
            let v = if shader & 0x8000 == 0 { ch(*c, s) + ch(shader, s) } else { ch(*c, s) - ch(shader, s) };
            out |= (v.clamp(0, 31) as u16) << s;
        }
        *c = out;
    }
    p
}

/// What a screen palette flash (`kinds::palette_flash`) puts on the screen
/// this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivePaletteFlash {
    /// Variant 0 (stage background palettes 0–8 only):
    /// - `Fade::White(16)` for EXE4–6 (`StrobeWhite`, `0x7FFF` on `timer & 4 == 0`).
    /// - `Fade::AddWhite(16)` / `Fade::AddWhite(24)` for EXE3 (`PulseAdd`,
    ///   `0x4210` on `timer & 4 == 0` and `0x6318` on `timer & 4 != 0`).
    Stage(crate::compose::Fade),
    /// Variant 1 (`sub_80E114C`, two-layer flash): BG palettes 0–14 and sprites.
    FullWhite,
}

impl ActivePaletteFlash {
    /// The fade this flash applies to the stage's palettes (BG 0–8).
    pub const fn stage_fade(self) -> crate::compose::Fade {
        match self {
            Self::Stage(fade) => fade,
            Self::FullWhite => crate::compose::Fade::White(16),
        }
    }
}

/// The palette flash showing this frame (`sub_80E10A4` / EXE3 EffectObj
/// 0x08), by its variant and the game's `palette_flash_style`:
/// 0 whitens the stage's palettes (background palettes 0–8), either strobing
/// `0x7FFF` / off every 4 ticks (`StrobeWhite`, EXE4–6) or pulsing saturated
/// RGB555 `+16` / `+24` continuously (`PulseAdd`, EXE3); 1 (`sub_80E114C`,
/// the FlashBomb's) whitens background palettes 0–14 and the sprites' every
/// frame. Neither shows while the battle holds it (paused, or dimmed unless
/// it keeps flashing then, as the game's rule has it:
/// `kinds::palette_flash::held`): it turns its palette transform off.
pub fn palette_flash(b: &Battle) -> Option<ActivePaletteFlash> {
    let style = *b.game_rules().effects.palette_flash_style;
    b.objects.in_order().find_map(|r| {
        let o = b.objects.get(r);
        if !is(b, o, EngineKind::PaletteFlash) || o.state == 0 {
            return None;
        }
        if saito_battle::kinds::palette_flash::held(b, r) {
            return None;
        }
        match o.params[0] {
            1 => Some(ActivePaletteFlash::FullWhite),
            _ => match style {
                saito_battle::content::PaletteFlashStyle::StrobeWhite => {
                    (o.timer & 4 == 0).then_some(ActivePaletteFlash::Stage(crate::compose::Fade::White(16)))
                }
                saito_battle::content::PaletteFlashStyle::PulseAdd => {
                    let level = if o.timer & 4 == 0 { 16 } else { 24 };
                    Some(ActivePaletteFlash::Stage(crate::compose::Fade::AddWhite(level)))
                }
            },
        }
    })
}

/// A pool's objects in the order they are drawn (the rules'
/// `effects.draw_order`): the update list's, or by slot.
fn draw_order(b: &Battle, pool: Pool) -> Vec<saito_battle::object::ObjectRef> {
    let mut refs: Vec<_> = b.objects.in_order().filter(|r| r.pool == pool).collect();
    if b.game_rules().effects.draw_order == saito_battle::content::DrawOrder::Slots {
        refs.sort_by_key(|r| r.slot);
    }
    refs
}

/// Whether `o` is of the engine's kind `kind`.
fn is(b: &Battle, o: &Object, kind: EngineKind) -> bool {
    b.content.defs.engine_kind(o.kind) == Some(kind)
}

/// A sprite as content names it, for a problem's text.
pub fn sprite_name(b: &Battle, id: saito_battle::content::SpriteId) -> String {
    crate::lookups::sprite_name(&b.content, id)
}

/// Every object as the renderer sees it, a line each: its kind, where it
/// is, its sprite with the animation and frame, and its look (what
/// `--objects` prints: the first thing to read when something isn't drawn
/// or is drawn wrong).
pub fn describe(b: &Battle, view: &View) -> Vec<String> {
    let mut lines = Vec::new();
    for pool in Pool::ALL {
        for r in b.objects.in_order().filter(|r| r.pool == pool) {
            let o = b.objects.get(r);
            let s = b.objects.sprite(r);
            let p = project((o.pos.x, o.pos.y, o.pos.z), view);
            let sprite = match s.id {
                Some(id) => format!("{} anim {} step {}{}", sprite_name(b, id), s.anim, s.steps, if s.started { "" } else { " (not started)" }),
                None => "no sprite".to_string(),
            };
            let mut notes = Vec::new();
            if !b.visible_to(r, b.setup.local_side) {
                notes.push("not visible".to_string());
            }
            if o.flags & flags::NO_SPRITE_UPDATE != 0 {
                notes.push("sprite held (not drawn)".to_string());
            }
            let l = s.look;
            notes.push(format!("palette {} shadow {:?} priority {}", l.palette, l.shadow, l.priority));
            for (on, what) in [(l.hflip, "hflip"), (l.vflip, "vflip"), (l.white, "white")] {
                if on {
                    notes.push(what.to_string());
                }
            }
            if l.color_shader != 0 {
                notes.push(format!("shader {:#06x}", l.color_shader));
            }
            if let Some(a) = l.alpha {
                notes.push(format!("alpha {a}"));
            }
            if let Some(m) = l.mosaic {
                notes.push(format!("mosaic {m}"));
            }
            if l.hidden_parts != 0 {
                notes.push(format!("hidden parts {:#010x}", l.hidden_parts));
            }
            if o.chips_held != 0 {
                let hud = b.chip_hud_for(o.alliance);
                notes.push(format!("{} chips (icons {}, window {})", o.chips_held, hud.icons, hud.window));
            }
            lines.push(format!(
                "{:?} {:2} {} side {} at ({}, {}) ground {}: {sprite}; {}",
                r.pool,
                r.slot,
                b.content.defs.kind(o.kind).key,
                o.alliance,
                p.x,
                p.y,
                p.ground,
                notes.join(", ")
            ));
        }
    }
    lines
}

/// Where object `r` is drawn: where it is, plus, for one that rides on another's sprite (`Look::attach`), the
/// place of that part in the other's frame (`sub_80030BA`'s offset, X mirrored by `r`'s facing).
fn drawn_at(b: &Battle, graphics: &crate::graphics::Graphics<'_>, r: ObjectRef) -> saito_battle::object::Vec3 {
    let o = b.objects.get(r);
    let mut pos = o.pos;
    let Some((owner, n)) = b.objects.sprite(r).look.attach else { return pos };
    let s = b.objects.sprite(owner);
    let offset = s.id.and_then(|id| graphics.sprite(id)).and_then(|sheet| {
        let frames = sheet.animations.get(s.anim as usize)?;
        let frame = frames.get(sheet.frame_index(s.anim, s.steps, s.started)).or(frames.last())?;
        sheet.part_lists.get(frame.parts as usize)?.get(n as usize).map(|p| (i32::from(p.x), i32::from(p.y)))
    });
    let (x, y) = offset.unwrap_or((0, 0));
    let dir = saito_battle::kinds::common::facing(o.alliance, o.flip);
    pos.x = pos.x.wrapping_add(x * dir * 0x1_0000);
    pos.y = pos.y.wrapping_add(y * 0x1_0000);
    pos
}

/// Queue every visible object's sprite the frame's sprite draw has room
/// for ([`SpriteDraw`]); returns what the draw took. Visible: to one of
/// `viewers` (by side: the console's own, or on a screen of both either
/// player's). What an object names that the game's graphics don't have
/// goes to `problems` (`crate::lookups`); with `lookups_only` nothing is
/// queued.
///
/// An object drawn with a sprite the caller names (`sprite:NAME`,
/// `Problems::marking`) is marked where it is drawn.
/// Resolve a sprite handle by its local asset name (handling both unqualified
/// names in unit tests and pack-prefixed names such as `"exe45:bass"`).
fn sprite_id_by_local_name(
    content: &saito_battle::content::Content,
    wanted: &str,
) -> Option<saito_battle::content::SpriteId> {
    content
        .assets
        .handle(saito_content_api::AssetKind::Sprite, wanted)
        .or_else(|| {
            content
                .assets
                .list(saito_content_api::AssetKind::Sprite)
                .iter()
                .position(|name| saito_content_api::keys::local(name) == wanted)
                .map(|i| i as u16)
        })
        .map(saito_battle::content::SpriteId)
}

/// Map EXE4.5 playable Bass's `operator/rapid/action` (ShootingBuster, BR4J
/// Action `0x8D`) onto the Boss/chip Bass sheet's (`08-19`, `"bass"`) dual-arm
/// ShootingBuster pose, fixing the original game's missing-weapon glitch where
/// playable Bass stood in animation 17 (the bare arm-weapon mount) with no gun.
///
/// Purely presentation-only: simulation stays ROM-authentic (`anim 17` -> `0`)
/// so netplay, replays, and Vulcan chip animation 17 are unaffected.
fn exe45_bass_rapid_boss_pose(
    b: &Battle,
    r: ObjectRef,
    s: &saito_battle::object::sprite::Sprite,
    game_id: Option<&str>,
) -> Option<(u8, usize)> {
    if game_id != Some("exe45") {
        return None;
    }
    let id = s.id?;
    let name = crate::graphics::name(&b.content, saito_content_api::AssetKind::Sprite, id.0)?;
    if saito_content_api::keys::local(name) != "bass-navi" {
        return None;
    }
    let actor_id = b.objects.get(r).actor?;
    let saito_battle::kinds::player::NaviAction::Content(action_handle) = b.actors.get(actor_id).navi_action else {
        return None;
    };
    if saito_content_api::keys::local(&b.content.defs.action(action_handle).key) != "operator/rapid/action" {
        return None;
    }
    let state = b.actors.action_state(actor_id)?;
    let schema = b.content.defs.schema(state.id());
    let saito_content_api::FieldValue::U16(tick) = state.get(schema, schema.index_of("tick")?) else {
        return None;
    };
    match tick {
        // Tick 0 (`s.tick == 1` after update): 1-tick raise transition before volley #1.
        1 if s.anim == 17 => Some((3, 0)),
        // Ticks 1..=64 (`s.tick == 2..=65`): 8 volleys × 8 ticks synced to Boss anim 4 (4t + 4t).
        2..=65 if s.anim == 17 => Some((4, usize::from(((tick - 2) / 4) % 2))),
        // Ticks 65..=74 (`s.tick == 66..=75`): 10-tick arm-lower recovery (5t + 5t) back into idle.
        66..=75 if s.anim == 0 => Some((5, usize::from((tick - 66) / 5))),
        _ => None,
    }
}

/// Resolve the Boss-pose `SpriteSheet` + `SpriteFrame` override for EXE4.5
/// playable Bass (`bass-navi`) and his worn cape (`bass-cape`) during
/// `operator/rapid/action`. Returns `(sheet, frame, skip_part0)`.
#[allow(clippy::too_many_arguments)]
fn exe45_bass_rapid_sprite_override<'a>(
    b: &Battle,
    graphics: &crate::graphics::Graphics<'a>,
    bass_sheet_id: Option<saito_battle::content::SpriteId>,
    r: ObjectRef,
    o: &Object,
    s: &saito_battle::object::sprite::Sprite,
    id: saito_battle::content::SpriteId,
    game_id: Option<&str>,
) -> Option<(&'a saito_assets::SpriteSheet, &'a saito_assets::SpriteFrame, bool)> {
    const BOSS_CAPE_ANIM_OFFSET: usize = 0x0E;
    let boss_sheet = graphics.sprite(bass_sheet_id?)?;
    if let Some((boss_anim, frame_idx)) = exe45_bass_rapid_boss_pose(b, r, s, game_id) {
        let frame = boss_sheet.animations.get(boss_anim as usize)?.get(frame_idx)?;
        return Some((boss_sheet, frame, false));
    }
    let name = crate::graphics::name(&b.content, saito_content_api::AssetKind::Sprite, id.0)?;
    if saito_content_api::keys::local(name) != "bass-cape" {
        return None;
    }
    let owner_ref = o.related[0]?;
    if b.objects.get(owner_ref).related[1] != Some(r) {
        return None;
    }
    let (boss_anim, frame_idx) = exe45_bass_rapid_boss_pose(b, owner_ref, b.objects.sprite(owner_ref), game_id)?;
    let frame = boss_sheet.animations.get(boss_anim as usize + BOSS_CAPE_ANIM_OFFSET)?.get(frame_idx)?;
    // Skip part 0 on 08-19 cape anims (17..=19): it is a blank dummy shadow slot.
    Some((boss_sheet, frame, true))
}

/// Align playable Bass's ShootingBuster muzzle sparks (`hit-sparks` anim 8,
/// originally centered at `+26x, +40z` with `0x1F` ±16px jitter for anim 17)
/// onto Boss Bass's dual gauntlets (`+20x, +36z`, tightening the jitter to
/// EXE5/6's `0x0F` ±8px spread so sparks stay on his hands instead of floating
/// down to his knees or onto his chest).
fn exe45_bass_rapid_muzzle_shift(
    b: &Battle,
    o: &Object,
    s: &saito_battle::object::sprite::Sprite,
    id: saito_battle::content::SpriteId,
    pos: saito_battle::object::Vec3,
    game_id: Option<&str>,
) -> saito_battle::object::Vec3 {
    if game_id != Some("exe45") || s.anim != 8 || !matches!(o.vars, saito_battle::kinds::Vars::Effect(_)) {
        return pos;
    }
    let Some(name) = crate::graphics::name(&b.content, saito_content_api::AssetKind::Sprite, id.0) else {
        return pos;
    };
    if saito_content_api::keys::local(name) != "hit-sparks" {
        return pos;
    }
    let side = o.params[1] & 1;
    let Some(owner_ref) = b.player(side) else { return pos };
    if exe45_bass_rapid_boss_pose(b, owner_ref, b.objects.sprite(owner_ref), game_id).is_none() {
        return pos;
    }
    let owner = b.objects.get(owner_ref);
    if pos.y != owner.pos.y {
        return pos;
    }
    let facing = saito_battle::kinds::common::facing(owner.alliance, owner.flip);
    let dx_px = pos.x.wrapping_sub(owner.pos.x) >> 16;
    let dz_px = pos.z.wrapping_sub(owner.pos.z) >> 16;
    let jx = dx_px - 26 * facing;
    let jz = dz_px - 40;
    if jx.abs() <= 16 && jz.abs() <= 16 {
        saito_battle::object::Vec3 {
            x: owner.pos.x.wrapping_add((20 * facing + jx / 2) << 16),
            y: pos.y,
            z: owner.pos.z.wrapping_add((36 + jz / 2) << 16),
        }
    } else {
        pos
    }
}

/// Fill Screen mirror-closure completion for EXE4 / EXE4.5 Boss Bass's
/// Darkness Overload / Dark Overload blast (`"bass"` sheet `08-19`, anim `35` /
/// `0x23`), spawned at screen center `x = 120` and authored in the original ROM
/// with its outer arc cut flat at `x = +120` (the 240px GBA screen edge).
///
/// On frames wider than 240px, mirrors the sprite's inner arc across its visual
/// center (`x = 100` for full frames, `x = 104` for the small open/close frames)
/// and clips the mirrored cap strictly outside the cut seam so `[0..240]` stays
/// pixel-identical to the original hardware while the energy sphere closes
/// cleanly in Fill Screen margins.
#[allow(clippy::too_many_arguments)]
fn push_bass_overload_widescreen_cap<'a>(
    group: &mut Vec<(usize, i32, SpritePart<'a>, Fine, bool)>,
    parts: &[saito_assets::SpritePart],
    tiles: &'a saito_assets::Tiles,
    palette: saito_assets::Palette,
    look: &saito_battle::object::sprite::Look,
    p: Projected,
    fine: FineProjected,
    hflip: bool,
    vflip: bool,
    depth: i32,
    by_priority: bool,
    size: crate::compose::Size,
) {
    if size.width <= crate::compose::WIDTH || parts.is_empty() {
        return;
    }
    let min_x = parts.iter().take(32).map(|part| i32::from(part.x)).min().unwrap_or(0);
    let max_x = parts.iter().take(32).map(|part| i32::from(part.x) + i32::from(part.width)).max().unwrap_or(0);
    if max_x != 120 || min_x < 40 {
        return;
    }
    // Small open/close frames (`x = 80..120`) peak at `x = 104`; full blast
    // frames (`x = 40..120`) peak at `x = 100` (col 6 center `120 + 100 = 220`).
    let axis_x = if min_x >= 72 { 104 } else { 100 };
    let origin_x = size.columns_left();
    let frame_w = size.width as i32;
    let clip = if hflip {
        let seam = (origin_x + p.x - max_x).clamp(0, frame_w);
        if seam <= 0 {
            return;
        }
        [0i16, seam as i16]
    } else {
        let seam = (origin_x + p.x + max_x).clamp(0, frame_w);
        if seam >= frame_w {
            return;
        }
        [seam as i16, frame_w as i16]
    };
    let (min_fx, max_fx) = (i32::from(clip[0]) - origin_x, i32::from(clip[1]) - origin_x);
    let oy = size.rows_above();
    let (min_fy, max_fy) = (-oy, size.height as i32 - oy);
    for (i, part) in parts.iter().take(32).enumerate() {
        if look.hidden_parts & (0x8000_0000 >> i) != 0 {
            continue;
        }
        let (w, h) = (i32::from(part.width), i32::from(part.height));
        let mx = 2 * axis_x - i32::from(part.x) - w;
        if mx + w <= max_x {
            continue;
        }
        let dx = if hflip { -mx - w } else { mx };
        let dy = if vflip { -i32::from(part.y) - h } else { i32::from(part.y) };
        let (ax, ay) = (p.x + dx, p.y + dy);
        if ax + w <= min_fx || ax >= max_fx || ay + h <= min_fy || ay >= max_fy {
            continue;
        }
        let sprite = SpritePart {
            x: ax,
            y: ay,
            width: part.width,
            height: part.height,
            tiles,
            first_tile: part.tile as usize,
            hflip: (!part.hflip) ^ hflip,
            vflip: part.vflip ^ vflip,
            palette,
            priority: look.priority,
            alpha: look.alpha,
            mosaic: look.mosaic,
            vscale: None,
            affine: None,
            fade: None,
            clip: Some(clip),
            anchor: crate::compose::Anchor::CENTER,
        };
        let bias = match (by_priority, i == 0) {
            (false, _) => 0,
            (true, true) => i32::from(look.priority),
            (true, false) => 2,
        };
        group.push((2, depth + 0x40 + bias, sprite, (fine.x, fine.y), true));
    }
}

/// When `sync_dark_buster_arm` is enabled in EXE5, resolve the owning MegaMan's
/// current body palette for `buster-arm` attachments (Normal, Bass Cross, Sol
/// Cross) whenever his karma/emotion palette is non-default (`% 5` in `2..=4`),
/// matching EXE4's synchronized light/dark buster coloring.
fn synced_buster_arm_palette<'a>(
    b: &Battle,
    graphics: &crate::graphics::Graphics<'a>,
    view: &View,
    o: &saito_battle::object::Object,
    s: &saito_battle::object::sprite::Sprite,
    id: saito_battle::content::SpriteId,
    game_id: Option<&str>,
) -> Option<Palette> {
    if !game_id.is_none_or(|g| g == "exe5") {
        return None;
    }
    if !matches!(s.anim, 0 | 13 | 14) {
        return None;
    }
    if crate::graphics::name(&b.content, saito_content_api::AssetKind::Sprite, id.0) != Some("buster-arm") {
        return None;
    }
    let owner_ref = o.related[0]?;
    let owner_sprite = b.objects.sprite(owner_ref);
    let owner_id = owner_sprite.id?;
    let owner_name = crate::graphics::name(&b.content, saito_content_api::AssetKind::Sprite, owner_id.0)?;
    if owner_name != "megaman" && owner_name != "solcross-megaman" {
        return None;
    }
    let owner_sheet = graphics.sprite(owner_id)?;
    let owner_frames = owner_sheet.animations.get(owner_sprite.anim as usize)?;
    let owner_frame = owner_frames
        .get(owner_sheet.frame_index(owner_sprite.anim, owner_sprite.steps, owner_sprite.started))
        .or(owner_frames.last())?;
    let owner_set = owner_sheet.palette_sets.get(owner_frame.palette_set as usize)?;
    let owner_look = b.look_for(owner_ref, view.side());
    let owner_first_palette = owner_look.part_palette.map_or(0, |at| {
        owner_sheet
            .animations
            .get(at.anim as usize)
            .and_then(|frames| frames.get(owner_sheet.frame_index(at.anim, at.steps, at.started)).or(frames.last()))
            .and_then(|f| owner_sheet.part_lists.get(f.parts as usize))
            .and_then(|parts| parts.first())
            .map_or(0, |p| p.palette)
    });
    let owner_palette_index = owner_look.palette.wrapping_add(owner_first_palette) as usize;
    // EXE5 MegaMan / FCR / SolCross palettes are grouped in 5-entry rows:
    // +0 normal, +1 no_charge, +2 dark (evil), +3 half-dark, +4 full-synchro/max-light.
    if !matches!(owner_palette_index % 5, 2 | 3 | 4) {
        return None;
    }
    owner_set.get(owner_palette_index).copied()
}

/// When `classic_deletion_firework` is enabled in EXE1 or OSS, present
/// `deletion-orb` objects as Classic Mega Man straight-radial bursting orbs
/// (synchronized 1-tick blink, fixed 8-way directions without spiraling) instead
/// of the original ROM's spiraling checkerboard firework.
///
/// Purely presentation-only: simulation always runs the ROM-authentic spiral
/// and stores spawn origin in `o.vel`, initial direction (`0..7`) in `o.action`,
/// and 1-based tick count in `o.timer`.
fn classic_deletion_orb_override(
    b: &Battle,
    o: &Object,
    s: &saito_battle::object::sprite::Sprite,
) -> Option<(bool, saito_battle::object::Vec3)> {
    let id = s.id?;
    if crate::graphics::name(&b.content, saito_content_api::AssetKind::Sprite, id.0) != Some("deletion-orb") {
        return None;
    }
    if o.timer == 0 {
        return None;
    }
    // Initial 8-way directions matching Eff[0x0D] angles 0x00, 0x20, ..., 0xE0
    // (sin(angle) for X, -cos(angle) for Z) without the +1/tick spiral increment.
    const SIN8: [i32; 8] = [0, 181, 256, 181, 0, -181, -256, -181];
    const NEG_COS8: [i32; 8] = [-256, -181, 0, 181, 256, 181, 0, -181];
    let dir = (o.action as usize) % 8;
    let radius = i32::from(o.timer - 1) * 0x240;
    let dx = ((SIN8[dir] * radius) >> 8) << 8;
    let dz = ((NEG_COS8[dir] * radius) >> 8) << 8;
    let pos = saito_battle::object::Vec3 {
        x: o.vel.x.wrapping_add(dx),
        y: o.vel.y,
        z: o.vel.z.wrapping_add(dz),
    };
    let c_px = pos.x >> 16;
    let c_py = (pos.y >> 16) - (pos.z >> 16);
    let in_view = (-184..=184).contains(&c_px) && (-112..=112).contains(&c_py);
    let visible = in_view && (o.timer % 2) == 1;
    Some((visible, pos))
}

// EXE1 and OSS store two banks of four body palettes. Scripts can already
// select a bank by alliance (e.g. IronBody). Rebase it for the viewing console
// while retaining the status offset, including during chip animations.
fn body_palette(index: usize, o: &saito_battle::object::Object, viewer: u8, same_colors: bool) -> usize {
    // Escape passes the user's side as the warp effect's flip parameter.
    // Generic effects keep their default alliance even for the right player.
    let alliance = match &o.vars {
        saito_battle::kinds::Vars::Effect(_) => o.params[1] & 1,
        _ => o.alliance,
    };
    let opponent = !same_colors && alliance != viewer;
    index % 4 + 4 * usize::from(opponent)
}

/// Whether a projected point falls within the original 240x160 GBA screen.
fn on_original_screen(p: Projected) -> bool {
    (0..crate::compose::WIDTH as i32).contains(&p.x) && (0..crate::compose::HEIGHT as i32).contains(&p.y)
}

/// Whether a world-space position lies within the original 240x160 screen
/// (symmetric under horizontal mirroring: `x in -120..=120`, `y - z in -80..80`).
fn world_on_original_screen(pos: saito_battle::object::Vec3) -> bool {
    let wx = (pos.x >> 16) as i16 as i32;
    let wy = (pos.y >> 16) as i16 as i32;
    let wz = (pos.z >> 16) as i16 as i32;
    (-120..=120).contains(&wx) && (-80..80).contains(&(wy - wz))
}

/// Whether `r` is a player navi or combatant parked off the original 240x160
/// screen to hide it (the original ROMs' way of hiding a burrowing, diving, or
/// vanished navi):
/// - With no active collision region, any position outside the symmetric
///   original-screen bounds (GroundCross `AWAY = 0xB4_0000`, ToadMan `panel (0, 0)`,
///   ChargeCross `OFF_FIELD_X = 0xB4_0000`, GyroMan `panel_x = 0`,
///   MagnetMan `panel (10, 10)`, ShadowMan `AWAY = 0xA0_0000`).
/// - Even while a collision region remains set (e.g. GroundCross Beast's
///   `OFF_FIELD_X = 0xDC_0000`), coordinates far past the original edges that
///   no active on-field motion (such as ChargeMan charging to `|wx| <= 138`)
///   reaches.
pub(crate) fn combatant_parked_offscreen(b: &Battle, r: ObjectRef) -> bool {
    let o = b.objects.get(r);
    let combatant = is(b, o, EngineKind::Player) || b.round.alive_actors.iter().flatten().any(|slot| *slot == Some(r));
    if !combatant {
        return false;
    }
    let wx = (o.pos.x >> 16) as i16 as i32;
    let wy = (o.pos.y >> 16) as i16 as i32;
    let wz = (o.pos.z >> 16) as i16 as i32;
    let wyz = wy - wz;
    if wx.abs() >= 180 || !(0..=64).contains(&wy) || wyz <= -100 || wyz >= 100 {
        return true;
    }
    let no_hit_region = o.collision.is_none_or(|c| b.collision.get(c).region.is_none());
    no_hit_region && !world_on_original_screen(o.pos)
}

/// Whether a static one-shot `EngineKind::Effect` sits at an off-field
/// sentinel position outside the original 240x160 screen (such as DeltaRay's
/// missed target mark at `field.center(0, 0) = (-140, -20, 0)` in
/// EXE4/4.5/5/6). On-row edge effects (e.g. sword slashes on col 0/7 where
/// `wy` stays in `0..=64`) and on-field effects (`|wx| <= 120`) remain visible.
fn effect_parked_offscreen(pos: saito_battle::object::Vec3) -> bool {
    let wx = (pos.x >> 16) as i16 as i32;
    let wy = (pos.y >> 16) as i16 as i32;
    wx.abs() >= 180 || (wx.abs() > 120 && !(0..=64).contains(&wy))
}

/// Whether object `r` is hidden off the original 240x160 screen on a filled
/// window (either a parked-offscreen combatant itself, a static one-shot effect
/// spawned at an off-field sentinel such as `panel (0, 0)`, or an overlay/
/// attachment/visual riding on a parked combatant).
fn is_parked_offscreen(
    b: &Battle,
    r: ObjectRef,
    o: &Object,
    s: &saito_battle::object::sprite::Sprite,
    pos: saito_battle::object::Vec3,
) -> bool {
    if combatant_parked_offscreen(b, r) {
        return true;
    }
    if is(b, o, EngineKind::Effect) && effect_parked_offscreen(pos) {
        return true;
    }
    let Some(owner) = s.look.attach.map(|(owner, _)| owner).or(o.related[0]) else {
        return false;
    };
    if owner == r {
        return false;
    }
    let owner_obj = b.objects.get(owner);
    if owner_obj.flags & flags::ACTIVE == 0 || !combatant_parked_offscreen(b, owner) {
        return false;
    }
    if s.look.attach.is_some() {
        return true;
    }
    let dx = ((pos.x >> 16) as i16 as i32 - (owner_obj.pos.x >> 16) as i16 as i32).abs();
    let dy = (((pos.y >> 16) as i16 as i32 - (pos.z >> 16) as i16 as i32)
        - ((owner_obj.pos.y >> 16) as i16 as i32 - (owner_obj.pos.z >> 16) as i16 as i32))
        .abs();
    !world_on_original_screen(pos) && dx <= 64 && dy <= 64
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
pub fn queue_objects<'a>(
    b: &Battle,
    graphics: &crate::graphics::Graphics<'a>,
    view: &View,
    viewers: &[u8],
    size: crate::compose::Size,
    list: &mut SpriteList<'a>,
    problems: &mut Problems,
    lookups_only: bool,
    enhancements: crate::Enhancements,
    tactics_flash_override: Option<(ObjectRef, u16)>,
) -> SpriteDrawn {
    queue_objects_with_masks(b, graphics, view, viewers, size, list, problems, lookups_only, enhancements, tactics_flash_override, None)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn queue_objects_with_masks<'a>(
    b: &Battle,
    graphics: &crate::graphics::Graphics<'a>,
    view: &View,
    viewers: &[u8],
    size: crate::compose::Size,
    list: &mut SpriteList<'a>,
    problems: &mut Problems,
    lookups_only: bool,
    enhancements: crate::Enhancements,
    tactics_flash_override: Option<(ObjectRef, u16)>,
    mut tactics_masks: Option<&mut Vec<crate::tactics::TargetMask>>,
) -> SpriteDrawn {
    let game_id = b.content.scripts.packs.iter().find(|p| p.kind == saito_content_api::PackKind::Game).map(|p| p.id.as_str());
    let exe45_bass_sheet = (game_id == Some("exe45")).then(|| sprite_id_by_local_name(&b.content, "bass")).flatten();
    let allow_hide_aura_number = enhancements.hide_aura_number && !matches!(game_id, Some("exe1" | "exe2" | "exe3" | "oss"));
    let hologram_phase = b.tournament_intro.is_some_and(|t| t.green_hologram_sprites());
    let pre_fight_tourney = b.tournament_intro_enabled() && b.round.battle_time == 0 && b.escape_forfeit.is_none();
    // BR4J 08020EC4 highlights the target. Its form overlay copies the
    // same shading even in the tactics menu (080909EC, 08090A34).
    let flash = tactics_flash_override
        .or_else(|| b.tactics_highlighted_target(view.side()))
        .filter(|&(_, shader)| shader != 0);
    let mask_targets: &[ObjectRef] = if !lookups_only && tactics_masks.is_some() {
        b.tactics
            .as_ref()
            .map(|t| &t.sides[view.side() as usize & 1])
            .filter(|st| st.phase == saito_battle::tactics::TacticsPhase::Target)
            .map_or(&[], |st| st.targets.as_slice())
    } else {
        &[]
    };
    let mut mask_builders: Vec<(ObjectRef, crate::tactics::MaskOrder, Vec<(i16, i16)>)> = Vec::new();
    let mut draw_seq = 0usize;
    let mut draw = SpriteDraw::new(b.game_rules().effects.sprite_budget, b.round.mode_copy);
    for pool in Pool::ALL {
        for r in draw_order(b, pool) {
            let o = b.objects.get(r);
            let is_combatant = b.round.alive_actors.iter().flatten().any(|slot| *slot == Some(r));
            // Worn body layers attached to a combatant (Bass's cape/arms, FireMan's
            // flame, KnightMan's ball, WindMan's swirl/rotors, AquaMan's spout,
            // NumberMan's face, MetalMan's fist) must render alongside their owner
            // during Tournament Intro hologram/pre-fight phases.
            let combatant_layer_owner = o.related[0].filter(|&owner_ref| {
                b.round.alive_actors.iter().flatten().any(|slot| *slot == Some(owner_ref)) && {
                    let owner = b.objects.get(owner_ref);
                    owner.related[1] == Some(r) || owner.second_overlay == Some(r)
                }
            });
            let classic_orb = (!hologram_phase && enhancements.classic_deletion_firework)
                .then(|| classic_deletion_orb_override(b, o, b.objects.sprite(r)))
                .flatten();
            // EXE4 tournament intro (`B4WE 0x0800FCFC` + `0x0800FD80`): during the
            // monochrome hologram phase (`intro_bits & 1 == 0`), only the combatant
            // Navis and their worn body layers' frozen frame-0 silhouettes are shown —
            // barriers, auras, shadows, and other overlays are hidden, and Invis
            // blinking is ignored.
            if hologram_phase {
                if (!is_combatant && combatant_layer_owner.is_none()) || o.flags & flags::NO_SPRITE_UPDATE != 0 {
                    continue;
                }
            } else {
                // S-235: With tournament intro enabled, keep both combatant Navis
                // (and their worn body layers) solidly visible until Round 1 enters
                // real-time fighting (`battle_time > 0`) so opening StatusBug Invis
                // cannot leak which side is invisible.
                let invis_owner = if is_combatant { Some(r) } else { combatant_layer_owner };
                let suppress_pre_fight_invis = pre_fight_tourney
                    && invis_owner.is_some_and(|owner_ref| {
                        b.objects.get(owner_ref).collision.is_some_and(|c| {
                            let f1 = b.collision.get(c).f1;
                            f1 & saito_battle::collision::f1::INVISIBLE != 0
                                && f1 & saito_battle::collision::f1::DEAD == 0
                        })
                    });
                // Objects whose sprite doesn't animate are culled to nothing
                // (`sub_30061E8` gives them a one-point mask).
                let is_visible = match classic_orb {
                    Some((vis, _)) => vis,
                    None => suppress_pre_fight_invis || viewers.iter().any(|&v| b.visible_to(r, v)),
                };
                if !is_visible || o.flags & flags::NO_SPRITE_UPDATE != 0 {
                    continue;
                }
            }
            // An effect the game spawns without a position (the second
            // explosion of a deletion) has memory addresses for X and Y:
            // far off the screen. (Its sprite still takes its tiles and
            // its palette's slot.)
            let nowhere = saito_battle::kinds::effect::xy_unknown(b, r);
            let s = b.objects.sprite(r);
            let Some(id) = s.id else { continue };
            let kind = || format!("of kind {:?}", b.content.defs.kind(o.kind).key);
            let (sheet, frames) = if nowhere {
                // (Not drawn: what the game's assets lack of it is no problem.)
                let Some(sheet) = graphics.sprite(id) else { continue };
                let Some(frames) = sheet.animations.get(s.anim as usize) else { continue };
                (sheet, &frames[..])
            } else {
                let Some(sheet) = crate::lookups::sprite(graphics, &b.content, id, &kind, problems) else { continue };
                let Some(frames) = crate::lookups::animation(sheet, &b.content, id, s.anim, &kind, problems) else { continue };
                (sheet, frames)
            };
            let frame_idx = if hologram_phase { 0 } else { sheet.frame_index(s.anim, s.steps, s.started) };
            let Some(frame) = frames.get(frame_idx).or(frames.last()) else { continue };
            let Some((mut parts, mut tiles, set)) = crate::lookups::frame_parts(sheet, frame) else { continue };
            let mut skip_bass_rapid_part0 = false;
            if !hologram_phase
                && !nowhere
                && let Some((boss_sheet, boss_frame, skip_part0)) =
                    exe45_bass_rapid_sprite_override(b, graphics, exe45_bass_sheet, r, o, s, id, game_id)
                && let Some((boss_parts, boss_tiles, _)) = crate::lookups::frame_parts(boss_sheet, boss_frame)
            {
                parts = boss_parts;
                tiles = boss_tiles;
                skip_bass_rapid_part0 = skip_part0;
            }
            let look = b.look_for(r, view.side());
            let shader = flash.filter(|&(target, _)| {
                if r == target {
                    return true;
                }
                // Only the worn layers, including WindMan's second one.
                // Attacks and charge effects also point to their owner.
                let owner = b.objects.get(target);
                o.related[0] == Some(target) && (owner.related[1] == Some(r) || owner.second_overlay == Some(r))
            }).map_or(look.color_shader, |(_, shader)| shader);
            let is_white = look.white;
            // The palette offset the sprite holds: the first part's of the
            // frame it last took one from (`Look::part_palette`; EXE5's
            // frame load leaves the last step's).
            let first_palette = look.part_palette.map_or(0, |at| {
                sheet
                    .animations
                    .get(at.anim as usize)
                    .and_then(|frames| frames.get(sheet.frame_index(at.anim, at.steps, at.started)).or(frames.last()))
                    .and_then(|f| sheet.part_lists.get(f.parts as usize))
                    .and_then(|parts| parts.first())
                    .map_or(0, |p| p.palette)
            });
            let palette_index = look.palette.wrapping_add(first_palette) as usize;
            let palette_index = if b.game_rules().opponent_body_palettes()
                && palette_index < 8
                && set.len() >= 8
                && matches!(crate::graphics::name(&b.content, saito_content_api::AssetKind::Sprite, id.0), Some("megaman" | "ssrockman"))
            {
                body_palette(palette_index, o, view.side(), enhancements.same_opponent_colors)
            } else {
                palette_index
            };
            let synced_palette = (enhancements.sync_dark_buster_arm && !is_white)
                .then(|| synced_buster_arm_palette(b, graphics, view, o, s, id, game_id))
                .flatten();
            // The frame's sprite draw, before any culling: a sprite it has
            // no room for isn't drawn.
            if !lookups_only {
                let shown = (!is_white).then(|| {
                    let base = synced_palette.unwrap_or_else(|| set.get(palette_index).copied().unwrap_or([0; 16]));
                    shade(base, shader)
                });
                if !draw.take(tiles, shown.as_ref()) {
                    draw.left_out.push(format!("{:?} {} {}", r.pool, r.slot, b.content.defs.kind(o.kind).key));
                    continue;
                }
            }
            if nowhere {
                continue;
            }
            let pos = classic_orb.map_or_else(
                || exe45_bass_rapid_muzzle_shift(b, o, s, id, drawn_at(b, graphics, r), game_id),
                |(_, pos)| pos,
            );
            let proj_view = if look.screen_space { View { camera: (0, 0, 0), ..*view } } else { *view };
            let (p, depth) = project_sprite((pos.x, pos.y, pos.z), &proj_view, look.shake_offset);
            let fine = project_fine((pos.x, pos.y, pos.z), &proj_view);
            let hflip = look.hflip ^ view.mirror;
            let vflip = look.vflip;

            let filled = size != crate::compose::Size::ORIGINAL;
            if filled && !look.screen_space && is_parked_offscreen(b, r, o, s, pos) {
                continue;
            }

            // Culling (`sub_30061E8`): a part is kept if its anchor is near
            // the screen. The first part is tested at the ground when the
            // sprite has a ground shadow.
            let mut mask = 0u32;
            let mut basis = if look.shadow == Shadow::Ground { p.ground } else { p.y };
            let m = view.mirror as i32;
            for (i, part) in parts.iter().take(32).enumerate() {
                let px = p.x + if hflip { -(part.x as i32) } else { part.x as i32 };
                let py = basis + if vflip { -(part.y as i32) } else { part.y as i32 };
                if (m - 0x40..m + 0x131).contains(&px) && (-0x20..0xC1).contains(&py) {
                    mask |= 0x8000_0000 >> i;
                }
                basis = p.y;
            }
            let gba_mask = mask;
            // Exclude a ground shadow alone when deciding whether the sprite's
            // body is on-screen so vanished effects parked high overhead (e.g.
            // EXE2 ShadoMan clones at z = 160) do not reappear on tall frames.
            let body_mask = if look.shadow == Shadow::Ground { gba_mask & !0x8000_0000 } else { gba_mask };
            if filled && !look.screen_space && (body_mask != 0 || on_original_screen(p)) {
                // On a filled window larger than 240x160, an on-screen sprite's
                // peripheral parts (e.g. Falzar's wings from col 1/6 or row 1)
                // can fall past the GBA's 240x160 culling window while still
                // overlapping the extended frame (S-350). Pad by 1px so
                // smooth-motion sub-pixel offsets at the frame boundary stay
                // eligible for Overlay::of.
                let ox = size.columns_left();
                let oy = size.rows_above();
                let (min_x, max_x) = (-ox, size.width as i32 - ox);
                let (min_y, max_y) = (-oy, size.height as i32 - oy);
                let under = look.under_objects && look.shadow == Shadow::Ground;
                for (i, part) in parts.iter().take(32).enumerate() {
                    if mask & (0x8000_0000 >> i) != 0 {
                        continue;
                    }
                    let as_shadow = under || (i == 0 && look.shadow == Shadow::Ground);
                    let (w, h) = (part.width as i32, part.height as i32);
                    let dx = if hflip { -(part.x as i32) - w } else { part.x as i32 };
                    let dy = if vflip { -(part.y as i32) - h } else { part.y as i32 };
                    let base_y = if as_shadow && !under { p.ground } else { p.y };
                    let doubled = !as_shadow && look.rotation != 0;
                    let (ax, ay, bw, bh) = if doubled {
                        (p.x + dx - w / 2, base_y + dy - h / 2, 2 * w, 2 * h)
                    } else {
                        (p.x + dx, base_y + dy, w, h)
                    };
                    if ax + bw + 1 > min_x && ax - 1 < max_x && ay + bh + 1 > min_y && ay - 1 < max_y {
                        mask |= 0x8000_0000 >> i;
                    }
                }
            }
            if mask == 0 {
                continue;
            }
            mask &= !look.hidden_parts;
            if skip_bass_rapid_part0 {
                mask &= !0x8000_0000;
            }
            if allow_hide_aura_number
                && b.local_kind_key(r) == "barrier-visual"
                && crate::graphics::name(&b.content, saito_content_api::AssetKind::Sprite, id.0) == Some("aura")
            {
                mask &= !0x0200_0000;
            }

            let palette = if is_white {
                WHITE
            } else {
                let p = match synced_palette {
                    Some(p) => p,
                    None => {
                        let what = || format!("{} asks for {} on animation {}", kind(), look.palette, s.anim);
                        crate::lookups::palette(set, &b.content, id, frame, palette_index, &what, problems).unwrap_or([0; 16])
                    }
                };
                shade(p, shader)
            };
            if lookups_only {
                continue;
            }
            let palette = palette.map(|c| crate::compose::apply_fade(c, view.fade));

            // A sprite marked as under the objects (`Look::under_objects`,
            // the sprite's flag 0x20) with a ground shadow: `sub_3006440`
            // goes on drawing every part as it does the shadow (it doesn't
            // clear its `r7` after the first), in the shadows' layer and
            // bucket, and `sub_300638C` leaves the shadow's Y at the
            // sprite's height.
            let under = look.under_objects && look.shadow == Shadow::Ground;
            let by_priority = b.game_rules().effects.sprite_depth == saito_battle::content::SpriteDepth::GroundAndPriority;
            let mut group = Vec::new();
            for (i, part) in parts.iter().take(32).enumerate() {
                let shadow = i == 0;
                if shadow && (look.shadow == Shadow::Hidden || (hologram_phase && look.shadow == Shadow::Ground)) {
                    continue;
                }
                if mask & (0x8000_0000 >> i) == 0 {
                    continue;
                }
                let as_shadow = under || (shadow && look.shadow == Shadow::Ground);
                let (w, h) = (part.width as i32, part.height as i32);
                let dx = if hflip { -(part.x as i32) - w } else { part.x as i32 };
                let dy = if vflip { -(part.y as i32) - h } else { part.y as i32 };
                let base_y = if as_shadow && !under { p.ground } else { p.y };
                let eff_hflip = part.hflip ^ hflip;
                let eff_vflip = part.vflip ^ vflip;
                let affine = (!as_shadow && look.rotation != 0).then(|| {
                    let theta = (look.rotation as f32) * std::f32::consts::TAU / 256.0;
                    let (sin, cos) = theta.sin_cos();
                    let c = (cos * 256.0).round() as i32;
                    let s = (sin * 256.0).round() as i32;
                    // `draw_affine` samples directly without applying `SpritePart::hflip`/`vflip`,
                    // so fold effective flips into the inverse matrix rows.
                    let (pa, pb) = if eff_hflip { (-c, -s) } else { (c, s) };
                    let (pc, pd) = if eff_vflip { (s, -c) } else { (-s, c) };
                    crate::compose::Affine { pa, pb, pc, pd, double: true }
                });
                let (ax, ay) = if affine.is_some() { (p.x + dx - w / 2, base_y + dy - h / 2) } else { (p.x + dx, base_y + dy) };
                let sprite = SpritePart {
                    x: ax,
                    y: ay,
                    width: part.width,
                    height: part.height,
                    tiles,
                    first_tile: part.tile as usize,
                    hflip: eff_hflip,
                    vflip: eff_vflip,
                    palette,
                    priority: look.priority,
                    alpha: look.alpha,
                    mosaic: look.mosaic,
                    vscale: None,
                    affine,
                    fade: None,
                    clip: None,
                    anchor: if look.screen_space && p.y < 80 {
                        if p.x >= 120 { crate::compose::Anchor::TOP_RIGHT } else { crate::compose::Anchor::TOP_LEFT }
                    } else {
                        crate::compose::Anchor::CENTER
                    },
                };
                // Ground shadows go one layer back, in the first bucket.
                // Where the rules count the sprite's priority into the
                // depth (EXE4's 0x0300613C), a bucket is further by it: the
                // first part's (and every part's of a mark under the
                // objects) by the sprite's priority, a later part's by 2.
                let bias = match (by_priority, i == 0 || under) {
                    (false, _) => 0,
                    (true, true) => look.priority as i32,
                    (true, false) => 2,
                };
                let (layer, bucket) = if as_shadow { (3, bias) } else { (2, depth + 0x40 + bias) };
                let fine = (fine.x, if as_shadow && !under { fine.ground } else { fine.y });
                let extra = gba_mask & (0x8000_0000 >> i) == 0;
                group.push((layer, bucket, sprite, fine, extra));
            }
            if filled
                && by_priority
                && !look.screen_space
                && look.rotation == 0
                && s.anim == 35
                && crate::graphics::name(&b.content, saito_content_api::AssetKind::Sprite, id.0)
                    .is_some_and(|n| saito_content_api::keys::local(n) == "bass")
            {
                push_bass_overload_widescreen_cap(
                    &mut group,
                    parts,
                    tiles,
                    palette,
                    &look,
                    p,
                    fine,
                    hflip,
                    vflip,
                    depth,
                    by_priority,
                    size,
                );
            }
            if !problems.marking.is_empty()
                && let Some(name) = crate::graphics::name(&b.content, saito_content_api::AssetKind::Sprite, id.0)
            {
                // (The sprite whatever it plays, or one animation of it:
                // `sprite:NAME:ANIM`.)
                for what in [format!("sprite:{name}"), format!("sprite:{name}:{}", s.anim)] {
                    if problems.wants(&what) {
                        problems.mark(object_box(&p, &group), what);
                    }
                }
            }
            let mask_owner = if !mask_targets.is_empty() {
                draw_seq += 1;
                if mask_targets.contains(&r) {
                    Some(r)
                } else {
                    o.related[0].filter(|&parent| {
                        mask_targets.contains(&parent) && {
                            let target_obj = b.objects.get(parent);
                            target_obj.related[1] == Some(r) || target_obj.second_overlay == Some(r)
                        }
                    })
                }
            } else {
                None
            };
            list.insert_placed_group_budgeted(group, None, |layer, bucket, sprite| {
                let Some(target) = mask_owner else { return };
                if layer == 3 {
                    return;
                }
                let mut pts = Vec::new();
                sprite.for_each_opaque_pixel(size, |fx, fy| pts.push((fx as i16, fy as i16)));
                if pts.is_empty() {
                    return;
                }
                let order = (std::cmp::Reverse(sprite.priority), bucket, draw_seq);
                if let Some(existing) = mask_builders.iter_mut().find(|(t, o, _)| *t == target && o.0 == order.0 && o.1 == order.1) {
                    existing.1.2 = existing.1.2.max(draw_seq);
                    existing.2.extend(pts);
                } else {
                    mask_builders.push((target, order, pts));
                }
            });
        }
    }
    if let Some(out) = tactics_masks.as_deref_mut() {
        out.clear();
        for (target, order, pts) in mask_builders {
            if let Some(mask) = crate::tactics::TargetMask::from_points(target, order, &pts) {
                out.push(mask);
            }
        }
        out.sort_by_key(|m| std::cmp::Reverse(m.order));
    }
    draw.drawn()
}

/// Where an object is drawn: the box around its anchor, its ground and its
/// parts (`Problems::mark`'s, for a sprite the caller names).
fn object_box(p: &Projected, group: &[(usize, i32, SpritePart, Fine, bool)]) -> [i32; 4] {
    let mut rect = [p.x, p.y.min(p.ground), p.x, p.y.max(p.ground)];
    for (_, _, s, _, _) in group {
        // (Its place on the original's screen, unwrapped.)
        rect = [rect[0].min(s.x), rect[1].min(s.y), rect[2].max(s.x + s.width as i32), rect[3].max(s.y + s.height as i32)];
    }
    rect
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opponent_colors_follow_viewer_and_keep_status_offsets() {
        for viewer in [0, 1] {
            let local = saito_battle::object::Object { alliance: viewer, ..Default::default() };
            let remote = saito_battle::object::Object { alliance: 1 - viewer, ..Default::default() };
            for index in 0..8 {
                assert_eq!(body_palette(index, &local, viewer, false), index % 4);
                assert_eq!(body_palette(index, &remote, viewer, false), 4 + index % 4);
                assert_eq!(body_palette(index, &remote, viewer, true), index % 4);
            }
        }
    }

    #[test]
    fn right_player_escape_uses_flip_for_both_views() {
        let warp = saito_battle::object::Object {
            vars: saito_battle::kinds::Vars::Effect(Default::default()),
            params: [0, 1, 0, 0],
            ..Default::default()
        };
        for index in [0, 4] {
            assert_eq!(body_palette(index, &warp, 0, false), 4);
            assert_eq!(body_palette(index, &warp, 1, false), 0);
            assert_eq!(body_palette(index, &warp, 0, true), 0);
        }
    }

    #[test]
    fn projection_matches_the_game() {
        // A navi on panel (2, 2): X = 2*40 - 140, Y = 2*24 - 20.
        let v = View::default();
        let p = project(((-60) << 16, 28 << 16, 0), &v);
        assert_eq!(p, Projected { x: 60, ground: 108, y: 108 });
        // Height lifts the sprite, not its ground.
        let p = project(((-60) << 16, 28 << 16, 16 << 16), &v);
        assert_eq!((p.ground, p.y), (108, 92));
        // Mirrored for the right-hand player.
        let p = project(((-60) << 16, 28 << 16, 0), &View { mirror: true, ..v });
        assert_eq!(p.x, 180);
    }

    /// What the projection rounds off, added back, is the true place: the
    /// position and the camera taken whole, from either console, for the
    /// battle's projection and the HUD's.
    #[test]
    fn the_rounded_off_part_of_a_pixel_added_back_is_the_true_place() {
        let exact = |v: i32| v as f64 / 65536.0;
        for pos in [(-60 << 16, 28 << 16, 0), (0x12_8000 - (60 << 16), 0x1C_4000, 0x9_C000), (-0x2_E666, 0x31_1999, 0x1_7333)] {
            for camera in [(0, 0, 0), (0, -0x1_8000, 0), (0x2_0000, -0x4_8000, 0), (0x8000, 0x1_4000, 0)] {
                for mirror in [false, true] {
                    let view = View { camera, mirror, ..View::default() };
                    let (p, f, h, fh) = (project(pos, &view), project_fine(pos, &view), project_hud(pos, &view), project_hud_fine(pos, &view));
                    let sign = if mirror { -1.0 } else { 1.0 };
                    let x = sign * exact(pos.0) - exact(camera.0) + 120.0;
                    let ground = exact(pos.1) - exact(camera.1) + 80.0;
                    let y = ground - (exact(pos.2) - exact(camera.2));
                    let hud_x = if mirror { x + 2.0 * exact(camera.0) } else { x };
                    let got = |whole: i32, part: i32| whole as f64 + exact(part);
                    assert_eq!((got(p.x, f.x), got(p.ground, f.ground), got(p.y, f.y)), (x, ground, y), "{pos:?} {camera:?} {mirror}");
                    assert_eq!((got(h.x, fh.x), got(h.y, fh.y)), (hud_x, y), "{pos:?} {camera:?} {mirror}: the HUD's");
                }
            }
        }
    }

    #[test]
    fn sprite_shake_moves_the_shadow_but_leaves_depth_and_hud_in_place() {
        let pos = (-60 << 16, 28 << 16, 16 << 16);
        for (mirror, x) in [(false, 60), (true, 180)] {
            let view = View { mirror, ..View::default() };
            let (p, depth) = project_sprite(pos, &view, (-4, 3));
            assert_eq!(p, Projected { x: x - 4, ground: 111, y: 95 });
            assert_eq!(depth, 108);
            assert_eq!(project_hud(pos, &view), Projected { x, ground: 108, y: 92 });
        }
    }

    #[test]
    fn a_shake_moves_the_mirrored_view_the_same_way() {
        // The camera 3 pixels right and 2 down: everything moves left and up
        // on both consoles; the HUD's pieces move right on the mirrored one.
        let pos = ((-60) << 16, 28 << 16, 0);
        let shaken = View { camera: (3 << 16, 2 << 16, 0), ..View::default() };
        assert_eq!(project(pos, &shaken), Projected { x: 57, ground: 106, y: 106 });
        assert_eq!(project_hud(pos, &shaken).x, 57);
        let mirrored = View { mirror: true, ..shaken };
        assert_eq!(project(pos, &mirrored), Projected { x: 177, ground: 106, y: 106 });
        assert_eq!(project_hud(pos, &mirrored), Projected { x: 183, ground: 106, y: 106 });
    }

    #[test]
    fn deeper_and_later_parts_come_first() {
        let tiles = saito_assets::Tiles::default();
        let part = |x: i32| SpritePart {
            x,
            y: 0,
            width: 8,
            height: 8,
            tiles: &tiles,
            first_tile: 0,
            hflip: false,
            vflip: false,
            palette: [0; 16],
            priority: 2,
            alpha: None,
            mosaic: None,
            vscale: None,
            affine: None,
            fade: None,
            clip: None,
            anchor: crate::compose::Anchor::CENTER,
        };
        let mut list = SpriteList::default();
        list.insert_group(vec![(2, 100, part(1)), (2, 100, part(2))]);
        list.insert_group(vec![(2, 150, part(3)), (3, 0, part(4))]);
        list.insert_group(vec![(2, 100, part(5)), (2, 999, part(6)), (2, 100, part(7))]);
        // The HUD's own: a banner in the front layer, an icon among the
        // field's sprites by its bucket.
        list.insert_at(0, 0, vec![part(8), part(9)]);
        list.insert_at(2, 120, vec![part(10)]);
        let order: Vec<i32> = list.into_parts().iter().map(|p| p.x).collect();
        assert_eq!(order, vec![8, 9, 3, 10, 5, 2, 1, 4]);
    }

    #[test]
    fn sprite_list_preserves_explicit_part_anchor_and_stamps_list_anchor_on_center() {
        use crate::compose::Anchor;
        let tiles = Tiles { pixels: vec![0; Tiles::TILE] };
        let make = |x: i32, anchor: Anchor| SpritePart {
            x,
            y: 0,
            width: 8,
            height: 8,
            tiles: &tiles,
            first_tile: 0,
            hflip: false,
            vflip: false,
            palette: [0; 16],
            priority: 2,
            alpha: None,
            mosaic: None,
            vscale: None,
            affine: None,
            fade: None,
            clip: None,
            anchor,
        };
        let mut list = SpriteList::default();
        list.insert_placed_group(vec![
            (2, 0x40, make(240, Anchor::TOP_RIGHT), (0, 0)),
            (2, 0x40, make(0, Anchor::TOP_LEFT), (0, 0)),
            (2, 0x40, make(120, Anchor::CENTER), (0, 0)),
        ]);
        list.anchor = Anchor::TOP;
        list.insert_at(0, 0, vec![make(80, Anchor::CENTER)]);
        let parts = list.into_parts();
        let anchors: Vec<(i32, Anchor)> = parts.iter().map(|p| (p.x, p.anchor)).collect();
        assert_eq!(
            anchors,
            vec![
                (80, Anchor::TOP),
                (120, Anchor::CENTER),
                (0, Anchor::TOP_LEFT),
                (240, Anchor::TOP_RIGHT),
            ]
        );
    }

    /// A frame's sprite draw (`SpriteDraw`): a battle's caps, 0x2FF tiles
    /// and 10 palette slots (8 in battle mode 1 where the game says so).
    #[test]
    fn the_sprite_draw_leaves_out_what_the_frame_has_no_room_for() {
        use saito_battle::content::SpriteBudgetRules;
        let rules = SpriteBudgetRules { tiles: 0x2FF, palettes: 10, palettes_in_battle_mode_1: Some(8) };
        let frame = |n: usize| Tiles { pixels: vec![0; n * Tiles::TILE] };
        let palette = |n: u16| -> Palette { [n; 16] };

        // Tiles: the allocator starts at 1, and a frame is left out when
        // the allocator less 0x30 plus its tiles reaches the cap: a frame
        // holds 0x32D tiles in all (1 - 0x30 + 0x32D = 0x2FE).
        let (big, one, two, small) = (frame(0x32C), frame(1), frame(2), frame(1));
        let mut d = SpriteDraw::new(rules, 0);
        assert!(d.take(&big, Some(&palette(1))));
        assert!(!d.take(&two, Some(&palette(2))), "0x32C reserved, two more reach the cap");
        assert!(d.take(&one, Some(&palette(1))), "one more fits");
        assert!(!d.take(&small, Some(&palette(1))), "the frame is full");
        // A frame a sprite reserved this frame is shared, whatever is left.
        assert!(d.take(&big, Some(&palette(1))) && d.take(&one, None));
        let drawn = d.drawn();
        assert_eq!((drawn.tiles, drawn.tile_room, drawn.palettes, drawn.palette_slots), (0x32D, 0x32D, 1, 10));
        // (The one left out for its tiles took no palette slot.)

        // Palettes: an equal palette's slot is shared; with every slot
        // taken a new palette's sprite is left out, its tiles reserved all
        // the same; a whitened sprite takes no slot.
        let frames: Vec<Tiles> = (0..12).map(|_| frame(4)).collect();
        let mut d = SpriteDraw::new(rules, 0);
        for (i, f) in frames.iter().take(10).enumerate() {
            assert!(d.take(f, Some(&palette(i as u16))));
        }
        assert!(!d.take(&frames[10], Some(&palette(10))), "an eleventh palette");
        assert!(d.take(&frames[10], Some(&palette(3))), "its frame is reserved, and palette 3 has its slot");
        assert!(d.take(&frames[11], None), "whitened: slot 15, none of the ten");
        let drawn = d.drawn();
        assert_eq!((drawn.tiles, drawn.palettes), (48, 10));

        // Battle mode 1: 8 slots where the game states them.
        let mut d = SpriteDraw::new(rules, 1);
        for (i, f) in frames.iter().take(8).enumerate() {
            assert!(d.take(f, Some(&palette(i as u16))));
        }
        assert!(!d.take(&frames[8], Some(&palette(8))));
        let mut d = SpriteDraw::new(SpriteBudgetRules { palettes_in_battle_mode_1: None, ..rules }, 1);
        for (i, f) in frames.iter().take(10).enumerate() {
            assert!(d.take(f, Some(&palette(i as u16))));
        }
    }
}
