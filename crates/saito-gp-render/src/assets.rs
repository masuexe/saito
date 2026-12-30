//! Authentic ROM graphics extraction for Battle Chip GP (`A89J` and `A89E`).
//!
//! Decodes all 6 GBA battle layers directly from cartridge bytes:
//! - BG2: All 57 scrolling animated battle backgrounds (`BattleBgDescriptors`)
//! - BG1: All 7 battle stage floor strips (`0..=6`, 240x32)
//! - OBJ: All 40 Navi OBJ sprite sheets (serving all 49 Navis `200..=248`), unclipped
//! - Top HUD: HP boxes (white/blue/red digits), `PROGRAM` pips, `TURN` plate (`0x30D800`)
//! - Dialogue box: 9-slice cream frame, blinking prompt arrow, Mr. Prog 40x48 portrait,
//!   and 64x56 chip/Navi card artwork
//! - Bottom Slot-In gauge bar: sub-pixel red fill, `0%..100%` digits, red/green `>>>>` arrows,
//!   and `R/L` Slot-In entry banner tiles.

use exegp_compat::Region;
use std::collections::BTreeMap;

pub type Rgba = [u8; 4];
pub type Palette16 = [Rgba; 16];

/// GBA 4bpp 8x8 tile (32 bytes, low nibble = left pixel).
pub type Tile4 = [u8; 32];

fn u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    let chunk = bytes.get(off..off + 2)?;
    Some(u16::from_le_bytes([chunk[0], chunk[1]]))
}

fn u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let chunk = bytes.get(off..off + 4)?;
    Some(u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
}

fn rom_ptr(bytes: &[u8], off: usize) -> Option<usize> {
    let addr = u32_le(bytes, off)? as usize;
    let rel = addr.checked_sub(0x0800_0000)?;
    (rel < bytes.len()).then_some(rel)
}

fn rel_ptr(bytes: &[u8], slot: usize) -> Option<usize> {
    let delta = u32_le(bytes, slot)? as usize;
    let target = slot.checked_add(delta)?;
    (target < bytes.len()).then_some(target)
}

pub fn decode_rgb555(value: u16, opaque: bool) -> Rgba {
    let ch = |v: u16| -> u8 {
        let c = (v & 31) as u8;
        (c << 3) | (c >> 2)
    };
    [
        ch(value),
        ch(value >> 5),
        ch(value >> 10),
        if opaque { 255 } else { 0 },
    ]
}

pub fn decode_palette(bytes: &[u8], off: usize) -> Option<Palette16> {
    let raw = bytes.get(off..off + 32)?;
    let mut pal = [[0u8; 4]; 16];
    for (i, slot) in pal.iter_mut().enumerate() {
        let v = u16::from_le_bytes([raw[i * 2], raw[i * 2 + 1]]);
        *slot = decode_rgb555(v, i != 0);
    }
    Some(pal)
}

fn read_tile(bytes: &[u8], off: usize) -> Option<Tile4> {
    let slice = bytes.get(off..off + 32)?;
    let mut tile = [0u8; 32];
    tile.copy_from_slice(slice);
    Some(tile)
}

fn read_tiles(bytes: &[u8], off: usize, count: usize) -> Option<Vec<Tile4>> {
    let raw = bytes.get(off..off.checked_add(count.checked_mul(32)?)?)?;
    let mut out = Vec::with_capacity(count);
    for &chunk in raw.as_chunks::<32>().0 {
        out.push(chunk);
    }
    Some(out)
}

/// Top battle HUD (`0x30D800` in both A89J and A89E, 96 tiles + `BG_PAL[7]`).
#[derive(Clone)]
pub struct TopHudAssets {
    pub tiles: Vec<Tile4>,
    pub palette: Palette16,
}

impl TopHudAssets {
    pub fn read(rom: &[u8], region: Region) -> Option<Self> {
        let pal_off = match region {
            Region::Japan => 0x6b268,
            Region::Us => 0x6b560,
        };
        Some(Self {
            tiles: read_tiles(rom, 0x30d800, 96)?,
            palette: decode_palette(rom, pal_off)?,
        })
    }
}

/// Bottom dialogue box 9-slice border (with authentic side tabs), 2x2 animated
/// green prompt arrow, 24-tick Chip HP bar, GUARD badge frame + text, and
/// Mr. Prog 40x48 portrait.
#[derive(Clone)]
pub struct DialogAssets {
    /// The narrow card window uses a different left edge from Mr. Prog's box.
    pub card_left: [Tile4; 6],
    pub tl: Tile4,
    pub top: Tile4,
    pub tr: Tile4,
    pub left: Tile4,
    pub right: Tile4,
    /// Authentic GBA side-tab border tiles for rows 15, 16, 17 (`0x05E..0x063`).
    pub left_tabs: [Tile4; 3],
    pub right_tabs: [Tile4; 3],
    pub bl: Tile4,
    pub bot: Tile4,
    pub br: Tile4,
    /// 2x2 green downward prompt arrow frames (high, middle, low).
    pub arrow_high: [Tile4; 4],
    pub arrow_a: [Tile4; 4],
    pub arrow_b: [Tile4; 4],
    /// Authentic 7-tile Chip HP bar under 64x56 card (`0x30E420`: `[`, 0..4 green ticks, `]`).
    pub chip_hp_bar: [Tile4; 7],
    /// Authentic metallic `GUARD` badge (`32x16` top, `24x8` bottom, `24x8` `GUARD` label).
    pub guard_top: [Tile4; 8],
    pub guard_bot: [Tile4; 3],
    pub guard_label: [Tile4; 3],
    pub box_pal: Palette16,
    /// `BG_PAL[13]` color 3 (`0x14B6` = `#B52929` red highlight ink for P1 names & critical text).
    pub red_ink: Rgba,
    pub red_shadow: Rgba,
    /// `BG_PAL[14]` color 3 (`0x58A5` = `#2929B5` blue highlight ink for P2 names).
    pub name_ink: Rgba,
    pub name_shadow: Rgba,
    /// 40x48 Mr. Prog portrait (28 base tiles plus expression patches).
    pub prog_tiles: Vec<Tile4>,
    /// Operator IDs 50..56 and a generic opponent.
    pub operator_faces: [(Vec<Tile4>, Palette16); 8],
    pub prog_pal: Palette16,
}

impl DialogAssets {
    pub fn read(rom: &[u8], region: Region) -> Option<Self> {
        let (box_pal_off, red_pal_off, name_pal_off, prog_tiles_off, prog_pal_off, guard_off) =
            match region {
                Region::Japan => (0x5c664, 0x5c6a4, 0x5c6c4, 0x3b8104, 0x7d558, 0x434c1c),
                Region::Us => (0x5c95c, 0x5c99c, 0x5c9bc, 0x3a7b24, 0x7e168, 0x4235a4),
            };
        let chip_hp_bar = [
            read_tile(rom, 0x30e420)?,
            read_tile(rom, 0x30e440)?,
            read_tile(rom, 0x30e460)?,
            read_tile(rom, 0x30e480)?,
            read_tile(rom, 0x30e4a0)?,
            read_tile(rom, 0x30e4c0)?,
            read_tile(rom, 0x30e4e0)?,
        ];
        // 2D OBJ layout at guard_off (stride 6 tiles per row in this bank):
        // row 0: [0..4] top half of 32x16 frame; row 1: [6..10] bottom half of 32x16 frame
        // row 2: [12..15] 24x8 bottom bevel; row 3: [18..21] 24x8 "GUARD" label.
        let guard_top = [
            read_tile(rom, guard_off)?,
            read_tile(rom, guard_off + 32)?,
            read_tile(rom, guard_off + 2 * 32)?,
            read_tile(rom, guard_off + 3 * 32)?,
            read_tile(rom, guard_off + 6 * 32)?,
            read_tile(rom, guard_off + 7 * 32)?,
            read_tile(rom, guard_off + 8 * 32)?,
            read_tile(rom, guard_off + 9 * 32)?,
        ];
        let guard_bot = [
            read_tile(rom, guard_off + 12 * 32)?,
            read_tile(rom, guard_off + 13 * 32)?,
            read_tile(rom, guard_off + 14 * 32)?,
        ];
        let guard_label = [
            read_tile(rom, guard_off + 18 * 32)?,
            read_tile(rom, guard_off + 19 * 32)?,
            read_tile(rom, guard_off + 20 * 32)?,
        ];
        let red_pal = decode_palette(rom, red_pal_off)?;
        let name_pal = decode_palette(rom, name_pal_off)?;
        Some(Self {
            card_left: read_tiles(rom, 0x30caa0, 6)?.try_into().ok()?,
            tl: read_tile(rom, 0x30c8c0)?,
            top: read_tile(rom, 0x30c8e0)?,
            tr: read_tile(rom, 0x30c900)?,
            left: read_tile(rom, 0x30c2a0)?,
            right: read_tile(rom, 0x30c2e0)?,
            left_tabs: [
                read_tile(rom, 0x30c300)?,
                read_tile(rom, 0x30c340)?,
                read_tile(rom, 0x30c380)?,
            ],
            right_tabs: [
                read_tile(rom, 0x30c320)?,
                read_tile(rom, 0x30c360)?,
                read_tile(rom, 0x30c3a0)?,
            ],
            bl: read_tile(rom, 0x30ca40)?,
            bot: read_tile(rom, 0x30c440)?,
            br: read_tile(rom, 0x30ca80)?,
            arrow_high: [
                read_tile(rom, 0x30e6a0)?,
                read_tile(rom, 0x30e6c0)?,
                read_tile(rom, 0x30e6e0)?,
                read_tile(rom, 0x30e700)?,
            ],
            arrow_a: [
                read_tile(rom, 0x30e720)?,
                read_tile(rom, 0x30e740)?,
                read_tile(rom, 0x30e760)?,
                read_tile(rom, 0x30e780)?,
            ],
            arrow_b: [
                read_tile(rom, 0x30e7a0)?,
                read_tile(rom, 0x30e7c0)?,
                read_tile(rom, 0x30e7e0)?,
                read_tile(rom, 0x30e800)?,
            ],
            chip_hp_bar,
            guard_top,
            guard_bot,
            guard_label,
            box_pal: decode_palette(rom, box_pal_off)?,
            red_ink: red_pal[3],
            red_shadow: red_pal[2],
            name_ink: name_pal[3],
            name_shadow: name_pal[2],
            operator_faces: {
                // A89J BG map at 0x06002302, tiles 0xED..0x10A, palette 6.
                // A89E uses the same 30-tile face blocks in a relocated bank.
                let (tiles, palettes) = match region {
                    Region::Japan => (0x39b3a4, 0x769b4),
                    Region::Us => (0x38adc4, 0x775c4),
                };
                [0, 0x5e0, 0xbc0, 0x1320, 0x1840, 0x1ea0, 0x24c0, 0xcb00]
                    .into_iter().enumerate().map(|(i, offset)| {
                        let face = if i == 7 { 36 } else { i };
                        Some((read_tiles(rom, tiles + offset, 30)?, decode_palette(rom, palettes + face * 0x14c)?))
                    }).collect::<Option<Vec<_>>>()?.try_into().ok()?
            },
            prog_tiles: read_tiles(rom, prog_tiles_off, 40)?,
            prog_pal: decode_palette(rom, prog_pal_off)?,
        })
    }
}

