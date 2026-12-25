//! Pixel-exact 240x160 GBA Battle Chip GP framebuffer composer.

use crate::assets::{BannerKind, GpAssets, Palette16, Rgba, Tile4};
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

/// Portrait or 1:1 `64x56` Chip/Navi card + 24-tick HP bar shown in the bottom box.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Portrait {
    /// Dialogue box completely hidden (clean full-height arena during banners & transitions).
    None,
    /// Full 30-column dialogue box with Mr. Prog 40x48 portrait on the left (`x = 8..48`).
    MrProg,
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
    /// Elapsed 60Hz frames since this popup spawned (`0..42`).
    pub elapsed: u32,
    /// Horizontal stagger offset (for multi-hit bursts).
    pub offset_x: i32,
    /// Vertical stagger offset (for multi-hit bursts).
    pub offset_y: i32,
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
    /// Whether the Navi sprite is visible on the arena (`false` after KO logout dissolve).
    pub visible: bool,
    /// White hit-flash overlay (true during brief impact blink).
    pub hit_flash: bool,
    /// Active barrier/aura/defense visual tint (`Some(chip_id)`).
    pub defense_chip: Option<u8>,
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
    pub stage: u8,
    pub turn: u8,
    /// Arena impact screen-shake offset in GBA pixels (applied to BG2, stage floor, and Navis; HUD stays steady).
    pub shake_x: i32,
    pub shake_y: i32,
    pub fighters: [FighterView; 2],
    pub gauges: [u8; 2],
    /// Native row-19 `[R]/[L] スロットインエントリー!!` / `SLOT IN!` strip per side when queued or firing.
    pub slot_in_entry: [Option<Socket>; 2],
    /// Optional flashing banner on row 19 when a side triggers Slot-In (`Some((side, is_r))`).
    pub slot_in_flash: Option<(Side, bool)>,
    /// Optional dual `PROGRAM DECK` route-selection mini-boards (`y = 72..152`).
    pub deck_selection: Option<DeckSelectionView>,
    /// Optional full-height Operator Slot-In Cut-In portrait & flash overlay.
    pub cut_in: Option<CutInOverlay>,
    pub portrait: Portrait,
    pub message: String,
    /// Vertical slide offset (`0` = fully open at `y = 88`, `64` = hidden below row 19).
    pub dialog_slide_y: i32,
    /// Typewriter reveal limit (`None` = show full message, `Some(n)` = first `n` visible chars).
    pub text_reveal: Option<usize>,
    pub show_prompt_arrow: bool,
    /// Optional official GBA ribbon banner (`BATTLE START!`, `TURN START!`, `NETNAVI LOGOUT`, etc.).
    pub banner: Option<BannerOverlay>,
    /// Whether an action is currently playing (turns center `>>>>` arrows red like GBA).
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
    // 1. Layer 0: Full-height scrolling animated BG2 (`y = 0..152`, with subtle impact shake).
    draw_background(assets, scene.bg_id, scene.tick, scene.shake_x, scene.shake_y, frame);

    // 2. Layer 1: Dynamic 240x32 battle stage floor (`y = 64..96`, fields 0..6, edge-extended on shake).
    let stage = usize::from(scene.stage.min(6));
    draw_stage_floor(&assets.floors[stage].rgba, scene.shake_x, scene.shake_y, frame);

    // 3. Layer 2: Unclipped Left & Right Navis at authentic GBA anchors `(60, 80)` & `(180, 80)`.
    for side in [Side::Left, Side::Right] {
        let i = side as usize;
        let f = &scene.fighters[i];
        let anchor_x = if side == Side::Left { 60 } else { 180 } + f.offset_x + scene.shake_x;
        let anchor_y = 80 + scene.shake_y;
        let hflip = side == Side::Right;

        // Draw Navi OBJ sprite unclipped directly onto the 240x160 arena.
        if f.visible
            && let Some(sprite) = assets.navi(f.navi_id)
        {
            let tok = usize::from(f.pose_token).min(sprite.poses.len().saturating_sub(1));
            let pose = &sprite.poses[tok];
            let dst_x = if hflip {
                anchor_x - pose.origin_x - pose.width as i32
            } else {
                anchor_x + pose.origin_x
            };
            let dst_y = anchor_y + pose.origin_y;
            let elec_tint = f.paralyzed && (scene.tick / 6).is_multiple_of(2);
            frame.blit_rgba(
                &pose.rgba,
                pose.width,
                pose.height,
                dst_x,
                dst_y,
                hflip,
                f.hit_flash,
                elec_tint,
            );
        }

        // Draw authentic GBA metallic `GUARD` badge + 16x16 chip icon, with fly-in from above Navi.
        if let Some(chip_id) = f.defense_chip {
            draw_guard_badge(assets, frame, side, chip_id, f.guard_fly_in);
        }

        // Authentic ROM `8x8` bouncy floating damage digits & status popups over struck Navi.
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
        draw_cut_in(assets, cut_in, scene.tick, frame);
    }

    // 8. Layer 7: Bottom GBA Slot-In Gauge / Native Slot-In Entry Bar (`y = 152..160`).
    draw_gauge_bar(assets, scene, frame);
}

