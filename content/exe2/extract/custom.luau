--!strict
-- EXE2's Custom Screen graphics (`0x0800B840..0x0800CCE8` US / `0x0800B700..0x0800CBA0` JP).
-- Verified across both AE2E (US) and AE2J (JP) ROMs.
--
-- Key EXE2 specifics:
--   1. Chip art and OK / OK_PICKED / ADD preview pictures are 8x7 tiles (64x56 px = 56 tiles = 0x700 bytes).
--      `0x0800B9C2` US / `0x0800B882` JP loads `ChipTable[0x130 + kind]` for OK ("NO DATA SELECTED"), OK_PICKED
--      ("CHIP DATA TRANSMISSION"), and ADD ("ADDITIONAL CHIP DATA").
--   2. `WINDOW_TILES` has 33 tiles (0x01..0x21); append the 9 `OK` button tiles (`AUX + 0x5A0`) as tiles 0x22..0x2A
--      and stamp them onto `WINDOW_MAP` cols 11..13, rows 14..16 (matching `0x0800C788`), plus `0x9010` at col 5,
--      rows 10..11 so no battlefield pixels show between the element icon and the 3 power digits.
--   3. `FRAME_PALETTES` has 1 window frame palette (slot 0 -> BG9, shared by Standard/Mega/Giga chips), with unused
--      BG9 indices 7 and 13 hosting the OK/Emblem crimson/red accents so indices 8..10 (`NAME_SHIFT = 8`) provide the
--      chip-name plate (`#67be`), charcoal ink (`#14a5`), and silver shadow (`#4651`).
--   4. `CODES` joins 27 glyphs ('A'..'Z', '*') + 1 blank glyph = 28 glyphs; `detail_blank = 7` in `IconPal` (BG11).
--   5. `REGULAR` (`0x0800CCC4` at x=2, y=100) stores 2 frames of 4x2 tiles and vertically flips row 0 for row 2;
--      build canonical 4x4 frames (`row 0`, `row 1`, V-flipped `row 0`, 4 blank tiles) sharing `cursor_palette`.

local place = require("@exelib/extract/place")
local colors = require("@exelib/extract/colors")
local hud = require("./hud")

local band, bor, lshift, rshift = bit32.band, bit32.bor, bit32.lshift, bit32.rshift
local at = place.at
local pointer_in_each = place.pointer_in_each

local custom = {}

type Block = { place: Place, len: number }
type Details = { gfx: Place, palette: Place }

-- Custom Screen Init DMA list (`0x0800B864..0x0800B8B0` US / `0x0800B724..0x0800B770` JP):
local WINDOW_MAP = pointer_in_each({ 0x0800_B864, 0x0800_B724 })
local MAP_CELLS = 15 * 20
local WINDOW_TILES: Block = { place = pointer_in_each({ 0x0800_B86C, 0x0800_B72C }), len = 0x420 } -- 33 tiles (0x01..0x21)
local FRAME_PALETTES = pointer_in_each({ 0x0800_B878, 0x0800_B738 })
local AUX_TILES: Block = { place = pointer_in_each({ 0x0800_B884, 0x0800_B744 }), len = 0xB40 } -- 90 tiles (0x80..0xD9)
local ICON_PALETTE = pointer_in_each({ 0x0800_B890, 0x0800_B750 }) -- +0x00 normal (BG11), +0x20 gray (BG12)
local CURSOR: Block = { place = pointer_in_each({ 0x0800_B89C, 0x0800_B75C }), len = 0x80 }
local CURSOR_PALETTE = pointer_in_each({ 0x0800_B8A8, 0x0800_B768 }) -- +0x00 OBJ11 (Regular), +0x20 OBJ12 (Cursor)

