--!strict
-- EXE1's 15-slot (3x5) Custom Screen graphics (`AREE` 0x08015E90.. / `AREJ` 0x08015E14..).

local place = require("@exelib/extract/place")
local colors = require("@exelib/extract/colors")
local hud = require("./hud")

local band, bor, lshift, rshift = bit32.band, bit32.bor, bit32.lshift, bit32.rshift
local at = place.at
local pointer_in_each = place.pointer_in_each

local custom = {}

type Block = { place: Place, len: number }
type Details = { gfx: Place, palette: Place }

local WINDOW_MAP = pointer_in_each({ 0x0801_5EE8, 0x0801_5E6C })
local MAP_CELLS = 15 * 20
local WINDOW_TILES: Block = { place = pointer_in_each({ 0x0801_5E98, 0x0801_5E1C }), len = 0x4E0 } -- 39 tiles
local FRAME_PALETTES = pointer_in_each({ 0x0801_5EA4, 0x0801_5E28 })
local AUX_TILES: Block = { place = pointer_in_each({ 0x0801_5EB0, 0x0801_5E34 }), len = 0xA20 } -- 81 tiles
local ICON_PALETTE = pointer_in_each({ 0x0801_5EBC, 0x0801_5E40 }) -- BG13/14: active + grayed chip icon palettes
local CURSOR_PALETTE = pointer_in_each({ 0x0801_5EC8, 0x0801_5E4C }) -- OBJ pal: orange/red cursor corners (12..14)
local CUSTOM_CODES = pointer_in_each({ 0x0801_67C0, 0x0801_6744 }) -- 26 glyphs 'A'..'Z'
local EMPTY_ICON = pointer_in_each({ 0x0801_637C, 0x0801_6300 })
local ELEMENT_ICONS = pointer_in_each({ 0x0801_6790, 0x0801_6714 })
local CURSOR_TABLE = pointer_in_each({ 0x0801_6554, 0x0801_64D8 })
local PA_CYCLING_PAL = pointer_in_each({ 0x0801_74C0, 0x0801_7444 })
local PICTURE_BYTES = 0x700

custom.OK = {
    gfx = pointer_in_each({ 0x0801_606C, 0x0801_5FF0 }),
    palette = pointer_in_each({ 0x0801_6070, 0x0801_5FF4 }),
} :: Details
custom.OK_PICKED = {
    gfx = pointer_in_each({ 0x0801_6074, 0x0801_5FF8 }),
    palette = pointer_in_each({ 0x0801_6078, 0x0801_5FFC }),
} :: Details
custom.ADD_PICTURE = {
    gfx = pointer_in_each({ 0x0801_607C, 0x0801_6000 }),
    palette = pointer_in_each({ 0x0801_6080, 0x0801_6004 }),
} :: Details
custom.ADD_BUTTON = "add"

local FAMILY_TO_ROM_ELEMENT: { number } = { 2, 3, 1, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 }

local function signed_byte(n: number): number
    local b = band(n, 0xFF)
    return if b >= 0x80 then b - 0x100 else b
end

local function clone_palette(p: Palette): Palette
    local out: { number } = {}
    for i = 1, 16 do
        out[i] = p[i]
    end
    return out
end

local function remap_byte_hex(b: number, map: { [number]: number }): string
    local lo = band(b, 0x0F)
    local hi = rshift(b, 4)
    local nlo = map[lo] or lo
    local nhi = map[hi] or hi
    return string.format("%02x", bor(nlo, lshift(nhi, 4)))
end

local function remap_tiles(rom: Rom, addr: number, len: number, map: { [number]: number }): Tiles
    local hex_parts: { string } = {}
    for i = 0, len - 1 do
        table.insert(hex_parts, remap_byte_hex(rom:u8(addr + i), map))
    end
    return gba.tiles(bytes.hex(table.concat(hex_parts)), 0, len)
end

local function exe1_corners(rom: Rom, a: number): { { { any } } }
    local frames: { { { any } } } = {}
    for f = 0, 1 do
        local four: { { any } } = {}
        for k = 0, 3 do
            local w = rom:u32(a + 16 * f + 4 * k)
            local x = signed_byte(w)
            local y = signed_byte(rshift(w, 8))
            local hi = rshift(w, 16)
            table.insert(four, { y, x, band(hi, 0x1000) ~= 0, band(hi, 0x2000) ~= 0 } :: { any })
        end
        table.insert(frames, four)
    end
    return frames