/// Bottom Slot-In gauge bar (`row 19`, `y = 152..160`), including native ROM
/// `[R]/[L] スロットインエントリー!!` (`A89J`) / `SLOT IN!` (`A89E`) tiles.
#[derive(Clone)]
pub struct GaugeAssets {
    pub empty_bar: Tile4,
    pub bar_right_cap: Tile4,
    pub pct_sign: Tile4,
    pub pct_bracket: Tile4,
    pub outer_cap: Tile4,
    pub arrows_a: [Tile4; 4],
    pub arrows_b: [Tile4; 4],
    /// Sub-pixel bar fill tiles for 1..=8 px filled.
    pub fill: [Tile4; 8],
    /// Orange-white gauge digits `0..=9` plus `]1` for `100%`.
    pub digits: [Tile4; 10],
    pub hundred_one: Tile4,
    /// Native red circular `[R]` and `[L]` badges for row 19 Slot-In entry.
    pub badge_r: Tile4,
    pub badge_l: Tile4,
    /// Native `スロットインエントリー!!` (8 tiles, JP) or `SLOT IN!` (6 tiles, US) strip.
    pub entry_text: Vec<Tile4>,
    /// Native `チップ再せんたくOK!!` (8 tiles, JP) or `CHIP OK!` (6 tiles, US) strip.
    pub chip_ok_text: Vec<Tile4>,
    /// `BG_PAL[3]` (red bar + orange digits), `BG_PAL[4]` (yellow), `BG_PAL[5]` (green arrows/caps).
    pub pal_red: Palette16,
    pub pal_yellow: Palette16,
    pub pal_green: Palette16,
}

impl GaugeAssets {
    pub fn read(rom: &[u8], region: Region) -> Option<Self> {
        let (bar_base, tail_base, pal_base, entry_len, ok_len) = match region {
            Region::Japan => (0x31d0c0, 0x31d380, 0x81228, 8usize, 8usize),
            Region::Us => (0x31cf40, 0x31d180, 0x81e38, 6usize, 6usize),
        };
        let mut arrows_a = [[0u8; 32]; 4];
        let mut arrows_b = [[0u8; 32]; 4];
        for i in 0..4 {
            arrows_a[i] = read_tile(rom, tail_base + (2 + i) * 32)?;
            arrows_b[i] = read_tile(rom, tail_base + (6 + i) * 32)?;
        }
        let mut fill = [[0u8; 32]; 8];
        for (i, slot) in fill.iter_mut().enumerate() {
            *slot = read_tile(rom, tail_base + (10 + i) * 32)?;
        }
        let mut digits = [[0u8; 32]; 10];
        for (i, slot) in digits.iter_mut().enumerate() {
            *slot = read_tile(rom, tail_base + (18 + i) * 32)?;
        }
        let badge_l = read_tile(rom, bar_base + 4 * 32)?;
        let entry_text = read_tiles(rom, bar_base + 5 * 32, entry_len)?;
        let badge_r = read_tile(rom, bar_base + (5 + entry_len) * 32)?;
        let chip_ok_text = read_tiles(rom, bar_base + (6 + entry_len) * 32, ok_len)?;
        Some(Self {
            empty_bar: read_tile(rom, bar_base)?,
            bar_right_cap: read_tile(rom, bar_base + 32)?,
            pct_sign: read_tile(rom, bar_base + 3 * 32)?,
            pct_bracket: read_tile(rom, tail_base)?,
            outer_cap: read_tile(rom, tail_base + 32)?,
            arrows_a,
            arrows_b,
            fill,
            digits,
            hundred_one: read_tile(rom, tail_base + 28 * 32)?,
            badge_r,
            badge_l,
            entry_text,
            chip_ok_text,
            pal_red: decode_palette(rom, pal_base)?,
            pal_yellow: decode_palette(rom, pal_base + 32)?,
            pal_green: decode_palette(rom, pal_base + 64)?,
        })
    }
}

/// Official ROM `PROGRAM DECK` battle mini-board tiles (`0x30D0C0..0x30D6C0`, identical
/// in both `A89J` and `A89E`, tiles `0x13D..=0x16C`) and metallic orange/blue frame palettes.
#[derive(Clone)]
pub struct ProgramDeckAssets {
    /// 48 contiguous 4bpp tiles indexed relative to `0x13D` (`idx = tile_id - 0x13D`).
    pub tiles: Vec<Tile4>,
    pub pal_orange: Palette16,
    pub pal_blue: Palette16,
}

impl ProgramDeckAssets {
    pub fn read(rom: &[u8], region: Region) -> Option<Self> {
        let pal_base = match region {
            Region::Japan => 0x6afc4,
            Region::Us => 0x6b2bc,
        };
        Some(Self {
            tiles: read_tiles(rom, 0x30d0c0, 48)?,
            pal_orange: decode_palette(rom, pal_base)?,
            pal_blue: decode_palette(rom, pal_base + 32)?,
        })
    }

    pub fn tile(&self, tile_id: usize) -> Option<&Tile4> {
        tile_id.checked_sub(0x13d).and_then(|i| self.tiles.get(i))
    }
}