-- Chip details & slot glyphs:
local CODES = pointer_in_each({ 0x0800_C824, 0x0800_C6DC }) -- 27 glyphs ('A'..'Z', '*')
local CODE_LETTER_GLYPHS = 27
local CODES_BLANK = pointer_in_each({ 0x0800_C82C, 0x0800_C6E4 }) -- 1 blank glyph (index 27)
local EMPTY_ICON = pointer_in_each({ 0x0800_CA80, 0x0800_C938 })
local SLOT_CODES = pointer_in_each({ 0x0800_CAEC, 0x0800_C9A4 }) -- 28 glyphs ('A'..'Z', '*', blank)
local SLOT_CODE_GLYPHS = 28

-- Element icons on BG3 (`AUX_TILES + 0x320`, 5 x 2x2 = 0x80 B each: 0=null, 1=elec, 2=heat/fire, 3=aqua, 4=wood),
-- mapped to `rules/elements` families: 0=fire, 1=aqua, 2=elec, 3=wood, 4..15=null.
local FAMILY_TO_ROM_ELEMENT: { number } = { 2, 3, 1, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 }

-- Window emblem over picked column (4 frame maps of 2x3 + 16-byte step sequence):
local EMBLEM_FRAMES = pointer_in_each({ 0x0800_CBA0, 0x0800_CA58 })
local EMBLEM_STEPS = pointer_in_each({ 0x0800_CBA4, 0x0800_CA5C })
local EMBLEM_STEP_COUNT = 16
local EMBLEM_WIDTH, EMBLEM_HEIGHT = 2, 3

-- Cursor corner pointer table (`[0x0800CC18]` US = `0x0800CC1C` / `[0x0800CAD0]` JP = `0x0800CAD4`: [slot, OK, ADD]):
local CURSOR_TABLE = pointer_in_each({ 0x0800_CC18, 0x0800_CAD0 })

-- Regular chip animated frame (`2 x 0x100` B = two 4x2 frames at `[0x0800CCDC]` US / `[0x0800CB94]` JP):
local REGULAR = pointer_in_each({ 0x0800_CCDC, 0x0800_CB94 })

-- Program Advance flashing text palette block (`0x086D2150` US / `0x086D2DB0` JP -> `0x020091B0` BG9..10):
local PA_PALETTES = pointer_in_each({ 0x0801_1D28, 0x0801_1BB4 })

-- Chip window preview pictures (`ChipTable[0x130..0x132]`, 8x7 tiles = 56 tiles = 0x700 bytes each):
local PICTURE_BYTES = 0x700
custom.OK = {
    gfx = pointer_in_each({ 0x0801_0A68, 0x0801_0914 }),
    palette = pointer_in_each({ 0x0801_0A6C, 0x0801_0918 }),
} :: Details
custom.OK_PICKED = {
    gfx = pointer_in_each({ 0x0801_0A88, 0x0801_0934 }),
    palette = pointer_in_each({ 0x0801_0A8C, 0x0801_0938 }),
} :: Details
custom.ADD_PICTURE = {
    gfx = pointer_in_each({ 0x0801_0AA8, 0x0801_0954 }),
    palette = pointer_in_each({ 0x0801_0AAC, 0x0801_0958 }),
} :: Details
custom.ADD_BUTTON = "add"

-- Nibble remappings so BG9 (`FramePal[0]`), BG11 (`IconPal[0]`), and OBJ12 (`cursor_palette`) have zero index collisions:
local BG9_REMAP: { [number]: number } = { [8] = 7, [9] = 13 }
local ELEM_REMAP: { [number]: number } = { [3] = 7, [4] = 8, [7] = 9, [8] = 11, [9] = 12, [12] = 13 }
local WOOD_ELEM_REMAP: { [number]: number } = { [3] = 7, [4] = 8, [7] = 9, [8] = 11, [9] = 12, [12] = 13, [13] = 11 }
local CODES_REMAP: { [number]: number } = { [3] = 7, [4] = 8 }
local BLANK_CODE_REMAP: { [number]: number } = { [3] = 7 }
local DIGITS_REMAP: { [number]: number } = { [3] = 7, [1] = 3 }
local REGULAR_REMAP: { [number]: number } = { [4] = 3, [9] = 4, [12] = 5 }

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

