--!strict
-- BR4J 0x12E: Giga, without the Navi flag. The dimming controller (./navi) brings
-- DeltaRay, who strikes an enemy navi at the delta's corners, once more each time his user presses A during a strike.
-- Its record is written by tools/exe4/gen_content.py (bn6battle-verify) from the EXE4 ROMs.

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