/// Full-height `64x160` anime Operator Slot-In Cut-In portrait decoded directly from ROM.
///
/// All 7 playable operators sit contiguously at fixed stride `0x1834` starting at
/// `0x435C60` (`A89J`) / `0x4245E8` (`A89E`):
/// `0` Lan, `1` Mayl, `2` Dex, `3` Chaud, `4` Kai, `5` Mary, `6` Bass.
#[derive(Clone)]
pub struct OperatorCutIn {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl OperatorCutIn {
    pub fn read_all(rom: &[u8], region: Region) -> Option<[Self; 7]> {
        let base = match region {
            Region::Japan => 0x435c60,
            Region::Us => 0x4245e8,
        };
        const STRIDE: usize = 0x1834;
        let mut out = Vec::with_capacity(7);
        for idx in 0..7usize {
            let desc = base + idx * STRIDE;
            let t_rel = u32_le(rom, desc)? as usize;
            let t_len = u32_le(rom, desc + 4)? as usize;
            let copy = u32_le(rom, desc + 8)? as usize;
            let p_rel = u32_le(rom, desc + 12)? as usize;
            let p_len = u32_le(rom, desc + 16)? as usize;
            if copy != 0x0021_0200 || t_len != 0x1800 || p_len < 32 {
                return None;
            }
            let tiles = rom.get(desc.checked_add(t_rel)?..)?.get(..t_len)?;
            let pal = decode_palette(rom, desc.checked_add(12)?.checked_add(p_rel)?)?;
            let width = 64usize;
            let height = 160usize;
            let mut rgba = vec![0u8; width * height * 4];
            let mut blit_block =
                |src_col0: usize, src_row0: usize, tw: usize, th: usize, dst_y: usize| {
                    for ty in 0..th {
                        for tx in 0..tw {
                            let t_off = (src_row0 + ty) * 0x200 + (src_col0 + tx) * 32;
                            for y in 0..8 {
                                for x in 0..8 {
                                    let b = tiles[t_off + y * 4 + x / 2];
                                    let ci = usize::from((b >> (4 * (x % 2))) & 15);
                                    if ci == 0 {
                                        continue;
                                    }
                                    let di = ((dst_y + ty * 8 + y) * width + (tx * 8 + x)) * 4;
                                    rgba[di..di + 4].copy_from_slice(&pal[ci]);
                                }
                            }
                        }
                    }
                };
            // Authentic GBA 3-OAM packing: 64x64 top, 64x64 mid, 64x32 bottom.
            blit_block(0, 0, 8, 8, 0);
            blit_block(8, 0, 8, 8, 64);
            blit_block(0, 8, 8, 4, 128);
            out.push(Self {
                width,
                height,
                rgba,
            });
        }
        out.try_into().ok()
    }
}

/// One decoded 240x32 battle stage floor strip (fields `0..=6`).
#[derive(Clone)]
pub struct StageFloor {
    pub rgba: Vec<u8>,
}

impl StageFloor {
    pub fn read(rom: &[u8], region: Region, stage: u8) -> Option<Self> {
        if stage > 6 {
            return None;
        }
        let (desc_tbl, map_tbl) = match region {
            Region::Japan => (0x32bb80, 0x333b80),
            Region::Us => (0x329430, 0x32afdc),
        };
        let idx = usize::from(stage);
        let desc = desc_tbl + idx * 20;
        let t_off = u32_le(rom, desc)? as usize;
        let t_len = u32_le(rom, desc + 4)? as usize;
        let p_off = u32_le(rom, desc + 12)? as usize;
        let p_len = u32_le(rom, desc + 16)? as usize;
        if t_len == 0 || !t_len.is_multiple_of(32) || p_len < 32 {
            return None;
        }
        let tiles = rom.get(desc.checked_add(t_off)?..)?.get(..t_len)?;
        let pal = decode_palette(rom, desc.checked_add(12)?.checked_add(p_off)?)?;
        let map_base = rel_ptr(rom, map_tbl + idx * 4)?;
        let cols = usize::from(u16_le(rom, map_base + 4)?);
        let rows = usize::from(u16_le(rom, map_base + 6)?);
        if cols != 30 || rows != 4 {
            return None;
        }
        let entries = rom.get(map_base + 8..map_base + 8 + cols * rows * 2)?;
        let width = 240usize;
        let height = 32usize;
        let mut rgba = vec![0u8; width * height * 4];
        for (i, pair) in entries.as_chunks::<2>().0.iter().enumerate() {
            let entry = u16::from_le_bytes([pair[0], pair[1]]);
            let tile_idx = usize::from(entry & 0x3ff);
            let hflip = (entry & 0x400) != 0;
            let vflip = (entry & 0x800) != 0;
            let Some(tile) = tiles.get(tile_idx * 32..tile_idx * 32 + 32) else {
                continue;
            };
            let tx = (i % cols) * 8;
            let ty = (i / cols) * 8;
            for y in 0..8 {
                let sy = if vflip { 7 - y } else { y };
                for x in 0..8 {
                    let sx = if hflip { 7 - x } else { x };
                    let ci = usize::from((tile[sy * 4 + sx / 2] >> ((sx % 2) * 4)) & 15);
                    if ci == 0 {
                        continue;
                    }
                    let di = ((ty + y) * width + (tx + x)) * 4;
                    rgba[di..di + 4].copy_from_slice(&pal[ci]);
                }
            }
        }
        Some(Self { rgba })
    }
}

/// Decoded scrolling & animated ROM battle background (`BattleBgDescriptors` `0..57`).
#[derive(Clone)]
pub struct BattleBg {
    pub id: u8,
    pub width: usize,
    pub height: usize,
    pub frames: Vec<Vec<u8>>, // Each frame is width * height * 4 RGBA8
    pub delay: u16,
    /// Scroll step per frame in 1/16 pixel units (from ROM signed half-pixel velocity).
    pub scroll_x: i32,
    pub scroll_y: i32,
}

impl BattleBg {
    pub fn read(rom: &[u8], region: Region, id: u8) -> Option<Self> {
        if id >= 57 {
            return None;
        }
        let (descriptors, sequences, maps, graphics) = match region {
            Region::Japan => (0x1cc4dc, 0x1cc748, 0x7566ec, 0x75e318),
            Region::Us => (0x1731e0, 0x17344c, 0x741784, 0x7493b0),
        };
        let row = descriptors + usize::from(id) * 8;
        let index = usize::from(*rom.get(row)?) * 4;
        let seq_idx = usize::from(*rom.get(row + 1)?);
        let delay = 1 + u16::from(*rom.get(row + 2)?);
        let scroll_x = -8 * i32::from(*rom.get(row + 6)? as i8);
        let scroll_y = -8 * i32::from(*rom.get(row + 7)? as i8);
        let seq_off = sequences + seq_idx * 8;
        let order_off = rom_ptr(rom, seq_off)?;
        let len = u32_le(rom, seq_off + 4)? as usize;
        if !(1..=32).contains(&len) {
            return None;
        }
        let order = rom.get(order_off..order_off + len)?;
        let bank = rel_ptr(rom, graphics + index)?;
        let pal_off = rel_ptr(rom, bank + 12)?;
        let mut pal = decode_palette(rom, pal_off)?;
        // Background color 0 is opaque solid backdrop color on BG2!
        let c0 = u16_le(rom, pal_off)?;
        pal[0] = decode_rgb555(c0, true);

        let layout = rel_ptr(rom, maps + index)?;
        let map_w = usize::from(u16_le(rom, layout + 4)?);
        let map_h = usize::from(u16_le(rom, layout + 6)?);
        if !(1..=32).contains(&map_w) || !(1..=32).contains(&map_h) {
            return None;
        }
        let map_bytes = rom.get(layout + 8..layout + 8 + map_w * map_h * 2)?;
        let width = map_w * 8;
        let height = map_h * 8;

        let mut frames = Vec::with_capacity(len);
        for &frame_no in order {
            let f_off = bank + 20 * usize::from(frame_no);
            let tile_data = rel_ptr(rom, f_off)?;
            let tile_bytes = u32_le(rom, f_off + 4)? as usize;
            if !(32..=1024 * 32).contains(&tile_bytes) || !tile_bytes.is_multiple_of(32) {
                return None;
            }
            let tiles = rom.get(tile_data..tile_data + tile_bytes)?;
            let mut rgba = vec![0u8; width * height * 4];
            for (i, pair) in map_bytes.as_chunks::<2>().0.iter().enumerate() {
                let entry = u16::from_le_bytes(*pair);
                let tile_idx = usize::from(entry & 0x3ff);
                let hflip = (entry & 0x400) != 0;
                let vflip = (entry & 0x800) != 0;
                let tile = tiles.get(tile_idx * 32..tile_idx * 32 + 32)?;
                let tx = (i % map_w) * 8;
                let ty = (i / map_w) * 8;
                for y in 0..8 {
                    let sy = if vflip { 7 - y } else { y };
                    for x in 0..8 {
                        let sx = if hflip { 7 - x } else { x };
                        let ci = usize::from((tile[sy * 4 + sx / 2] >> ((sx % 2) * 4)) & 15);
                        let di = ((ty + y) * width + (tx + x)) * 4;
                        rgba[di..di + 4].copy_from_slice(&pal[ci]);
                    }
                }
            }
            frames.push(rgba);
        }
        Some(Self {
            id,
            width,
            height,
            frames,
            delay,
            scroll_x,
            scroll_y,
        })
    }
}

/// Unclipped OBJ pose image with origin offset relative to the Navi anchor `(60, 80)` / `(180, 80)`.
#[derive(Clone)]
pub struct NaviPose {
    /// Leftmost X relative to Navi anchor (in unmirrored Left-side space).
    pub origin_x: i32,
    /// Topmost Y relative to Navi anchor.
    pub origin_y: i32,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Complete unclipped OBJ sprite set for any of the 40 Navi sprite slots (`200..=248`).
#[derive(Clone)]
pub struct NaviSprite {
    pub poses: Vec<NaviPose>,
    pub scripts: Vec<Vec<u8>>,
    /// Whether each of the 23 ROM scripts loops (`0xFE` terminator) rather than holding its final frame (`0xFF`).
    pub script_loops: Vec<bool>,
}

impl NaviSprite {
    /// Sample this Navi's authentic ROM `script 0` idle pose token at `tick`:
    /// - Animated Navis (`0xFE` loop, e.g. FlameMan, Roll, Bass, HeatMan, NumberMan) cycle continuously.
    /// - Static/hold Navis (`0xFF`, e.g. MegaMan, SharkMan `tok 2`, Style-Change Navis `235..=238` `tok 1`) hold their final `script 0` token.
    pub fn idle_token(&self, tick: u64) -> u8 {
        let Some(frames) = self.scripts.first() else {
            return 0;
        };
        if frames.is_empty() {
            return 0;
        }
        if self.script_loops.first().copied().unwrap_or(false) {
            frames[(tick as usize) % frames.len()]
        } else {
            *frames.last().unwrap_or(&0)
        }
    }
    pub fn sprite_slot(id: u8) -> Option<usize> {
        (200..=248).contains(&id).then(|| usize::from(id - 200).min(39))
    }

