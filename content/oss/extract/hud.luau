--!strict
-- DS chip records live in the resident core. HUD graphics span the
-- battle and Custom overlays, which have different RAM bases.
local image = require("./image")
local draw_banner: () -> BannerLayout = require("@exelib/extract/draw")
local colors = require("@exelib/extract/colors")
local glyphs = require("@exelib/extract/glyphs")
local band, bor, lshift, rshift = bit32.band, bit32.bor, bit32.lshift, bit32.rshift

local hud = {}
local DIALOGUE_FONT = 0x020A_3464
local DIALOGUE_FONT_GLYPHS = 0x200
local FONT_NIBBLE_MAP: { [number]: number } = { [1] = 0, [3] = 1 }
local TEXT_NIBBLE_MAP: { [number]: number } = { [1] = 0, [2] = 3, [3] = 6 }

-- Entries of the 16-byte transfer table in OV0, in banner-role order.
local DRAW = -1
local BANNER_ROM_MAP = { 0, 3, 1, 2, 12, 13, 14, DRAW, 0, 0, 12, 1, 2, 12 }
local HUD_FIRST_TILE = 0x201
local GAUGE_FIRST_TILE = 0x248
local PAUSE_GLYPHS = { 0x6E, 0x5F, 0x73, 0x71, 0x63 } -- "PAUSE" in DialogueFont (0x5F = 'A')

local HUD_TEXT_STRINGS = {
    "DOUBLE DELETE",
    "TRIPLE DELETE",
    "VS",
    "TIME UP",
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
    " COUNTER HIT ",
}

-- Crisp 8x16 glyphs using nibbles {0=clear, 2=outline, f=orange, e=gold, 6=white shine} matching `HpTiles[51..70]` / `HpPalNormal`:
local GLYPH_PLUS_HEX = table.concat({
    -- top 8x8
    "00000000", "00000000", "00000000", "00000000", "00022200", "0002f200", "0002e200", "02226222",
    -- bot 8x8
    "02666662", "0222e222", "0002f200", "0002f200", "00022200", "00000000", "00000000", "00000000",
})
local GLYPH_QUEST_HEX = table.concat({
    "00000000", "00222200", "02ffff20", "02f22f20", "00002e20", "00026200", "00026200", "0002e200",
    "0002f200", "00022000", "00000000", "00022200", "0002f200", "00022200", "00000000", "00000000",
})
local GLYPH_TIMES_HEX = table.concat({
    "00000000", "00000000", "00000000", "00000000", "00000000", "02200220", "02f22f20", "002ee200",
    "00266200", "002ee200", "02f22f20", "02200220", "00000000", "00000000", "00000000", "00000000",
})
local GLYPH_COLON_HEX = table.concat({
    "00000000", "00000000", "00000000", "00022200", "0002f200", "0002e200", "00022200", "00000000",
    "00022200", "0002e200", "0002f200", "00022200", "00000000", "00000000", "00000000", "00000000",
})

local function row_str_to_4bpp(rows16: string): Tiles
    local parts: { string } = {}
    for row = 0, 15 do
        local r = string.sub(rows16, row * 8 + 1, row * 8 + 8)
        for col = 0, 3 do
            local lo = string.sub(r, col * 2 + 1, col * 2 + 1)
            local hi = string.sub(r, col * 2 + 2, col * 2 + 2)
            table.insert(parts, hi .. lo)
        end
    end
    return gba.tiles(bytes.hex(table.concat(parts)), 0, 0x40)
end

local function remap_tiles(rom: Bytes, addr: number, len: number, map: { [number]: number }): Tiles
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

function hud.palette(rom: Bytes, a: number): Palette
    return colors.masked(gba.palette(rom, a))
end

