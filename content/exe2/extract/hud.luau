--!strict
-- EXE2's Battle HUD graphics: 8x16 HUD font (160 glyphs), 8x16 tiled dialogue font (up to 512 glyphs), HUD tiles and
-- palettes, Custom Gauge tiles/frame, HP box, overhead enemy HP digits & palette, chip icons (316 x 0x20-byte chip
-- table), 12 battle banners (0..=11, 0xFF-terminated glyph-index arrays), OAM PAUSE glyphs, BG0 Busy/Waiting label,
-- HUD text lines, dimming-chip telops, and chatbox tiles/palette/arrow.

local place = require("@exelib/extract/place")
local colors = require("@exelib/extract/colors")
local glyphs = require("@exelib/extract/glyphs")

local band, bor, lshift, rshift = bit32.band, bit32.bor, bit32.lshift, bit32.rshift
local at = place.at
local pointer_in_each, stated = place.pointer_in_each, place.stated

local hud = {}

-- ---- Fonts and text lines --------------------------------------------------------------------------------------

-- `HudFont8x16` (`0x0869E650` US / `0x0869F410` JP): 0xA0 (160) 8x16 glyphs (0x2800 B) in both AE2E and AE2J.
-- Raw pixels use {0 = clear, 2 = outline/shadow, 3 = face} (plus 4 dakuten highlight in JP); remap 3->1 and 4->1 so
-- `saito-render` receives canonical {0 = clear, 1 = face, 2 = outline}.
local FONT = pointer_in_each({ 0x0800_DF24, 0x0800_DDD0 })
local FONT_GLYPHS = 0xA0
local FONT_NIBBLE_MAP: { [number]: number } = { [3] = 1, [4] = 1 }
local TIMES_GLYPH_ID = stated({ 0x42, 0x79 }) -- '×' in HudFont8x16 (0x3F..0x40 US / 0x37..0x38 JP are [V2]/[V3])
local TWO_GLYPH_ID = 0x03 -- '2' in HudFont8x16

-- `DialogueFont` (`0x086965F0` US / `0x086973B0` JP): up to 0x200 (512) 8x16 tiled glyphs (0x8000 B), covering single-byte
-- 0x00..=0xE4 plus 0xE5/0xE6 extended kanji in AE2J ({1 = box white ground, 2 = shadow, 3 = charcoal ink}).
hud.DIALOGUE_FONT = pointer_in_each({ 0x0802_0F90, 0x0802_0E1C })
local DIALOGUE_FONT_GLYPHS = 0x200

-- Canonical HUD text lines (`Hud::texts`: TEXT_TIME_UP = 3 for "TIME UP!", 4..=13 for Final Turn countdown 1..=10,
-- TEXT_COUNTER_HIT = 14), encoded in the release's 8x16 HUD font.
local HUD_TEXT_STRINGS = {
    "DOUBLE DELETE!",
    "TRIPLE DELETE!",
    "VS",
    "TIME UP!",
    "    1   ",
    "    2   ",
    "    3   ",
    "    4   ",
    "    5   ",
    "    6   ",
    "    7   ",
    "    8   ",
    "    9   ",
    "   10   ",
    " COUNTER HIT! ",
}

local function remap_tiles(rom: Rom, addr: number, len: number, map: { [number]: number }): Tiles
    local hex_parts: { string } = {}
    for i = 0, len - 1 do
        local b = rom:u8(addr + i)
        local lo = band(b, 0x0F)
        local hi = rshift(b, 4)
        local nlo = map[lo] or lo
        local nhi = map[hi] or hi
        table.insert(hex_parts, string.format("%02x", bor(nlo, lshift(nhi, 4))))
    end
    return gba.tiles(bytes.hex(table.concat(hex_parts)), 0, len)
end

local function clone_palette(p: Palette): Palette
    local out: { number } = {}
    for i = 1, 16 do
        out[i] = p[i]
    end
    return out
end

function hud.palette(rom: Rom, a: number): Palette
    return colors.masked(gba.palette(rom, a))
end