    pub fn read(rom: &[u8], region: Region, id: u8) -> Option<Self> {
        const SIZES: [[(usize, usize); 4]; 3] = [
            [(8, 8), (16, 16), (32, 32), (64, 64)],
            [(16, 8), (32, 8), (32, 16), (64, 32)],
            [(8, 16), (8, 32), (16, 32), (32, 64)],
        ];
        let slot = Self::sprite_slot(id)?;
        let (scripts_tbl, tokens_tbl, records_tbl) = match region {
            Region::Japan => (0x440644, 0x443644, 0x457644),
            Region::Us => (0x42efcc, 0x431bfc, 0x444b70),
        };
        let scripts_base = rom_ptr(rom, scripts_tbl + slot * 4)?;
        let tokens_base = rom_ptr(rom, tokens_tbl + slot * 4)?;
        let records_base = rel_ptr(rom, records_tbl + slot * 4)?;
        let first_parts = rom_ptr(rom, tokens_base)?;
        let diff = first_parts.checked_sub(tokens_base)?;
        if diff == 0 || !diff.is_multiple_of(8) {
            return None;
        }
        let token_count = diff / 8;
        if !(1..=64).contains(&token_count) {
            return None;
        }
        let mut poses = Vec::with_capacity(token_count);
        for t in 0..token_count {
            let entry = tokens_base + t * 8;
            let parts_off = rom_ptr(rom, entry)?;
            let count = usize::from(*rom.get(entry + 4)?);
            let rec_idx = usize::from(*rom.get(entry + 5)?);
            if !(1..=32).contains(&count) {
                return None;
            }
            let rec_off = records_base + rec_idx * 20;
            let t_off = u32_le(rom, rec_off)? as usize;
            let t_len = u32_le(rom, rec_off + 4)? as usize;
            let copy = u32_le(rom, rec_off + 8)? as usize;
            let chunk = copy & 0xffff;
            if copy >> 16 != 0x21
                || !(32..=1024).contains(&chunk)
                || !chunk.is_multiple_of(32)
                || !(32..=0x4000).contains(&t_len)
                || !t_len.is_multiple_of(chunk)
            {
                return None;
            }
            let tiles = rom.get(rec_off.checked_add(t_off)?..)?.get(..t_len)?;
            let pal_off = rel_ptr(rom, rec_off + 12)?;
            let pal = decode_palette(rom, pal_off)?;
            let parts_raw = rom.get(parts_off..parts_off + count * 12)?;

            // Compute exact unclipped bounding box relative to Navi anchor (0, 0).
            let mut min_x = i32::MAX;
            let mut min_y = i32::MAX;
            let mut max_x = i32::MIN;
            let mut max_y = i32::MIN;
            let mut decoded_parts = Vec::with_capacity(count);
            for p in parts_raw.as_chunks::<12>().0 {
                let dx = (i16::from_le_bytes([p[0], p[1]]) >> 8) as i32;
                let dy = (i16::from_le_bytes([p[2], p[3]]) >> 8) as i32;
                let shape = p[4] as usize;
                let size = p[5] as usize;
                let &(pw, ph) = SIZES.get(shape)?.get(size)?;
                let tile = u16::from_le_bytes([p[6], p[7]]) as usize;
                let part_hflip = p[8] != 0;
                let part_vflip = p[9] != 0;
                min_x = min_x.min(dx);
                min_y = min_y.min(dy);
                max_x = max_x.max(dx + pw as i32);
                max_y = max_y.max(dy + ph as i32);
                decoded_parts.push((dx, dy, pw, ph, tile, part_hflip, part_vflip));
            }
            let width = (max_x - min_x).max(1) as usize;
            let height = (max_y - min_y).max(1) as usize;
            let mut rgba = vec![0u8; width * height * 4];
            // Lower OAM indices win on overlap -> paint in reverse order.
            for &(dx, dy, pw, ph, base_tile, part_hflip, part_vflip) in decoded_parts.iter().rev() {
                for y in 0..ph {
                    let sy = if part_vflip { ph - 1 - y } else { y };
                    for x in 0..pw {
                        let sx = if part_hflip { pw - 1 - x } else { x };
                        let tile = base_tile + (sy / 8) * 32 + (sx / 8);
                        let col = (tile % 32) * 32;
                        if col >= chunk {
                            continue;
                        }
                        let off = (tile / 32) * chunk + col + (sy % 8) * 4 + (sx % 8) / 2;
                        let Some(&pair) = tiles.get(off) else {
                            continue;
                        };
                        let ci = usize::from((pair >> (4 * (sx % 2))) & 15);
                        if ci == 0 {
                            continue;
                        }
                        let u = (dx - min_x) as usize + x;
                        let v = (dy - min_y) as usize + y;
                        let di = (v * width + u) * 4;
                        rgba[di..di + 4].copy_from_slice(&pal[ci]);
                    }
                }
            }
            poses.push(NaviPose {
                origin_x: min_x,
                origin_y: min_y,
                width,
                height,
                rgba,
            });
        }

        let mut scripts = Vec::with_capacity(23);
        let mut script_loops = Vec::with_capacity(23);
        for i in 0..23 {
            let sc_off = rom_ptr(rom, scripts_base + i * 4)?;
            let mut frames = Vec::new();
            let mut loops = false;
            for pair in rom.get(sc_off..)?.as_chunks::<2>().0.iter().take(256) {
                let (tok, cnt) = (pair[0], pair[1]);
                if cnt == 0xfe {
                    loops = true;
                    break;
                }
                if (tok, cnt) == (0, 0xff) || cnt == 0xff {
                    break;
                }
                if usize::from(tok) >= token_count || cnt == 0 || frames.len() + usize::from(cnt) > 1024 {
                    frames.clear();
                    break;
                }
                frames.extend(std::iter::repeat_n(tok, usize::from(cnt)));
            }
            if frames.is_empty() {
                frames.push(0);
                loops = false;
            }
            scripts.push(frames);
            script_loops.push(loops);
        }
        Some(Self {
            poses,
            scripts,
            script_loops,
        })
    }
}

/// 64x56 RGB chip/Navi artwork decoded directly from ROM.
#[derive(Clone)]
pub struct CardArt {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl CardArt {
    pub fn read(rom: &[u8], region: Region, id: u8) -> Option<Self> {
        let artwork_ptr = match region {
            Region::Japan => 0x2321c,
            Region::Us => 0x7c88,
        };
        let stats = rom.get(region.chip_data_offset() + usize::from(id) * 16..)?;
        let art_idx = usize::from(*stats.get(14)?);
        let variant = usize::from(*stats.get(15)?) * 32;
        let table_base = rom_ptr(rom, artwork_ptr)?;
        let rec = table_base + art_idx * 20;
        if u32_le(rom, rec + 4)? != 56 * 32 || (u32_le(rom, rec + 16)? as usize) < variant + 32 {
            return None;
        }
        let tiles_off = rec.checked_add(u32_le(rom, rec)? as usize)?;
        let tiles = rom.get(tiles_off..tiles_off + 1792)?;
        let pal_base = rel_ptr(rom, rec + 12)?;
        let pal_raw = rom.get(pal_base + variant..pal_base + variant + 32)?;
        let mut pal = [[0u8; 4]; 16];
        for (i, slot) in pal.iter_mut().enumerate() {
            let v = u16::from_le_bytes([pal_raw[i * 2], pal_raw[i * 2 + 1]]);
            *slot = decode_rgb555(v, true);
        }
        let width = 64;
        let height = 56;
        let mut rgba = vec![0u8; width * height * 4];
        for y in 0..height {
            for x in 0..width {
                let tile = (y / 8) * 8 + x / 8;
                let pair = tiles[tile * 32 + (y % 8) * 4 + (x % 8) / 2];
                let ci = usize::from((pair >> ((x % 2) * 4)) & 15);
                let di = (y * width + x) * 4;
                rgba[di..di + 4].copy_from_slice(&pal[ci]);
            }
        }
        Some(Self {
            width,
            height,
            rgba,
        })
    }
}

/// 16x16 chip/Navi icon decoded directly from ROM (used inside the `GUARD` badge).
#[derive(Clone)]
pub struct ChipIcon {
    pub rgba: Vec<u8>,
}

impl ChipIcon {
    pub fn read(rom: &[u8], region: Region, id: u8) -> Option<Self> {
        let (map_ptr, sheet_ptr) = match region {
            Region::Japan => (0x1ca764, 0x1cb3b8),
            Region::Us => (0x170edc, 0x1720bc),
        };
        let map_base = rom_ptr(rom, map_ptr)?;
        let map = rom.get(map_base + usize::from(id) * 8..map_base + usize::from(id) * 8 + 8)?;
        let start = rom_ptr(rom, sheet_ptr)?;
        let pal_off = start.checked_sub(160)?;
        let pal_raw = rom.get(pal_off..pal_off + 32)?;
        let mut pal = [[0u8; 4]; 16];
        for (i, slot) in pal.iter_mut().enumerate() {
            let v = u16::from_le_bytes([pal_raw[i * 2], pal_raw[i * 2 + 1]]);
            *slot = decode_rgb555(v, true);
        }
        let sheet = rom.get(start..)?;
        let mut rgba = vec![0u8; 16 * 16 * 4];
        for (idx, pair) in map.as_chunks::<2>().0.iter().enumerate() {
            let tile_idx = usize::from(u16::from_le_bytes(*pair));
            if tile_idx > 1023 {
                return None;
            }
            let tile = sheet.get(tile_idx * 32..tile_idx * 32 + 32)?;
            let tx = (idx % 2) * 8;
            let ty = (idx / 2) * 8;
            for y in 0..8 {
                for x in 0..8 {
                    let ci = usize::from((tile[y * 4 + x / 2] >> ((x % 2) * 4)) & 15);
                    let di = ((ty + y) * 16 + (tx + x)) * 4;
                    rgba[di..di + 4].copy_from_slice(&pal[ci]);
                }
            }
        }
        Some(Self { rgba })
    }
}

/// All 11 official GBA battle ribbon banners decoded from the ROM banner bank
/// (`0x431548` in `A89J`, `0x41FED0` in `A89E`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(usize)]
pub enum BannerKind {
    BattleStart = 0,
    NetNaviChange = 1,
    NetNaviLogout = 2,
    TurnStart = 3,
    HitDamageJudge = 4,
    FinalTurn = 5,
    TimeUp = 6,
    Win = 7,
    Lose = 8,
    Draw = 9,
    SlotIn = 10,
}

/// Decoded RGBA8 bitmap for one battle ribbon banner (`width x 16`).
#[derive(Clone)]
pub struct BannerArt {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl BannerArt {
    pub fn read_all(rom: &[u8], region: Region) -> Option<[Self; 11]> {
        let base = match region {
            Region::Japan => 0x431548,
            Region::Us => 0x41fed0,
        };
        let mut out = Vec::with_capacity(11);
        for idx in 0..11usize {
            let desc = base + idx * 20;
            let t_rel = u32_le(rom, desc)? as usize;
            let t_len = u32_le(rom, desc + 4)? as usize;
            let copy = u32_le(rom, desc + 8)? as usize;
            let p_rel = u32_le(rom, desc + 12)? as usize;
            let p_len = u32_le(rom, desc + 16)? as usize;
            let chunk = copy & 0xffff;
            if (copy >> 16) != 0x21
                || chunk < 32
                || !chunk.is_multiple_of(32)
                || t_len == 0
                || !t_len.is_multiple_of(chunk)
                || p_len < 32
            {
                return None;
            }
            let tiles = rom.get(desc.checked_add(t_rel)?..)?.get(..t_len)?;
            let pal = decode_palette(rom, desc.checked_add(12)?.checked_add(p_rel)?)?;
            let tile_cols = chunk / 32;
            let tile_rows = t_len / chunk;
            let width = tile_cols * 8;
            let height = tile_rows * 8;
            let mut rgba = vec![0u8; width * height * 4];
            for ty in 0..tile_rows {
                for tx in 0..tile_cols {
                    let t_off = ty * chunk + tx * 32;
                    for y in 0..8 {
                        for x in 0..8 {
                            let b = tiles[t_off + y * 4 + x / 2];
                            let ci = usize::from((b >> (4 * (x % 2))) & 15);
                            if ci == 0 {
                                continue;
                            }
                            let di = ((ty * 8 + y) * width + (tx * 8 + x)) * 4;
                            rgba[di..di + 4].copy_from_slice(&pal[ci]);
                        }
                    }
                }
            }
            out.push(Self {
                width,
                height,
                rgba,
            });
        }
        out.try_into().ok()
    }
}

/// Official ROM CRT TV static noise tiles & 5-shade grayscale palette used on
/// deleted chips and logged-out Navis (`0x373CF8` in `A89J`, `0x36B038` in `A89E`).
#[derive(Clone)]
pub struct CardStatic {
    pub tiles: Vec<Tile4>,
    pub palette: Palette16,
}

impl CardStatic {
    pub fn read(rom: &[u8], region: Region) -> Option<Self> {
        let (tiles_off, pal_off) = match region {
            Region::Japan => (0x373cf8, 0x373ef8),
            Region::Us => (0x36b038, 0x36b238),
        };
        let mut palette = decode_palette(rom, pal_off)?;
        // Color 0 is opaque black inside the 64x56 CRT static card window.
        palette[0] = [0, 0, 0, 255];
        Some(Self {
            tiles: read_tiles(rom, tiles_off, 16)?,
            palette,
        })
    }
}

/// Official ROM `8x8` battle floating damage digits `0..=9` (`0x434A40` in `A89J`,
/// `0x4233C8` in `A89E`, 20-byte `0x21` descriptor: 5x2 tiles + 16-color palette).
#[derive(Clone)]
pub struct DamageDigitsAssets {
    pub digits: [Tile4; 10],
    /// Authentic white-outlined ROM damage digit palette.
    pub pal_damage: Palette16,
    /// Bright green-tinted palette variant for HP recovery numbers.
    pub pal_heal: Palette16,
}

impl DamageDigitsAssets {
    pub fn read(rom: &[u8], region: Region) -> Option<Self> {
        let desc = match region {
            Region::Japan => 0x434a40,
            Region::Us => 0x4233c8,
        };
        let t_rel = u32_le(rom, desc)? as usize;
        let t_len = u32_le(rom, desc + 4)? as usize;
        let copy = u32_le(rom, desc + 8)? as usize;
        let p_rel = u32_le(rom, desc + 12)? as usize;
        let p_len = u32_le(rom, desc + 16)? as usize;
        if copy != 0x0021_00a0 || t_len != 0x140 || p_len < 32 {
            return None;
        }
        let tiles_off = desc.checked_add(t_rel)?;
        let tiles_vec = read_tiles(rom, tiles_off, 10)?;
        let digits: [Tile4; 10] = tiles_vec.try_into().ok()?;
        let pal_damage = decode_palette(rom, desc.checked_add(12)?.checked_add(p_rel)?)?;
        let mut pal_heal = pal_damage;
        for c in pal_heal.iter_mut().skip(1) {
            // Preserve dark outline pixels; tint bright white/gray glyph body vibrant green.
            let lum = (u16::from(c[0]) + u16::from(c[1]) + u16::from(c[2])) / 3;
            if lum >= 160 {
                *c = [96, 248, 136, c[3]];
            } else if lum >= 90 {
                *c = [40, 184, 80, c[3]];
            }
        }
        Some(Self {
            digits,
            pal_damage,
            pal_heal,
        })
    }
}

/// One decoded ROM `0x21` 4bpp OBJ sprite sheet with 1 or more 16-color palettes.
#[derive(Clone)]
pub struct VfxSheet {
    pub width: usize,
    pub height: usize,
    /// Decoded RGBA8 frames, one per palette variant in the descriptor (`p_len / 32`).
    pub variants: Vec<Vec<u8>>,
}

impl VfxSheet {
    pub fn read(rom: &[u8], desc: usize) -> Option<Self> {
        let t_rel = u32_le(rom, desc)? as usize;
        let t_len = u32_le(rom, desc + 4)? as usize;
        let copy = u32_le(rom, desc + 8)? as usize;
        let p_rel = u32_le(rom, desc + 12)? as usize;
        let p_len = u32_le(rom, desc + 16)? as usize;
        let chunk = copy & 0xffff;
        if (copy >> 16) != 0x21
            || chunk < 32
            || !chunk.is_multiple_of(32)
            || t_len == 0
            || !t_len.is_multiple_of(chunk)
            || p_len < 32
            || !p_len.is_multiple_of(32)
        {
            return None;
        }
        let tiles = rom.get(desc.checked_add(t_rel)?..)?.get(..t_len)?;
        let pal_base = desc.checked_add(12)?.checked_add(p_rel)?;
        let npals = p_len / 32;
        let tile_cols = chunk / 32;
        let tile_rows = t_len / chunk;
        let width = tile_cols * 8;
        let height = tile_rows * 8;
        let mut variants = Vec::with_capacity(npals);
        for p_idx in 0..npals {
            let pal = decode_palette(rom, pal_base + p_idx * 32)?;
            let mut rgba = vec![0u8; width * height * 4];
            for ty in 0..tile_rows {
                for tx in 0..tile_cols {
                    let t_off = ty * chunk + tx * 32;
                    for y in 0..8 {
                        for x in 0..8 {
                            let b = tiles[t_off + y * 4 + x / 2];
                            let ci = usize::from((b >> (4 * (x % 2))) & 15);
                            if ci == 0 {
                                continue;
                            }
                            let di = ((ty * 8 + y) * width + (tx * 8 + x)) * 4;
                            rgba[di..di + 4].copy_from_slice(&pal[ci]);
                        }
                    }
                }
            }
            variants.push(rgba);
        }
        Some(Self {
            width,
            height,
            variants,
        })
    }

