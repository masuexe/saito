//! Pixel-exact 240x160 GBA Battle Chip GP framebuffer composer.

use crate::assets::{BannerKind, GpAssets, Palette16, Rgba, RomPose, Tile4};
use crate::text::PixelFont;
use saito_gp_battle::{Side, Socket};

pub const WIDTH: usize = 240;
pub const HEIGHT: usize = 160;

/// Visual state of one of the 3 `PROGRAM` pips under the top HUD.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PipState {
    /// Blue ready pip (`0x1FE`).
    Ready,
    /// Yellow damaged/active pip (`0x201`).
    Damaged,
    /// Red low-HP pip (`0x204`).
    Critical,
    /// Dark spent or destroyed pip (`0x207`).
    Spent,
}

/// HP digit color matching GBA's three ROM digit palettes (`White`, `Blue`, `Red`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HpTone {
    White,
    Blue,
    Red,
}

/// Visual effect applied to the `64x56` Chip/Navi card in the bottom dialogue box.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CardFx {
    /// Normal crisp 1:1 ROM card artwork.
    Normal,
    /// Darkened card during transitions (`0` = dark slate, `255` = full brightness).
    Dim(u8),
    /// Solid crimson hit/KO flash overlaid on the card artwork.
    RedFlash,
    /// Animated ROM CRT TV static noise (deleted chip or logged-out Navi).
    Static,
}

/// Geometry and effect metadata for a visible `64x56` Chip/Navi card in the bottom dialogue box,
/// allowing high-resolution hosts to composite Legacy Collection HD card art over the upscaled frame.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CardOverlay {
    pub chip_id: u8,
    /// Left edge in GBA `240x160` coordinates (`0` for Left, `176` for Right).
    pub x: i32,
    /// Top edge in GBA `240x160` coordinates (`88 + dy`, clipped below `y = 152`).
    pub y: i32,
    pub fx: CardFx,
    /// Full-screen white flash alpha (`0..=255`) drawn over the frame after the dialogue box.
    pub flash_alpha: u8,
}

/// Return high-resolution card overlay metadata if `scene` currently renders an unobscured
/// Chip/Navi card illustration (excluding CRT static, active Program Deck boards, and Slot-In cut-ins).
pub fn card_overlay(scene: &RenderScene) -> Option<CardOverlay> {
    if scene.deck_selection.is_some() || scene.cut_in.is_some() || scene.dialog_slide_y >= 64 {
        return None;
    }
    let Portrait::Card { side, chip_id, fx, .. } = scene.portrait else {
        return None;
    };
    if fx == CardFx::Static {
        return None;
    }
    let x = if side == Side::Left { 0 } else { 176 };
    let y = 88 + scene.dialog_slide_y.clamp(0, 64);
    Some(CardOverlay { chip_id, x, y, fx, flash_alpha: scene.slot_flash_alpha })
}

/// Portrait or 1:1 `64x56` Chip/Navi card + 24-tick HP bar shown in the bottom box.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Portrait {
    /// Dialogue box completely hidden (clean full-height arena during banners & transitions).
    None,
    /// Full 30-column dialogue box with Mr. Prog 40x48 portrait on the left (`x = 8..48`).
    MrProg,
    Operator { side: Side, index: usize },
    /// State 13 uses the full window and leaves the portrait area blank.
    Narration,
    /// Authentic GBA mirrored layout:
    /// - `Side::Left`: `64x56` card + 24-tick HP bar on the left (`x = 0..64`), 22-column box on the right (`x = 64..240`).
    /// - `Side::Right`: 22-column box on the left (`x = 0..176`), `64x56` card + 24-tick HP bar on the right (`x = 176..240`).
    Card {
        side: Side,
        chip_id: u8,
        hp: u16,
        max_hp: u16,
        fx: CardFx,
    },
}

/// Animated ribbon banner flying across the battle arena (`y = 53`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BannerOverlay {
    pub kind: BannerKind,
    /// Elapsed 60Hz frames since this banner entered from the right edge.
    pub elapsed: u32,
    /// Total 60Hz frames before the banner finishes exiting left.
    pub duration: u32,
}

/// Dual `PROGRAM DECK` route-selection mini-boards sliding in from left & right edges
/// (`y = 72..152`, matching original GBA turn-start selection).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeckSelectionView {
    /// Horizontal slide-in/out offset in pixels (`0` = fully open, `120` = offscreen).
    pub slide_x: i32,
    /// All 12 chip IDs per side (`0` = Navi, `1..=9` = grid, `10` = R, `11` = L).
    pub slots: [[u8; 12]; 2],
    /// Spent/destroyed flags per side.
    pub spent: [[bool; 12]; 2],
    /// The 3 chosen route slots per side (`path[0..3]`).
    pub paths: [[usize; 3]; 2],
    /// How many route steps are currently lit (`0..=3`, stepping `1 -> 2 -> 3`).
    pub lit_steps: usize,
    /// Currently pulsing step index (`0..3`) for bright highlight.
    pub active_step: Option<usize>,
}

/// Full-height `64x160` anime Operator Slot-In Cut-In overlay.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CutInOverlay {
    pub side: Side,
    /// Index into `GpAssets::cut_ins` (`0..7`).
    pub operator_idx: usize,
    /// Elapsed 60Hz frames since the Cut-In began.
    pub elapsed: u32,
    /// Total 60Hz frames for the Cut-In sequence.
    pub duration: u32,
}

/// Kind of floating battle impact popup over a Navi.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PopupKind {
    /// Numeric damage drawn with authentic ROM `8x8` white-outlined bitmap digits (`0x434A40`).
    Damage(u16),
    /// Numeric HP recovery drawn with green-tinted ROM `8x8` bitmap digits.
    Heal(u16),
    /// Outlined status word (`MISS`, `GUARD`).
    Badge(&'static str),
}

/// One active floating damage/heal/status popup with independent parabolic bounce timing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DamagePopup {
    pub kind: PopupKind,
    /// Final damage digits stay at the Navi's feet through the deletion effect.
    pub lethal: bool,
    /// Elapsed 60Hz frames since this popup spawned (`0..42`).
    pub elapsed: u32,
    /// Horizontal stagger offset (for multi-hit bursts).
    pub offset_x: i32,
    /// Vertical stagger offset (for multi-hit bursts).
    pub offset_y: i32,
}

/// Full-screen horizontal speedline BG2 takeover (`0x322B94` blue / `0x322BA8` orange).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpeedlineBg {
    /// Vivid cobalt-cyan horizontal speedlines (`0x3D`, Left/P1 Slot-In, scrolls left-to-right).
    Blue,
    /// Blazing orange-gold horizontal speedlines (`0x3E`, Right/P2 Slot-In, scrolls right-to-left).
    Orange,
}

/// Target color of a GBA BG2 palette fade transition (`A89J 0x0800BC90` / `0x0800B95C`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BgFadeTone {
    /// Fade through white (`0x0800BC90(bg, 0xFF)` on Slot-In speedline takeover).
    White,
    /// Fade through black (`0x0800BC90(bg, 0x00)` on turn-end normal BG2 restore).
    Black,
}

/// BG2-only palette fade overlay (`y = 0..152`, behind stage floor, Navis, HUD and portraits).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BgFade {
    pub tone: BgFadeTone,
    pub alpha: u8,
}

/// Persistent field-side summon or obstacle standing in front of the deploying Navi.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SummonKind {
    /// Ojizousan / Guardian stone statue (`angry = true` during electric counterattack).
    Guardian { angry: bool },
    /// Stone RockCube obstacle (`0x3F2854`).
    RockCube,
    /// Shimmering Prism crystal (`0x3F3DE4`).
    Prism,
    /// Countdown TimeBomb orb on the stage floor.
    TimeBomb,
    /// Hovering elemental summon / trap / balloon / Remobit orb (`0..=4` element).
    ElementalOrb(u8),
}

/// Persistent visual state for a Navi's active defense / barrier / invis / summon chip.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DefenseVisual {
    /// Translucent circular sphere around the Navi (`is_bubble = true` for BubbleWrap).
    Barrier { tint: Rgba, is_bubble: bool },
    /// Semi-transparent flickering Navi ghosting (`Invis1..3`, `DropDown`, `PopUp`, `Shadow1..3`).
    Invisible,
    /// Desaturated stone-gray metallic body (`StoneBod`).
    StoneBody,
    /// Physical summon/obstacle placed on the arena floor in front of the Navi.
    Summon(SummonKind),
}

/// Kind of active choreographed ROM stage VFX playing on the battle arena.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StageVfxKind {
    /// Ranged shot / cannon / buster / needle projectile + muzzle flare + elemental hit burst.
    ShotBolt,
    /// Crescent sword blade sweep (`0x3CB840` in 9 ROM palettes) + hit-splash.
    SwordSlash { pal_idx: usize },
    /// Spinning Yo-Yo / Boomerang sawblade (`0x3D78AC`) zooming across the arena.
    YoYoBlade { pal_idx: usize },
    /// Marching animated FireBreath flame pillars (`0x3EF550`) rolling across the floor.
    FireBreath,
    /// Electric attack: ChargeSpark rings (`0x3F166C`) or full-height jagged lightning (`0x42E748`).
    ElecStrike { lightning: bool },
    /// Rolling Aqua water orbs (`0x3E1924`) + cyan hit-splash.
    AquaWave,
    /// Swirling Wood green orbs + emerald hit-splash (`0x4301B0`).
    WoodBurst,
    /// Diagonal falling flaming Meteors (`0x3D6844`) + staggered fiery floor explosions.
    Meteors,
    /// Heavy magenta shockwave burst (`0x42EC7C`) + expanding smoke rings (`0x42D7B4`).
    ShockImpact,
    /// Closing 4-corner white-outlined target lock-on reticle (`0x43460C`).
    LockOnReticle,
    /// Rising emerald/gold heal or buff sparkles & burst (`0x4301B0` + `0x43460C`).
    HealAura { is_heal: bool },
    /// Expanding ROM quarter-circle barrier shockwave ring on guard/absorb/break.
    GuardFlash,
    /// Multi-ring KO explosion smoke & shockwave over defeated Navi.
    KoExplosion,
}

/// One active choreographed stage VFX entry rendered on the battle arena.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StageVfx {
    pub kind: StageVfxKind,
    pub attacker: Side,
    pub target: Side,
    /// Elapsed 60Hz frames since this effect started.
    pub elapsed: u32,
    /// Frame at which first impact lands on `target`.
    pub contact: u32,
    /// Number of staggered strikes (`1..=8`, spaced by `7` frames).
    pub hits: u32,
    /// Effective attack element (`0=Null, 1=Fire, 2=Aqua, 3=Wood, 4=Elec, 5=Fire/Wood`).
    pub element: u8,
    /// True when the strike actually connected/dealt damage (spawns hit-splash/smoke).
    pub connected: bool,
}

/// Animation state for an authentic ROM `obj[5]` (`def_action == 2`) active defense sprite.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RomDefenseState {
    Idle,
    Hit,
    Break,
}

/// Active defense sprite descriptor backed by ROM `obj[5]` (`0x082A0A68`) + `cat 3` meta-sprites.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RomDefenseSlot {
    /// Raw `def_sub` (`0..=31`) from `gChipBattleAnimTable` (`chip.anim[3]`).
    pub def_sub: u8,
    pub state: RomDefenseState,
    /// Elapsed 60Hz ticks in the current animation state.
    pub elapsed: u32,
}

/// Authentic ROM battle VFX playback entry evaluated directly from `GpAssets::rom_vfx` & `cat 2..=5`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RomVfxEffect {
    /// Execute one of the 139 ROM `gBattleImpactScripts` timelines (`obj[3]` -> `obj[14]`/`obj[15]`).
    Impact {
        impact_id: u8,
        attacker: Side,
        def_navi: u8,
        /// Base origin `(x_fp, y_fp)` in attacker's signed 8.8 canonical arena frame.
        base_x_fp: i16,
        base_y_fp: i16,
        /// Elapsed 60Hz frames since this impact script started.
        elapsed: u32,
        /// ROM `sync bit 0` (attack missed / evaded).
        missed: bool,
        /// ROM `sync bit 1` (attack blocked/absorbed by defender's active defense).
        guarded: bool,
    },
    /// One ROM `cat 2..=5` meta-sprite played at canonical signed 8.8 arena coordinates `(x_fp, y_fp)`.
    Sprite {
        cat: u8,
        sub: u8,
        pal: u8,
        script: u8,
        side: Side,
        x_fp: i16,
        y_fp: i16,
        elapsed: u32,
        behind_navi: bool,
        /// When `true` (e.g. flight-controlled projectiles whose script is a single non-looping frame),
        /// hold the last frame for the entire flight instead of vanishing after `script_duration`.
        hold_last: bool,
    },
    /// One ROM `obj[15]` (`cat 2`) multi-step sequence played at canonical signed 8.8 arena coordinates `(x_fp, y_fp)`.
    Obj15 {
        obj15_id: u8,
        side: Side,
        x_fp: i16,
        y_fp: i16,
        elapsed: u32,
        behind_navi: bool,
    },
}

/// Visual state for one fighter on the 240x160 arena.
#[derive(Clone, Debug)]
pub struct FighterView {
    pub navi_id: u8,
    pub hp: u16,
    pub max_hp: u16,
    pub hp_tone: HpTone,
    pub pips: [PipState; 3],
    /// Index `0..3` of currently acting pip (flashes rapidly), or `None`.
    pub active_pip: Option<usize>,
    /// Pose token index into the Navi's sprite sheet.
    pub pose_token: u8,
    /// Horizontal recoil/lunge offset in GBA pixels.
    pub offset_x: i32,
    pub offset_y: i32,
    /// Whether the Navi sprite is visible on the arena (`false` after KO logout dissolve).
    pub visible: bool,
    /// White hit-flash overlay (true during brief impact blink).
    pub hit_flash: bool,
    /// Active barrier/aura/defense chip ID shown inside the metallic `GUARD` badge (`Some(chip_id)`).
    pub defense_chip: Option<u8>,
    /// Persistent stage visual for the active defense chip (Barrier/BubbleWrap, Invis, StoneBody, Summon).
    pub defense_visual: Option<DefenseVisual>,
    /// Authentic ROM `obj[5]` (`cat 3`) active defense visual (`def_action == 2`), superseding procedural fallback.
    pub rom_defense: Option<RomDefenseSlot>,
    /// Elapsed ticks (`0..36`) for the metallic `GUARD` badge fly-in animation (`None` = settled in corner).
    pub guard_fly_in: Option<u32>,
    /// Paralyzed electric flicker.
    pub paralyzed: bool,
    /// Active floating damage/heal/status popups (multiple allowed for staggered multi-hit bursts).
    pub popups: Vec<DamagePopup>,
}

/// Complete immutable snapshot needed to render one `240x160` Battle Chip GP frame.
#[derive(Clone, Debug)]
pub struct RenderScene {
    pub tick: u64,
    pub bg_id: u8,
    /// Optional authentic ROM horizontal speedline BG2 takeover (`Blue` or `Orange`).
    pub speedlines: Option<SpeedlineBg>,
    /// Optional BG2-only palette fade (`A89J 0x0800B95C`): white on Slot-In switch, black on turn-end restore.
    pub bg_fade: Option<BgFade>,
    pub stage: u8,
    pub turn: u8,
    /// Arena impact screen-shake offset in GBA pixels (applied to BG2, stage floor, and Navis; HUD stays steady).
    pub shake_x: i32,
    pub shake_y: i32,
    pub fighters: [FighterView; 2],
    /// Active stage attack, reticle, guard-flash, heal, and KO explosion VFX.
    pub vfx: Vec<StageVfx>,
    /// Authentic ROM `gBattleImpactScripts` & `cat 2..=5` VFX playbacks rendered with ROM z-ordering.
    pub rom_vfx: Vec<RomVfxEffect>,
    pub gauges: [u8; 2],
    /// Native row-19 `[R]/[L] スロットインエントリー!!` / `SLOT IN!` strip per side when queued or firing.
    pub slot_in_entry: [Option<Socket>; 2],
    pub entry_offset: [usize; 2],
    /// Optional flashing banner on row 19 when a side triggers Slot-In (`Some((side, is_r))`).
    pub slot_in_flash: Option<(Side, bool)>,
    /// Optional dual `PROGRAM DECK` route-selection mini-boards (`y = 72..152`).
    pub deck_selection: Option<DeckSelectionView>,
    /// Optional full-height Operator Slot-In Cut-In portrait & flash overlay.
    pub cut_in: Option<CutInOverlay>,
    /// Entry flash also runs for operators without a large portrait.
    pub slot_flash_alpha: u8,
    pub native_text: bool,
    pub prog_speaking: bool,
    pub portrait: Portrait,
    pub message: String,
    /// Vertical slide offset (`0` = fully open at `y = 88`, `64` = hidden below row 19).
    pub dialog_slide_y: i32,
    /// Typewriter reveal limit (`None` = show full message, `Some(n)` = first `n` visible chars).
    pub text_reveal: Option<usize>,
    pub show_prompt_arrow: bool,
    /// Optional official GBA ribbon banner (`BATTLE START!`, `TURN START!`, `NETNAVI LOGOUT`, etc.).
    pub banner: Option<BannerOverlay>,
    /// Red center arrows for automatic confirmation, green for manual.
    pub auto_confirm: bool,
    /// Whether an action is currently playing.
    pub in_action: bool,
}