/// Crisp 6x6 GBA yellow pulsing indicator orb shown beside `[R]/[L]` on row 19.
fn draw_slot_orb(frame: &mut Frame, dst_x: i32, dst_y: i32, bright: bool) {
    const MASK: [&str; 6] = [
        ".RRRR.",
        "RHYYYR",
        "RYYYYR",
        "RYYYYR",
        "RYYYOR",
        ".RRRR.",
    ];
    let (hi, mid, rim, shade) = if bright {
        (
            [255, 255, 224, 255],
            [255, 240, 64, 255],
            [216, 128, 16, 255],
            [248, 184, 32, 255],
        )
    } else {
        (
            [255, 232, 128, 255],
            [240, 176, 32, 255],
            [168, 72, 16, 255],
            [208, 112, 24, 255],
        )
    };
    for (ry, row) in MASK.iter().enumerate() {
        for (rx, ch) in row.bytes().enumerate() {
            let col = match ch {
                b'H' => hi,
                b'Y' => mid,
                b'O' => shade,
                b'R' => rim,
                _ => continue,
            };
            frame.put_pixel(dst_x + 1 + rx as i32, dst_y + 1 + ry as i32, col);
        }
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
            let pitch = 7i32;
            let total_w = (count - 1) * pitch + 8;
            let start_x = anchor_x + popup.offset_x - total_w / 2;
            // Authentic GBA vertical anchor right over the Navi's torso/feet (`y = 66`),
            // with per-digit 2-frame staggered parabolic hop (`sheet_big_hit.png` row 6).
            let base_y = 66 + popup.offset_y;

            for (idx, ch) in text.bytes().enumerate() {
                let d = usize::from(ch.saturating_sub(b'0')).min(9);
                let stagger = (idx as u32) * 2;
                if popup.elapsed < stagger {
                    continue;
                }
                let dt = popup.elapsed - stagger;
                let hop = if dt < 14 {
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

fn draw_stage_floor(src: &[u8], shake_x: i32, shake_y: i32, frame: &mut Frame) {
    for y in 0..32usize {
        let py = 64 + y as i32 + shake_y;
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

        // 3. Draw all 12 `16x16` chip/Navi icons + golden route selection glow!
        let path = deck.paths[i];
        let slot_screen_pos = |slot: usize| -> (i32, i32) {
            let (lx, ly) = DECK_LEFT_SLOTS[slot];
            let sx = if is_right { 240 - lx - 16 } else { lx } + offset_x;
            (sx, top_y + ly)
        };

        for slot in 0..12usize {
            let (sx, sy) = slot_screen_pos(slot);
            let chip_id = deck.slots[i][slot];
            let is_spent = deck.spent[i][slot];
            let route_pos = path.iter().position(|&s| s == slot);
            let is_selected = route_pos.is_some_and(|p| p < deck.lit_steps);
            let is_active = route_pos.is_some() && route_pos == deck.active_step;

            // Draw recessed dark socket interior.
            let x0 = sx.max(clip_min);
            let x1 = (sx + 16).min(clip_max);
            if x1 > x0 {
                frame.fill_rect(x0, sy, x1 - x0, 16, [28, 34, 44, 255]);
            }

            if chip_id != 0
                && let Some(icon) = assets.chip_icon(chip_id)
            {
                let pulse_bright = is_active && (tick / 3).is_multiple_of(2);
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
                        let col = if pulse_bright {
                            [
                                icon.rgba[si].saturating_add(140),
                                icon.rgba[si + 1].saturating_add(130),
                                icon.rgba[si + 2].saturating_add(55),
                                a,
                            ]
                        } else if is_selected {
                            [
                                icon.rgba[si].saturating_add(48),
                                icon.rgba[si + 1].saturating_add(44),
                                icon.rgba[si + 2].saturating_add(16),
                                a,
                            ]
                        } else if is_spent {
                            [
                                icon.rgba[si] / 3,
                                icon.rgba[si + 1] / 3,
                                icon.rgba[si + 2] / 3,
                                a,
                            ]
                        } else {
                            [icon.rgba[si], icon.rgba[si + 1], icon.rgba[si + 2], a]
                        };
                        frame.put_pixel(fx, fy, col);
                    }
                }
            }

            // Crisp golden highlight border around selected route slots (matching GBA `sheet_deck.png`).
            if is_selected {
                let border = if is_active && (tick / 3).is_multiple_of(2) {
                    [255, 255, 224, 255]
                } else {
                    [255, 232, 64, 255]
                };
                for d in 0..16i32 {
                    for (px, py) in [
                        (sx + d, sy),
                        (sx + d, sy + 15),
                        (sx, sy + d),
                        (sx + 15, sy + d),
                    ] {
                        if px >= clip_min && px < clip_max && (0..152).contains(&py) {
                            frame.put_pixel(px, py, border);
                        }
                    }
                }
            }
        }
    }
}

fn draw_cut_in(assets: &GpAssets, cut_in: CutInOverlay, tick: u64, frame: &mut Frame) {
    let dur = cut_in.duration.max(24);
    if cut_in.elapsed >= dur {
        return;
    }
    let art = assets.operator_cut_in(cut_in.operator_idx);
    let is_left = cut_in.side == Side::Left;
    // Verified GBA OAM coordinates: Left x=56, Right x=120.
    let target_x = if is_left { 56i32 } else { 120i32 };
    let off_x = if is_left { -64i32 } else { 244i32 };

    let x = if cut_in.elapsed < 10 {
        let u = (10 - cut_in.elapsed) as i32;
        target_x + ((off_x - target_x) * u * u * u) / (10 * 10 * 10)
    } else if cut_in.elapsed >= dur - 8 {
        let u = (cut_in.elapsed - (dur - 8)).min(8) as i32;
        target_x + ((off_x - target_x) * u * u) / (8 * 8)
    } else {
        target_x
    };

    // Subtle horizontal speedline tint behind the cut-in strip (`y = 0..152`).
    let stripe_tint: Rgba = if is_left {
        [248, 128, 48, 72]
    } else {
        [56, 124, 248, 72]
    };
    let scroll = (tick as i32 * 9) % 24;
    for y in 0..152i32 {
        if ((y + scroll) / 3) % 3 == 0 {
            frame.fill_rect(0, y, WIDTH as i32, 1, stripe_tint);
        }
    }

    // Crisp vertical white cut-in panel (`64x152`) with 1px dark outline behind the 64x160 operator portrait.
    frame.fill_rect(x - 1, 0, 1, 152, [24, 28, 40, 255]);
    frame.fill_rect(x, 0, 64, 152, [248, 250, 255, 255]);
    frame.fill_rect(x + 64, 0, 1, 152, [24, 28, 40, 255]);

    // Blit full-height `64x160` ROM operator artwork clipped cleanly above row 19 (`y < 152`).
    for py in 0..152usize {
        for px in 0..art.width {
            let si = (py * art.width + px) * 4;
            let a = art.rgba[si + 3];
            if a == 0 {
                continue;
            }
            let fx = x + px as i32;
            if (0..WIDTH as i32).contains(&fx) {
                frame.put_pixel(fx, py as i32, [art.rgba[si], art.rgba[si + 1], art.rgba[si + 2], a]);
            }
        }
    }

    // Brief GBA white entrance/exit flash (`sheet_cutin_chaud.png` row 4 col 3 & row 5 col 4).
    let flash_alpha = if cut_in.elapsed < 8 {
        ((8 - cut_in.elapsed) * 26).min(208) as u8
    } else if cut_in.elapsed >= dur - 8 {
        let rem = dur - cut_in.elapsed;
        let peak = if rem > 4 { 8 - rem } else { rem };
        (peak * 42).min(176) as u8
    } else {
        0
    };
    if flash_alpha > 0 {
        frame.fill_rect(0, 0, WIDTH as i32, 152, [255, 255, 255, flash_alpha]);
    }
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
        Portrait::MrProg => (0, 30),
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
    // Top border (`row 11`, `y = 88 + dy`)
    frame.draw_tile(&d.tl, pal, box_x, 88 + dy, false, false);
    for col in 1..(box_cols - 1) {
        frame.draw_tile(&d.top, pal, box_x + col * 8, 88 + dy, false, false);
    }
    frame.draw_tile(&d.tr, pal, box_x + (box_cols - 1) * 8, 88 + dy, false, false);
    // Side borders (`rows 12..14` plain, `rows 15..17` authentic side tabs).
    for row in 12..15 {
        frame.draw_tile(&d.left, pal, box_x, row * 8 + dy, false, false);
        frame.draw_tile(
            &d.right,
            pal,
            box_x + (box_cols - 1) * 8,
            row * 8 + dy,
            false,
            false,
        );
    }
    for (idx, row) in (15..18).enumerate() {
        frame.draw_tile(&d.left_tabs[idx], pal, box_x, row * 8 + dy, false, false);
        frame.draw_tile(
            &d.right_tabs[idx],
            pal,
            box_x + (box_cols - 1) * 8,
            row * 8 + dy,
            false,
            false,
        );
    }
    // Bottom border (`row 18`, `y = 144 + dy`)
    frame.draw_tile(&d.bl, pal, box_x, 144 + dy, false, false);
    for col in 1..(box_cols - 2) {
        frame.draw_tile(&d.bot, pal, box_x + col * 8, 144 + dy, false, false);
    }
    if scene.show_prompt_arrow {
        let arrow = if (scene.tick / 16).is_multiple_of(2) {
            &d.arrow_a
        } else {
            &d.arrow_b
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

    match scene.portrait {
        Portrait::None => {}
        Portrait::MrProg => {
            // Left 40x48 Mr. Prog portrait (`x = 8..48, y = 96..144 + dy`).
            let prog = &assets.dialog.prog_tiles;
            let ppal = &assets.dialog.prog_pal;
            for idx in 0..30 {
                let cx = 8 + (idx % 5) as i32 * 8;
                let cy = 96 + (idx / 5) as i32 * 8 + dy;
                let tile_idx = if idx >= 28 { 4 } else { idx };
                frame.draw_tile(&prog[tile_idx], ppal, cx, cy, false, false);
            }
            if text_h >= 12 {
                font.draw_wrapped_rich(
                    &mut frame.rgba,
                    WIDTH,
                    HEIGHT,
                    60,
                    text_y,
                    172,
                    text_h,
                    ink,
                    blue_ink,
                    red_ink,
                    scene.text_reveal,
                    &scene.message,
                );
            }
        }
        Portrait::Card {
            side,
            chip_id,
            hp,
            max_hp,
            fx,
        } => {
            // Dialogue text inside the 22-column box (`x = box_x+8..box_x+168`).
            if text_h >= 12 {
                font.draw_wrapped_rich(
                    &mut frame.rgba,
                    WIDTH,
                    HEIGHT,
                    box_x + 8,
                    text_y,
                    160,
                    text_h,
                    ink,
                    blue_ink,
                    red_ink,
                    scene.text_reveal,
                    &scene.message,
                );
            }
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
            let ticks: usize = if max_hp == 0 || hp == 0 {
                0
            } else {
                let scaled = (u32::from(hp) * 24).div_ceil(u32::from(max_hp));
                (scaled as usize).clamp(1, 24)
            };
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
    let arrow_pal = if scene.in_action {
        &g.pal_red
    } else {
        &g.pal_green
    };

    frame.draw_tile(&g.outer_cap, arrow_pal, 0, y, false, false);
    frame.draw_tile(&g.outer_cap, arrow_pal, 29 * 8, y, true, false);

    // Left half (`cols 1..13`): native `[R]/[L] スロットインエントリー!!` / `SLOT IN!` strip or gauge bar.
    if let Some(sock) = scene.slot_in_entry[0] {
        let badge = if sock == Socket::R {
            &g.badge_r
        } else {
            &g.badge_l
        };
        let start_col = if g.entry_text.len() <= 6 { 2 } else { 1 };
        draw_slot_orb(frame, start_col * 8, y, (scene.tick / 6).is_multiple_of(2));
        frame.draw_tile(badge, &g.pal_red, (start_col + 1) * 8, y, false, false);
        for (idx, tile) in g.entry_text.iter().enumerate() {
            frame.draw_tile(
                tile,
                &g.pal_red,
                (start_col + 2 + idx as i32) * 8,
                y,
                false,
                false,
            );
        }
    } else {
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

    // Center animated `>>>>` arrows (`cols 13..17`: red during actions, green when ready).
    let arrows = if (scene.tick / 30).is_multiple_of(2) {
        &g.arrows_a
    } else {
        &g.arrows_b
    };
    for (i, tile) in arrows.iter().enumerate() {
        frame.draw_tile(tile, arrow_pal, (13 + i as i32) * 8, y, false, false);
    }

    // Right half (`cols 17..29`): native `[R]/[L] スロットインエントリー!!` / `SLOT IN!` strip or gauge bar.
    if let Some(sock) = scene.slot_in_entry[1] {
        let badge = if sock == Socket::R {
            &g.badge_r
        } else {
            &g.badge_l
        };
        let start_col = if g.entry_text.len() <= 6 { 19 } else { 18 };
        draw_slot_orb(frame, start_col * 8, y, (scene.tick / 6).is_multiple_of(2));
        frame.draw_tile(badge, &g.pal_red, (start_col + 1) * 8, y, false, false);
        for (idx, tile) in g.entry_text.iter().enumerate() {
            frame.draw_tile(
                tile,
                &g.pal_red,
                (start_col + 2 + idx as i32) * 8,
                y,
                false,
                false,
            );
        }
    } else {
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
}
