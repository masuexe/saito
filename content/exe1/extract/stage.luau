--!strict
-- EXE1 battle field (`normal`, `cracked`, `broken`) and 17 Area 0xF0 battle backgrounds (`AREE` / `AREJ`).

local place = require("@exelib/extract/place")
local colors = require("@exelib/extract/colors")

local band, bor, lshift, rshift = bit32.band, bit32.bor, bit32.lshift, bit32.rshift
local at = place.at
local pointer_in_each, stated = place.pointer_in_each, place.stated

local stage = {}

local STAGE_FIELD_TILES = pointer_in_each({ 0x0800_5048, 0x0800_5038 })
local FIELD_FIRST_TILE = 0x201 -- VRAM 0x06004020
local PANEL_BLOCKS = pointer_in_each({ 0x0800_6668, 0x0800_6658 })
local FIELD_PALETTE_BUFFER = 0x0200_6CD0

local BG_AREA_F0 = pointer_in_each({ 0x0801_2C50, 0x0801_2BD4 }) -- Points directly to 17 x 12-byte BgBattleTable records
local BACKGROUND_COUNT = 17
local MAX_BG_DIM = 32

local BG_ANIM_TABLE = pointer_in_each({ 0x0800_5364, 0x0800_5354 })
local BG_ANIM_INSTALLER = stated({ 0x0800_1D20, 0x0800_1D10 })
local BG_SCROLL_INSTALLER = stated({ 0x0800_1BB8, 0x0800_1BA8 })

stage.SCROLLERS = stated({ 0x0800_1C4C, 0x0800_1C3C })
stage.SCROLLER_STEPS = {
    [0x00] = { -8, -4 },
    [0x20] = { 0, -4 },
    [0x34] = { -8, 0 },
    [0x48] = { 8, 0 },
    [0x5C] = { -32, 0 },
    [0x6C] = { 0, 0 },
}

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
    for n = 0, 2 do
        local name: string? = by_number[n]
        if name == nil then
            error(string.format("EXE1 panel %d: panels.toml has no type %d", n, n), 0)
        end
        table.insert(out, name)
    end
    return out
end

function stage.field(rom: Rom, arena: number): Field
    local panel_types = stage.panel_names()
    local ft_entry = at(rom, STAGE_FIELD_TILES) + 12 * arena
    local ft_src = rom:u32(ft_entry)
    local ft_words = rom:u32(ft_entry + 8)
    local tiles = gba.tiles(rom, ft_src, ft_words * 4)

    -- School Comp uses palette 6 for the backdrop and 0..5 for its
    -- panels. The renderer reserves slot 0 for the backdrop.
    local school = arena == 1
    local pal = rom:u32(at(rom, BG_AREA_F0) + 12 * arena + 4)
    local raw_palettes = gba.palettes(rom, pal + 4 + (if school then 0 else 32), if school then 6 else 8)
    local palettes: { Palette } = {}
    for _, p in raw_palettes do
        local masked: Palette = colors.masked(p)
        table.insert(palettes, masked)
    end

    local blocks = rom:u32(at(rom, PANEL_BLOCKS) + 4 * arena)
    local function block_at(idx: number, count: number?): Map
        local src, n = rom:u32(blocks + 4 * idx), count or 15
        if school and idx ~= 25 then
            local parts: { string } = {}
            for i = 0, n - 1 do
                local addr = src + 2 * i
                table.insert(parts, string.format("%02x%02x", rom:u8(addr), rom:u8(addr + 1) + 16))
            end
            return gba.map(bytes.hex(table.concat(parts)), 0, n)
        end
        return gba.map(rom, src, n)
    end

    -- Field::panel indexing: 6 * kind + 3 * owner + (row - 1)
    local block_indices = {
        -- normal: red r0,r1,r2 then blue r0,r1,r2
        0, 2, 4, 1, 3, 5,
        -- cracked: red r0,r1,r2 then blue r0,r1,r2
        19, 20, 21, 22, 23, 24,
        -- broken: stage block 25 (`0x08006538`, 15x `0x0200` empty void — no crater/platform in EXE1;
        -- solid panels above a broken void draw their own 3D front ledge via `front_edges`).
        25, 25, 25, 25, 25, 25,
    }
    local panels: { Map } = {}
    for _, idx in block_indices do
        table.insert(panels, block_at(idx))
    end

    local hl = block_at(11)
    local front_edge = block_at(6, 5)

    return {
        tiles = tiles,
        first_tile = FIELD_FIRST_TILE,
        palettes = palettes,
        first_palette = 1,
        palette_anims = {},
        panel_types = panel_types,
        panels = panels,
        front_edges = { front_edge, front_edge },
        highlights = { hl, hl },
    }
end

