--!strict
-- Battle HUD graphics, fonts, banners, and chip icons from `BR4J`.

local colors = require("@exelib/extract/colors")
local texts = require("@exelib/extract/texts")
local glyphs = require("@exelib/extract/glyphs")
local navis = require("./navis")

local band, btest, rshift = bit32.band, bit32.btest, bit32.rshift

local hud = {}

-- ---- Fonts and text lines ---------------------------------------------------

local FONT_PTR = 0x0801_58A4
local FONT_GLYPHS = 0x1A0
local DIALOGUE_FONT_PTR = 0x0803_AF84
local DIALOGUE_ADVANCES_PTR = 0x0804_F9EC
local DIALOGUE_GLYPHS = 0x1C0
local TEXTS_PTR = 0x0801_5F3C
local TEXT_END = 0xE5

-- ---- HUD blocks (BR4J load list 0x080168B0..) -------------------------------

local ENEMY_PALETTE_PTR = 0x0801_68B0
local HUD_TILES_PTR = 0x0801_68BC
local HUD_FIRST_TILE = 0x120
local HUD_PALETTES_PTR = 0x0801_68C8
local TIMES_GLYPH_PTR = 0x0801_68D4
local TWO_GLYPH_PTR = 0x0801_68E0
local ICON_PALETTE_PTR = 0x0801_68F8
local HIDDEN_ICON_PTR = 0x0801_6910

local ENEMY_DIGITS_FIRST_PTR = 0x0801_5AA4
local GAUGE_TILES_PTR = 0x0801_7850
-- BR4J 0x0801780E loads two consecutive blocks at tile 0x18C and 0x1A8.
local GAUGE_BYTES = 0x380 + 0x180
local GAUGE_FIRST_TILE = 0x18C
-- 0x08016E44 selects the second frame (flag 0x1E30 clear), with four marks.
local GAUGE_FRAME_PTR = 0x0801_6E78
local GAUGE_LEVEL_PALETTES_PTR = 0x0801_623C
local HP_BOX_PTR = 0x0801_6E1C

local FACES_PTR = 0x0801_571C
local COUNTS_PTR = 0x0801_577C
local FACE_PALETTES_PTR = 0x0801_5730
local OWN_FACES = 5
local COUNT_MAX = 5
local SPRITE_LIST_PTR = 0x0800_21FC
local PORTRAITS_CATEGORY = 0x20

local PART_SIZES: { { { number } } } = {
    { { 8, 8 }, { 16, 16 }, { 32, 32 }, { 64, 64 } },
    { { 16, 8 }, { 32, 8 }, { 32, 16 }, { 64, 32 } },
    { { 8, 16 }, { 8, 32 }, { 16, 32 }, { 32, 64 } },
}

-- Vertical top of the 14px face window inside each 40x48 Tactics portrait (`0x08021AAC`),
-- indexed by BR4J navi ID (`0..=22`, including unused slots 13 and 14 so `NAVI_MUGSHOTS + id`
-- aligns directly with original navi IDs despite the gap at 13/14).
local PORTRAIT_MUGSHOT_Y: { [number]: number } = {
    [0] = 14,
    [1] = 14,
    [2] = 9,
    [3] = 20,
    [4] = 13,
    [5] = 13,
    [6] = 13,
    [7] = 16,
    [8] = 20,
    [9] = 18,
    [10] = 13,
    [11] = 17,
    [12] = 9,
    [13] = 14,
    [14] = 14,
    [15] = 19,
    [16] = 16,
    [17] = 16,
    [18] = 20,
    [19] = 16,
    [20] = 16,
    [21] = 16,
    [22] = 14,
}

local PAUSE_PTR = 0x0801_7694
-- Real Operation waits on the tactics exchange (BR4J 0x080204A4).
-- 0x08017B18 loads the 10x2 BG tiles for サクセンヘンコウ中…
local WAITING_PTR = 0x0801_7B18
local WAITING_BYTES = 0x280

local BANNERS_PTR = 0x0801_71F8
local BANNER_DIGITS_PTR = 0x0801_7200
local BANNER_PALETTE_PTR = 0x0801_7208
local BANNER_COUNT = 57
local JUDGE_BANNER = 0x28 // 4
local JUDGE_KIND = 4

local WARNING_PTR = 0x080A_D0A8
local WARNING_PALETTE_PTR = 0x0801_F790

