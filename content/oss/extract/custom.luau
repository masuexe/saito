--!strict
local image = require("./image")
local hud = require("./hud")

local band, rshift = bit32.band, bit32.rshift
local palette = hud.palette
local FAMILY_TO_ROM_ELEMENT: { number } = { 2, 3, 1, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 }
-- OV0 0x02067A48 places the buttons at rows 17 and 19. Two rows
-- above them are folded out of the DS map for the 160-pixel view.
local OK_ROW, ADD_ROW = 17 - 2, 19 - 2

local function signed_byte(n: number): number
    local b = band(n, 0xFF)
    return if b >= 0x80 then b - 0x100 else b
end

local function corners(rom: Bytes, a: number): { { { any } } }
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

local function chip_art(memory: BattleImage, names: AssetNames): { ChipArt }
    local keys = names.chips or {}
    local out: { ChipArt } = {}
    local cache: { [number]: Picture } = {}
    for _, id in hud.chip_ids(names) do
        local logical = memory.core:u16(image.chip(memory, id) + 0x12)
        if not cache[logical] then
            local data = image.overlay(memory, logical)
            cache[logical] = { tiles = gba.tiles(data, 0x20, 0x700), palette = palette(data, 0) }
        end
        local art: ChipArt = { key = keys[id] :: string, picture = cache[logical] }
        table.insert(out, art)
    end
    return out
end

local function button_art(memory: BattleImage, n: number): Picture
    local at = 0x0207_CDC8 - memory.core_base + 8 * n
    return {
        tiles = gba.tiles(memory.battle, memory.core:u32(at) - memory.battle_base, 0x700),
        palette = palette(memory.battle, memory.core:u32(at + 4) - memory.battle_base),
    }
end

-- The DS slot display includes a separate row for the code. Code 0x1A
-- duplicates Z. The star follows it at 0x1B in both DS glyph tables.
local function code_strip(data: Bytes, at: number, blank: Tiles): Tiles
    return gba.join({ gba.tiles(data, at, 0x40 * 26), gba.tiles(data, at + 0x40 * 27, 0x40), blank })
end

