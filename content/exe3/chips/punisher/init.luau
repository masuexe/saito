--!strict
-- Punisher (EXE3 chip 0x175, non-library: Guardian statue retaliation telop, Dim 0x0C at A6BE 0x080F9534).

local plus = require("../lib/plus")
local spawners = require("../lib/spawners")

local punisher: Chip = {
    codes = {},
    element = "null",
    family = "null",
    class = "special",
    rarity = 0,
    mb = 99,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage" },
    action = spawners.action { id = "punisher/action", spawn = plus.spawner(0) },
}

return { punisher = punisher }