local PAUSE_AT = { 100, 64 }
local HP_NUMBER_PRIORITY = 1
local HUD_PRIORITY = 0
local MESSAGE_AT = { 8, 2, 14 }

local TELOP_PLACES = { { 0, 32 }, { 120, 32 } }
local TELOP_DIGITS_PTR = 0x0801_7608
local TELOP_PALETTE_PTR = 0x0801_7624
local TELOP_TILES: TelopTiles = {
    banner = 0x360,
    names = { 0x360, 0x384 },
    signs = 0x380,
    pause_loads_banner_palette = true,
}

-- Chatbox (BR4J 0x0804FC24 load list & 0x0804FAF4 boxes table).
local CHATBOX_TILES_PTR = 0x0804_FC24
local CHATBOX_TILE_COUNT = 26
local CHATBOX_FIRST_TILE = 0x2A0
local CHATBOX_PAL_PTR = 0x0804_FC30
local CHATBOX_TEXT_PAL_PTR = 0x0804_FC38
local CHATBOX_BOXES_PTR = 0x0804_FAF4
local CHATBOX_ARROW_PTR = 0x0804_FCD0
local CHATBOX_TEXT_JA = { 0x33, 0x6C }
local CHATBOX_ARROW_AT = { 0xE2, 0x8D }

-- Tactics screen (BR4J 0x0801FC8C..0x08021900).
local TACTICS_WINDOW_TILES_ADDR = 0x0872_4F30
local TACTICS_WINDOW_TILES_BYTES = 0x9C0
local TACTICS_WINDOW_FIRST_TILE = 1
local TACTICS_HEADER_MAP_ADDR = 0x0872_58F0
local TACTICS_TARGET_MAP_ADDR = 0x0872_5914
local TACTICS_DISTANCE_MAP_ADDR = 0x0872_5B78
local TACTICS_CHIP_CARD_TILES_ADDR = 0x0872_4AFC
local TACTICS_CHIP_CARD_TILES_BYTES = 0x280
local TACTICS_CHIP_CARD_FIRST_TILE = 0xC0
local TACTICS_CHIP_CARD_MAP_ADDR = 0x0872_4DDC
local TACTICS_CHIP_CARD_PALS_ADDR = 0x0872_4D7C
local TACTICS_WINDOW_PAL_ADDR = 0x0872_473C
local TACTICS_OBJ_PAL_ADDR = 0x0872_475C
local TACTICS_DISTANCE_CURSOR_ADDR = 0x0872_36FC
local TACTICS_TARGET_CURSOR_ADDR = 0x0872_387C
local TACTICS_CHIP_ARROW_ADDR = 0x0872_39FC
local TACTICS_RETICLE_ADDR = 0x0872_3AFC
local TACTICS_SCROLL_ARROWS_ADDR = 0x0872_3C7C

-- Chip table (0x0801AF0C, literal at 0x0801A8A0, 0x2C bytes per record).
hud.CHIPS_PTR = 0x0801_A8A0
local ICON_BYTES = 0x80

function hud.palette(rom: Rom, a: number): Palette
    return colors.masked(gba.palette(rom, a))
end

function hud.chip_ids(names: AssetNames): { number }
    local ids: { number } = {}
    for id in (names.chips or {}) do
        table.insert(ids, id)
    end
    table.sort(ids)
    return ids
end

local function banner(rom: Rom, id: number): BannerLayout
    local p = rom:u32(rom:u32(BANNERS_PTR) + 4 * id)
    local xy = rom:u16(p)
    local kind = if id == JUDGE_BANNER then JUDGE_KIND else rom:u8(p + 2)
    local gs: { Tiles } = {}
    for g = 0, 19 do
        table.insert(gs, gba.tiles(rom, rom:u32(p + 4 + 4 * g), 0x40))
    end
    local number_at: { number }? = nil
    if kind == 1 then
        local n = rom:u16(p + 4 + 4 * 20)
        number_at = { band(n, 0xFF), rshift(n, 8) }
    end
    return { x = band(xy, 0xFF), y = rshift(xy, 8), kind = kind, glyphs = gba.join(gs), number_at = number_at }
end

local function banner_digits(rom: Rom): Tiles
    local table_at = rom:u32(BANNER_DIGITS_PTR)
    local gs: { Tiles } = {}
    for d = 0, 10 do
        table.insert(gs, gba.tiles(rom, rom:u32(table_at + 4 * d), 0x40))
    end
    return gba.join(gs)