-- Build one canonical 4x4 Regular border frame (`0x200` B = 16 tiles) from an EXE2 4x2 frame (`0x100` B = 8 tiles):
-- row 0 (tiles 0..3), row 1 (tiles 4..7), V-flipped row 0 (tiles 0..3 with 8 4-byte rows reversed), 4 blank tiles.
local function regular_frame(rom: Rom, addr: number): Tiles
    local hex_parts: { string } = {}
    for i = 0, 0xFF do
        table.insert(hex_parts, remap_byte_hex(rom:u8(addr + i), REGULAR_REMAP))
    end
    for t = 0, 3 do
        local tile_base = addr + 32 * t
        for row = 7, 0, -1 do
            local row_base = tile_base + 4 * row
            for col_byte = 0, 3 do
                table.insert(hex_parts, remap_byte_hex(rom:u8(row_base + col_byte), REGULAR_REMAP))
            end
        end
    end
    table.insert(hex_parts, string.rep("00", 0x80))
    return gba.tiles(bytes.hex(table.concat(hex_parts)), 0, 0x200)
end

-- EXE2 cursor corners: two frames of four words, each word packing x (byte 0), y (byte 1), and flips in hi16.
local function exe2_corners(rom: Rom, a: number): { { { any } } }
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

local function window_emblem(rom: Rom, aux_addr: number): WindowEmblem
    local frames_ptr = at(rom, EMBLEM_FRAMES)
    local frames: { Map } = {}
    for i = 0, 3 do
        table.insert(frames, gba.map(rom, rom:u32(frames_ptr + 4 * i), EMBLEM_WIDTH * EMBLEM_HEIGHT))
    end
    local steps_ptr = at(rom, EMBLEM_STEPS)
    local steps: { [number]: number, n: number } = { n = EMBLEM_STEP_COUNT }
    for i = 0, EMBLEM_STEP_COUNT - 1 do
        steps[i] = rom:u8(steps_ptr + i)
    end
    local emblem_aux = gba.join({
        gba.tiles(rom, aux_addr, 0x900),
        remap_tiles(rom, aux_addr + 0x900, 0x240, BG9_REMAP),
    })
    return {
        x = 12,
        y = 0,
        width = EMBLEM_WIDTH,
        height = EMBLEM_HEIGHT,
        first_tile = 0x80,
        tiles = emblem_aux,
        frames = frames,
        steps = steps,
    }
end

local function chip_art(rom: Rom, names: AssetNames): { ChipArt }
    local keys = names.chips or {}
    local chips_base = at(rom, hud.CHIPS)
    local out: { ChipArt } = {}
    for _, id in hud.chip_ids(names) do
        local record = chips_base + hud.CHIP_STRIDE * id
        local gfx, pal = rom:u32(record + 0x18), rom:u32(record + 0x1C)
        local picture: Picture = if rom:holds(gfx)
            then {
                tiles = gba.tiles(rom, gfx, PICTURE_BYTES),
                palette = if rom:holds(pal) then palette(rom, pal) else nil,
            } :: Picture
            else {} :: Picture
        local entry: ChipArt = {
            key = keys[id] :: string,
            picture = picture,
        }
        table.insert(out, entry)
    end
    return out
end

