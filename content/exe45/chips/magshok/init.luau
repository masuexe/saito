--!strict
-- EXE4.5 Program Advance recipes from BR4J list 2 (0x08021DB0).
-- The magnets' action 0x59 (./magbolt/action), its variant 3: MagBolt1's magnet (attachment row 0x23), fields
-- on the panel ahead and the two beside it, paralyzing (their parameters' first byte, 1), and the pull over
-- the other side's area (region 0x82 from side 0, 0x81 from side 1: 0x080EE148).

local breath = require("./breath")
local magbolt = require("./magbolt/action")
local magbolts = require("./magbolt")
local regions = require("@exelib/regions")

local function action(id: string): Action
    return magbolt.action {
        id = id,
        rows = { 0, -1, 1 },
        paralyzes = true,
        pull = function(me: Object): Region
            return regions.area[1 - me.alliance]
        end,
    }
end

local magshok1: Chip = {
    action = action("magshok1/action"),
    codes = { "A" },
    element = "elec",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 200,
    hit_param = 30,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 21, sequence = { breath.elecshok, breath.elecshok, magbolts.magbolt1 } } },
    auto_battle = { class = "into_reach", range = "ahead_in_row" },
}

local magshok2: Chip = {
    action = action("magshok2/action"),
    codes = { "A" },
    element = "elec",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 250,
    hit_param = 30,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 22, sequence = { breath.elecshok, breath.elecshok, magbolts.magbolt2 } } },
    auto_battle = { class = "into_reach", range = "ahead_in_row" },
}

local magshok3: Chip = {
    action = action("magshok3/action"),
    codes = { "A" },
    element = "elec",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 300,
    hit_param = 30,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 23, sequence = { breath.elecshok, breath.elecshok, magbolts.magbolt3 } } },
    auto_battle = { class = "into_reach", range = "ahead_in_row" },
}

return { magshok1 = magshok1, magshok2 = magshok2, magshok3 = magshok3 }
