--!strict
-- Battle field and 35 backgrounds from `BR4J`.

local colors = require("@exelib/extract/colors")
local field = require("@exelib/extract/field")
local backgrounds = require("@exelib/extract/backgrounds")
local scroll = require("@exelib/extract/scroll")

local stage = {}

-- ---- Field (BR4J literals) --------------------------------------------------

local FIELD_TILES_PTR = 0x0800_6DC4
local FIELD_PALETTES_PTR = 0x0800_6D98
local PANEL_BLOCKS_PTR = 0x0800_9CA8
local PANEL_TYPES = 12
local HIGHLIGHT_BLOCK_PTR = 0x0800_9D18
local FRONT_EDGES_PTR = 0x0800_9D8C
local FIELD_PALETTE_BUFFER = 0x0300_2A50

local PANEL_PALETTE_ANIMS: { { table_ptr: number, count: number, dest: number } } = {
    { table_ptr = 0x0800_9EA0, count = 10, dest = 0x0300_2A70 },
    { table_ptr = 0x0800_9ED0, count = 10, dest = 0x0300_2AF0 },
    { table_ptr = 0x0800_9F00, count = 6, dest = 0x0300_2AB0 },
    { table_ptr = 0x0800_9F20, count = 6, dest = 0x0300_2B30 },
    { table_ptr = 0x0800_9F40, count = 10, dest = 0x0300_2AD0 },
    { table_ptr = 0x0800_9F70, count = 10, dest = 0x0300_2B50 },
}
local PANEL_PALETTE_TICKS = 14

function stage.panel_names(): { string }
    local types: { [string]: any } = data("compat/panels.toml").types or {}
    local by_number: { [number]: string } = {}
    for key, entry in types do
        local n = if string.match(key, "^%d+$") then tonumber(key) else nil
        if n == nil or n > 0xFF then
            error(string.format("panels.toml: type %q is no number", key), 0)
        end
        by_number[n] = entry.name
    end
    local out: { string } = {}
    for n = 0, PANEL_TYPES - 1 do
        local name: string? = by_number[n]
        if name == nil then
            error(string.format("EXE4.5 panel %d: panels.toml has no type %d", n, n), 0)
        end
        table.insert(out, name)
    end
    return out
end

function stage.field(rom: Rom): Field
    local panel_types = stage.panel_names()
    local palette_anims: { PaletteAnim } = {}
    for k, anim in PANEL_PALETTE_ANIMS do
        local frames: { { any } } = {}
        local tbl = rom:u32(anim.table_ptr)
        for i = 0, anim.count - 1 do
            local colors_ = colors.masked(gba.palette(rom, rom:u32(tbl + 4 * i)))
            table.insert(frames, { colors_, PANEL_PALETTE_TICKS } :: { any })
        end
        table.insert(palette_anims, {
            slot = (anim.dest - FIELD_PALETTE_BUFFER) // 32,
            frames = frames,
            initial_timer = PANEL_PALETTE_TICKS - (k - 1),
        })
    end
    local highlight = rom:u32(HIGHLIGHT_BLOCK_PTR)
    local a: FieldAddresses = {
        tiles = rom:u32(FIELD_TILES_PTR),
        palettes = rom:u32(FIELD_PALETTES_PTR),
        panels = rom:u32(PANEL_BLOCKS_PTR),
        highlights = { highlight, highlight },
        edges = rom:u32(FRONT_EDGES_PTR),
        palette_anims = 0,
        palette_buffer = FIELD_PALETTE_BUFFER,
    }
    return field.with(rom, a, panel_types, palette_anims)
end

-- ---- Backgrounds (35 entries, IDs 0..=34) -----------------------------------

local BACKGROUNDS_PTR = 0x0806_4D78
local BACKGROUND_SCROLL_PTR = 0x0806_4B44
local BACKGROUND_ANIMS_PTR = 0x0806_4B3C
local BACKGROUND_COUNT = 35
local SCROLLERS = 0x0800_17E4
local DESCRIPTOR: BackgroundDescriptor = { gfx = 0, dest = 8, map = 0x0C, palette = 0x18 }
local PALETTE_BUFFER = 0x0300_2A50

local SCROLLER_STEPS: { [number]: { number } } = {
    [0x00] = { 0, 0 },
    [0x02] = { -8, -4 },
    [0x4C] = { 0, -4 },
    [0x5E] = { 0, 4 },
    [0x94] = { -8, 0 },
    [0xE4] = { 0, 0 },
}

function stage.backgrounds(rom: Rom): { [number]: Background, n: number }
    local loads = rom:u32(BACKGROUNDS_PTR)
    local scrolls = rom:u32(BACKGROUND_SCROLL_PTR)
    local anim_lists = rom:u32(BACKGROUND_ANIMS_PTR)
    local out: { [number]: Background, n: number } = { n = BACKGROUND_COUNT }
    for id = 0, BACKGROUND_COUNT - 1 do
        local b = backgrounds.picture(rom, rom:u32(loads + 4 * id), DESCRIPTOR)
        if b ~= nil then
            local callback = bit32.band(rom:u32(scrolls + 16 * id + 4), 0xFFFFFFFE)
            b.scroll = SCROLLER_STEPS[callback - SCROLLERS] or { 0, 0 }
            b.speeding = scroll.speeding(rom, callback)
            b.anims = gfx.anims(rom, rom:u32(anim_lists + 4 * id), PALETTE_BUFFER)
            out[id] = b
        end
    end
    return out
end

return stage
