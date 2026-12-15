--!strict
-- Battle sprites and portraits from `BR4J`'s sprite list (literal 0x080021FC -> 0x0802B374).

local lists = require("@exelib/extract/sprites")

local sprites = {}

local SPRITE_LIST_PTR = 0x0800_21FC
local BATTLE_CATEGORIES = 6
local CATEGORIES = 10
local PORTRAITS = 0x20

local function battle(rom: Rom): { Sheet }
    local categories = lists.categories(rom, rom:u32(SPRITE_LIST_PTR), CATEGORIES)
    local out: { Sheet } = {}
    for k = 1, BATTLE_CATEGORIES do
        for index = 0, lists.slots(categories, k) - 1 do
            local sheet = lists.sheet(rom, rom:u32(categories[k] + 4 * index), (k - 1) * 4, index)
            if sheet ~= nil then
                table.insert(out, sheet)
            end
        end
    end
    return out
end

local function portraits(rom: Rom, names: AssetNames): { Sheet }
    local table_at = rom:u32(rom:u32(SPRITE_LIST_PTR) + PORTRAITS)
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
