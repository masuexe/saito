--!strict
-- SloGauge (EXE4 chip 0x078): the dimming chips' variant 9 with its first parameter 0: the custom gauge fills slowly
-- (../lib/gauge_speed: EXE6's code).
-- Its record is written by tools/exe4/gen_content.py (bn6battle-verify) from the EXE4 ROMs.

local gauge_speed = require("../lib/gauge_speed")

local chip: Chip = {
    real_op_direct = true,
    codes = { "A" },
    real_op_free = true,
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 22,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = gauge_speed.slow,
    auto_battle = { class = "at_once" },
}

return { slogauge = chip }
