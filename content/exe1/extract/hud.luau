--!strict
-- EXE1 Battle HUD & lettering graphics (`AREE` US / `AREJ` JP):
--   - `HpTiles` (0x080155EC / 0x08015570): 71 tiles -> VRAM 0x06008020 (`first_tile = 0x201`)
--   - `HpBox` (0x08015618 / 0x0801559C): 6x2 map; `GaugeFrame` (0x080157B4 / 0x08015738): 18x2 map
--   - `HudObjTiles` (0x08005A10 / 0x08005A00): 48 OBJ tiles (`0..9` digits at 0..19)
--   - `HudBanners` (0..6): 7 banners (`0x0801799C..` US / `0x08017910..` JP)
--   - `DialogueFont` (0x08013984 / 0x08013908): 512 x 8x16 glyphs (`{1=bg, 2=shadow, 3=fg}`)
--   - `ChatboxTiles` + `ChatboxArrowFrames` (`0x08013968`, `0x08014B70`)

local place = require("@exelib/extract/place")
local draw_banner: () -> BannerLayout = require("@exelib/extract/draw")
local colors = require("@exelib/extract/colors")
local glyphs = require("@exelib/extract/glyphs")

local band, bor, lshift, rshift = bit32.band, bit32.bor, bit32.lshift, bit32.rshift
local at = place.at
local pointer_in_each, stated = place.pointer_in_each, place.stated

local hud = {}

hud.DIALOGUE_FONT = pointer_in_each({ 0x0801_3984, 0x0801_3908 })
local DIALOGUE_FONT_GLYPHS = 0x200
local FONT_NIBBLE_MAP: { [number]: number } = { [1] = 0, [3] = 1 }
local TEXT_NIBBLE_MAP: { [number]: number } = { [1] = 0, [2] = 3, [3] = 6 }

hud.CHIPS = pointer_in_each({ 0x0800_7D6C, 0x0800_7D38 })
hud.CHIP_STRIDE = 0x1C
local ICON_BYTES = 0x80

local HP_TILES = pointer_in_each({ 0x0801_55EC, 0x0801_5570 })
local HP_PAL_NORMAL = pointer_in_each({ 0x0801_55F8, 0x0801_557C })
local HP_PAL_LOW = pointer_in_each({ 0x0801_5604, 0x0801_5588 })
local HP_PAL_HURT = pointer_in_each({ 0x0801_560C, 0x0801_5590 })
local HP_BOX = pointer_in_each({ 0x0801_5618, 0x0801_559C })
local GAUGE_FRAME = pointer_in_each({ 0x0801_57B4, 0x0801_5738 })
hud.HUD_OBJ_TILES = pointer_in_each({ 0x0800_5A10, 0x0800_5A00 })
local HUD_OBJ_TILES = hud.HUD_OBJ_TILES
local HUD_OBJ_DIGIT_PAL = pointer_in_each({ 0x0801_5EA4, 0x0801_5E28 }) -- FRAME_PAL: #282828 outline (idx 3) + cream/white digits (idx 1,5,6)
local BATTLE_ICON_PAL = pointer_in_each({ 0x0801_5ED4, 0x0801_5E58 }) -- OBJ pal 11 (0x02004B20): index 3 = #000000 black outer border
local CUSTOM_OBJ_PAL12 = pointer_in_each({ 0x0801_5EC8, 0x0801_5E4C })
local WARNING_PAL = pointer_in_each({ 0x0809_9E48, 0x0809_9B7C }) -- Dim1A_Gauge OBJ pal 13 (0x086414D4 US / 0x0863F51C JP)
local DIALOGUE_FONT_PAL = pointer_in_each({ 0x0801_A204, 0x0801_A120 })
local CHATBOX_TILES = pointer_in_each({ 0x0801_3968, 0x0801_38EC })
local CHATBOX_ARROW = pointer_in_each({ 0x0801_4B70, 0x0801_4AF4 })

local BANNER_PALETTE0 = pointer_in_each({ 0x0801_79A4, 0x0801_7918 })
local BANNER_PALETTE1 = pointer_in_each({ 0x0801_7A74, 0x0801_79E8 })
local BANNER_PTRS: { { place: Place, tiles: number, pal1: boolean } } = {
    { place = pointer_in_each({ 0x0801_799C, 0x0801_7910 }), tiles = 16, pal1 = false }, -- 0: BATTLE START
    { place = pointer_in_each({ 0x0801_79CC, 0x0801_7940 }), tiles = 16, pal1 = false }, -- 1: ADVANCE!
    { place = pointer_in_each({ 0x0801_79AC, 0x0801_7920 }), tiles = 16, pal1 = false }, -- 2: ENEMY DELETED
    { place = pointer_in_each({ 0x0801_79BC, 0x0801_7930 }), tiles = 16, pal1 = false }, -- 3: MEGAMAN DELETED
    { place = pointer_in_each({ 0x0801_7A5C, 0x0801_79D0 }), tiles = 16, pal1 = false }, -- 4: MAX MODE
    { place = pointer_in_each({ 0x0801_7A6C, 0x0801_79E0 }), tiles = 8, pal1 = true }, -- 5: BUSY
    { place = pointer_in_each({ 0x0801_7A7C, 0x0801_79F0 }), tiles = 8, pal1 = true }, -- 6: OK!
}

