--!strict
-- ElcPuls1-3 and DestPuls: an electric pulse held out over the panel ahead
-- and the column past it, pulling what it hits (./action, ./pulse).

local action = require("@self/action")
local pulse = require("@self/pulse")
local lockon = require("../rules/lockon")
local statuses = require("../rules/status")

-- Every pulse lasts 60 ticks; the navi holds it out 5 less, or 5 for the
-- original's second look (ElcPuls2's).
local TICKS = 0x3C
local HOLD, SHORT_HOLD = TICKS - 5, 5

local elcpuls1: Chip = {
    codes = { "J", "L", "S" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 0,
    mb = 32,
    damage = 100,
    hit_param = 30,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
    beast = { lockon = lockon.elcpuls1 },
    slot_in_limit = 3,
    action = action.action {
        id = "elcpuls1/action",
        pulse = pulse.variant { hit_mod = 1, status = statuses.paralyze_90, ticks = TICKS, palette = 1 },
        hold = HOLD,
    },
}

local elcpuls2: Chip = {
    codes = { "A", "E", "J" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 1,
    mb = 36,
    damage = 120,
    hit_param = 30,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
    beast = { lockon = lockon.elcpuls1 },
    slot_in_limit = 3,
    action = action.action {
        id = "elcpuls2/action",
        pulse = pulse.variant { hit_mod = 0x51, status = nil, ticks = TICKS, palette = 2 },
        hold = SHORT_HOLD,
        lc_hold = TICKS,
    },
}

local elcpuls3: Chip = {
    codes = { "A", "J", "S" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 40,
    damage = 140,
    hit_param = 30,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
    beast = { lockon = lockon.elcpuls1 },
    slot_in_limit = 3,
    action = action.action {
        id = "elcpuls3/action",
        -- Its hits carry bug 0x18 with argument 1.
        pulse = pulse.variant { hit_mod = 3, status = nil, ticks = TICKS, palette = 0, bug = 0x18, bug_arg = 1 },
        hold = HOLD,
    },
}

local destpuls: Chip = {
    codes = { "A", "B", "C", "*" },
    element = "elec",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 400,
    hit_param = 10,
    lockout = 20,
    flags = { "has_damage", "library" },
    beast = { lockon = lockon.elcpuls1 },
    slot_in_limit = 1,
    program_advances = {
        {
            order = 4,
            sequence = { elcpuls1, elcpuls2, elcpuls3 },
        },
    },
    action = action.action {
        id = "destpuls/action",
        -- Its hits carry the HP bug 0xF6.
        pulse = pulse.variant { hit_mod = 0, status = statuses.paralyze_150, ticks = TICKS, palette = 3, bug = 0xF6 },
        hold = HOLD,
    },
}

return { elcpuls1 = elcpuls1, elcpuls2 = elcpuls2, elcpuls3 = elcpuls3, destpuls = destpuls }
