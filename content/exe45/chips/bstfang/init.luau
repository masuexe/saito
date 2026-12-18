--!strict
-- EXE4.5 Program Advance recipes from BR4J list 2 (0x08021DB0).
-- The twin fangs' action 0x34 (./twnfng/action), its variant 1: eight pairs of fangs, 10 ticks apart, their
-- hits weak (the parameters' second byte, 1).

local twnfng = require("./twnfng/action")
local twnfngs = require("./twnfng")
local vulcans = require("./vulcan")

local bstfang1: Chip = {
    action = twnfng.action("bstfang1/action", 8, true),
    codes = { "A" },
    element = "null",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 50,
    hit_param = 5,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 18, sequence = { vulcans.vulcan1, vulcans.vulcan1, twnfngs.twnfng1 } } },
    auto_battle = { class = "into_reach", range = "fang_rows" },
}

local bstfang2: Chip = {
    action = twnfng.action("bstfang2/action", 8, true),
    codes = { "A" },
    element = "null",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 60,
    hit_param = 5,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 19, sequence = { vulcans.vulcan2, vulcans.vulcan2, twnfngs.twnfng2 } } },
    auto_battle = { class = "into_reach", range = "fang_rows" },
}

local bstfang3: Chip = {
    action = twnfng.action("bstfang3/action", 8, true),
    codes = { "A" },
    element = "null",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 70,
    hit_param = 5,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 20, sequence = { vulcans.vulcan3, vulcans.vulcan3, twnfngs.twnfng3 } } },
    auto_battle = { class = "into_reach", range = "fang_rows" },
}

return { bstfang1 = bstfang1, bstfang2 = bstfang2, bstfang3 = bstfang3 }
