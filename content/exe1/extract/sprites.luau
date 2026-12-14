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

local function u32_hex(n: number): string
    return string.format("%02x%02x%02x%02x", n % 256, (n // 256) % 256, (n // 65536) % 256, (n // 16777216) % 256)
end

local function extend_cut_in_archive(archive: Bytes): Bytes
    -- AE2E/AE2J 14-0a has 1 animation (dir[0] = 4) of 9 frames x 2 ticks = 18 ticks.
    -- Duplicate its middle pulse pair (frames 1, 2) 3 extra times -> 15 frames x 2 = 30 ticks
    -- matching OSS 0xDD and the 30-tick cut-in handover without freezing on the final frame.
    if archive:len() < 188 or archive:u32(4) ~= 4 then
        return archive
    end
    local base = 8
    local count = 0
    while base + (count + 1) * 20 <= archive:len() and count < 15 do
        local flags = archive:u16(base + count * 20 + 18)
        count += 1
        if flags % 256 >= 0x80 then
            break
        end
    end
    if count ~= 9 then
        return archive
    end
    local order = { 0, 1, 2, 3, 4, 5, 6, 1, 2, 1, 2, 1, 2, 7, 8 }
    local delta = (#order - count) * 20
    local parts = {}
    for i = 0, 7 do
        table.insert(parts, string.format("%02x", archive:u8(i)))
    end
    for _, idx in order do
        local f = base + idx * 20
        for p = 0, 3 do
            table.insert(parts, u32_hex(archive:u32(f + p * 4) + delta))
        end
        for b = 16, 19 do
            table.insert(parts, string.format("%02x", archive:u8(f + b)))
        end
    end
    for i = base + count * 20, archive:len() - 1 do
        table.insert(parts, string.format("%02x", archive:u8(i)))
    end
    return bytes.hex(table.concat(parts))
end

local function cut_in_sheet(donor: Rom?): Sheet
    if not donor then
        return cut_in()
    end
    -- AE2E and AE2J SpritePointersList, hit-marker 14-0a, animation 0.
    local category = donor:u32(donor:u32(0x0800_21a0) + 0x14)
    local archive = assert(sprite.archive(donor, donor:u32(category + 4 * 0x0a)))
    return assert(sprite.sheet(extend_cut_in_archive(archive), 1, 0x59))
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