local function patches(): PatchList
    local list: { MapPatch } = {}
    local function add(x: number, y: number, w: number, h: number, pal: number, by_column: boolean)
        table.insert(list, { x = x, y = y, width = w, height = h, palette = pal, by_column = by_column })
    end
    add(3, 10, 2, 2, 9, false)
    add(6, 10, 3, 2, 9, true)
    for i = 0, 9 do
        add(1 + i % 5 * 2, 13 + i // 5 * 3, 2, 3, 9, false)
    end
    for i = 0, 4 do
        add(12, 3 + 2 * i, 2, 2, 11, false)
    end
    add(1, 10, 1, 2, 9, true)
    add(1, 1, 8, 2, 9, true)
    add(1, 3, 8, 7, 10, false)
    return { first_tile = 0x150, patches = list }
end

-- The CHIP SELECT label straddles two rows on the DS battle screen.
-- Keep the last three scanlines of the upper row and five of the lower.
local function window_tiles(ui: Bytes, start: number, aux: number): Tiles
    local label: { string } = {}
    for i = 0, 6 do
        for row = 0, 7 do
            local tile = (if row < 3 then 0x27 else 0x30) + i
            local at = start + tile * 32 + (row + 5) % 8 * 4
            table.insert(label, string.format("%02x%02x%02x%02x", ui:u8(at), ui:u8(at + 1), ui:u8(at + 2), ui:u8(at + 3)))
        end
    end
    return gba.join({
        gba.tiles(ui, start, 0x30 * 32),
        gba.tiles(bytes.hex(table.concat(label)), 0, 7 * 32),
        gba.tiles(ui, start + 0x37 * 32, (0x59 - 0x37) * 32),
        gba.tiles(ui, aux + 40 * 32, 6 * 32),
    })
end

-- Rebase a DS map cell into the renderer's frame palette, preserving flips.
local function frame_cell(raw: number, tile: number): string
    local out = bit32.bor(0x9000, band(raw, 0xC00), tile)
    return string.format("%02x%02x", band(out, 255), rshift(out, 8))
end

-- Omit the top trim and bottom key hints and fold the separator to fit 20 rows.
local function window_map(memory: BattleImage): Map
    local map = 0x022B_18C0 - memory.ui_base
    local parts: { string } = {}
    for y = 0, 19 do
        local source = y + (if y < 12 then 1 else 2)
        for x = 0, 14 do
            local raw = memory.ui:u16(map + 2 * (15 * source + x))
            local tile = band(raw, 0x3FF) - 0x27F
            if x >= 11 and x <= 13 and y >= OK_ROW and y < OK_ROW + 2 then
                tile = 90 + 3 * (y - OK_ROW) + x - 11
            end
            table.insert(parts, frame_cell(raw, tile))
        end
    end
    return gba.map(bytes.hex(table.concat(parts)), 0, 15 * 20)
end

-- OV0 0x02068284. Four maps use three sets of six tiles (one frame
-- mirrors the first). Keep their DS tile numbers clear of the frame at 1..95.
local function window_emblem(memory: BattleImage, aux: number): WindowEmblem
    local core, base = memory.core, memory.core_base
    local frames: { Map } = {}
    for i = 0, 3 do
        local at = core:u32(0x0207_CFEC - base + i * 4) - base
        local cells: { string } = {}
        for k = 0, 5 do
            local raw = core:u16(at + k * 2)
            table.insert(cells, frame_cell(raw, band(raw, 0x3FF)))
        end
        table.insert(frames, gba.map(bytes.hex(table.concat(cells)), 0, 6))
    end
    -- The renderer indexes steps from 1. The ROM increments before
    -- reading the table, wrapping to the resting frame on tick 16.
    local steps: { [number]: number, n: number } = { n = 16 }
    for i = 1, 16 do
        steps[i - 1] = core:u8(0x0207_CFAC - base + i % 16)
    end
    return {
        x = 12, y = 0, width = 2, height = 3, first_tile = 0x32E,
        tiles = gba.tiles(memory.ui, aux + 60 * 32, 18 * 32),
        frames = frames,
        steps = steps,
    }
end

return function(memory: BattleImage, names: AssetNames): CustomScreen
    local core, ui = memory.core, memory.ui
    local aux = 0x022B_0360 - memory.ui_base
    local cursor_at = 0x0207_CF28 - memory.core_base
    local slot_corners = corners(core, core:u32(cursor_at) - memory.core_base)
    local ok_corners = corners(core, core:u32(cursor_at + 4) - memory.core_base)
    local add_corners = corners(core, core:u32(cursor_at + 8) - memory.core_base)
    local raw_frame_pal = palette(core, 0x0209_5AA4 - memory.core_base)
    local blank = gba.tiles(ui, aux + 59 * 0x20, 0x20)
    local add_picture = button_art(memory, 2)
    local add_button: ButtonPictures = {
        width = 3,
        height = 2,
        tiles = gba.join({ gba.tiles(ui, aux + 46 * 0x20, 0x180), blank, blank, blank, blank, blank, blank }),
        -- 0x02067A78 dims ADD only for picks. The hand cap is tested on press.
        sets = "with_picks",
        hidden = 2,
        cursor = { x = 91, y = ADD_ROW * 8 + 2 + 3, corners = add_corners },
        palettes = { add_picture.palette :: Palette },
        picture = add_picture,
        place = { x = 11, y = ADD_ROW, first_tile = 0xB0, palette = 9 },
    }
    local icon_pal = palette(memory.battle, 0x022A_C1D4 - memory.battle_base)
    local gray_pal = palette(memory.battle, 0x022A_C1F4 - memory.battle_base)
    local icon_tail: { number } = { icon_pal[11], icon_pal[12], icon_pal[13], icon_pal[14], icon_pal[15], icon_pal[16] }
    local elem_icons: { Tiles } = {}
    local elem_colors: { { number } } = {}
    local elem_base = 0x0209_61C4 - memory.core_base
    for _, rom_el in FAMILY_TO_ROM_ELEMENT do
        table.insert(elem_icons, gba.tiles(core, elem_base + 0x80 * rom_el, 0x80))
        table.insert(elem_colors, icon_tail)
    end
    local slot_cursor_word_pal = palette(ui, 0)
    local advance_name_colors: { { number } } = {
        { 0, raw_frame_pal[6], raw_frame_pal[4], 0 },
        { 0, raw_frame_pal[14], raw_frame_pal[4], 0 },
        { 0, raw_frame_pal[5], raw_frame_pal[4], 0 },
    }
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
            empty_palette = 9,
            hide_picked_code = true,
            -- The DS anchors corners at the icon center, OK's top left
            -- and two pixels below ADD's top left. CursorPlace subtracts 3.
            slot_cursor = { x = 8 + 3, y = 8 + 3, corners = slot_corners },
            cursor_frames = 4,
            ok_cursor = { x = 91, y = OK_ROW * 8 + 3, corners = ok_corners },
            regular = { 2, 100 },
            column_columns = { 11, 14 },
            column_row = 3,
            form_names_at = { 1, 1 },
            name_uses_dialogue_font = true,
        },
        labels = { { name = "chip-select", first = 0x31, last = 0x37, top = 2, bottom = 6, letters = { 1, 2 } } },
        buttons = { { name = "add", value = add_button } },
        window_tiles = window_tiles(ui, 0x022B_0DA0 - memory.ui_base, aux),
        window_maps = { window_map(memory) },
        window_patches = patches(),
        -- 0x0207CF08: the right edge has its own shading and highlights.
        column_cells = gba.join({ gba.tiles(ui, aux + 36 * 32, 0x80), gba.tiles(ui, aux + 78 * 32, 0x80) }),
        frame_palettes = { raw_frame_pal },
        icon_palette = icon_pal,
        gray_palette = gray_pal,
        chip_art = chip_art(memory, names),
        pictures = { ok = button_art(memory, 0), ok_picked = button_art(memory, 1) },
        codes = code_strip(core, 0x0209_5AC4 - memory.core_base, gba.tiles(ui, aux + 0x440, 0x40)),
        slot_codes = code_strip(ui, 0x022B_2534 - memory.ui_base, gba.tiles(ui, 0x022B_2C34 - memory.ui_base, 0x40)),
        elements = gba.join(elem_icons),
        element_colors = elem_colors,
        digits = gba.tiles(ui, aux + 0x1C0, 0x40 * 11),
        empty_icon = gba.tiles(ui, 0x022B_23B4 - memory.ui_base, 0x80),
        empty_column_icon = gba.tiles(ui, 0x022B_2434 - memory.ui_base, 0x80),
        cursor = gba.tiles(ui, 0x022B_1E74 - memory.ui_base, 0x80),
        cursor_palette = slot_cursor_word_pal,
        advance_name_colors = advance_name_colors,
        window_emblem = window_emblem(memory, aux),
    }
end
