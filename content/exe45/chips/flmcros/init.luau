--!strict
-- EXE4.5 Program Advance recipes from BR4J list 2 (0x08021DB0).
-- The flame burners' action 0x22 (./flmline/action), its variant 1: a cross of five flames around the panel
-- two ahead (0x080D00F8).

local breath = require("./breath")
local flmline = require("./flmline/action")
local flmlines = require("./flmline")

local flmcros1: Chip = {
    action = flmline.action("flmcros1/action", flmline.cross),
    codes = { "A" },
    element = "fire",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 300,
    hit_param = 40,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 15, sequence = { breath.heatbrth, breath.heatbrth, flmlines.flmline1 } } },
    auto_battle = { class = "into_reach", range = "cross_two_ahead" },
}

local flmcros2: Chip = {
    action = flmline.action("flmcros2/action", flmline.cross),
    codes = { "A" },
    element = "fire",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 400,
    hit_param = 40,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 16, sequence = { breath.heatbrth, breath.heatbrth, flmlines.flmline2 } } },
    auto_battle = { class = "into_reach", range = "cross_two_ahead" },
}

local flmcros3: Chip = {
    action = flmline.action("flmcros3/action", flmline.cross),
    codes = { "A" },
    element = "fire",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 500,
    hit_param = 40,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 17, sequence = { breath.heatbrth, breath.heatbrth, flmlines.flmline3 } } },
    auto_battle = { class = "into_reach", range = "cross_two_ahead" },
}

return { flmcros1 = flmcros1, flmcros2 = flmcros2, flmcros3 = flmcros3 }
