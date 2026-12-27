--!strict
-- EXE2's battle field and 33 battle backgrounds (including the 8 NetBattle backgrounds: [0, 1, 2, 3, 5, 8, 21, 24]).
-- Verified across both AE2E (US) and AE2J (JP) ROMs (docs/exe2/extract-map.md §2.3 & §2.4).
--
-- Key EXE2 specifics:
--   1. Field has 10 panel types (0..=9; 5 is Magnet). Field tiles are UNCOMPRESSED (`DMA[0]` transfers 0x5DC0 bytes =
--      750 tiles directly to VRAM 0x06002020, `first_tile = 0x101`). Panel blocks, highlight block, and front edges
--      store relative tile numbers with per-block u16 addends (`PanelBlockOffsets`, `0x03E1`, `FrontEdgeOffsets`).
--   2. Field runs 6 cycling panel palette animations (period = 14 ticks, `initial_timer = 14`) into BG slots
--      2, 6, 3, 7, 4, and 8 relative to `FIELD_PALETTE_BUFFER = 0x02009090`.
--   3. Backgrounds live in the Area 0xF0 table `[[BG_AREA_F0]]` (`0x0801FA74` US / `0x0801F900` JP, 33 x 12-byte
--      records). Background #0 (`den-area`) has a `46x36` map in ROM and is cropped to its top-left `32x32` GBA BG1
--      screenblock (matching `crates/saito-extract/src/extra_bg.rs`) so hardware scrolling wraps cleanly.
--   4. Each BG (0..=32) has a Thumb handler in `BgAnimJumpTable` (`[0x080053EC]` US / `[0x080053E8]` JP) calling
--      `0x08001A70` (`word_units = true` in `gfx.anim`) and `0x08001890` (`BgScrollCallbacks` at `0x0800191C`).

local place = require("@exelib/extract/place")
local colors = require("@exelib/extract/colors")

local band, bor, lshift, rshift = bit32.band, bit32.bor, bit32.lshift, bit32.rshift
local at = place.at
local pointer_in_each, stated = place.pointer_in_each, place.stated

local stage = {}

-- ---- Field ---------------------------------------------------------------------------------------------------

local FIELD_TILES = pointer_in_each({ 0x0800_5364, 0x0800_5360 })
local FIELD_TILES_BYTES = 0x5DC0 -- 750 uncompressed 4bpp tiles
local FIELD_FIRST_TILE = 0x2020 // 32 -- 0x101 (VRAM 0x06002020)
local FIELD_PALETTES = pointer_in_each({ 0x0800_5370, 0x0800_536C })
local FIELD_PALETTE_BUFFER = 0x0200_9090

local PANEL_BLOCKS = pointer_in_each({ 0x0800_7ECC, 0x0800_7D8C })
local PANEL_BLOCK_OFFSETS = pointer_in_each({ 0x0800_7ED0, 0x0800_7D90 })
local PANEL_TYPES = 10

local HIGHLIGHT_BLOCK = pointer_in_each({ 0x0800_7FAC, 0x0800_7E6C })
local HIGHLIGHT_TILE_ADD = 0x03E1

local FRONT_EDGES = pointer_in_each({ 0x0800_800C, 0x0800_7ECC })
local FRONT_EDGE_OFFSETS = pointer_in_each({ 0x0800_8010, 0x0800_7ED0 })