local function lettering(h: Hud, memory: BattleImage, names: AssetNames)
    local cell, dialogue = names.glyphs or {}, names.dialogue_glyphs or {}
    local n = math.min(math.max(#cell + #dialogue, 0xA0), DIALOGUE_FONT_GLYPHS)
    local at = DIALOGUE_FONT - memory.core_base
    local chars = glyphs.chars(cell, dialogue, n)
    h.font = remap_tiles(memory.core, at, 0x40 * n, FONT_NIBBLE_MAP)
    h.font_chars = chars
    h.dialogue_font = font.dialogue_tiled(memory.core, at, n, 8, chars)
    h.language = "ja"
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

function hud.chip_ids(names: AssetNames): { number }
    local ids: { number } = {}
    for id in (names.chips or {}) do
        table.insert(ids, id)
    end
    table.sort(ids)
    return ids
end

local function banner_tiles(memory: BattleImage, index: number): (Tiles, number, Palette)
    local entry = 0x0208_28F8 - memory.core_base + 16 * index
    local at = memory.core:u32(entry) - memory.battle_base
    local size = memory.core:u32(entry + 4) * 4
    local pal = memory.core:u32(entry + 8) - memory.battle_base
    return gba.tiles(memory.battle, at, size), size // 0x40, hud.palette(memory.battle, pal)
end

local function banner(memory: BattleImage, index: number): BannerLayout
    local raw, width = banner_tiles(memory, index)
    -- The OBJ transfer groups four columns as a pair of rows.
    local order: { number } = {}
    for block = 0, (width // 4) - 1 do
        local base = block * 8
        for c = 0, 3 do
            table.insert(order, base + c)
            table.insert(order, base + 4 + c)
        end
    end
    -- OV0 0x0206A8BE..0x0206A92A: normal banners sit at y=64 (0x40) in GBA viewport space;
    -- ADVANCE! (index 3) sits at (20, 24).
    local x = if index == 3 then 20 else math.max(0, 120 - width * 4)
    local y = if index == 3 then 24 else 64
    return { x = x, y = y, kind = 0, glyphs = raw:pick(order), number_at = nil }
end

local function pause(memory: BattleImage): Tiles
    local font_at = DIALOGUE_FONT - memory.core_base
    local parts: { Tiles } = {}
    for _, g in PAUSE_GLYPHS do
        table.insert(parts, remap_tiles(memory.core, font_at + 0x40 * g, 0x40, TEXT_NIBBLE_MAP))
    end
    return gba.join(parts)
end

local function chip_icons(memory: BattleImage, names: AssetNames): { { key: string, tiles: Tiles? } }
    local keys = names.chips or {}
    local out: { { key: string, tiles: Tiles? } } = {}
    for _, id in hud.chip_ids(names) do
        local addr = memory.core:u32(image.chip(memory, id) + 0x14)
        local icon = gba.tiles(memory.battle, addr - memory.battle_base, 0x80)
        table.insert(out, { key = keys[id] :: string, tiles = icon })
    end
    return out
end

-- Dialogue advances on the same 240 x 160 viewport as the battle.
local function arrow_frames(): Tiles
    local frames: { Tiles } = {}
    for dy = 0, 2 do
        local parts: { string } = {}
        for ty = 0, 1 do
            for tx = 0, 1 do
                for y = 0, 7 do
                    local row = ty * 8 + y - dy - 5
                    local function pixel(px: number): number
                        local edge = math.abs(px * 2 - 15) + 2 * row
                        if row < 0 or edge > 13 then return 0 end
                        return if edge >= 11 or row == 0 then 3 else 4
                    end
                    for x = tx * 8, tx * 8 + 6, 2 do
                        table.insert(parts, string.format("%02x", pixel(x) + 16 * pixel(x + 1)))
                    end
                end
            end
        end
        table.insert(frames, gba.tiles(bytes.hex(table.concat(parts)), 0, 0x80))
    end
    return gba.join(frames)
end

local function build_chatbox_map(): Map
    local hex_parts: { string } = {}
    for r = 0, 7 do
        for c = 0, 29 do
            local t = 4 -- interior fill
            if r == 0 and c == 0 then t = 0
            elseif r == 0 and c == 29 then t = 2
            elseif r == 7 and c == 0 then t = 6
            elseif r == 7 and c == 29 then t = 8
            elseif r == 0 then t = 1
            elseif r == 7 then t = 7
            elseif c == 0 then t = 3
            elseif c == 29 then t = 5
            end
            table.insert(hex_parts, string.format("%02x00", t))
        end
    end
    return gba.map(bytes.hex(table.concat(hex_parts)), 0, 30 * 8)
end

function hud.hud(memory: BattleImage, names: AssetNames): Hud
    local h: Hud = {}
    h.chip_icons = chip_icons(memory, names)
    local rom = memory.battle
    local hp_at = 0x022A_83D4 - memory.battle_base
    local obj_at = 0x022B_1B74 - memory.ui_base
    local hp_remap: { [number]: number } = { [1] = 8 }
    local damage_digits = gba.tiles(rom, hp_at + 51 * 0x20, 0x40 * 10)
    local two_glyph = gba.tiles(rom, hp_at + (51 + 2 * 2) * 0x20, 0x40)
    h.tiles = gba.join({
        remap_tiles(rom, hp_at, 0x40 * 10, hp_remap), -- 0..9 HP digits (tiles 0..19)
        remap_tiles(rom, hp_at + 0x20 * 22, 0x40, hp_remap), -- 10 HP_BLANK interior (tiles 20..21)
        remap_tiles(rom, hp_at + 0x20 * 24, 0x40, hp_remap), -- 11 HP box edge (tiles 22..23)
        damage_digits, -- 12..21 DAMAGE_DIGIT 0..9 (tiles 24..43)
        row_str_to_4bpp(GLYPH_QUEST_HEX), -- 22 HIDDEN_GLYPH '?' (44..45)
        row_str_to_4bpp(GLYPH_PLUS_HEX), -- 23 PLUS_GLYPH '+' (46..47)
        row_str_to_4bpp(GLYPH_COLON_HEX), -- 24 ':' (48..49)
        row_str_to_4bpp(GLYPH_TIMES_HEX), -- 25 TIMES_GLYPH '×' (50..51)
        two_glyph, -- 26 '2' (52..53)
    })
    h.first_tile = HUD_FIRST_TILE

    -- Gauge tiles (canonical 28-tile layout from HpTiles t26..t50):
    -- 0..8 fill (t26..t34), 9..15 frame (t35..t41), 16..19 full shimmer (t42,t42,t34,t34), 20..27 L or R (t43..t50)
    local all_hp = gba.tiles(rom, hp_at, 71 * 0x20)
    local gauge_order = {
        26, 27, 28, 29, 30, 31, 32, 33, 34,
        35, 36, 37, 38, 39, 40, 41,
        42, 42, 34, 34,
        43, 44, 45, 46, 47, 48, 49, 50,
    }
    h.gauge_tiles = all_hp:pick(gauge_order)
    h.gauge_first_tile = GAUGE_FIRST_TILE

    -- HP palettes (normal, heal, hurt/low -> remap border index 1 to slot 8, put white ink in index 1):
    local hp_pals: { Palette } = {
        hud.palette(rom, hp_at - 0x60),
        hud.palette(rom, hp_at - 0x40),
        hud.palette(rom, hp_at - 0x20),
    }
    local raw_gauge_pal = clone_palette(hp_pals[1])
    for _, p in hp_pals do
        p[9] = p[2]
        p[2] = p[7]
    end
    h.hp_palettes = hp_pals
    h.gauge_palette = raw_gauge_pal

    -- Remap HpBox map entries (0x217->+20, 0x218->+21, 0x219->+22, 0x21A->+23)
    local hp_box_addr = 0x0207_D12C - memory.core_base
    local hp_box_hex: { string } = {}
    for i = 0, 11 do
        local e = memory.core:u16(hp_box_addr + 2 * i)
        local t = band(e, 0x3FF)
        local nt = HUD_FIRST_TILE + (t - 0x217 + 20)
        local out = bor(band(e, 0xFC00), nt)
        table.insert(hp_box_hex, string.format("%02x%02x", band(out, 0xFF), rshift(out, 8)))
    end
    h.hp_box = gba.map(bytes.hex(table.concat(hp_box_hex)), 0, 12)

    -- Remap GaugeFrame map entries (0x21B..0x22A -> GAUGE_FIRST_TILE + gauge_index)
    local gf_addr = 0x0207_D194 - memory.core_base
    local gf_hex: { string } = {}
    for i = 0, 35 do
        local e = memory.core:u16(gf_addr + 2 * i)
        local t = band(e, 0x3FF)
        local nt = if t == 0x21B then GAUGE_FIRST_TILE else (GAUGE_FIRST_TILE + (t - 0x224 + 9))
        local out = bor(band(e, 0xFC00), nt)
        table.insert(gf_hex, string.format("%02x%02x", band(out, 0xFF), rshift(out, 8)))
    end
    h.gauge_frame = gba.map(bytes.hex(table.concat(gf_hex)), 0, 36)

    local obj_digit_pal = hud.palette(memory.core, 0x0209_5AA4 - memory.core_base)
    local enemy_digits = gba.tiles(memory.ui, obj_at, 0x40 * 10)
    h.enemy_digits = { enemy_digits, enemy_digits, enemy_digits }
    h.enemy_palette = obj_digit_pal
    h.icon_palette = hud.palette(rom, 0x022A_C214 - memory.battle_base)
    h.pause = pause(memory)
    local waiting, _, waiting_palette = banner_tiles(memory, 13)
    h.waiting = waiting:pick({ 0, 1, 2, 3, 8, 9, 10, 11, 4, 5, 6, 7, 12, 13, 14, 15 })
    h.waiting_palette = waiting_palette

    h.banner_digits = gba.join({
        enemy_digits,
        gba.tiles(bytes.hex(string.rep("00", 0x40)), 0, 0x40),
    })
    h.banner_palette = hud.palette(rom, 0x022A_A4B4 - memory.battle_base)
    h.warning = gba.join({
        gba.tiles(memory.ui, obj_at + 36 * 0x20, 4 * 0x20),
        gba.tiles(memory.ui, obj_at + 42 * 0x20, 4 * 0x20),
    })
    h.warning_palette = hud.palette(memory.ui, 0)

    local box_pal = hud.palette(memory.core, 0x020A_DDA4 - memory.core_base)
    local full_box = build_chatbox_map()
    local box_steps = { full_box, full_box, full_box, full_box }
    h.chatbox = {
        tiles = gba.tiles(memory.core, 0x020A_DC84 - memory.core_base, 0x120),
        palette = box_pal,
        boxes = { box_steps, box_steps },
        arrow = arrow_frames(),
        text_palette = box_pal,
    }

    lettering(h, memory, names)
    h.texts = hud.texts(h.font_chars :: { string })
    local banners: { BannerLayout } = {}
    for _, index in BANNER_ROM_MAP do
        table.insert(banners, if index == DRAW then draw_banner() else banner(memory, index))
    end
    h.banners = banners

    h.layout = {
        pause = { 100, 72 },
        navi_hp_dy = -50,
        font_outlined = true,
        banner_style = "chunky-12",
        chatbox_text = { 0x33, 0x6C },
        chatbox_arrows = { { 0xE0, 0x90 }, { 0xE0, 0x90 } },
        pa_countdown_y = 32,
        telop = {
            places = { { 0, 24 }, { 120, 24 } },
            glyphs = gba.join({
                damage_digits,
                row_str_to_4bpp(GLYPH_PLUS_HEX),
                row_str_to_4bpp(GLYPH_TIMES_HEX),
                two_glyph,
            }),
            palette = clone_palette(hp_pals[1]),
        },
    }

    return h
end

return hud
