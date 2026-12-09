--!strict
-- EXE1 Elemental Tower vertical-slice chips: FireTowr, AquaTowr, WoodTowr.

local tower = require("../lib/tower")
local sparks = require("../lib/sparks")

local FIRE_TOWER = asset.sprite("fire-tower")
local AQUA_TOWER = asset.sprite("aqua-tower")
local WOOD_TOWER = asset.sprite("wood-tower")
local SOUND = asset.sound("cannon")

return {
    firetowr = {
        codes = { "E", "F", "L", "M", "T" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 1,
        mb = 0,
        damage = 100,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = tower.action { id = "firetowr", element = "fire", sprite = FIRE_TOWER, spark = sparks.fire, sound = SOUND },
    } :: ChipSpec,
    aquatowr = {
        codes = { "A", "C", "G", "H", "R" },
        element = "aqua",
        family = "aqua",
        class = "standard",
        rarity = 1,
        mb = 0,
        damage = 120,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = tower.action { id = "aquatowr", element = "aqua", sprite = AQUA_TOWER, spark = sparks.aqua, sound = SOUND },
    } :: ChipSpec,
    woodtowr = {
        codes = { "B", "C", "H", "K", "N" },
        element = "wood",
        family = "wood",
        class = "standard",
        rarity = 1,
        mb = 0,
        damage = 140,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = tower.action { id = "woodtowr", element = "wood", sprite = WOOD_TOWER, spark = sparks.wood, sound = SOUND },
    } :: ChipSpec,
}