    pub fn variant(&self, pal_idx: usize) -> &[u8] {
        &self.variants[pal_idx.min(self.variants.len() - 1)]
    }
}

/// Decoded `256x8` seamless horizontal speedline BG strip (`0x322B94` blue, `0x322BA8` orange).
/// Identical ROM offsets in both `A89J` and `A89E`.
#[derive(Clone)]
pub struct SpeedlineStrip {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl SpeedlineStrip {
    pub fn read(rom: &[u8], desc: usize) -> Option<Self> {
        let t_rel = u32_le(rom, desc)? as usize;
        let t_len = u32_le(rom, desc + 4)? as usize;
        let copy = u32_le(rom, desc + 8)? as usize;
        let p_rel = u32_le(rom, desc + 12)? as usize;
        let p_len = u32_le(rom, desc + 16)? as usize;
        if copy != 0x0020_0100 || t_len != 0x400 || p_len < 32 {
            return None;
        }
        let tiles = rom.get(desc.checked_add(t_rel)?..)?.get(..t_len)?;
        let pal_off = desc.checked_add(12)?.checked_add(p_rel)?;
        let mut pal = decode_palette(rom, pal_off)?;
        // BG2 backdrop color 0 is opaque.
        pal[0] = decode_rgb555(u16_le(rom, pal_off)?, true);
        let width = 256usize;
        let height = 8usize;
        let mut rgba = vec![0u8; width * height * 4];
        for tile_idx in 0..32usize {
            let t_off = tile_idx * 32;
            for y in 0..8 {
                for x in 0..8 {
                    let b = tiles[t_off + y * 4 + x / 2];
                    let ci = usize::from((b >> (4 * (x % 2))) & 15);
                    let di = (y * width + tile_idx * 8 + x) * 4;
                    rgba[di..di + 4].copy_from_slice(&pal[ci]);
                }
            }
        }
        Some(Self {
            width,
            height,
            rgba,
        })
    }
}

/// Complete verified ROM Phase 4 combat VFX & speedline bundle (byte-identical across `A89J` & `A89E`).
#[derive(Clone)]
pub struct BattleVfxAssets {
    /// Blue horizontal speedlines BG strip (`0x322B94`, `256x8`).
    pub speed_blue: SpeedlineStrip,
    /// Orange horizontal speedlines BG strip (`0x322BA8`, `256x8`).
    pub speed_orange: SpeedlineStrip,
    /// Target lock-on reticle corner, 4+4 colored orbs, and 4 quarter-circle rings (`64x32`).
    pub reticle_ui: VfxSheet,
    /// Translucent patterned Barrier/Aura sphere & rings (`80x112`).
    pub barrier_ring: VfxSheet,
    /// Expanding smoke/explosion cloud rings in 4 palettes: Gray, Purple, Cyan, Pink (`64x120`).
    pub smoke_ring: VfxSheet,
    /// Full-height jagged yellow lightning bolts (`40x64`).
    pub lightning: VfxSheet,
    /// Magenta shockwave rings & plasma orb (`96x112`).
    pub shockwave: VfxSheet,
    /// Elemental hit-splash & recovery bursts in 4 palettes: Green, Yellow, Blue, Red (`64x128`).
    pub hit_splash: VfxSheet,
    /// Crisp 3-frame razor-sharp anime sword slash waves (`112x64`, `0x3C6E70` JP / `0x3B64B8` US).
    pub sword_slash: VfxSheet,
    /// Flaming diagonal falling meteors, 4 `32x32` frames (`64x64`).
    pub meteors: VfxSheet,
    /// Spinning Yo-Yo sawblades in 3 palettes: Red, Green, Blue (`72x64`).
    pub yoyo: VfxSheet,
    /// Animated FireBreath / flame bursts, 4 `32x32` frames (`64x64`).
    pub fire_burst: VfxSheet,
    /// Crackling yellow ChargeSpark electric rings (`128x64`).
    pub chargespark: VfxSheet,
    /// RockCube (`0..32, 0..32`) and calm stone Guardian statue (`32..56, 0..32`) (`56x56`).
    pub rockcube_guardian: VfxSheet,
    /// Shimmering Prism crystal, 4 `32x32` frames (`104x64`).
    pub prism: VfxSheet,
    /// Electrified angry counter Guardian, 2 `32x32` frames (`88x64`).
    pub guardian_angry: VfxSheet,
    /// Aqua wave & glossy water droplets in 3 palettes (`80x56`).
    pub aqua_wave: VfxSheet,
    /// Shot / Buster muzzle blast (`32x16`).
    pub shot_beam: VfxSheet,
}

impl BattleVfxAssets {
    pub fn read(rom: &[u8], region: Region) -> Option<Self> {
        let d_lo = match region {
            Region::Japan => 0usize,
            Region::Us => 0x109b8,
        };
        let d_hi = match region {
            Region::Japan => 0usize,
            Region::Us => 0x11678,
        };
        Some(Self {
            speed_blue: SpeedlineStrip::read(rom, 0x322b94)?,
            speed_orange: SpeedlineStrip::read(rom, 0x322ba8)?,
            reticle_ui: VfxSheet::read(rom, 0x43460c - d_hi)?,
            barrier_ring: VfxSheet::read(rom, 0x42b6b8 - d_hi)?,
            smoke_ring: VfxSheet::read(rom, 0x42d7b4 - d_hi)?,
            lightning: VfxSheet::read(rom, 0x42e748 - d_hi)?,
            shockwave: VfxSheet::read(rom, 0x42ec7c - d_hi)?,
            hit_splash: VfxSheet::read(rom, 0x4301b0 - d_hi)?,
            sword_slash: VfxSheet::read(rom, 0x3c6e70 - d_lo)?,
            meteors: VfxSheet::read(rom, 0x3d6844 - d_lo)?,
            yoyo: VfxSheet::read(rom, 0x3d78ac - d_lo)?,
            fire_burst: VfxSheet::read(rom, 0x3ef550 - d_lo)?,
            chargespark: VfxSheet::read(rom, 0x3f166c - d_lo)?,
            rockcube_guardian: VfxSheet::read(rom, 0x3f2854 - d_lo)?,
            prism: VfxSheet::read(rom, 0x3f3de4 - d_lo)?,
            guardian_angry: VfxSheet::read(rom, 0x3f4b18 - d_lo)?,
            aqua_wave: VfxSheet::read(rom, 0x3e1924 - d_lo)?,
            shot_beam: VfxSheet::read(rom, 0x3c7ccc - d_lo)?,
        })
    }
}

/// One unclipped decoded ROM OAM meta-sprite pose (`cat 2..=5`) with multi-palette support.
#[derive(Clone)]
pub struct RomPose {
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: usize,
    pub height: usize,
    /// 4bpp color index per pixel (`0` = transparent, `1..=15` = palette index).
    pub pixels: Vec<u8>,
    /// All 16-color palettes stored in this token's `0x21` record (`1..=9` variants).
    pub palettes: Vec<Palette16>,
}

/// Unified ROM OBJ meta-sprite bank entry (`cat 2`: 92 attack VFX, `cat 3`: 20 defense/barrier VFX,
/// `cat 4`: 19 impact/explosion VFX, `cat 5`: 5 battle UI VFX).
#[derive(Clone)]
pub struct RomSprite {
    pub poses: Vec<RomPose>,
    /// Per-script expanded 60Hz frame token sequences.
    pub scripts: Vec<Vec<u8>>,
    /// True when the ROM script ends with `0xFE` (continuous loop) rather than `0xFF` (one-shot).
    pub script_loops: Vec<bool>,
}

impl RomSprite {
    pub fn category_count(cat: u8) -> usize {
        match cat {
            2 => 92,
            3 => 20,
            4 => 19,
            5 => 5,
            _ => 0,
        }
    }