end

local function palette(rom: Rom, a: number): Palette
    return colors.masked(gba.palette(rom, a))
end

function custom.tiles(rom: Rom, b: Block): Tiles
    return gba.tiles(rom, at(rom, b.place), b.len)
end

function custom.picture(rom: Rom, d: Details): Picture
    return {
        tiles = gba.tiles(rom, at(rom, d.gfx), PICTURE_BYTES),
        palette = palette(rom, at(rom, d.palette)),
    }
end

local function chip_art(rom: Rom, names: AssetNames): { ChipArt }
    local keys = names.chips or {}
    local chips_base = at(rom, hud.CHIPS)
    local out: { ChipArt } = {}
    for _, id in hud.chip_ids(names) do
        local record = chips_base + hud.CHIP_STRIDE * id
        local gfx, pal = rom:u32(record + 0x14), rom:u32(record + 0x18)
        local picture: Picture = if rom:holds(gfx)
            then {
                tiles = gba.tiles(rom, gfx, PICTURE_BYTES),
                palette = if rom:holds(pal) then palette(rom, pal) else nil,
            } :: Picture
            else {} :: Picture
        local art: ChipArt = { key = keys[id] :: string, picture = picture }
        table.insert(out, art)
    end
    return out
end

function custom.custom(set: Set, names: AssetNames): CustomScreen
    local rom = set.AREE
    local chip_arts = chip_art(rom, names)
    local cursor_tbl = at(rom, CURSOR_TABLE)
    local ok_corners = exe1_corners(rom, rom:u32(cursor_tbl + 4))
    local add_corners = exe1_corners(rom, rom:u32(cursor_tbl + 8))

    local raw_frame_pal = palette(rom, at(rom, FRAME_PALETTES))
    local aux_addr = at(rom, AUX_TILES.place)

    -- 39 window tiles (0x01..0x27) + 9 OK button tiles (AUX + 0x500 -> 0x28..0x30):
    local window_tiles = gba.join({
        custom.tiles(rom, WINDOW_TILES),
        gba.tiles(rom, aux_addr + 0x500, 0x120),
    })

    -- Picked column border cells (AUX + 0x480, 4 tiles = 0x80 B: 2 empty + 2 filled)
    local column_cells = gba.tiles(rom, aux_addr + 0x480, 0x80)

    -- ADD button (3x2 at col 11, row 17, palette 9): selectable (AUX+0x620) + unavail (AUX+0x6E0) + hidden fill
    local blank_dark = gba.tiles(rom, aux_addr + 62 * 0x20, 0x20)
    local add_tiles = gba.join({
        gba.tiles(rom, aux_addr + 0x620, 0x180),
        blank_dark, blank_dark, blank_dark, blank_dark, blank_dark, blank_dark,
    })
    local add_picture = custom.picture(rom, custom.ADD_PICTURE)
    local add_button: ButtonPictures = {
        width = 3,
        height = 2,
        tiles = add_tiles,
        sets = "other",
        hidden = 2,
        cursor = { x = 0x58 + 3, y = 0x8A + 3, corners = add_corners },
        palettes = { add_picture.palette :: Palette },
        picture = add_picture,
        place = { x = 11, y = 17, first_tile = 0xB0, palette = 9 },
    }

    -- EXE1 3x5 slot layout (15 slots of 2x2 icons, NO per-slot code rows):
    local window_patches: PatchList = {
        first_tile = 0x150,
        patches = {
            { x = 3, y = 10, width = 2, height = 2, palette = 9, by_column = false }, -- Element (4t, FRAME_PAL)
            { x = 6, y = 10, width = 3, height = 2, palette = 9, by_column = true }, -- Power digits (6t, FRAME_PAL)
            -- 15 dealt slots (rows y=13,15,17 x cols 1,3,5,7,9, 2x2 each = 60t):
            { x = 1, y = 13, width = 2, height = 2, palette = 9, by_column = false },
            { x = 3, y = 13, width = 2, height = 2, palette = 9, by_column = false },
            { x = 5, y = 13, width = 2, height = 2, palette = 9, by_column = false },
            { x = 7, y = 13, width = 2, height = 2, palette = 9, by_column = false },
            { x = 9, y = 13, width = 2, height = 2, palette = 9, by_column = false },
            { x = 1, y = 15, width = 2, height = 2, palette = 9, by_column = false },
            { x = 3, y = 15, width = 2, height = 2, palette = 9, by_column = false },
            { x = 5, y = 15, width = 2, height = 2, palette = 9, by_column = false },
            { x = 7, y = 15, width = 2, height = 2, palette = 9, by_column = false },
            { x = 9, y = 15, width = 2, height = 2, palette = 9, by_column = false },
            { x = 1, y = 17, width = 2, height = 2, palette = 9, by_column = false },
            { x = 3, y = 17, width = 2, height = 2, palette = 9, by_column = false },
            { x = 5, y = 17, width = 2, height = 2, palette = 9, by_column = false },
            { x = 7, y = 17, width = 2, height = 2, palette = 9, by_column = false },
            { x = 9, y = 17, width = 2, height = 2, palette = 9, by_column = false },
            -- 5 picked column icons (20t):
            { x = 12, y = 3, width = 2, height = 2, palette = 11, by_column = false },
            { x = 12, y = 5, width = 2, height = 2, palette = 11, by_column = false },
            { x = 12, y = 7, width = 2, height = 2, palette = 11, by_column = false },
            { x = 12, y = 9, width = 2, height = 2, palette = 11, by_column = false },
            { x = 12, y = 11, width = 2, height = 2, palette = 11, by_column = false },
            { x = 1, y = 10, width = 1, height = 2, palette = 9, by_column = true }, -- Chip code (2t, FRAME_PAL)
            { x = 1, y = 1, width = 8, height = 2, palette = 9, by_column = true }, -- Chip name (16t)
            { x = 1, y = 3, width = 8, height = 7, palette = 10, by_column = false }, -- Chip art (56t)
        },
    }

    -- Remap CustomWindowMap: subtract 0x27F (0x280..0x2A6 -> 0x01..0x27), set palette 9, stamp OK (0x28..0x30):
    local map_addr = at(rom, WINDOW_MAP)
    local map_hex: { string } = {}
    for cell = 0, MAP_CELLS - 1 do
        local col = cell % 15
        local row = cell // 15
        local v: number
        if col == 5 and (row == 10 or row == 11) then
            v = 0x9016 -- tile 0x295 (solid nibble 3 = #282828 dark charcoal spacer)
        elseif col >= 11 and col <= 13 and row >= 14 and row <= 16 then
            v = 0x9028 + 3 * (row - 14) + (col - 11)
        else
            local raw = rom:u16(map_addr + 2 * cell)
            local tile = band(raw, 0x3FF)
            local flips = band(raw, 0x0C00)
            local rel = if tile >= 0x280 then tile - 0x27F else tile
            v = bor(0x9000, flips, rel)
        end
        table.insert(map_hex, string.format("%02x%02x", band(v, 0xFF), rshift(v, 8)))
    end
    local window_map = gba.map(bytes.hex(table.concat(map_hex)), 0, MAP_CELLS)

    -- Active & grayed-out chip icon palettes (`BG13` + `BG14`, unmodified ROM palettes).
    -- Element icons, codes, and power digits live on `FRAME_PAL` (palette 9), matching the original ROM;
    -- `element_colors` mirrors `icon_pal[11..16]` so renderer slot-10..15 writes are a lossless no-op on chip icons.
    local icon_pal_addr = at(rom, ICON_PALETTE)
    local icon_pal = palette(rom, icon_pal_addr)
    local gray_pal = palette(rom, icon_pal_addr + 0x20)
    local icon_tail: { number } = { icon_pal[11], icon_pal[12], icon_pal[13], icon_pal[14], icon_pal[15], icon_pal[16] }

    local elem_icons: { Tiles } = {}
    local elem_colors: { { number } } = {}
    local elem_base = at(rom, ELEMENT_ICONS)
    -- Keep AREE's ring, but use AREJ's frameless slash instead of the AREE dot.
    -- Supply the frame explicitly: the twelve neutral families would otherwise
    -- make automatic frame detection treat the slash as part of every icon.
    local elem_frame = remap_tiles(rom, elem_base + 0x80, 0x80, { [4] = 3, [12] = 3 }) -- erase Elec
    local slash = remap_tiles(set.AREJ, at(set.AREJ, ELEMENT_ICONS), 0x80, { [3] = 0 })
    -- Keep index 10: the corner highlights and Wood's leaf vein share it.
    local clear_frame = { [2] = 0, [3] = 0, [15] = 0 }
    for _, rom_el in FAMILY_TO_ROM_ELEMENT do
        local symbol = if rom_el == 0 then slash else remap_tiles(rom, elem_base + 0x80 * rom_el, 0x80, clear_frame)
        table.insert(elem_icons, symbol)
        table.insert(elem_colors, icon_tail)
    end

    -- Power digits (`AUX + 0x1C0`, native `FRAME_PAL` nibbles) + blank fallback (`AUX + 0x440`):
    local digits_strip = gba.join({
        gba.tiles(rom, aux_addr + 0x1C0, 0x40 * 10),
        gba.tiles(rom, aux_addr + 0x440, 0x40),
    })

    -- Codes (26 letters 'A'..'Z' + blank for '*' and blank, native `FRAME_PAL` nibbles):
    local blank_code = gba.tiles(rom, aux_addr + 0x440, 0x40)
    local codes_strip = gba.join({
        gba.tiles(rom, at(rom, CUSTOM_CODES), 0x40 * 26),
        blank_code,
        blank_code,
    })

    -- Cursor (0 = chip slot, 3x 8x8 -> padded or kept) & OK/ADD corners:
    local slot_cursor_word_pal = palette(rom, at(rom, CURSOR_PALETTE))
    local emblem: WindowEmblem = {
        x = 12,
        y = 0,
        width = 2,
        height = 3,
        first_tile = 0,
        tiles = custom.tiles(rom, AUX_TILES),
        frames = {
            gba.map(bytes.hex("3f9040904190429043904490"), 0, 6),
            gba.map(bytes.hex("459046904790489049904a90"), 0, 6),
            gba.map(bytes.hex("4b904c904d904e904f905090"), 0, 6),
        },
        steps = { [0] = 0, [1] = 1, [2] = 2, [3] = 1, n = 4 },
    }

    local pa_pal = palette(rom, at(rom, PA_CYCLING_PAL))
    local advance_name_colors: { { number } } = {
        { 0, raw_frame_pal[6], raw_frame_pal[4], 0 },
        { 0, pa_pal[8], raw_frame_pal[4], 0 },
        { 0, pa_pal[5], raw_frame_pal[4], 0 },
    }

    local cursor_tiles = gba.join({
        gba.tiles(rom, at(rom, hud.HUD_OBJ_TILES) + 24 * 0x20, 4 * 0x20),
    })

    return {
        layout = {
            column_cells = 0xC2,
            turn_limit = 0,
            turn_limit_palette = 9,
            name = 0x1AC,
            art = 0x1BC,
            code = 0x1AA,
            element = 0x150,
            digits = 0x154,
            slots = 0x15A,
            column_icons = 0x196,
            name_bar = 0,
            form_names = 0,
            slot_blank = 15,
            detail_blank = 3,
            empty_palette = 11,
            ok_cursor = { x = 0x58 + 3, y = 0x72 + 3, corners = ok_corners },
            regular = { 2, 100 },
            column_columns = { 11, 14 },
            column_row = 3,
            form_names_at = { 1, 1 },
            name_uses_dialogue_font = true,
        },
        -- Keep the five CHIP SELECT tiles upright on the mirrored window.
        labels = { { name = "chip-select", first = 0x1A, last = 0x1E, top = 3, bottom = 6, letters = { 5 } } },
        buttons = { { name = custom.ADD_BUTTON, value = add_button } },
        window_tiles = window_tiles,
        window_maps = { window_map },
        window_patches = window_patches,
        column_cells = column_cells,
        frame_palettes = { raw_frame_pal },
        icon_palette = icon_pal,
        gray_palette = gray_pal,
        chip_art = chip_arts,
        pictures = {
            ok = custom.picture(rom, custom.OK),
            ok_picked = custom.picture(rom, custom.OK_PICKED),
        },
        codes = codes_strip,
        elements = gba.join(elem_icons),
        element_frame = elem_frame,
        element_colors = elem_colors,
        digits = digits_strip,
        empty_icon = gba.tiles(rom, at(rom, EMPTY_ICON), 0x80),
        cursor = cursor_tiles,
        cursor_palette = slot_cursor_word_pal,
        advance_name_colors = advance_name_colors,
        window_emblem = emblem,
    }
end

return custom