end

local function mugshots(rom: Rom): ({ { any } }, { Tiles })
    local faces: { { any } } = {}
    local boxes: { Tiles } = {}
    local faces_base = rom:u32(FACES_PTR)
    local pal_base = rom:u32(FACE_PALETTES_PTR)
    for picture = 0, OWN_FACES - 1 do
        local pal = hud.palette(rom, pal_base + 0x20 * picture)
        local a = faces_base + 0x180 * picture
        local face_entry: { any } = { gba.tiles(rom, a, 0x100), pal }
        table.insert(faces, face_entry)
        table.insert(boxes, gba.tiles(rom, a + 0x100, 0x80))
    end
    return faces, boxes
end

local function to_i8(b: number): number
    return if b >= 128 then b - 256 else b
end

-- Build a 32x16 (4x2 tile) mugshot from a BR4J Tactics portrait archive (`cat 0x20`), framed
-- identically to MegaMan's native 32x16 emotion face (`0x0872249C`: 2px transparent left pad,
-- 1px border on left/top/bottom using the portrait's own border color, 29x14 face interior).
local function portrait_mugshot(rom: Rom, portraits_table: number, navi_id: number): { tiles: Tiles, palettes: { Palette } }
    local pid = rom:u8(navis.PORTRAITS_TABLE + navi_id)
    local archive = sprite.archive(rom, rom:u32(portraits_table + 4 * pid))
    if archive == nil then
        error(string.format("BR4J portrait 20-%02x (navi %d) archive is missing", pid, navi_id), 0)
    end
    local base = 4
    local f = base + archive:u32(base)
    local tiles_data = base + archive:u32(f) + 4
    local pal_data = base + archive:u32(f + 4) + 4
    local mini = base + archive:u32(f + 8)
    local oam_table = base + archive:u32(f + 12)
    local pal = colors.masked(gba.palette(archive, pal_data))

    local list_index = archive:u8(mini + archive:u32(mini))
    local p = oam_table + archive:u32(oam_table + 4 * list_index)
    local parts: { { tile: number, x: number, y: number, w: number, h: number, hf: boolean, vf: boolean } } = {}
    while archive:u8(p) ~= 0xFF and #parts < 128 do
        local tile = archive:u8(p)
        local x = to_i8(archive:u8(p + 1))
        local y = to_i8(archive:u8(p + 2))
        local b3 = archive:u8(p + 3)
        local b4 = archive:u8(p + 4)
        local shape = math.min(band(b4, 3), 2)
        local sz = PART_SIZES[shape + 1][band(b3, 3) + 1]
        table.insert(parts, {
            tile = tile,
            x = x,
            y = y,
            w = sz[1],
            h = sz[2],
            hf = btest(b3, 0x40),
            vf = btest(b3, 0x80),
        })
        p += 5
    end

    local canvas: { number } = table.create(40 * 48, 0)
    for idx = #parts, 1, -1 do
        local part = parts[idx]
        local tpr = part.w // 8
        for py = 0, part.h - 1 do
            local ty = if part.vf then part.h - 1 - py else py
            local cy = part.y + 24 + py
            if cy >= 0 and cy < 48 then
                local row_base = cy * 40
                local tile_row = (ty // 8) * tpr
                local tile_y_off = (ty % 8) * 4
                for px = 0, part.w - 1 do
                    local cx = part.x + 20 + px
                    if cx >= 0 and cx < 40 then
                        local tx = if part.hf then part.w - 1 - px else px
                        local ti = part.tile + tile_row + (tx // 8)
                        local b = archive:u8(tiles_data + ti * 32 + tile_y_off + (tx % 8) // 2)
                        local c = if tx % 2 == 0 then band(b, 0xF) else rshift(b, 4)
                        if c ~= 0 then
                            canvas[row_base + cx + 1] = c
                        end
                    end
                end
            end
        end
    end

    local border = canvas[1]
    if border == 0 then
        border = 1
    end
    local y0 = PORTRAIT_MUGSHOT_Y[navi_id] or 14
    local function sample(x: number, y: number): number
        if x < 2 then
            return 0
        end
        if x == 2 or y == 0 or y == 15 then
            return border
        end
        return canvas[(y0 + y - 1) * 40 + (5 + x - 3) + 1]
    end

    local hex_bytes: { string } = {}
    local out_i = 1
    for ti = 0, 7 do
        local tx0 = (ti % 4) * 8
        local ty0 = (ti // 4) * 8
        for py = 0, 7 do
            local y = ty0 + py
            for px = 0, 6, 2 do
                local lo = sample(tx0 + px, y)
                local hi = sample(tx0 + px + 1, y)
                hex_bytes[out_i] = string.format("%02x", lo + hi * 16)
                out_i += 1
            end
        end
    end
    local tiles = gba.tiles(bytes.hex(table.concat(hex_bytes)), 0, 0x100)
    return { tiles = tiles, palettes = { pal, pal } }
end

-- All 23 navi mugshot slots (`NAVI_MUGSHOTS + id`, 0x80..=0x96), keeping the original BR4J ID
-- positions even across the unused 13/14 gap so `assets.toml` can map each playable navi to
-- `0x80 + id` directly.
local function navi_mugshots(rom: Rom): { { tiles: Tiles, palettes: { Palette } } }
    local out: { { tiles: Tiles, palettes: { Palette } } } = {}
    local portraits_table = rom:u32(rom:u32(SPRITE_LIST_PTR) + PORTRAITS_CATEGORY)
    local mm_tiles = gba.tiles(rom, rom:u32(FACES_PTR), 0x100)
    local mm_pal = hud.palette(rom, rom:u32(FACE_PALETTES_PTR))
    table.insert(out, { tiles = mm_tiles, palettes = { mm_pal, mm_pal } })
    for id = 1, navis.COUNT - 1 do
        table.insert(out, portrait_mugshot(rom, portraits_table, id))
    end
    return out
end

local function telop(rom: Rom): TelopLook
    local gs: { Tiles } = {}
    local tbl = rom:u32(TELOP_DIGITS_PTR)
    for _, d in { 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11 } do
        table.insert(gs, gba.tiles(rom, rom:u32(tbl + 4 * d), 0x40))
    end
    table.insert(gs, gba.tiles(rom, rom:u32(TIMES_GLYPH_PTR), 0x40))
    table.insert(gs, gba.tiles(rom, rom:u32(TWO_GLYPH_PTR), 0x40))
    return {
        places = TELOP_PLACES,
        glyphs = gba.join(gs),
        palette = hud.palette(rom, rom:u32(TELOP_PALETTE_PTR)),
        tiles = TELOP_TILES,
    }
end

local function read_chatbox(rom: Rom): Chatbox
    local step_tbl = rom:u32(CHATBOX_BOXES_PTR)
    local steps: { Map } = {}
    for s = 0, 3 do
        table.insert(steps, gba.map(rom, rom:u32(step_tbl + 4 * s), 30 * 8, CHATBOX_FIRST_TILE))
    end
    return {
        tiles = gba.tiles(rom, rom:u32(CHATBOX_TILES_PTR), 0x20 * CHATBOX_TILE_COUNT),
        palette = hud.palette(rom, rom:u32(CHATBOX_PAL_PTR)),
        text_palette = hud.palette(rom, rom:u32(CHATBOX_TEXT_PAL_PTR)),
        boxes = { steps, steps },
        arrow = gba.tiles(rom, rom:u32(CHATBOX_ARROW_PTR), 3 * 0x80),
    }
end

local function read_tactics(rom: Rom, cell: { string }, dialogue: { string }): TacticsScreen
    local chip_card_palettes: { Palette } = {
        hud.palette(rom, TACTICS_CHIP_CARD_PALS_ADDR),
        hud.palette(rom, TACTICS_CHIP_CARD_PALS_ADDR + 0x20),
        hud.palette(rom, TACTICS_CHIP_CARD_PALS_ADDR + 0x40),
    }
    local palettes: Named<Palette> = {}
    for _, entry in navis.playable do
        table.insert(palettes, { name = entry.key :: string, value = hud.palette(rom, rom:u32(navis.WINDOW_PALETTES_TABLE + 4 * entry.id)) })
    end
    return {
        window_palettes = palettes,
        window_tiles = gba.tiles(rom, TACTICS_WINDOW_TILES_ADDR, TACTICS_WINDOW_TILES_BYTES),
        header_map = gba.map(rom, TACTICS_HEADER_MAP_ADDR, 18, TACTICS_WINDOW_FIRST_TILE),
        target_map = gba.map(rom, TACTICS_TARGET_MAP_ADDR, 18 * 16, TACTICS_WINDOW_FIRST_TILE),
        distance_map = gba.map(rom, TACTICS_DISTANCE_MAP_ADDR, 18 * 16, TACTICS_WINDOW_FIRST_TILE),
        chip_card_font = font.dialogue_tiled(rom, rom:u32(0x0802_1654), DIALOGUE_GLYPHS, 8, glyphs.chars(cell, dialogue, DIALOGUE_GLYPHS)),
        chip_card_tiles = gba.tiles(rom, TACTICS_CHIP_CARD_TILES_ADDR, TACTICS_CHIP_CARD_TILES_BYTES),
        chip_card_map = gba.map(rom, TACTICS_CHIP_CARD_MAP_ADDR, 10 * 17, TACTICS_CHIP_CARD_FIRST_TILE),
        chip_card_palettes = chip_card_palettes,
        window_palette = hud.palette(rom, TACTICS_WINDOW_PAL_ADDR),
        obj_palette = hud.palette(rom, TACTICS_OBJ_PAL_ADDR),
        distance_cursor = gba.tiles(rom, TACTICS_DISTANCE_CURSOR_ADDR, 3 * 0x80),
        target_cursor = gba.tiles(rom, TACTICS_TARGET_CURSOR_ADDR, 3 * 0x80),
        chip_arrow = gba.tiles(rom, TACTICS_CHIP_ARROW_ADDR, 2 * 0x80),
        reticle = gba.tiles(rom, TACTICS_RETICLE_ADDR, 0x80),
        scroll_arrows = gba.tiles(rom, TACTICS_SCROLL_ARROWS_ADDR, 2 * 0x20),
    }
end

local function chip_icons(rom: Rom, names: AssetNames): { { key: string, tiles: Tiles? } }
    local keys = names.chips or {}
    local chips_at = rom:u32(hud.CHIPS_PTR)
    local out: { { key: string, tiles: Tiles? } } = {}
    for _, id in hud.chip_ids(names) do
        local p = rom:u32(chips_at + 0x2C * id + 0x20)
        local icon: Tiles? = if rom:holds(p) then gba.tiles(rom, p, ICON_BYTES) else nil
        local entry: { key: string, tiles: Tiles? } = { key = keys[id], tiles = icon }
        table.insert(out, entry)
    end
    return out
end

function hud.hud(rom: Rom, names: AssetNames): Hud
    local cell, dialogue = names.glyphs or {}, names.dialogue_glyphs or {}
    local n_font = math.min(#cell + #dialogue, FONT_GLYPHS)
    local hud_tiles = gba.join({
        gba.tiles(rom, rom:u32(HUD_TILES_PTR), 0x640),
        gba.tiles(rom, rom:u32(TIMES_GLYPH_PTR), 0x40),
        gba.tiles(rom, rom:u32(TWO_GLYPH_PTR), 0x40),
    })
    -- BR4J 0x08015834 copies three tiles and clears the fourth for each 32x8 object.
    local blank = gba.tiles(rom, rom:u32(0x0801_58A4), 0x20)
    local amounts = rom:u32(0x0801_5890)
    local pause = gba.tiles(rom, rom:u32(PAUSE_PTR), 0x140):pick({ 0, 4, 1, 5, 2, 6, 3, 7, 8, 9 })
    local digits = gba.tiles(rom, rom:u32(ENEMY_DIGITS_FIRST_PTR), 0x40 * 10)
    local banner_palette = hud.palette(rom, rom:u32(BANNER_PALETTE_PTR))
    local hp_pal_base = rom:u32(HUD_PALETTES_PTR)
    local gauge_levels = rom:u32(GAUGE_LEVEL_PALETTES_PTR)
    local hp_palettes: { Palette } = {}
    for i = 0, 2 do
        table.insert(hp_palettes, hud.palette(rom, hp_pal_base + 0x20 * i))
    end
    local counts_base = rom:u32(COUNTS_PTR)
    local counts: { Tiles } = {}
    for c = 0, COUNT_MAX do
        table.insert(counts, gba.tiles(rom, counts_base + 0x80 * (COUNT_MAX - c), 0x80))
    end
    local banners: { BannerLayout } = {}
    for id = 0, BANNER_COUNT - 1 do
        table.insert(banners, banner(rom, id))
    end
    local first_control: number = data("compat/text.toml").first_control
    local faces, boxes = mugshots(rom)

    return {
        tiles = hud_tiles,
        first_tile = HUD_FIRST_TILE,
        gauge_tiles = gba.tiles(rom, rom:u32(GAUGE_TILES_PTR), GAUGE_BYTES),
        gauge_first_tile = GAUGE_FIRST_TILE,
        hp_palettes = hp_palettes,
        gauge_palette = hud.palette(rom, hp_pal_base),
        hp_box = gba.map(rom, rom:u32(HP_BOX_PTR), 12),
        gauge_frame = gba.map(rom, rom:u32(GAUGE_FRAME_PTR), 36),
        font = gba.tiles(rom, rom:u32(FONT_PTR), 0x40 * n_font),
        font_chars = glyphs.chars(cell, dialogue, n_font),
        dialogue_font = font.dialogue(
            rom,
            rom:u32(DIALOGUE_FONT_PTR),
            rom:u32(DIALOGUE_ADVANCES_PTR),
            DIALOGUE_GLYPHS,
            4,
            glyphs.chars(cell, dialogue, DIALOGUE_GLYPHS)
        ),
        texts = texts.lines(rom, rom:u32(TEXTS_PTR), TEXT_END, first_control),
        enemy_digits = { digits, digits, digits },
        enemy_palette = hud.palette(rom, rom:u32(ENEMY_PALETTE_PTR)),
        chip_icons = chip_icons(rom, names),
        hidden_icon = gba.tiles(rom, rom:u32(HIDDEN_ICON_PTR), 0x80),
        icon_palette = hud.palette(rom, rom:u32(ICON_PALETTE_PTR)),
        mugshots = faces,
        mugshot_boxes = boxes,
        navi_mugshots = navi_mugshots(rom),
        counts = counts,
        pause = pause,
        banners = banners,
        banner_digits = banner_digits(rom),
        banner_palette = banner_palette,
        waiting = gba.tiles(rom, rom:u32(WAITING_PTR), WAITING_BYTES),
        waiting_palette = banner_palette,
        warning = gba.tiles(rom, rom:u32(WARNING_PTR), 0x100),
        warning_palette = hud.palette(rom, rom:u32(WARNING_PALETTE_PTR)),
        chatbox = read_chatbox(rom),
        tactics = read_tactics(rom, cell, dialogue),
        -- BR4J 0x0801664E selects the second 0x280 bytes when short of gauge.
        -- 0x080164CC cycles three top frames and two mirrored end caps.
        real_op_bar = {
            -- BG palette 9 changes with the level. The frame stays on palette 13.
            gauge_palettes = {
                hud.palette(rom, gauge_levels),
                hud.palette(rom, gauge_levels + 0x20),
                hud.palette(rom, gauge_levels + 0x40),
            },
            frames = {
                gba.tiles(rom, rom:u32(0x0801_66CC), 0x500),
                gba.tiles(rom, rom:u32(0x0801_66D0), 0x500),
                gba.tiles(rom, rom:u32(0x0801_66D4), 0x500),
            },
            palette = hud.palette(rom, rom:u32(0x0801_7B5C)),
            font = gba.tiles(rom, rom:u32(0x0801_66FC), 0x40 * n_font),
            cursor_top = gba.tiles(rom, rom:u32(0x0801_6558), 3 * 0x100),
            cursor_sides = gba.tiles(rom, rom:u32(0x0801_6564), 2 * 0x40),
            cursor_palette = hud.palette(rom, rom:u32(0x0801_7AF0)),
            bonus_rows = gba.join({
                gba.tiles(rom, rom:u32(0x0801_5888), 0x60), blank,
                gba.tiles(rom, rom:u32(0x0801_588C), 0x60), blank,
                gba.tiles(rom, amounts, 0x60), blank,
                gba.tiles(rom, amounts + 0x60, 0x60), blank,
                gba.tiles(rom, amounts + 0xC0, 0x60), blank,
            }),
        },
        layout = {
            pause = PAUSE_AT,
            hp_number_priority = HP_NUMBER_PRIORITY,
            hud_priority = HUD_PRIORITY,
            message = MESSAGE_AT,
            judge_from_hold = true,
            banner_style = "sleek-14",
            chatbox_text = CHATBOX_TEXT_JA,
            chatbox_arrows = { CHATBOX_ARROW_AT, CHATBOX_ARROW_AT },
            telop = telop(rom),
        },
        language = "ja",
    }
end

return hud