    /// Sample token at `tick` frames into `script_id`.
    /// Returns `None` once a non-looping (`0xFF`) script has finished.
    pub fn sample_script(&self, script_id: u8, tick: u32) -> Option<u8> {
        let s = usize::from(script_id);
        let frames = self.scripts.get(s)?;
        if frames.is_empty() {
            return None;
        }
        let loops = self.script_loops.get(s).copied().unwrap_or(false);
        let t = tick as usize;
        if loops {
            Some(frames[t % frames.len()])
        } else if t < frames.len() {
            Some(frames[t])
        } else {
            None
        }
    }

    /// Sample token at `tick`, clamping to the final frame if a non-looping script completes.
    pub fn sample_script_hold(&self, script_id: u8, tick: u32) -> Option<u8> {
        let s = usize::from(script_id);
        let frames = self.scripts.get(s)?;
        if frames.is_empty() {
            return None;
        }
        let loops = self.script_loops.get(s).copied().unwrap_or(false);
        let t = tick as usize;
        if loops {
            Some(frames[t % frames.len()])
        } else {
            Some(frames[t.min(frames.len() - 1)])
        }
    }

    pub fn script_duration(&self, script_id: u8) -> u32 {
        self.scripts
            .get(usize::from(script_id))
            .map(|f| f.len() as u32)
            .unwrap_or(0)
    }

