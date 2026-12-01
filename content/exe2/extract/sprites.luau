--!strict
-- EXE2's battle sprites and dialogue portraits from `SpritePointersList`:
--   AE2E: [0x080021A0] = 0x0801E9D8
--   AE2J: [0x080021A0] = 0x0801E864
-- Nine categories (byte offsets 0x00..=0x20):
--   - Category 0 (0x00): Battle MegaMan ("00-00", 57 animations, 60 Style/element palettes)
--   - Categories 1..=7 (0x04..=0x1C): viruses, bosses, battle weapons/projectiles/effects, overworld
--   - Category 8 (0x20): dialogue portraits (Lan "20-00", MegaMan "20-40")

local place = require("@exelib/extract/place")
local lists = require("@exelib/extract/sprites")

local sprites = {}

local SPRITE_LIST = place.pointer_in_each({ 0x0800_21A0, 0x0800_21A0 })
local CATEGORIES = 9
local FIRST_BATTLE_CATEGORY = 1 -- 1-based index into categories[] -> byte offset 0x00 (Battle MegaMan)
local LAST_BATTLE_CATEGORY = 8  -- byte offset 0x1C
local PORTRAITS = 0x20

-- Battle sprites across categories 0x00..=0x1C.
local function battle(rom: Rom): { Sheet }
    local categories = lists.categories(rom, place.at(rom, SPRITE_LIST), CATEGORIES)
    local out: { Sheet } = {}
    for k = FIRST_BATTLE_CATEGORY, LAST_BATTLE_CATEGORY do
        for index = 0, lists.slots(categories, k) - 1 do
            local sheet = lists.sheet(rom, rom:u32(categories[k] + 4 * index), (k - 1) * 4, index)
            if sheet ~= nil then
                table.insert(out, sheet)
            end
        end
    end
    return out
end

-- Named portraits in category 0x20.
local function portraits(rom: Rom, names: AssetNames): { Sheet }
    local table_at = rom:u32(place.at(rom, SPRITE_LIST) + PORTRAITS)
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

function sprites.sprites(rom: Rom, names: AssetNames): { Sheet }
    local out = battle(rom)
    for _, sheet in portraits(rom, names) do
        table.insert(out, sheet)
    end
    return out
end

return sprites
