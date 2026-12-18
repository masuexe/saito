--!strict
-- Real Operation applies this bonus to the next chip used (lib/plus).

local plus = require("../lib/plus")
local spawners = require("../lib/spawners")

local chip: Chip = {
    modifier = "attack_plus",
    action = spawners.action { id = "atk-30/action", spawn = plus.spawner(0) },
    real_op_direct = true,
    codes = { "A" },
    real_op_free = true,
    element = "null",
    family = "plus",
    class = "mega",
    rarity = 3,
    mb = 66,
    damage = 30,
    hit_param = 0,
    lockout = 0,
    flags = { "library" },
    auto_battle = { class = "at_once" },
}

return { ["atk-30"] = chip }