    pub fn read(rom: &[u8], region: Region, cat: u8, sub: u8) -> Option<Self> {
        const SIZES: [[(usize, usize); 4]; 3] = [
            [(8, 8), (16, 16), (32, 32), (64, 64)],
            [(16, 8), (32, 8), (32, 16), (64, 32)],
            [(8, 16), (8, 32), (16, 32), (32, 64)],
        ];
        let count = Self::category_count(cat);
        let slot = usize::from(sub);
        if slot >= count {
            return None;
        }
        let (scripts_cats, tokens_cats, records_cats) = match region {
            Region::Japan => (0x1cc844usize, 0x1cc950usize, 0x1cca5cusize),
            Region::Us => (0x173548usize, 0x173654usize, 0x173760usize),
        };
        let scripts_tbl = rom_ptr(rom, scripts_cats + usize::from(cat) * 4)?;
        let tokens_tbl = rom_ptr(rom, tokens_cats + usize::from(cat) * 4)?;
        let records_tbl = rom_ptr(rom, records_cats + usize::from(cat) * 4)?;

        let scripts_base = rom_ptr(rom, scripts_tbl + slot * 4)?;
        let tokens_base = rom_ptr(rom, tokens_tbl + slot * 4)?;
        let records_base = rel_ptr(rom, records_tbl + slot * 4)?;

        let first_parts = rom_ptr(rom, tokens_base)?;
        let diff = first_parts.checked_sub(tokens_base)?;
        if diff == 0 || !diff.is_multiple_of(8) {
            return None;
        }
        let token_count = diff / 8;
        if !(1..=128).contains(&token_count) {
            return None;
        }

        let first_script = rom_ptr(rom, scripts_base)?;
        let sdiff = first_script.checked_sub(scripts_base)?;
        if sdiff == 0 || !sdiff.is_multiple_of(4) {
            return None;
        }
        let script_count = (sdiff / 4).min(64);

        let mut poses = Vec::with_capacity(token_count);
        for t in 0..token_count {
            let entry = tokens_base + t * 8;
            let parts_off = rom_ptr(rom, entry)?;
            let part_count = usize::from(*rom.get(entry + 4)?);
            let rec_idx = usize::from(*rom.get(entry + 5)?);
            if !(1..=32).contains(&part_count) {
                return None;
            }
            let rec_off = records_base + rec_idx * 20;
            let t_off = u32_le(rom, rec_off)? as usize;
            let t_len = u32_le(rom, rec_off + 4)? as usize;
            let copy = u32_le(rom, rec_off + 8)? as usize;
            let chunk = copy & 0xffff;
            let p_len = u32_le(rom, rec_off + 16)? as usize;
            if copy >> 16 != 0x21 {
                return None;
            }
            // Some VFX animations encode blank/blink frames with `t_len == 0, chunk == 0`.
            if t_len == 0 && chunk == 0 {
                poses.push(RomPose {
                    origin_x: 0,
                    origin_y: 0,
                    width: 1,
                    height: 1,
                    pixels: vec![0],
                    palettes: Vec::new(),
                });
                continue;
            }
            if !(32..=1024).contains(&chunk)
                || !chunk.is_multiple_of(32)
                || !(32..=0x4000).contains(&t_len)
                || !t_len.is_multiple_of(chunk)
                || p_len < 32
                || !p_len.is_multiple_of(32)
            {
                return None;
            }
            let tiles = rom.get(rec_off.checked_add(t_off)?..)?.get(..t_len)?;
            let pal_base = rel_ptr(rom, rec_off + 12)?;
            let npals = (p_len / 32).min(16);
            let mut palettes = Vec::with_capacity(npals);
            for pi in 0..npals {
                palettes.push(decode_palette(rom, pal_base + pi * 32)?);
            }
            let parts_raw = rom.get(parts_off..parts_off + part_count * 12)?;

            let mut min_x = i32::MAX;
            let mut min_y = i32::MAX;
            let mut max_x = i32::MIN;
            let mut max_y = i32::MIN;
            let mut decoded_parts = Vec::with_capacity(part_count);
            for p in parts_raw.as_chunks::<12>().0 {
                let dx = (i16::from_le_bytes([p[0], p[1]]) >> 8) as i32;
                let dy = (i16::from_le_bytes([p[2], p[3]]) >> 8) as i32;
                let shape = p[4] as usize;
                let size = p[5] as usize;
                let &(pw, ph) = SIZES.get(shape)?.get(size)?;
                let tile = u16::from_le_bytes([p[6], p[7]]) as usize;
                let part_hflip = p[8] != 0;
                let part_vflip = p[9] != 0;
                min_x = min_x.min(dx);
                min_y = min_y.min(dy);
                max_x = max_x.max(dx + pw as i32);
                max_y = max_y.max(dy + ph as i32);
                decoded_parts.push((dx, dy, pw, ph, tile, part_hflip, part_vflip));
            }
            let width = (max_x - min_x).max(1) as usize;
            let height = (max_y - min_y).max(1) as usize;
            let mut pixels = vec![0u8; width * height];
            for &(dx, dy, pw, ph, base_tile, part_hflip, part_vflip) in decoded_parts.iter().rev() {
                for y in 0..ph {
                    let sy = if part_vflip { ph - 1 - y } else { y };
                    for x in 0..pw {
                        let sx = if part_hflip { pw - 1 - x } else { x };
                        let tile = base_tile + (sy / 8) * 32 + (sx / 8);
                        let col = (tile % 32) * 32;
                        if col >= chunk {
                            continue;
                        }
                        let off = (tile / 32) * chunk + col + (sy % 8) * 4 + (sx % 8) / 2;
                        let Some(&pair) = tiles.get(off) else {
                            continue;
                        };
                        let ci = (pair >> (4 * (sx % 2))) & 15;
                        if ci == 0 {
                            continue;
                        }
                        let u = (dx - min_x) as usize + x;
                        let v = (dy - min_y) as usize + y;
                        pixels[v * width + u] = ci;
                    }
                }
            }
            poses.push(RomPose {
                origin_x: min_x,
                origin_y: min_y,
                width,
                height,
                pixels,
                palettes,
            });
        }

        let mut scripts = Vec::with_capacity(script_count);
        let mut script_loops = Vec::with_capacity(script_count);
        for i in 0..script_count {
            let sc_off = rom_ptr(rom, scripts_base + i * 4)?;
            let mut frames = Vec::new();
            let mut loops = false;
            for pair in rom.get(sc_off..)?.as_chunks::<2>().0.iter().take(256) {
                let (tok, cnt) = (pair[0], pair[1]);
                if cnt == 0xfe {
                    loops = true;
                    break;
                }
                if (tok, cnt) == (0, 0xff) || cnt == 0xff {
                    break;
                }
                if usize::from(tok) >= token_count || cnt == 0 || frames.len() + usize::from(cnt) > 1024 {
                    frames.clear();
                    break;
                }
                frames.extend(std::iter::repeat_n(tok, usize::from(cnt)));
            }
            if frames.is_empty() {
                frames.push(0);
                loops = false;
            }
            scripts.push(frames);
            script_loops.push(loops);
        }

        Some(Self {
            poses,
            scripts,
            script_loops,
        })
    }
}

/// One 12-byte step inside `gBattleImpactScripts` (`A89J 0x082A0808` / `A89E 0x08226148`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RomImpactStep {
    pub flags: u8,
    pub signal: u8,
    /// `0` = `obj[14]` (`cat 4` one-shot), `1` = `obj[15]` (`cat 2` multi-step).
    pub kind: u8,
    pub effect_id: u8,
    /// Negative renders in front of Navis; positive renders behind Navis.
    pub z_prio: i8,
    /// Delay in 60Hz frames before advancing to the next step.
    pub delay: u8,
    /// Signed 8.8 pixels.
    pub x_fp: i16,
    /// Signed 8.8 pixels.
    pub y_fp: i16,
    /// M4A SFX ID (`0` = none).
    pub sfx: u16,
}

/// One 4-byte step inside an `obj[15]` (`cat 2`) VFX sequence (`A89J 0x082A1344` / `A89E 0x08226C84`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RomObj15Step {
    /// Bits `4..=7`: palette index; bit 2: flip-invert on right side; bit 1: wait script end; bit 0: terminal step.
    pub flags: u8,
    pub cat2_sub: u8,
    pub script_id: u8,
    pub hold_frames: u8,
}

/// One 16-byte active defense visual record (`obj[5]` at `A89J 0x082A0A68` / `A89E 0x082263A8`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RomDefenseVisual {
    pub pal_idle: u8,
    pub cat3_sub: u8,
    pub script_idle: u8,
    pub script_hit: u8,
    pub script_break: u8,
    pub sfx_init: u8,
    pub pal_hit: u8,
    pub pal_break: u8,
    pub dx_fp: i16,
    pub dy_fp: i16,
    /// Bit 0 (`0x0001`): positioned on/toward opponent side (`x_rel` inverted/offset) rather than defender home.
    pub flags: u16,
}

/// Data-driven ROM battle VFX tables (100% byte-identical between `A89J` and `A89E`).
#[derive(Clone)]
pub struct RomVfxTables {
    /// All 139 `gBattleImpactScripts` timelines.
    pub impact_scripts: Vec<Vec<RomImpactStep>>,
    /// All 20 `obj[14]` (`cat 4`) one-shot impact sprite entries `(cat4_sub, script_id, pal)`.
    pub obj14_table: [(u8, u8, u8); 20],
    /// All 65 `obj[15]` (`cat 2`) multi-step VFX sprite sequences.
    pub obj15_table: Vec<Vec<RomObj15Step>>,
    /// All 32 `obj[5]` (`cat 3`) active defense/barrier/aura/obstacle visuals (`def_action == 2`).
    pub obj5_defenses: Vec<RomDefenseVisual>,
    /// `def_sub (0..=31)` -> `obj5_defenses` index (`0x29E574` JP / `0x223EB4` US).
    pub def_sub_map: [u8; 32],
    /// Navi-size-indexed shield override (`0x29E594` JP / `0x223ED4` US) when `def_sub_map[sub] == 23`.
    pub shield_size_map: [u8; 4],
    /// Per-Navi shield size class `0..=2` (`49` Navis `200..=248`, `0x29E720` JP / `0x224060` US).
    pub navi_shield_size: [u8; 49],
    /// `gObj7ToImpact[obj7_id]` -> `impact_scripts` index (`50` entries).
    pub obj7_to_impact: [u8; 50],
    /// Action 2 (`obj[4]` ShotGun/Bubbler/HeatShot) `sub 0..=11` -> `impact_scripts` index.
    pub obj4_impact: [u8; 12],
    /// Action 3/4 (`obj[9]` arcing bombs) `sub 0..=15` -> `(cat2_sub, script_id)`.
    pub obj9_sprites: [(u8, u8); 16],
    /// Action 3/4 (`obj[9]` arcing bombs) `sub 0..=15` -> `impact_scripts` index.
    pub obj9_impact: [u8; 16],
    /// Action 3 `sub 16..=18` -> `obj7_id`.
    pub act3_obj7: [u8; 3],
    /// Action 3 `sub 19..=24` -> `(obj6_id, param)` (`0x29E407` JP / `0x223D47` US).
    pub act3_obj6: [(u8, u8); 6],
    /// Action 5 (Swords) `sub 0..=14` -> `obj7_id`.
    pub act5_obj7: [u8; 15],
    /// Action 6 (Support) `sub 0..=22` -> `obj7_id`.
    pub act6_obj7: [u8; 23],
    /// Action 7 (Heavy melee) `sub 0..=6` -> `obj7_id`.
    pub act7_obj7: [u8; 7],
    /// Action 9 (`17` chips) `sub 0..=16` -> `(obj6_id, param)` (`0x29E4F0` JP / `0x223E30` US).
    pub act9_obj6: [(u8, u8); 17],
    /// Action 10 (`7` chips, Yo-Yo/Substitute) `sub 0..=6` -> `(obj6_id, param)` (`0x29E512` JP / `0x223E52` US).
    pub act10_obj6: [(u8, u8); 7],
    /// Action 11 (`DashAtk`) `sub 0` -> `(obj6_id, param)` (`0x29E520` JP / `0x223E60` US).
    pub act11_obj6: (u8, u8),
    /// Action 12 (`10` chips) `sub 0..=9` -> `(obj10_id, param)` (`0x29E522` JP / `0x223E62` US).
    pub act12_obj10: [(u8, u8); 10],
    /// Action 13 (`15` chips) `sub 0..=14` -> `(obj10_id, param)` (`0x29E536` JP / `0x223E76` US).
    pub act13_obj10: [(u8, u8); 15],
    /// Per-Navi VFX spawn anchor `(dx_fp, dy_fp)` in signed 8.8 px (`49` Navis `200..=248`).
    pub navi_vfx_anchors: [(i16, i16); 49],
    /// Per-Navi head/muzzle anchor `(dx_fp, dy_fp)` in signed 8.8 px (`49` Navis `200..=248`).
    pub navi_head_anchors: [(i16, i16); 49],
}

impl RomVfxTables {
    pub fn read(rom: &[u8], region: Region) -> Option<Self> {
        let d = match region {
            Region::Japan => 0usize,
            Region::Us => 0x7a6c0,
        };
        let (act5_off, act7_off) = match region {
            Region::Japan => (0x146068usize, 0x146077usize),
            Region::Us => (0x0e9be4usize, 0x0e9bf3usize),
        };

        // 139 gBattleImpactScripts
        let imp_tbl = 0x2a0808 - d;
        let mut impact_scripts = Vec::with_capacity(139);
        for i in 0..139 {
            let base = rom_ptr(rom, imp_tbl + i * 4)?;
            let mut steps = Vec::new();
            for k in 0..32 {
                let s = rom.get(base + k * 12..base + (k + 1) * 12)?;
                let step = RomImpactStep {
                    flags: s[0],
                    signal: s[1],
                    kind: s[2],
                    effect_id: s[3],
                    z_prio: s[4] as i8,
                    delay: s[5],
                    x_fp: i16::from_le_bytes([s[6], s[7]]),
                    y_fp: i16::from_le_bytes([s[8], s[9]]),
                    sfx: u16::from_le_bytes([s[10], s[11]]),
                };
                let terminal = (step.flags & 3) != 0;
                steps.push(step);
                if terminal {
                    break;
                }
            }
            impact_scripts.push(steps);
        }

        // 20 obj[14] entries (cat 4)
        let o14_base = 0x2a11ac - d;
        let mut obj14_table = [(0u8, 0u8, 0u8); 20];
        for (i, slot) in obj14_table.iter_mut().enumerate() {
            let b = rom.get(o14_base + i * 3..o14_base + i * 3 + 3)?;
            *slot = (b[0], b[1], b[2]);
        }

        // 65 obj[15] multi-step sequences (cat 2)
        let o15_tbl = 0x2a1344 - d;
        let mut obj15_table = Vec::with_capacity(65);
        for i in 0..65 {
            let base = rom_ptr(rom, o15_tbl + i * 4)?;
            let mut steps = Vec::new();
            for k in 0..16 {
                let b = rom.get(base + k * 4..base + (k + 1) * 4)?;
                let step = RomObj15Step {
                    flags: b[0],
                    cat2_sub: b[1],
                    script_id: b[2],
                    hold_frames: b[3],
                };
                let terminal = (step.flags & 1) != 0;
                steps.push(step);
                if terminal {
                    break;
                }
            }
            obj15_table.push(steps);
        }

        // 32 obj[5] active defense visuals (cat 3)
        let o5_base = 0x2a0a68 - d;
        let mut obj5_defenses = Vec::with_capacity(32);
        for i in 0..32 {
            let b = rom.get(o5_base + i * 16..o5_base + (i + 1) * 16)?;
            obj5_defenses.push(RomDefenseVisual {
                pal_idle: b[0],
                cat3_sub: b[1],
                script_idle: b[2],
                script_hit: b[3],
                script_break: b[4],
                sfx_init: b[5],
                pal_hit: b[6],
                pal_break: b[7],
                dx_fp: i16::from_le_bytes([b[8], b[9]]),
                dy_fp: i16::from_le_bytes([b[10], b[11]]),
                flags: u16::from_le_bytes([b[12], b[13]]),
            });
        }

        let mut def_sub_map = [0u8; 32];
        def_sub_map.copy_from_slice(rom.get(0x29e574 - d..0x29e574 - d + 32)?);
        let mut shield_size_map = [0u8; 4];
        shield_size_map.copy_from_slice(rom.get(0x29e594 - d..0x29e594 - d + 4)?);
        let mut navi_shield_size = [0u8; 49];
        navi_shield_size.copy_from_slice(rom.get(0x29e720 - d..0x29e720 - d + 49)?);

        let mut obj7_to_impact = [0u8; 50];
        obj7_to_impact.copy_from_slice(rom.get(0x2a0d98 - d..0x2a0d98 - d + 50)?);
        let mut obj4_impact = [0u8; 12];
        obj4_impact.copy_from_slice(rom.get(0x2a0a48 - d..0x2a0a48 - d + 12)?);
        let mut obj9_sprites = [(0u8, 0u8); 16];
        let o9s = rom.get(0x2a0ef8 - d..0x2a0ef8 - d + 32)?;
        for (i, slot) in obj9_sprites.iter_mut().enumerate() {
            *slot = (o9s[i * 2], o9s[i * 2 + 1]);
        }
        let mut obj9_impact = [0u8; 16];
        obj9_impact.copy_from_slice(rom.get(0x2a0f18 - d..0x2a0f18 - d + 16)?);
        let mut act3_obj7 = [0u8; 3];
        act3_obj7.copy_from_slice(rom.get(0x29e404 - d..0x29e404 - d + 3)?);
        let read_pairs = |off: usize, n: usize| -> Option<Vec<(u8, u8)>> {
            let b = rom.get(off..off + n * 2)?;
            Some((0..n).map(|i| (b[i * 2], b[i * 2 + 1])).collect())
        };
        let act3_obj6: [(u8, u8); 6] = read_pairs(0x29e407 - d, 6)?.try_into().ok()?;
        let mut act5_obj7 = [0u8; 15];
        act5_obj7.copy_from_slice(rom.get(act5_off..act5_off + 15)?);
        let mut act6_obj7 = [0u8; 23];
        act6_obj7.copy_from_slice(rom.get(0x29e413 - d..0x29e413 - d + 23)?);
        let mut act7_obj7 = [0u8; 7];
        act7_obj7.copy_from_slice(rom.get(act7_off..act7_off + 7)?);
        let act9_obj6: [(u8, u8); 17] = read_pairs(0x29e4f0 - d, 17)?.try_into().ok()?;
        let act10_obj6: [(u8, u8); 7] = read_pairs(0x29e512 - d, 7)?.try_into().ok()?;
        let act11_obj6 = read_pairs(0x29e520 - d, 1)?[0];
        let act12_obj10: [(u8, u8); 10] = read_pairs(0x29e522 - d, 10)?.try_into().ok()?;
        let act13_obj10: [(u8, u8); 15] = read_pairs(0x29e536 - d, 15)?.try_into().ok()?;

        let mut navi_vfx_anchors = [(0i16, 0i16); 49];
        let vfx_a_base = 0x29e598 - d;
        for (i, slot) in navi_vfx_anchors.iter_mut().enumerate() {
            let b = rom.get(vfx_a_base + i * 4..vfx_a_base + i * 4 + 4)?;
            *slot = (
                i16::from_le_bytes([b[0], b[1]]),
                i16::from_le_bytes([b[2], b[3]]),
            );
        }

        let mut navi_head_anchors = [(0i16, 0i16); 49];
        let head_a_base = 0x29e65c - d;
        for (i, slot) in navi_head_anchors.iter_mut().enumerate() {
            let b = rom.get(head_a_base + i * 4..head_a_base + i * 4 + 4)?;
            *slot = (
                i16::from_le_bytes([b[0], b[1]]),
                i16::from_le_bytes([b[2], b[3]]),
            );
        }

        Some(Self {
            impact_scripts,
            obj14_table,
            obj15_table,
            obj5_defenses,
            def_sub_map,
            shield_size_map,
            navi_shield_size,
            obj7_to_impact,
            obj4_impact,
            obj9_sprites,
            obj9_impact,
            act3_obj7,
            act3_obj6,
            act5_obj7,
            act6_obj7,
            act7_obj7,
            act9_obj6,
            act10_obj6,
            act11_obj6,
            act12_obj10,
            act13_obj10,
            navi_vfx_anchors,
            navi_head_anchors,
        })
    }

