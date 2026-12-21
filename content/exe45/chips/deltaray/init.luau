--!strict
-- BR4J 0x12E: up to three automatic strikes around the selected target.

local navi = require("@self/navi")

local chip: Chip = {
    -- The version whose saves hold it (rules/folder; rules/builds' groups).
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "sword",
    class = "giga",
    rarity = 4,
    mb = 82,
    damage = 260,
    hit_param = 148,
    lockout = 0,
    flags = { "dimming", "has_damage", "library" },
    dimming = navi.controller { id = "deltaray/controller", palette = 0 }.hook,
    megaman = "light",
    auto_battle = { class = "into_reach", range = "ahead_then_column" },
}

return { deltaray = chip }
