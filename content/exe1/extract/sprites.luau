--!strict
-- EXE1 battle sprites and dialogue portraits:
--   - `SpritePointersList`: flat 1D array of 345 entries ([0x08002498] US / [0x08002488] JP).
--     Battle sprites use the high byte as category and the low byte as index.
--   - `PortraitPointers`: 53 portrait pointers ([0x08013990] US / [0x08013914] JP) -> category `0x20` (`20-00`..`20-34`).

local place = require("@exelib/extract/place")
local lists = require("@exelib/extract/sprites")
local cut_in = require("./cut_in")

local sprites = {}

local SPRITE_LIST = place.pointer_in_each({ 0x0800_2498, 0x0800_2488 })
local PORTRAIT_LIST = place.pointer_in_each({ 0x0801_3990, 0x0801_3914 })
local BATTLE_SLOTS = 345
local PORTRAITS = 0x20

local function battle(rom: Rom, names: AssetNames): { Sheet }
    local table_at = place.at(rom, SPRITE_LIST)
    local out: { Sheet } = {}
    local extended: { [number]: string } = (names.sprites or {})[1] or {}
    for index = 0, BATTLE_SLOTS - 1 do
        local category, slot = index // 256, index % 256
        if category > 0 and not extended[slot] then
            continue
        end
        local sheet = lists.sheet(rom, rom:u32(table_at + 4 * index), category, slot)
        if sheet ~= nil then
            table.insert(out, sheet)
        end
    end
    return out
end

local function portraits(rom: Rom, names: AssetNames): { Sheet }
    local table_at = place.at(rom, PORTRAIT_LIST)
    local indexes: { number } = {}
    for index in ((names.sprites or {})[PORTRAITS] or {}) do
        table.insert(indexes, index)
    end
    table.sort(indexes)
    local out: { Sheet } = {}
    for _, index in indexes do
        local archive = sprite.archive(rom, rom:u32(table_at + 4 * index))
        local sheet = if archive ~= nil then sprite.portrait(archive, PORTRAITS, index) else nil
        if sheet ~= nil then
            table.insert(out, sheet)
        end
    end
    return out
end

local function cut_in_sheet(donor: Rom?): Sheet
    if not donor then
        return cut_in()
    end
    -- AE2E and AE2J SpritePointersList, hit-marker 14-0a, animation 0.
    local category = donor:u32(donor:u32(0x0800_21a0) + 0x14)
    return assert(lists.sheet(donor, donor:u32(category + 4 * 0x0a), 1, 0x59))
end

function sprites.sprites(rom: Rom, names: AssetNames, donor: Rom?): { Sheet }
    local out = battle(rom, names)
    local flash: Sheet = cut_in_sheet(donor)
    table.insert(out, flash)
    for _, sheet in portraits(rom, names) do
        table.insert(out, sheet)
    end
    return out
end

return sprites