    pub fn navi_vfx_anchor(&self, navi_id: u8) -> (i16, i16) {
        if (200..=248).contains(&navi_id) {
            self.navi_vfx_anchors[usize::from(navi_id - 200)]
        } else {
            (0, 0)
        }
    }

    /// Resolve `obj7_id` -> `impact_scripts` index via `gObj7ToImpact`.
    pub fn obj7_impact_id(&self, obj7_id: u8) -> Option<u8> {
        self.obj7_to_impact.get(usize::from(obj7_id)).copied()
    }

    /// Resolve `def_action == 2` active defense (`def_sub 0..=31`, `navi_id 200..=248`) to its ROM `obj[5]` visual record.
    pub fn resolve_defense_visual(&self, def_sub: u8, navi_id: u8) -> Option<&RomDefenseVisual> {
        let mapped = *self.def_sub_map.get(usize::from(def_sub))?;
        let idx = if mapped == 23 {
            let n_idx = if (200..=248).contains(&navi_id) {
                usize::from(navi_id - 200)
            } else {
                0
            };
            let size = usize::from(self.navi_shield_size[n_idx]).min(3);
            self.shield_size_map[size]
        } else {
            mapped
        };
        self.obj5_defenses.get(usize::from(idx))
    }
}

/// Full cached ROM graphics bundle for rendering 240x160 Battle Chip GP frames.
pub struct GpAssets {
    rom: Vec<u8>,
    pub region: Region,
    pub top_hud: TopHudAssets,
    pub dialog: DialogAssets,
    pub gauge: GaugeAssets,
    pub program_deck: ProgramDeckAssets,
    pub cut_ins: [OperatorCutIn; 7],
    pub banners: [BannerArt; 11],
    pub card_static: CardStatic,
    pub damage_digits: DamageDigitsAssets,
    pub vfx: BattleVfxAssets,
    pub rom_vfx: RomVfxTables,
    pub floors: [StageFloor; 7],
    backgrounds: BTreeMap<u8, Option<BattleBg>>,
    navis: BTreeMap<usize, Option<NaviSprite>>,
    vfx_sprites: BTreeMap<(u8, u8), Option<RomSprite>>,
    cards: BTreeMap<u8, Option<CardArt>>,
    icons: BTreeMap<u8, Option<ChipIcon>>,
}

impl GpAssets {
    /// Each native 8x16 glyph is stored as two stacked 4bpp tiles.
    pub(crate) fn dialogue_glyph(&self, code: u16) -> Option<[Tile4; 2]> {
        let (indices, font) = match self.region {
            Region::Japan => (0x5c264, 0x5c704),
            Region::Us => (0x5c55c, 0x5c9fc),
        };
        // Kana and ASCII mostly map to themselves. Kanji use a compact atlas.
        let index = u16_le(&self.rom, indices + usize::from(code) * 2)?;
        let off = font + usize::from(index) * 64;
        Some([read_tile(&self.rom, off)?, read_tile(&self.rom, off + 32)?])
    }

    pub fn read(rom: &[u8]) -> Option<Self> {
        let region = Region::from_rom(rom).ok()?;
        let top_hud = TopHudAssets::read(rom, region)?;
        let dialog = DialogAssets::read(rom, region)?;
        let gauge = GaugeAssets::read(rom, region)?;
        let program_deck = ProgramDeckAssets::read(rom, region)?;
        let cut_ins = OperatorCutIn::read_all(rom, region)?;
        let banners = BannerArt::read_all(rom, region)?;
        let card_static = CardStatic::read(rom, region)?;
        let damage_digits = DamageDigitsAssets::read(rom, region)?;
        let vfx = BattleVfxAssets::read(rom, region)?;
        let rom_vfx = RomVfxTables::read(rom, region)?;
        let floors = [
            StageFloor::read(rom, region, 0)?,
            StageFloor::read(rom, region, 1)?,
            StageFloor::read(rom, region, 2)?,
            StageFloor::read(rom, region, 3)?,
            StageFloor::read(rom, region, 4)?,
            StageFloor::read(rom, region, 5)?,
            StageFloor::read(rom, region, 6)?,
        ];
        Some(Self {
            rom: rom.to_vec(),
            region,
            top_hud,
            dialog,
            gauge,
            program_deck,
            cut_ins,
            banners,
            card_static,
            damage_digits,
            vfx,
            rom_vfx,
            floors,
            backgrounds: BTreeMap::new(),
            navis: BTreeMap::new(),
            vfx_sprites: BTreeMap::new(),
            cards: BTreeMap::new(),
            icons: BTreeMap::new(),
        })
    }

    pub fn banner(&self, kind: BannerKind) -> &BannerArt {
        &self.banners[kind as usize]
    }

    pub fn operator_cut_in(&self, operator_idx: usize) -> &OperatorCutIn {
        &self.cut_ins[operator_idx.min(self.cut_ins.len() - 1)]
    }

    /// Validated ROM bytes (for optional M4A sound bank extraction by desktop hosts).
    pub fn rom(&self) -> &[u8] {
        &self.rom
    }

    pub fn background(&mut self, id: u8) -> Option<&BattleBg> {
        let rom = &self.rom;
        let region = self.region;
        self.backgrounds
            .entry(id)
            .or_insert_with(|| BattleBg::read(rom, region, id))
            .as_ref()
    }

    pub fn navi(&mut self, id: u8) -> Option<&NaviSprite> {
        let slot = NaviSprite::sprite_slot(id)?;
        let rom = &self.rom;
        let region = self.region;
        self.navis
            .entry(slot)
            .or_insert_with(|| NaviSprite::read(rom, region, id))
            .as_ref()
    }

    /// Decode and cache any battle VFX meta-sprite from `cat 2..=5`.
    pub fn vfx_sprite(&mut self, cat: u8, sub: u8) -> Option<&RomSprite> {
        let rom = &self.rom;
        let region = self.region;
        self.vfx_sprites
            .entry((cat, sub))
            .or_insert_with(|| RomSprite::read(rom, region, cat, sub))
            .as_ref()
    }

    pub fn card_art(&mut self, id: u8) -> Option<&CardArt> {
        let rom = &self.rom;
        let region = self.region;
        self.cards
            .entry(id)
            .or_insert_with(|| CardArt::read(rom, region, id))
            .as_ref()
    }

    pub fn chip_icon(&mut self, id: u8) -> Option<&ChipIcon> {
        let rom = &self.rom;
        let region = self.region;
        self.icons
            .entry(id)
            .or_insert_with(|| ChipIcon::read(rom, region, id))
            .as_ref()
    }
}
