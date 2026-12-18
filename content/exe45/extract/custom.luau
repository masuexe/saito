--!strict
-- Chip artwork and UI icon/element strips from `BR4J`.
-- EXE4.5 Real Operation has no Custom Screen (`window_tiles` left empty so
-- `CustomScreen::is_empty()` is true and custom-window letter/shape passes skip).

local hud = require("./hud")
local navis = require("./navis")

local custom = {}

local PICTURE_BYTES = 0x540
local FRAME_PALETTE_PTR = 0x0801_68C8
local ICON_BG_PALETTE_PTR = 0x0801_68EC
local OTHER_PALETTE_PTR = 0x0801_6904
local ELEMENTS_PTR = 0x0802_14D8
local ELEMENT_PALETTE_PTR = 0x0802_14C4
local ELEMENT_COUNT = 13
local FAMILIES = 16
local CODES_PTR = 0x080D_4C90
local CODE_GLYPHS = 28
local DIGITS_PTR = 0x0802_1594
local DIGIT_GLYPHS = 11
local EMPTY_ICON_ADDR = 0x0872_64B8

local function emblems(rom: Rom): { Emblem }
    local out: { Emblem } = {}
    for _, entry in navis.playable do
        local emblem: Emblem = {
            navi = entry.key,
            tiles = gba.tiles(rom, rom:u32(navis.EMBLEMS_TABLE + 4 * entry.id), 0x80),
            palette = hud.palette(rom, rom:u32(navis.OBJ_PALETTES_TABLE + 4 * entry.id)),
        }
        table.insert(out, emblem)
    end
    return out
end

local function chip_art(rom: Rom, names: AssetNames): { ChipArt }
    local keys = names.chips or {}
    local chips_at = rom:u32(hud.CHIPS_PTR)
    local out: { ChipArt } = {}
    for _, id in hud.chip_ids(names) do
        local record = chips_at + 0x2C * id
        local gfx, pal = rom:u32(record + 0x24), rom:u32(record + 0x28)
        local picture: Picture = {}
        if rom:holds(gfx) then
            picture = {
                tiles = gba.tiles(rom, gfx, PICTURE_BYTES),
                palette = if rom:holds(pal) then hud.palette(rom, pal) else nil,
            } :: Picture
        end
        local art: ChipArt = { key = keys[id] :: string, picture = picture }
        table.insert(out, art)
    end
    return out
end

function custom.custom(rom: Rom, names: AssetNames): CustomScreen
    local icon_pal_base = rom:u32(ICON_BG_PALETTE_PTR)
    local frame_pal = hud.palette(rom, rom:u32(FRAME_PALETTE_PTR))
    local elem_base = rom:u32(ELEMENTS_PTR)
    local elem_parts: { Tiles } = { gba.tiles(rom, elem_base, 0x80 * ELEMENT_COUNT) }
    local null_elem = gba.tiles(rom, elem_base + 0x80 * (ELEMENT_COUNT - 1), 0x80)
    for _ = ELEMENT_COUNT + 1, FAMILIES do
        table.insert(elem_parts, null_elem)
    end
    return {
        chip_art = chip_art(rom, names),
        frame_palettes = { frame_pal, frame_pal, frame_pal, frame_pal },
        icon_palette = hud.palette(rom, icon_pal_base),
        gray_palette = hud.palette(rom, icon_pal_base + 0x20),
        other_palette = hud.palette(rom, rom:u32(OTHER_PALETTE_PTR)),
        codes = gba.tiles(rom, rom:u32(CODES_PTR), 0x40 * CODE_GLYPHS),
        digits = gba.tiles(rom, rom:u32(DIGITS_PTR), 0x40 * DIGIT_GLYPHS),
        elements = gba.join(elem_parts),
        element_sprite = { x = 24, y = 80, palette = hud.palette(rom, rom:u32(ELEMENT_PALETTE_PTR)) },
        empty_icon = gba.tiles(rom, EMPTY_ICON_ADDR, 0x80),
        emblems = emblems(rom),
    }
end

return custom
