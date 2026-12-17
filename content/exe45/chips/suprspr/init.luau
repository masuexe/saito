--!strict
-- EXE4.5 Program Advance recipes from BR4J list 2 (0x08021DB0).
-- The wide shots' action 0x31 (./widesht/action), its variant 1: three waves. Each chip's wave is its record's
-- parameter: 6, 7, 8 (0x080D49E8: WideSht's three speeds), going through what they hit.

local swords = require("./sword")
local widesht = require("./widesht/action")
local wideshts = require("./widesht")

local suprspr1: Chip = {
    -- Its wave 6.
    action = widesht.action("suprspr1/action", widesht.wave(0x6_0000, true), 3),
    codes = { "A" },
    element = "aqua",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 60,
    hit_param = 10,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 12, sequence = { swords.wideswrd, swords.wideblde, wideshts.widesht1 } } },
    auto_battle = { class = "spot_test", range = "ahead_within_a_row" },
}

local suprspr2: Chip = {
    -- Its wave 7.
    action = widesht.action("suprspr2/action", widesht.wave(0x6_8000, true), 3),
    codes = { "A" },
    element = "aqua",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 80,
    hit_param = 10,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 13, sequence = { swords.wideswrd, swords.wideblde, wideshts.widesht2 } } },
    auto_battle = { class = "spot_test", range = "ahead_within_a_row" },
}

local suprspr3: Chip = {
    -- Its wave 8.
    action = widesht.action("suprspr3/action", widesht.wave(0x7_0000, true), 3),
    codes = { "A" },
    element = "aqua",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 100,
    hit_param = 10,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 14, sequence = { swords.wideswrd, swords.wideblde, wideshts.widesht3 } } },
    auto_battle = { class = "spot_test", range = "ahead_within_a_row" },
}

return { suprspr1 = suprspr1, suprspr2 = suprspr2, suprspr3 = suprspr3 }
