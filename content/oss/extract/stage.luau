--!strict
local colors = require("@exelib/extract/colors")
local image = require("./image")
local stage = {}

local function background_image(memory: BattleImage, id: number): (Bytes, number)
    local logical = memory.core:u32(0x0207_C61C - memory.core_base + 4 * id)
    return image.overlay(memory, logical)
end

function stage.field(memory: BattleImage, arena: number): Field
    local core, base = memory.core, memory.core_base
    local bg, bg_base = background_image(memory, arena)
    local pal = core:u32(0x0207_C548 - base + 12 * arena) - bg_base
    -- Most arenas reserve palette zero for the backdrop. School Comp
    -- puts it last (slot 6). Shift that arena's panels from 0..5 to 1..6.
    local shift = if arena == 1 then 1 else 0
    local palettes: { Palette } = {}
    -- Clock Comp includes four more palettes after slot 8. None belongs
    -- to the panels, which use the same maps and colors as arena zero.
    local count = math.min(8, bg:u32(pal) // 32 - 1)
    for _, p in gba.palettes(bg, pal + 4 + 32 * (1 - shift), count) do
        local masked: Palette = colors.masked(p)
        table.insert(palettes, masked)
    end
    local field, field_base = image.overlay(memory, core:u32(0x0208_2BF4 - base + arena * 4))
    local dma = 0x0208_2B1C - base + arena * 12
    local tiles = gba.tiles(field, core:u32(dma) - field_base, core:u32(dma + 8) * 4)
    -- OV0 0x0206C1AE indexes the block tables separately from the DMA
    -- records. Some arenas share graphics but use different block maps.
    local blocks = core:u32(0x0208_4F3C - base + arena * 4) - base
    local function block(id: number, count: number?): Map
        local address = core:u32(blocks + id * 4)
        if address < field_base then
            return gba.map(core, address - base, count or 15)
        end
        if shift > 0 then
            local parts: { string } = {}
            for i = 0, (count or 15) - 1 do
                local at = address - field_base + i * 2
                table.insert(parts, string.format("%02x%02x", field:u8(at), field:u8(at + 1) + 16))
            end
            return gba.map(bytes.hex(table.concat(parts)), 0, count or 15)
        end
        return gba.map(field, address - field_base, count or 15)
    end
    local panels: { Map } = {}
    for _, id in { 0, 2, 4, 1, 3, 5, 19, 20, 21, 22, 23, 24, 25, 25, 25, 25, 25, 25 } do
        table.insert(panels, block(id))
    end
    local highlight, edge = block(11), block(6, 5)
    local types = data("compat/panels.toml").types
    return {
        tiles = tiles, palettes = palettes, first_tile = 0x201, first_palette = 1,
        panel_types = { types["0"].name, types["1"].name, types["2"].name },
        panels = panels, front_edges = { edge, edge }, highlights = { highlight, highlight },
    }
end

-- OV0 0x02082D38 selects one of 18 animation handlers. Each installs
-- transfer scripts, sometimes reading another overlay in the same slot
-- as unrelated story maps. The bank is an index into 0x0208532C.
-- Scroll increments are sixteenths of a pixel per tick.
type Motion = { bank: number, scroll: { number }, scripts: { number } }
local motions: { [number]: Motion } = {
    [0] = { bank = 0, scroll = { 0, 0 }, scripts = { 0x020769E4, 0x02076DB4 } },
    [1] = { bank = 0, scroll = { 0, 0 }, scripts = { 0x02078750 } },
    [2] = { bank = 0, scroll = { 0, -4 }, scripts = { 0x02079108 } },
    [3] = { bank = 0, scroll = { 0, 0 }, scripts = { 0x0207A8D8 } },
    [4] = { bank = 0, scroll = { 0, 0 }, scripts = { 0x0207B67C } },
    [5] = { bank = 13, scroll = { -8, 0 }, scripts = { 0x022E0EE0 } },
    [6] = { bank = 24, scroll = { -8, -4 }, scripts = { 0x022E134C, 0x022E13EC } },
    [7] = { bank = 0, scroll = { -8, -4 }, scripts = { 0x0207B9BC } },
    [8] = { bank = 16, scroll = { -8, -4 }, scripts = { 0x0207B820 } },
    [9] = { bank = 16, scroll = { -8, -4 }, scripts = { 0x0207B850 } },
    [10] = { bank = 16, scroll = { -8, -4 }, scripts = { 0x0207B890 } },
    [11] = { bank = 16, scroll = { -8, -4 }, scripts = { 0x0207B8C0 } },
    [12] = { bank = 0, scroll = { -8, -4 }, scripts = { 0x0207B9BC } },
    [13] = { bank = 17, scroll = { -8, 0 }, scripts = { 0x0207BA4C } },
    [14] = { bank = 18, scroll = { -8, -4 }, scripts = { 0x022E0ED8 } },
    [15] = { bank = 19, scroll = { 8, 0 }, scripts = { 0x022E0ED8 } },
    [16] = { bank = 13, scroll = { -32, 0 }, scripts = { 0x022E0F98 } },
    [17] = { bank = 14, scroll = { -8, -4 }, scripts = { 0x022E0EEC, 0x022E110C, 0x022E115C, 0x022E11AC, 0x022E11FC } },
}

local function animations(memory: BattleImage, id: number, bg: Bytes, base: number): { GfxAnim }
    local motion = motions[id]
    local regions: { [number]: Bytes } = { [memory.core_base] = memory.core, [base] = bg }
    if motion.bank > 0 then
        local index = 0x0208_532C - memory.core_base + 4 * motion.bank
        local extra, addr = image.overlay(memory, memory.core:u32(index))
        regions[addr] = extra
    end
    local result: { GfxAnim } = {}
    for _, p in motion.scripts do
        local anim = gfx.mapped_anim(regions, p, 0x020B_8240, 0x0620_4000)
        assert(anim, "Invalid background animation " .. id)
        table.insert(result, anim)
    end
    return result
end

local MAX_BG_DIM = 32

local function background(memory: BattleImage, id: number): Background
    local bg, base = background_image(memory, id)
    local at = 0x0207_C544 - memory.core_base + id * 12
    local gfx = memory.core:u32(at) - base
    local pal = memory.core:u32(at + 4) - base
    local map = memory.core:u32(at + 8) - base
    local pixels = assert(bg:lz77(gfx + bg:u32(gfx + 4)), "Invalid background tiles")
    local cells = assert(bg:lz77(map + 16), "Invalid background map")
    -- The first of three 46 by 36 planes holds the tile numbers. Crop to the
    -- top-left 32 by 32 hardware BG1 screenblock so scrolling and widescreen
    -- wrap cleanly without slicing repeating patterns or exposing padding cells.
    -- School Comp uses palette 6 throughout; normalize to the single BG palette.
    local w, h = bg:u8(map), bg:u8(map + 1)
    local map_w, map_h = math.min(w, MAX_BG_DIM), math.min(h, MAX_BG_DIM)
    local slot = 0
    for y = 0, map_h - 1 do
        for x = 0, map_w - 1 do
            local p = bit32.rshift(cells:u16((y * w + x) * 2), 12)
            if p > 0 and slot == 0 then
                slot = p
            end
        end
    end
    local parts: { string } = {}
    for y = 0, map_h - 1 do
        for x = 0, map_w - 1 do
            local m = cells:u16((y * w + x) * 2)
            if slot > 0 and bit32.rshift(m, 12) == slot then
                m = bit32.band(m, 0x0FFF)
            end
            table.insert(parts, string.format("%02x%02x", bit32.band(m, 0xFF), bit32.rshift(m, 8)))
        end
    end
    local cropped = bytes.hex(table.concat(parts))
    return {
        field = if id == 0 then nil else stage.field(memory, id),
        scroll = motions[id].scroll,
        anims = animations(memory, id, bg, base),
        tiles = gba.tiles(pixels, 0, bg:u32(gfx) * 4), first_tile = bg:u32(gfx + 8) // 32,
        map = gba.map(cropped, 0, map_w * map_h), map_width = map_w, map_height = map_h,
        palette = colors.masked(gba.palette(bg, pal + 4 + 32 * slot)),
    }
end

function stage.backgrounds(memory: BattleImage): { [number]: Background, n: number }
    local out: { [number]: Background, n: number } = { n = 18 }
    for id = 0, 17 do
        out[id] = background(memory, id)
    end
    return out
end

return stage
