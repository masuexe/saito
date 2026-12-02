--!strict
-- Restock (EXE3 chip 0x176, non-library: Heavy stage TurnGuardian dimming telop, Dim 0x10 at A6BE 0x080F9894).

local plus = require("../lib/plus")
local spawners = require("../lib/spawners")

local restock: Chip = {
    codes = {},
    element = "null",
    family = "null",
    class = "special",
    rarity = 0,
    mb = 99,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = {},
    action = spawners.action { id = "restock/action", spawn = plus.spawner(0) },
}

return { restock = restock }
