//! Pixel-exact 240x160 GBA Battle Chip GP framebuffer composer.

use crate::assets::{GpAssets, Palette16, Rgba, Tile4};
use crate::text::PixelFont;
use saito_gp_battle::Side;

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

/// Portrait or right-side 1:1 64x56 Chip card + 24-tick HP bar shown in the bottom box.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Portrait {
    /// Full 30-column dialogue box with Mr. Prog 40x48 portrait on the left (`x = 8..48`).
    MrProg,
    /// Authentic GBA layout: 22-column dialogue box on the left (`x = 0..176`),
    /// full 1:1 unscaled `64x56` chip/Navi card artwork on the right (`x = 176..240, y = 88..144`),
    /// and the 24-tick green Chip HP bar directly beneath (`x = 176..240, y = 144..152`).
    Card { chip_id: u8, hp: u16, max_hp: u16 },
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
    /// White hit-flash overlay (true during brief impact blink).
    pub hit_flash: bool,
    /// Active barrier/aura/defense visual tint (`Some(chip_id)`).
    pub defense_chip: Option<u8>,
    /// Paralyzed electric flicker.
    pub paralyzed: bool,
    /// Optional floating popup text (`-50`, `+50`, `MISS`, `GUARD`).
    pub popup: Option<(String, [u8; 4], i32)>,
}

/// Complete immutable snapshot needed to render one `240x160` Battle Chip GP frame.
#[derive(Clone, Debug)]
pub struct RenderScene {
    pub tick: u64,
    pub bg_id: u8,
    pub stage: u8,
    pub turn: u8,
    pub fighters: [FighterView; 2],
    pub gauges: [u8; 2],
    /// Optional flashing banner on row 19 when a side triggers Slot-In (`Some((side, is_r))`).
    pub slot_in_flash: Option<(Side, bool)>,
    pub portrait: Portrait,
    pub message: String,
    pub show_prompt_arrow: bool,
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
    // 1. Layer 0: Scrolling animated BG2 (`y = 0..96`).
    draw_background(assets, scene.bg_id, scene.tick, frame);

    // 2. Layer 1: Dynamic 240x32 battle stage floor (`y = 64..96`, fields 0..6).
    let stage = usize::from(scene.stage.min(6));
    frame.blit_rgba(&assets.floors[stage].rgba, 240, 32, 0, 64, false, false, false);

