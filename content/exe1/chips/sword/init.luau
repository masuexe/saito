--!strict
-- EXE1 Sword family vertical-slice chips: Sword, WideSwrd, LongSwrd, FireSwrd, ElecSwrd, AquaSwrd.

local regions = require("@exelib/regions")
local swords = require("../lib/swords")
local sparks = require("../lib/sparks")

local FIRE_SWORD = asset.sprite("fire-sword")
local ELEC_SWORD = asset.sprite("elec-sword")
local AQUA_SWORD = asset.sprite("aqua-sword")

local long_region = new.region {
    id = "long-sword",
    panels = { { 0, 0 }, { 1, 0 } },
}

return {
    sword = {
        codes = { "B", "K", "L", "P", "S" },
        element = "null",
        family = "sword",
        class = "standard",
        rarity = 0,
        mb = 0,
        damage = 80,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = swords.action { id = "sword", region = regions.single, element = "null", slash_anim = 2 },
    } :: ChipSpec,
    wideswrd = {
        codes = { "C", "K", "M", "N", "S" },
        element = "null",
        family = "sword",
        class = "standard",
        rarity = 0,
        mb = 0,
        damage = 80,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = swords.action { id = "wideswrd", region = regions.wide, element = "null", slash_anim = 0 },
    } :: ChipSpec,
    longswrd = {
        codes = { "D", "E", "N", "O", "S" },
        element = "null",
        family = "sword",
        class = "standard",
        rarity = 1,
        mb = 0,
        damage = 80,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = swords.action { id = "longswrd", region = long_region, element = "null", slash_anim = 1 },
    } :: ChipSpec,
    fireswrd = {
        codes = { "B", "F", "G", "N", "P" },
        element = "fire",
        family = "sword",
        class = "standard",
        rarity = 1,
        mb = 0,
        damage = 100,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = swords.action { id = "fireswrd", region = regions.wide, element = "fire", spark = sparks.fire, hilt_sprite = FIRE_SWORD, slash_anim = 0 },
    } :: ChipSpec,
    elecswrd = {
        codes = { "E", "G", "L", "O", "S" },
        element = "elec",
        family = "sword",
        class = "standard",
        rarity = 2,
        mb = 0,
        damage = 120,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = swords.action { id = "elecswrd", region = regions.wide, element = "elec", spark = sparks.elec, hilt_sprite = ELEC_SWORD, slash_anim = 0 },
    } :: ChipSpec,
    aquaswrd = {
        codes = { "A", "M", "N", "O", "P" },
        element = "aqua",
        family = "sword",
        class = "standard",
        rarity = 2,
        mb = 0,
        damage = 150,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = swords.action { id = "aquaswrd", region = regions.wide, element = "aqua", spark = sparks.aqua, hilt_sprite = AQUA_SWORD, slash_anim = 0 },
    } :: ChipSpec,
}
