--!strict
-- EXE4.5 Program Advance recipes from BR4J list 2 (0x08021DB0).
-- The spreaders' action 0x1E (./spreader/spreader), its variant 1, the HeatShots': their gun (attachment row
-- 6) fires past the tenth tick, at height 0x10, bullet row 0x0B (its parameter +0x10): a fire burst over the
-- 3x3 around the first thing it finds.

local attachment = require("../objects/attachment")
local bullet = require("../objects/bullet")
local heatshots = require("./heatshot")
local regions = require("@exelib/regions")
local spreader = require("./spreader/spreader")
local heat_burst_sprite = asset.sprite("heat-burst")
local heatshot_sprite = asset.sprite("heatshot")

-- The HeatShots' gun (attachment row 6: 0c-0d).
local GUN = attachment.look { sprite = heatshot_sprite, palette = 0 }
-- Bullet row 0x0B: the fire burst (effect row 0x29) over the 3x3 around the panel found, its sound 0xBC.
local BURST = bullet.variant {
    region = regions.square,
    hit_mod = 0,
    effect = new.effect { sprite = heat_burst_sprite, anim = 0, palette = 0, steps = 34 },
    sound = asset.sound("heat-burst"),
}

local chip: Chip = {
    action = spreader.action { id = "heatsprd/action", gun = GUN, delay = 10, z = 0x10, shot = BURST },
    codes = { "A" },
    element = "fire",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 300,
    hit_param = 50,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 4, sequence = { heatshots.heatshot, heatshots["heat-v"], heatshots.heatside } } },
    auto_battle = { class = "behind_target" },
}

return { heatsprd = chip }
