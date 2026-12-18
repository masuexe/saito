--!strict
-- Real Operation applies this bonus to the next chip used (lib/plus).

local plus = require("../lib/plus")
local spawners = require("../lib/spawners")

local chip: Chip = {
    modifier = "navi_plus",
    action = spawners.action { id = "navi-20/action", spawn = plus.spawner(1) },
    real_op_direct = true,
    codes = { "A" },
    real_op_free = true,
    element = "null",
    family = "plus",
    class = "standard",
    rarity = 2,
    mb = 36,
    damage = 20,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
    auto_battle = { class = "at_once" },
}

return { ["navi-20"] = chip }