-- Map assets.toml banner slots (0..13 -> indices 1..14) onto the 7 ROM banners:
local DRAW = -1
local BANNER_ROM_MAP = { 0, 1, 2, 3, 4, 5, 6, DRAW, 0, 0, 4, 2, 3, 4 }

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
    local n = math.min(math.max(#cell + #dialogue, 0xA0), DIALOGUE_FONT_GLYPHS)
    return remap_tiles(rom, at(rom, hud.DIALOGUE_FONT), 0x40 * n, FONT_NIBBLE_MAP), glyphs.chars(cell, dialogue, n)
end

function hud.dialogue_font(rom: Rom, cell: { string }, dialogue: { string }): DialogueFont
    local n = math.min(math.max(#cell + #dialogue, 0xA0), DIALOGUE_FONT_GLYPHS)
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

function hud.chip_ids(names: AssetNames): { number }
    local ids: { number } = {}
    for id in (names.chips or {}) do
        table.insert(ids, id)
    end
    table.sort(ids)
    return ids
end

-- Reorder EXE1's 4x2 (32x16) GBA OAM banner blocks into stacked 8x16 glyph columns:
function hud.banner(rom: Rom, id: number): BannerLayout
    local rom_idx = BANNER_ROM_MAP[id + 1] or 0
    if rom_idx == DRAW then
        return draw_banner()
    end
    local spec = BANNER_PTRS[rom_idx + 1]
    local raw = gba.tiles(rom, at(rom, spec.place), spec.tiles * 2 * 0x20)
    local order: { number } = {}
    for block = 0, (spec.tiles // 4) - 1 do
        local base = block * 8
        for c = 0, 3 do
            table.insert(order, base + c)
            table.insert(order, base + 4 + c)
        end
    end
    -- AREE 0x08017B80..0x08017BFC: normal double-size 32x16 OAM banners sit at
    -- OAM_Y=0x38 -> y=64 (0x40); ADVANCE! (slot 3) sits at OAM_X=0x04/OAM_Y=0x10 -> (20, 24).
    local x = if rom_idx == 1 then 20 else math.max(0, 120 - spec.tiles * 4)
    local y = if rom_idx == 1 then 24 else 64
    return { x = x, y = y, kind = 0, glyphs = raw:pick(order), number_at = nil }
end

function hud.waiting(rom: Rom): (Tiles, Palette)
    local spec = BANNER_PTRS[6] -- BUSY (two 4x2 OAM blocks -> row-major 8x2 grid)
    local pal = hud.palette(rom, at(rom, BANNER_PALETTE1))
    local raw = gba.tiles(rom, at(rom, spec.place), spec.tiles * 2 * 0x20)
    local order = { 0, 1, 2, 3, 8, 9, 10, 11, 4, 5, 6, 7, 12, 13, 14, 15 }
    return raw:pick(order), pal
end

function hud.pause(rom: Rom): Tiles
    local font_at = at(rom, hud.DIALOGUE_FONT)
    local parts: { Tiles } = {}
    for _, g in PAUSE_GLYPHS do
        table.insert(parts, remap_tiles(rom, font_at + 0x40 * g, 0x40, TEXT_NIBBLE_MAP))
    end
    return gba.join(parts)
end

local function chip_icons(rom: Rom, names: AssetNames): { { key: string, tiles: Tiles? } }
    local keys = names.chips or {}
    local chips_base = at(rom, hud.CHIPS)
    local out: { { key: string, tiles: Tiles? } } = {}
    for _, id in hud.chip_ids(names) do
        local p = rom:u32(chips_base + hud.CHIP_STRIDE * id + 0x10)
        local icon: Tiles? = if rom:holds(p) then gba.tiles(rom, p, ICON_BYTES) else nil
        table.insert(out, { key = keys[id] :: string, tiles = icon })
    end
    return out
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

function hud.hud(set: Set, names: AssetNames): Hud
    local rom = set.AREE
    local h: Hud = {}
    h.chip_icons = chip_icons(rom, names)

    local hp_at = at(rom, HP_TILES)
    local obj_at = at(rom, HUD_OBJ_TILES)
    -- Remap nibble 1 -> 8 (unused in HpTiles 0..70) so index 1 becomes white text ink (`HpPalNormal[7]`).
    -- Authentic EXE1 battle chip damage digits live at `HpTiles[51..70]` (nibbles `{0, 2, 6, 14, 15}`: dark outline,
    -- orange/gold gradient, white center shine) in `HpPalNormal` — no remapping needed.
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
        hud.palette(rom, at(rom, HP_PAL_NORMAL)),
        hud.palette(rom, at(rom, HP_PAL_HURT)),
        hud.palette(rom, at(rom, HP_PAL_LOW)),
    }
    local raw_gauge_pal = clone_palette(hp_pals[1])
    for _, p in hp_pals do
        p[9] = p[2]
        p[2] = p[7]
    end
    h.hp_palettes = hp_pals
    h.gauge_palette = raw_gauge_pal

    -- Remap HpBox map entries (0x217->+20, 0x218->+21, 0x219->+22, 0x21A->+23)
    local hp_box_addr = at(rom, HP_BOX)
    local hp_box_hex: { string } = {}
    for i = 0, 11 do
        local e = rom:u16(hp_box_addr + 2 * i)
        local t = band(e, 0x3FF)
        local nt = HUD_FIRST_TILE + (t - 0x217 + 20)
        local out = bor(band(e, 0xFC00), nt)
        table.insert(hp_box_hex, string.format("%02x%02x", band(out, 0xFF), rshift(out, 8)))
    end
    h.hp_box = gba.map(bytes.hex(table.concat(hp_box_hex)), 0, 12)

    -- Remap GaugeFrame map entries (0x21B..0x22A -> GAUGE_FIRST_TILE + gauge_index)
    local gf_addr = at(rom, GAUGE_FRAME)
    local gf_hex: { string } = {}
    for i = 0, 35 do
        local e = rom:u16(gf_addr + 2 * i)
        local t = band(e, 0x3FF)
        local nt = if t == 0x21B then GAUGE_FIRST_TILE else (GAUGE_FIRST_TILE + (t - 0x224 + 9))
        local out = bor(band(e, 0xFC00), nt)
        table.insert(gf_hex, string.format("%02x%02x", band(out, 0xFF), rshift(out, 8)))
    end
    h.gauge_frame = gba.map(bytes.hex(table.concat(gf_hex)), 0, 36)

    local obj_digit_pal = hud.palette(rom, at(rom, HUD_OBJ_DIGIT_PAL))
    local enemy_digits = gba.tiles(rom, obj_at, 0x40 * 10)
    h.enemy_digits = { enemy_digits, enemy_digits, enemy_digits }
    h.enemy_palette = obj_digit_pal
    h.icon_palette = hud.palette(rom, at(rom, BATTLE_ICON_PAL))
    h.pause = hud.pause(rom)
    h.waiting, h.waiting_palette = hud.waiting(rom)

    h.banner_digits = gba.join({
        enemy_digits,
        gba.tiles(bytes.hex(string.rep("00", 0x40)), 0, 0x40),
    })
    h.banner_palette = hud.palette(rom, at(rom, BANNER_PALETTE0))
    -- SloFstGauge_Banner (0x08007250): frame 0 = tiles 36..39 (0x3B4..0x3B7), frame 1 = tiles 42..45 (0x3BA..0x3BD), pal 13.
    h.warning = gba.join({
        gba.tiles(rom, obj_at + 36 * 0x20, 4 * 0x20),
        gba.tiles(rom, obj_at + 42 * 0x20, 4 * 0x20),
    })
    h.warning_palette = hud.palette(rom, at(rom, WARNING_PAL))

    local box_pal = hud.palette(rom, at(rom, DIALOGUE_FONT_PAL))
    local full_box = build_chatbox_map()
    local box_steps = { full_box, full_box, full_box, full_box }
    h.chatbox = {
        tiles = gba.tiles(rom, at(rom, CHATBOX_TILES), 0x120),
        palette = box_pal,
        boxes = { box_steps, box_steps },
        arrow = gba.tiles(rom, at(rom, CHATBOX_ARROW), 3 * 0x80),
        text_palette = box_pal,
    }

    local cell, dialogue = names.glyphs or {}, names.dialogue_glyphs or {}
    h.font, h.font_chars = hud.font(rom, cell, dialogue)
    h.dialogue_font = hud.dialogue_font(rom, cell, dialogue)
    h.texts = hud.texts(h.font_chars :: { string })
    local banners: { BannerLayout } = {}
    for id = 0, #BANNER_ROM_MAP - 1 do
        table.insert(banners, hud.banner(rom, id))
    end
    h.banners = banners

    h.layout = {
        pause = { 100, 72 },
        -- AREE 0x08017D58 / AREJ 0x08017CCC: two non-affine 32x16 OBJs.
        waiting = { 148, 64 },
        navi_hp_dy = -50,
        font_outlined = true,
        banner_style = "wide-12",
        chatbox_text = { 0x33, 0x6C },
        chatbox_arrows = { { 0xE0, 0x90 }, { 0xE0, 0x90 } },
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