/// `240x160` RGBA8 framebuffer.
#[derive(Clone)]
pub struct Frame {
    pub rgba: Vec<u8>,
}

impl Default for Frame {
    fn default() -> Self {
        Self::new()
    }
}

impl Frame {
    pub fn new() -> Self {
        Self {
            rgba: vec![0; WIDTH * HEIGHT * 4],
        }
    }

    #[inline]
    pub fn put_pixel(&mut self, x: i32, y: i32, color: Rgba) {
        if color[3] == 0 || !(0..WIDTH as i32).contains(&x) || !(0..HEIGHT as i32).contains(&y) {
            return;
        }
        let di = (y as usize * WIDTH + x as usize) * 4;
        if color[3] == 255 {
            self.rgba[di..di + 4].copy_from_slice(&color);
        } else {
            let a = u16::from(color[3]);
            let inv = 255 - a;
            for c in 0..3 {
                self.rgba[di + c] =
                    ((u16::from(color[c]) * a + u16::from(self.rgba[di + c]) * inv) / 255) as u8;
            }
            self.rgba[di + 3] = 255;
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgba) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(WIDTH as i32);
        let y1 = (y + h).min(HEIGHT as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                self.put_pixel(px, py, color);
            }
        }
    }

    pub fn draw_tile(
        &mut self,
        tile: &Tile4,
        pal: &Palette16,
        dst_x: i32,
        dst_y: i32,
        hflip: bool,
        vflip: bool,
    ) {
        for y in 0..8 {
            let sy = if vflip { 7 - y } else { y };
            let py = dst_y + y as i32;
            if !(0..HEIGHT as i32).contains(&py) {
                continue;
            }
            for x in 0..8 {
                let sx = if hflip { 7 - x } else { x };
                let ci = usize::from((tile[sy * 4 + sx / 2] >> ((sx % 2) * 4)) & 15);
                if ci == 0 {
                    continue;
                }
                let px = dst_x + x as i32;
                if !(0..WIDTH as i32).contains(&px) {
                    continue;
                }
                let di = (py as usize * WIDTH + px as usize) * 4;
                self.rgba[di..di + 4].copy_from_slice(&pal[ci]);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn blit_rgba(
        &mut self,
        src: &[u8],
        src_w: usize,
        src_h: usize,
        dst_x: i32,
        dst_y: i32,
        hflip: bool,
        tint_white: bool,
        tint_electric: bool,
    ) {
        for y in 0..src_h {
            let py = dst_y + y as i32;
            if !(0..HEIGHT as i32).contains(&py) {
                continue;
            }
            for x in 0..src_w {
                let sx = if hflip { src_w - 1 - x } else { x };
                let si = (y * src_w + sx) * 4;
                let a = src[si + 3];
                if a == 0 {
                    continue;
                }
                let px = dst_x + x as i32;
                if !(0..WIDTH as i32).contains(&px) {
                    continue;
                }
                let color = if tint_white {
                    [255, 255, 255, a]
                } else if tint_electric {
                    [
                        src[si].saturating_add(70),
                        src[si + 1].saturating_add(65),
                        src[si + 2] / 2,
                        a,
                    ]
                } else {
                    [src[si], src[si + 1], src[si + 2], a]
                };
                self.put_pixel(px, py, color);
            }
        }
    }

    /// Blit one decoded ROM 4bpp meta-sprite pose (`cat 2..=5`) anchored at `(anchor_x, anchor_y)`.
    #[allow(clippy::too_many_arguments)]
    pub fn blit_rom_pose(
        &mut self,
        pose: &RomPose,
        pal_idx: u8,
        anchor_x: i32,
        anchor_y: i32,
        hflip: bool,
        alpha: u8,
    ) {
        if alpha == 0 || pose.palettes.is_empty() {
            return;
        }
        let pal = &pose.palettes[usize::from(pal_idx).min(pose.palettes.len() - 1)];
        let dst_x = if hflip {
            anchor_x + 1 - pose.origin_x - pose.width as i32
        } else {
            anchor_x + pose.origin_x
        };
        let dst_y = anchor_y + pose.origin_y;
        for y in 0..pose.height {
            let py = dst_y + y as i32;
            if !(0..HEIGHT as i32).contains(&py) {
                continue;
            }
            let row = y * pose.width;
            for x in 0..pose.width {
                let sx = if hflip { pose.width - 1 - x } else { x };
                let ci = usize::from(pose.pixels[row + sx]);
                if ci == 0 {
                    continue;
                }
                let mut col = pal[ci];
                if col[3] == 0 {
                    continue;
                }
                if alpha < 255 {
                    col[3] = ((u16::from(col[3]) * u16::from(alpha)) / 255) as u8;
                }
                self.put_pixel(dst_x + x as i32, py, col);
            }
        }
    }

    pub fn blit_rgba_alpha(
        &mut self,
        src: &[u8],
        src_w: usize,
        src_h: usize,
        dst_x: i32,
        dst_y: i32,
        alpha: u8,
    ) {
        if alpha == 0 {
            return;
        }
        for y in 0..src_h {
            let py = dst_y + y as i32;
            if !(0..HEIGHT as i32).contains(&py) {
                continue;
            }
            for x in 0..src_w {
                let si = (y * src_w + x) * 4;
                let sa = src[si + 3];
                if sa == 0 {
                    continue;
                }
                let px = dst_x + x as i32;
                if !(0..WIDTH as i32).contains(&px) {
                    continue;
                }
                let eff_a = ((u16::from(sa) * u16::from(alpha)) / 255) as u8;
                self.put_pixel(px, py, [src[si], src[si + 1], src[si + 2], eff_a]);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn blit_rgba_styled(
        &mut self,
        src: &[u8],
        src_w: usize,
        src_h: usize,
        dst_x: i32,
        dst_y: i32,
        hflip: bool,
        tint_white: bool,
        tint_electric: bool,
        stone_body: bool,
        alpha: u8,
    ) {
        if alpha == 0 {
            return;
        }
        for y in 0..src_h {
            let py = dst_y + y as i32;
            if !(0..HEIGHT as i32).contains(&py) {
                continue;
            }
            for x in 0..src_w {
                let sx = if hflip { src_w - 1 - x } else { x };
                let si = (y * src_w + sx) * 4;
                let sa = src[si + 3];
                if sa == 0 {
                    continue;
                }
                let px = dst_x + x as i32;
                if !(0..WIDTH as i32).contains(&px) {
                    continue;
                }
                let eff_a = ((u16::from(sa) * u16::from(alpha)) / 255) as u8;
                let color = if tint_white {
                    [255, 255, 255, eff_a]
                } else if tint_electric {
                    [
                        src[si].saturating_add(70),
                        src[si + 1].saturating_add(65),
                        src[si + 2] / 2,
                        eff_a,
                    ]
                } else if stone_body {
                    let lum = ((u16::from(src[si]) * 77
                        + u16::from(src[si + 1]) * 150
                        + u16::from(src[si + 2]) * 29)
                        >> 8) as u8;
                    [
                        lum.saturating_add(10),
                        lum.saturating_add(12),
                        lum.saturating_add(18),
                        eff_a,
                    ]
                } else {
                    [src[si], src[si + 1], src[si + 2], eff_a]
                };
                self.put_pixel(px, py, color);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn blit_subrect(
        &mut self,
        src: &[u8],
        sheet_w: usize,
        sx0: usize,
        sy0: usize,
        sw: usize,
        sh: usize,
        dst_x: i32,
        dst_y: i32,
        hflip: bool,
        vflip: bool,
        alpha: u8,
    ) {
        if alpha == 0 || sw == 0 || sh == 0 || sheet_w == 0 {
            return;
        }
        let Some(row_bytes) = sheet_w.checked_mul(4) else {
            return;
        };
        let sheet_h = src.len() / row_bytes;
        let Some(sx1) = sx0.checked_add(sw) else {
            return;
        };
        let Some(sy1) = sy0.checked_add(sh) else {
            return;
        };
        if sx1 > sheet_w || sy1 > sheet_h {
            return;
        }
        for y in 0..sh {
            let py = dst_y + y as i32;
            if !(0..152i32).contains(&py) {
                continue;
            }
            let sy = sy0 + if vflip { sh - 1 - y } else { y };
            let row_off = sy * sheet_w;
            for x in 0..sw {
                let px = dst_x + x as i32;
                if !(0..WIDTH as i32).contains(&px) {
                    continue;
                }
                let sx = sx0 + if hflip { sw - 1 - x } else { x };
                let si = (row_off + sx) * 4;
                let sa = src[si + 3];
                if sa == 0 {
                    continue;
                }
                let eff_a = if alpha == 255 {
                    sa
                } else {
                    ((u16::from(sa) * u16::from(alpha)) / 255) as u8
                };
                self.put_pixel(px, py, [src[si], src[si + 1], src[si + 2], eff_a]);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn blit_subrect_tinted(
        &mut self,
        src: &[u8],
        sheet_w: usize,
        sx0: usize,
        sy0: usize,
        sw: usize,
        sh: usize,
        dst_x: i32,
        dst_y: i32,
        hflip: bool,
        vflip: bool,
        tint: Rgba,
        alpha: u8,
    ) {
        if alpha == 0 || sw == 0 || sh == 0 || sheet_w == 0 {
            return;
        }
        let Some(row_bytes) = sheet_w.checked_mul(4) else {
            return;
        };
        let sheet_h = src.len() / row_bytes;
        let Some(sx1) = sx0.checked_add(sw) else {
            return;
        };
        let Some(sy1) = sy0.checked_add(sh) else {
            return;
        };
        if sx1 > sheet_w || sy1 > sheet_h {
            return;
        }
        for y in 0..sh {
            let py = dst_y + y as i32;
            if !(0..152i32).contains(&py) {
                continue;
            }
            let sy = sy0 + if vflip { sh - 1 - y } else { y };
            let row_off = sy * sheet_w;
            for x in 0..sw {
                let px = dst_x + x as i32;
                if !(0..WIDTH as i32).contains(&px) {
                    continue;
                }
                let sx = sx0 + if hflip { sw - 1 - x } else { x };
                let si = (row_off + sx) * 4;
                let sa = src[si + 3];
                if sa == 0 {
                    continue;
                }
                let eff_a = ((u16::from(sa) * u16::from(alpha)) / 255) as u8;
                let r = ((u16::from(src[si]) * 128 + u16::from(tint[0]) * 127) / 255) as u8;
                let g = ((u16::from(src[si + 1]) * 128 + u16::from(tint[1]) * 127) / 255) as u8;
                let b = ((u16::from(src[si + 2]) * 128 + u16::from(tint[2]) * 127) / 255) as u8;
                self.put_pixel(px, py, [r, g, b, eff_a]);
            }
        }
    }

    pub fn blit_card_fx(
        &mut self,
        src: &[u8],
        src_w: usize,
        src_h: usize,
        dst_x: i32,
        dst_y: i32,
        fx: CardFx,
    ) {
        for y in 0..src_h {
            let py = dst_y + y as i32;
            if !(0..152i32).contains(&py) {
                continue;
            }
            for x in 0..src_w {
                let si = (y * src_w + x) * 4;
                let a = src[si + 3];
                if a == 0 {
                    continue;
                }
                let px = dst_x + x as i32;
                if !(0..WIDTH as i32).contains(&px) {
                    continue;
                }
                let color = match fx {
                    CardFx::Normal | CardFx::Static => [src[si], src[si + 1], src[si + 2], a],
                    CardFx::Dim(level) => {
                        let l = u16::from(level);
                        let inv = 255 - l;
                        let bg = [36u16, 38, 46];
                        [
                            ((u16::from(src[si]) * l + bg[0] * inv) / 255) as u8,
                            ((u16::from(src[si + 1]) * l + bg[1] * inv) / 255) as u8,
                            ((u16::from(src[si + 2]) * l + bg[2] * inv) / 255) as u8,
                            a,
                        ]
                    }
                    CardFx::RedFlash => [
                        ((u16::from(src[si]) * 64 + 232 * 191) / 255) as u8,
                        ((u16::from(src[si + 1]) * 64 + 28 * 191) / 255) as u8,
                        ((u16::from(src[si + 2]) * 64 + 24 * 191) / 255) as u8,
                        a,
                    ],
                };
                self.put_pixel(px, py, color);
            }
        }
    }
}

/// Top HUD `(top_tile, bot_tile)` indices relative to `0x30D800` for TURN digits `0..=9`.
const TURN_DIGITS: [(usize, usize); 10] = [
    (8, 9),   // 0
    (10, 11), // 1
    (12, 13), // 2
    (14, 15), // 3
    (16, 17), // 4
    (18, 19), // 5
    (18, 20), // 6
    (21, 22), // 7
    (23, 20), // 8
    (24, 25), // 9
];

/// Top HUD `(top_tile, bot_tile)` offsets within a 16-tile color block (`White=30`, `Blue=46`, `Red=62`).
const HP_DIGITS: [(usize, usize); 10] = [
    (0, 1),   // 0
    (2, 3),   // 1
    (4, 5),   // 2
    (6, 7),   // 3
    (8, 9),   // 4
    (10, 7),  // 5
    (11, 1),  // 6
    (12, 13), // 7
    (14, 1),  // 8
    (15, 7),  // 9
];

/// Render a complete 240x160 GBA Battle Chip GP frame.
pub fn render_scene(
    assets: &mut GpAssets,
    font: &mut PixelFont,
    scene: &RenderScene,
    frame: &mut Frame,
) {
    // 1. Layer 0: Full-height scrolling animated BG2 OR ROM horizontal speedlines (`y = 0..152`).
    if let Some(speed) = scene.speedlines {
        draw_speedlines(assets, speed, scene.tick, frame);
    } else {
        draw_background(assets, scene.bg_id, scene.tick, scene.shake_x, scene.shake_y, frame);
    }

    if let Some(fade) = scene.bg_fade
        && fade.alpha != 0
    {
        let rgb = match fade.tone {
            BgFadeTone::White => 255,
            BgFadeTone::Black => 0,
        };
        frame.fill_rect(0, 0, WIDTH as i32, 152, [rgb, rgb, rgb, fade.alpha]);
    }

    // 2. Layer 1: Dynamic 240x32 battle stage floor (`y = 68..100`, fields 0..6, edge-extended on shake).
    let stage = usize::from(scene.stage.min(6));
    draw_stage_floor(&assets.floors[stage].rgba, scene.shake_x, scene.shake_y, frame);

    // 2b. Behind-Navi ROM VFX layer (`z_prio > 0`).
    draw_rom_vfx_layer(assets, &scene.rom_vfx, true, scene.shake_x, scene.shake_y, frame);

    // 3. Layer 2: Unclipped Left & Right Navis at authentic GBA anchors `(60, 80)` & `(180, 80)`,
    //    plus persistent ROM `obj[5]` active defenses (`cat 3`) or fallback stage summons/barriers.
    for side in [Side::Left, Side::Right] {
        let i = side as usize;
        let f = &scene.fighters[i];
        let anchor_x = if side == Side::Left { 60 } else { 180 } + f.offset_x + scene.shake_x;
        let anchor_y = 80 + f.offset_y + scene.shake_y;
        let hflip = side == Side::Right;

        // Draw Navi OBJ sprite unclipped directly onto the 240x160 arena (with Invis ghosting / StoneBody tint).
        if f.visible
            && let Some(sprite) = assets.navi(f.navi_id)
        {
            let tok = usize::from(f.pose_token).min(sprite.poses.len().saturating_sub(1));
            let pose = &sprite.poses[tok];
            let dst_x = if hflip {
                // GBA OAM HFLIP pivots around `anchor_x` (`sx = anchor_x - dx`).
                anchor_x + 1 - pose.origin_x - pose.width as i32
            } else {
                anchor_x + pose.origin_x
            };
            let dst_y = anchor_y + pose.origin_y;
            let elec_tint = f.paralyzed && (scene.tick / 6).is_multiple_of(2);
            let stone_body = matches!(f.defense_visual, Some(DefenseVisual::StoneBody));
            let navi_alpha = if matches!(f.defense_visual, Some(DefenseVisual::Invisible)) {
                if (scene.tick / 3).is_multiple_of(2) {
                    108
                } else {
                    152
                }
            } else {
                255
            };
            frame.blit_rgba_styled(
                &pose.rgba,
                pose.width,
                pose.height,
                dst_x,
                dst_y,
                hflip,
                f.hit_flash,
                elec_tint,
                stone_body,
                navi_alpha,
            );
        }

        // Draw authentic ROM `obj[5]` (`cat 3`) active defense sprite when available;
        // fall back to legacy sheet overlays only for non-`def_action == 2` visuals.
        if let Some(slot) = f.rom_defense {
            draw_rom_defense(
                assets,
                side,
                f.navi_id,
                f.visible,
                slot,
                scene.shake_x,
                scene.shake_y,
                frame,
            );
        } else if let Some(vis) = f.defense_visual {
            match vis {
                DefenseVisual::Barrier { tint, is_bubble } if f.visible => {
                    draw_barrier_sphere(assets, anchor_x, anchor_y, tint, is_bubble, scene.tick, frame);
                }
                DefenseVisual::Summon(kind) => {
                    draw_stage_summon(assets, side, kind, scene.shake_x, scene.shake_y, scene.tick, frame);
                }
                DefenseVisual::Barrier { .. } | DefenseVisual::Invisible | DefenseVisual::StoneBody => {}
            }
        }
    }

    // 3b. Layer 2.5: Front-of-Navi authentic ROM VFX (`z_prio <= 0`) + remaining choreographed stage VFX.
    draw_rom_vfx_layer(assets, &scene.rom_vfx, false, scene.shake_x, scene.shake_y, frame);
    for fx in &scene.vfx {
        draw_stage_vfx(assets, *fx, scene.shake_x, scene.shake_y, scene.tick, frame);
    }

    // 3c. GUARD badges & ROM `8x8` floating damage digits rendered cleanly above stage VFX.
    for side in [Side::Left, Side::Right] {
        let i = side as usize;
        let f = &scene.fighters[i];
        let anchor_x = if side == Side::Left { 60 } else { 180 } + f.offset_x + scene.shake_x;

        if let Some(chip_id) = f.defense_chip {
            draw_guard_badge(assets, frame, side, chip_id, f.guard_fly_in);
        }
        for popup in &f.popups {
            draw_damage_popup(assets, font, anchor_x, *popup, frame);
        }
    }

    // 4. Layer 3: Top GBA HUD (`y = 0..16`).
    draw_top_hud(assets, scene, frame);

    // 5. Layer 4: Official GBA ribbon banners (`y = 53`) with semi-transparent trailing echoes.
    if let Some(banner) = scene.banner {
        draw_banner(assets, banner, frame);
    }

    // 6. Layer 5: Dual `PROGRAM DECK` route-selection boards (`y = 72..152`) OR Bottom Dialogue Box (`y = 88..152`).
    if let Some(deck) = &scene.deck_selection {
        draw_program_deck(assets, deck, scene.tick, frame);
    } else {
        draw_dialog_box(assets, font, scene, frame);
    }

    // 7. Layer 6: Full-height Operator Slot-In Cut-In portrait & screen flash (`y = 0..152`).
    if let Some(cut_in) = scene.cut_in {
        draw_cut_in(assets, cut_in, frame);
    }

    // 8. Layer 7: Bottom GBA Slot-In Gauge / Native Slot-In Entry Bar (`y = 152..160`).
    draw_gauge_bar(assets, scene, frame);
    if scene.slot_flash_alpha != 0 {
        frame.fill_rect(0, 0, WIDTH as i32, HEIGHT as i32, [255, 255, 255, scene.slot_flash_alpha]);
    }
}

fn draw_damage_popup(
    assets: &GpAssets,
    font: &mut PixelFont,
    anchor_x: i32,
    popup: DamagePopup,
    frame: &mut Frame,
) {
    if popup.elapsed >= 42 {
        return;
    }
    match popup.kind {
        PopupKind::Damage(amount) | PopupKind::Heal(amount) => {
            let pal = if matches!(popup.kind, PopupKind::Heal(_)) {
                &assets.damage_digits.pal_heal
            } else {
                &assets.damage_digits.pal_damage
            };
            let text = amount.to_string();
            let count = text.len() as i32;
            let pitch = if popup.lethal { 5 } else { 7 };
            let total_w = (count - 1) * pitch + 8;
            let start_x = anchor_x + popup.offset_x - if popup.lethal { 3 + count * 5 / 2 } else { total_w / 2 };
            // Authentic GBA vertical anchor right over the Navi's torso/feet (`y = 66`),
            // with per-digit 2-frame staggered parabolic hop (`sheet_big_hit.png` row 6).
            let base_y = if popup.lethal { 73 } else { 66 + popup.offset_y };

            for (idx, ch) in text.bytes().enumerate() {
                let d = usize::from(ch.saturating_sub(b'0')).min(9);
                let stagger = (idx as u32) * 2;
                if !popup.lethal && popup.elapsed < stagger {
                    continue;
                }
                let dt = popup.elapsed.saturating_sub(stagger);
                let hop = if popup.lethal {
                    // A89J: both digits start visible and the first rises 20 pixels.
                    const RISE: [i32; 22] = [
                        0, 0, 4, 7, 10, 13, 15, 17, 18, 19, 20, 20, 20, 19, 18, 17, 15, 13, 11, 8, 5, 2,
                    ];
                    -RISE.get(dt as usize).copied().unwrap_or(0)
                } else if dt < 14 {
                    // Parabolic arc peaking at -10px at dt=6, landing cleanly at 0.
                    let x = dt as i32 - 6;
                    -(10 - (x * x * 10) / 36).max(0)
                } else if dt < 20 {
                    // Subtle secondary 3px rebound bounce.
                    let x = dt as i32 - 17;
                    -(3 - (x * x * 3) / 9).max(0)
                } else {
                    0
                };
                frame.draw_tile(
                    &assets.damage_digits.digits[d],
                    pal,
                    start_x + idx as i32 * pitch,
                    base_y + hop,
                    false,
                    false,
                );
            }
        }
        PopupKind::Badge(word) => {
            let lift = (popup.elapsed as i32 / 3).min(10);
            let color = if word == "GUARD" {
                [120, 228, 255, 255]
            } else {
                [235, 235, 255, 255]
            };
            font.draw_popup(
                &mut frame.rgba,
                WIDTH,
                HEIGHT,
                anchor_x + popup.offset_x,
                (44 + popup.offset_y - lift).max(18),
                color,
                [16, 16, 24, 255],
                word,
            );
        }
    }
}

/// Compute all `N` scanlines of GBA HBlank `BG2HOFS` for Slot-In speedlines.
///
/// Exact match to `A89J 0x0800C3B0` (`0x3D` Blue, Left/P1) and `0x0800C460` (`0x3E` Orange, Right/P2),
/// byte-identical in `A89E` (`0x0800C600` / `0x0800C6B0`). `BG2VOFS` is always `0`.
pub(crate) fn speedline_scanline_hofs<const N: usize>(kind: SpeedlineBg, frame_counter: u16) -> [u8; N] {
    let is_orange = kind == SpeedlineBg::Orange;
    let base = frame_counter.wrapping_shl(2);
    let mut r3 = base;
    let mut out = [0u8; N];
    for (y, slot) in out.iter_mut().enumerate() {
        if (y & 0x1F) == 0 {
            let shift = if is_orange { 2 } else { 1 };
            r3 = base.wrapping_add((y as u16).wrapping_shl(shift));
        }
        let delta = match (y & 0x1C) >> 2 {
            0 => r3 >> 2,
            2 => r3 >> 4,
            4 => r3 >> 3,
            6 => (r3 >> 2).wrapping_add(r3 >> 3),
            _ => 0,
        };
        r3 = r3.wrapping_add(delta);
        // Blue (0x3D, Left/P1): `(255 - r3) & 0xFF` decreases each frame -> scrolls left-to-right.
        // Orange (0x3E, Right/P2): `r3 & 0xFF` increases each frame -> scrolls right-to-left.
        *slot = if is_orange {
            (r3 & 0xFF) as u8
        } else {
            (255u16.wrapping_sub(r3) & 0xFF) as u8
        };
    }
    out
}

fn draw_speedlines(assets: &GpAssets, kind: SpeedlineBg, tick: u64, frame: &mut Frame) {
    let strip = match kind {
        SpeedlineBg::Blue => &assets.vfx.speed_blue,
        SpeedlineBg::Orange => &assets.vfx.speed_orange,
    };
    let hofs = speedline_scanline_hofs::<152>(kind, tick as u16);
    let sw = strip.width; // 256
    for (y, &ox) in hofs.iter().enumerate() {
        let row_src = (y & 7) * sw;
        let row_dst = y * WIDTH;
        let ox = usize::from(ox);
        for x in 0..WIDTH {
            let sx = (x + ox) & 255;
            let si = (row_src + sx) * 4;
            let di = (row_dst + x) * 4;
            frame.rgba[di..di + 4].copy_from_slice(&strip.rgba[si..si + 4]);
        }
    }
}

fn draw_barrier_sphere(
    assets: &GpAssets,
    anchor_x: i32,
    anchor_y: i32,
    tint: Rgba,
    is_bubble: bool,
    tick: u64,
    frame: &mut Frame,
) {
    let cx = anchor_x;
    let cy = anchor_y - 22;
    let pulse = if (tick / 12).is_multiple_of(2) { 0i32 } else { 1i32 };

    if is_bubble {
        // Authentic BubbleWrap translucent cyan-white sphere (`01:28_bubblewrap.png`):
        // crisp 1px outer white/sky-blue rim, soft translucent cyan fill, top-right specular sheen.
        let r = 24 + pulse;
        let r2 = r * r;
        let inner_r2 = (r - 1) * (r - 1);
        for dy in -r..=r {
            let py = cy + dy;
            if !(16..152).contains(&py) {
                continue;
            }
            for dx in -r..=r {
                let d2 = dx * dx + dy * dy;
                if d2 > r2 {
                    continue;
                }
                let px = cx + dx;
                if !(0..WIDTH as i32).contains(&px) {
                    continue;
                }
                if d2 >= inner_r2 {
                    frame.put_pixel(px, py, [232, 248, 255, 224]);
                } else {
                    // Top-right glossy crescent highlight inside bubble rim.
                    let hi = dx >= 6 && dy <= -6 && d2 >= (r - 6) * (r - 6) && d2 <= (r - 2) * (r - 2);
                    if hi {
                        frame.put_pixel(px, py, [255, 255, 255, 196]);
                    } else {
                        frame.put_pixel(px, py, [120, 208, 255, 42]);
                    }
                }
            }
        }
        return;
    }

    // Authentic ROM patterned Barrier / Aura sphere (`0x42B6B8` `32x32` at `(32, 0)`) tinted by element/tier,
    // surrounded by a subtle translucent 4-quadrant ROM ring (`0x43460C`).
    let ring = &assets.vfx.barrier_ring;
    let alpha = if (tick / 8).is_multiple_of(2) { 108 } else { 132 };
    frame.blit_subrect_tinted(
        ring.variant(0),
        ring.width,
        32,
        0,
        32,
        32,
        cx - 16,
        cy - 16,
        false,
        false,
        tint,
        alpha,
    );
    let ret = &assets.vfx.reticle_ui;
    let q_off = 16 + pulse;
    for (hf, vf, ox, oy) in [
        (false, false, -q_off, -q_off),
        (true, false, q_off - 16, -q_off),
        (false, true, -q_off, q_off - 16),
        (true, true, q_off - 16, q_off - 16),
    ] {
        frame.blit_subrect_tinted(
            ret.variant(0),
            ret.width,
            48,
            16,
            16,
            16,
            cx + ox,
            cy + oy,
            hf,
            vf,
            tint,
            176,
        );
    }
}

fn draw_stage_summon(
    assets: &GpAssets,
    side: Side,
    kind: SummonKind,
    shake_x: i32,
    shake_y: i32,
    tick: u64,
    frame: &mut Frame,
) {
    let sx = if side == Side::Left { 98 } else { 142 } + shake_x;
    let floor_y = 82 + shake_y;
    let hflip = side == Side::Right;

    match kind {
        SummonKind::Guardian { angry } => {
            if angry {
                let g = &assets.vfx.guardian_angry;
                let fy = if (tick / 3).is_multiple_of(2) { 0 } else { 32 };
                frame.blit_subrect(
                    g.variant(0),
                    g.width,
                    0,
                    fy,
                    32,
                    32,
                    sx - 16,
                    floor_y - 30,
                    hflip,
                    false,
                    255,
                );
            } else {
                let g = &assets.vfx.rockcube_guardian;
                frame.blit_subrect(
                    g.variant(0),
                    g.width,
                    32,
                    0,
                    24,
                    32,
                    sx - 12,
                    floor_y - 30,
                    hflip,
                    false,
                    255,
                );
            }
        }
        SummonKind::RockCube => {
            let g = &assets.vfx.rockcube_guardian;
            frame.blit_subrect(
                g.variant(0),
                g.width,
                0,
                0,
                32,
                32,
                sx - 16,
                floor_y - 30,
                false,
                false,
                255,
            );
        }
        SummonKind::Prism => {
            let p = &assets.vfx.prism;
            const FRAMES: [(usize, usize); 4] = [(0, 0), (32, 0), (0, 32), (32, 32)];
            let (fx, fy) = FRAMES[((tick / 6) as usize) % FRAMES.len()];
            frame.blit_subrect(
                p.variant(0),
                p.width,
                fx,
                fy,
                32,
                32,
                sx - 16,
                floor_y - 30,
                false,
                false,
                255,
            );
        }
        SummonKind::TimeBomb => {
            let ret = &assets.vfx.reticle_ui;
            let bob = if (tick / 10).is_multiple_of(2) { 0 } else { -2 };
            let orb_x = if (tick / 6).is_multiple_of(2) { 0 } else { 24 };
            frame.blit_subrect(
                ret.variant(0),
                ret.width,
                orb_x,
                0,
                8,
                8,
                sx - 4,
                floor_y - 16 + bob,
                false,
                false,
                255,
            );
            let ring_x = if (tick / 8).is_multiple_of(2) { 48 } else { 32 };
            frame.blit_subrect_tinted(
                ret.variant(0),
                ret.width,
                ring_x,
                16,
                16,
                16,
                sx - 8,
                floor_y - 20 + bob,
                false,
                false,
                [255, 96, 48, 255],
                144,
            );
        }
        SummonKind::ElementalOrb(elem) => {
            let bob = match (tick / 8) % 4 {
                1 => -2,
                2 => -3,
                3 => -2,
                _ => 0,
            };
            match elem {
                1 => {
                    let f = &assets.vfx.fire_burst;
                    let idx = ((tick / 5) as usize) & 3;
                    frame.blit_subrect(
                        f.variant(0),
                        f.width,
                        (idx & 1) * 32,
                        (idx >> 1) * 32,
                        32,
                        32,
                        sx - 16,
                        floor_y - 28 + bob,
                        hflip,
                        false,
                        220,
                    );
                }
                2 => {
                    let a = &assets.vfx.aqua_wave;
                    frame.blit_subrect(
                        a.variant(0),
                        a.width,
                        32,
                        0,
                        16,
                        16,
                        sx - 8,
                        floor_y - 22 + bob,
                        false,
                        false,
                        240,
                    );
                }
                4 => {
                    let c = &assets.vfx.chargespark;
                    const ELEC_FRAMES: [(usize, usize); 4] = [(64, 0), (96, 0), (32, 32), (64, 32)];
                    let (fx, fy) = ELEC_FRAMES[((tick / 4) as usize) & 3];
                    frame.blit_subrect(
                        c.variant(0),
                        c.width,
                        fx,
                        fy,
                        32,
                        32,
                        sx - 16,
                        floor_y - 28 + bob,
                        false,
                        false,
                        230,
                    );
                }
                _ => {
                    let sh = &assets.vfx.shockwave;
                    frame.blit_subrect(
                        sh.variant(0),
                        sh.width,
                        80,
                        64,
                        16,
                        16,
                        sx - 8,
                        floor_y - 22 + bob,
                        false,
                        false,
                        235,
                    );
                }
            }
        }
    }
}

fn draw_elemental_hit_burst(
    assets: &GpAssets,
    cx: i32,
    cy: i32,
    dt: u32,
    element: u8,
    frame: &mut Frame,
) {
    if dt >= 16 {
        return;
    }
    // 4 ROM palettes on `hit_splash` (0x4301B0): 0=Wood Green, 1=Elec Yellow, 2=Aqua Blue, 3=Fire Red.
    let splash_pal = match element {
        3 => 0,
        4 => 1,
        2 => 2,
        _ => 3,
    };
    let sp = &assets.vfx.hit_splash;
    let alpha = if dt < 10 { 255 } else { ((16 - dt) * 42).min(255) as u8 };
    // Symmetrical mirrored half-burst from `(0..32, 32..64)` forms a crisp 48x32 impact star.
    if dt < 12 {
        let sy = if dt < 4 { 0 } else { 32 };
        frame.blit_subrect(
            sp.variant(splash_pal),
            sp.width,
            0,
            sy,
            24,
            32,
            cx - 24,
            cy - 16,
            false,
            false,
            alpha,
        );
        frame.blit_subrect(
            sp.variant(splash_pal),
            sp.width,
            0,
            sy,
            24,
            32,
            cx,
            cy - 16,
            true,
            false,
            alpha,
        );
    }

    // Expanding ROM smoke/explosion cloud ring (`0x42D7B4`, 4 frames at 32x32, 4 palettes).
    let smoke_pal = match element {
        2 => 2, // Cyan
        1 | 5 => 3, // Pink/Hot
        3 => 1, // Purple/Dark contrast
        _ => 0, // Neutral gray
    };
    let sm = &assets.vfx.smoke_ring;
    let s_idx = ((dt / 4) as usize).min(3);
    frame.blit_subrect(
        sm.variant(smoke_pal),
        sm.width,
        (s_idx & 1) * 32,
        (s_idx >> 1) * 32,
        32,
        32,
        cx - 16,
        cy - 16,
        false,
        false,
        alpha,
    );
}

fn draw_stage_vfx(
    assets: &GpAssets,
    fx: StageVfx,
    shake_x: i32,
    shake_y: i32,
    tick: u64,
    frame: &mut Frame,
) {
    let atk_x = if fx.attacker == Side::Left { 60 } else { 180 } + shake_x;
    let tgt_x = if fx.target == Side::Left { 60 } else { 180 } + shake_x;
    let dir: i32 = if fx.attacker == Side::Left { 1 } else { -1 };
    let hflip = fx.attacker == Side::Right;
    let mid_y = 62 + shake_y;
    let hits = fx.hits.max(1);
    const MULTI_STRIDE: u32 = 7;

    match fx.kind {
        StageVfxKind::ShotBolt => {
            let launch = fx.contact.saturating_sub(10);
            // Muzzle flare at launch
            if fx.elapsed >= launch && fx.elapsed < launch + 7 {
                let sb = &assets.vfx.shot_beam;
                frame.blit_subrect(
                    sb.variant(0),
                    sb.width,
                    0,
                    0,
                    32,
                    16,
                    atk_x + dir * 16 - 16,
                    mid_y - 8,
                    hflip,
                    false,
                    240,
                );
            }
            // Fast projectile flight from attacker to target (repeats per strike on Vulcan/Needles).
            let ret = &assets.vfx.reticle_ui;
            let orb_col = match fx.element {
                1 | 5 => 0,
                3 => 8,
                2 => 16,
                4 => 24,
                _ => 16,
            };
            for k in 0..hits {
                let arrive = fx.contact + k * MULTI_STRIDE;
                let depart = arrive.saturating_sub(10);
                if fx.elapsed >= depart && fx.elapsed <= arrive {
                    let span = (arrive - depart).max(1) as i32;
                    let p = (fx.elapsed - depart) as i32;
                    let start_x = atk_x + dir * 18;
                    let x = start_x + ((tgt_x - start_x) * p) / span;
                    let y = mid_y + if hits > 1 { ((k as i32 % 3) - 1) * 5 } else { 0 };
                    // Motion trail echoes + lead orb
                    for (step, a) in [(2, 96u8), (1, 160u8), (0, 255u8)] {
                        let tx = x - dir * step * 9;
                        frame.blit_subrect(
                            ret.variant(0),
                            ret.width,
                            orb_col,
                            0,
                            8,
                            8,
                            tx - 4,
                            y - 4,
                            false,
                            false,
                            a,
                        );
                    }
                }
                if fx.connected && fx.elapsed >= arrive {
                    draw_elemental_hit_burst(
                        assets,
                        tgt_x,
                        mid_y + ((k as i32 % 3) - 1) * 4,
                        fx.elapsed - arrive,
                        fx.element,
                        frame,
                    );
                }
            }
        }
        StageVfxKind::SwordSlash { pal_idx } => {
            // Crisp 3-frame razor-sharp anime slash wave (`0x3C6E70`, 112x64) tinted by sword element.
            let sw = &assets.vfx.sword_slash;
            const FRAMES: [(usize, usize); 3] = [(0, 0), (0, 32), (32, 0)];
            const TINTS: [Rgba; 9] = [
                [176, 244, 255, 255], // 0: Cyan (Sword/WideSwrd/HeroSwrd)
                [216, 128, 255, 255], // 1: Purple (Muramasa)
                [255, 240, 96, 255],  // 2: Yellow (ElecSwrd)
                [255, 136, 216, 255], // 3: Pink (StepSwrd / Sonic)
                [96, 196, 255, 255],  // 4: Blue (AquaSwrd)
                [255, 144, 56, 255],  // 5: Orange (FireSwrd)
                [248, 252, 255, 255], // 6: White (VarSwrd)
                [255, 248, 160, 255], // 7: Pale Yellow
                [112, 244, 128, 255], // 8: Green (BambSwrd)
            ];
            let start = fx.contact.saturating_sub(4);
            if fx.elapsed >= start && fx.elapsed < start + 15 {
                let dt = fx.elapsed - start;
                let (sx, sy) = FRAMES[((dt / 5) as usize).min(2)];
                let alpha = if dt < 10 { 245 } else { ((15 - dt) * 48).min(245) as u8 };
                let sweep_x = tgt_x - 16 - dir * 4 + (dt.min(6) as i32) * dir;
                let sweep_y = mid_y - 18 + (dt.min(6) as i32);
                if pal_idx == 0 {
                    frame.blit_subrect(
                        sw.variant(0),
                        sw.width,
                        sx,
                        sy,
                        32,
                        32,
                        sweep_x,
                        sweep_y,
                        hflip,
                        false,
                        alpha,
                    );
                } else {
                    frame.blit_subrect_tinted(
                        sw.variant(0),
                        sw.width,
                        sx,
                        sy,
                        32,
                        32,
                        sweep_x,
                        sweep_y,
                        hflip,
                        false,
                        TINTS[pal_idx.min(TINTS.len() - 1)],
                        alpha,
                    );
                }
            }
            if fx.connected && fx.elapsed >= fx.contact {
                for k in 0..hits {
                    let arrive = fx.contact + k * MULTI_STRIDE;
                    if fx.elapsed >= arrive {
                        draw_elemental_hit_burst(
                            assets,
                            tgt_x,
                            mid_y,
                            fx.elapsed - arrive,
                            fx.element,
                            frame,
                        );
                    }
                }
            }
        }
        StageVfxKind::YoYoBlade { pal_idx } => {
            let yy = &assets.vfx.yoyo;
            const FRAMES: [(usize, usize); 3] = [(0, 0), (32, 0), (0, 32)];
            let depart = fx.contact.saturating_sub(14);
            let last_hit = fx.contact + (hits - 1) * MULTI_STRIDE;
            let ret_end = last_hit + 14;
            if fx.elapsed >= depart && fx.elapsed < ret_end {
                let x = if fx.elapsed < fx.contact {
                    let span = (fx.contact - depart).max(1) as i32;
                    let p = (fx.elapsed - depart) as i32;
                    atk_x + dir * 14 + ((tgt_x - (atk_x + dir * 14)) * p) / span
                } else if fx.elapsed <= last_hit + 4 {
                    tgt_x + if ((fx.elapsed / 2) & 1) == 0 { -3 } else { 3 }
                } else {
                    let span = (ret_end - (last_hit + 4)).max(1) as i32;
                    let p = (fx.elapsed - (last_hit + 4)) as i32;
                    tgt_x + ((atk_x - tgt_x) * p) / span
                };
                let (sx, sy) = FRAMES[((fx.elapsed / 2) as usize) % FRAMES.len()];
                frame.blit_subrect(
                    yy.variant(pal_idx),
                    yy.width,
                    sx,
                    sy,
                    32,
                    32,
                    x - 16,
                    mid_y - 12,
                    hflip,
                    false,
                    255,
                );
            }
            if fx.connected {
                for k in 0..hits {
                    let arrive = fx.contact + k * MULTI_STRIDE;
                    if fx.elapsed >= arrive {
                        // Authentic green hit-splash seen on Yo-Yo 3 (`01:32`).
                        draw_elemental_hit_burst(
                            assets,
                            tgt_x,
                            mid_y - 2 + ((k as i32 % 3) - 1) * 4,
                            fx.elapsed - arrive,
                            3,
                            frame,
                        );
                    }
                }
            }
        }
        StageVfxKind::FireBreath => {
            let fb = &assets.vfx.fire_burst;
            let start = fx.contact.saturating_sub(14);
            // 3 staggered flame pillars marching across the arena floor (`01:36_firebreath.png`).
            for wave in 0..3u32 {
                let w_start = start + wave * 4;
                if fx.elapsed >= w_start && fx.elapsed < w_start + 22 {
                    let dt = fx.elapsed - w_start;
                    let frac = (dt.min(14) as i32) * 100 / 14;
                    let x = atk_x + dir * 20 + ((tgt_x - (atk_x + dir * 20)) * frac) / 100;
                    let fidx = ((dt / 3 + wave) as usize) & 3;
                    let alpha = if dt < 16 { 255 } else { ((22 - dt) * 42).min(255) as u8 };
                    frame.blit_subrect(
                        fb.variant(0),
                        fb.width,
                        (fidx & 1) * 32,
                        (fidx >> 1) * 32,
                        32,
                        32,
                        x - 16,
                        mid_y - 12 + (wave as i32 - 1) * 3,
                        hflip,
                        false,
                        alpha,
                    );
                }
            }
            if fx.connected {
                for k in 0..hits {
                    let arrive = fx.contact + k * MULTI_STRIDE;
                    if fx.elapsed >= arrive {
                        draw_elemental_hit_burst(assets, tgt_x, mid_y, fx.elapsed - arrive, 1, frame);
                    }
                }
            }
        }
        StageVfxKind::ElecStrike { lightning } => {
            if lightning {
                // Full-height jagged yellow lightning crashing from top of arena onto target (`00:46_lightning.png`).
                let lt = &assets.vfx.lightning;
                let start = fx.contact.saturating_sub(4);
                if fx.elapsed >= start && fx.elapsed < start + 22 {
                    let dt = fx.elapsed - start;
                    let bx = if (dt / 2).is_multiple_of(2) { 0 } else { 16 };
                    let alpha = if dt < 16 { 255 } else { ((22 - dt) * 42).min(255) as u8 };
                    frame.blit_subrect(
                        lt.variant(0),
                        lt.width,
                        bx,
                        0,
                        16,
                        64,
                        tgt_x - 8,
                        16 + shake_y,
                        (dt / 3).is_multiple_of(2),
                        false,
                        alpha,
                    );
                    // Secondary thin gold fork
                    frame.blit_subrect(
                        lt.variant(0),
                        lt.width,
                        32,
                        0,
                        8,
                        64,
                        tgt_x + if (dt & 2) == 0 { 6 } else { -12 },
                        18 + shake_y,
                        false,
                        false,
                        (alpha as u16 * 3 / 4) as u8,
                    );
                }
            } else {
                // Crackling ChargeSpark electric rings travelling across arena (`00:18_chargespark.png`).
                let cs = &assets.vfx.chargespark;
                const ELEC_FRAMES: [(usize, usize); 4] = [(64, 0), (96, 0), (32, 32), (64, 32)];
                let depart = fx.contact.saturating_sub(14);
                if fx.elapsed >= depart && fx.elapsed < fx.contact + 14 {
                    let dt = fx.elapsed - depart;
                    let span = (fx.contact - depart).max(1) as i32;
                    let p = (dt as i32).min(span);
                    let x = atk_x + dir * 16 + ((tgt_x - (atk_x + dir * 16)) * p) / span;
                    let (sx, sy) = ELEC_FRAMES[((dt / 2) as usize) & 3];
                    let alpha = if fx.elapsed < fx.contact + 8 {
                        255
                    } else {
                        ((fx.contact + 14 - fx.elapsed) * 42).min(255) as u8
                    };
                    frame.blit_subrect(
                        cs.variant(0),
                        cs.width,
                        sx,
                        sy,
                        32,
                        32,
                        x - 16,
                        mid_y - 16,
                        hflip,
                        false,
                        alpha,
                    );
                }
            }
            if fx.connected {
                for k in 0..hits {
                    let arrive = fx.contact + k * MULTI_STRIDE;
                    if fx.elapsed >= arrive {
                        draw_elemental_hit_burst(assets, tgt_x, mid_y, fx.elapsed - arrive, 4, frame);
                    }
                }
            }
        }
        StageVfxKind::AquaWave => {
            let aq = &assets.vfx.aqua_wave;
            let depart = fx.contact.saturating_sub(14);
            for drop_i in 0..3u32 {
                let ds = depart + drop_i * 3;
                let arrive = fx.contact + drop_i * 3;
                if fx.elapsed >= ds && fx.elapsed <= arrive + 4 {
                    let span = (arrive - ds).max(1) as i32;
                    let p = (fx.elapsed - ds).min(arrive - ds) as i32;
                    let x = atk_x + dir * 14 + ((tgt_x - (atk_x + dir * 14)) * p) / span;
                    let arc = -((p * (span - p) * 28) / (span * span).max(1));
                    let sx = 32 + (drop_i as usize % 3) * 16;
                    frame.blit_subrect(
                        aq.variant(0),
                        aq.width,
                        sx,
                        0,
                        16,
                        16,
                        x - 8,
                        mid_y - 8 + arc,
                        false,
                        false,
                        255,
                    );
                }
            }
            if fx.connected {
                for k in 0..hits {
                    let arrive = fx.contact + k * MULTI_STRIDE;
                    if fx.elapsed >= arrive {
                        draw_elemental_hit_burst(assets, tgt_x, mid_y, fx.elapsed - arrive, 2, frame);
                    }
                }
            }
        }
        StageVfxKind::WoodBurst => {
            let ret = &assets.vfx.reticle_ui;
            let depart = fx.contact.saturating_sub(14);
            for orb_i in 0..4u32 {
                let ds = depart + orb_i * 2;
                if fx.elapsed >= ds && fx.elapsed <= fx.contact + 4 {
                    let span = (fx.contact - ds).max(1) as i32;
                    let p = (fx.elapsed - ds).min(fx.contact - ds) as i32;
                    let x = atk_x + dir * 12 + ((tgt_x - (atk_x + dir * 12)) * p) / span;
                    let wave_y = (((p * 3 + orb_i as i32 * 5) % 12) - 6) * 2;
                    frame.blit_subrect(
                        ret.variant(0),
                        ret.width,
                        8,
                        0,
                        8,
                        8,
                        x - 4,
                        mid_y - 4 + wave_y,
                        false,
                        false,
                        255,
                    );
                }
            }
            if fx.connected {
                for k in 0..hits {
                    let arrive = fx.contact + k * MULTI_STRIDE;
                    if fx.elapsed >= arrive {
                        draw_elemental_hit_burst(assets, tgt_x, mid_y, fx.elapsed - arrive, 3, frame);
                    }
                }
            }
        }
        StageVfxKind::Meteors => {
            // Multiple diagonal falling ROM flaming meteors (`0x3D6844`) + fiery explosions (`01:49_meteors.png`)!
            let mt = &assets.vfx.meteors;
            let fb = &assets.vfx.fire_burst;
            let count = hits;
            const LAND_DX: [i32; 6] = [0, -18, 16, -10, 12, -4];
            const LAND_DY: [i32; 6] = [4, -4, 8, -8, 2, 6];
            for k in 0..count {
                let arrive = fx.contact + k * MULTI_STRIDE;
                let depart = arrive.saturating_sub(14);
                let land_x = tgt_x + LAND_DX[(k as usize) % LAND_DX.len()];
                let land_y = mid_y + 10 + LAND_DY[(k as usize) % LAND_DY.len()];
                if fx.elapsed >= depart && fx.elapsed < arrive {
                    let span = (arrive - depart).max(1) as i32;
                    let p = (fx.elapsed - depart) as i32;
                    // Fall diagonally from high behind the attacker down onto the defender's floor.
                    let start_x = land_x - dir * 72;
                    let start_y = -20i32;
                    let x = start_x + ((land_x - start_x) * p) / span;
                    let y = start_y + ((land_y - start_y) * p) / span;
                    let fidx = ((fx.elapsed / 2 + k) as usize) & 3;
                    frame.blit_subrect(
                        mt.variant(0),
                        mt.width,
                        (fidx & 1) * 32,
                        (fidx >> 1) * 32,
                        32,
                        32,
                        x - 16,
                        y - 16,
                        hflip,
                        false,
                        255,
                    );
                } else if fx.elapsed >= arrive && fx.elapsed < arrive + 16 {
                    let dt = fx.elapsed - arrive;
                    let fidx = ((dt / 3) as usize) & 3;
                    let alpha = if dt < 10 { 255 } else { ((16 - dt) * 42).min(255) as u8 };
                    frame.blit_subrect(
                        fb.variant(0),
                        fb.width,
                        (fidx & 1) * 32,
                        (fidx >> 1) * 32,
                        32,
                        32,
                        land_x - 16,
                        land_y - 20,
                        false,
                        false,
                        alpha,
                    );
                    if fx.connected {
                        draw_elemental_hit_burst(assets, land_x, land_y - 6, dt, 1, frame);
                    }
                }
            }
        }
        StageVfxKind::ShockImpact => {
            let sh = &assets.vfx.shockwave;
            let depart = fx.contact.saturating_sub(14);
            if fx.elapsed >= depart && fx.elapsed < fx.contact {
                let span = (fx.contact - depart).max(1) as i32;
                let p = (fx.elapsed - depart) as i32;
                let x = atk_x + dir * 14 + ((tgt_x - (atk_x + dir * 14)) * p) / span;
                let arc = -((p * (span - p) * 24) / (span * span).max(1));
                frame.blit_subrect(
                    sh.variant(0),
                    sh.width,
                    80,
                    64,
                    16,
                    16,
                    x - 8,
                    mid_y - 8 + arc,
                    false,
                    false,
                    255,
                );
            }
            for k in 0..hits {
                let arrive = fx.contact + k * MULTI_STRIDE;
                if fx.elapsed >= arrive && fx.elapsed < arrive + 15 {
                    let dt = fx.elapsed - arrive;
                    let ring_y = ((dt / 5) as usize).min(2) * 32;
                    let alpha = if dt < 10 { 255 } else { ((15 - dt) * 50).min(255) as u8 };
                    frame.blit_subrect(
                        sh.variant(0),
                        sh.width,
                        0,
                        ring_y,
                        64,
                        32,
                        tgt_x - 32,
                        mid_y - 16,
                        false,
                        false,
                        alpha,
                    );
                    if fx.connected {
                        draw_elemental_hit_burst(assets, tgt_x, mid_y, dt, fx.element, frame);
                    }
                }
            }
        }
        StageVfxKind::LockOnReticle => {
            // Closing 4-corner white-outlined ROM reticle (`0x43460C` at `(56, 8)`) (`01:18_reticle.png`).
            if fx.elapsed < 34 {
                let ret = &assets.vfx.reticle_ui;
                let radius = if fx.elapsed < 12 {
                    28 - ((fx.elapsed as i32 * 12) / 12)
                } else {
                    16 + if (fx.elapsed / 4).is_multiple_of(2) { 0 } else { 1 }
                };
                let alpha = if fx.elapsed < 26 {
                    255
                } else {
                    ((34 - fx.elapsed) * 31).min(255) as u8
                };
                let cy = mid_y - 2;
                for (hf, vf, dx, dy) in [
                    (false, false, -radius - 4, -radius - 4),
                    (true, false, radius - 4, -radius - 4),
                    (false, true, -radius - 4, radius - 4),
                    (true, true, radius - 4, radius - 4),
                ] {
                    frame.blit_subrect(
                        ret.variant(0),
                        ret.width,
                        56,
                        8,
                        8,
                        8,
                        tgt_x + dx,
                        cy + dy,
                        hf,
                        vf,
                        alpha,
                    );
                }
            }
        }
        StageVfxKind::HealAura { is_heal } => {
            if fx.elapsed < 28 {
                let ret = &assets.vfx.reticle_ui;
                let sp = &assets.vfx.hit_splash;
                let pal = if is_heal { 0 } else { 1 };
                let orb_x = if is_heal { 8 } else { 24 };
                let alpha = if fx.elapsed < 20 {
                    220
                } else {
                    ((28 - fx.elapsed) * 28).min(220) as u8
                };
                // Rising sparkle orbs around beneficiary
                const SPARK_DX: [i32; 4] = [-16, 14, -8, 10];
                for (idx, &dx) in SPARK_DX.iter().enumerate() {
                    let lift = ((fx.elapsed as i32 * 2 + idx as i32 * 7) % 36) - 18;
                    frame.blit_subrect(
                        ret.variant(0),
                        ret.width,
                        orb_x,
                        0,
                        8,
                        8,
                        tgt_x + dx - 4,
                        mid_y + 10 - lift,
                        false,
                        false,
                        alpha,
                    );
                }
                if fx.elapsed < 16 {
                    frame.blit_subrect(
                        sp.variant(pal),
                        sp.width,
                        16,
                        64,
                        16,
                        16,
                        tgt_x - 8,
                        mid_y - 12 - (fx.elapsed as i32 / 2),
                        false,
                        false,
                        alpha,
                    );
                }
            }
        }
        StageVfxKind::GuardFlash => {
            if fx.elapsed >= fx.contact && fx.elapsed < fx.contact + 16 {
                let dt = fx.elapsed - fx.contact;
                let ret = &assets.vfx.reticle_ui;
                let qx = ((dt / 4) as usize).min(3) * 16;
                let spread = 14 + (dt as i32);
                let alpha = ((16 - dt) * 15).min(240) as u8;
                let cy = mid_y - 2;
                for (hf, vf, ox, oy) in [
                    (false, false, -spread, -spread),
                    (true, false, spread - 16, -spread),
                    (false, true, -spread, spread - 16),
                    (true, true, spread - 16, spread - 16),
                ] {
                    frame.blit_subrect_tinted(
                        ret.variant(0),
                        ret.width,
                        qx,
                        16,
                        16,
                        16,
                        tgt_x + ox,
                        cy + oy,
                        hf,
                        vf,
                        [144, 232, 255, 255],
                        alpha,
                    );
                }
            }
        }
        StageVfxKind::KoExplosion => {
            if fx.elapsed < 30 {
                let sm = &assets.vfx.smoke_ring;
                let sh = &assets.vfx.shockwave;
                // Central shockwave + 3 staggered expanding smoke rings.
                if fx.elapsed < 15 {
                    let ry = ((fx.elapsed / 5) as usize).min(2) * 32;
                    frame.blit_subrect(
                        sh.variant(0),
                        sh.width,
                        0,
                        ry,
                        64,
                        32,
                        tgt_x - 32,
                        mid_y - 16,
                        false,
                        false,
                        240,
                    );
                }
                const PUFFS: [(u32, i32, i32, usize); 3] = [
                    (0, 0, -4, 3),
                    (5, -14, -12, 0),
                    (10, 14, 4, 2),
                ];
                for (start, dx, dy, pal) in PUFFS {
                    if fx.elapsed >= start && fx.elapsed < start + 18 {
                        let dt = fx.elapsed - start;
                        let idx = ((dt / 4) as usize).min(3);
                        let alpha = if dt < 12 { 255 } else { ((18 - dt) * 42).min(255) as u8 };
                        frame.blit_subrect(
                            sm.variant(pal),
                            sm.width,
                            (idx & 1) * 32,
                            (idx >> 1) * 32,
                            32,
                            32,
                            tgt_x + dx - 16,
                            mid_y + dy - 16,
                            ((tick / 4) & 1) != 0,
                            false,
                            alpha,
                        );
                    }
                }
            }
        }
    }
}

fn draw_stage_floor(src: &[u8], shake_x: i32, shake_y: i32, frame: &mut Frame) {
    for y in 0..32usize {
        // Authentic GBA BG1 vertical placement (`y = 68..100`, cyan interior `y = 71..88`,
        // flush with bottom dialog box at `y = 88`).
        let py = 68 + y as i32 + shake_y;
        if !(0..HEIGHT as i32).contains(&py) {
            continue;
        }
        let row_src = y * WIDTH;
        for px in 0..WIDTH as i32 {
            // Clamp-extend outer columns during horizontal shake so BG2 never peeks at edges.
            let sx = (px - shake_x).clamp(0, WIDTH as i32 - 1) as usize;
            let si = (row_src + sx) * 4;
            let a = src[si + 3];
            if a == 0 {
                continue;
            }
            frame.put_pixel(px, py, [src[si], src[si + 1], src[si + 2], a]);
        }
    }
}

fn draw_background(
    assets: &mut GpAssets,
    bg_id: u8,
    tick: u64,
    shake_x: i32,
    shake_y: i32,
    frame: &mut Frame,
) {
    if let Some(bg) = assets.background(bg_id) {
        let frame_idx = if bg.frames.len() > 1 {
            ((tick / u64::from(bg.delay.max(1))) as usize) % bg.frames.len()
        } else {
            0
        };
        let src = &bg.frames[frame_idx];
        let bw = bg.width as i32;
        let bh = bg.height as i32;
        let ox = (((tick as i64 * i64::from(bg.scroll_x)) >> 4) - i64::from(shake_x))
            .rem_euclid(i64::from(bw)) as i32;
        let oy = (((tick as i64 * i64::from(bg.scroll_y)) >> 4) - i64::from(shake_y))
            .rem_euclid(i64::from(bh)) as i32;
        for y in 0..152i32 {
            let sy = (y + oy).rem_euclid(bh) as usize;
            let row_src = sy * bg.width;
            let row_dst = y as usize * WIDTH;
            for x in 0..WIDTH as i32 {
                let sx = (x + ox).rem_euclid(bw) as usize;
                let si = (row_src + sx) * 4;
                let di = (row_dst + x as usize) * 4;
                frame.rgba[di..di + 4].copy_from_slice(&src[si..si + 4]);
            }
        }
    } else {
        frame.fill_rect(0, 0, WIDTH as i32, 152, [12, 14, 24, 255]);
    }
}

fn draw_banner(assets: &GpAssets, banner: BannerOverlay, frame: &mut Frame) {
    let art = assets.banner(banner.kind);
    let dur = banner.duration.max(36);
    if banner.elapsed >= dur {
        return;
    }
    let center_x = (WIDTH as i32 - art.width as i32) / 2;
    let exit_start = dur - 18;
    let end_x = -(art.width as i32) - 16;

    let x_at = |t: u32| -> i32 {
        if t < 15 {
            let u = (15 - t) as i32;
            let overshoot_x = center_x - 4;
            overshoot_x + ((244 - overshoot_x) * u * u * u) / (15 * 15 * 15)
        } else if t < 18 {
            // Settle 4px overshoot smoothly into dead-center.
            center_x - (18 - t) as i32
        } else if t < exit_start {
            center_x
        } else {
            let u = (t - exit_start).min(18) as i32;
            center_x + ((end_x - center_x) * u * u) / (18 * 18)
        }
    };

    let y = 53;
    let main_x = x_at(banner.elapsed);
    // Authentic GBA OAM semi-transparent motion echoes (`t-6` and `t-3`).
    if banner.elapsed >= 6 {
        let e2 = x_at(banner.elapsed - 6);
        if e2 != main_x {
            frame.blit_rgba_alpha(&art.rgba, art.width, art.height, e2, y, 64);
        }
    }
    if banner.elapsed >= 3 {
        let e1 = x_at(banner.elapsed - 3);
        if e1 != main_x {
            frame.blit_rgba_alpha(&art.rgba, art.width, art.height, e1, y, 128);
        }
    }
    frame.blit_rgba_alpha(&art.rgba, art.width, art.height, main_x, y, 255);
}

fn draw_guard_badge(
    assets: &mut GpAssets,
    frame: &mut Frame,
    side: Side,
    chip_id: u8,
    fly_in: Option<u32>,
) {
    let pal = assets.dialog.box_pal;
    let top = assets.dialog.guard_top;
    let bot = assets.dialog.guard_bot;
    let label = assets.dialog.guard_label;

    let (rest_x, start_x) = if side == Side::Left {
        (0i32, 52i32)
    } else {
        (208i32, 156i32)
    };
    let (base_x, base_y) = match fly_in {
        Some(t) if t < 8 => (start_x, 19 - (8 - t) as i32),
        Some(t) if t < 20 => (start_x, 19),
        Some(t) if t < 36 => {
            let u = (36 - t) as i32;
            let x = rest_x + ((start_x - rest_x) * u * u * u) / (16 * 16 * 16);
            (x, 19)
        }
        _ => (rest_x, 19),
    };

    if side == Side::Left {
        // Authentic GBA OAM positions relative to `(base_x, base_y)`:
        // top 32x16 at (+0, +0), bottom 24x8 at (+0, +16), "GUARD" 24x8 at (+0, +22),
        // 16x16 chip icon at (+3, +3).
        for row in 0..2usize {
            for col in 0..4usize {
                frame.draw_tile(
                    &top[row * 4 + col],
                    &pal,
                    base_x + col as i32 * 8,
                    base_y + row as i32 * 8,
                    false,
                    false,
                );
            }
        }
        for (col, tile) in bot.iter().enumerate() {
            frame.draw_tile(tile, &pal, base_x + col as i32 * 8, base_y + 16, false, false);
        }
        for (col, tile) in label.iter().enumerate() {
            frame.draw_tile(tile, &pal, base_x + col as i32 * 8, base_y + 22, false, false);
        }
        if let Some(icon) = assets.chip_icon(chip_id) {
            frame.blit_rgba(&icon.rgba, 16, 16, base_x + 3, base_y + 3, false, false, false);
        }
    } else {
        // Right side mirrors the metallic frame while keeping `GUARD` text and 16x16 icon unflipped.
        for row in 0..2usize {
            for col in 0..4usize {
                frame.draw_tile(
                    &top[row * 4 + (3 - col)],
                    &pal,
                    base_x + col as i32 * 8,
                    base_y + row as i32 * 8,
                    true,
                    false,
                );
            }
        }
        for (col, tile) in bot.iter().rev().enumerate() {
            frame.draw_tile(
                tile,
                &pal,
                base_x + 8 + col as i32 * 8,
                base_y + 16,
                true,
                false,
            );
        }
        for (col, tile) in label.iter().enumerate() {
            frame.draw_tile(
                tile,
                &pal,
                base_x + 9 + col as i32 * 8,
                base_y + 22,
                false,
                false,
            );
        }
        if let Some(icon) = assets.chip_icon(chip_id) {
            frame.blit_rgba(&icon.rgba, 16, 16, base_x + 13, base_y + 3, false, false, false);
        }
    }
}

/// Verified 14x10 ROM tile layout for the Left `PROGRAM DECK` mini-board (`cols 1..=14`, `rows 9..=18`, `y = 72..152`).
/// Each entry encodes `(tile_id, hflip, vflip)`; `0` marks an interior `16x16` chip icon slot.
const DECK_LEFT_MAP: [[(u16, bool, bool); 14]; 10] = [
    // Row 0 (`y = 72`): Top metallic orange bar + `PROGRAM DECK` 8-tile header (`0x140..=0x147`)
    [
        (0x13D, false, false),
        (0x13E, false, false),
        (0x13F, false, false),
        (0x13F, false, false),
        (0x140, false, false),
        (0x141, false, false),
        (0x142, false, false),
        (0x143, false, false),
        (0x144, false, false),
        (0x145, false, false),
        (0x146, false, false),
        (0x147, false, false),
        (0x13F, false, false),
        (0x148, false, false),
    ],
    // Row 1 (`y = 80`): `R` badge + top half of R socket (cols 2..3) & slot 6 (cols 11..12)
    [
        (0x149, false, false),
        (0x14A, false, false),
        (0, false, false),
        (0, false, false),
        (0x14C, false, false),
        (0x14D, false, false),
        (0x14E, false, false),
        (0x14F, false, false),
        (0x150, false, false),
        (0x150, false, false),
        (0x151, false, false),
        (0, false, false),
        (0, false, false),
        (0x152, false, false),
    ],
    // Row 2 (`y = 88`): bottom half of R & slot 6, top half of slot 3 (cols 8..9)
    [
        (0x153, false, false),
        (0x154, false, false),
        (0, false, false),
        (0, false, false),
        (0x155, false, false),
        (0x156, false, false),
        (0x157, false, false),
        (0x158, false, false),
        (0, false, false),
        (0, false, false),
        (0x16C, false, false),
        (0, false, false),
        (0, false, false),
        (0x152, false, false),
    ],
    // Row 3 (`y = 96`): top half of slot 1 (cols 5..6), bottom half of slot 3, top half of slot 7
    [
        (0x153, false, false),
        (0x15A, false, false),
        (0x15B, false, false),
        (0x15B, false, false),
        (0x15C, false, false),
        (0, false, false),
        (0, false, false),
        (0x16C, false, false),
        (0, false, false),
        (0, false, false),
        (0x16C, false, true),
        (0, false, false),
        (0, false, false),
        (0x152, false, false),
    ],
    // Row 4 (`y = 104`): top half of Navi slot 0 (cols 2..3), bottom slot 1, top slot 4, bottom slot 7
    [
        (0x15D, false, false),
        (0x15E, false, false),
        (0, false, false),
        (0, false, false),
        (0x16C, false, false),
        (0, false, false),
        (0, false, false),
        (0x16C, false, true),
        (0, false, false),
        (0, false, false),
        (0x16C, false, false),
        (0, false, false),
        (0, false, false),
        (0x160, false, false),
    ],
    // Row 5 (`y = 112`): bottom Navi slot 0, top slot 2, bottom slot 4, top slot 8
    [
        (0x15D, false, true),
        (0x15E, false, true),
        (0, false, false),
        (0, false, false),
        (0x16C, false, true),
        (0, false, false),
        (0, false, false),
        (0x16C, false, false),
        (0, false, false),
        (0, false, false),
        (0x16C, false, true),
        (0, false, false),
        (0, false, false),
        (0x160, false, true),
    ],
    // Row 6 (`y = 120`): bottom slot 2, top slot 5, bottom slot 8
    [
        (0x153, false, true),
        (0x15A, false, true),
        (0x15B, false, false),
        (0x15B, false, false),
        (0x15C, false, false),
        (0, false, false),
        (0, false, false),
        (0x16C, false, true),
        (0, false, false),
        (0, false, false),
        (0x16C, false, false),
        (0, false, false),
        (0, false, false),
        (0x152, false, true),
    ],
    // Row 7 (`y = 128`): top half of L socket, bottom slot 5, top slot 9
    [
        (0x153, false, true),
        (0x154, false, true),
        (0, false, false),
        (0, false, false),
        (0x161, false, false),
        (0x162, false, false),
        (0x157, false, true),
        (0x158, false, true),
        (0, false, false),
        (0, false, false),
        (0x16C, false, true),
        (0, false, false),
        (0, false, false),
        (0x152, false, true),
    ],
    // Row 8 (`y = 136`): `L` badge + bottom half of L socket & slot 9
    [
        (0x149, false, true),
        (0x163, false, false),
        (0, false, false),
        (0, false, false),
        (0x14C, false, true),
        (0x14D, false, true),
        (0x14E, false, true),
        (0x14F, false, true),
        (0x150, false, true),
        (0x150, false, true),
        (0x151, false, true),
        (0, false, false),
        (0, false, false),
        (0x152, false, true),
    ],
    // Row 9 (`y = 144`): Bottom metallic orange border
    [
        (0x13D, false, true),
        (0x13E, false, true),
        (0x13F, false, true),
        (0x13F, false, true),
        (0x164, false, false),
        (0x165, false, false),
        (0x165, false, false),
        (0x165, false, false),
        (0x165, false, false),
        (0x165, false, false),
        (0x164, true, false),
        (0x13F, false, true),
        (0x13F, false, true),
        (0x148, false, true),
    ],
];

/// Local `(x, y)` of each of the 12 `16x16` chip icons inside the Left `120x80` Program Deck panel
/// (relative to `(panel_x = 0, panel_y = 72)`).
const DECK_LEFT_SLOTS: [(i32, i32); 12] = [
    (24, 32),  // 0: Navi
    (48, 24),  // 1
    (48, 40),  // 2
    (72, 16),  // 3
    (72, 32),  // 4
    (72, 48),  // 5
    (96, 8),   // 6
    (96, 24),  // 7
    (96, 40),  // 8
    (96, 56),  // 9
    (24, 8),   // 10: R socket
    (24, 56),  // 11: L socket
];

/// Map a valid Program Deck route segment `(from_slot, to_slot)` on the Left panel to its
/// exact `0x16C` connector tile `(col, row, going_down)` in `DECK_LEFT_MAP`.
fn deck_wire_tile(from_slot: usize, to_slot: usize) -> Option<(usize, usize, bool)> {
    match (from_slot, to_slot) {
        (0, 1) => Some((4, 4, false)),
        (0, 2) => Some((4, 5, true)),
        (1, 3) => Some((7, 3, false)),
        (1, 4) => Some((7, 4, true)),
        (2, 4) => Some((7, 5, false)),
        (2, 5) => Some((7, 6, true)),
        (3, 6) => Some((10, 2, false)),
        (3, 7) => Some((10, 3, true)),
        (4, 7) => Some((10, 4, false)),
        (4, 8) => Some((10, 5, true)),
        (5, 8) => Some((10, 6, false)),
        (5, 9) => Some((10, 7, true)),
        _ => None,
    }
}

/// Draw the animated GBA cyan-blue & golden-yellow energy pulse along the exact 2px-wide
/// `0x16C` circuit wire connecting `from_slot -> to_slot` (mirrored for `is_right`).
#[allow(clippy::too_many_arguments)]
fn draw_deck_route_wire(
    frame: &mut Frame,
    from_slot: usize,
    to_slot: usize,
    is_right: bool,
    offset_x: i32,
    top_y: i32,
    clip_min: i32,
    clip_max: i32,
    tick: u64,
) {
    let Some((col, row, going_down)) = deck_wire_tile(from_slot, to_slot) else {
        return;
    };
    const WIRE_GRAD: [Rgba; 8] = [
        [32, 128, 248, 255],  // cobalt blue
        [88, 196, 255, 255],  // bright cyan
        [224, 252, 255, 255], // white-cyan core
        [255, 248, 136, 255], // luminous gold
        [255, 200, 32, 255],  // golden yellow
        [255, 248, 176, 255], // pale gold
        [104, 212, 255, 255], // sky cyan
        [48, 148, 248, 255],  // deep blue
    ];
    let phase = ((tick / 2) as usize) & 7;
    let tile_x = if is_right {
        120 + (13 - col) as i32 * 8
    } else {
        8 + col as i32 * 8
    } + offset_x;
    let tile_y = top_y + row as i32 * 8;

    // Helper: paint one local `(lx, ly)` pixel of the `0x16C` wire (`lx = 0..8` from source toward target;
    // `ly` is relative to `tile_y`, with `-1` / `8` covering the 1px entry edge shared with the partner tile).
    let mut plot = |lx: i32, ly: i32, dist: usize| {
        let fx = tile_x + if is_right { 7 - lx } else { lx };
        let fy = tile_y + ly;
        if fx >= clip_min && fx < clip_max && (0..152).contains(&fy) {
            let col = WIRE_GRAD[(dist + 8 - phase) & 7];
            frame.put_pixel(fx, fy, col);
        }
    };

    if !going_down {
        // `vflip = false` tile `0x16C`:
        // entry horizontal stub at `x=0..=4, y=7..=8`, vertical stem `x=3..=4, y=3..=7`, exit `x=3..=7, y=3..=4`.
        for lx in 0..=4 {
            plot(lx, 7, lx as usize);
            plot(lx, 8, lx as usize);
        }
        for ly in 3..=6 {
            let d = 3 + (7 - ly) as usize;
            plot(3, ly, d);
            plot(4, ly, d);
        }
        for lx in 5..=7 {
            let d = 7 + (lx - 4) as usize;
            plot(lx, 3, d);
            plot(lx, 4, d);
        }
    } else {
        // `vflip = true` tile `0x16C`:
        // entry horizontal stub at `x=0..=4, y=-1..=0`, vertical stem `x=3..=4, y=0..=4`, exit `x=3..=7, y=3..=4`.
        for lx in 0..=4 {
            plot(lx, -1, lx as usize);
            plot(lx, 0, lx as usize);
        }
        for ly in 1..=4 {
            let d = 3 + ly as usize;
            plot(3, ly, d);
            plot(4, ly, d);
        }
        for lx in 5..=7 {
            let d = 7 + (lx - 4) as usize;
            plot(lx, 3, d);
            plot(lx, 4, d);
        }
    }
}

/// Draw the authentic GBA dark-olive `X` cross inside an empty or destroyed Program Deck socket.
fn draw_deck_x_slot(frame: &mut Frame, sx: i32, sy: i32, clip_min: i32, clip_max: i32, selected: bool) {
    let (border, rim, bg, cross) = if selected {
        ([181, 173, 173, 255], [90, 107, 107, 255], [239, 222, 132, 255], [82, 74, 82, 255])
    } else {
        ([74, 66, 66, 255], [0, 0, 0, 255], [132, 115, 24, 255], [0, 0, 0, 255])
    };
    for y in 0..16i32 {
        let fy = sy + y;
        if !(0..152).contains(&fy) {
            continue;
        }
        for x in 0..16i32 {
            let fx = sx + x;
            if fx < clip_min || fx >= clip_max {
                continue;
            }
            let col = if x == 0 || x == 15 || y == 0 || y == 15 {
                border
            } else if x == 1 || x == 14 || y == 1 || y == 14 {
                rim
            } else if (x - y).abs() <= 1 || (x + y - 15).abs() <= 1 {
                cross
            } else {
                bg
            };
            frame.put_pixel(fx, fy, col);
        }
    }
}

fn draw_program_deck(
    assets: &mut GpAssets,
    deck: &DeckSelectionView,
    tick: u64,
    frame: &mut Frame,
) {
    let slide = deck.slide_x.clamp(0, 120);
    if slide >= 120 {
        return;
    }
    let pal = assets.program_deck.pal_orange;
    let slot_bg = pal[1];
    let top_y = 72i32;

    for side in [Side::Left, Side::Right] {
        let i = side as usize;
        let is_right = side == Side::Right;
        let clip_min = if is_right { 120 } else { 0 };
        let clip_max = if is_right { 240 } else { 120 };
        let offset_x = if is_right { slide } else { -slide };

        // 1. Paint solid dark metallic interior backing for the 112x72 board body so empty slots look crisp.
        let bx0 = (if is_right { 120 } else { 8 }) + offset_x;
        let fill_x0 = bx0.max(clip_min);
        let fill_x1 = (bx0 + 112).min(clip_max);
        if fill_x1 > fill_x0 {
            frame.fill_rect(fill_x0, top_y + 4, fill_x1 - fill_x0, 72, slot_bg);
        }

        // 2. Draw all 14x10 authentic ROM frame/circuit tiles (mirrored for Right, keeping text & R/L readable).
        let tiles = assets.program_deck.tiles.clone();
        for (r, row) in DECK_LEFT_MAP.iter().enumerate() {
            let py = top_y + r as i32 * 8;
            for c in 0..14usize {
                let (tile_id, hflip, vflip) = if is_right && r == 0 && (2..10).contains(&c) {
                    // Keep `PROGRAM DECK` 8-tile header (`0x140..=0x147`) unflipped left-to-right on Right panel.
                    (0x140 + (c - 2) as u16, false, false)
                } else if is_right {
                    let src_c = 13 - c;
                    let (tid, hf, vf) = row[src_c];
                    // Keep `R` (0x14A) and `L` (0x163) badges unflipped for legibility.
                    let keep_upright = tid == 0x14A || tid == 0x163;
                    (tid, if keep_upright { false } else { !hf }, vf)
                } else {
                    row[c]
                };
                if tile_id == 0 {
                    continue;
                }
                let Some(tile) = tile_id.checked_sub(0x13D).and_then(|idx| tiles.get(idx as usize))
                else {
                    continue;
                };
                let dst_x = (if is_right { 120 + c as i32 * 8 } else { 8 + c as i32 * 8 }) + offset_x;
                for y in 0..8 {
                    let sy = if vflip { 7 - y } else { y };
                    let fy = py + y as i32;
                    if !(0..152i32).contains(&fy) {
                        continue;
                    }
                    for x in 0..8 {
                        let sx = if hflip { 7 - x } else { x };
                        let ci = usize::from((tile[sy * 4 + sx / 2] >> ((sx % 2) * 4)) & 15);
                        if ci == 0 {
                            continue;
                        }
                        let fx = dst_x + x as i32;
                        if fx < clip_min || fx >= clip_max {
                            continue;
                        }
                        frame.put_pixel(fx, fy, pal[ci]);
                    }
                }
            }
        }

        // 2b. Illuminate active route circuit wires (`0 -> path[0] -> path[1] -> path[2]`) with
        //     flowing cyan-blue & golden-yellow GBA energy streaks (zero blinking!).
        let path = deck.paths[i];
        let route_chain = [0usize, path[0], path[1], path[2]];
        for step in 0..deck.lit_steps.min(3) {
            draw_deck_route_wire(
                frame,
                route_chain[step],
                route_chain[step + 1],
                is_right,
                offset_x,
                top_y,
                clip_min,
                clip_max,
                tick,
            );
        }

        // 3. Draw all 12 `16x16` chip/Navi icons with authentic GBA lighting:
        //    - Empty/destroyed sockets show the bold black `X` cross.
        //    - Unselected populated sockets stay muted dark-olive.
        //    - Selected route sockets (Navi `0` once open + `path[0..lit_steps]`) light up steadily without flashing.
        let slot_screen_pos = |slot: usize| -> (i32, i32) {
            let (lx, ly) = DECK_LEFT_SLOTS[slot];
            let sx = if is_right { 240 - lx - 16 } else { lx } + offset_x;
            (sx, top_y + ly)
        };
        let navi_lit = deck.lit_steps > 0 || deck.active_step.is_some();

        for slot in 0..12usize {
            let (sx, sy) = slot_screen_pos(slot);
            let chip_id = deck.slots[i][slot];
            let is_spent = deck.spent[i][slot];
            let route_pos = path.iter().position(|&s| s == slot);
            let is_selected = (slot == 0 && navi_lit) || route_pos.is_some_and(|p| p < deck.lit_steps);

            if chip_id == 0 || (slot != 0 && is_spent) {
                draw_deck_x_slot(frame, sx, sy, clip_min, clip_max, is_selected);
                continue;
            }

            if let Some(icon) = assets.chip_icon(chip_id) {
                for y in 0..16 {
                    let fy = sy + y as i32;
                    if !(0..152i32).contains(&fy) {
                        continue;
                    }
                    for x in 0..16 {
                        let fx = sx + x as i32;
                        if fx < clip_min || fx >= clip_max {
                            continue;
                        }
                        let si = (y * 16 + x) * 4;
                        let a = icon.rgba[si + 3];
                        if a == 0 {
                            continue;
                        }
                        let col = if is_selected {
                            // Steady bright illuminated pastel glow (no flashing, no yellow border).
                            [
                                icon.rgba[si].saturating_add(44),
                                icon.rgba[si + 1].saturating_add(44),
                                icon.rgba[si + 2].saturating_add(36),
                                a,
                            ]
                        } else if slot == 0 {
                            // Navi socket before illumination stays crisp neutral.
                            [icon.rgba[si], icon.rgba[si + 1], icon.rgba[si + 2], a]
                        } else {
                            // Unselected chip sockets stay muted dark-olive so the lit route stands out cleanly.
                            [
                                ((u16::from(icon.rgba[si]) * 144) >> 8) as u8,
                                ((u16::from(icon.rgba[si + 1]) * 144) >> 8) as u8,
                                ((u16::from(icon.rgba[si + 2]) * 108) >> 8) as u8,
                                a,
                            ]
                        };
                        frame.put_pixel(fx, fy, col);
                    }
                }
            }
        }
    }
}

impl CutInOverlay {
    // A89J 0x0801CD10 uses signed 8.8 coordinates. Rounding toward
    // negative infinity makes the right-side portrait arrive sooner.
    pub(crate) fn arrival(side: Side) -> u32 {
        if side == Side::Left { 36 } else { 33 }
    }

    pub(crate) fn x(self) -> i32 {
        let left = self.side == Side::Left;
        let (mut x, target, origin) = if left { (-32 << 8, 88 << 8, 32) } else { (272 << 8, 152 << 8, 31) };
        let arrival = Self::arrival(self.side);
        for _ in 0..=self.elapsed.min(arrival) {
            let step = (target - x) >> 2;
            x += if step == 0 { 1 } else { step };
        }
        // 0x0801CD6A: accelerate through the opposite edge after the hold.
        let moving = self.elapsed.saturating_sub(arrival + 31);
        let distance: i32 = (1..=moving).map(|t| (2 * t + 1).min(16) as i32).sum();
        (x >> 8) - origin + if left { distance } else { -distance }
    }
}

fn draw_cut_in(assets: &GpAssets, cut_in: CutInOverlay, frame: &mut Frame) {
    if cut_in.elapsed >= cut_in.duration { return; }
    let art = assets.operator_cut_in(cut_in.operator_idx);
    let x = cut_in.x();
    frame.blit_rgba(&art.rgba, art.width, 152, x, 0, cut_in.side == Side::Right, false, false);
}

fn draw_top_hud(assets: &GpAssets, scene: &RenderScene, frame: &mut Frame) {
    let t = &assets.top_hud.tiles;
    let pal = &assets.top_hud.palette;

    // Helper: draw one 6-tile-wide HP box (`col_start = 0` for Left, `24` for Right).
    let mut draw_hp_box = |col_start: i32, hp: u16, tone: HpTone| {
        let x0 = col_start * 8;
        // Left green cap
        frame.draw_tile(&t[26], pal, x0, 0, false, false);
        frame.draw_tile(&t[28], pal, x0, 8, false, false);
        // Inner left blank border
        frame.draw_tile(&t[27], pal, x0 + 8, 0, false, false);
        frame.draw_tile(&t[29], pal, x0 + 8, 8, false, false);
        // 3 right-aligned HP digits (cols +2, +3, +4)
        let color_base = match tone {
            HpTone::White => 30,
            HpTone::Blue => 46,
            HpTone::Red => 62,
        };
        let v = hp.min(999);
        let digits = [
            (v >= 100).then_some((v / 100) as usize),
            (v >= 10).then_some(((v / 10) % 10) as usize),
            Some((v % 10) as usize),
        ];
        for (idx, d) in digits.into_iter().enumerate() {
            let dx = x0 + (idx as i32 + 2) * 8;
            if let Some(d) = d {
                let (top_i, bot_i) = HP_DIGITS[d];
                frame.draw_tile(&t[color_base + top_i], pal, dx, 0, false, false);
                frame.draw_tile(&t[color_base + bot_i], pal, dx, 8, false, false);
            } else {
                frame.draw_tile(&t[27], pal, dx, 0, false, false);
                frame.draw_tile(&t[29], pal, dx, 8, false, false);
            }
        }
        // Right green cap (HFLIP of left cap)
        frame.draw_tile(&t[26], pal, x0 + 40, 0, true, false);
        frame.draw_tile(&t[28], pal, x0 + 40, 8, true, false);
    };

    draw_hp_box(0, scene.fighters[0].hp, scene.fighters[0].hp_tone);
    draw_hp_box(24, scene.fighters[1].hp, scene.fighters[1].hp_tone);

    // Helper: draw `PROGRAM` label (`row 1`) + 3 pips (`row 0`).
    let mut draw_program = |col_start: i32, fighter: &FighterView| {
        for i in 0..5 {
            frame.draw_tile(&t[78 + i], pal, (col_start + i as i32) * 8, 8, false, false);
        }
        let flash = ((scene.tick / 8) % 2) as usize;
        for (i, pip) in fighter.pips.iter().enumerate() {
            let base = match pip {
                PipState::Ready => 83,
                PipState::Damaged => 86,
                PipState::Critical => 89,
                PipState::Spent => 92,
            };
            let tile_idx = if fighter.active_pip == Some(i) {
                base + 1 + flash
            } else {
                base
            };
            frame.draw_tile(&t[tile_idx], pal, (col_start + 1 + i as i32) * 8, 0, false, false);
        }
    };

    draw_program(7, &scene.fighters[0]);
    draw_program(18, &scene.fighters[1]);

    // Center TURN plate (`cols 12..18`, `rows 0..1`).
    let tx = 12 * 8;
    frame.draw_tile(&t[0], pal, tx, 0, false, false);
    frame.draw_tile(&t[3], pal, tx, 8, false, false);
    let turn = scene.turn.clamp(1, 99);
    if turn >= 10 {
        let (t1, b1) = TURN_DIGITS[usize::from(turn / 10)];
        let (t0, b0) = TURN_DIGITS[usize::from(turn % 10)];
        frame.draw_tile(&t[t1], pal, tx + 8, 0, false, false);
        frame.draw_tile(&t[b1], pal, tx + 8, 8, false, false);
        frame.draw_tile(&t[t0], pal, tx + 16, 0, false, false);
        frame.draw_tile(&t[b0], pal, tx + 16, 8, false, false);
    } else {
        let (t0, b0) = TURN_DIGITS[usize::from(turn)];
        frame.draw_tile(&t[1], pal, tx + 8, 0, false, false);
        frame.draw_tile(&t[4], pal, tx + 8, 8, false, false);
        frame.draw_tile(&t[t0], pal, tx + 16, 0, false, false);
        frame.draw_tile(&t[b0], pal, tx + 16, 8, false, false);
    }
    frame.draw_tile(&t[1], pal, tx + 24, 0, false, false);
    frame.draw_tile(&t[1], pal, tx + 32, 0, false, false);
    frame.draw_tile(&t[2], pal, tx + 40, 0, false, false);
    frame.draw_tile(&t[5], pal, tx + 24, 8, false, false);
    frame.draw_tile(&t[6], pal, tx + 32, 8, false, false);
    frame.draw_tile(&t[7], pal, tx + 40, 8, false, false);
}

// The ROM uses a 16-pixel line grid. Keep localized text on the same baseline
// grid and fall back to the bundled font for lines outside the native repertoire.
fn draw_native_text(
    assets: &GpAssets,
    scene: &RenderScene,
    frame: &mut Frame,
    start: i32,
    top: i32,
    width: i32,
) {
    let d = &assets.dialog;
    let mut palette = d.box_pal;
    let (mut x, mut y) = (start, top);
    let mut remaining = scene.text_reveal.unwrap_or(usize::MAX);
    let mut chars = scene.message.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x01' => [palette[2], palette[3]] = [d.name_shadow, d.name_ink],
            '\x02' => palette = d.box_pal,
            '\x03' => [palette[2], palette[3]] = [d.red_shadow, d.red_ink],
            '\n' => {
                y += 16;
                x = start;
            }
            _ => {
                if x + 8 > start + width {
                    x = start;
                    y += 16;
                }
                if remaining == 0 || y + 16 > 144 {
                    break;
                }
                // The Japanese name table stores a single cell for V2 through V5.
                let version = match (assets.region, c, chars.peek()) {
                    (exegp_compat::Region::Japan, 'V', Some('2')) => Some(0x37),
                    (exegp_compat::Region::Japan, 'V', Some('3')) => Some(0x38),
                    (exegp_compat::Region::Japan, 'V', Some('4')) => Some(0x10c),
                    (exegp_compat::Region::Japan, 'V', Some('5')) => Some(0x10d),
                    _ => None,
                };
                if version.is_some() {
                    chars.next();
                    remaining = remaining.saturating_sub(1);
                }
                let code = version.or_else(|| assets.region.battle_glyph(c));
                if let Some(tiles) = code.and_then(|code| assets.dialogue_glyph(code)) {
                    frame.draw_tile(&tiles[0], &palette, x, y, false, false);
                    frame.draw_tile(&tiles[1], &palette, x, y + 8, false, false);
                }
                remaining = remaining.saturating_sub(1);
                x += 8;
            }
        }
    }
}

/// Number of lit segments in the 24-tick bar below a battle card.
pub(crate) fn card_hp_ticks(hp: u16, max_hp: u16) -> u32 {
    if hp == 0 || max_hp == 0 {
        return 0;
    }
    (u32::from(hp) * 24 / u32::from(max_hp)).clamp(1, 24)
}

fn draw_dialog_box(
    assets: &mut GpAssets,
    font: &mut PixelFont,
    scene: &RenderScene,
    frame: &mut Frame,
) {
    if matches!(scene.portrait, Portrait::None) || scene.dialog_slide_y >= 64 {
        return;
    }

    let dy = scene.dialog_slide_y.clamp(0, 64);
    let cream = assets.dialog.box_pal[1];
    let ink = assets.dialog.box_pal[3];
    let blue_ink = assets.dialog.name_ink;
    let red_ink = assets.dialog.red_ink;

    let (box_x, box_cols): (i32, i32) = match scene.portrait {
        Portrait::None => return,
        Portrait::MrProg | Portrait::Narration | Portrait::Operator { .. } => (0, 30),
        Portrait::Card {
            side: Side::Left, ..
        } => (64, 22),
        Portrait::Card {
            side: Side::Right, ..
        } => (0, 22),
    };
    let box_px = box_cols * 8;
    frame.fill_rect(box_x + 4, 92 + dy, box_px - 8, 56, cream);

    let d = &assets.dialog;
    let pal = &d.box_pal;
    let left = if matches!(scene.portrait, Portrait::MrProg | Portrait::Narration | Portrait::Operator { .. }) {
        [
            &d.tl,
            &d.left,
            &d.left,
            &d.left,
            &d.left_tabs[0],
            &d.left_tabs[1],
            &d.left_tabs[2],
        ]
    } else {
        [0, 1, 2, 3, 4, 1, 5].map(|i| &d.card_left[i])
    };
    for (row, tile) in left.into_iter().enumerate() {
        frame.draw_tile(tile, pal, box_x, 88 + row as i32 * 8 + dy, false, false);
    }
    for col in 1..(box_cols - 1) {
        frame.draw_tile(&d.top, pal, box_x + col * 8, 88 + dy, false, false);
    }
    let right = [
        &d.tr,
        &d.right,
        &d.right,
        &d.right,
        &d.right_tabs[0],
        &d.right_tabs[1],
        &d.right_tabs[2],
    ];
    for (row, tile) in right.into_iter().enumerate() {
        frame.draw_tile(
            tile,
            pal,
            box_x + box_px - 8,
            88 + row as i32 * 8 + dy,
            false,
            false,
        );
    }
    // Bottom border (`row 18`, `y = 144 + dy`)
    frame.draw_tile(&d.bl, pal, box_x, 144 + dy, false, false);
    for col in 1..(box_cols - 2) {
        frame.draw_tile(&d.bot, pal, box_x + col * 8, 144 + dy, false, false);
    }
    // The prompt overlaps the lower corner of the right operator portrait.
    if let Portrait::Operator { side, index } = scene.portrait {
        let right = side == Side::Right;
        let (tiles, face_pal) = &assets.dialog.operator_faces[index];
        for (i, tile) in tiles.iter().enumerate() {
            let x = 8 + (i % 5) as i32 * 8;
            let y = 96 + dy + (i / 5) as i32 * 8;
            frame.draw_tile(tile, face_pal, if right { 232 - x } else { x }, y, right, false);
        }
    }
    if scene.show_prompt_arrow {
        // A89J samples a running counter at 0x02003670 across page changes.
        let arrow = match ((scene.tick + crate::session::PROMPT_OFFSET) / 8) % 4 {
            0 => &d.arrow_high,
            2 => &d.arrow_b,
            _ => &d.arrow_a,
        };
        let ax = box_x + (box_cols - 2) * 8;
        frame.draw_tile(&arrow[0], pal, ax, 17 * 8 + dy, false, false);
        frame.draw_tile(&arrow[1], pal, ax + 8, 17 * 8 + dy, false, false);
        frame.draw_tile(&arrow[2], pal, ax, 18 * 8 + dy, false, false);
        frame.draw_tile(&arrow[3], pal, ax + 8, 18 * 8 + dy, false, false);
    } else {
        frame.draw_tile(&d.bot, pal, box_x + (box_cols - 2) * 8, 144 + dy, false, false);
        frame.draw_tile(&d.br, pal, box_x + (box_cols - 1) * 8, 144 + dy, false, false);
    }

    let text_y = 96 + dy;
    let text_h = (144 - text_y.min(144)).min(48);

    let (text_x, text_w) = match scene.portrait {
        Portrait::Operator { side: Side::Right, .. } => (8, 168),
        Portrait::Operator { .. } | Portrait::MrProg | Portrait::Narration => (64, 168),
        _ => (box_x + 8, 160),
    };
    if scene.native_text
        && scene.message.chars().all(|c| {
            matches!(c, '\x01' | '\x02' | '\x03' | '\n') || assets.region.battle_glyph(c).is_some()
        })
    {
        draw_native_text(assets, scene, frame, text_x, text_y, text_w);
    } else if text_h >= 12 {
        font.draw_wrapped_rich(
            &mut frame.rgba,
            WIDTH,
            HEIGHT,
            text_x,
            text_y,
            text_w,
            text_h,
            ink,
            blue_ink,
            red_ink,
            scene.text_reveal,
            &scene.message,
        );
    }

    match scene.portrait {
        Portrait::None | Portrait::Narration | Portrait::Operator { .. } => {}
        Portrait::MrProg => {
            // Left 40x48 Mr. Prog portrait (`x = 8..48, y = 96..144 + dy`).
            let prog = &assets.dialog.prog_tiles;
            let ppal = &assets.dialog.prog_pal;
            for idx in 0..30 {
                let cx = 8 + (idx % 5) as i32 * 8;
                let cy = 96 + (idx / 5) as i32 * 8 + dy;
                let tile_idx = match idx {
                    21..=23 if scene.prog_speaking => idx + 16,
                    28.. => 4,
                    _ => idx,
                };
                frame.draw_tile(&prog[tile_idx], ppal, cx, cy, false, false);
            }
        }
        Portrait::Card {
            side,
            chip_id,
            hp,
            max_hp,
            fx,
        } => {
            // Full 1:1 unscaled 64x56 card artwork (`x = 0..64` for Left, `x = 176..240` for Right).
            let card_x = if side == Side::Left { 0 } else { 176 };
            frame.fill_rect(card_x, 88 + dy, 64, 56, [24, 26, 38, 255]);
            if fx == CardFx::Static {
                let st = &assets.card_static;
                let step = (scene.tick / 2) as usize;
                let n = st.tiles.len().max(1);
                for row in 0..7usize {
                    // Horizontal strip ordering preserves the ROM's CRT scanline grain.
                    let row_base = (row * 5 + step * 3) % n;
                    let hflip = ((row + step) & 1) != 0;
                    for col in 0..8usize {
                        let idx = (row_base + col) % n;
                        frame.draw_tile(
                            &st.tiles[idx],
                            &st.palette,
                            card_x + col as i32 * 8,
                            88 + dy + row as i32 * 8,
                            hflip,
                            false,
                        );
                    }
                }
            } else if let Some(card) = assets.card_art(chip_id) {
                frame.blit_card_fx(&card.rgba, card.width, card.height, card_x, 88 + dy, fx);
            }
            // Authentic 24-tick green Chip HP bar directly beneath the card (`y = 144 + dy`).
            let bar = &assets.dialog.chip_hp_bar;
            let bpal = &assets.dialog.box_pal;
            frame.draw_tile(&bar[0], bpal, card_x, 144 + dy, false, false);
            let ticks = card_hp_ticks(hp, max_hp) as usize;
            for col in 0..6usize {
                let seg = ticks.saturating_sub(col * 4).min(4);
                frame.draw_tile(
                    &bar[1 + seg],
                    bpal,
                    card_x + (1 + col as i32) * 8,
                    144 + dy,
                    false,
                    false,
                );
            }
            frame.draw_tile(&bar[6], bpal, card_x + 7 * 8, 144 + dy, false, false);
        }
    }
}

fn draw_gauge_bar(assets: &GpAssets, scene: &RenderScene, frame: &mut Frame) {
    let g = &assets.gauge;
    let y = 152;
    // Solid black backing strip for row 19 (`y = 152..160`).
    frame.fill_rect(0, y, WIDTH as i32, 8, [0, 0, 0, 255]);

    // Authentic GBA bar palette: Yellow (`BG_PAL[4]`) at >= 60% or on Slot-In flash,
    // Red (`BG_PAL[3]`) below 60%.
    let left_flash = matches!(scene.slot_in_flash, Some((Side::Left, _)))
        && (scene.tick / 4).is_multiple_of(2);
    let right_flash = matches!(scene.slot_in_flash, Some((Side::Right, _)))
        && (scene.tick / 4).is_multiple_of(2);
    let left_bar_pal = if left_flash || scene.gauges[0] >= 60 {
        &g.pal_yellow
    } else {
        &g.pal_red
    };
    let right_bar_pal = if right_flash || scene.gauges[1] >= 60 {
        &g.pal_yellow
    } else {
        &g.pal_red
    };
    let arrow_pal = if scene.auto_confirm {
        &g.pal_red
    } else {
        &g.pal_green
    };

    frame.draw_tile(&g.outer_cap, arrow_pal, 0, y, false, false);
    frame.draw_tile(&g.outer_cap, arrow_pal, 29 * 8, y, true, false);

    // Left half (`cols 1..13`): native `[R]/[L] スロットインエントリー!!` / `SLOT IN!` strip or gauge bar.
    {
        // Left bar (`cols 1..9`, 8 tiles = 64 px; 100% fills 64px cleanly).
        let left_px = (usize::from(scene.gauges[0].min(100)) * 64) / 100;
        for col in 0..8usize {
            let filled = left_px.saturating_sub(col * 8).min(8);
            let tile = if filled == 0 {
                &g.empty_bar
            } else {
                &g.fill[filled - 1]
            };
            frame.draw_tile(tile, left_bar_pal, (1 + col as i32) * 8, y, false, false);
        }
        frame.draw_tile(&g.bar_right_cap, &g.pal_red, 9 * 8, y, false, false);

        // Left percentage (`cols 10..13`: tens/hundred, ones, `%`).
        let lg = scene.gauges[0].min(100);
        if lg >= 100 {
            frame.draw_tile(&g.hundred_one, &g.pal_red, 9 * 8, y, false, false);
            frame.draw_tile(&g.digits[0], &g.pal_red, 10 * 8, y, false, false);
            frame.draw_tile(&g.digits[0], &g.pal_red, 11 * 8, y, false, false);
        } else {
            if lg >= 10 {
                frame.draw_tile(&g.digits[usize::from(lg / 10)], &g.pal_red, 10 * 8, y, false, false);
            }
            frame.draw_tile(&g.digits[usize::from(lg % 10)], &g.pal_red, 11 * 8, y, false, false);
        }
        frame.draw_tile(&g.pct_sign, &g.pal_red, 12 * 8, y, false, false);
    }

    // Center animated `>>>>` arrows (cols 13..17).
    let cadence = if scene.auto_confirm { 4 } else { 8 };
    let arrows = if (scene.tick / cadence).is_multiple_of(2) {
        &g.arrows_a
    } else {
        &g.arrows_b
    };
    for (i, tile) in arrows.iter().enumerate() {
        frame.draw_tile(tile, arrow_pal, (13 + i as i32) * 8, y, false, false);
    }

    // Right half (`cols 17..29`): native `[R]/[L] スロットインエントリー!!` / `SLOT IN!` strip or gauge bar.
    {
        // Right percentage (`cols 17..21`: [hundred], tens, ones, `%[`).
        let rg = scene.gauges[1].min(100);
        if rg >= 100 {
            frame.draw_tile(&g.digits[1], &g.pal_red, 17 * 8, y, false, false);
            frame.draw_tile(&g.digits[0], &g.pal_red, 18 * 8, y, false, false);
            frame.draw_tile(&g.digits[0], &g.pal_red, 19 * 8, y, false, false);
        } else {
            if rg >= 10 {
                frame.draw_tile(&g.digits[usize::from(rg / 10)], &g.pal_red, 18 * 8, y, false, false);
            }
            frame.draw_tile(&g.digits[usize::from(rg % 10)], &g.pal_red, 19 * 8, y, false, false);
        }
        frame.draw_tile(&g.pct_bracket, &g.pal_red, 20 * 8, y, false, false);

        // Right bar (`cols 21..29`, filling right-to-left using HFLIP!).
        let right_px = (usize::from(rg) * 64) / 100;
        for col in 0..8usize {
            let from_right = 7 - col;
            let filled = right_px.saturating_sub(from_right * 8).min(8);
            let tile = if filled == 0 {
                &g.empty_bar
            } else {
                &g.fill[filled - 1]
            };
            frame.draw_tile(
                tile,
                right_bar_pal,
                (21 + col as i32) * 8,
                y,
                true,
                false,
            );
        }
    }
    for i in 0..2 {
        if scene.deck_selection.is_some() && scene.gauges[i] >= 50 {
            let start = if i == 0 { 1 } else { 17 };
            frame.fill_rect(start * 8, y, 96, 8, [0, 0, 0, 255]);
            for (j, tile) in std::iter::once(&g.badge_l)
                .chain(g.chip_ok_text.iter())
                .chain(std::iter::once(&g.badge_r))
                .enumerate()
            {
                frame.draw_tile(tile, &g.pal_yellow, (start + 1 + j as i32) * 8, y, false, false);
            }
            continue;
        }
        let Some(sock) = scene.slot_in_entry[i] else { continue };
        let shift = scene.entry_offset[i].min(12);
        let start = if i == 0 { 1 } else { 17 };
        let x = start * 8;
        let width = (12 - shift) * 8;
        // Slide out the bar and slide in the socket badge and text on the same scanlines.
        for row in 152..160 {
            let begin = (row * WIDTH + x) * 4;
            let line = &mut frame.rgba[begin..begin + 96 * 4];
            if i == 0 {
                line.copy_within(width * 4.., 0);
            } else {
                line.copy_within(..shift * 32, width * 4);
            }
        }
        let left = if i == 0 { x + shift * 8 } else { x };
        frame.fill_rect(left as i32, y, width as i32, 8, [0, 0, 0, 255]);
        let badge = if sock == Socket::R { &g.badge_r } else { &g.badge_l };
        let pos = if i == 0 { (start + shift) as i32 } else { 28 - g.entry_text.len() as i32 - shift as i32 };
        for (j, tile) in std::iter::once(badge).chain(g.entry_text.iter()).enumerate() {
            let col = pos + j as i32;
            if (start as i32..start as i32 + 12).contains(&col) {
                frame.draw_tile(tile, &g.pal_red, col * 8, y, false, false);
            }
        }
    }
}

#[inline]
fn arena_fp_to_screen(side: Side, x_fp: i16, y_fp: i16, shake_x: i32, shake_y: i32) -> (i32, i32) {
    let x_px = i32::from(x_fp >> 8);
    let y_px = i32::from(y_fp >> 8);
    let sx = if side == Side::Left {
        120 + x_px
    } else {
        120 - x_px
    } + shake_x;
    let sy = 80 + y_px + shake_y;
    (sx, sy)
}

#[allow(clippy::too_many_arguments)]
fn draw_rom_defense(
    assets: &mut GpAssets,
    side: Side,
    navi_id: u8,
    navi_visible: bool,
    slot: RomDefenseSlot,
    shake_x: i32,
    shake_y: i32,
    frame: &mut Frame,
) {
    let Some(&rec) = assets.rom_vfx.resolve_defense_visual(slot.def_sub, navi_id) else {
        return;
    };
    let is_abs = (rec.flags & 1) != 0;
    if !navi_visible && !is_abs && rec.dx_fp == 0 {
        return;
    }
    let (x_fp, y_fp) = if is_abs {
        (rec.dx_fp, rec.dy_fp)
    } else {
        let (ax, ay) = assets.rom_vfx.navi_vfx_anchor(navi_id);
        (
            (-55i16 << 8).wrapping_add(ax).wrapping_add(rec.dx_fp),
            ay.wrapping_add(rec.dy_fp),
        )
    };
    let (script_id, pal_idx) = match slot.state {
        RomDefenseState::Idle => (rec.script_idle, rec.pal_idle),
        RomDefenseState::Hit => (rec.script_hit, rec.pal_hit),
        RomDefenseState::Break => (rec.script_break, rec.pal_break),
    };
    let (sx, sy) = arena_fp_to_screen(side, x_fp, y_fp, shake_x, shake_y);
    let hflip = side == Side::Right;
    // A89J Aura (cat 3, sub 1) uses normal OBJ mode, including over the Navi.
    let alpha = if matches!(rec.cat3_sub, 0 | 15 | 17) {
        176
    } else {
        255
    };
    let Some(sprite) = assets.vfx_sprite(3, rec.cat3_sub) else {
        return;
    };
    let tok = match slot.state {
        RomDefenseState::Break => sprite.sample_script(script_id, slot.elapsed),
        RomDefenseState::Idle | RomDefenseState::Hit => {
            sprite.sample_script_hold(script_id, slot.elapsed)
        }
    };
    if let Some(tok) = tok
        && let Some(pose) = sprite.poses.get(usize::from(tok))
    {
        frame.blit_rom_pose(pose, pal_idx, sx, sy, hflip, alpha);
    }
}

fn draw_rom_vfx_layer(
    assets: &mut GpAssets,
    effects: &[RomVfxEffect],
    behind_navi: bool,
    shake_x: i32,
    shake_y: i32,
    frame: &mut Frame,
) {
    for &fx in effects {
        match fx {
            RomVfxEffect::Sprite {
                cat,
                sub,
                pal,
                script,
                side,
                x_fp,
                y_fp,
                elapsed,
                behind_navi: bn,
                hold_last,
            } => {
                if bn != behind_navi {
                    continue;
                }
                let (sx, sy) = arena_fp_to_screen(side, x_fp, y_fp, shake_x, shake_y);
                let hflip = side == Side::Right;
                if let Some(sprite) = assets.vfx_sprite(cat, sub) {
                    let tok = if hold_last {
                        sprite.sample_script_hold(script, elapsed)
                    } else {
                        sprite.sample_script(script, elapsed)
                    };
                    if let Some(tok) = tok
                        && let Some(pose) = sprite.poses.get(usize::from(tok))
                    {
                        frame.blit_rom_pose(pose, pal, sx, sy, hflip, 255);
                    }
                }
            }
            RomVfxEffect::Obj15 {
                obj15_id,
                side,
                x_fp,
                y_fp,
                elapsed,
                behind_navi: bn,
            } => {
                if bn != behind_navi {
                    continue;
                }
                let (sx, sy) = arena_fp_to_screen(side, x_fp, y_fp, shake_x, shake_y);
                draw_rom_obj15(assets, obj15_id, elapsed, side, sx, sy, frame);
            }
            RomVfxEffect::Impact {
                impact_id,
                attacker,
                def_navi,
                base_x_fp,
                base_y_fp,
                elapsed,
                missed,
                guarded,
            } => {
                let Some(steps) = assets
                    .rom_vfx
                    .impact_scripts
                    .get(usize::from(impact_id))
                    .cloned()
                else {
                    continue;
                };
                let def_anchor_x = assets.rom_vfx.navi_vfx_anchor(def_navi).0;
                let mut start_t = 0u32;
                for step in steps {
                    let mut run = true;
                    if (step.flags & 0x10) != 0 && missed {
                        run = false;
                    }
                    if (step.flags & 0x20) != 0 && guarded {
                        run = false;
                    }
                    if ((step.flags >> 4) & 7) == 4 && !guarded {
                        run = false;
                    }
                    if run && elapsed >= start_t && (step.z_prio > 0) == behind_navi {
                        let mode = (step.flags >> 2) & 3;
                        let (x_fp, y_fp) = match mode {
                            0 => (step.x_fp, step.y_fp),
                            1 => (
                                base_x_fp.wrapping_add(step.x_fp),
                                base_y_fp.wrapping_add(step.y_fp),
                            ),
                            2 => (step.x_fp.wrapping_sub(def_anchor_x), step.y_fp),
                            _ => (
                                base_x_fp
                                    .wrapping_add(step.x_fp)
                                    .wrapping_sub(def_anchor_x),
                                base_y_fp.wrapping_add(step.y_fp),
                            ),
                        };
                        let (sx, sy) = arena_fp_to_screen(attacker, x_fp, y_fp, shake_x, shake_y);
                        let local_tick = elapsed - start_t;
                        match step.kind {
                            0 => {
                                if let Some(&(cat4_sub, script_id, pal)) =
                                    assets.rom_vfx.obj14_table.get(usize::from(step.effect_id))
                                    && let Some(sprite) = assets.vfx_sprite(4, cat4_sub)
                                    && let Some(tok) = sprite.sample_script(script_id, local_tick)
                                    && let Some(pose) = sprite.poses.get(usize::from(tok))
                                {
                                    frame.blit_rom_pose(
                                        pose,
                                        pal,
                                        sx,
                                        sy,
                                        attacker == Side::Right,
                                        255,
                                    );
                                }
                            }
                            1 => {
                                draw_rom_obj15(
                                    assets,
                                    step.effect_id,
                                    local_tick,
                                    attacker,
                                    sx,
                                    sy,
                                    frame,
                                );
                            }
                            _ => {}
                        }
                    }
                    start_t = start_t.saturating_add(u32::from(step.delay));
                }
            }
        }
    }
}

fn draw_rom_obj15(
    assets: &mut GpAssets,
    obj15_id: u8,
    local_tick: u32,
    attacker: Side,
    sx: i32,
    sy: i32,
    frame: &mut Frame,
) {
    let Some(steps) = assets
        .rom_vfx
        .obj15_table
        .get(usize::from(obj15_id))
        .cloned()
    else {
        return;
    };
    let mut rem = local_tick;
    for step in steps {
        let anim_dur = assets
            .vfx_sprite(2, step.cat2_sub)
            .map_or(1, |sp| sp.script_duration(step.script_id).max(1));
        let wait_anim = (step.flags & 2) != 0;
        let step_dur = if wait_anim {
            anim_dur.saturating_add(u32::from(step.hold_frames))
        } else {
            u32::from(step.hold_frames).max(1)
        };
        if rem < step_dur {
            let pal = step.flags >> 4;
            // Bit 2 (`0x04`) toggles HFLIP on the Right side so asymmetric sprites do not mirror.
            let hflip = (attacker == Side::Right) && (step.flags & 4) == 0;
            if let Some(sprite) = assets.vfx_sprite(2, step.cat2_sub)
                && let Some(tok) = sprite.sample_script_hold(step.script_id, rem)
                && let Some(pose) = sprite.poses.get(usize::from(tok))
            {
                frame.blit_rom_pose(pose, pal, sx, sy, hflip, 255);
            }
            return;
        }
        rem -= step_dur;
    }
}