function custom.custom(set: Set, names: AssetNames): CustomScreen
    local rom = set.AE2E
    local chip_arts = chip_art(rom, names)
    local cursor_tbl = at(rom, CURSOR_TABLE)
    local ok_corners = exe2_corners(rom, rom:u32(cursor_tbl + 4))
    local add_corners = exe2_corners(rom, rom:u32(cursor_tbl + 8))

    local raw_frame_pal = palette(rom, at(rom, FRAME_PALETTES))
    local frame_pal = clone_palette(raw_frame_pal)
    -- Relocate OK/Emblem accents from BG9 indices 8, 9 to unused indices 7, 13 so `NAME_SHIFT = 8` (indices 8, 9, 10)
    -- renders chip names with the light ice-blue plate (`[2]`), charcoal ink (`[4]`), and silver shadow (`[11]`).
    frame_pal[8] = raw_frame_pal[9]
    frame_pal[14] = raw_frame_pal[10]
    frame_pal[9] = raw_frame_pal[2]
    frame_pal[10] = raw_frame_pal[4]

    local aux_addr = at(rom, AUX_TILES.place)
    -- Append the 9 remapped `OK` button tiles (`AUX + 0x5A0`) after the 33 window tiles (`0x01..0x21`) as `0x22..0x2A`.
    local window_tiles = gba.join({
        custom.tiles(rom, WINDOW_TILES),
        remap_tiles(rom, aux_addr + 0x5A0, 0x120, BG9_REMAP),
    })
    -- Picked column border cells (`AUX + 0x840`, tiles 0xC2..0xC5: 2 empty + 2 filled).
    local column_cells = gba.tiles(rom, aux_addr + 0x840, 0x80)

    -- ADD button (3x2 at col 11, row 17, palette 9): selectable (`0xB6..0xBB`), unavailable/pressed (`0xBC..0xC1`),
    -- hidden (`AUX` fill tile `0x80` x 6).
    local add_fill_tile = gba.tiles(rom, aux_addr, 0x20)
    local add_tiles = gba.join({
        gba.tiles(rom, aux_addr + 0x6C0, 0x180),
        add_fill_tile,
        add_fill_tile,
        add_fill_tile,
        add_fill_tile,
        add_fill_tile,
        add_fill_tile,
    })
    local add_picture = custom.picture(rom, custom.ADD_PICTURE)
    local add_button: ButtonPictures = {
        width = 3,
        height = 2,
        tiles = add_tiles,
        sets = "other",
        hidden = 2,
        -- GBA EXE2 `0x0800B06C` calls `0x0800CBA8(0x58, 0x8A, 2)`; add +3 to match `saito-render`'s `x - 3 + dx`.
        cursor = { x = 0x58 + 3, y = 0x8A + 3, corners = add_corners },
        palettes = { add_picture.palette :: Palette },
        picture = add_picture,
        place = { x = 11, y = 17, first_tile = 0xB6, palette = 9 },
    }

    -- Contiguous BG3 tile patches `0x15C..0x1FF` laid over `WINDOW_MAP`:
    local window_patches: PatchList = {
        first_tile = 0x15C,
        patches = {
            { x = 3, y = 10, width = 2, height = 2, palette = 11, by_column = false }, -- Element icon (0x15C..0x15F)
            { x = 6, y = 10, width = 3, height = 2, palette = 11, by_column = true }, -- Power digits (0x160..0x165)
            -- 10 dealt chip slots (2x2 icon + 2x1 code, 0x166..0x1A1):
            { x = 1, y = 13, width = 2, height = 3, palette = 9, by_column = false },
            { x = 3, y = 13, width = 2, height = 3, palette = 9, by_column = false },
            { x = 5, y = 13, width = 2, height = 3, palette = 9, by_column = false },
            { x = 7, y = 13, width = 2, height = 3, palette = 9, by_column = false },
            { x = 9, y = 13, width = 2, height = 3, palette = 9, by_column = false },
            { x = 1, y = 16, width = 2, height = 3, palette = 9, by_column = false },
            { x = 3, y = 16, width = 2, height = 3, palette = 9, by_column = false },
            { x = 5, y = 16, width = 2, height = 3, palette = 9, by_column = false },
            { x = 7, y = 16, width = 2, height = 3, palette = 9, by_column = false },
            { x = 9, y = 16, width = 2, height = 3, palette = 9, by_column = false },
            -- 5 picked column chip icons (0x1A2..0x1B5):
            { x = 12, y = 3, width = 2, height = 2, palette = 11, by_column = false },
            { x = 12, y = 5, width = 2, height = 2, palette = 11, by_column = false },
            { x = 12, y = 7, width = 2, height = 2, palette = 11, by_column = false },
            { x = 12, y = 9, width = 2, height = 2, palette = 11, by_column = false },
            { x = 12, y = 11, width = 2, height = 2, palette = 11, by_column = false },
            { x = 1, y = 10, width = 1, height = 2, palette = 11, by_column = true }, -- Chip code (0x1B6..0x1B7)
            { x = 1, y = 1, width = 8, height = 2, palette = 9, by_column = true }, -- Chip name (0x1B8..0x1C7)
            { x = 1, y = 3, width = 8, height = 7, palette = 10, by_column = false }, -- Chip art (0x1C8..0x1FF)
        },
    }

    -- Stamp spacer `0x9010` at col 5, rows 10..11 and the 3x3 `OK` button (`0x9022..0x902A`) at cols 11..13, rows 14..16.
    local map_addr = at(rom, WINDOW_MAP)
    local map_hex: { string } = {}
    for cell = 0, MAP_CELLS - 1 do
        local col = cell % 15
        local row = cell // 15
        local v: number
        if col == 5 and (row == 10 or row == 11) then
            v = 0x9010
        elseif col >= 11 and col <= 13 and row >= 14 and row <= 16 then
            v = 0x9022 + 3 * (row - 14) + (col - 11)
        else
            v = rom:u16(map_addr + 2 * cell)
        end
        table.insert(map_hex, string.format("%02x%02x", band(v, 0xFF), rshift(v, 8)))
    end
    local window_map = gba.map(bytes.hex(table.concat(map_hex)), 0, MAP_CELLS)

    -- Populate `IconPal[0]` (BG11) unused placeholder slots {7, 8, 9, 11, 12, 13} with `FramePal[0]`'s detail colors
    -- so chip icons, element icons, chip codes, and power digits share BG11 cleanly (`detail_blank = 7` = `#282828`).
    local raw_icon_pal = palette(rom, at(rom, ICON_PALETTE))
    local icon_pal = clone_palette(raw_icon_pal)
    icon_pal[8] = raw_frame_pal[4] -- index 7 (`detail_blank`): `#282828` dark charcoal
    icon_pal[9] = raw_frame_pal[5] -- index 8: `#f8f028` bright yellow
    icon_pal[10] = raw_frame_pal[8] -- index 9: `#5880f8` aqua blue
    icon_pal[12] = raw_frame_pal[9] -- index 11: `#a03048` crimson
    icon_pal[13] = raw_frame_pal[10] -- index 12: `#e83048` red
    icon_pal[14] = raw_frame_pal[13] -- index 13: `#f08800` orange

    local base_elem_six: { number } = { icon_pal[11], icon_pal[12], icon_pal[13], icon_pal[14], icon_pal[15], icon_pal[16] }
    local wood_elem_six: { number } = { icon_pal[11], raw_frame_pal[14], icon_pal[13], icon_pal[14], icon_pal[15], icon_pal[16] }
    local element_icons: { Tiles } = {}
    local element_colors: { { number } } = {}
    for _, rom_el in FAMILY_TO_ROM_ELEMENT do
        local remap = if rom_el == 4 then WOOD_ELEM_REMAP else ELEM_REMAP
        table.insert(element_icons, remap_tiles(rom, aux_addr + 0x320 + 0x80 * rom_el, 0x80, remap))
        table.insert(element_colors, if rom_el == 4 then wood_elem_six else base_elem_six)
    end
    local elements_strip = gba.join(element_icons)

    -- Combine OBJ12 (`CURSOR_PALETTE + 0x20`, corner cursor) with OBJ11's 3 Regular border colors in unused slots 3..5.
    local obj11_pal = palette(rom, at(rom, CURSOR_PALETTE))
    local cursor_pal = clone_palette(palette(rom, at(rom, CURSOR_PALETTE) + 0x20))
    cursor_pal[4] = obj11_pal[5] -- index 3: `#f8f028`
    cursor_pal[5] = obj11_pal[10] -- index 4: `#e83048`
    cursor_pal[6] = obj11_pal[13] -- index 5: `#f08800`

    local regular_addr = at(rom, REGULAR)
    local pa_pal_addr = at(rom, PA_PALETTES)
    local pa_pal0 = palette(rom, pa_pal_addr)
    local pa_pal1 = palette(rom, pa_pal_addr + 0x20)
    -- Three 4-color PA text flash sets (`{0, face, outline, 0}`): `#ffffff` white, `#83ff52` lime green, `#f66a00` orange
    -- over `#313939` dark charcoal outline (`0x086D2150` US / `0x086D2DB0` JP).
    local advance_name_colors: { { number } } = {
        { 0, pa_pal0[7], pa_pal0[6], 0 },
        { 0, pa_pal1[2], pa_pal0[6], 0 },
        { 0, pa_pal0[8], pa_pal0[6], 0 },
    }

    return {
        layout = {
            column_cells = 0xC2,
            turn_limit = 0,
            turn_limit_palette = 9,
            name = 0x1B8,
            art = 0x1C8,
            code = 0x1B6,
            element = 0x15C,
            digits = 0x160,
            slots = 0x166,
            column_icons = 0x1A2,
            name_bar = 0,
            form_names = 0,
            slot_blank = 1,
            detail_blank = 7,
            empty_palette = 9,
            -- GBA EXE2 `0x0800ADA2` calls `0x0800CBA8(0x58, 0x72, 1)`; add +3 to match `saito-render`'s `x - 3 + dx`.
            ok_cursor = { x = 0x58 + 3, y = 0x72 + 3, corners = ok_corners },
            regular = { 2, 100 },
            column_columns = { 11, 14 },
            column_row = 3,
            form_names_at = { 1, 1 },
        },
        -- "CHIP SELECT" label over the dealt slots (row 12 cols 5..9: tiles 0x14..0x18, color 5 on plate).
        labels = { { name = "chip-select", first = 0x14, last = 0x18, top = 3, bottom = 6, letters = { 5 } } },
        buttons = { { name = custom.ADD_BUTTON, value = add_button } },
        window_tiles = window_tiles,
        window_maps = { window_map },
        window_patches = window_patches,
        column_cells = column_cells,
        frame_palettes = { frame_pal },
        icon_palette = icon_pal,
        gray_palette = palette(rom, at(rom, ICON_PALETTE) + 0x20),
        chip_art = chip_arts,
        pictures = {
            ok = custom.picture(rom, custom.OK),
            ok_picked = custom.picture(rom, custom.OK_PICKED),
        },
        codes = gba.join({
            remap_tiles(rom, at(rom, CODES), 0x40 * CODE_LETTER_GLYPHS, CODES_REMAP),
            remap_tiles(rom, at(rom, CODES_BLANK), 0x40, BLANK_CODE_REMAP),
        }),
        elements = elements_strip,
        element_colors = element_colors,
        digits = gba.join({
            remap_tiles(rom, aux_addr + 0x20, 0x40 * 10, DIGITS_REMAP),
            remap_tiles(rom, aux_addr + 0x2E0, 0x40, DIGITS_REMAP),
        }),
        slot_codes = gba.tiles(rom, at(rom, SLOT_CODES), 0x40 * SLOT_CODE_GLYPHS),
        empty_icon = gba.tiles(rom, at(rom, EMPTY_ICON), 0x80),
        cursor = custom.tiles(rom, CURSOR),
        cursor_palette = cursor_pal,
        regular = gba.join({ regular_frame(rom, regular_addr), regular_frame(rom, regular_addr + 0x100) }),
        advance_name_colors = advance_name_colors,
        window_emblem = window_emblem(rom, aux_addr),
    }
end

return custom