function hud.font(rom: Rom, cell: { string }, dialogue: { string }): (Tiles, { string })
    local n = math.min(#cell + #dialogue, FONT_GLYPHS)
    return remap_tiles(rom, at(rom, FONT), 0x40 * n, FONT_NIBBLE_MAP), glyphs.chars(cell, dialogue, n)
end

function hud.dialogue_font(rom: Rom, cell: { string }, dialogue: { string }): DialogueFont
    local n = math.min(#cell + #dialogue, DIALOGUE_FONT_GLYPHS)
    return font.dialogue_tiled(rom, at(rom, hud.DIALOGUE_FONT), n, 8, glyphs.chars(cell, dialogue, n))
end

function hud.texts(font_chars: { string }): { { number } }
    local glyph_of: { [string]: number } = {}
    for i, ch in font_chars do
        if ch ~= "" and glyph_of[ch] == nil then
            glyph_of[ch] = i - 1
        end
    end
    local space = glyph_of[" "] or 0
    local out: { { number } } = {}
    for _, s in HUD_TEXT_STRINGS do
        local line: { number } = {}
        for i = 1, #s do
            local ch = string.sub(s, i, i)
            table.insert(line, glyph_of[ch] or space)
        end
        table.insert(out, line)
    end
    return out
end

-- ---- HUD DMA blocks, HP box, Custom Gauge, Banners, Chatbox ---------------------------------------------------

-- Battle Init DMA table (`0x08005364` US / `0x08005360` JP):
local HUD_OBJ_TILES = pointer_in_each({ 0x0800_537C, 0x0800_5378 }) -- 0x540 B -> 0x06017000 (enemy HP digits + PAUSE + warning arrows)
local HUD_SPRITE_PALETTE = pointer_in_each({ 0x0800_5388, 0x0800_5384 }) -- 0x40 B -> 0x02006520 (OBJ11 enemy HP & PAUSE, OBJ12 warning)
local ICON_PALETTE = pointer_in_each({ 0x0800_5394, 0x0800_5390 }) -- 0x20 B -> 0x02006500 (OBJ10 overhead queued chip icons)
local GAUGE_TILES = pointer_in_each({ 0x0800_53A0, 0x0800_539C }) -- 0x380 B gauge + 0x340 B damage digits -> 0x06008600 (first_tile 0x30)
local GAUGE_BYTES = 0x380
local GAUGE_FIRST_TILE = 0x30
-- EXE2 places full-gauge shimmer frame 0 at tile 9, frame tiles (CUSTOM/caps/top) at 10..16, "L or R" at 17..24,
-- and shimmer frames 1..3 at 25..27. Remap into canonical `Hud` order (0..8 fill, 9..15 frame, 16..19 full, 20..27 L or R).
local GAUGE_TILE_ORDER = {
    0, 1, 2, 3, 4, 5, 6, 7, 8,
    10, 11, 12, 13, 14, 15, 16,
    9, 25, 26, 27,
    17, 18, 19, 20, 21, 22, 23, 24,
}
local HUD_TILES = pointer_in_each({ 0x0800_53AC, 0x0800_53A8 }) -- 0x300 B -> 0x0600A000 (first_tile 0x100)
local HUD_BYTES = 0x300
local HUD_FIRST_TILE = 0x100
-- `HudHpTiles` uses index 1 (`#5ab473` green) for the HP-box frame while `saito-render` draws 8x16 HUD text (active chip
-- name, `TIME UP!`, `COUNTER HIT!`) with `{1 = face, 2 = outline}` in `hp_palettes`. Remap HP-box nibble `1 -> 7` (unused
-- across both `HudHpTiles` and `DamageDigits`) so `hp_palettes[1..3][2]` holds `#ffffff` white ink (`[7]`).
local HUD_TILES_NIBBLE_MAP: { [number]: number } = { [1] = 7 }

local HP_PALETTES = pointer_in_each({ 0x0800_D7A8, 0x0800_D654 }) -- 3 x 0x20 B (normal, heal, low)
local HP_BOX = pointer_in_each({ 0x0800_D7B0, 0x0800_D65C }) -- 6x2 map entries
local GAUGE_FRAME = pointer_in_each({ 0x0800_D5A4, 0x0800_D450 }) -- 18x2 map entries

-- OAM `<PAUSE>` (`HudObjTiles + 0x280`, 14 tiles drawn at (92, 72) in OBJ11 = `enemy_palette`):
-- Pick the 5 middle 8x16 letter glyphs "PAUSE" ({top, bottom} pairs) with the slate bar nibble (15) cleared to 0.
local PAUSE_OFFSET = 0x280
local PAUSE_RAW_BYTES = 0x1C0
local PAUSE_TILE_ORDER = { 2, 4, 3, 5, 6, 10, 7, 11, 8, 12 }
local PAUSE_NIBBLE_MAP: { [number]: number } = { [15] = 0 }
local PAUSE_AT = { 100, 72 }

-- NetBattle "Busy." / "選択中…" waiting label (`[0x0800E17C]` US / `[0x0800E028]` JP DMA list: 7x2 BG0 grid at +0x00,
-- palette at +0x0C, drawn at tile (18, 3) via `0x0800D3A8`).
local WAITING_DMA = pointer_in_each({ 0x0800_E17C, 0x0800_E028 })
local WAITING_BYTES = 0x1C0

-- 12 battle banners (0..=11): 0xFF-terminated glyph-index strings indexing u16 byte offsets into `HudBannerFont` (0x40 B/glyph),
-- with `(center_x, y)` pairs at `BANNER_COORDS`. `0x0800D210` US / `0x0800D0C8` JP places BCD digits on `turn-start` (3)
-- and `round-start` (11).
local BANNERS = pointer_in_each({ 0x0800_DFAC, 0x0800_DE58 })
local BANNER_OFFSETS = pointer_in_each({ 0x0800_DFB0, 0x0800_DE5C })
local BANNER_FONT = pointer_in_each({ 0x0800_DFB4, 0x0800_DE60 })
local BANNER_COORDS = pointer_in_each({ 0x0800_DF3C, 0x0800_DDE8 })
local BANNER_DIGITS = pointer_in_each({ 0x0800_DF34, 0x0800_DDE0 })
local BANNER_PALETTE = pointer_in_each({ 0x0800_DF28, 0x0800_DDD4 })
local BANNER_COUNT = 12
local TURN_START_BANNER = 3
local JUDGE_BANNER = 4
local ROUND_START_BANNER = 11
local JUDGE_KIND = 4
local TURN_START_NUMBER_OFFSET = stated({ 0x68, 0x34 }) -- +104 px US ("<START TURN  !>"), +52 px JP ("<TURN   START!>")
local ROUND_START_NUMBER_OFFSET = stated({ 0x74, 0x48 }) -- +116 px US ("<START BATTLE  !>"), +72 px JP ("<BATTLE    START!>")

-- Dimming-chip telops: 15 glyphs centered from x=0 (local, center 60) / x=120 (remote, center 180) at y=24,
-- using battle damage digits (0..9, '+'), remapped font '×'/'2', and `TELOP_PALETTE` (`[2] = [4]` cream-white ink).
local TELOP_PLACES = { { 0, 24 }, { 120, 24 } }
local TELOP_PALETTE = pointer_in_each({ 0x0800_DF2C, 0x0800_DDD8 })

-- Chatbox tiles (9 tiles = 0x120 B, first tile 0x2B8), BG15 box/text/arrow palette (`0x0869E5F0` US / `0x0869F3B0` JP),
-- 32x8 BG0 map (`ChatboxMapTable[0]`), and 3-frame 16x16 bounce arrow (`ChatboxArrowTable[0]`, aligned onto bottom-right
-- border at (0xE0, 0x90)).
local CHATBOX_TILES = pointer_in_each({ 0x0802_0F70, 0x0802_0DFC })
local CHATBOX_BG_PALETTE = pointer_in_each({ 0x0800_1700, 0x0800_1700 })
local CHATBOX_MAP_TABLE = pointer_in_each({ 0x0802_0EF4, 0x0802_0D80 })
local CHATBOX_FIRST_TILE = 0x2B8
local CHATBOX_ARROW_TABLE = pointer_in_each({ 0x0802_2630, 0x0802_24BC })
local CHATBOX_TEXT = { 0x33, 0x6C }
local CHATBOX_ARROW_AT = { 0xE0, 0x90 }

-- Chip table (316 x 0x20 bytes at `0x0800E450` US / `0x0800E2FC` JP; +0x14 icon, +0x18 picture, +0x1C picture palette).
hud.CHIPS = pointer_in_each({ 0x0800_E3FC, 0x0800_E2A8 })
hud.CHIP_STRIDE = 0x20
local ICON_BYTES = 0x80

function hud.chip_ids(names: AssetNames): { number }
    local ids: { number } = {}
    for id in (names.chips or {}) do
        table.insert(ids, id)
    end
    table.sort(ids)
    return ids
end

-- Decode EXE2 banner `id` (0..=11) from its 0xFF-terminated glyph-index string and `(center_x, y)` table.
function hud.banner(rom: Rom, id: number): BannerLayout
    local str_ptr = rom:u32(at(rom, BANNERS) + 4 * id)
    local offs = at(rom, BANNER_OFFSETS)
    local font_base = at(rom, BANNER_FONT)
    local parts: { Tiles } = {}
    local k = 0
    while k < 32 do
        local idx = rom:u8(str_ptr + k)
        if idx == 0xFF then
            break
        end
        local byte_off = rom:u16(offs + 2 * idx)
        table.insert(parts, gba.tiles(rom, font_base + byte_off, 0x40))
        k += 1
    end
    local coords = at(rom, BANNER_COORDS) + 2 * id
    local center_x = rom:u8(coords)
    local y = rom:u8(coords + 1)
    local x = math.max(0, center_x - k * 4)
    local kind = 0
    local number_at: { number }? = nil
    if id == TURN_START_BANNER then
        kind = 1
        number_at = { x + (at(rom, TURN_START_NUMBER_OFFSET) :: number) - 8, y }
    elseif id == ROUND_START_BANNER then
        kind = 1
        number_at = { x + (at(rom, ROUND_START_NUMBER_OFFSET) :: number) - 8, y }
    elseif id == JUDGE_BANNER then
        kind = JUDGE_KIND
    end
    return { x = x, y = y, kind = kind, glyphs = gba.join(parts), number_at = number_at }
end

function hud.pause(rom: Rom): Tiles
    return remap_tiles(rom, at(rom, HUD_OBJ_TILES) + PAUSE_OFFSET, PAUSE_RAW_BYTES, PAUSE_NIBBLE_MAP):pick(PAUSE_TILE_ORDER)
end

function hud.waiting(rom: Rom): (Tiles, Palette)
    local dma = at(rom, WAITING_DMA)
    return gba.tiles(rom, rom:u32(dma), WAITING_BYTES), hud.palette(rom, rom:u32(dma + 12))
end

local function chip_icons(rom: Rom, names: AssetNames): { { key: string, tiles: Tiles? } }
    local keys = names.chips or {}
    local chips_base = at(rom, hud.CHIPS)
    local out: { { key: string, tiles: Tiles? } } = {}
    for _, id in hud.chip_ids(names) do
        local p = rom:u32(chips_base + hud.CHIP_STRIDE * id + 0x14)
        local icon: Tiles? = if rom:holds(p) then gba.tiles(rom, p, ICON_BYTES) else nil
        local entry: { key: string, tiles: Tiles? } = { key = keys[id] :: string, tiles = icon }
        table.insert(out, entry)
    end
    return out
end

local function remap_gauge_frame(rom: Rom, addr: number): Map
    local hex_parts: { string } = {}
    for i = 0, 35 do
        local entry = rom:u16(addr + 2 * i)
        local tile = band(entry, 0x3FF)
        if tile >= 0x3A and tile <= 0x40 then
            entry -= 1
        end
        table.insert(hex_parts, string.format("%02x%02x", band(entry, 0xFF), rshift(entry, 8)))
    end
    return gba.map(bytes.hex(table.concat(hex_parts)), 0, 36)
end

-- Read EXE2's 32x8 BG0 chatbox tilemap into the canonical 30x8 screen map (cols 0..29, tile indices relative to 0x2B8).
local function chatbox_map(rom: Rom, addr: number): Map
    local hex_parts: { string } = {}
    for row = 0, 7 do
        for col = 0, 29 do
            local entry = rom:u16(addr + 2 * (row * 32 + col))
            local tile = band(entry, 0x3FF)
            local flags = band(entry, 0xFC00)
            local rel = if tile >= CHATBOX_FIRST_TILE then tile - CHATBOX_FIRST_TILE else 0
            local out = bor(flags, rel)
            table.insert(hex_parts, string.format("%02x%02x", band(out, 0xFF), rshift(out, 8)))
        end
    end
    return gba.map(bytes.hex(table.concat(hex_parts)), 0, 30 * 8)
end

local function drawn(rom: Rom, h: Hud)
    -- Assemble canonical `Hud::tiles` (HP 0..9, blank, edge, damage 0..9, '?', '+', ':', '×', '2').
    local gauge_at = at(rom, GAUGE_TILES)
    local dmg_at = gauge_at + 0x380
    local font_at = at(rom, FONT)
    local times_id = at(rom, TIMES_GLYPH_ID)
    h.tiles = gba.join({
        remap_tiles(rom, at(rom, HUD_TILES), HUD_BYTES, HUD_TILES_NIBBLE_MAP),
        gba.tiles(rom, dmg_at, 0x40 * 10), -- 0..9 (DAMAGE_DIGIT = 12)
        gba.tiles(rom, dmg_at + 0x40 * 11, 0x40), -- '?' (HIDDEN_GLYPH = 22)
        gba.tiles(rom, dmg_at + 0x40 * 10, 0x40), -- '+' (PLUS_GLYPH = 23)
        gba.tiles(rom, dmg_at + 0x40 * 12, 0x40), -- ':' (24)
        remap_tiles(rom, font_at + 0x40 * times_id, 0x40, FONT_NIBBLE_MAP), -- '×' (TIMES_GLYPH = 25)
        remap_tiles(rom, font_at + 0x40 * TWO_GLYPH_ID, 0x40, FONT_NIBBLE_MAP), -- '2' (26)
    })
    h.first_tile = HUD_FIRST_TILE
    h.gauge_tiles = gba.tiles(rom, gauge_at, GAUGE_BYTES):pick(GAUGE_TILE_ORDER)
    h.gauge_first_tile = GAUGE_FIRST_TILE

    local hp_pals: { Palette } = {}
    for i = 0, 2 do
        table.insert(hp_pals, hud.palette(rom, at(rom, HP_PALETTES) + 0x20 * i))
    end
    local hud_text_ink = hp_pals[1][7] -- `#ffffff` pure white ink (`0x086CC554`, matching EXE3 `HP_PALETTES[0][2]`)
    for _, p in hp_pals do
        p[8] = p[2] -- relocate `#5ab473` HP-box green border to unused GBA index 7
        p[2] = hud_text_ink -- GBA index 1 = 8x16 HUD font & PixelText face ink
    end
    h.hp_palettes = hp_pals
    h.gauge_palette = clone_palette(hp_pals[1])

    h.hp_box = gba.map(rom, at(rom, HP_BOX), 12)
    h.gauge_frame = remap_gauge_frame(rom, at(rom, GAUGE_FRAME))

    -- Overhead enemy HP digits (`HudObjTiles + 0x000`, 10 x 0x40 B) and `<PAUSE>` share `HudSpritePal[0]` (OBJ11).
    local obj_tiles_at = at(rom, HUD_OBJ_TILES)
    local enemy_digits = gba.tiles(rom, obj_tiles_at, 0x40 * 10)
    h.enemy_digits = { enemy_digits, enemy_digits, enemy_digits }
    h.enemy_palette = hud.palette(rom, at(rom, HUD_SPRITE_PALETTE))
    h.icon_palette = hud.palette(rom, at(rom, ICON_PALETTE))
    h.pause = hud.pause(rom)
    h.waiting, h.waiting_palette = hud.waiting(rom)

    -- `BANNER_DIGITS` holds 10 glyphs (0..9); append a blank 8x16 glyph as index 10 for single-digit numbers.
    h.banner_digits = gba.join({
        gba.tiles(rom, at(rom, BANNER_DIGITS), 0x40 * 10),
        gba.tiles(bytes.hex(string.rep("00", 0x40)), 0, 0x40),
    })
    -- `BANNER_PALETTE` points to `HudBannerDefeatPal`; subtract `0x20` for the normal gold/blue banner palette.
    h.banner_palette = hud.palette(rom, at(rom, BANNER_PALETTE) - 0x20)
    h.warning = gba.tiles(rom, obj_tiles_at + 0x440, 0x100)
    h.warning_palette = hud.palette(rom, at(rom, HUD_SPRITE_PALETTE) + 0x20)

    local box_pal = hud.palette(rom, at(rom, CHATBOX_BG_PALETTE))
    local full_box = chatbox_map(rom, rom:u32(at(rom, CHATBOX_MAP_TABLE)))
    local box_steps = { full_box, full_box, full_box, full_box }
    h.chatbox = {
        tiles = gba.tiles(rom, at(rom, CHATBOX_TILES), 0x120),
        palette = box_pal,
        boxes = { box_steps, box_steps },
        arrow = gba.tiles(rom, rom:u32(at(rom, CHATBOX_ARROW_TABLE)), 3 * 0x80),
        text_palette = box_pal,
    }
end

local function worded(rom: Rom, names: AssetNames, h: Hud)
    local cell, dialogue = names.glyphs or {}, names.dialogue_glyphs or {}
    h.font, h.font_chars = hud.font(rom, cell, dialogue)
    h.dialogue_font = hud.dialogue_font(rom, cell, dialogue)
    h.texts = hud.texts(h.font_chars :: { string })
    local banners: { BannerLayout } = {}
    for id = 0, BANNER_COUNT - 1 do
        table.insert(banners, hud.banner(rom, id))
    end
    h.banners = banners
end

local function telop(rom: Rom): TelopLook
    local dmg_at = at(rom, GAUGE_TILES) + 0x380
    local font_at = at(rom, FONT)
    local times_id = at(rom, TIMES_GLYPH_ID)
    local pal = clone_palette(hud.palette(rom, at(rom, TELOP_PALETTE)))
    pal[2] = pal[4]
    return {
        places = TELOP_PLACES,
        glyphs = gba.join({
            gba.tiles(rom, dmg_at, 0x40 * 10), -- 0..9
            gba.tiles(rom, dmg_at + 0x40 * 10, 0x40), -- '+'
            remap_tiles(rom, font_at + 0x40 * times_id, 0x40, FONT_NIBBLE_MAP), -- '×'
            remap_tiles(rom, font_at + 0x40 * TWO_GLYPH_ID, 0x40, FONT_NIBBLE_MAP), -- '2'
        }),
        palette = pal,
    }
end

function hud.hud(set: Set, names: AssetNames): Hud
    local rom = set.AE2E
    local h: Hud = {}
    h.chip_icons = chip_icons(rom, names)
    h.layout = {
        pause = PAUSE_AT,
        -- `ActorInfoTable` (`[0x08015150]` US / `[0x08014FDC]` JP): MegaMan entry[0] byte +2 = 0x32 (50 px).
        navi_hp_dy = -50,
        timer_uses_banner_digits = true,
        font_outlined = true,
        banner_style = "narrow-13",
        chatbox_text = CHATBOX_TEXT,
        chatbox_arrows = { CHATBOX_ARROW_AT, CHATBOX_ARROW_AT },
        telop = telop(rom),
    }
    drawn(rom, h)
    worded(rom, names, h)
    return h
end

return hud