local function parse_bg_handler(
    rom: Rom,
    handler: number,
    anim_fn: number,
    scroll_fn: number,
    scrollers: number
): ({ GfxAnim }, { number })
    local pc = band(handler, 0xFFFF_FFFE)
    local r0: number? = nil
    local r1: number? = nil
    local anims: { GfxAnim } = {}
    local scroll: { number } = { 0, 0 }

    for _ = 1, 64 do
        local h = rom:u16(pc)
        if band(h, 0xFF00) == 0x4800 then
            local pool = band(pc + 4, 0xFFFF_FFFC) + band(h, 0xFF) * 4
            r0 = rom:u32(pool)
            pc += 2
        elseif band(h, 0xFF00) == 0x4900 then
            local pool = band(pc + 4, 0xFFFF_FFFC) + band(h, 0xFF) * 4
            r1 = rom:u32(pool)
            pc += 2
        elseif band(h, 0xF800) == 0xF000 then
            local h2 = rom:u16(pc + 2)
            if band(h2, 0xF800) == 0xF800 then
                local imm = bor(lshift(band(h, 0x7FF), 12), lshift(band(h2, 0x7FF), 1))
                if imm >= 0x400000 then
                    imm -= 0x800000
                end
                local target = pc + 4 + imm
                if target == anim_fn and r0 ~= nil then
                    local a = gfx.anim(rom, r0, FIELD_PALETTE_BUFFER, true)
                    if a ~= nil then
                        table.insert(anims, a)
                    end
                elseif target == scroll_fn and r1 ~= nil then
                    local cb = band(r1, 0xFFFF_FFFE)
                    local step = stage.SCROLLER_STEPS[cb - scrollers]
                    if step ~= nil then
                        scroll = step
                    end
                end
                pc += 4
            else
                pc += 2
            end
        elseif band(h, 0xF800) == 0xE000 then
            -- Follow unconditional Thumb B (e.g. Waterworks Comp skipping the alternate frozen anim).
            local imm = band(h, 0x7FF) * 2
            if imm >= 0x800 then
                imm -= 0x1000
            end
            pc = pc + 4 + imm
        elseif band(h, 0xFF00) == 0xBD00 or h == 0x4770 or h == 0x46F7 then
            break
        else
            pc += 2
        end
    end

    return anims, scroll
end

local function decode_background(
    rom: Rom,
    entry: number,
    handler: number,
    anim_fn: number,
    scroll_fn: number,
    scrollers: number
): Background?
    local gfx_ptr = rom:u32(entry)
    local pal_src = rom:u32(entry + 4)
    local map_src = rom:u32(entry + 8)
    if not rom:holds(gfx_ptr) or not rom:holds(map_src) then
        return nil
    end
    local size_bytes = rom:u32(gfx_ptr) * 4
    local lz_off = rom:u32(gfx_ptr + 4)
    local vram_off = rom:u32(gfx_ptr + 8)
    local raw_tiles = rom:lz77(gfx_ptr + lz_off)
    if raw_tiles == nil then
        return nil
    end
    local tiles = gba.tiles(raw_tiles, 0, math.min(size_bytes, raw_tiles:len()))
    local first_tile = band(vram_off, 0xFFFF) // 32

    local w, h = rom:u8(map_src), rom:u8(map_src + 1)
    local raw_map = rom:lz77(map_src + 0x10)
    if raw_map == nil then
        return nil
    end
    local map_w, map_h = math.min(w, MAX_BG_DIM), math.min(h, MAX_BG_DIM)

    -- Check non-zero BG palette slot (EXE1 #1 School Comp uses palette slot 6; normalize to slot 0).
    local pal_slot = 0
    local hex_parts: { string } = {}
    for y = 0, map_h - 1 do
        for x = 0, map_w - 1 do
            local m = raw_map:u16((y * w + x) * 2)
            local p = rshift(m, 12)
            if p > 0 and pal_slot == 0 then
                pal_slot = p
            end
        end
    end
    for y = 0, map_h - 1 do
        for x = 0, map_w - 1 do
            local m = raw_map:u16((y * w + x) * 2)
            if pal_slot > 0 and rshift(m, 12) == pal_slot then
                m = band(m, 0x0FFF)
            end
            table.insert(hex_parts, string.format("%02x%02x", band(m, 0xFF), rshift(m, 8)))
        end
    end
    local map = gba.map(bytes.hex(table.concat(hex_parts)), 0, map_w * map_h)
    local pal_addr = pal_src + 4 + pal_slot * 32
    local palette = if rom:holds(pal_src) then colors.masked(gba.palette(rom, pal_addr)) else nil
    local anims, scroll = parse_bg_handler(rom, handler, anim_fn, scroll_fn, scrollers)

    return {
        tiles = tiles,
        first_tile = first_tile,
        map = map,
        map_width = map_w,
        map_height = map_h,
        palette = palette,
        scroll = scroll,
        anims = anims,
    }
end

function stage.backgrounds(rom: Rom): { [number]: Background, n: number }
    local table_ptr = at(rom, BG_AREA_F0)
    local jump_table = at(rom, BG_ANIM_TABLE)
    local anim_fn = at(rom, BG_ANIM_INSTALLER)
    local scroll_fn = at(rom, BG_SCROLL_INSTALLER)
    local scrollers = at(rom, stage.SCROLLERS)
    local out: { [number]: Background, n: number } = { n = BACKGROUND_COUNT }
    for id = 0, BACKGROUND_COUNT - 1 do
        local handler = rom:u32(jump_table + 4 * id)
        local b = decode_background(rom, table_ptr + 12 * id, handler, anim_fn, scroll_fn, scrollers)
        if b ~= nil then
            if id ~= 0 then
                b.field = stage.field(rom, id)
            end
            out[id] = b
        end
    end
    return out
end

return stage