    // 3. Layer 2: Unclipped Left & Right Navis at authentic GBA anchors `(60, 80)` & `(180, 80)`.
    for side in [Side::Left, Side::Right] {
        let i = side as usize;
        let f = &scene.fighters[i];
        let anchor_x = if side == Side::Left { 60 } else { 180 } + f.offset_x;
        let anchor_y = 80;
        let hflip = side == Side::Right;

        // Draw Navi OBJ sprite unclipped directly onto the 240x160 arena.
        if let Some(sprite) = assets.navi(f.navi_id) {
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

        // Draw authentic GBA metallic `GUARD` badge + 16x16 chip icon under the HP box
        // whenever this fighter has an active defense/barrier/trap/counter chip.
        if let Some(chip_id) = f.defense_chip {
            draw_guard_badge(assets, frame, side, chip_id);
        }

        // Floating damage/heal/status popup above the fighter.
        if let Some((text, color, lift)) = &f.popup {
            font.draw_popup(
                &mut frame.rgba,
                WIDTH,
                HEIGHT,
                anchor_x,
                (30 - lift).max(16),
                *color,
                [16, 16, 24, 255],
                text,
            );
        }
    }

    // 4. Layer 3: Top GBA HUD (`y = 0..16`).
    draw_top_hud(assets, scene, frame);

    // 5. Layer 4: Bottom GBA Dialogue Box (`y = 88..152`) + Portrait / Chip Art + Crisp Pixel Text.
    draw_dialog_box(assets, font, scene, frame);

    // 6. Layer 5: Bottom GBA Slot-In Gauge Bar (`y = 152..160`).
    draw_gauge_bar(assets, scene, frame);
}

fn draw_background(assets: &mut GpAssets, bg_id: u8, tick: u64, frame: &mut Frame) {
    if let Some(bg) = assets.background(bg_id) {
        let frame_idx = if bg.frames.len() > 1 {
            ((tick / u64::from(bg.delay.max(1))) as usize) % bg.frames.len()
        } else {
            0
        };
        let src = &bg.frames[frame_idx];
        let bw = bg.width as i32;
        let bh = bg.height as i32;
        let ox = ((tick as i64 * i64::from(bg.scroll_x)) >> 4).rem_euclid(i64::from(bw)) as i32;
        let oy = ((tick as i64 * i64::from(bg.scroll_y)) >> 4).rem_euclid(i64::from(bh)) as i32;
        for y in 0..96i32 {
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
        frame.fill_rect(0, 0, WIDTH as i32, 96, [12, 14, 24, 255]);
    }
}

fn draw_guard_badge(assets: &mut GpAssets, frame: &mut Frame, side: Side, chip_id: u8) {
    let pal = assets.dialog.box_pal;
    let top = assets.dialog.guard_top;
    let bot = assets.dialog.guard_bot;
    let label = assets.dialog.guard_label;

    if side == Side::Left {
        // Authentic GBA OAM positions: top 32x16 at (0, 19), bottom 24x8 at (0, 35),
        // "GUARD" 24x8 at (0, 41), 16x16 chip icon at (3, 22).
        for row in 0..2usize {
            for col in 0..4usize {
                frame.draw_tile(
                    &top[row * 4 + col],
                    &pal,
                    col as i32 * 8,
                    19 + row as i32 * 8,
                    false,
                    false,
                );
            }
        }
        for (col, tile) in bot.iter().enumerate() {
            frame.draw_tile(tile, &pal, col as i32 * 8, 35, false, false);
        }
        for (col, tile) in label.iter().enumerate() {
            frame.draw_tile(tile, &pal, col as i32 * 8, 41, false, false);
        }
        if let Some(icon) = assets.chip_icon(chip_id) {
            frame.blit_rgba(&icon.rgba, 16, 16, 3, 22, false, false, false);
        }
    } else {
        // Right side mirrors the metallic frame onto the right edge (`x = 208..240`),
        // keeping `GUARD` text and the 16x16 icon unflipped for legibility!
        for row in 0..2usize {
            for col in 0..4usize {
                frame.draw_tile(
                    &top[row * 4 + (3 - col)],
                    &pal,
                    208 + col as i32 * 8,
                    19 + row as i32 * 8,
                    true,
                    false,
                );
            }
        }
        for (col, tile) in bot.iter().rev().enumerate() {
            frame.draw_tile(tile, &pal, 216 + col as i32 * 8, 35, true, false);
        }
        for (col, tile) in label.iter().enumerate() {
            frame.draw_tile(tile, &pal, 217 + col as i32 * 8, 41, false, false);
        }
        if let Some(icon) = assets.chip_icon(chip_id) {
            frame.blit_rgba(&icon.rgba, 16, 16, 221, 22, false, false, false);
        }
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
    let cream = assets.dialog.box_pal[1];
    let ink = assets.dialog.box_pal[3];
    let name_ink = assets.dialog.name_ink;

    let box_cols: i32 = match scene.portrait {
        Portrait::MrProg => 30,
        Portrait::Card { .. } => 22,
    };
    let box_px = box_cols * 8;
    frame.fill_rect(4, 92, box_px - 8, 56, cream);

    let d = &assets.dialog;
    let pal = &d.box_pal;
    // Top border (`row 11`, `y = 88`)
    frame.draw_tile(&d.tl, pal, 0, 88, false, false);
    for col in 1..(box_cols - 1) {
        frame.draw_tile(&d.top, pal, col * 8, 88, false, false);
    }
    frame.draw_tile(&d.tr, pal, (box_cols - 1) * 8, 88, false, false);
    // Side borders (`rows 12..14` plain, `rows 15..17` authentic side tabs).
    for row in 12..15 {
        frame.draw_tile(&d.left, pal, 0, row * 8, false, false);
        frame.draw_tile(&d.right, pal, (box_cols - 1) * 8, row * 8, false, false);
    }
    for (idx, row) in (15..18).enumerate() {
        frame.draw_tile(&d.left_tabs[idx], pal, 0, row * 8, false, false);
        frame.draw_tile(
            &d.right_tabs[idx],
            pal,
            (box_cols - 1) * 8,
            row * 8,
            false,
            false,
        );
    }
    // Bottom border (`row 18`, `y = 144`)
    frame.draw_tile(&d.bl, pal, 0, 144, false, false);
    for col in 1..(box_cols - 2) {
        frame.draw_tile(&d.bot, pal, col * 8, 144, false, false);
    }
    if scene.show_prompt_arrow {
        let arrow = if (scene.tick / 16).is_multiple_of(2) {
            &d.arrow_a
        } else {
            &d.arrow_b
        };
        let ax = (box_cols - 2) * 8;
        frame.draw_tile(&arrow[0], pal, ax, 17 * 8, false, false);
        frame.draw_tile(&arrow[1], pal, ax + 8, 17 * 8, false, false);
        frame.draw_tile(&arrow[2], pal, ax, 18 * 8, false, false);
        frame.draw_tile(&arrow[3], pal, ax + 8, 18 * 8, false, false);
    } else {
        frame.draw_tile(&d.bot, pal, (box_cols - 2) * 8, 144, false, false);
        frame.draw_tile(&d.br, pal, (box_cols - 1) * 8, 144, false, false);
    }

    match scene.portrait {
        Portrait::MrProg => {
            // Left 40x48 Mr. Prog portrait (`x = 8..48, y = 96..144`).
            let prog = &assets.dialog.prog_tiles;
            let ppal = &assets.dialog.prog_pal;
            for idx in 0..30 {
                let cx = 8 + (idx % 5) as i32 * 8;
                let cy = 96 + (idx / 5) as i32 * 8;
                let tile_idx = if idx >= 28 { 4 } else { idx };
                frame.draw_tile(&prog[tile_idx], ppal, cx, cy, false, false);
            }
            font.draw_wrapped_styled(
                &mut frame.rgba,
                WIDTH,
                HEIGHT,
                60,
                96,
                172,
                48,
                ink,
                name_ink,
                &scene.message,
            );
        }
        Portrait::Card {
            chip_id,
            hp,
            max_hp,
        } => {
            // Dialogue text inside the 22-column box (`x = 8..168, y = 96..144`).
            font.draw_wrapped_styled(
                &mut frame.rgba,
                WIDTH,
                HEIGHT,
                8,
                96,
                160,
                48,
                ink,
                name_ink,
                &scene.message,
            );
            // Full 1:1 unscaled 64x56 card artwork on the right (`x = 176..240, y = 88..144`).
            frame.fill_rect(176, 88, 64, 56, [24, 26, 38, 255]);
            if let Some(card) = assets.card_art(chip_id) {
                frame.blit_rgba(&card.rgba, card.width, card.height, 176, 88, false, false, false);
            }
            // Authentic 24-tick green Chip HP bar directly beneath the card (`cols 22..30, y = 144`).
            let bar = &assets.dialog.chip_hp_bar;
            let bpal = &assets.dialog.box_pal;
            frame.draw_tile(&bar[0], bpal, 22 * 8, 144, false, false);
            let ticks: usize = if max_hp == 0 || hp == 0 {
                0
            } else {
                let scaled = (u32::from(hp) * 24).div_ceil(u32::from(max_hp));
                (scaled as usize).clamp(1, 24)
            };
            for col in 0..6usize {
                let seg = ticks.saturating_sub(col * 4).min(4);
                frame.draw_tile(&bar[1 + seg], bpal, (23 + col as i32) * 8, 144, false, false);
            }
            frame.draw_tile(&bar[6], bpal, 29 * 8, 144, false, false);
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

    // Center animated `>>>>` arrows (`cols 13..17`: red during actions, green when ready).
    let arrows = if (scene.tick / 30).is_multiple_of(2) {
        &g.arrows_a
    } else {
        &g.arrows_b
    };
    for (i, tile) in arrows.iter().enumerate() {
        frame.draw_tile(tile, arrow_pal, (13 + i as i32) * 8, y, false, false);
    }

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