-- EXE2's 6 cycling panel palettes (0x08008044 US / 0x08007F04 JP): all run with initial_timer = 14, period = 14 ticks.
local PANEL_PALETTE_ANIMS: { { table: Place, count: number, dest: number } } = {
    { table = pointer_in_each({ 0x0800_8144, 0x0800_8004 }), count = 9, dest = 0x0200_90D0 }, -- slot 2
    { table = pointer_in_each({ 0x0800_816C, 0x0800_802C }), count = 9, dest = 0x0200_9150 }, -- slot 6
    { table = pointer_in_each({ 0x0800_8194, 0x0800_8054 }), count = 6, dest = 0x0200_90F0 }, -- slot 3
    { table = pointer_in_each({ 0x0800_81B0, 0x0800_8070 }), count = 6, dest = 0x0200_9170 }, -- slot 7
    { table = pointer_in_each({ 0x0800_81CC, 0x0800_808C }), count = 4, dest = 0x0200_9110 }, -- slot 4
    { table = pointer_in_each({ 0x0800_81E0, 0x0800_80A0 }), count = 4, dest = 0x0200_9190 }, -- slot 8
}
local PANEL_PALETTE_TICKS = 14

-- Read `count` map entries at `addr`, adding `tile_add` to each tile index (via gba.map's wrapping subtraction).
local function map_with_add(rom: Rom, addr: number, count: number, tile_add: number): Map
    local sub = (0x10000 - tile_add) % 0x10000
    return gba.map(rom, addr, count, sub)
end

-- EXE2's 10 panel type names by number from compat/panels.toml.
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
            error(string.format("EXE2 panel %d: panels.toml has no type %d", n, n), 0)
        end
        table.insert(out, name)
    end
    return out
end

-- Battle field from `rom`.
function stage.field(rom: Rom): Field
    local panel_types = stage.panel_names()
    local tiles = gba.tiles(rom, at(rom, FIELD_TILES), FIELD_TILES_BYTES)
    local raw_palettes = gba.palettes(rom, at(rom, FIELD_PALETTES), 8)
    local palettes: { Palette } = {}
    for _, p in raw_palettes do
        local masked: Palette = colors.masked(p)
        table.insert(palettes, masked)
    end

    local blocks_base = at(rom, PANEL_BLOCKS)
    local offsets_base = at(rom, PANEL_BLOCK_OFFSETS)
    local panels: { Map } = {}
    for i = 0, PANEL_TYPES * 6 - 1 do
        local add = rom:u16(offsets_base + 2 * i)
        table.insert(panels, map_with_add(rom, blocks_base + 32 * i, 15, add))
    end

    local hl = map_with_add(rom, at(rom, HIGHLIGHT_BLOCK), 15, HIGHLIGHT_TILE_ADD)
    local edges_base = at(rom, FRONT_EDGES)
    local edge_offs = at(rom, FRONT_EDGE_OFFSETS)
    local front_edges: { Map } = {
        map_with_add(rom, edges_base, 5, rom:u16(edge_offs)),
        map_with_add(rom, edges_base + 32, 5, rom:u16(edge_offs + 2)),
    }

    local palette_anims: { PaletteAnim } = {}
    for _, anim in PANEL_PALETTE_ANIMS do
        local tbl = at(rom, anim.table)
        local frames: { { any } } = {}
        for i = 0, anim.count - 1 do
            local pal = colors.masked(gba.palette(rom, rom:u32(tbl + 4 * i)))
            table.insert(frames, { pal, PANEL_PALETTE_TICKS } :: { any })
        end
        table.insert(palette_anims, {
            slot = (anim.dest - FIELD_PALETTE_BUFFER) // 32,
            frames = frames,
            initial_timer = PANEL_PALETTE_TICKS,
        })
    end

    return {
        tiles = tiles,
        first_tile = FIELD_FIRST_TILE,
        palettes = palettes,
        first_palette = 1,
        palette_anims = palette_anims,
        panel_types = panel_types,
        panels = panels,
        front_edges = front_edges,
        highlights = { hl, hl },
    }
end

-- ---- Backgrounds ---------------------------------------------------------------------------------------------

-- Area 0xF0 table pointer literal: `[[BG_AREA_F0]]` -> 33 x 12-byte background records.
local BG_AREA_F0 = pointer_in_each({ 0x0801_D2C0, 0x0801_D14C })
local BACKGROUND_COUNT = 33
local MAX_BG_DIM = 32

-- Per-BG Thumb handler jump table (`BgAnimJumpTable`: 33 entries) and installer routines (identical in US and JP).
local BG_ANIM_TABLE = pointer_in_each({ 0x0800_53EC, 0x0800_53E8 })
local BG_ANIM_INSTALLER = stated({ 0x0800_1A70, 0x0800_1A70 })
local BG_SCROLL_INSTALLER = stated({ 0x0800_1890, 0x0800_1890 })

-- Scroll callback code base (`BgScrollCallbacks` at 0x0800191C in both ROMs, verified against `extra_bg.rs`).
stage.SCROLLERS = stated({ 0x0800_191C, 0x0800_191C })
stage.SCROLLER_STEPS = {
    [0x00] = { -8, -4 },
    [0x20] = { 0, -4 },
    [0x34] = { 0, 32 },
    [0x48] = { 0, 0 },
}

-- Walk one EXE2 per-BG Thumb handler (`BgAnimJumpTable[id]`) to collect every `GfxAnim` pointer passed to
-- `BG_ANIM_INSTALLER` (`r0`) and the BG1 scroll callback passed to `BG_SCROLL_INSTALLER` (`r1`).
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
            -- ldr r0, [pc, #imm*4]
            local pool = band(pc + 4, 0xFFFF_FFFC) + band(h, 0xFF) * 4
            r0 = rom:u32(pool)
            pc += 2
        elseif band(h, 0xFF00) == 0x4900 then
            -- ldr r1, [pc, #imm*4]
            local pool = band(pc + 4, 0xFFFF_FFFC) + band(h, 0xFF) * 4
            r1 = rom:u32(pool)
            pc += 2
        elseif band(h, 0xF800) == 0xF000 then
            -- Thumb BL (two halfwords: 0xF000..0xF7FF followed by 0xF800..0xFFFF)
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
        elseif band(h, 0xFF00) == 0xBD00 or h == 0x4770 or h == 0x46F7 then
            -- pop {..., pc} / bx lr / mov pc, lr
            break
        else
            pc += 2
        end
    end

    return anims, scroll
end

-- Decode one EXE2 Area 0xF0 background record at `entry` (+0 tiles hdr, +4 pal, +8 map archive with LZ77 at +0x10).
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
    local map: Map
    if map_w == w and map_h == h then
        map = gba.map(raw_map, 0, w * h)
    else
        -- Crop oversized maps (BG #0 `den-area` is 46x36) to their top-left 32x32 GBA BG1 screenblock.
        local hex_parts: { string } = {}
        for y = 0, map_h - 1 do
            for x = 0, map_w - 1 do
                local m = raw_map:u16((y * w + x) * 2)
                table.insert(hex_parts, string.format("%02x%02x", band(m, 0xFF), rshift(m, 8)))
            end
        end
        map = gba.map(bytes.hex(table.concat(hex_parts)), 0, map_w * map_h)
    end
    local palette = if rom:holds(pal_src) then colors.masked(gba.palette(rom, pal_src + 4)) else nil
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

-- All 33 battle backgrounds by ID (0..=32).
function stage.backgrounds(rom: Rom): { [number]: Background, n: number }
    local table_ptr = rom:u32(at(rom, BG_AREA_F0))
    local jump_table = at(rom, BG_ANIM_TABLE)
    local anim_fn = at(rom, BG_ANIM_INSTALLER)
    local scroll_fn = at(rom, BG_SCROLL_INSTALLER)
    local scrollers = at(rom, stage.SCROLLERS)
    local out: { [number]: Background, n: number } = { n = BACKGROUND_COUNT }
    for id = 0, BACKGROUND_COUNT - 1 do
        local handler = rom:u32(jump_table + 4 * id)
        local b = decode_background(rom, table_ptr + 12 * id, handler, anim_fn, scroll_fn, scrollers)
        if b ~= nil then
            out[id] = b
        end
    end
    return out
end

return stage
